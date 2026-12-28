use crate::{
    config,
    model::Model,
    surface::{Action, View},
    target::Target,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::{
    collections::{HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
};

pub(crate) struct Job {
    pub goal: String,
    pub steps: VecDeque<String>,
    pub failures: VecDeque<String>,
    blocked: HashSet<(u64, String)>,
    failed_points: Vec<(String, crate::vision::Patch)>,
    pub remaining: VecDeque<String>,
    stagnant: u32,
    pub changes: u32,
}
fn keep(lines: &mut VecDeque<String>, line: String) {
    if lines.len() >= 5 {
        lines.pop_front();
    }
    lines.push_back(line.chars().take(140).collect());
}
fn state(view: &View) -> u64 {
    let mut h = DefaultHasher::new();
    (&view.title, view.selection, view.modified).hash(&mut h);
    for n in view.nodes.values() {
        (&n.role, &n.name, &n.value, &n.flags).hash(&mut h);
    }
    h.finish()
}
fn location(a: &Action, view: &View) -> Option<[i32; 2]> {
    a.id.and_then(|id| view.nodes.get(&id)?.point)
        .or_else(|| Some([a.x?, a.y?]))
        .map(|p| p.map(|v| v.div_euclid(12) * 12 + 6))
}
fn identity(a: &Action, view: &View) -> String {
    let mut action = a.clone();
    action.ms = None;
    if a.op != "scroll" {
        action.steps = None;
    }
    if let Some([x, y]) = location(a, view) {
        action.x = Some(x);
        action.y = Some(y);
    }
    action.to = action.to.map(|p| p.map(|v| v.div_euclid(12)));
    action.id = None;
    action.key = action.key.map(|k| {
        k.to_lowercase()
            .replace("return", "enter")
            .replace("control", "ctrl")
    });
    format!("{action:?}")
}
fn summary(line: &str) -> String {
    let Ok(step) = serde_json::from_str::<serde_json::Value>(line) else {
        return line.into();
    };
    let op = step["op"].as_str().unwrap_or("");
    let value = step["text"]
        .as_str()
        .or_else(|| step["key"].as_str())
        .unwrap_or("");
    format!("{op} {value}").trim().chars().take(140).collect()
}
fn confirmed_step(line: &str, a: &Action, before: &View) -> String {
    let mut detail = summary(line);
    if let Some(node) = a.id.and_then(|id| before.nodes.get(&id)) {
        detail.push_str(&format!(" on {} {}", node.role, node.name));
    }
    detail.chars().take(180).collect()
}
impl Job {
    fn new(goal: String) -> Self {
        Self {
            remaining: VecDeque::new(),
            goal,
            steps: VecDeque::new(),
            failures: VecDeque::new(),
            blocked: HashSet::new(),
            failed_points: Vec::new(),
            stagnant: 0,
            changes: 0,
        }
    }
    fn correct(&mut self, ticket: u64, error: &anyhow::Error) -> Result<()> {
        self.stagnant += 1;
        let detail = format!("Rejected without input: {error:#}");
        keep(&mut self.failures, detail.clone());
        config::trace(
            "invalidCall",
            &json!({"error":detail,"view":ticket,"attempt":self.stagnant}),
        )?;
        ensure!(
            self.stagnant < 3,
            "Three decisions without progress: {detail}"
        );
        Ok(())
    }
    fn reject_verdict(&mut self) {
        keep(
            &mut self.failures,
            "Final state rejected. Recheck the original request against the current view.".into(),
        );
    }
    fn interrupted_plan(&mut self, unissued: &[serde_json::Value]) {
        self.remaining.clear();
        for step in unissued.iter().take(5) {
            if let Some(op) = step["op"].as_str() {
                let detail = step["text"]
                    .as_str()
                    .or_else(|| step["key"].as_str())
                    .unwrap_or("");
                keep(
                    &mut self.remaining,
                    format!("{op} {detail}").trim().to_owned(),
                );
            }
        }
    }
    fn record(
        &mut self,
        entry: (u64, String),
        line: &str,
        result: Result<View>,
    ) -> Result<Option<View>> {
        match result {
            Ok(v) => {
                self.changes += 1;
                self.stagnant = 0;
                if self.steps.len() == 48 {
                    self.steps.pop_front();
                }
                self.steps.push_back(summary(line));
                Ok(Some(v))
            }
            Err(e) => {
                self.blocked.insert(entry);
                self.stagnant += 1;
                keep(&mut self.failures, format!("{e:#} ({})", summary(line)));
                config::trace(
                    "batchAbort",
                    &json!({"action":line,"error":format!("{e:#}")}),
                )?;
                ensure!(
                    self.stagnant < 3,
                    "Stopped after three decisions without progress"
                );
                Ok(None)
            }
        }
    }
}

pub async fn run(
    goal: String,
    target: &mut Target,
    model: &mut Model,
    permit: &crate::authority::Permit,
) -> Result<String> {
    model.reset();
    let mut job = Job::new(goal);

    let mut canvas = target.read().await?.canvas;
    let mut visual = false;
    let mut claims = 0;
    let mut rejected = None;
    let (w, h) = (target.area.w, target.area.h);
    let mut issued = HashSet::new();
    let mut final_batch = false;
    for ticket in 1..=64 {
        ensure!(permit.active(), "Interrupted");
        let submitted = std::mem::take(&mut final_batch);
        let pixels = visual || canvas;
        let turn = tokio::select! {_=permit.retired()=>bail!("Interrupted"),t=model.prepare(submitted,pixels,target.video())=>t?};
        let seen = target.observe(visual).await?;
        canvas = seen.view.canvas;
        let image = seen.dimensions().is_some();
        if pixels != image {
            job.stagnant += 1;
            ensure!(job.stagnant < 3, "Target switched modes repeatedly");
            final_batch = submitted;
            continue;
        }
        let (mut reply, audit) = if submitted {
            (json!({"audit":true}), Some(turn))
        } else {
            let decision = tokio::select! {_=permit.retired()=>bail!("Interrupted"), r=model.decide(turn,&job,ticket,&seen)=>r};
            match decision {
                Ok(reply) => (reply, None),
                Err(e) if crate::model::invalid_call(&e) => {
                    job.correct(ticket, &e)?;
                    continue;
                }
                Err(e) => return Err(e),
            }
        };
        ensure!(permit.active(), "Interrupted");
        if reply["unseen"] == true {
            job.stagnant += 1;
            ensure!(job.stagnant < 3, "No image in model input");
            continue;
        }
        let actions = if submitted {
            Vec::new()
        } else {
            match crate::model::validate_call(
                &mut reply, ticket, image, w, h, &seen.view, &job.goal,
            ) {
                Ok(actions) => actions,
                Err(e) => {
                    job.correct(ticket, &e)?;
                    continue;
                }
            }
        };
        if let Some(s) = reply["feedback"].as_str().filter(|v| !v.is_empty()) {
            config::log("model-feedback", s);
            target.ui.feedback()
        }
        let lines = reply["steps"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if lines.is_empty() && (reply["done"] == true || reply["audit"] == true) {
            if rejected.as_ref() == Some(&seen.view) && !image {
                job.correct(ticket,&anyhow::anyhow!("Same rejected document. Check exact text, whitespace and modified state. Correct the mismatch before done."))?;
                continue;
            }
            let (turn, seen) = if let Some(turn) = audit {
                (turn, seen)
            } else {
                let turn = tokio::select! {_=permit.retired()=>bail!("Interrupted"),t=model.prepare(true,image,target.video())=>t?};
                (turn, target.observe(visual).await?)
            };
            let verdict = tokio::select! {_=permit.retired()=>bail!("Interrupted"), r=model.verify(turn,&job.goal,&seen)=>r?};
            ensure!(permit.active(), "Interrupted");
            if verdict["unseen"] == true {
                job.stagnant += 1;
                ensure!(job.stagnant < 3, "Verifier received no image");
                final_batch = true;
                continue;
            }
            claims += 1;
            let reason = verdict["reason"]
                .as_str()
                .context("Verifier omitted finding")?;
            if verdict["pass"] == true && !reason.trim().is_empty() {
                ensure!(
                    target.matches(&seen).await? && permit.active(),
                    "State changed during verification"
                );
                config::trace(
                    "verified",
                    &json!({"view":ticket,"reason":reason,"confirmed":job.changes}),
                )?;
                return Ok(reason.to_owned());
            }
            ensure!(claims < 2, "Verification failed: {reason}");
            rejected = Some(seen.view);
            job.reject_verdict();
            continue;
        }
        if lines.is_empty() && reply["look"] == true {
            visual = true;
            continue;
        }
        if !target.matches(&seen).await? {
            job.stagnant += 1;
            ensure!(job.stagnant < 3, "Target keeps changing");
            keep(
                &mut job.failures,
                "State changed before input. Reassess.".into(),
            );
            continue;
        }
        let mut current = seen.view;
        visual = image;
        let initial_count = job.changes;
        let mut saved = false;
        job.remaining.clear();
        for (index, a) in actions.iter().enumerate() {
            let encoded = lines[index].to_string();
            let line = encoded.as_str();
            let signature = (state(&current), identity(a, &current));
            let patch =
                a.x.zip(a.y)
                    .and_then(|(x, y)| seen.frame.as_ref().map(|frame| frame.patch([x, y])));
            let dead_pixel = patch.as_ref().is_some_and(|now| {
                job.failed_points
                    .iter()
                    .any(|(action, old)| action == &signature.1 && !old.changed(now))
            });
            let repeated = patch.is_none()
                && (job.blocked.contains(&signature) || !issued.insert(signature.clone()));
            let result = if repeated || dead_pixel {
                Err(anyhow::anyhow!(
                    "Same action and state. Inspect the new view before choosing a different action."
                ))
            } else {
                config::trace(
                    "primitive",
                    &json!({"view":ticket,"index":index,"action":lines[index]}),
                )?;
                target
                    .step(&current, a, &permit.cancelled, seen.frame.as_ref())
                    .await
            };
            if result.is_err()
                && !dead_pixel
                && let Some(patch) = patch
            {
                job.failed_points.push((signature.1.clone(), patch));
            }
            let receipt = confirmed_step(line, a, &current);
            match job.record(signature, line, result)? {
                Some(next) => {
                    if let Some(last) = job.steps.back_mut() {
                        *last = receipt;
                    }
                    saved = crate::target::saved(&current, &next);
                    current = next;
                }
                None => {
                    job.interrupted_plan(&lines[index..]);
                    visual = a.x.is_some() || current.canvas;
                    break;
                }
            }
        }
        canvas = current.canvas;
        final_batch =
            (saved || reply["done"] == true) && job.changes - initial_count == lines.len() as u32;
    }
    bail!("Decision limit reached")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aborted_batch_keeps_intent_without_reusing_handles_or_points() {
        let mut job = Job::new("update".into());
        job.interrupted_plan(&[
            json!({"op":"click","id":18}),
            json!({"op":"type","x":420,"y":999,"text":"heading"}),
        ]);
        assert_eq!(job.remaining, ["click", "type heading"]);
        assert!(job.steps.is_empty());
    }
    #[test]
    fn rollover_distinguishes_controls_without_reusing_ids() {
        let mut r = crate::surface::Registry::default();
        let view = r.update(
            vec![crate::surface::Node {
                key: "a".into(),
                role: "link".into(),
                name: "Documentation".into(),
                flags: String::new(),
                value: String::new(),
                point: Some([10, 10]),
            }],
            false,
        );
        let line = r#"{"op":"click","id":1}"#;
        assert_eq!(
            confirmed_step(line, &Action::parse(line, 50, 50).unwrap(), &view),
            "click on link Documentation"
        );
    }
    #[test]
    fn verifier_cannot_introduce_new_instructions_or_content() {
        let mut job = Job::new("draft".into());
        job.remaining.push_back("finish".into());
        job.reject_verdict();
        assert_eq!(job.remaining, ["finish"]);
        assert_eq!(
            job.failures,
            ["Final state rejected. Recheck the original request against the current view."]
        );
    }
    #[test]
    fn zero_delta_retires_action_and_stops_batch() {
        let mut job = Job::new("update draft".into());
        let v = View::default();
        let sig = |s| {
            (
                state(&v),
                identity(
                    &Action::parse(&json!({"op":"press","key":s}).to_string(), 40, 40).unwrap(),
                    &v,
                ),
            )
        };
        assert!(
            job.record(
                sig("Return"),
                "press Return",
                Err(anyhow::anyhow!("no state delta"))
            )
            .unwrap()
            .is_none()
        );
        assert!(job.blocked.contains(&sig("Enter")));
        assert!(job.steps.is_empty());
    }

    #[test]
    fn dead_click_ignores_jitter_and_irrelevant_payload_fields() {
        let v = View::default();
        let click = |x, steps| {
            identity(
                &Action {
                    op: "click".into(),
                    x: Some(x),
                    y: Some(71),
                    steps,
                    ..Default::default()
                },
                &v,
            )
        };
        assert_eq!(click(65, None), click(67, Some(1)));
        assert_ne!(click(65, None), click(99, None));
    }
    #[test]
    fn rollover_retains_literal_progress_without_expired_controls() {
        let mut job = Job::new("draft".into());
        for i in 0..19 {
            let line = json!({"op":"type","id":i+1,"text":format!("entry-{i}")}).to_string();
            job.record((i, line.clone()), &line, Ok(View::default()))
                .unwrap();
        }
        assert_eq!(job.changes, 19);
        assert!(job.steps.front().unwrap().contains("entry-0"));
        assert!(!job.steps.iter().any(|s| s.contains("id")));
    }
}

#[test]
fn corrections_require_new_ticket_and_keep_goal_without_committing_prefix() {
    let mut job = Job::new("write a note".into());
    let call = |ticket, tail| {
        let mut packet =
            json!({"view":ticket,"done":false,"steps":[{"op":"type","arg":"first"},tail]});
        crate::model::validate_call(
            &mut packet,
            2,
            false,
            500,
            500,
            &View::default(),
            "write a note",
        )
    };
    for (i, tail) in [
        json!({"op":"press","steps":100}),
        json!({"op":"type","arg":"x","ms":2}),
        json!({"op":"press","arg":"Ctrl+"}),
    ]
    .into_iter()
    .enumerate()
    {
        let error = call(2, tail).unwrap_err();
        assert_eq!(job.correct(2, &error).is_ok(), i < 2);
        assert!(job.steps.is_empty() && job.changes == 0 && job.goal == "write a note");
    }
    assert!(call(2, json!({"op":"type","arg":r"one\ntwo"})).is_err());
    assert!(call(2, json!({"op":"type","arg":"one\ntwo"})).is_ok());
    let valid = json!({"op":"press","arg":"Enter"});
    assert!(call(1, valid.clone()).is_err());
    assert_eq!(call(2, valid).unwrap().len(), 2);
}

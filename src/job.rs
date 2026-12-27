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
    for n in view.nodes.values() {
        (&n.role, &n.name, &n.value, &n.flags).hash(&mut h);
    }
    h.finish()
}
fn identity(a: &Action, view: &View) -> String {
    let mut action = a.clone();
    action.ms = None;
    action.id = None;
    action.key = action.key.map(|k| {
        k.to_lowercase()
            .replace("return", "enter")
            .replace("control", "ctrl")
    });
    let target =
        a.id.and_then(|id| view.nodes.get(&id))
            .map(|n| (&n.role, &n.name, n.point));
    format!("{action:?}{target:?}")
}
impl Job {
    fn new(goal: String) -> Self {
        Self {
            remaining: VecDeque::new(),
            goal,
            steps: VecDeque::new(),
            failures: VecDeque::new(),
            blocked: HashSet::new(),
            stagnant: 0,
            changes: 0,
        }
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
                keep(&mut self.steps, line.into());
                Ok(Some(v))
            }
            Err(e) => {
                self.blocked.insert(entry);
                self.stagnant += 1;
                keep(&mut self.failures, format!("{line}: {e:#}"));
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
        let (reply, audit) = if submitted {
            (json!({"audit":true}), Some(turn))
        } else {
            (
                tokio::select! {_=permit.retired()=>bail!("Interrupted"), r=model.decide(turn,&job,ticket,&seen)=>r?},
                None,
            )
        };
        ensure!(permit.active(), "Interrupted");
        if reply["unseen"] == true {
            job.stagnant += 1;
            ensure!(job.stagnant < 3, "No image in model input");
            continue;
        }
        if let Some(s) = reply["feedback"].as_str().filter(|v| !v.is_empty()) {
            config::log("model-feedback", s);
            target.ui.feedback()
        }
        let lines = reply["steps"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let expanded = crate::surface::expand(lines)?;
        let lines = expanded.as_slice();
        if lines.is_empty() && (reply["done"] == true || reply["audit"] == true) {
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
            if verdict["pass"] == true {
                ensure!(
                    target.matches(&seen).await? && permit.active(),
                    "State changed during verification"
                );
                return Ok(reason.to_owned());
            }
            ensure!(claims < 2, "Verification failed: {reason}");
            job.reject_verdict();
            continue;
        }
        if lines.is_empty() && reply["look"] == true {
            ensure!(!image, "No further evidence available");
            visual = true;
            continue;
        }
        ensure!(
            (1..=48).contains(&lines.len()),
            "Missing or oversized action batch"
        );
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
        let allowed: HashSet<_> = current.nodes.keys().copied().collect();
        visual = false;
        let initial_count = job.changes;
        job.remaining.clear();
        for (index, line) in lines.iter().enumerate() {
            let encoded = line.to_string();
            let line = encoded.as_str();
            let a = match Action::parse(line, w, h) {
                Ok(a) => a,
                Err(e) => {
                    job.interrupted_plan(&lines[index + 1..]);
                    job.record((state(&current), line.to_owned()), line, Err(e))?;
                    break;
                }
            };
            let signature = (state(&current), identity(&a, &current));
            ensure!(
                !job.blocked.contains(&signature),
                "Stopped repeated failed action"
            );
            ensure!(
                issued.insert(signature.clone()) || current.canvas,
                "Repeated input cycle"
            );
            let result = if a.id.is_some_and(|id| !allowed.contains(&id)) {
                Err(anyhow::anyhow!("Handle absent from decision view"))
            } else if a.x.is_some() && !image {
                Err(anyhow::anyhow!("Use a visible handle or request look"))
            } else {
                target.step(&current, &a, &permit.cancelled).await
            };
            match job.record(signature, line, result)? {
                Some(next) => current = next,
                None => {
                    job.interrupted_plan(&lines[index + 1..]);
                    visual = true;
                    break;
                }
            }
        }
        canvas = current.canvas;
        final_batch = reply["done"] == true && job.changes - initial_count == lines.len() as u32;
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
}

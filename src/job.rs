use crate::{
    config,
    model::Model,
    surface::{Action, View},
    target::Target,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
};

struct Job {
    goal: String,
    steps: VecDeque<String>,
    failures: VecDeque<String>,
    blocked: HashSet<(u64, String)>,
    remaining: String,
    stagnant: u32,
    changes: u32,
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
        (&n.role, &n.name, &n.value).hash(&mut h);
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
            remaining: goal.clone(),
            goal,
            steps: VecDeque::new(),
            failures: VecDeque::new(),
            blocked: HashSet::new(),
            stagnant: 0,
            changes: 0,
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
    fn request(&self, ticket: u64, view: &View, w: i32, h: i32, image: bool) -> Value {
        let mut data = json!({"view":ticket,"goal":self.goal,"observedChanges":self.changes,"recent":self.steps,"failed":self.failures});
        if self.remaining != self.goal {
            data["remaining"] = json!(self.remaining)
        }
        if image {
            data["imagePixels"] = json!([w, h]);
        }
        if !view.canvas {
            data["untrustedControls"] = json!(view.text());
        }
        data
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
    let mut current = target.read().await?;
    let mut visual = false;
    let mut claims = 0;
    let (w, h) = (target.area.w, target.area.h);
    let mut issued = HashSet::new();
    let mut final_batch = false;
    for ticket in 1..=64 {
        ensure!(permit.active(), "Interrupted");
        let image = visual || current.canvas;
        let context = job.request(ticket, &current, w, h, image);
        let reply = if std::mem::take(&mut final_batch) {
            json!({"audit":true})
        } else {
            let jpeg = if image {
                Some(target.image().await?)
            } else {
                None
            };
            config::trace("observation", &context)?;
            tokio::select! { _=permit.retired()=>bail!("Interrupted"), r=model.ask(context,jpeg,false)=>r? }
        };
        ensure!(permit.active(), "Interrupted");
        if let Some(s) = reply["feedback"].as_str().filter(|v| !v.is_empty()) {
            config::log("model-feedback", s);
            target.ui.feedback()
        }
        if let Some(s) = reply["remaining"].as_str() {
            job.remaining = s.chars().take(300).collect()
        }
        let lines = reply["steps"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let expanded = crate::surface::expand(lines)?;
        let lines = expanded.as_slice();
        if lines.is_empty() && (reply["done"] == true || reply["audit"] == true) {
            claims += 1;
            let final_state = target.read().await?;
            let mut check = json!({"goal":job.goal});
            let picture = if final_state.canvas || visual {
                Some(target.image().await?)
            } else {
                None
            };
            if !final_state.canvas {
                check["untrustedFinalState"] = json!(final_state.text())
            }
            let verdict = tokio::select! { _=permit.retired()=>bail!("Interrupted"), r=model.ask(check,picture,true)=>r? };
            ensure!(permit.active(), "Interrupted");
            let reason = verdict["reason"]
                .as_str()
                .context("Verifier omitted finding")?;
            if verdict["pass"] == true {
                ensure!(
                    state(&target.read().await?) == state(&final_state),
                    "State changed during verification"
                );
                return Ok(reason.to_owned());
            }
            ensure!(claims < 2, "Verification failed: {reason}");
            keep(
                &mut job.failures,
                format!("Verification rejected: {reason}"),
            );
            current = final_state;
            continue;
        }
        if lines.is_empty() && reply["look"] == true {
            ensure!(!image, "No further evidence available");
            visual = true;
            current = target.read().await?;
            continue;
        }
        ensure!(
            (1..=48).contains(&lines.len()),
            "Missing or oversized action batch"
        );
        let fresh = target.read().await?;
        if fresh.nodes != current.nodes {
            current = fresh;
            job.stagnant += 1;
            ensure!(job.stagnant < 3, "Target keeps changing");
            keep(
                &mut job.failures,
                "State changed before input. Reassess.".into(),
            );
            continue;
        }
        let allowed: HashSet<_> = current.nodes.keys().copied().collect();
        visual = false;
        let initial_count = job.changes;
        for line in lines {
            let encoded = line.to_string();
            let line = encoded.as_str();
            let a = match Action::parse(line, w, h) {
                Ok(a) => a,
                Err(e) => {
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
                    current = target.read().await?;
                    visual = true;
                    break;
                }
            }
        }
        final_batch = reply["done"] == true && job.changes - initial_count == lines.len() as u32;
    }
    bail!("Decision limit reached")
}
#[cfg(test)]
mod tests {
    use super::*;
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

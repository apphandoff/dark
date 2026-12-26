use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub key: String,
    pub role: String,
    pub name: String,
    pub value: String,
    pub flags: String,
    pub point: Option<[i32; 2]>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub op: String,
    pub id: Option<u64>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub to: Option<[i32; 2]>,
    pub text: Option<String>,
    pub key: Option<String>,
    pub steps: Option<i32>,
    pub ms: Option<u64>,
}

#[derive(Default)]
pub struct Registry {
    next: u64,
    live: HashMap<String, u64>,
}

#[derive(Debug, Default, Clone)]
pub struct View {
    pub nodes: BTreeMap<u64, Node>,
    pub canvas: bool,
}

impl Registry {
    pub fn update(&mut self, nodes: Vec<Node>, canvas: bool) -> View {
        let mut fresh = HashMap::new();
        let mut controls = BTreeMap::new();
        for node in nodes {
            if node.key.is_empty() || fresh.contains_key(&node.key) {
                continue;
            }
            let id = self.live.remove(&node.key).unwrap_or_else(|| {
                self.next += 1;
                self.next
            });
            fresh.insert(node.key.clone(), id);
            controls.insert(id, node);
        }
        self.live = fresh;
        View {
            nodes: controls,
            canvas,
        }
    }
}

impl View {
    pub fn text(&self) -> String {
        let mut s = String::new();
        for (id, n) in &self.nodes {
            let line = format!("{id} {} {} {}{}\n", n.role, n.name, n.value, n.flags);
            if s.len() + line.len() > 12000 {
                s.push_str("[truncated]");
                break;
            }
            s.push_str(&line);
        }
        s
    }
    pub fn target(&self, a: &Action) -> Result<Option<&Node>> {
        a.id.map(|id| self.nodes.get(&id).context("expired control handle"))
            .transpose()
    }
}

pub fn expand(lines: &[serde_json::Value]) -> Result<Vec<serde_json::Value>> {
    let mut out = Vec::new();
    for step in lines {
        if step["op"] == "series" {
            let values = step["values"].as_array().context("Missing series values")?;
            let key = step["key"]
                .as_str()
                .context("Specify the key after each value")?;
            let id = step["id"]
                .as_u64()
                .context("Series requires an editable control")?;
            ensure!(
                !values.is_empty() && values.len() <= 24 && !key.is_empty(),
                "Invalid series"
            );
            for value in values {
                ensure!(value.is_string(), "Literal values required");
                out.push(serde_json::json!({"op":"type","id":id,"text":value}));
                out.push(serde_json::json!({"op":"press","key":key}));
            }
        } else {
            out.push(step.clone())
        }
        ensure!(out.len() <= 48, "Oversized batch");
    }
    Ok(out)
}
impl Action {
    pub fn parse(s: &str, w: i32, h: i32) -> Result<Self> {
        let a: Self = serde_json::from_str(s)?;
        let point = |[x, y]: [i32; 2]| (0..w).contains(&x) && (0..h).contains(&y);
        ensure!(
            a.x.is_some() == a.y.is_some()
                && a.x.zip(a.y).is_none_or(|(x, y)| point([x, y]))
                && a.to.is_none_or(point),
            "outside target"
        );
        ensure!(a.ms.is_none_or(|ms| ms <= 2000), "invalid duration");
        ensure!(
            a.text.is_some() == (a.op == "type") && a.key.is_some() == (a.op == "press"),
            "separate literal text and keys"
        );
        match a.op.as_str() {
            "type" => ensure!(
                a.text
                    .as_ref()
                    .is_some_and(|s| s.len() <= 4096 && !s.contains(['\r', '\n'])),
                "Use press for control keys"
            ),
            "press" => ensure!(a.id.is_none() && a.x.is_none(), "keys use active field"),
            "drag" | "click" | "double" | "scroll" => ensure!(
                a.id.is_some() != a.x.is_some() && (a.op == "drag") == a.to.is_some(),
                "use one target"
            ),
            _ => bail!("Unknown operation"),
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remounted_handles_expire() {
        let mut r = Registry::default();
        let n = Node {
            key: "a".into(),
            role: "edit".into(),
            name: "label".into(),
            value: "x".into(),
            flags: String::new(),
            point: None,
        };
        let mut a = Action::parse(r#"{"op":"type","id":1,"text":"some words"}"#, 600, 400).unwrap();
        assert_eq!(a.text.as_deref(), Some("some words"));
        for _ in 0..2 {
            assert!(r.update(vec![n.clone()], false).target(&a).is_ok());
        }
        r.update(vec![], false);
        let view = r.update(vec![n], false);
        assert!(view.target(&a).is_err());
        a.id = Some(2);
        assert!(view.target(&a).is_ok());
        assert!(Action::parse(r#"{"op":"drag","x":20,"y":30,"to":[600,200]}"#, 600, 400).is_err());
    }
}

#[test]
fn malformed_key_escapes_do_not_reach_text_fields() {
    assert!(Action::parse(r"type 1 - insert-at-focus hello\x0d", 960, 840).is_err());
}

#[test]
fn repeated_entry_is_one_decision_with_independent_delta_checks() {
    let batch = serde_json::json!([{"op":"series","id":7,"values":["w","x","y","z","aa","bb","cc","dd"],"key":"Enter"}]);
    let out = expand(batch.as_array().unwrap()).unwrap();
    assert_eq!(out.len(), 16);
    assert_eq!(out[0], serde_json::json!({"op":"type","id":7,"text":"w"}));
    assert_eq!(out[15], serde_json::json!({"op":"press","key":"Enter"}));
    assert!(expand(&[serde_json::json!({"op":"series","id":7,"values":["w","x"]})]).is_err());
}

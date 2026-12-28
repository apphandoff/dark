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

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct View {
    pub nodes: BTreeMap<u64, Node>,
    pub canvas: bool,
    pub title: String,
    pub selection: Option<[usize; 2]>,
    pub modified: Option<bool>,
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
            ..Default::default()
        }
    }
}

impl View {
    pub fn text(&self) -> String {
        let mut s = format!(
            "window {:?} selectionUTF16={:?} modified={:?}\n",
            self.title, self.selection, self.modified
        );
        for (id, n) in &self.nodes {
            let line = format!("{id} {} {:?} {:?} {}\n", n.role, n.name, n.value, n.flags);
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
        ensure!(
            a.id != Some(0) && !(a.id.is_some() && a.x.is_some()),
            "use one current target"
        );
        ensure!(
            a.ms.is_none_or(|ms| a.op == "drag" && ms <= 2000),
            "ms only for drag (0..2000)"
        );
        ensure!(
            (a.op == "drag") == a.to.is_some(),
            "to required only for drag"
        );
        ensure!(
            (a.op == "scroll") == a.steps.is_some()
                && a.steps.is_none_or(|n| n != 0 && n.unsigned_abs() <= 100),
            "steps only for scroll (nonzero, up to 100)"
        );
        ensure!(
            a.text.is_some() == (a.op == "type") && a.key.is_some() == (a.op == "press"),
            "separate literal text and keys"
        );
        match a.op.as_str() {
            "type" => ensure!(
                a.x.is_none()
                    && a.text.as_ref().is_some_and(|s| !s.is_empty()
                        && s.len() <= 4096
                        && !s.chars().any(|c| c.is_control() && c != '\n')),
                "type takes literal text at focus, with LF for line breaks"
            ),
            "press" => {
                ensure!(a.x.is_none(), "keys use active control");
                let keys = a
                    .key
                    .as_deref()
                    .unwrap()
                    .split('+')
                    .map(crate::access::virtual_key)
                    .collect::<Result<Vec<_>>>()?;
                let (last, mods) = keys.split_last().context("empty chord")?;
                let modifier = |k: &u16| matches!(*k, 16..=18 | 91 | 92);
                ensure!(
                    !modifier(last)
                        && mods
                            .iter()
                            .enumerate()
                            .all(|(i, k)| modifier(k) && !mods[..i].contains(k)),
                    "expected modifiers and one key"
                );
            }
            "drag" | "click" | "double" | "scroll" => {
                ensure!(a.id.is_some() || a.x.is_some(), "missing target")
            }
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
fn one_action_cannot_issue_two_inputs() {
    for raw in [
        r#"{"op":"type","text":"a","key":"Enter"}"#,
        r#"{"op":"type","text":["a","b"]}"#,
        r#"{"op":"edit","text":"a"}"#,
    ] {
        assert!(Action::parse(raw, 500, 500).is_err())
    }
}

#[test]
fn pointer_input_rejects_even_empty_key() {
    let click = |key: &str| {
        Action::parse(
            &serde_json::json!({"id":56,"op":"click","key":key}).to_string(),
            960,
            840,
        )
    };
    assert!(click("").is_err());
    assert!(click("Return").is_err());
    assert!(Action::parse(r#"{"op":"press","key":""}"#, 960, 840).is_err());
}

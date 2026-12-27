use crate::{
    access::Drag,
    desktop::Area,
    surface::{Action, Node},
};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicBool, Ordering},
};
use tokio::{
    net::TcpStream,
    time::{Duration, Instant, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config, tungstenite::Message,
};

type Point = [i32; 2];

pub struct Browser {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    seq: u64,
    events: usize,
    area: Area,
    scale: f64,
    epoch: u64,
    document: u64,
}

fn valid_page(url: &str) -> bool {
    let Some((port, id)) = url
        .strip_prefix("ws://127.0.0.1:")
        .and_then(|s| s.split_once("/devtools/page/"))
    else {
        return false;
    };
    port.parse::<u16>().is_ok_and(|n| n != 0)
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Browser {
    pub async fn connect(url: &str, area: Area) -> Result<Self> {
        ensure!(valid_page(url), "Expected a loopback page endpoint");
        let (socket, _) = timeout(
            Duration::from_secs(2),
            connect_async_with_config(url, None, true),
        )
        .await??;
        let mut page = Self {
            socket,
            seq: 0,
            events: 0,
            area,
            scale: 1.,
            epoch: 0,
            document: 0,
        };
        page.call("Page.enable", json!({})).await?;
        page.call("Accessibility.enable", json!({})).await?;
        page.call(
            "Emulation.setFocusEmulationEnabled",
            json!({"enabled":true}),
        )
        .await?;
        Ok(page)
    }
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.seq += 1;
        let id = self.seq;
        let message = json!({"id":id,"method":method,"params":params});
        timeout(Duration::from_millis(1500), async {
            self.socket
                .send(Message::Text(message.to_string().into()))
                .await?;
            loop {
                let msg = self.socket.next().await.context("Browser disconnected")??;
                if !msg.is_text() {
                    continue;
                }
                let mut msg: Value = serde_json::from_slice(&msg.into_data())?;
                if msg["method"] == "Page.frameNavigated"
                    && msg["params"]["frame"]["parentId"].is_null()
                {
                    self.epoch += 1;
                }
                if msg["id"].as_u64() != Some(id) {
                    continue;
                }
                if let Some(e) = msg.get("error") {
                    bail!("Browser {method}: {}", e["message"])
                }
                if method.starts_with("Input.dispatch") {
                    self.events += 1;
                }
                return Ok(msg["result"].take());
            }
        })
        .await
        .context("Browser command timeout")?
    }
    pub async fn snapshot(&mut self) -> Result<(Vec<Node>, bool)> {
        let metrics = self.call("Page.getLayoutMetrics", json!({})).await?;
        let viewport = &metrics["cssVisualViewport"];
        let w = viewport["clientWidth"].as_f64().context("No page width")?;
        let h = viewport["clientHeight"]
            .as_f64()
            .context("No page height")?;
        ensure!(w > 0. && h > 0., "Empty page");
        self.scale = (self.area.w as f64 / w).min(self.area.h as f64 / h);
        let epoch = self.epoch;
        let dom = self
            .call("DOMSnapshot.captureSnapshot", json!({"computedStyles":[]}))
            .await?;
        let ax = self.call("Accessibility.getFullAXTree", json!({})).await?;
        ensure!(self.epoch == epoch, "Navigation during snapshot");
        let doc = &dom["documents"][0];
        self.document = doc["nodes"]["backendNodeId"][0]
            .as_u64()
            .context("No page document")?;
        let origin = [
            viewport["pageX"].as_f64().unwrap_or(0.),
            viewport["pageY"].as_f64().unwrap_or(0.),
        ];
        read_nodes(&dom, &ax, self.area, self.scale, origin, epoch)
    }
    async fn mouse(&mut self, kind: &str, point: Point, count: u32, steps: i32) -> Result<()> {
        let [x, y] = point;
        ensure!(
            x >= 0 && y >= 0 && x < self.area.w && y < self.area.h,
            "Point outside page"
        );
        let mut m = json!({"type":kind,"x":x as f64/self.scale,"y":y as f64/self.scale});
        if steps != 0 {
            m["deltaY"] = json!(-120. * steps as f64);
            m["deltaX"] = json!(0);
        } else if count > 0 {
            m["button"] = json!("left");
            m["buttons"] = json!(u32::from(kind != "mouseReleased"));
            if kind != "mouseMoved" {
                m["clickCount"] = json!(count);
            }
        }
        self.call("Input.dispatchMouseEvent", m).await?;
        Ok(())
    }
    async fn gesture(
        &mut self,
        point: Point,
        end: Option<Point>,
        ms: u64,
        double: bool,
        cancel: &AtomicBool,
    ) -> Result<()> {
        if let Some([x, y]) = end {
            ensure!(
                x >= 0 && y >= 0 && x < self.area.w && y < self.area.h,
                "End outside page"
            );
        }
        self.mouse("mouseMoved", point, 0, 0).await?;
        for count in 1..=if double { 2 } else { 1 } {
            running(cancel)?;
            let mut last = point;
            let result = async {
                let start = Instant::now();
                self.mouse("mousePressed", point, count, 0).await?;
                if let Some(end) = end {
                    let mut drag = Drag::new(point, end, ms);
                    while let Some(due) = drag.due() {
                        running(cancel)?;
                        if start.elapsed() < due {
                            tokio::time::sleep_until(start + due).await;
                        }
                        running(cancel)?;
                        let next = drag.sample(start.elapsed());
                        self.mouse("mouseMoved", next, count, 0).await?;
                        last = next;
                    }
                }
                Ok::<_, anyhow::Error>(())
            }
            .await;
            self.mouse("mouseReleased", last, count, 0)
                .await
                .context("Mouse release failed")?;
            result?;
        }
        Ok(())
    }
    async fn key(&mut self, key: &str, modifiers: u8, text: Option<&str>) -> Result<()> {
        let mut p = key_data(key, modifiers, text)?;
        let result = self.call("Input.dispatchKeyEvent", p.clone()).await;
        p.as_object_mut().unwrap().remove("text");
        p["type"] = json!("keyUp");
        self.call("Input.dispatchKeyEvent", p).await?;
        result?;
        Ok(())
    }
    async fn chord(&mut self, name: &str) -> Result<()> {
        let mut parts = name.split('+').rev();
        let key = parts.next().context("Missing key")?;
        let mut flags = 0;
        for m in parts {
            flags |= match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "control_l" | "control_r" => 2,
                "shift" | "shift_l" | "shift_r" => 8,
                "alt" | "alt_l" | "alt_r" => 1,
                "win" | "meta" | "super" | "super_l" | "super_r" | "meta_l" | "meta_r" => 4,
                _ => bail!("Unknown chord modifier"),
            }
        }
        self.key(key, flags, None).await
    }
    pub async fn dispatch(
        &mut self,
        a: &Action,
        node: Option<&Node>,
        cancelled: &AtomicBool,
    ) -> Result<()> {
        self.events = 0;
        self.send(a, node, cancelled)
            .await
            .with_context(|| format!("events_applied={}", self.events))
    }
    async fn send(
        &mut self,
        a: &Action,
        node: Option<&Node>,
        cancelled: &AtomicBool,
    ) -> Result<()> {
        running(cancelled)?;
        if let Some(n) = node {
            ensure!(
                n.key
                    .starts_with(&format!("{}:{}:", self.epoch, self.document)),
                "Previous document"
            );
        }
        ensure!(a.id.is_none() || node.is_some(), "Expired control");
        let point = || match node {
            Some(n) => n.point.context("Control outside viewport"),
            None => a.x.zip(a.y).map(|(x, y)| [x, y]).context("Missing point"),
        };
        match a.op.as_str() {
            "click" | "double" | "drag" => {
                let end = if a.op == "drag" {
                    Some(a.to.context("Missing destination")?)
                } else {
                    None
                };
                self.gesture(
                    point()?,
                    end,
                    a.ms.unwrap_or(0).min(10000),
                    a.op == "double",
                    cancelled,
                )
                .await
            }
            "move" => self.mouse("mouseMoved", point()?, 0, 0).await,
            "scroll" => {
                self.mouse(
                    "mouseWheel",
                    point().unwrap_or([self.area.w / 2, self.area.h / 2]),
                    0,
                    a.steps.filter(|s| *s != 0).context("Missing wheel steps")?,
                )
                .await
            }
            "press" => {
                ensure!(
                    node.is_none_or(|n| n.flags.split_whitespace().any(|s| s == "focused=true")),
                    "Key target lost focus"
                );
                self.chord(a.key.as_deref().context("Missing key")?).await
            }
            "type" => {
                let text = a.text.as_deref().context("Missing text")?;
                if node.is_some() || a.x.is_some() {
                    let p = point()?;
                    if let Some(n) = node {
                        ensure!(
                            matches!(
                                n.role.as_str(),
                                "textbox" | "searchbox" | "combobox" | "spinbutton"
                            ),
                            "Control does not accept text"
                        );
                    }
                    self.gesture(p, None, 0, false, cancelled).await?;
                    if node.is_some() {
                        running(cancelled)?;
                        self.chord("Ctrl+a").await?;
                        if text.is_empty() {
                            running(cancelled)?;
                            return self.chord("Backspace").await;
                        }
                    }
                }
                for c in text.replace("\r\n", "\n").chars() {
                    running(cancelled)?;
                    if matches!(c, '\n' | '\r') {
                        self.chord("Enter").await?
                    } else if c == '\t' {
                        self.chord("Tab").await?
                    } else {
                        let ch = c.to_string();
                        self.key(&ch, if c.is_ascii_uppercase() { 8 } else { 0 }, Some(&ch))
                            .await?;
                    }
                }
                Ok(())
            }
            _ => bail!("Unsupported page action"),
        }
    }
}

fn running(cancelled: &AtomicBool) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Acquire), "Action interrupted");
    Ok(())
}
fn key_data(key: &str, flags: u8, text: Option<&str>) -> Result<Value> {
    let lower = key.to_ascii_lowercase();
    let (name, code, vk) = match lower.as_str() {
        "enter" | "return" | "\r" | "\n" => ("Enter", "Enter", 13),
        "escape" | "esc" => ("Escape", "Escape", 27),
        "backspace" | "back_space" => ("Backspace", "Backspace", 8),
        "delete" | "del" => ("Delete", "Delete", 46),
        "tab" => ("Tab", "Tab", 9),
        " " | "space" => (" ", "Space", 32),
        "left" | "arrowleft" => ("ArrowLeft", "ArrowLeft", 37),
        "up" | "arrowup" => ("ArrowUp", "ArrowUp", 38),
        "right" | "arrowright" => ("ArrowRight", "ArrowRight", 39),
        "down" | "arrowdown" => ("ArrowDown", "ArrowDown", 40),
        "pgup" | "pageup" => ("PageUp", "PageUp", 33),
        "pgdn" | "pagedown" => ("PageDown", "PageDown", 34),
        "end" => ("End", "End", 35),
        "home" => ("Home", "Home", 36),
        _ if key.chars().count() == 1 => (key, "", 0),
        _ => bail!("Unsupported page key"),
    };
    let mut code = code.to_string();
    let mut vk = vk;
    let mut name = name.to_string();
    if vk == 0 && key.is_ascii() {
        let upper = key.to_ascii_uppercase();
        let c = upper.as_bytes()[0];
        if c.is_ascii_alphabetic() {
            vk = c as i32;
            code = format!("Key{upper}");
            name = if flags & 8 != 0 { upper } else { lower };
        } else if c.is_ascii_digit() {
            vk = c as i32;
            code = format!("Digit{key}");
        }
    }
    let printable = flags & 7 == 0 && name.chars().count() == 1;
    let text = text.or(if printable {
        Some(name.as_str())
    } else if vk == 13 {
        Some("\r")
    } else {
        None
    });
    let mut p = json!({"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":flags,"type":if text.is_some(){"keyDown"}else{"rawKeyDown"}});
    if let Some(t) = text {
        p["text"] = json!(t)
    }
    Ok(p)
}

fn read_nodes(
    dom: &Value,
    ax: &Value,
    area: Area,
    scale: f64,
    origin: [f64; 2],
    epoch: u64,
) -> Result<(Vec<Node>, bool)> {
    let doc = &dom["documents"][0];
    let tree = &doc["nodes"];
    let ids = tree["backendNodeId"]
        .as_array()
        .context("No DOM node IDs")?;
    let document = ids.first().and_then(Value::as_u64).context("No document")?;
    let layout = &doc["layout"];
    let strings = dom["strings"].as_array().context("No DOM strings")?;
    let string = |v: &Value| {
        v.as_u64()
            .and_then(|n| strings.get(n as usize))
            .and_then(Value::as_str)
            .unwrap_or("")
    };
    let css = area.w as f64 / scale;
    let factor = layout["nodeIndex"]
        .as_array()
        .and_then(|idx| idx.iter().position(|v| v == 0))
        .and_then(|i| layout["bounds"][i][2].as_f64())
        .map_or(scale, |root| {
            if (root - area.w as f64).abs() < (root - css).abs() {
                1.
            } else {
                scale
            }
        });
    let origin = origin.map(|v| v * scale / factor);
    let scale = factor;
    let mut visible = HashMap::new();
    let mut labels = HashMap::<u64, String>::new();
    let mut visual = false;
    for (i, node) in layout["nodeIndex"]
        .as_array()
        .context("No layout")?
        .iter()
        .enumerate()
    {
        let Some(n) = node.as_u64().map(|i| i as usize) else {
            continue;
        };
        let Some(id) = ids.get(n).and_then(Value::as_u64) else {
            continue;
        };
        let b = &layout["bounds"][i];
        let l = (b[0].as_f64().unwrap_or(0.) - origin[0]) * scale;
        let t = (b[1].as_f64().unwrap_or(0.) - origin[1]) * scale;
        let r = (l + b[2].as_f64().unwrap_or(0.) * scale).min(area.w as f64);
        let d = (t + b[3].as_f64().unwrap_or(0.) * scale).min(area.h as f64);
        let (l, t) = (l.max(0.), t.max(0.));
        if r <= l || d <= t {
            continue;
        }
        let tag = string(&tree["nodeName"][n]);
        if matches!(tag, "CANVAS" | "VIDEO" | "SVG" | "svg")
            && (r - l) * (d - t) >= 0.40 * area.w as f64 * area.h as f64
        {
            visual = true
        }
        if tag == "#text" {
            let text = string(&tree["nodeValue"][n]).trim();
            let mut child = n;
            for _ in 0..2 {
                let Some(parent) = tree["parentIndex"][child].as_u64() else {
                    break;
                };
                let label = labels.entry(parent).or_default();
                if label.len() < 160 {
                    if !label.is_empty() {
                        label.push(' ')
                    }
                    label.extend(text.chars().take(160));
                }
                child = parent as usize;
            }
        }
        visible.insert(id, (n, [((l + r) / 2.) as i32, ((t + d) / 2.) as i32]));
    }
    let mut nodes = Vec::new();
    let mut seen = HashSet::new();
    for item in ax["nodes"].as_array().context("No accessibility data")? {
        if item["ignored"] == true {
            continue;
        }
        let Some(id) = item["backendDOMNodeId"].as_u64() else {
            continue;
        };
        let Some(&(n, center)) = visible.get(&id) else {
            continue;
        };
        let role = item["role"]["value"].as_str().unwrap_or("");
        let actionable = matches!(
            role,
            "checkbox"
                | "textbox"
                | "searchbox"
                | "combobox"
                | "spinbutton"
                | "radio"
                | "button"
                | "link"
                | "switch"
                | "tab"
                | "option"
                | "slider"
                | "menuitem"
                | "menuitemcheckbox"
                | "menuitemradio"
                | "treeitem"
                | "listbox"
                | "DisclosureTriangle"
        );
        if !actionable && !matches!(role, "heading" | "StaticText" | "status" | "alert") {
            continue;
        }
        let property = |key: &str| {
            item["properties"]
                .as_array()
                .and_then(|props| props.iter().find(|p| p["name"] == key))
                .map(|p| &p["value"]["value"])
        };
        let attr = |key: &str| {
            tree["attributes"][n]
                .as_array()
                .and_then(|kvs| {
                    kvs.chunks_exact(2)
                        .find(|kv| string(&kv[0]) == key)
                        .map(|kv| string(&kv[1]))
                })
                .unwrap_or("")
        };
        let mut name = item["name"]["value"].as_str().unwrap_or("").trim();
        if name.is_empty() {
            name = attr("placeholder")
        }
        if name.is_empty() {
            name = attr("title")
        }
        if name.is_empty() && actionable {
            name = tree["parentIndex"][n]
                .as_u64()
                .and_then(|p| labels.get(&p))
                .map_or("", String::as_str)
        }
        if !actionable && name.is_empty() {
            continue;
        }
        if role == "StaticText" && seen.contains(name) {
            continue;
        }
        seen.insert(name.to_owned());
        let value: String = if attr("type").eq_ignore_ascii_case("password") {
            String::new()
        } else {
            item["value"]["value"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(4096)
                .collect()
        };
        let mut flags = String::new();
        for prop in [
            "checked", "selected", "pressed", "expanded", "focused", "disabled",
        ] {
            if let Some(v) = property(prop) {
                if !flags.is_empty() || !value.is_empty() {
                    flags.push(' ')
                }
                flags.push_str(prop);
                flags.push('=');
                flags.push_str(
                    v.as_str()
                        .unwrap_or(if v == true { "true" } else { "false" }),
                );
            }
        }
        let enabled = property("disabled") != Some(&Value::Bool(true));
        nodes.push(Node {
            key: format!("{epoch}:{document}:{id}"),
            role: role.into(),
            name: name.chars().take(160).collect(),
            value,
            flags,
            point: (enabled && actionable).then_some(center),
        });
    }
    nodes.sort_by_key(|n| n.point.is_none());
    Ok((nodes, visual))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_binding_and_key_translation() {
        assert!(valid_page("ws://127.0.0.1:3210/devtools/page/abc-123"));
        for url in [
            "ws://127.0.0.1:0/devtools/page/abc",
            "ws://127.0.0.1:123/devtools/browser/abc",
            "ws://127.0.0.1:123/devtools/page/a?b",
            "ws://example.org:12/devtools/page/abc",
        ] {
            assert!(!valid_page(url));
        }
        let select = key_data("A", 2, None).unwrap();
        assert_eq!(select["modifiers"], 2);
        assert_eq!(select["code"], "KeyA");
        assert!(select.get("text").is_none());
        assert_eq!(key_data("Return", 0, None).unwrap()["text"], "\r");
        assert_eq!(
            key_data("Esc", 0, None).unwrap()["windowsVirtualKeyCode"],
            27
        );
        assert_eq!(key_data("R", 8, Some("R")).unwrap()["text"], "R");
    }

    #[test]
    fn bounds_and_labels_follow_document_identity() {
        let mut dom = json!({"strings":["#document","INPUT","placeholder","Search","DIV","#text","Blue section","CANVAS"],"documents":[{"nodes":{"backendNodeId":[1,2,3,4,5,6],"parentIndex":[-1,0,0,2,2,0],"nodeName":[0,1,4,1,5,7],"nodeValue":[0,0,0,0,6,0],"attributes":[[],[2,3],[],[],[],[]]},"layout":{"nodeIndex":[1,3,4,5],"bounds":[[10,20,30,10],[10,35,10,10],[24,35,40,10],[0,15,100,80]]}}]});
        let ax = json!({"nodes":[{"backendDOMNodeId":2,"role":{"value":"textbox"},"value":{"value":"found"}},{"backendDOMNodeId":4,"role":{"value":"checkbox"},"properties":[{"name":"checked","value":{"value":"true"}}]}]});
        let area = Area {
            x: 210,
            y: 100,
            w: 200,
            h: 200,
        };
        let inspect =
            |dom: &Value, epoch| read_nodes(dom, &ax, area, 2., [0., 15.], epoch).unwrap();
        let (before, canvas) = inspect(&dom, 0);
        assert!(canvas);
        assert_eq!(before[0].name, "Search");
        assert_eq!(before[0].value, "found");
        assert_eq!(before[0].point, Some([50, 20]));
        assert_eq!(before[1].name, "Blue section");
        assert_eq!(before[1].flags, "checked=true");
        assert_eq!(before[1].key, inspect(&dom, 0).0[1].key);
        assert_ne!(before[1].key, inspect(&dom, 1).0[1].key);
        dom["documents"][0]["nodes"]["backendNodeId"][3] = json!(22);
        assert_eq!(inspect(&dom, 0).0.len(), 1);
    }

    #[tokio::test]
    async fn cancellation_mid_drag_releases_on_the_same_socket() {
        interrupted_drag(false).await
    }

    #[tokio::test]
    async fn failed_move_counts_only_accepted_events_and_releases_at_last_contact() {
        interrupted_drag(true).await
    }

    async fn interrupted_drag(reject_move: bool) {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let url = format!("ws://{}/devtools/page/abc", listener.local_addr().unwrap());
        let cancel = AtomicBool::new(false);
        let peer = async {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let mut events = Vec::new();
            while let Some(Ok(msg)) = socket.next().await {
                let msg: Value = serde_json::from_slice(&msg.into_data()).unwrap();
                let mut response = json!({"id":msg["id"],"result":{}});
                if msg["method"] == "Input.dispatchMouseEvent" {
                    let kind = msg["params"]["type"].as_str().unwrap();
                    if !reject_move && kind == "mousePressed" {
                        cancel.store(true, Ordering::Release)
                    }
                    if reject_move && kind == "mouseMoved" && msg["params"]["buttons"] == 1 {
                        response = json!({"id":msg["id"],"error":{"message":"move rejected"}})
                    }
                    if kind == "mouseReleased" {
                        assert_eq!(msg["params"]["x"], 5.0);
                        assert_eq!(msg["params"]["y"], 5.0);
                    }
                    events.push(kind.to_owned());
                }
                socket
                    .send(Message::Text(response.to_string().into()))
                    .await
                    .unwrap();
                if events.last().is_some_and(|kind| kind == "mouseReleased") {
                    break;
                }
            }
            if reject_move {
                assert_eq!(
                    events,
                    ["mouseMoved", "mousePressed", "mouseMoved", "mouseReleased"]
                );
            } else {
                assert_eq!(events, ["mouseMoved", "mousePressed", "mouseReleased"]);
            }
        };
        let hand = async {
            let mut browser = Browser::connect(
                &url,
                Area {
                    x: 0,
                    y: 0,
                    w: 200,
                    h: 200,
                },
            )
            .await
            .unwrap();
            let drag = Action {
                op: "drag".into(),
                x: Some(5),
                y: Some(5),
                to: Some([110, 110]),
                ..Default::default()
            };
            let e = browser.dispatch(&drag, None, &cancel).await.unwrap_err();
            assert!(e.to_string().contains("events_applied=3"), "{e:#}");
        };
        tokio::join!(peer, hand);
    }
}

#[test]
fn device_layout_is_not_scaled_twice() {
    let dom = json!({"strings":["#document","INPUT"],"documents":[{"nodes":{"backendNodeId":[1,2],"parentIndex":[-1,0],"nodeName":[0,1],"nodeValue":[0,0],"attributes":[[],[]]},"layout":{"nodeIndex":[0,1],"bounds":[[0,0,960,840],[136,163,688,82]]}}]});
    let ax = json!({"nodes":[{"backendDOMNodeId":2,"role":{"value":"textbox"}}]});
    let area = Area {
        x: 0,
        y: 160,
        w: 960,
        h: 840,
    };
    let (v, _) = read_nodes(&dom, &ax, area, 1.25, [0., 0.], 0).unwrap();
    assert_eq!(v[0].point, Some([480, 204]));
}

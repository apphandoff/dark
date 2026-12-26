use crate::config::Key;
const URL: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::{
    net::TcpStream,
    time::{Duration, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Error, Message, client::IntoClientRequest, http::HeaderValue},
};

use anyhow::{Context, Result};
#[derive(Debug)]
pub struct Fault {
    pub kind: &'static str,
    code: u16,
    reason: String,
}
impl Fault {
    pub fn maintenance() -> Self {
        Self::remote(1012, "server maintenance (GoAway)")
    }
    fn remote(code: u16, reason: &str) -> Self {
        let l = reason.to_lowercase();
        let has = |terms: &[&str]| terms.iter().any(|s| l.contains(s));
        let kind = if code == 429
            || has(&[
                "quota",
                "429",
                "resource_exhausted",
                "resource exhausted",
                "rate limit",
            ]) {
            "quota"
        } else if has(&["resum", "session handle", "already_exists"]) {
            "resume"
        } else if code == 401
            || has(&[
                "api key",
                "invalid key",
                "expired credential",
                "invalid credential",
                "api_key",
                "unauthenticated",
                "credential",
                "api-key",
            ])
        {
            "authentication"
        } else if matches!(code, 503 | 1012 | 1013)
            || has(&[
                "maintenance",
                "goaway",
                "unavailable",
                "inactivity",
                "maximum duration",
                "deadline_exceeded",
            ])
        {
            "maintenance"
        } else if code == 403 || has(&["permission_denied", "permission denied"]) {
            "authentication"
        } else if matches!(code, 400 | 404 | 1007 | 1008)
            || has(&["invalid_argument", "invalid argument"])
        {
            "setup"
        } else {
            "transport"
        };
        let reason = if has(&[
            "audio/",
            "data:",
            "\"data\"",
            "token",
            "bearer",
            "handle",
            "authorization",
            "key=",
            "\"args\"",
        ]) {
            "[redacted]"
        } else {
            reason
        };
        Self {
            kind,
            code,
            reason: reason.chars().take(360).collect(),
        }
    }
}
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} code={} reason={}", self.kind, self.code, self.reason)
    }
}
impl std::error::Error for Fault {}
type Stream = WebSocketStream<MaybeTlsStream<TcpStream>>;
pub struct Socket(pub Writer, pub Reader);
pub struct Writer(futures_util::stream::SplitSink<Stream, Message>);
pub struct Reader(futures_util::stream::SplitStream<Stream>);
impl Socket {
    pub async fn open(key: &Key, setup: Value) -> Result<Self> {
        let mut req = URL.into_client_request()?;
        let mut header = HeaderValue::from_str(key.value())
            .map_err(|_| Fault::remote(401, "invalid credential format"))?;
        header.set_sensitive(true);
        req.headers_mut().insert("x-goog-api-key", header);

        let at = tokio::time::Instant::now();
        let (ws, _) = match timeout(
            Duration::from_secs(20),
            connect_async_with_config(req, None, true),
        )
        .await
        .context("WebSocket handshake timeout")?
        {
            Ok(v) => v,
            Err(Error::Http(r)) => {
                return Err(Fault::remote(
                    r.status().as_u16(),
                    r.status().canonical_reason().unwrap_or(""),
                )
                .into());
            }
            Err(e) => return Err(e).context("WebSocket handshake"),
        };
        crate::config::log(
            "connection",
            format!(
                "WebSocket connected handshake_ms={}",
                at.elapsed().as_millis()
            ),
        );
        let (sink, rx) = ws.split();
        let mut socket = Self(Writer(sink), Reader(rx));
        socket.0.send(setup).await.context("setup upload")?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let (_, v) = tokio::time::timeout_at(deadline, socket.1.read())
                .await
                .context("waiting for setupComplete")??;
            if v.get("setupComplete").is_some() {
                return Ok(socket);
            }
        }
    }
    pub async fn close(mut self) {
        let _ = timeout(Duration::from_millis(350), self.0.0.close()).await;
    }
}
impl Writer {
    pub async fn send_timed(&mut self, msg: Value, limit: Duration) -> Result<bool> {
        match timeout(limit, self.0.send(Message::Text(msg.to_string().into()))).await {
            Ok(Ok(())) => Ok(true),
            Ok(Err(e)) => Err(e).context("WebSocket send"),
            Err(_) => Ok(false),
        }
    }
    pub async fn ping(&mut self) -> Result<()> {
        timeout(
            Duration::from_millis(150),
            self.0.send(Message::Ping(Default::default())),
        )
        .await
        .context("WebSocket ping timeout")?
        .context("WebSocket ping")
    }
    pub async fn send(&mut self, msg: Value) -> Result<()> {
        timeout(
            Duration::from_secs(8),
            self.0.send(Message::Text(msg.to_string().into())),
        )
        .await
        .context("WebSocket write timeout")?
        .context("WebSocket send")?;
        Ok(())
    }
}
impl Reader {
    pub async fn read(&mut self) -> Result<(tokio::time::Instant, Value)> {
        loop {
            let Some(message) = self.0.next().await else {
                anyhow::bail!("WebSocket EOF without close frame");
            };
            let received = tokio::time::Instant::now();
            let msg = message.context("WebSocket receive")?;
            let v: Value = match msg {
                Message::Pong(_) | Message::Ping(_) => return Ok((received, Value::Null)),
                Message::Close(Some(c)) => {
                    return Err(Fault::remote(c.code.into(), &c.reason)).context("WebSocket close");
                }
                Message::Close(None) => anyhow::bail!("WebSocket close without code"),
                Message::Text(_) | Message::Binary(_) => {
                    serde_json::from_slice(&msg.into_data()).context("WebSocket JSON")?
                }
                _ => continue,
            };
            if let Some(error) = v.get("error") {
                return Err(Fault::remote(
                    error["code"].as_u64().unwrap_or(0) as u16,
                    error["message"].as_str().unwrap_or(""),
                )
                .into());
            }
            return Ok((received, v));
        }
    }
}

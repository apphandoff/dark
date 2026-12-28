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
pub struct Writer(futures_util::stream::SplitSink<Stream, Message>, u32);
pub struct Reader(futures_util::stream::SplitStream<Stream>, u32);
impl Socket {
    pub async fn open(key: &Key, setup: Value) -> Result<Self> {
        let mut req = URL.into_client_request()?;
        let mut header = HeaderValue::from_str(key.value())
            .map_err(|_| Fault::remote(401, "invalid credential format"))?;
        header.set_sensitive(true);
        req.headers_mut().insert("x-goog-api-key", header);

        let at = tokio::time::Instant::now();
        let (ws, _) = match timeout(
            Duration::from_secs(6),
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
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let session = if crate::config::tracing()
            && setup["setup"].get("inputAudioTranscription").is_none()
        {
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        } else {
            0
        };
        let mut socket = Self(Writer(sink, session), Reader(rx, session));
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
}
impl Writer {
    pub async fn barrier(&mut self) -> Result<()> {
        timeout(
            Duration::from_secs(2),
            self.0.send(Message::Ping(b"frame".as_slice().into())),
        )
        .await??;
        Ok(())
    }
    pub async fn send_timed(&mut self, msg: Value, limit: Duration) -> Result<bool> {
        anyhow::ensure!(self.1 == 0, "Audio is restricted to the voice stream");
        match timeout(limit, self.0.send(Message::Text(msg.to_string().into()))).await {
            Ok(Ok(())) => Ok(true),
            Ok(Err(e)) => Err(e).context("WebSocket send"),
            Err(_) => Ok(false),
        }
    }
    pub async fn send(&mut self, msg: Value) -> Result<()> {
        anyhow::ensure!(
            self.1 == 0
                || msg.get("realtimeInput").is_none()
                || msg["realtimeInput"]["video"].is_object()
                || msg["realtimeInput"]["text"].is_string(),
            "Audio is restricted to the voice stream"
        );
        timeout(
            Duration::from_secs(8),
            self.0.send(Message::Text(msg.to_string().into())),
        )
        .await
        .context("WebSocket write timeout")?
        .context("WebSocket send")?;
        if self.1 != 0 {
            crate::config::packet(self.1, "out", &msg)?;
        }
        Ok(())
    }
}
impl Reader {
    pub async fn read(&mut self) -> Result<(tokio::time::Instant, Value)> {
        loop {
            let Some(message) = self.0.next().await else {
                return Err(Error::ConnectionClosed).context("WebSocket EOF without close frame");
            };
            let received = tokio::time::Instant::now();
            let msg = message.context("WebSocket receive")?;
            let v: Value = match msg {
                Message::Pong(b) if b.as_ref() == b"frame" => {
                    return Ok((received, serde_json::json!({"frameAck":true})));
                }
                Message::Pong(_) | Message::Ping(_) => return Ok((received, Value::Null)),
                Message::Close(Some(c)) => {
                    return Err(Fault::remote(c.code.into(), &c.reason)).context("WebSocket close");
                }
                Message::Close(None) => {
                    return Err(Error::ConnectionClosed).context("WebSocket close without code");
                }
                Message::Text(_) | Message::Binary(_) => {
                    serde_json::from_slice(&msg.into_data()).context("WebSocket JSON")?
                }
                _ => continue,
            };
            if self.1 != 0 {
                if v["serverContent"]["modelTurn"]["parts"]
                    .as_array()
                    .is_some_and(|ps| {
                        ps.iter().any(|p| {
                            p["inlineData"]["mimeType"]
                                .as_str()
                                .is_some_and(|t| t.starts_with("audio/"))
                        })
                    })
                {
                    crate::config::packet(self.1, "audioOutput", &Value::Null)?;
                }
                for field in ["toolCall", "usageMetadata"] {
                    if let Some(data) = v.get(field) {
                        crate::config::packet(self.1, field, data)?;
                    }
                }
            }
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

use crate::{
    transport::{Reader, Socket, Writer},
    vision::Sample,
};
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Duration, Instant, sleep_until},
};

pub const CADENCE: Duration = Duration::from_millis(500);
type Command = (Option<Sample>, Value, oneshot::Sender<Result<()>>);
pub struct Live {
    tx: mpsc::Sender<Command>,
    pub reader: Reader,
    monitor: watch::Receiver<Option<Sample>>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.task.abort();
    }
}
async fn update(writer: &mut Writer, prior: &mut Option<Sample>, sample: Sample) -> Result<()> {
    if prior
        .as_ref()
        .is_some_and(|p| p.at >= sample.at || !p.changed(&sample))
    {
        return Ok(());
    }
    let data = STANDARD.encode(sample.jpeg()?);
    writer
        .send(json!({"realtimeInput":{"video":{"mimeType":"image/jpeg","data":data}}}))
        .await?;
    *prior = Some(sample);
    Ok(())
}
impl Live {
    pub fn start(
        socket: Socket,
        mut feed: watch::Receiver<Option<Sample>>,
        continuous: bool,
    ) -> Self {
        let (tx, mut commands) = mpsc::channel::<Command>(1);
        let Socket(mut writer, reader) = socket;
        let monitor = feed.clone();
        let task = tokio::spawn(async move {
            let mut prior = None;
            let mut next = Instant::now();
            loop {
                tokio::select! {
                    biased;
                    request=commands.recv()=>{
                        let Some((sample,msg,reply))=request else{break};
                        let sent=async{
                            if let Some(sample)=sample{
                                update(&mut writer,&mut prior,sample).await?;
                                next=Instant::now()+CADENCE;
                            }
                            if msg.is_null(){writer.barrier().await?;}else{writer.send(msg).await?;}
                            Ok(())
                        }.await;
                        let failed=sent.is_err();
                        let _=reply.send(sent);
                        if failed {break}
                    }
                    ready=async{sleep_until(next).await;feed.changed().await},if continuous && prior.is_some()=>{
                        if ready.is_err(){break}
                        let current=feed.borrow_and_update().clone();
                        if let Some(sample)=current{
                            if let Err(e)=update(&mut writer,&mut prior,sample).await{
                                crate::config::log("video",e);
                                break;
                            }
                        }
                        next=Instant::now()+CADENCE;
                    }
                }
            }
        });
        Self {
            tx,
            reader,
            task,
            monitor,
        }
    }
    pub async fn check_stream(&mut self, frame: &Sample, until: Instant) -> Result<()> {
        while Instant::now() < until {
            match tokio::time::timeout_at(until, self.monitor.changed()).await {
                Ok(updated) => {
                    updated.context("Window stream stopped")?;
                    if let Some(current) = self.monitor.borrow_and_update().as_ref() {
                        anyhow::ensure!(
                            current.at <= frame.at || !current.changed(frame),
                            "Window changed during video startup"
                        );
                    }
                }
                Err(_) => break,
            }
        }
        Ok(())
    }
    pub async fn prime(&mut self, frame: Option<Sample>) -> Result<Instant> {
        self.send(frame, Value::Null).await?;
        let uploaded = Instant::now();
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let (_, msg) = tokio::time::timeout_at(until, self.reader.read())
                .await
                .context("Video transport acknowledgement")??;
            if msg["frameAck"] == true {
                return Ok(uploaded);
            }
            if let Some(o) = msg.as_object() {
                crate::config::trace("prelude", &json!(o.keys().collect::<Vec<_>>()))?;
            }
            anyhow::ensure!(
                housekeeping(&msg),
                "Unexpected message before first video acknowledgement"
            );
        }
    }
    pub async fn send(&self, frame: Option<Sample>, message: Value) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send((frame, message, tx))
            .await
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
        rx.await
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?
    }
}

fn housekeeping(msg: &Value) -> bool {
    msg.get("toolCall").is_none()
        && msg.get("usageMetadata").is_none()
        && msg.get("goAway").is_none()
        && msg["serverContent"].get("modelTurn").is_none()
}
#[test]
fn startup_allows_control_packets_but_rejects_early_decisions() {
    assert!(housekeeping(&json!({})));
    assert!(housekeeping(&json!({"sessionResumptionUpdate":{}})));
    assert!(!housekeeping(&json!({"toolCall":{}})));
    assert!(!housekeeping(&json!({"serverContent":{"modelTurn":{}}})));
}

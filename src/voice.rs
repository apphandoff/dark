use crate::{
    audio::{self, Audio},
    authority::{Authority, Permit},
    config,
    desktop::Owner,
    model,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct Request {
    pub words: String,
    pub owner: Option<Owner>,
    pub permit: Arc<Permit>,
}

pub async fn listen(
    keys: Vec<config::Key>,
    display: impl Fn(Option<f32>),
    cancel: Authority,
    jobs: tokio::sync::watch::Sender<Option<Request>>,
    pipe: bool,
) -> Result<()> {
    let setup = json!({"setup":{"model":"models/gemini-4-live","generationConfig":{"responseModalities":["AUDIO"]},"inputAudioTranscription":{},"contextWindowCompression":{"triggerTokens":"8192","slidingWindow":{"targetTokens":"2048"}},"systemInstruction":{"parts":[{"text":"You are a desktop dictation engine. Call heard once with the complete user request. Preserve the user’s language, all constraints and literal names. Infer the subject area of the sentence before choosing the spelling of jargon or technical terms. Never answer or act. Mark cancel only if the user is stopping work with no new task."}]},"tools":[{"functionDeclarations":[{"name":"heard","parameters":{"type":"OBJECT","properties":{"words":{"type":"STRING"},"cancel":{"type":"BOOLEAN"}},"required":["words","cancel"]}}]}]}});
    let mut socket = model::Accounts::new(keys).connect(setup, 0).await?;
    let (tx, mut frames) = mpsc::channel(20);
    let dropped = Arc::new(AtomicBool::new(false));
    let capture = async {
        if pipe {
            audio::pipe(tx).await
        } else {
            audio::listen(tx, dropped.clone()).await
        }
    };
    tokio::pin!(capture);
    let mut ended = false;
    let mut armed = None;
    let mut partial = String::new();
    let mut cutoff = None;
    let mut received_usage = false;
    display(None);
    loop {
        if dropped.load(Ordering::Acquire) {
            cancel.stop();
            bail!("Speech gap")
        }
        tokio::select! {
            result=&mut capture,if !ended=>{result?;ended=true},
            Some(frame)=frames.recv()=> {
                let message=match frame{
                    Audio::Frame(pcm,onset,speaking,at)=>{
                        if onset {
                            received_usage=false;
                            let permit=cancel.begin().context("Stopped")?;
                            let owner=Owner::current();
                            config::trace("speechOnset",&json!({"ageUs":at.elapsed().as_micros()}))?;
                            armed=Some((owner,permit));
                        }
                        ensure!(at.elapsed()<Duration::from_millis(350),"Speech gap before upload");
                        display(Some(if speaking{0.5}else{0.}));
                        json!({"realtimeInput":{"audio":{"mimeType":"audio/pcm;rate=16000","data":STANDARD.encode(pcm)}}})
                    },
                    Audio::End=>{cutoff=Some(tokio::time::Instant::now()+Duration::from_secs(10));json!({"realtimeInput":{"audioStreamEnd":true}})}
                };
                ensure!(socket.0.send_timed(message,Duration::from_millis(180)).await?,"Speech gap during upload");
            },
            result=socket.1.read()=>{
                let (_,m)=result?;
                if let Some(usage)=m.get("usageMetadata"){received_usage=true; config::trace("speechUsage",usage)?;}
                let c=&m["serverContent"];
                if c["interrupted"]==true{partial.clear();}
                if let Some(t)=c["inputTranscription"]["text"].as_str(){partial.push_str(t);}
                let call=&m["toolCall"]["functionCalls"][0];
                let words=if call["name"]=="heard" {
                    if !pipe {
                        ensure!(socket.0.send_timed(json!({"toolResponse":{"functionResponses":[{"id":call["id"],"name":"heard","response":{}}]}}),Duration::from_millis(180)).await?,"Voice response deadline");
                    }
                    call["args"]["words"].as_str()
                }else if c["turnComplete"]==true{Some(partial.as_str())}else{None};
                if let Some(text)=words{
                    if !text.trim().is_empty() && let Some((owner,permit))=armed.take(){
                        let words=text.trim().to_owned();
                        let stop=call["args"]["cancel"]==true || matches!(words.trim_end_matches(['.','!']).to_lowercase().as_str(),"stop"|"cancel");
                        config::trace("heard",&json!({"words":words,"cancel":stop,"transcript":partial,"tool":call["name"]=="heard"}))?;
                        if stop {
                            jobs.send_replace(None);
                        } else {
                            jobs.send_replace(Some(Request{words,owner,permit}));
                        }
                        if pipe {
                            if !received_usage {
                                let _=tokio::time::timeout(Duration::from_millis(750),async{
                                    while let Ok((_,msg))=socket.1.read().await {
                                        if let Some(usage)=msg.get("usageMetadata"){
                                            let _=config::trace("speechUsage",usage);
                                            break;
                                        }
                                    }
                                }).await;
                            }
                            return Ok(())
                        }
                    }
                    partial.clear();
                }
            },
            _=tokio::time::sleep_until(cutoff.unwrap_or_else(||tokio::time::Instant::now()+Duration::from_secs(60))),if cutoff.is_some()=>bail!("No complete instruction")
        }
    }
}

#[cfg(test)]
#[path = "../bench/prod/voice_probe.rs"]
mod voice_probe;

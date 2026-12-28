use crate::{
    audio::{self, Audio},
    authority::{Authority, Permit},
    config,
    desktop::Owner,
    model,
    overlay::Overlay,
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
    ui: Overlay,
    cancel: Authority,
    jobs: tokio::sync::watch::Sender<Option<Request>>,
    pipe: bool,
) -> Result<()> {
    let setup = json!({"setup":{"model":"models/gemini-4-live","generationConfig":{"responseModalities":["AUDIO"]},"inputAudioTranscription":{},"contextWindowCompression":{"triggerTokens":"8192","slidingWindow":{"targetTokens":"2048"}},"systemInstruction":{"parts":[{"text":"Transcribe only. Never speak. Call heard with the complete verbatim instruction, including constraints. Do not answer or carry it out."}]},"tools":[{"functionDeclarations":[{"name":"heard","parameters":{"type":"OBJECT","properties":{"words":{"type":"STRING"}},"required":["words"]}}]}]}});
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
    ui.status("Listening");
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
                        if onset {armed=Some((Owner::current(),cancel.begin().context("Stopped")?));}
                        ensure!(at.elapsed()<Duration::from_millis(350),"Speech gap before upload");
                        ui.level(if speaking{0.5}else{0.});
                        json!({"realtimeInput":{"audio":{"mimeType":"audio/pcm;rate=16000","data":STANDARD.encode(pcm)}}})
                    },
                    Audio::End=>{cutoff=Some(tokio::time::Instant::now()+Duration::from_secs(10));json!({"realtimeInput":{"audioStreamEnd":true}})}
                };
                ensure!(socket.0.send_timed(message,Duration::from_millis(180)).await?,"Speech gap during upload");
            },
            result=socket.1.read()=>{
                let (_,m)=result?;
                let c=&m["serverContent"];
                if c["interrupted"]==true{partial.clear();}
                if let Some(t)=c["inputTranscription"]["text"].as_str(){partial.push_str(t);}
                let call=&m["toolCall"]["functionCalls"][0];
                let words=if call["name"]=="heard" {
                    socket.0.send(json!({"toolResponse":{"functionResponses":[{"id":call["id"],"name":"heard","response":{}}]}})).await?;
                    call["args"]["words"].as_str()
                }else if c["turnComplete"]==true{Some(partial.as_str())}else{None};
                if let Some(text)=words{
                    if !text.trim().is_empty() && let Some((owner,permit))=armed.take(){
                        jobs.send_replace(Some(Request{words:text.trim().to_owned(),owner,permit}));
                        if pipe{return Ok(())}
                    }
                    partial.clear();
                }
            },
            _=tokio::time::sleep_until(cutoff.unwrap_or_else(||tokio::time::Instant::now()+Duration::from_secs(60))),if cutoff.is_some()=>bail!("No complete instruction")
        }
    }
}

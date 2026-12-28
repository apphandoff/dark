#![cfg_attr(not(test), windows_subsystem = "windows")]
mod access;
mod audio;
mod authority;
mod browser;
mod canvas;
mod capture;
mod config;
mod desktop;
mod job;
mod model;
mod overlay;
mod surface;
mod target;
mod transport;
mod video;
mod vision;
mod voice;

use anyhow::{Context, Result, ensure};
use authority::Authority;
use desktop::Owner;
use overlay::Overlay;
use std::{sync::Arc, time::Duration};
use target::Target;

async fn start() -> Result<()> {
    desktop::init()?;
    let mut args = std::env::args_os().skip(1);
    let mut text = None;
    let mut trace = None;
    let mut pipe = false;
    let onset = Owner::current();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--text") if text.is_none() => {
                text = Some(
                    args.next()
                        .context("Missing instruction")?
                        .into_string()
                        .map_err(|_| anyhow::anyhow!("Invalid instruction"))?,
                )
            }
            Some("--trace") if trace.is_none() => {
                trace = Some(std::path::PathBuf::from(
                    args.next().context("Missing diagnostic directory")?,
                ))
            }
            Some("--pipe") => pipe = true,
            _ => anyhow::bail!("Expected --text <goal>, --pipe or --trace <directory>"),
        }
    }
    ensure!(!pipe || text.is_none(), "Choose one input source");
    config::diagnostics(trace)?;
    let ui = Overlay::start()?;
    ui.ready().await;
    let cancel = Authority::new();
    let watch = cancel.clone();
    let status = ui.clone();
    let shutdown = Arc::new(tokio::sync::Notify::new());
    let exit = shutdown.clone();
    tokio::spawn(async move {
        tokio::select! {_=status.stopped()=>{},_=desktop::escape()=>{}}
        watch.stop();
        let _ = config::trace("interrupt", &serde_json::json!({"source":"stop or escape"}));
        exit.notify_one()
    });
    let open = |owner, area| Target::open(owner, area, None, ui.clone());
    let keys = config::keys(&config::root()?)?;
    let mut actor = model::Model::new(keys.clone(), ui.clone());
    if let Some(goal) = text {
        ensure!(
            !goal.trim().is_empty() && goal.len() < 500 && !goal.contains(['\r', '\n']),
            "Invalid prompt"
        );
        ui.status("Reading window");
        let permit = cancel.begin().context("Stopped")?;
        let owner = onset.context("No window at instruction onset")?;
        let area = config::bind(owner)?;
        let mut target = open(owner, area).await?;
        let result = job::run(goal, &mut target, &mut actor, &permit).await;
        match &result {
            Ok(report) => {
                ui.line(report);
                config::trace("reported", &serde_json::json!({"report":report}))?;
                ui.presented().await?;
            }
            Err(error) => {
                config::trace(
                    "operatorError",
                    &serde_json::json!({"error":format!("{error:#}")}),
                )?;
            }
        }
        return result.map(|_| ());
    }
    let (tx, mut instructions) = tokio::sync::watch::channel(None);
    let mic = ui.clone();
    let interrupted = cancel.clone();
    tokio::spawn(async move {
        let result = voice::listen(
            keys,
            |level| match level {
                Some(value) => mic.level(value),
                None => mic.status("Listening"),
            },
            interrupted.clone(),
            tx,
            pipe,
        )
        .await;
        if let Err(e) = result {
            interrupted.stop();
            config::log("speech", e)
        }
    });
    loop {
        tokio::select! {
            _=shutdown.notified()=>return Ok(()),
            item=instructions.changed()=>item.context("Voice channel closed")?,
        };
        let Some(voice::Request {
            words,
            owner,
            permit,
        }) = instructions.borrow_and_update().clone()
        else {
            ui.status("Listening");
            if pipe {
                return Ok(());
            }
            continue;
        };
        if !permit.active() {
            ui.status("Listening");
            continue;
        }
        ui.status("Working");
        let result = async {
            let owner = owner.context("No window at speech onset")?;
            let area = config::bind(owner)?;
            config::trace(
                "transcription",
                &serde_json::json!({"words":words,"hwnd":owner.hwnd}),
            )?;
            let mut target = open(owner, area).await?;
            job::run(words, &mut target, &mut actor, &permit).await
        }
        .await;
        match result {
            _ if !permit.active() => {
                config::trace("cancelled", &serde_json::json!({"active":false}))?;
            }
            Ok(report) => {
                ui.line(&report);
                if pipe {
                    ui.presented().await?;
                }
                config::trace("reported", &serde_json::json!({"report":report}))?;
            }
            Err(e) if pipe => return Err(e),
            Err(e) => {
                config::log("operator", format!("{e:#}"));
                if permit.active() {
                    ui.line("Task stopped before verification.")
                }
            }
        }
        if pipe {
            return Ok(());
        }
        ui.status("Listening");
    }
}

fn main() -> Result<()> {
    let _instance = desktop::instance()?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = rt.block_on(start());
    if let Err(e) = &result {
        config::log("exit", format!("{e:#}"));
        let _ = config::trace("exit", &serde_json::json!(format!("{e:#}")));
    }
    rt.shutdown_timeout(Duration::from_millis(200));
    config::finish_trace()?;
    result
}

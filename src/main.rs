#![cfg_attr(not(test), windows_subsystem = "windows")]
mod access;
mod audio;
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
mod vision;
mod voice;

use anyhow::{Context, Result, ensure};
use desktop::Owner;
use overlay::Overlay;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use target::Target;

async fn start() -> Result<()> {
    desktop::init()?;
    let env = |k: &str| std::env::var(k).ok();
    let text = env("DARK_TEXT");
    let profile = env("DARK_UIA_PROFILE").is_some();
    let trace = env("DARK_TRACE");
    let pipe = env("DARK_MIC").is_some_and(|v| v == "pipe");
    ensure!(
        (text.is_none() && !profile) || trace.is_some(),
        "Trial requires isolated target"
    );
    let owner = if trace.is_some() {
        let hwnd = env("DARK_TRACE_HWND").context("Missing target")?.parse()?;
        let owner = Owner::of(hwnd).context("Target unavailable")?;
        ensure!(
            owner.pid
                == env("DARK_TRACE_PID")
                    .context("Missing process")?
                    .parse::<u32>()?,
            "Wrong process"
        );
        owner
    } else {
        Owner::current().context("No active target")?
    };
    let area = config::bind(owner, trace.map(Into::into))?;
    let ui = Overlay::start()?;
    ui.ready().await;
    let cancel = Arc::new(AtomicBool::new(false));
    let watch = cancel.clone();
    let status = ui.clone();
    let shutdown = Arc::new(tokio::sync::Notify::new());
    let exit = shutdown.clone();
    tokio::spawn(async move {
        tokio::select! {_=status.stopped()=>{},_=desktop::escape()=>{}}
        watch.store(true, Ordering::Release);
        exit.notify_one()
    });
    let mut target = Target::open(owner, area, env("DARK_CDP_WS"), ui.clone()).await?;
    if profile {
        for _ in 0..5 {
            target.read().await?;
        }
        return Ok(());
    }
    let key = config::keys(&config::root()?)?.remove(0);
    let mut actor = model::Model::new(key.clone());
    if let Some(goal) = text {
        ensure!(
            !goal.trim().is_empty() && goal.len() < 500 && !goal.contains(['\r', '\n']),
            "Invalid prompt"
        );
        let result = job::run(goal, &mut target, &mut actor, &cancel)
            .await
            .map(|s| ui.line(&s));
        actor.finish_accounting().await?;
        return result;
    }
    let (tx, mut instructions) = tokio::sync::mpsc::channel(1);
    let mic = ui.clone();
    let interrupted = cancel.clone();
    tokio::spawn(async move {
        let result = voice::listen(key, mic, interrupted.clone(), tx, pipe).await;
        if let Err(e) = result {
            interrupted.store(true, Ordering::Release);
            config::log("speech", e)
        }
    });
    loop {
        ui.status("Listening");
        let goal = tokio::select! {
            _=shutdown.notified()=>return Ok(()),
            item=instructions.recv()=>item.context("Voice channel closed")?,
        };
        cancel.store(false, Ordering::Release);
        ui.status("Working");
        match job::run(goal, &mut target, &mut actor, &cancel).await {
            Ok(report) => ui.line(&report),
            Err(e) if pipe => return Err(e),
            Err(e) => {
                config::log("operator", format!("{e:#}"));
                if !cancel.load(Ordering::Acquire) {
                    ui.line("Task stopped before verification.")
                }
            }
        }
        if pipe {
            return Ok(());
        }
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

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
    let env = |k: &str| std::env::var(k).ok();
    let text = env("DARK_TEXT");
    let profile = env("DARK_UIA_PROFILE").is_some();
    let trace = env("DARK_TRACE");
    let pipe = env("DARK_MIC").is_some_and(|v| v == "pipe");
    ensure!(
        (text.is_none() && !profile) || trace.is_some(),
        "Trial requires isolated target"
    );
    let page = env("DARK_CDP_WS");
    let pinned = if trace.is_some() || page.is_some() {
        let hwnd = env("DARK_TARGET_HWND")
            .or_else(|| trace.as_ref().and_then(|_| env("DARK_TRACE_HWND")))
            .context("Missing target")?
            .parse()?;
        let owner = Owner::of(hwnd).context("Target unavailable")?;
        ensure!(
            owner.pid
                == env("DARK_TARGET_PID")
                    .or_else(|| trace.as_ref().and_then(|_| env("DARK_TRACE_PID")))
                    .context("Missing process")?
                    .parse::<u32>()?,
            "Wrong process"
        );
        Some((owner, config::bind(owner, trace.map(Into::into))?))
    } else {
        None
    };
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
        exit.notify_one()
    });
    let open = |owner, area| Target::open(owner, area, page.clone(), ui.clone());
    if profile {
        let (owner, area) = pinned.context("Profile requires target")?;
        let mut target = open(owner, area).await?;
        for _ in 0..5 {
            target.read().await?;
        }
        return Ok(());
    }
    let key = config::keys(&config::root()?)?.remove(0);
    let mut actor = model::Model::new(key.clone(), ui.clone());
    if let Some(goal) = text {
        ensure!(
            !goal.trim().is_empty() && goal.len() < 500 && !goal.contains(['\r', '\n']),
            "Invalid prompt"
        );
        ui.status("Reading window");
        let permit = cancel.begin().context("Stopped")?;
        let (owner, area) = pinned.context("Trial requires target")?;
        let mut target = open(owner, area).await?;
        let result = job::run(goal, &mut target, &mut actor, &permit)
            .await
            .map(|s| ui.line(&s));

        return result;
    }
    let (tx, mut instructions) = tokio::sync::watch::channel(None);
    let mic = ui.clone();
    let interrupted = cancel.clone();
    tokio::spawn(async move {
        let result = voice::listen(key, mic, interrupted.clone(), tx, pipe).await;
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
            continue;
        };
        if !permit.active() {
            ui.status("Listening");
            continue;
        }
        ui.status("Working");
        let result = async {
            let (owner, area) = match pinned {
                Some(v) => v,
                None => {
                    let window = owner.context("No window at speech onset")?;
                    (window, config::bind(window, None)?)
                }
            };
            let mut target = open(owner, area).await?;
            job::run(words, &mut target, &mut actor, &permit).await
        }
        .await;
        match result {
            _ if !permit.active() => {}
            Ok(report) => ui.line(&report),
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

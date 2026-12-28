use super::*;
use tokio::io::AsyncWriteExt;
use tokio::net::windows::named_pipe::ClientOptions;

#[tokio::test]
#[ignore = "requires local speech fixtures and a live account"]
async fn speech_only() -> Result<()> {
    let root = config::root()?;
    let dir = root.join("target/voice-instructions");
    let keyring = config::keys(&root)?;
    let path = root
        .join("results/prod")
        .join(format!("speech-{}", std::process::id()));
    config::diagnostics(Some(path.clone()))?;
    let source = std::env::var("VOICE_FIXTURE").unwrap_or_else(|_| "notes".into());
    ensure!(
        source.chars().all(|c| c.is_ascii_alphabetic()),
        "Invalid fixture"
    );
    let input = std::fs::read(dir.join(format!("{source}.pcm")))?;
    let auth = Authority::new();
    let previous = auth.begin().unwrap();
    let (tx, jobs) = tokio::sync::watch::channel(None);
    let (ready, wait) = tokio::sync::oneshot::channel();
    let ready = std::sync::Mutex::new(Some(ready));
    let listener = listen(
        keyring,
        |level| {
            if level.is_none() {
                let _ = ready.lock().unwrap().take().unwrap().send(());
            }
        },
        auth,
        tx,
        true,
    );
    let send = async {
        wait.await?;
        let mut pipe = ClientOptions::new()
            .read(false)
            .write(true)
            .open(audio::PIPE)?;
        pipe.write_all(&input).await?;
        drop(pipe);
        Ok::<_, anyhow::Error>(())
    };
    tokio::time::timeout(Duration::from_secs(42), async {
        tokio::try_join!(listener, send)
    })
    .await??;
    config::finish_trace()?;
    let request = jobs.borrow();
    if source == "stop" {
        ensure!(
            request.is_none() && !previous.active(),
            "Stop dispatched a job or did not retire prior authority"
        );
        config::finish_trace()?;
        println!("speech only | {} | stopped", path.display());
        return Ok(());
    }
    let request = request.as_ref().context("No voice instruction")?;
    if source == "diagram" {
        let transcript = request.words.to_lowercase();
        ensure!(
            ["client", "server", "cache"]
                .iter()
                .all(|label| transcript.contains(label)),
            "Label transcription mismatch in {}: {}",
            path.display(),
            transcript
        );
    }
    ensure!(
        !previous.active() && request.permit.active(),
        "Wrong generation"
    );
    config::trace(
        "transcription",
        &json!({"words":request.words,"previous_retired":!previous.active()}),
    )?;
    config::finish_trace()?;
    println!("speech only | {} | {}", path.display(), request.words);
    Ok(())
}

use anyhow::{Context, Result, bail, ensure};
use cpal::{
    FromSample, Sample, SampleFormat, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use tokio::{io::AsyncReadExt, net::windows::named_pipe::ServerOptions, sync::mpsc::Sender};

pub const PIPE: &str = r"\\.\pipe\dark.microphone.v1";
const N: usize = earshot::FRAME_SIZE;

pub enum Audio {
    Frame(Vec<u8>, bool, bool, tokio::time::Instant),
    End,
}
pub async fn pipe(tx: Sender<Audio>) -> Result<()> {
    let mut stream = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(PIPE)?;
    stream.connect().await?;
    let mut start = true;
    let mut due = tokio::time::Instant::now();
    let mut buf = [0; N * 2];
    let mut used = 0;
    loop {
        let n = match stream.read(&mut buf[used..]).await {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => 0,
            Err(e) => return Err(e.into()),
        };
        used += n;
        if used == buf.len() || n == 0 {
            ensure!(used % 2 == 0, "Truncated PCM sample");
            if used > 0 {
                tokio::time::sleep_until(due).await;
                tx.send(Audio::Frame(
                    buf[..used].to_vec(),
                    std::mem::take(&mut start),
                    true,
                    tokio::time::Instant::now(),
                ))
                .await?;
                due += std::time::Duration::from_secs_f64(used as f64 / 32000.);
                used = 0;
            }
        }
        if n == 0 {
            ensure!(!start, "Empty microphone pipe");
            tokio::time::sleep_until(due).await;
            tx.send(Audio::End).await?;
            return Ok(());
        }
    }
}
struct Downmix {
    rate: u32,
    channels: usize,
    used: u32,
    sum: f64,
    block: [i16; N],
    index: usize,
}
impl Downmix {
    fn new(config: &StreamConfig) -> Self {
        Self {
            rate: config.sample_rate,
            channels: config.channels.into(),
            used: 0,
            sum: 0.,
            block: [0; N],
            index: 0,
        }
    }
    fn feed<T: Sample>(&mut self, data: &[T], mut out: impl FnMut(&[i16; N]))
    where
        f32: FromSample<T>,
    {
        for frame in data.chunks_exact(self.channels) {
            let x = frame
                .iter()
                .map(|s| f32::from_sample(*s) as f64)
                .sum::<f64>()
                / self.channels as f64;
            let mut remain = 16000;
            while remain > 0 {
                let n = remain.min(self.rate - self.used);
                self.sum += x * n as f64;
                self.used += n;
                remain -= n;
                if self.used == self.rate {
                    self.block[self.index] = (self.sum / self.rate as f64 * 32768.).round() as i16;
                    self.used = 0;
                    self.sum = 0.;
                    self.index += 1;
                    if self.index == N {
                        out(&self.block);
                        self.index = 0;
                    }
                }
            }
        }
    }
}
pub async fn listen(
    tx: Sender<Audio>,
    dropped: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<()> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No microphone")?;
    let format = device.default_input_config()?;
    let config: StreamConfig = format.into();
    let mut reader = Downmix::new(&config);
    let mut voice = earshot::Detector::default();
    let mut quiet = 8;
    let (err, mut failed) = tokio::sync::mpsc::channel(1);
    let on_error = {
        let err = err.clone();
        move |e: cpal::Error| {
            let _ = err.try_send(e.to_string());
        }
    };
    let (alive, mut heartbeat) = tokio::sync::watch::channel(());
    let mut frame = move |pcm: &[i16; N]| {
        alive.send_replace(());
        let speaking = voice.predict(&pcm[..]).is_voice();
        let start = speaking && quiet >= 8;
        quiet = if speaking { 0 } else { (quiet + 1).min(8) };
        let bytes = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
        if tx
            .try_send(Audio::Frame(
                bytes,
                start,
                speaking,
                tokio::time::Instant::now(),
            ))
            .is_err()
        {
            dropped.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    };
    macro_rules! open {
        ($ty:ty) => {
            device.build_input_stream(
                config,
                move |samples: &[$ty], _: &_| reader.feed(samples, &mut frame),
                on_error,
                None,
            )?
        };
    }
    let stream = match format.sample_format() {
        SampleFormat::F32 => open!(f32),
        SampleFormat::I16 => open!(i16),
        SampleFormat::I32 => open!(i32),
        SampleFormat::U16 => open!(u16),
        SampleFormat::F64 => open!(f64),
        f => bail!("Unsupported microphone format {f}"),
    };
    stream.play()?;
    loop {
        tokio::select! {
            err=failed.recv()=>bail!("{}",err.context("Microphone stopped")?),
            tick=tokio::time::timeout(std::time::Duration::from_secs(3),heartbeat.changed())=>tick.context("No microphone samples for three seconds")??,
        }
    }
}

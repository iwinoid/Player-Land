//! Single-file playback with a dedicated control thread and a separate GPU consumer.
//! The host submits commands and reads the newest snapshot when it is woken.
mod cover;
mod meter;
mod mpv;
mod render;
mod session;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub use cover::{Cover, read_cover, read_video_frame};
pub use meter::MusicLevels;
pub use render::{Context as RenderContext, RenderSource};
use session::Session;

#[derive(Debug, PartialEq, Clone)]
pub enum Phase {
    Idle,
    Opening,
    Playing,
    Paused,
    Ended,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Track {
    pub id: i64,
    pub title: String,
    pub audio: bool,
}

#[derive(Debug, Clone)]
pub struct Chapter {
    pub name: String,
    pub start: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub codec: String,
    pub fps: Option<f64>,
    pub decoder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioInfo {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bitrate: Option<u32>,
    pub embedded_lyrics: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub phase: Phase,
    pub file: Option<Arc<Path>>,
    pub time: f64,
    pub duration: f64,
    pub speed: f64,
    pub volume: f64,
    pub muted: bool,
    pub tracks: Arc<[Track]>,
    pub chapters: Arc<[Chapter]>,
    pub sid: Option<i64>,
    pub aid: Option<i64>,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
    pub album_art_only: bool,
    pub music: MusicLevels,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            file: None,
            time: 0.,
            duration: 0.,
            speed: 1.,
            volume: 68.,
            muted: false,
            tracks: Arc::default(),
            chapters: Arc::default(),
            sid: None,
            aid: None,
            video: None,
            audio: None,
            album_art_only: false,
            music: MusicLevels::default(),
        }
    }
}

impl Snapshot {
    pub fn loaded(&self) -> bool {
        matches!(self.phase, Phase::Playing | Phase::Paused | Phase::Ended)
    }

    pub fn playing(&self) -> bool {
        self.phase == Phase::Playing
    }

    /// True when the loaded stream is audio-only (no video track, or only an attached cover picture).
    pub fn is_audio_only(&self) -> bool {
        self.loaded()
            && (self.video.is_none() || self.album_art_only)
            && (self.audio.is_some() || self.tracks.iter().any(|t| t.audio))
    }
}

pub const EQ_BANDS: usize = 10;
pub const EQ_FREQS: [u32; EQ_BANDS] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// Formats a libmpv `af` filter string for a 10-band ISO graphic equalizer with automatic
/// anti-clipping preamp headroom. Skips bands at or above the stream's Nyquist limit when
/// `sample_rate` is known, and returns an empty string when disabled or effectively flat.
pub fn equalizer_filter_spec(gains_db: Option<[f32; EQ_BANDS]>, sample_rate: Option<u32>) -> String {
    let Some(gains) = gains_db else {
        return String::new();
    };
    // FFmpeg's biquad `equalizer` rejects center frequencies >= sample_rate / 2.
    let max_freq = sample_rate
        .filter(|&sr| sr > 0)
        .map_or(u32::MAX, |sr| (sr as u64 * 48 / 100) as u32);
    let mut parts = Vec::with_capacity(EQ_BANDS + 1);
    let mut max_boost = 0.0_f32;
    for (&freq, &raw) in EQ_FREQS.iter().zip(&gains) {
        if !raw.is_finite() || freq > max_freq {
            continue;
        }
        let g = raw.clamp(-12.0, 12.0);
        if g > max_boost {
            max_boost = g;
        }
        if g.abs() >= 0.05 {
            parts.push(format!("equalizer=f={freq}:t=q:w=1.41:g={g:.2}"));
        }
    }
    if parts.is_empty() {
        return String::new();
    }
    // Gentle automatic headroom keeps strong bass/treble boosts from clipping the output stage.
    let preamp = -(max_boost * 0.65).clamp(0.0, 9.0);
    if preamp <= -0.1 {
        parts.insert(0, format!("volume={preamp:.2}dB"));
    }
    format!("lavfi=[{}]", parts.join(","))
}

#[derive(Debug)]
pub enum Command {
    Open(PathBuf),
    Stop,
    TogglePause,
    Seek { seconds: f64, exact: bool },
    Jump(f64),
    Volume(f64),
    Mute(bool),
    Speed(f64),
    Equalizer(Option<[f32; EQ_BANDS]>),
    MusicMeter(bool),
    SubtitlePosition(u8),
    SelectSubtitle(Option<i64>),
    SelectAudio(i64),
    AddSubtitle(PathBuf),
    FrameStep(bool),
    Rotate(u16),
}

#[derive(Debug)]
pub struct Update {
    pub state: Snapshot,
    pub warning: Option<String>,
}

#[derive(Default)]
struct Mailbox {
    commands: Vec<Command>,
    generation: u64,
    latest: Option<Update>,
    quit: bool,
}

impl Mailbox {
    fn push(&mut self, command: Command) {
        use Command::*;
        if matches!(command, Open(_) | Stop) {
            self.generation += 1;
            self.latest = None;
        }
        // Drag events can arrive faster than a decoder seeks. Preserve the final
        // exact seek and the ordering of all unrelated commands.
        if matches!(
            (self.commands.last(), &command),
            (Some(Seek { exact: false, .. }), Seek { .. })
                | (Some(Volume(_)), Volume(_))
                | (Some(Equalizer(_)), Equalizer(_))
                | (Some(SubtitlePosition(_)), SubtitlePosition(_))
        ) {
            self.commands.pop();
        }
        self.commands.push(command);
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Engine {
    mailbox: Arc<Mutex<Mailbox>>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    /// Create an idle engine. Attach the render source before submitting Open.
    pub fn new(wake: Wake) -> Result<(Self, RenderSource), String> {
        let client = mpv::Client::new(false)?;
        let engine = Self::spawn(client.clone(), wake)?;
        Ok((engine, RenderSource(client)))
    }

    fn spawn(client: Arc<mpv::Client>, wake: Wake) -> Result<Self, String> {
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let shared = mailbox.clone();
        let worker = thread::Builder::new()
            .name("ktp-playback".into())
            .spawn(move || {
                client.attach_worker();
                let mut session = Session::new(client);
                loop {
                    let (commands, generation) = {
                        let mut queue = shared.lock().unwrap();
                        if queue.quit {
                            return;
                        }
                        (std::mem::take(&mut queue.commands), queue.generation)
                    };
                    if let Some(mut update) = session.process(commands) {
                        let mut queue = shared.lock().unwrap();
                        // Skip a snapshot if another file was requested during native I/O.
                        if generation != queue.generation || queue.quit {
                            continue;
                        }
                        if update.warning.is_none() {
                            update.warning = queue.latest.take().and_then(|u| u.warning);
                        }
                        queue.latest = Some(update);
                        drop(queue);
                        wake();
                    }
                    // Commands and libmpv's wakeup callback both unpark this thread.
                    thread::park();
                }
            })
            .map_err(|e| format!("无法启动播放线程 · {e}"))?;
        Ok(Self {
            mailbox,
            worker: Some(worker),
        })
    }

    pub fn send(&self, command: Command) {
        let worker = self.worker.as_ref().unwrap();
        self.mailbox.lock().unwrap().push(command);
        worker.thread().unpark();
    }

    pub fn take_update(&self) -> Option<Update> {
        self.mailbox.lock().unwrap().latest.take()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.mailbox.lock().unwrap().quit = true;
        let worker = self.worker.take().unwrap();
        worker.thread().unpark();
        if worker.join().is_err() {
            eprintln!("播放控制线程意外退出");
        }
    }
}

#[cfg(test)]
mod tests;

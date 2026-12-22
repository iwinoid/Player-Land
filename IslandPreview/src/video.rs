//! Video playback worker shared across platform frame backends.
//! Platform modules own device setup, frame presentation, and colour sampling.
use ktp_core::RenderSource;
use rune::{NativeSurface, Waker};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};

#[cfg(windows)]
mod windows;

const SAMPLE_W: usize = 64;
const SAMPLE_H: usize = 36;

#[derive(Default)]
struct Signals {
    quit: AtomicBool,
    generation: AtomicU64,
    size: AtomicU64,
}

pub struct Sample {
    pub generation: u64,
    pub pixels: Box<[[u8; 4]; SAMPLE_W * SAMPLE_H]>,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Status {
    Ready,
    NoColor(String),
    Failed(String),
}

pub struct Video {
    signals: Arc<Signals>,
    worker: Option<JoinHandle<()>>,
    pub samples: mpsc::Receiver<Sample>,
    pub status: mpsc::Receiver<Status>,
}

impl Video {
    pub fn start(source: RenderSource, surface: NativeSurface, wake: Waker) -> Self {
        let signals = Arc::new(Signals::default());
        let shared = signals.clone();
        let (tx, status) = mpsc::channel();
        let (out, samples) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            let send = |status| {
                if tx.send(status).is_ok() {
                    wake()
                }
            };
            if let Err(e) = render(source, surface, &shared, &wake, out, &send) {
                send(Status::Failed(e));
            }
        });
        Self {
            signals,
            worker: Some(worker),
            samples,
            status,
        }
    }

    pub fn sampling(&self, generation: u64) {
        if self.signals.generation.swap(generation, Ordering::AcqRel) != generation {
            self.worker.as_ref().unwrap().thread().unpark();
        }
    }
    pub fn resize(&self, w: f32, h: f32) {
        if w < 2.0 || h < 2.0 {
            return;
        }
        let size = ((w.round() as u64) << 32) | h.round() as u64;
        if self.signals.size.swap(size, Ordering::Relaxed) != size {
            self.worker.as_ref().unwrap().thread().unpark();
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.signals.quit.store(true, Ordering::Release);
        let worker = self.worker.take().unwrap();
        worker.thread().unpark();
        if worker.join().is_err() {
            eprintln!("视频渲染线程意外退出");
        }
    }
}

fn render(
    source: RenderSource,
    surface: NativeSurface,
    signals: &Signals,
    wake: &Waker,
    out: mpsc::SyncSender<Sample>,
    notify: impl Fn(Status),
) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::render(source, surface, signals, wake, out, notify)
    }
    #[cfg(not(windows))]
    {
        let _ = (source, surface, signals, wake, out, notify);
        Err("当前平台暂不支持视频渲染".into())
    }
}

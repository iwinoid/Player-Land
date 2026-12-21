//! Only visible library rows request artwork. One decoder at a time keeps browsing
//! a directory of 4K/8K files from competing with playback for CPU and memory.
use crate::library::Library;
use rune::{Pixels, Waker};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

type Decoded = Result<Option<ktp_core::Cover>, String>;

#[derive(Clone, PartialEq, Eq)]
pub struct CoverKey {
    path: PathBuf,
    pub frame_ms: Option<u64>,
}

impl CoverKey {
    pub fn new(library: &Library, path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            frame_ms: library.frame_ms(path),
        }
    }

    pub fn artwork(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            frame_ms: None,
        }
    }

    fn decode(&self) -> Decoded {
        if crate::library::is_stream_url(&self.path) {
            return Ok(None);
        }
        match self.frame_ms {
            Some(ms) => ktp_core::read_video_frame(&self.path, Duration::from_millis(ms)),
            None => ktp_core::read_cover(&self.path),
        }
    }
}

#[derive(Default)]
pub struct Covers {
    entries: VecDeque<(CoverKey, Option<Pixels>, Option<crate::palette::Palette>)>,
    queue: VecDeque<CoverKey>,
    loading: Option<(CoverKey, Receiver<Decoded>)>,
    pub revision: u64,
}

impl Covers {
    pub fn get(&self, key: &CoverKey) -> Option<&Pixels> {
        self.entries.iter().find(|(k, _, _)| k == key)?.1.as_ref()
    }

    pub fn palette(&self, key: &CoverKey) -> Option<crate::palette::Palette> {
        self.entries.iter().find(|(k, _, _)| k == key)?.2
    }

    pub fn pending(&self, key: &CoverKey) -> bool {
        self.loading.as_ref().is_some_and(|(k, _)| k == key) || self.queue.contains(key)
    }

    pub fn clear(&mut self) {
        self.revision += 1;
        self.entries.clear();
        self.queue.clear();
        self.loading = None;
    }

    pub fn visible(&mut self, key: &CoverKey, visible: bool) {
        if crate::library::is_stream_url(&key.path) {
            return;
        }
        if !visible {
            self.queue.retain(|k| k != key);
            return;
        }
        if let Some(i) = self.entries.iter().position(|(k, _, _)| k == key) {
            let entry = self.entries.remove(i).unwrap();
            self.entries.push_front(entry);
        } else if !self.pending(key) {
            self.queue.push_back(key.clone());
        }
    }

    pub fn poll(&mut self, wake: &Waker, home: bool) -> bool {
        if !home {
            self.queue.clear();
        }
        let mut changed = false;
        if let Some((_, rx)) = &self.loading {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Err("读取封面的线程意外结束".into()),
            };
            let (key, _) = self.loading.take().unwrap();
            let (image, pal) = match result {
                Ok(Some(c)) => {
                    let pal = crate::palette::extract_rgba(&c.rgba);
                    (Some(Pixels::from_rgba(c.width, c.height, c.rgba)), Some(pal))
                }
                Ok(None) => (None, None),
                Err(err) => {
                    eprintln!("无法读取封面 {} · {err}", key.path.display());
                    (None, None)
                }
            };
            changed = home && image.is_some();
            self.entries.retain(|(old, _, _)| old.path != key.path);
            self.entries.push_front((key, image, pal));
            self.entries.truncate(64);
        }
        if let Some(key) = self.queue.pop_front() {
            let (tx, rx) = mpsc::channel();
            self.loading = Some((key.clone(), rx));
            let wake = wake.clone();
            std::thread::spawn(move || {
                if tx.send(key.decode()).is_ok() {
                    wake();
                }
            });
        }
        changed
    }
}

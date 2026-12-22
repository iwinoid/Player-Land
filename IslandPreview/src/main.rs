#![cfg_attr(
    all(windows, not(any(debug_assertions, feature = "playback-test"))),
    windows_subsystem = "windows"
)]

mod app_data;
mod covers;
mod eq_store;
mod icons;
mod island;
mod library;
mod lyrics;
mod palette;
mod settings;
use settings::{Accent, EqPreset, EqScope, EqScopeMode, EqualizerSettings, PlayOrder, Settings};
#[cfg(feature = "playback-test")]
mod playback_test;
mod system_font;
mod ui;
mod updater;
mod video;

use ktp_core::{Command, Engine, Phase, Snapshot};
use rune::{
    Align, App, AppHandle, AppSpec, Curve, FileDialogOptions, Key, KeyEvent, KeyPolicy, MediaKey,
    NativeSurface, OverlayHandle, OverlayInput, OverlayOptions, OverlaySpec, ScreenEdge, TextEdit,
    Titlebar, Tx, Waker, WindowHandle, WindowOptions,
};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static MAIN_WINDOW: OnceLock<Mutex<Option<WindowHandle>>> = OnceLock::new();
static MAIN_APP: OnceLock<Mutex<Option<AppHandle<Player>>>> = OnceLock::new();
static AUDIO_OVERLAY: OnceLock<Mutex<Option<OverlayHandle<ui::AudioOverlayState>>>> =
    OnceLock::new();

fn main_window() -> Option<WindowHandle> {
    MAIN_WINDOW
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
}

fn store_main_window(handle: WindowHandle) {
    if let Ok(mut guard) = MAIN_WINDOW.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(handle);
    }
}

fn main_app() -> Option<AppHandle<Player>> {
    MAIN_APP
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
}

fn store_main_app(handle: AppHandle<Player>) {
    if let Ok(mut guard) = MAIN_APP.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(handle);
    }
}

fn audio_overlay() -> Option<OverlayHandle<ui::AudioOverlayState>> {
    AUDIO_OVERLAY
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
}

fn store_audio_overlay(handle: OverlayHandle<ui::AudioOverlayState>) {
    if let Ok(mut guard) = AUDIO_OVERLAY.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(handle);
    }
}

pub(crate) fn send_to_main(f: impl FnOnce(&mut Player, &mut Tx) + Send + 'static) {
    if let Some(app) = main_app() {
        app.update(f);
    }
}

pub(crate) fn reposition_audio_overlay(placement: rune::OverlayPlacement) {
    if let Some(overlay) = audio_overlay() {
        overlay.set_placement(Some(placement));
    }
}

const FADE_OUT: f32 = 0.19;
const RETURN_DURATION: f64 = 0.24;

struct ReturnFrame {
    picture: NativeSurface,
    key: covers::CoverKey,
    start: f64,
}

impl ReturnFrame {
    fn opacity(&self, now: f64) -> f32 {
        let t = ((now - self.start) / RETURN_DURATION).clamp(0., 1.) as f32;
        1. - t * t * (3. - 2. * t)
    }
}

#[derive(Clone, Copy, Debug)]
enum Controls {
    Shown { hide_at: f64 },
    Leaving { restore_captions_at: f64 },
    Hidden,
}

impl Controls {
    fn shown(now: f64, delay: u32) -> Self {
        Self::Shown {
            hide_at: now + f64::from(delay) / 1000.,
        }
    }

    fn visible(self) -> bool {
        matches!(self, Self::Shown { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EqPanelMode {
    #[default]
    None,
    Save,
    Import,
    Manage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Speed,
    Tracks,
    Chapters,
    Equalizer,
    Info,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    #[default]
    Appearance,
    Island,
    Playback,
    Library,
    Help,
    About,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlaylistSourceKind {
    #[default]
    LocalFolder,
    LocalFile,
    StreamUrl,
}

#[derive(Default)]
pub(crate) struct PlaylistDraft {
    pub(crate) editing: Option<usize>,
    pub(crate) name: TextEdit,
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) url_input: TextEdit,
    pub(crate) source_kind: PlaylistSourceKind,
    pub(crate) source_picker_open: bool,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum AbLoop {
    #[default]
    Off,
    PointA(f64),
    Range { a: f64, b: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MiniMode {
    #[default]
    None,
    VideoPip,
    AudioIsland,
}

#[derive(Clone, Copy, Debug)]
struct PipRestore {
    size: (f32, f32),
    frame: Option<[f32; 4]>,
    maximized: bool,
    full_screen: bool,
}

#[derive(Default)]
pub(crate) struct Queue {
    pub(crate) items: Vec<PathBuf>,
    pub(crate) index: usize,
    pub(crate) history: Vec<usize>,
    pub(crate) label: Option<String>,
    rng: u64,
}

impl Queue {
    fn set(&mut self, current: &Path, mut items: Vec<PathBuf>, label: Option<String>) {
        let mut dedup: Vec<PathBuf> = Vec::with_capacity(items.len() + 1);
        for item in items.drain(..) {
            if !dedup.iter().any(|p| library::same_path(p, &item)) {
                dedup.push(item);
            }
        }
        let idx = if let Some(pos) = dedup.iter().position(|p| library::same_path(p, current)) {
            pos
        } else {
            dedup.insert(0, current.to_path_buf());
            0
        };
        self.items = dedup;
        self.index = idx;
        self.history.clear();
        self.label = label;
    }

    fn next_rand(&mut self, seed_hint: u64) -> u64 {
        if self.rng == 0 {
            self.rng = seed_hint ^ 0x9e37_79b9_7f4a_7c15;
            if self.rng == 0 {
                self.rng = 0xd1b5_4a32_d192_ed03;
            }
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn pick_next(&mut self, order: PlayOrder, manual: bool, seed_hint: u64) -> Option<usize> {
        let len = self.items.len();
        if len == 0 {
            return None;
        }
        if len == 1 {
            return (!manual && matches!(order, PlayOrder::LoopAll | PlayOrder::LoopOne)).then_some(0);
        }
        match order {
            PlayOrder::LoopOne if !manual => Some(self.index),
            PlayOrder::Sequential | PlayOrder::LoopOne => {
                (self.index + 1 < len).then_some(self.index + 1)
            }
            PlayOrder::LoopAll => Some((self.index + 1) % len),
            PlayOrder::Shuffle => {
                let offset = (self.next_rand(seed_hint) as usize % (len - 1)) + 1;
                Some((self.index + offset) % len)
            }
        }
    }

    fn pick_prev(&mut self, order: PlayOrder) -> Option<usize> {
        let len = self.items.len();
        if len <= 1 {
            return None;
        }
        if order == PlayOrder::Shuffle
            && let Some(prev) = self.history.pop()
            && prev < len
        {
            return Some(prev);
        }
        if self.index > 0 {
            Some(self.index - 1)
        } else if matches!(order, PlayOrder::LoopAll | PlayOrder::Shuffle) {
            Some(len - 1)
        } else {
            None
        }
    }

    pub(crate) fn can_prev(&self, order: PlayOrder) -> bool {
        let len = self.items.len();
        if len <= 1 {
            return false;
        }
        if order == PlayOrder::Shuffle && !self.history.is_empty() {
            return true;
        }
        self.index > 0 || matches!(order, PlayOrder::LoopAll | PlayOrder::Shuffle)
    }

    pub(crate) fn can_next(&self, order: PlayOrder) -> bool {
        let len = self.items.len();
        if len <= 1 {
            return false;
        }
        match order {
            PlayOrder::LoopAll | PlayOrder::Shuffle => true,
            PlayOrder::Sequential | PlayOrder::LoopOne => self.index + 1 < len,
        }
    }
}

enum Feedback {
    Message(String),
    Volume,
    Jump(f64),
    Speed(f64),
    Playing,
    Paused,
    Order(PlayOrder),
    Track { next: bool, title: String },
    FrameStep(bool),
    Rotate(u16),
    AbLoop(AbLoop),
    Pip(bool),
}

struct Player {
    settings: Settings,
    home_search: TextEdit,
    preferences: bool,
    playlist_picker: bool,
    settings_tab: SettingsTab,
    settings_search: TextEdit,
    settings_focus: Option<usize>,
    settings_dropdown: Option<&'static str>,
    updater: updater::UpdateService,
    eq_store: eq_store::EqStore,
    eq_settings_scope: EqScope,
    eq_active_band: Option<usize>,
    eq_panel_mode: EqPanelMode,
    eq_save_input: TextEdit,
    eq_import_input: TextEdit,
    eq_panel_error: Option<String>,
    eq_import_target: Option<eq_store::EqTarget>,
    last_eq_target: Option<eq_store::EqTarget>,
    island: island::Island,
    hover: island::HoverState,
    library: library::Library,
    queue: Queue,
    covers: covers::Covers,
    source_menu: bool,
    playlist_modal: Option<PlaylistDraft>,
    mini_mode: MiniMode,
    pip: bool,
    main_window_mini_shaped: bool,
    pip_restore: Option<PipRestore>,
    lyrics: lyrics::LyricsService,
    lyric_view: ui::LyricView,
    music_light: ui::MusicLight,
    lyrics_key: Option<(PathBuf, Option<String>, Option<String>)>,
    audio_palette_path: Option<PathBuf>,
    rotation: u16,
    ab_loop: AbLoop,
    generation: u64,
    adaptive: palette::Adaptive,
    now: f64,
    wake: Option<Waker>,
    engine: Option<Engine>,
    media: Snapshot,
    video: Option<video::Video>,
    surface: NativeSurface,
    return_frame: Option<ReturnFrame>,
    ready: bool,
    dragging: bool,
    panel: Option<Panel>,
    scrub: Option<island::Scrub>,
    adjusting_volume: bool,
    seek_hover: Option<f64>,
    controls: Controls,
    pointer: Option<(f32, f32)>,
    viewport: Option<(f32, f32)>,
    error: Option<String>,
    toast: Option<(Feedback, f64)>,
}

fn subtitle(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "srt" | "ssa" | "ass" | "vtt" | "sup" | "sub" | "idx" | "lrc"
            )
        })
}

impl Player {
    fn new(file: Option<PathBuf>) -> Self {
        let mut media = Snapshot::default();
        let mut error = None;
        if let Some(path) = file {
            if let Err(msg) = library::validate_media(&path) {
                error = Some(msg.into());
            } else {
                media.file = Some(path.into());
                media.phase = Phase::Opening;
            }
        }
        let settings = Settings::initial();
        let mut island = island::Island::default();
        let mut queue = Queue::default();
        if let Some(p) = media.file.as_deref() {
            island.expanded = settings.start_expanded;
            let siblings = library::scan_siblings(p);
            let label = library::parent_label(p);
            queue.set(
                p,
                siblings,
                (!label.is_empty()).then_some(label),
            );
        }
        Self {
            settings,
            home_search: TextEdit::default(),
            preferences: false,
            playlist_picker: false,
            settings_tab: SettingsTab::Appearance,
            settings_search: TextEdit::default(),
            settings_focus: None,
            settings_dropdown: None,
            updater: updater::UpdateService::default(),
            eq_store: eq_store::EqStore::initial(),
            eq_settings_scope: EqScope::Audio,
            eq_active_band: None,
            eq_panel_mode: EqPanelMode::None,
            eq_save_input: TextEdit::default(),
            eq_import_input: TextEdit::default(),
            eq_panel_error: None,
            eq_import_target: None,
            last_eq_target: None,
            island,
            hover: island::HoverState::default(),
            library: library::Library::initial(),
            queue,
            covers: covers::Covers::default(),
            source_menu: false,
            playlist_modal: None,
            mini_mode: MiniMode::None,
            pip: false,
            main_window_mini_shaped: false,
            pip_restore: None,
            lyrics: lyrics::LyricsService::default(),
            lyric_view: ui::LyricView::default(),
            music_light: ui::MusicLight::default(),
            lyrics_key: None,
            audio_palette_path: None,
            rotation: 0,
            ab_loop: AbLoop::Off,
            generation: 1,
            adaptive: palette::Adaptive::default(),
            now: 0.,
            wake: None,
            engine: None,
            media,
            video: None,
            surface: NativeSurface::new(),
            return_frame: None,
            ready: false,
            dragging: false,
            panel: None,
            scrub: None,
            adjusting_volume: false,
            seek_hover: None,
            controls: Controls::shown(0., settings.delay_ms),
            pointer: None,
            viewport: None,
            error,
            toast: None,
        }
    }

    fn setup(&mut self, wake: Waker) {
        self.surface.set_waker(wake.clone());
        self.wake = Some(wake);
        if self.media.file.is_some() {
            self.start_engine();
        }
    }

    fn start_engine(&mut self) {
        let wake = self.wake.clone().expect("window setup precedes playback");
        match Engine::new(wake.clone()) {
            Ok((engine, source)) => {
                self.video = Some(video::Video::start(source, self.surface.clone(), wake));
                self.engine = Some(engine);
            }
            Err(e) => {
                self.media = Snapshot::default();
                self.error = Some(format!("启动播放内核失败 · {e}"));
            }
        }
    }

    fn name(&self) -> String {
        self.media
            .file
            .as_deref()
            .map(library::file_label)
            .unwrap_or_else(|| "打开视频或音频".into())
    }

    fn message(&mut self, s: impl Into<String>, tx: &mut Tx) {
        self.feedback(Feedback::Message(s.into()), 1.15, tx);
    }

    fn feedback(&mut self, value: Feedback, duration: f64, tx: &mut Tx) {
        let due = tx.clock() + duration;
        self.toast = Some((value, due));
        tx.wake_at(due);
    }

    fn send(&self, command: Command) {
        if let Some(engine) = &self.engine {
            engine.send(command);
        }
    }

    fn open(&mut self, path: PathBuf, tx: &mut Tx) {
        self.open_internal(path, None, tx);
    }

    fn select_home_source(&mut self, source: library::HomeSource) {
        if self.library.source != source {
            self.home_search = TextEdit::default();
            self.hover.clear();
        }
        self.library.select_source(source);
    }

    fn clear_home_search(&mut self, tx: &mut Tx) {
        self.home_search = TextEdit::default();
        self.hover.clear();
        tx.focus_when_shown("home-search", false);
    }

    fn open_from_home(&mut self, path: PathBuf, tx: &mut Tx) {
        let queue_seed = match self.library.source {
            library::HomeSource::Playlist(idx) => {
                let items: Vec<PathBuf> = self
                    .library
                    .playlist_media
                    .iter()
                    .map(|m| m.path.clone())
                    .collect();
                let label = self.library.playlists.get(idx).map(|p| p.name.clone());
                Some((items, label))
            }
            library::HomeSource::Recent if self.library.recent.len() > 1 => {
                let items: Vec<PathBuf> = self
                    .library
                    .recent
                    .iter()
                    .map(|r| r.path.clone())
                    .collect();
                Some((items, Some("最近播放".into())))
            }
            _ => None,
        };
        self.open_internal(path, queue_seed, tx);
    }

    fn open_internal(
        &mut self,
        path: PathBuf,
        queue_seed: Option<(Vec<PathBuf>, Option<String>)>,
        tx: &mut Tx,
    ) {
        self.panel = None;
        self.source_menu = false;
        self.dragging = false;
        if path.is_dir() {
            let label = library::file_label(&path);
            self.home_search = TextEdit::default();
            self.library.add_folder(path);
            self.message(format!("已创建播放列表 · {label}"), tx);
            tx.animated();
            return;
        }
        if subtitle(&path) {
            if self.is_audio_media()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("lrc"))
            {
                if let Ok(bytes) = std::fs::read(&path) {
                    let text = lyrics::decode_text_bytes(&bytes);
                    if let Some(parsed) = lyrics::parse_lrc(&text, lyrics::LyricSource::LocalFile) {
                        self.lyrics.load_sidecar(parsed);
                        self.lyric_view = ui::LyricView::default();
                        self.message("已载入外挂歌词", tx);
                        tx.animated();
                        return;
                    }
                }
            }
            self.reveal(tx);
            if self.media.loaded() {
                self.send(Command::AddSubtitle(path))
            } else {
                self.message("请先打开视频", tx)
            }
            return;
        }
        if let Err(msg) = library::validate_media(&path) {
            if self.media.file.is_none() {
                self.error = Some(msg.into());
            } else {
                self.reveal(tx);
            }
            self.message(msg, tx);
            tx.animated();
            return;
        }
        if let Some((items, label)) = queue_seed {
            self.queue.set(&path, items, label);
        } else if !self
            .queue
            .items
            .iter()
            .any(|p| library::same_path(p, &path))
        {
            let siblings = library::scan_siblings(&path);
            let label = library::parent_label(&path);
            self.queue
                .set(&path, siblings, (!label.is_empty()).then_some(label));
        } else if let Some(pos) = self
            .queue
            .items
            .iter()
            .position(|p| library::same_path(p, &path))
        {
            self.queue.index = pos;
        }
        self.start_media(path, None, tx);
    }

    fn start_media(&mut self, path: PathBuf, track_feedback: Option<bool>, tx: &mut Tx) {
        self.remember_position();
        self.music_light = ui::MusicLight::default();
        self.library.record_recent(&path, 0., 0.);
        let press = tx.press_point().map(|p| (p.window_x, p.window_y));
        let keep_expanded = self.media.file.is_some() && self.island.expanded && !self.pip;
        let label = library::file_label(&path);
        self.reset_view();
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
        self.pointer = press;
        self.island.expanded = if track_feedback.is_some() {
            keep_expanded
        } else if self.pip {
            false
        } else {
            self.settings.start_expanded
        };
        if let Some(next) = track_feedback {
            self.kick_track_impulse(if next { 1. } else { -1. }, tx);
            self.feedback(
                Feedback::Track {
                    next,
                    title: label,
                },
                1.35,
                tx,
            );
        }
        self.media.file = Some(path.into());
        self.media.phase = Phase::Opening;
        self.sync_audio_assets();
        if self.is_mini() {
            let desired = if self.is_audio_media() {
                MiniMode::AudioIsland
            } else {
                MiniMode::VideoPip
            };
            if desired != self.mini_mode {
                self.switch_mini_mode(desired, tx);
            }
        }
        if self.ready {
            self.load(tx)
        } else if self.engine.is_none() {
            self.start_engine()
        }
    }

    fn open_queue_index(&mut self, idx: usize, track_feedback: Option<bool>, tx: &mut Tx) {
        let Some(path) = self.queue.items.get(idx).cloned() else {
            return;
        };
        if idx != self.queue.index && self.queue.index < self.queue.items.len() {
            self.queue.history.push(self.queue.index);
            if self.queue.history.len() > 64 {
                self.queue.history.remove(0);
            }
        }
        self.queue.index = idx;
        self.start_media(path, track_feedback, tx);
    }

    fn prev_video(&mut self, tx: &mut Tx) {
        if let Some(idx) = self.queue.pick_prev(self.settings.play_order) {
            let Some(path) = self.queue.items.get(idx).cloned() else {
                return;
            };
            self.queue.index = idx;
            self.start_media(path, Some(false), tx);
        } else if self.media.loaded() && self.media.time > 3. {
            self.seek(0., true);
            self.kick_track_impulse(-1., tx);
            self.feedback(
                Feedback::Track {
                    next: false,
                    title: "从头播放".into(),
                },
                1.10,
                tx,
            );
        } else {
            self.kick_track_impulse(-1., tx);
            self.feedback(
                Feedback::Track {
                    next: false,
                    title: "已是第一个视频".into(),
                },
                1.10,
                tx,
            );
        }
        tx.animated();
    }

    fn next_video(&mut self, tx: &mut Tx) {
        let seed = (tx.clock().to_bits()) ^ self.generation.wrapping_mul(0x517cc1b727220a95);
        if let Some(idx) = self.queue.pick_next(self.settings.play_order, true, seed) {
            self.open_queue_index(idx, Some(true), tx);
        } else {
            self.kick_track_impulse(1., tx);
            self.feedback(
                Feedback::Track {
                    next: true,
                    title: "已是最后一个视频".into(),
                },
                1.10,
                tx,
            );
        }
        tx.animated();
    }

    fn cycle_play_order(&mut self, tx: &mut Tx) {
        let next = self.settings.play_order.next();
        self.set_play_order(next, tx);
    }

    fn set_play_order(&mut self, order: PlayOrder, tx: &mut Tx) {
        self.panel = None;
        let next = Settings {
            play_order: order,
            ..self.settings
        };
        self.apply_settings(next, tx);
        self.kick_order_pulse(tx);
        self.feedback(Feedback::Order(order), 1.15, tx);
        tx.animated();
    }

    fn frame_step(&mut self, forward: bool, tx: &mut Tx) {
        if !self.media.loaded() {
            return;
        }
        self.send(Command::FrameStep(forward));
        self.feedback(Feedback::FrameStep(forward), 0.95, tx);
        tx.animated();
    }

    fn rotate_video(&mut self, tx: &mut Tx) {
        if !self.media.loaded() {
            return;
        }
        self.rotation = (self.rotation + 90) % 360;
        self.send(Command::Rotate(self.rotation));
        if self.pip {
            self.sync_pip_aspect(tx);
        }
        self.feedback(Feedback::Rotate(self.rotation), 1.05, tx);
        tx.animated();
    }

    fn cycle_ab_loop(&mut self, tx: &mut Tx) {
        if !self.media.loaded() || self.media.duration <= 0. {
            return;
        }
        let now = self.media.time.clamp(0., self.media.duration);
        self.ab_loop = match self.ab_loop {
            AbLoop::Off => AbLoop::PointA(now),
            AbLoop::PointA(a) => {
                if (now - a).abs() < 0.35 {
                    AbLoop::Off
                } else {
                    let (start, end) = if now >= a { (a, now) } else { (now, a) };
                    self.seek(start, true);
                    AbLoop::Range { a: start, b: end }
                }
            }
            AbLoop::Range { .. } => AbLoop::Off,
        };
        self.feedback(Feedback::AbLoop(self.ab_loop), 1.25, tx);
        tx.animated();
    }

    fn pip_aspect(&self) -> (f32, f32) {
        let (mut w, mut h) = self
            .media
            .video
            .as_ref()
            .filter(|v| v.width > 0 && v.height > 0)
            .map(|v| (v.width as f32, v.height as f32))
            .unwrap_or((16., 9.));
        if self.rotation % 180 == 90 {
            std::mem::swap(&mut w, &mut h);
        }
        let ratio = (w / h).clamp(0.55, 2.45);
        (ratio * 100., 100.)
    }

    fn pip_target_size(&self) -> (f32, f32) {
        let (aw, ah) = self.pip_aspect();
        let ratio = aw / ah;
        if ratio >= 1.0 {
            let w = 420.0_f32;
            let h = (w / ratio).round().clamp(160., 340.);
            (w, h)
        } else {
            let h = 420.0_f32;
            let w = (h * ratio).round().clamp(240., 360.);
            (w, h)
        }
    }

    pub(crate) fn is_audio_media(&self) -> bool {
        if self.media.is_audio_only() {
            return true;
        }
        self.media.video.is_none()
            && self
                .media
                .file
                .as_deref()
                .is_some_and(library::is_audio)
    }

    pub(crate) fn audio_title_artist(&self) -> (String, Option<String>) {
        if let Some(q) = &self.lyrics.query {
            let title = q.title.trim();
            if !title.is_empty() {
                let artist = q
                    .artist
                    .as_deref()
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                    .map(str::to_owned);
                return (title.to_owned(), artist);
            }
        }
        if let Some(a) = &self.media.audio {
            let title = a
                .title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| self.name());
            let artist = a
                .artist
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            return (title, artist);
        }
        (self.name(), None)
    }

    pub(crate) fn is_mini(&self) -> bool {
        self.mini_mode != MiniMode::None
    }

    pub(crate) fn is_audio_island(&self) -> bool {
        self.mini_mode == MiniMode::AudioIsland
    }

    fn sync_audio_assets(&mut self) {
        let Some(path) = self.media.file.as_deref().map(Path::to_path_buf) else {
            self.lyrics.clear();
            self.lyrics_key = None;
            return;
        };
        if !self.is_audio_media() {
            self.lyrics.clear();
            self.lyrics_key = None;
            return;
        }
        self.covers.visible(&covers::CoverKey::artwork(&path), true);
        let title = self.media.audio.as_ref().and_then(|a| a.title.clone());
        let artist = self.media.audio.as_ref().and_then(|a| a.artist.clone());
        let key = (path.clone(), title, artist);
        if self.lyrics_key.as_ref() != Some(&key) {
            self.lyrics_key = Some(key);
            self.lyrics.request(
                &path,
                self.media.audio.as_ref(),
                self.media.duration,
                self.settings.online_lyrics,
                self.wake.as_ref(),
            );
        }
    }

    fn sync_pip_aspect(&self, tx: &mut Tx) {
        let aspect = self.pip_aspect();
        tx.set_window_aspect_ratio(Some(aspect));
    }

    fn toggle_mini(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        } else if self.media.file.is_some() {
            self.enter_mini(tx);
        }
    }

    fn sync_audio_palette(&mut self, now: f64) -> bool {
        if !self.is_audio_media() || self.settings.accent != Accent::Video {
            return false;
        }
        let Some(file) = self.media.file.as_deref() else {
            return false;
        };
        if self.audio_palette_path.as_deref() == Some(file) {
            return false;
        }
        let Some(pal) = self.covers.palette(&covers::CoverKey::artwork(file)) else {
            return false;
        };
        self.audio_palette_path = Some(file.to_path_buf());
        self.adaptive.set_target(pal, now);
        true
    }

    pub(crate) fn sync_audio_overlay(&self) {
        if !self.is_audio_island() {
            return;
        }
        if let Some(overlay) = audio_overlay() {
            let snap = ui::AudioIslandSnapshot::from_player(self);
            overlay.update_if(move |st, tx| st.apply(snap, tx));
        }
    }

    fn apply_mini_window(&mut self, mode: MiniMode, tx: &mut Tx) {
        let handle = main_window();
        let placement = handle.as_ref().and_then(WindowHandle::placement);
        let scale = placement
            .map(|p| p.scale)
            .filter(|&s| s > 0. && s.is_finite())
            .unwrap_or(f64::from(tx.scale()).max(1.));
        let work_area = placement
            .and_then(|p| p.work_area)
            .or_else(|| handle.as_ref().and_then(WindowHandle::display).map(|d| d.work_area()));
        match mode {
            MiniMode::VideoPip => {
                if let Some(overlay) = audio_overlay() {
                    overlay.hide();
                    overlay.update(|st, _| st.reset_hover());
                }
                if let Some(app) = main_app() {
                    app.show();
                } else if let Some(h) = &handle {
                    h.show();
                }
                tx.set_full_screen(false);
                if let Some(h) = &handle {
                    h.set_always_on_top(true);
                }
                let (pip_w, pip_h) = self.pip_target_size();
                let aspect = self.pip_aspect();
                tx.set_window_backdrop(self.settings.backdrop());
                tx.set_window_size_limits(Some((256., 144.)), Some((720., 540.)));
                tx.set_window_aspect_ratio(Some(aspect));
                if let Some(((wx, wy), (ww, wh))) = work_area {
                    let margin = 24.;
                    let x = (f64::from(wx + ww as i32) / scale) as f32 - pip_w - margin;
                    let y = (f64::from(wy + wh as i32) / scale) as f32 - pip_h - margin;
                    tx.set_window_frame([x, y, pip_w, pip_h]);
                } else {
                    tx.resize_window((pip_w, pip_h));
                }
                self.main_window_mini_shaped = true;
            }
            MiniMode::AudioIsland => {
                if let Some(overlay) = audio_overlay() {
                    // Production desktop path: host the floating Dynamic Island pill inside a
                    // native transparent click-through Overlay and hide the main window cleanly.
                    let snap = ui::AudioIslandSnapshot::from_player(self);
                    overlay.update(move |st, _| {
                        st.reset_hover();
                        st.snap = snap;
                    });
                    overlay.show();
                    if let Some(app) = main_app() {
                        app.hide();
                    } else if let Some(h) = &handle {
                        h.hide();
                    }
                } else {
                    // Single-window fallback for unit tests & real-GPU playback_test captures.
                    const CANVAS_W: f32 = 680.;
                    const CANVAS_H: f32 = ui::AUDIO_OVERLAY_H;
                    tx.set_full_screen(false);
                    if let Some(h) = &handle {
                        h.set_always_on_top(true);
                    }
                    tx.set_window_aspect_ratio(None);
                    tx.set_window_backdrop(rune::WindowBackdrop::None);
                    tx.set_window_size_limits(Some((420., CANVAS_H)), Some((760., CANVAS_H)));
                    if let Some(((wx, wy), (ww, _))) = work_area {
                        let work_x = (f64::from(wx) / scale) as f32;
                        let work_y = (f64::from(wy) / scale) as f32;
                        let work_w = (f64::from(ww) / scale) as f32;
                        let x = (work_x + (work_w - CANVAS_W) * 0.5).round();
                        let y = (work_y + 2.).round();
                        tx.set_window_frame([x, y, CANVAS_W, CANVAS_H]);
                    } else {
                        tx.resize_window((CANVAS_W, CANVAS_H));
                    }
                    self.main_window_mini_shaped = true;
                }
            }
            MiniMode::None => {}
        }
    }

    fn switch_mini_mode(&mut self, mode: MiniMode, tx: &mut Tx) {
        if mode == MiniMode::None {
            self.exit_mini(tx);
            return;
        }
        self.mini_mode = mode;
        self.pip = mode == MiniMode::VideoPip;
        self.island.expanded = false;
        self.island.audio_island_hovered = false;
        self.island.audio_island_hover_w = 0.;
        self.reset_volume_bar();
        self.apply_mini_window(mode, tx);
        self.reveal(tx);
        tx.animated();
    }

    fn enter_mini(&mut self, tx: &mut Tx) {
        if self.is_mini() || self.media.file.is_none() {
            return;
        }
        self.panel = None;
        self.preferences = false;
        self.playlist_picker = false;
        self.source_menu = false;
        self.playlist_modal = None;
        self.hover.clear();

        let fallback_size = self.viewport.unwrap_or((992., 558.));
        let handle = main_window();
        let placement = handle.as_ref().and_then(WindowHandle::placement);
        let scale = placement
            .map(|p| p.scale)
            .filter(|&s| s > 0. && s.is_finite())
            .unwrap_or(f64::from(tx.scale()).max(1.));
        let restore = if let Some(p) = placement {
            let (pos, sz) = p.restore.unwrap_or((p.position, p.content_size));
            let w = (f64::from(sz.0) / scale) as f32;
            let h = (f64::from(sz.1) / scale) as f32;
            let x = (f64::from(pos.0) / scale) as f32;
            let y = (f64::from(pos.1) / scale) as f32;
            let valid = w >= 200. && h >= 140.;
            PipRestore {
                size: if valid { (w, h) } else { fallback_size },
                frame: valid.then_some([x, y, w, h]),
                maximized: p.maximized,
                full_screen: p.full_screen,
            }
        } else {
            PipRestore {
                size: fallback_size,
                frame: None,
                maximized: tx.window_maximized(),
                full_screen: false,
            }
        };

        let mode = if self.is_audio_media() {
            MiniMode::AudioIsland
        } else {
            MiniMode::VideoPip
        };
        self.mini_mode = mode;
        self.pip = mode == MiniMode::VideoPip;
        self.pip_restore = Some(restore);
        self.island.expanded = false;
        self.island.audio_island_hovered = false;
        self.island.audio_island_hover_w = 0.;
        self.reset_volume_bar();
        self.apply_mini_window(mode, tx);
        if mode == MiniMode::VideoPip {
            self.feedback(Feedback::Pip(true), 1.0, tx);
        }
        self.reveal(tx);
        tx.animated();
    }

    #[cfg(feature = "playback-test")]
    fn enter_pip(&mut self, tx: &mut Tx) {
        self.enter_mini(tx);
    }

    fn exit_mini(&mut self, tx: &mut Tx) {
        if !self.is_mini() {
            return;
        }
        let was_pip = self.mini_mode == MiniMode::VideoPip;
        let was_audio_island = self.mini_mode == MiniMode::AudioIsland;
        let reshaped = self.main_window_mini_shaped;
        self.mini_mode = MiniMode::None;
        self.pip = false;
        self.main_window_mini_shaped = false;
        self.island.audio_island_hovered = false;
        self.island.audio_island_hover_w = 0.;
        let restore = self.pip_restore.take();

        if was_audio_island {
            self.adjusting_volume = false;
            self.reset_volume_bar();
        }
        if let Some(overlay) = audio_overlay() {
            if was_audio_island && self.settings.motion {
                // Start restoring the player while the floating card folds back and fades.
                overlay.update(|st, tx| {
                    st.reset_hover();
                    st.snap.feedback = None;
                    st.snap.volume_dragging = false;
                    tx.animated();
                });
                overlay.fade_out(std::time::Duration::from_millis(190));
            } else {
                overlay.hide();
                overlay.update(|st, _| st.reset_hover());
            }
            if was_audio_island {
                if let Some(app) = main_app() {
                    app.open();
                } else if let Some(h) = main_window() {
                    h.open();
                }
            }
        }

        if reshaped {
            if let Some(h) = main_window() {
                h.set_always_on_top(false);
            }
            tx.set_window_backdrop(self.settings.backdrop());
            tx.set_window_aspect_ratio(None);
            tx.set_window_size_limits(Some((400., 280.)), None);
            if let Some(r) = restore {
                if let Some(frame) = r.frame {
                    tx.set_window_frame(frame);
                } else {
                    tx.resize_window(r.size);
                }
                if r.full_screen {
                    tx.set_full_screen(true);
                } else if r.maximized && !tx.window_maximized() {
                    tx.toggle_maximized();
                }
            } else {
                tx.resize_window((992., 558.));
            }
        }
        if self.media.loaded() {
            if was_pip {
                self.feedback(Feedback::Pip(false), 0.9, tx);
            }
            self.reveal(tx);
        }
        tx.animated();
    }

    fn exit_pip(&mut self, tx: &mut Tx) {
        self.exit_mini(tx);
    }

    fn reset_view(&mut self) {
        self.media = Snapshot::default();
        self.scrub = None;
        self.adjusting_volume = false;
        self.seek_hover = None;
        self.panel = None;
        self.pointer = None;
        self.error = None;
        self.toast = None;
        self.rotation = 0;
        self.ab_loop = AbLoop::Off;
        self.controls = Controls::shown(0., self.settings.delay_ms);
        self.home_search = TextEdit::default();
        self.preferences = false;
        self.playlist_picker = false;
        self.clear_settings_search();
        self.settings_dropdown = None;
        self.source_menu = false;
        self.playlist_modal = None;
        self.island = island::Island::default();
        self.hover.clear();
        self.adaptive = palette::Adaptive::default();
        self.generation += 1;
        self.sync_sampling();
        self.surface.clear();
        self.return_frame = None;
        self.lyrics.clear();
        self.lyric_view = ui::LyricView::default();
        self.lyrics_key = None;
        self.audio_palette_path = None;
    }

    fn remember_position(&mut self) {
        if let Some(file) = self.media.file.as_deref()
            && self.media.loaded()
        {
            let time = if !self.settings.remember_position {
                0.
            } else if self.media.phase == Phase::Ended && self.media.duration > 0. {
                self.media.duration
            } else {
                self.media.time
            };
            self.library.record_recent(file, time, self.media.duration);
        }
    }

    fn show_playlist(&mut self, tx: &mut Tx) {
        self.library.source = library::HomeSource::Recent;
        self.home(tx);
    }

    fn home(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        }
        self.remember_position();
        // Keep the displayed GPU frame alive across Stop without reading its pixels back.
        let returning = if self.media.loaded()
            && let Some(file) = self.media.file.as_deref()
            && let Some(frame) = self.surface.latest_video_frame()
        {
            let picture = NativeSurface::new();
            picture.push_video_frame(&frame);
            Some(ReturnFrame {
                picture,
                key: covers::CoverKey::new(&self.library, file),
                start: tx.clock(),
            })
        } else {
            None
        };
        self.send(Command::Stop);
        self.reset_view();
        self.return_frame = returning;
        self.library.rescan();
        if self.library.source == library::HomeSource::Recent
            && let Some(frame) = &self.return_frame
        {
            self.covers.visible(&frame.key, true);
        }
        self.dragging = false;
        tx.set_full_screen(false);
        tx.set_title("Player Land");
        if self.settings.motion {
            tx.animated();
        } else {
            tx.instant();
        }
    }

    fn open_playlist_picker(&mut self, tx: &mut Tx) {
        if self.is_mini() {
            self.exit_mini(tx);
        }
        self.panel = None;
        self.preferences = false;
        self.playlist_modal = None;
        self.source_menu = false;
        self.home_search = TextEdit::default();
        self.playlist_picker = true;
        self.hover.clear();
        tx.animated();
    }

    fn close_playlist_picker(&mut self, tx: &mut Tx) {
        if !self.playlist_picker {
            return;
        }
        self.playlist_picker = false;
        self.source_menu = false;
        self.home_search = TextEdit::default();
        self.hover.clear();
        if self.media.loaded() {
            self.reveal(tx);
        }
        tx.animated();
    }

    fn open_playlist_modal(&mut self, tx: &mut Tx) {
        self.source_menu = false;
        self.hover.clear();
        self.playlist_modal = Some(PlaylistDraft::default());
        tx.focus_when_shown("playlist-name-input", false);
        tx.animated();
    }

    fn edit_playlist_modal(&mut self, idx: usize, tx: &mut Tx) {
        let Some(pl) = self.library.playlists.get(idx).cloned() else {
            return;
        };
        self.source_menu = false;
        self.hover.clear();
        let mut name = TextEdit::new(&pl.name);
        name.set_caret(pl.name.len());
        self.playlist_modal = Some(PlaylistDraft {
            editing: Some(idx),
            name,
            folders: pl.folders,
            files: pl.files,
            url_input: TextEdit::default(),
            source_kind: PlaylistSourceKind::LocalFolder,
            source_picker_open: false,
            error: None,
        });
        tx.focus_when_shown("playlist-name-input", false);
        tx.animated();
    }

    fn close_playlist_modal(&mut self, tx: &mut Tx) {
        self.playlist_modal = None;
        self.hover.clear();
        tx.animated();
    }

    fn pick_playlist_folder(&mut self, tx: &mut Tx) {
        if let Some(d) = &mut self.playlist_modal {
            d.source_picker_open = false;
            d.error = None;
        }
        let options = FileDialogOptions {
            title: "添加文件夹到播放列表".into(),
            ..Default::default()
        };
        tx.open_folder(options, |s: &mut Player, result, tx| match result {
            Ok(Some(dir)) => {
                if let Some(d) = &mut s.playlist_modal {
                    if !d.folders.iter().any(|f| library::same_path(f, &dir)) {
                        d.folders.push(dir);
                    }
                    d.error = None;
                    tx.animated();
                }
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(d) = &mut s.playlist_modal {
                    d.error = Some(format!("无法打开文件夹选择窗口 · {e}"));
                    tx.animated();
                }
            }
        });
    }

    fn pick_playlist_file(&mut self, tx: &mut Tx) {
        if let Some(d) = &mut self.playlist_modal {
            d.source_picker_open = false;
            d.error = None;
        }
        let options = FileDialogOptions {
            title: "添加音视频文件到播放列表".into(),
            ..Default::default()
        }
        .filter("视频与音频", library::MEDIA_EXTS);
        tx.open_file(options, |s: &mut Player, result, tx| match result {
            Ok(Some(file)) => {
                if let Some(d) = &mut s.playlist_modal {
                    match library::validate_media(&file) {
                        Ok(()) => {
                            if !d.files.iter().any(|f| library::same_path(f, &file)) {
                                d.files.push(file);
                            }
                            d.error = None;
                        }
                        Err(msg) => d.error = Some(msg.into()),
                    }
                    tx.animated();
                }
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(d) = &mut s.playlist_modal {
                    d.error = Some(format!("无法打开文件选择窗口 · {e}"));
                    tx.animated();
                }
            }
        });
    }

    fn add_playlist_url(&mut self, tx: &mut Tx) -> bool {
        let Some(d) = &mut self.playlist_modal else {
            return false;
        };
        match library::validate_stream_url(&d.url_input.text) {
            Ok(url) => {
                if !d.files.iter().any(|f| library::same_path(f, &url)) {
                    d.files.push(url);
                }
                d.url_input = TextEdit::default();
                d.error = None;
                tx.animated();
                true
            }
            Err(msg) => {
                d.error = Some(msg.into());
                tx.animated();
                false
            }
        }
    }

    fn commit_playlist_modal(&mut self, tx: &mut Tx) {
        let pending_url = self.playlist_modal.as_ref().is_some_and(|d| {
            d.source_kind == PlaylistSourceKind::StreamUrl && !d.url_input.text.trim().is_empty()
        });
        if pending_url && !self.add_playlist_url(tx) {
            return;
        }
        let Some(d) = self.playlist_modal.as_mut() else {
            return;
        };
        let has_name = !d.name.text.trim().is_empty();
        if !has_name && d.folders.is_empty() && d.files.is_empty() {
            d.error = Some("请输入播放列表名称或添加至少一个媒体来源".into());
            tx.animated();
            return;
        }
        let draft = self.playlist_modal.take().unwrap();
        let edited = draft.editing;
        let idx = if let Some(idx) = edited {
            self.library
                .update_playlist(idx, draft.name.text.clone(), draft.folders, draft.files);
            idx
        } else {
            self.library
                .create_playlist(draft.name.text.clone(), draft.folders, draft.files)
        };
        self.home_search = TextEdit::default();
        self.covers.clear();
        self.hover.clear();
        if let Some(pl) = self.library.playlists.get(idx) {
            let verb = if edited.is_some() { "已更新" } else { "已创建" };
            self.message(format!("{verb}播放列表 · {}", pl.name), tx);
        }
        tx.animated();
    }

    fn active_eq_scope(&self) -> EqScope {
        if self.is_audio_media() {
            EqScope::Audio
        } else {
            EqScope::Video
        }
    }

    fn active_playlist_name(&self) -> Option<String> {
        if let Some(label) = self
            .queue
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "最近播放")
        {
            return Some(label.to_owned());
        }
        if let Some(path) = self.media.file.as_deref() {
            for pl in &self.library.playlists {
                if pl.files.iter().any(|f| library::same_path(f, path))
                    || pl
                        .folders
                        .iter()
                        .any(|dir| path.starts_with(dir))
                {
                    return Some(pl.name.clone());
                }
            }
        }
        None
    }

    fn active_eq_target(&self) -> eq_store::EqTarget {
        let media_scope = self.active_eq_scope();
        match self.settings.eq_scope_mode {
            EqScopeMode::Global => eq_store::EqTarget::Global(media_scope),
            EqScopeMode::Playlist => match self.active_playlist_name() {
                Some(name) => eq_store::EqTarget::Playlist(name),
                None => eq_store::EqTarget::Global(media_scope),
            },
            EqScopeMode::File => match self.media.file.as_deref() {
                Some(path) => eq_store::EqTarget::File {
                    key: eq_store::file_scope_key(path),
                    label: self.name(),
                    audio: self.is_audio_media(),
                },
                None => eq_store::EqTarget::Global(media_scope),
            },
        }
    }

    fn eq_for(&self, scope: EqScope) -> EqualizerSettings {
        match scope {
            EqScope::Audio => self.settings.audio_eq,
            EqScope::Video => self.settings.video_eq,
        }
    }

    fn eq_for_target(&self, target: &eq_store::EqTarget) -> EqualizerSettings {
        match target {
            eq_store::EqTarget::Global(scope) => self.eq_for(*scope),
            eq_store::EqTarget::Playlist(name) => self
                .eq_store
                .playlist_get(name)
                .unwrap_or_else(|| self.eq_for(self.active_eq_scope())),
            eq_store::EqTarget::File { key, audio, .. } => self
                .eq_store
                .file_get(key)
                .or_else(|| {
                    self.active_playlist_name()
                        .and_then(|pl| self.eq_store.playlist_get(&pl))
                })
                .unwrap_or_else(|| {
                    self.eq_for(if *audio {
                        EqScope::Audio
                    } else {
                        EqScope::Video
                    })
                }),
        }
    }

    fn active_eq(&self) -> EqualizerSettings {
        self.eq_for_target(&self.active_eq_target())
    }

    fn write_eq_target(
        &mut self,
        target: &eq_store::EqTarget,
        eq: EqualizerSettings,
        persist: bool,
        tx: &mut Tx,
    ) {
        match target {
            eq_store::EqTarget::Global(scope) => {
                match scope {
                    EqScope::Audio => self.settings.audio_eq = eq,
                    EqScope::Video => self.settings.video_eq = eq,
                }
                if persist {
                    if let Err(e) = self.settings.save() {
                        self.feedback(Feedback::Message(format!("设置未保存 · {e}")), 3., tx);
                    }
                }
            }
            eq_store::EqTarget::Playlist(name) => {
                self.eq_store.playlist_set(name, eq);
                if persist {
                    if let Err(e) = self.eq_store.save() {
                        self.feedback(Feedback::Message(format!("均衡器未保存 · {e}")), 3., tx);
                    }
                }
            }
            eq_store::EqTarget::File { key, .. } => {
                self.eq_store.file_set(key, eq);
                if persist {
                    if let Err(e) = self.eq_store.save() {
                        self.feedback(Feedback::Message(format!("均衡器未保存 · {e}")), 3., tx);
                    }
                }
            }
        }
        if self.media.file.is_some() && &self.active_eq_target() == target {
            self.sync_equalizer();
        }
    }

    fn sync_equalizer(&mut self) {
        if self.media.file.is_none() {
            self.last_eq_target = None;
            return;
        }
        let target = self.active_eq_target();
        let gains = self.eq_for_target(&target).active_gains_db();
        self.last_eq_target = Some(target);
        self.send(Command::Equalizer(gains));
    }

    fn toggle_eq(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        let mut eq = self.eq_for_target(target);
        eq.enabled = !eq.enabled;
        self.write_eq_target(target, eq, true, tx);
        tx.animated();
    }

    fn set_eq_preset_entry(&mut self, target: &eq_store::EqTarget, entry_id: &str, tx: &mut Tx) {
        let Some(entry) = self.eq_store.presets.iter().find(|p| p.id == entry_id).cloned() else {
            return;
        };
        let mut eq = self.eq_for_target(target);
        eq.bands = entry.bands;
        eq.preset = EqPreset::ALL
            .into_iter()
            .find(|&p| p != EqPreset::Custom && p.half_db_bands() == entry.bands)
            .unwrap_or(EqPreset::Custom);
        if !eq.is_flat() {
            eq.enabled = true;
        }
        self.write_eq_target(target, eq, true, tx);
        tx.animated();
    }

    fn set_eq_band(
        &mut self,
        target: &eq_store::EqTarget,
        idx: usize,
        half_db: i8,
        persist: bool,
        tx: &mut Tx,
    ) {
        let mut eq = self.eq_for_target(target);
        eq.set_band(idx, half_db);
        self.write_eq_target(target, eq, persist, tx);
        tx.animated();
    }

    fn commit_eq(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        match target {
            eq_store::EqTarget::Global(_) => {
                if let Err(e) = self.settings.save() {
                    self.feedback(Feedback::Message(format!("设置未保存 · {e}")), 3., tx);
                }
            }
            eq_store::EqTarget::Playlist(_) | eq_store::EqTarget::File { .. } => {
                if let Err(e) = self.eq_store.save() {
                    self.feedback(Feedback::Message(format!("均衡器未保存 · {e}")), 3., tx);
                }
            }
        }
        tx.animated();
    }

    fn reset_eq(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        let mut eq = self.eq_for_target(target);
        eq.reset();
        self.write_eq_target(target, eq, true, tx);
        tx.animated();
    }

    fn set_eq_panel_mode(&mut self, mode: EqPanelMode, tx: &mut Tx) {
        self.eq_panel_mode = if self.eq_panel_mode == mode {
            EqPanelMode::None
        } else {
            mode
        };
        self.eq_panel_error = None;
        match self.eq_panel_mode {
            EqPanelMode::Save => {
                if self.eq_save_input.text.trim().is_empty() {
                    let count = self
                        .eq_store
                        .presets
                        .iter()
                        .filter(|p| matches!(p.source, eq_store::EqPresetSource::User))
                        .count()
                        + 1;
                    self.eq_save_input = TextEdit::new(format!("自定义预设 {count}"));
                }
                tx.focus_when_shown("eq-save-input", false);
            }
            EqPanelMode::Import => {
                tx.focus_when_shown("eq-import-input", false);
            }
            _ => {}
        }
        tx.animated();
    }

    fn save_current_eq_preset(&mut self, target: &eq_store::EqTarget, tx: &mut Tx) {
        let eq = self.eq_for_target(target);
        let name = self.eq_save_input.text.trim().to_owned();
        match self.eq_store.save_custom_preset(&name, eq.bands) {
            Ok(_) => {
                self.eq_save_input = TextEdit::default();
                self.eq_panel_mode = EqPanelMode::None;
                self.eq_panel_error = None;
                let _ = self.eq_store.save();
                self.message(format!("已保存预设 · {name}"), tx);
                tx.animated();
            }
            Err(msg) => {
                self.eq_panel_error = Some(msg.into());
                tx.animated();
            }
        }
    }

    fn delete_eq_preset(&mut self, id: &str, tx: &mut Tx) {
        if self.eq_store.delete_preset(id) {
            let _ = self.eq_store.save();
            tx.animated();
        }
    }

    fn restore_builtin_eq_presets(&mut self, tx: &mut Tx) {
        self.eq_store.restore_builtins();
        let _ = self.eq_store.save();
        self.message("已恢复全部系统默认预设", tx);
        tx.animated();
    }

    fn apply_imported_batch(
        &mut self,
        target: &eq_store::EqTarget,
        entries: Vec<eq_store::EqPresetEntry>,
        origin: &str,
        tx: &mut Tx,
    ) {
        let first_name = entries.first().map(|e| e.name.clone());
        let count = self.eq_store.merge_imported(entries);
        if count > 0 {
            let _ = self.eq_store.save();
            if let Some(name) = first_name
                && let Some(id) = self
                    .eq_store
                    .presets
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .map(|p| p.id.clone())
            {
                self.set_eq_preset_entry(target, &id, tx);
            }
            self.eq_import_input = TextEdit::default();
            self.eq_panel_error = None;
            self.eq_panel_mode = EqPanelMode::None;
            self.message(format!("已从{origin}导入 {count} 个均衡器预设"), tx);
            tx.animated();
        }
    }

    fn import_eq_from_input(&mut self, target: eq_store::EqTarget, tx: &mut Tx) {
        let raw = self.eq_import_input.text.trim().to_owned();
        if raw.is_empty() {
            self.eq_panel_error = Some("请粘贴 GitHub / 在线链接，或直接粘贴 JSON / AutoEQ / AI 预设文本".into());
            tx.animated();
            return;
        }
        if raw.starts_with("http://") || raw.starts_with("https://") {
            self.eq_import_target = Some(target);
            self.eq_panel_error = None;
            if let Err(err) = self.eq_store.start_url_import(raw, self.wake.clone()) {
                self.eq_panel_error = Some(err);
                self.eq_import_target = None;
            }
            tx.animated();
        } else {
            match eq_store::parse_presets_text(&raw, "AI 预设", "AI / 文本") {
                Ok(entries) => self.apply_imported_batch(&target, entries, "文本", tx),
                Err(err) => {
                    self.eq_panel_error = Some(err);
                    tx.animated();
                }
            }
        }
    }

    fn import_eq_from_file(&mut self, target: eq_store::EqTarget, tx: &mut Tx) {
        self.eq_panel_error = None;
        let options = FileDialogOptions {
            title: "导入均衡器预设（支持 JSON / AutoEQ / EqualizerAPO / TXT）".into(),
            ..Default::default()
        }
        .filter("均衡器预设文件", &["json", "txt", "apo", "eq", "cfg"]);
        tx.open_file(options, move |s: &mut Player, result, tx| match result {
            Ok(Some(path)) => match eq_store::read_bounded_text(&path, eq_store::MAX_IMPORT_BYTES) {
                Ok(text) => {
                    let stem = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("导入预设");
                    match eq_store::parse_presets_text(&text, stem, "文件") {
                        Ok(entries) => s.apply_imported_batch(&target, entries, "文件", tx),
                        Err(err) => {
                            s.eq_panel_error = Some(err);
                            tx.animated();
                        }
                    }
                }
                Err(e) => {
                    s.eq_panel_error = Some(format!("无法读取预设文件 · {e}"));
                    tx.animated();
                }
            },
            Ok(None) => {}
            Err(e) => {
                s.eq_panel_error = Some(format!("无法打开文件窗口 · {e}"));
                tx.animated();
            }
        });
    }

    fn export_eq_preset(&mut self, target: &eq_store::EqTarget, export_all: bool, tx: &mut Tx) {
        let entries = if export_all {
            self.eq_store.presets.clone()
        } else {
            let eq = self.eq_for_target(target);
            let name = self
                .eq_store
                .matching_preset(eq.bands)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| target.badge_text());
            vec![eq_store::EqPresetEntry {
                id: "export".into(),
                name,
                bands: eq.bands,
                source: eq_store::EqPresetSource::User,
            }]
        };
        let payload = eq_store::export_presets_json(&entries);
        let default_name = if export_all {
            "player-land-eq-presets.json".to_owned()
        } else {
            format!(
                "{}.json",
                entries[0]
                    .name
                    .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_")
            )
        };
        let options = FileDialogOptions {
            title: if export_all {
                "导出全部均衡器预设池".into()
            } else {
                "导出当前均衡器预设".into()
            },
            file_name: Some(default_name),
            ..Default::default()
        }
        .filter("Player Land 均衡器预设 (JSON)", &["json"]);
        tx.save_file(options, move |s: &mut Player, result, tx| match result {
            Ok(Some(path)) => match std::fs::write(&path, &payload) {
                Ok(()) => s.message("已导出均衡器预设", tx),
                Err(e) => s.message(format!("导出失败 · {e}"), tx),
            },
            Ok(None) => {}
            Err(e) => s.message(format!("无法打开保存窗口 · {e}"), tx),
        });
    }

    fn sync_sampling(&self) {
        if self.media.loaded() {
            self.send(Command::MusicMeter(self.settings.motion && self.is_audio_media()));
        }
        if let Some(video) = &self.video {
            let enabled = self.media.loaded() && self.settings.accent == Accent::Video;
            video.sampling(if enabled { self.generation } else { 0 });
        }
    }

    fn load(&mut self, tx: &mut Tx) {
        let Some(path) = self.media.file.as_deref() else {
            return;
        };
        self.send(Command::Open(path.to_path_buf()));
        self.sync_equalizer();
        self.position_captions();
        tx.set_title(format!("{} · Player Land", self.name()));
        self.reveal(tx);
    }

    fn browse(&mut self, sub: bool, tx: &mut Tx) {
        self.panel = None;
        self.seek_hover = None;
        self.source_menu = false;
        let mut options = FileDialogOptions {
            title: if sub {
                "打开外挂字幕"
            } else {
                "打开视频"
            }
            .into(),
            ..Default::default()
        };
        if sub {
            options = options.filter(
                "字幕",
                &["srt", "ass", "ssa", "vtt", "sub", "sup", "idx", "lrc"],
            )
        } else {
            options = options.filter("视频与音频", library::MEDIA_EXTS)
        }
        tx.open_file(options, |s: &mut Player, result, tx| match result {
            Ok(Some(file)) => s.open(file, tx),
            Ok(None) => {}
            Err(e) => s.message(format!("无法打开选择窗口 · {e}"), tx),
        });
    }

    fn show(&mut self, panel: Panel) {
        self.seek_hover = None;
        self.hover.clear();
        self.panel = if self.panel == Some(panel) {
            None
        } else {
            Some(panel)
        };
    }

    fn toggle(&mut self, _tx: &mut Tx) {
        self.panel = None;
        if self.media.loaded() {
            self.send(Command::TogglePause);
        }
    }

    fn seek(&mut self, seconds: f64, exact: bool) {
        self.lyric_view.follow();
        self.send(Command::Seek { seconds, exact });
    }

    fn jump(&mut self, amount: f64, tx: &mut Tx) {
        self.send(Command::Jump(amount));
        let delta = match &self.toast {
            Some((Feedback::Jump(prev), _)) if prev.signum() == amount.signum() => prev + amount,
            _ => amount,
        };
        self.feedback(Feedback::Jump(delta), 1.10, tx);
        self.kick_jump_impulse(amount as f32, tx);
    }

    fn change_volume(&mut self, value: f64, tx: &mut Tx) {
        let value = value.round().clamp(0., 100.);
        self.send(Command::Volume(value));
        self.media.volume = value;
        self.media.muted = false;
        if self.island.expanded && self.controls.visible() {
            self.expand_volume_for(1.25, tx);
        }
        let was_vol = matches!(self.toast, Some((Feedback::Volume, _)));
        self.feedback(Feedback::Volume, 1.05, tx);
        if !was_vol {
            tx.animated();
        }
    }

    fn step_volume(&mut self, delta: f64, tx: &mut Tx) {
        let raw = self.media.volume + delta;
        if raw > 100. {
            self.kick_volume_stretch(1., tx);
        } else if raw < 0. {
            self.kick_volume_stretch(-1., tx);
        } else {
            self.set_volume_stretch(0., tx);
        }
        self.change_volume(raw, tx);
    }

    fn drag_volume(&mut self, raw_ratio: f64, dragging: bool, tx: &mut Tx) {
        if dragging {
            let excess = if raw_ratio > 1. {
                (raw_ratio - 1.) as f32
            } else if raw_ratio < 0. {
                raw_ratio as f32
            } else {
                0.
            };
            self.set_volume_stretch(island::rubber_band(excess), tx);
        } else {
            self.set_volume_stretch(0., tx);
        }
        self.change_volume(raw_ratio * 100., tx);
    }

    fn toggle_mute(&mut self, tx: &mut Tx) {
        if self.media.muted || self.media.volume <= 0.5 {
            self.media.muted = false;
            self.send(Command::Mute(false));
            if self.media.volume <= 0.5 {
                self.media.volume = 50.;
                self.send(Command::Volume(50.));
            }
        } else {
            self.media.muted = true;
            self.send(Command::Mute(true));
        }
        if self.island.expanded && self.controls.visible() {
            self.expand_volume_for(1.25, tx);
        }
        self.feedback(Feedback::Volume, 1.05, tx);
        tx.animated();
    }

    fn set_speed(&mut self, rate: f64, tx: &mut Tx) {
        self.media.speed = rate;
        self.send(Command::Speed(rate));
        self.feedback(Feedback::Speed(rate), 1.15, tx);
        tx.animated();
    }

    fn step_speed(&mut self, dir: i32, tx: &mut Tx) {
        const RATES: [f64; 6] = [0.5, 0.75, 1., 1.25, 1.5, 2.];
        let cur = RATES
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (*a - self.media.speed)
                    .abs()
                    .total_cmp(&(*b - self.media.speed).abs())
            })
            .map(|(i, _)| i)
            .unwrap_or(2);
        let next = (cur as i32 + dir).clamp(0, (RATES.len() - 1) as i32) as usize;
        self.set_speed(RATES[next], tx);
    }

    fn position_captions(&self) {
        if let Some((w, h)) = self.viewport {
            let pos = if self.pip {
                ui::pip_subtitle_position(h, self.island.expanded)
            } else {
                ui::subtitle_position(w, h, self.island.expanded)
            };
            self.send(Command::SubtitlePosition(pos));
        }
    }

    fn reveal(&mut self, tx: &mut Tx) {
        let was_visible = self.controls.visible();
        let was_quiet = self.island.quiet_chrome;
        self.island.quiet_chrome = false;
        if !was_visible {
            tx.animated();
            self.position_captions();
        } else if was_quiet {
            tx.animated();
        }
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
    }

    fn peek(&mut self, tx: &mut Tx) {
        if !self.controls.visible() {
            self.island.quiet_chrome = true;
            tx.animated();
            self.position_captions();
        }
        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
    }

    fn hide(&mut self, tx: &mut Tx) {
        // Keep subtitles above the exiting bar. A quick reversal cancels the
        // pending move to the bottom, including on a double-click.
        let restore_captions_at = tx.clock() + f64::from(FADE_OUT);
        self.clear_collapse_timer();
        self.island.expanded = false;
        self.island.quiet_chrome = false;
        self.reset_volume_bar();
        self.island.jump_impulse = 0.;
        self.hover.clear();
        self.controls = Controls::Leaving {
            restore_captions_at,
        };
        tx.wake_at(restore_captions_at);
        self.seek_hover = None;
        self.toast = None;
        tx.animated();
    }

    fn screen_press(&mut self, tx: &mut Tx) {
        if !self.media.loaded() {
            return;
        }
        let press = tx.press_point().map(|p| (p.window_x, p.window_y));
        if let Some(pt) = press {
            self.pointer = Some(pt);
        }
        if self.panel.take().is_some() || !self.controls.visible() {
            if !self.controls.visible()
                && let (Some((x, y)), Some((w, h))) = (press, self.viewport)
                && self.in_island_zone(x, y, w, h)
            {
                self.expand(tx);
            }
            tx.animated();
            self.reveal(tx);
        } else {
            self.hide(tx);
        }
    }

    fn update_playback(&mut self, next: Snapshot, tx: &mut Tx) -> bool {
        let lyric_changed = self.lyrics.current.as_ref().is_some_and(|lyrics| {
            lyrics.position_at(self.media.time) != lyrics.position_at(next.time)
        });
        let phase_changed = self.media.phase != next.phase;
        if phase_changed {
            match (&self.media.phase, &next.phase) {
                (Phase::Playing, Phase::Paused) => {
                    if !self.island.expanded || !self.controls.visible() {
                        self.feedback(Feedback::Paused, 0.56, tx);
                    }
                    if !self.controls.visible() {
                        if self.settings.quiet_keys {
                            self.peek(tx);
                        } else {
                            self.reveal(tx);
                        }
                    } else {
                        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
                    }
                }
                (Phase::Paused, Phase::Playing) => {
                    if !self.island.expanded || !self.controls.visible() {
                        self.feedback(Feedback::Playing, 0.56, tx);
                    }
                    if !self.controls.visible() {
                        if self.settings.quiet_keys {
                            self.peek(tx);
                        } else {
                            self.reveal(tx);
                        }
                    } else {
                        self.controls = Controls::shown(tx.clock(), self.settings.delay_ms);
                    }
                }
                _ => self.reveal(tx),
            }
            tx.animated();
        } else if lyric_changed {
            tx.animated();
        } else if (self.controls.visible() || self.is_audio_media())
            && self.scrub.is_none()
            && next.playing()
        {
            // Interpolate only ordinary playback ticks. A seek or a discontinuity
            // must land immediately, with no sweep across the rest of the movie.
            let step = (next.time - self.media.time) / next.speed;
            if step > 0. && step <= 0.125 {
                tx.motion_curve(Curve::linear(step as f32));
                tx.animated();
            }
        }
        let prev_time = self.media.time;
        let prev_phase = self.media.phase.clone();
        let prev_video = self.media.video.clone();
        let changed = self.media.loaded() != next.loaded() || self.media.is_audio_only() != next.is_audio_only();
        self.media = next;
        if phase_changed && matches!(self.media.phase, Phase::Paused | Phase::Ended) {
            self.remember_position();
        }
        if changed {
            self.sync_sampling()
        }
        if self.media.loaded() && self.last_eq_target.as_ref() != Some(&self.active_eq_target()) {
            self.sync_equalizer();
        }
        if self.is_audio_media() {
            self.sync_audio_assets();
        }
        if self.is_mini() && self.media.loaded() {
            let desired = if self.is_audio_media() {
                MiniMode::AudioIsland
            } else {
                MiniMode::VideoPip
            };
            if desired != self.mini_mode {
                self.switch_mini_mode(desired, tx);
            } else if self.pip && self.media.video != prev_video && self.media.video.is_some() {
                self.sync_pip_aspect(tx);
            }
        }
        // A-B loop playback bounce.
        if let AbLoop::Range { a, b } = self.ab_loop
            && ((self.media.playing() && prev_time < b && self.media.time >= b)
                || (self.media.phase == Phase::Ended
                    && self.media.duration > 0.
                    && b >= self.media.duration - 0.25))
        {
            self.seek(a, true);
            if self.media.phase == Phase::Ended {
                self.send(Command::TogglePause);
            }
            return true;
        }
        // Auto-advance / loop on natural end of playback.
        if prev_phase == Phase::Playing && self.media.phase == Phase::Ended {
            let order = self.settings.play_order;
            if order == PlayOrder::LoopOne {
                self.seek(0., true);
                self.send(Command::TogglePause);
            } else {
                let seed =
                    (tx.clock().to_bits()) ^ self.generation.wrapping_mul(0x517cc1b727220a95);
                if let Some(next_idx) = self.queue.pick_next(order, false, seed) {
                    if next_idx == self.queue.index && self.queue.items.len() == 1 {
                        self.seek(0., true);
                        self.send(Command::TogglePause);
                    } else {
                        self.open_queue_index(next_idx, Some(true), tx);
                    }
                }
            }
        }
        // The music page keeps following the track even after the dock auto-hides.
        lyric_changed || phase_changed
    }

    fn check_for_updates(&mut self, manual: bool, tx: &mut Tx) {
        if self.updater.available().is_some() && manual {
            self.updater.open_expanded();
            tx.animated();
            return;
        }
        self.updater.start_check(manual, self.wake.clone());
        tx.animated();
    }

    fn start_update_install(&mut self, tx: &mut Tx) {
        self.updater.start_download_and_install(self.wake.clone());
        tx.animated();
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let dt = (now - self.now) as f32;
        self.now = now;
        if !self.updater.startup_checked && self.wake.is_some() {
            self.updater.startup_checked = true;
            self.updater.start_check(false, self.wake.clone());
        }
        let decode_covers =
            self.media.file.is_none() || self.playlist_picker || self.is_audio_media();
        let mut dirty = self
            .wake
            .as_ref()
            .is_some_and(|wake| self.covers.poll(wake, decode_covers));
        if let Some(ev) = self.updater.poll() {
            match ev {
                updater::UpdateEvent::Available(_) | updater::UpdateEvent::Progress => {
                    tx.animated();
                }
                updater::UpdateEvent::ReadyToRestart => {
                    self.remember_position();
                    let _ = self.library.save();
                    let _ = self.eq_store.save();
                    tx.close_window();
                }
                updater::UpdateEvent::ManualUpToDate => {
                    self.message(format!("当前已是最新版本 (v{})", updater::CURRENT_VERSION), tx);
                }
                updater::UpdateEvent::ManualFailed(err)
                | updater::UpdateEvent::DownloadFailed(err) => {
                    self.message(err, tx);
                }
            }
            dirty = true;
        }
        if self.lyrics.poll() {
            tx.animated();
            dirty = true;
        }
        if let Some(import_res) = self.eq_store.take_import_result() {
            let target = self
                .eq_import_target
                .take()
                .unwrap_or_else(|| self.active_eq_target());
            match import_res {
                Ok(batch) => self.apply_imported_batch(&target, batch.entries, &batch.origin, tx),
                Err(err) => {
                    self.eq_panel_error = Some(err);
                    tx.animated();
                }
            }
            dirty = true;
        }
        dirty |= self.lyric_view.poll(now, tx);
        if let Some(frame) = &self.return_frame {
            if self.settings.motion && now - frame.start < RETURN_DURATION {
                tx.wake_after(std::time::Duration::from_millis(8));
            } else if !self.covers.pending(&frame.key) {
                // Long GOPs can take longer to decode than the fade. Until then
                // the row keeps the same picture, with no further animation ticks.
                self.return_frame = None;
            }
            dirty = true;
        }
        if let Some(status) = self.video.as_ref().and_then(|v| v.status.try_recv().ok()) {
            match status {
                video::Status::Ready => {
                    self.ready = true;
                    self.load(tx);
                }
                video::Status::NoColor(e) => self.message(e, tx),
                video::Status::Failed(e) => {
                    self.home(tx);
                    self.ready = false;
                    self.video = None;
                    self.engine = None;
                    self.error = Some(format!("视频渲染失败 · {e}"));
                }
            }
            dirty = true;
        }
        if self.ready
            && let Some(update) = self.engine.as_ref().and_then(Engine::take_update)
            // Drain updates left over from Stop without reopening the previous video.
            && self.media.file.is_some()
            && (update.state.file == self.media.file || matches!(update.state.phase, Phase::Failed(_)))
        {
            if let Phase::Failed(e) = update.state.phase {
                self.reset_view();
                self.error = Some(format!("无法播放 · {e}"));
                tx.set_full_screen(false);
                tx.set_title("Player Land");
                dirty = true;
            } else {
                dirty |= self.update_playback(update.state, tx);
                if let Some(msg) = update.warning {
                    self.message(format!("操作失败 · {msg}"), tx);
                }
                dirty |= self.controls.visible() || self.is_audio_media() || self.toast.is_some();
            }
        }
        if let Some((_, due)) = &self.toast {
            if now >= *due {
                self.toast = None;
                tx.animated();
                dirty = true;
            } else {
                tx.wake_at(*due);
            }
        }
        if let Some(sample) = self.video.as_ref().and_then(|v| v.samples.try_recv().ok())
            && sample.generation == self.generation
            && self.settings.accent == Accent::Video
            && self.media.loaded()
        {
            let palette = palette::extract(&sample.pixels[..]);
            if self.media.playing() {
                self.adaptive.sample(palette, now);
            } else {
                self.adaptive.set_target(palette, now);
            }
            dirty |= self.controls.visible();
        }
        dirty |= self.sync_audio_palette(now);
        if self.is_audio_media() && self.settings.motion {
            let signal = if self.media.playing() {
                self.media.music
            } else {
                Default::default()
            };
            if self.music_light.advance(dt, signal) {
                dirty = true;
                tx.wake_after(std::time::Duration::from_millis(24));
            }
        } else {
            self.music_light = Default::default();
        }
        if (self.controls.visible() || self.is_audio_media())
            && self.settings.motion
            && self.settings.accent == Accent::Video
            && self.adaptive.animating(now)
        {
            dirty = true;
            tx.wake_after(std::time::Duration::from_millis(16));
        }
        let changed = dirty | self.poll_island(now, tx);
        if self.is_audio_island() {
            self.sync_audio_overlay();
        }
        changed
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let mut quiet = false;
        match &event.key {
            Key::Escape if self.updater.expanded => {
                self.updater.expanded = false;
                tx.animated();
                return true;
            }
            Key::Escape if self.playlist_modal.is_some() => {
                self.close_playlist_modal(tx);
                return true;
            }
            _ if self.playlist_modal.is_some() => return false,
            Key::Function(1) => {
                self.open_settings(SettingsTab::Help, tx);
                return true;
            }
            Key::Function(2) => {
                self.appearance(!self.preferences, tx);
                return true;
            }
            _ if self.preferences => return self.settings_key(event, tx),
            Key::Command('o') if self.playlist_picker => {
                self.browse(false, tx);
                return true;
            }
            Key::Command('f') if self.playlist_picker => {
                self.source_menu = false;
                self.hover.clear();
                tx.focus_when_shown("home-search", true);
                return true;
            }
            Key::Escape if self.playlist_picker && self.source_menu => {
                self.source_menu = false;
                self.hover.clear();
                tx.animated();
                return true;
            }
            Key::Escape if self.playlist_picker && !self.home_search.text.is_empty() => {
                self.clear_home_search(tx);
                return true;
            }
            Key::Escape if self.playlist_picker => {
                self.close_playlist_picker(tx);
                return true;
            }
            _ if self.playlist_picker => return false,
            Key::Command('o') => self.browse(false, tx),
            Key::Command('w') if self.media.file.is_some() => self.home(tx),
            Key::Escape if self.source_menu => {
                self.source_menu = false;
                self.hover.clear();
                tx.animated();
            }
            Key::Command('f') if self.media.file.is_none() => {
                self.source_menu = false;
                self.hover.clear();
                tx.focus_when_shown("home-search", true);
            }
            Key::Escape if self.media.file.is_none() && !self.home_search.text.is_empty() => {
                self.clear_home_search(tx);
            }
            Key::Escape if tx.focused() == Some("home-search") => tx.blur(),
            Key::Escape if self.media.file.is_some() && !self.media.loaded() => self.home(tx),
            _ if !self.media.loaded() => return false,
            Key::Tab if !self.controls.visible() || !self.island.expanded => {
                self.expand(tx);
                tx.focus_when_shown("play", true)
            }
            Key::Text(s) if s == " " => {
                self.toggle(tx);
                quiet = true;
            }
            Key::Media(MediaKey::PlayPause) => {
                self.toggle(tx);
                quiet = true;
            }
            Key::Right if event.mods.shift => {
                self.next_video(tx);
                quiet = true;
            }
            Key::Left if event.mods.shift => {
                self.prev_video(tx);
                quiet = true;
            }
            Key::PageUp | Key::Media(MediaKey::Previous) => {
                self.prev_video(tx);
                quiet = true;
            }
            Key::PageDown | Key::Media(MediaKey::Next) => {
                self.next_video(tx);
                quiet = true;
            }
            Key::Right => {
                self.jump(self.settings.jump_secs as f64, tx);
                quiet = true;
            }
            Key::Left => {
                self.jump(-(self.settings.jump_secs as f64), tx);
                quiet = true;
            }
            Key::Up => {
                self.step_volume(self.settings.volume_step as f64, tx);
                quiet = true;
            }
            Key::Down => {
                self.step_volume(-(self.settings.volume_step as f64), tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("f") => {
                if self.is_mini() {
                    self.exit_mini(tx);
                }
                tx.toggle_full_screen();
            }
            Key::Text(s) if s.eq_ignore_ascii_case("p") => {
                self.toggle_mini(tx);
            }
            Key::Text(s) if s.eq_ignore_ascii_case("l") => {
                self.cycle_play_order(tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("r") => {
                self.rotate_video(tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("a") => {
                self.cycle_ab_loop(tx);
                quiet = true;
            }
            Key::Text(s) if s == "," => {
                self.frame_step(false, tx);
                quiet = true;
            }
            Key::Text(s) if s == "." => {
                self.frame_step(true, tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("m") => {
                self.toggle_mute(tx);
                quiet = true;
            }
            Key::Text(s) if s == "[" => {
                self.step_speed(-1, tx);
                quiet = true;
            }
            Key::Text(s) if s == "]" => {
                self.step_speed(1, tx);
                quiet = true;
            }
            Key::Text(s) if s == "\\" => {
                self.set_speed(1., tx);
                quiet = true;
            }
            Key::Text(s) if s.eq_ignore_ascii_case("s") => {
                if !self.is_mini() {
                    self.expand(tx);
                    self.show(Panel::Tracks);
                }
            }
            Key::Text(s) if s.eq_ignore_ascii_case("e") => {
                if !self.is_mini() {
                    self.expand(tx);
                    self.show(Panel::Equalizer);
                    tx.animated();
                }
            }
            Key::Text(s) if s.eq_ignore_ascii_case("i") => {
                if !self.is_mini() {
                    self.expand(tx);
                    self.show(Panel::Info);
                    tx.animated();
                }
            }
            Key::Escape => {
                if self.panel.take().is_some() {
                    tx.animated();
                } else if self.is_mini() {
                    self.exit_mini(tx);
                } else {
                    tx.set_full_screen(false)
                }
            }
            _ => return false,
        }
        if self.media.loaded() {
            if quiet && self.settings.quiet_keys {
                self.peek(tx);
            } else {
                self.reveal(tx);
            }
        }
        true
    }
}

fn main() {
    rune::gpu::register_wgsl_compiler();
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    #[cfg(feature = "playback-test")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--test-playback")) {
        playback_test::native_player();
        return;
    }
    let mut app = player_window(
        AppSpec::new(
            "Player Land",
            (992., 558.),
            || Player::new(std::env::args_os().nth(1).map(PathBuf::from)),
            ui::view,
        ),
        Player::poll,
    );
    store_main_app(app.handle());
    let overlay = app.overlay(
        OverlaySpec::new(
            "Player Land Music Island",
            (ui::AUDIO_OVERLAY_W, ui::AUDIO_OVERLAY_H),
            ui::audio_overlay_view,
        )
        .edge(ScreenEdge::Top)
        .margin(2.0)
        .align(Align::Center)
        .poll(ui::audio_overlay_poll)
        .options(OverlayOptions {
            input: OverlayInput::Regions,
            keys: KeyPolicy::None,
            ..Default::default()
        })
        .animate_reveal(),
        ui::AudioOverlayState::default(),
    );
    store_audio_overlay(overlay);
    app.run();
}

fn player_window(
    mut spec: AppSpec<Player>,
    poll: fn(&mut Player, f64, &mut Tx) -> bool,
) -> App<Player> {
    spec.min_size = Some((400., 280.));
    spec.setup = Some(Player::setup);
    spec.on_key = Some(Player::key);
    spec.poll = Some(poll);
    spec.fonts = system_font::FONTS;
    spec.families = system_font::families();
    App::new(spec)
        .on_window(|handle| store_main_window(handle.clone()))
        .on_close(|s, _| s.remember_position())
        .tab_visits_controls(true)
        .titlebar(Titlebar::new(48.).controls(false))
        .window_options(WindowOptions::default().transparent(true))
        .window_backdrop(Settings::initial().backdrop())
        .color_scheme(Settings::initial().scheme)
}

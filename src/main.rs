#![cfg_attr(
    not(any(debug_assertions, feature = "playback-test")),
    windows_subsystem = "windows"
)]

mod icons;
#[cfg(feature = "playback-test")]
mod playback_test;
mod system_font;
mod ui;
mod video;

use ktp_core::{Command, Engine, Phase, Snapshot};
use rune::{
    App, AppSpec, ColorScheme, Curve, FileDialogOptions, Key, KeyEvent, MediaKey, NativeSurface,
    Titlebar, Tx, Waker,
};
use std::path::{Path, PathBuf};

const IDLE_SECONDS: f64 = 2.4;
const FADE_OUT: f32 = 0.19;

#[derive(Clone, Copy)]
enum Controls {
    Shown { hide_at: f64 },
    Leaving { restore_captions_at: f64 },
    Hidden,
}

impl Controls {
    fn shown(now: f64) -> Self {
        Self::Shown {
            hide_at: now + IDLE_SECONDS,
        }
    }

    fn visible(self) -> bool {
        matches!(self, Self::Shown { .. })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Speed,
    Tracks,
    Chapters,
    Info,
}

enum Feedback {
    Message(String),
    Playing,
    Paused,
}

struct Player {
    wake: Option<Waker>,
    engine: Option<Engine>,
    media: Snapshot,
    video: Option<video::Video>,
    surface: NativeSurface,
    ready: bool,
    dragging: bool,
    shortcuts: bool,
    panel: Option<Panel>,
    scrub: Option<f64>,
    adjusting_volume: bool,
    seek_hover: Option<f64>,
    controls: Controls,
    pointer: Option<(f32, f32)>,
    caption_pos: u8,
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
        if let Some(path) = file {
            media.file = Some(path.into());
            media.phase = Phase::Opening;
        }
        Self {
            wake: None,
            engine: None,
            media,
            video: None,
            surface: NativeSurface::new(),
            ready: false,
            dragging: false,
            shortcuts: false,
            panel: None,
            scrub: None,
            adjusting_volume: false,
            seek_hover: None,
            controls: Controls::shown(0.),
            pointer: None,
            caption_pos: 75,
            error: None,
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
            .and_then(Path::file_stem)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "打开视频".into())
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
        self.panel = None;
        self.shortcuts = false;
        self.dragging = false;
        if subtitle(&path) {
            self.reveal(tx);
            if self.media.loaded() {
                self.send(Command::AddSubtitle(path))
            } else {
                self.message("请先打开视频", tx)
            }
            return;
        }
        self.reset_view();
        self.media.file = Some(path.into());
        self.media.phase = Phase::Opening;
        if self.ready {
            self.load(tx)
        } else if self.engine.is_none() {
            self.start_engine()
        }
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
        self.controls = Controls::shown(0.);
        self.surface.clear();
    }

    fn home(&mut self, tx: &mut Tx) {
        self.send(Command::Stop);
        self.reset_view();
        self.dragging = false;
        self.shortcuts = false;
        tx.set_full_screen(false);
        tx.set_title("KTP");
    }

    fn load(&mut self, tx: &mut Tx) {
        let Some(path) = self.media.file.as_deref() else {
            return;
        };
        self.send(Command::Open(path.to_path_buf()));
        self.send(Command::SubtitlePosition(self.caption_pos));
        tx.set_title(format!("{} · KTP", self.name()));
        self.reveal(tx);
    }

    fn browse(&mut self, sub: bool, tx: &mut Tx) {
        self.panel = None;
        self.shortcuts = false;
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
        }
        tx.open_file(options, |s: &mut Player, result, tx| match result {
            Ok(Some(file)) => s.open(file, tx),
            Ok(None) => {}
            Err(e) => s.message(format!("无法打开选择窗口 · {e}"), tx),
        });
    }

    fn show(&mut self, panel: Panel) {
        self.panel = if self.panel == Some(panel) {
            None
        } else {
            Some(panel)
        };
    }

    fn toggle(&mut self, tx: &mut Tx) {
        self.panel = None;
        if self.media.loaded() {
            self.send(Command::TogglePause);
            self.reveal(tx);
        }
    }

    fn seek(&mut self, seconds: f64, exact: bool) {
        self.send(Command::Seek { seconds, exact });
    }

    fn jump(&mut self, amount: f64, tx: &mut Tx) {
        self.send(Command::Jump(amount));
        self.message(format!("{amount:+} 秒"), tx);
    }

    fn change_volume(&mut self, value: f64, tx: &mut Tx) {
        let value = value.round().clamp(0., 100.);
        self.send(Command::Volume(value));
        self.media.volume = value;
        self.media.muted = false;
        self.message(format!("音量  {value:.0}%"), tx);
    }

    fn reveal(&mut self, tx: &mut Tx) {
        if !self.controls.visible() {
            tx.animated();
            self.send(Command::SubtitlePosition(self.caption_pos));
        }
        self.controls = Controls::shown(tx.clock());
    }

    fn hide(&mut self, tx: &mut Tx) {
        // Keep subtitles above the exiting bar. A quick reversal cancels the
        // pending move to the bottom, including on a double-click.
        let restore_captions_at = tx.clock() + f64::from(FADE_OUT);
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
        if let Some(p) = tx.press_point() {
            self.pointer = Some((p.window_x, p.window_y));
        }
        if self.panel.take().is_some() || !self.controls.visible() {
            self.reveal(tx);
        } else {
            self.hide(tx);
        }
    }

    fn pointer_move(&mut self, p: rune::PointerEvent, tx: &mut Tx) {
        // A press, cursor change or touch release can report the same position again.
        // Accumulate small displacements from the last intentional movement.
        if p.touch()
            || self
                .pointer
                .is_some_and(|(x, y)| (x - p.x).hypot(y - p.y) < 4.)
        {
            tx.live_only();
            return;
        }
        self.pointer = Some((p.x, p.y));
        if self.controls.visible() {
            tx.live_only();
        }
        self.reveal(tx);
    }

    fn update_playback(&mut self, next: Snapshot, tx: &mut Tx) {
        if self.media.phase != next.phase {
            match (&self.media.phase, &next.phase) {
                (Phase::Playing, Phase::Paused) => self.feedback(Feedback::Paused, 0.42, tx),
                (Phase::Paused, Phase::Playing) => self.feedback(Feedback::Playing, 0.42, tx),
                _ => {}
            }
            self.reveal(tx);
            tx.animated();
        } else if self.controls.visible() && self.scrub.is_none() && next.playing() {
            // Interpolate only ordinary playback ticks. A seek or a discontinuity
            // must land immediately, with no sweep across the rest of the movie.
            let step = (next.time - self.media.time) / next.speed;
            if step > 0. && step <= 0.125 {
                tx.motion_curve(Curve::linear(step as f32));
                tx.animated();
            }
        }
        self.media = next;
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut dirty = false;
        if let Some(status) = self.video.as_ref().and_then(|v| v.status.try_recv().ok()) {
            match status {
                video::Status::Ready => {
                    self.ready = true;
                    self.load(tx);
                }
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
        {
            if let Phase::Failed(e) = update.state.phase {
                self.reset_view();
                self.error = Some(format!("无法播放 · {e}"));
                tx.set_full_screen(false);
                tx.set_title("KTP");
                dirty = true;
            } else {
                self.update_playback(update.state, tx);
                if let Some(msg) = update.warning {
                    self.message(format!("操作失败 · {msg}"), tx);
                }
                dirty |= self.controls.visible() || self.toast.is_some();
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
        if let Controls::Shown { hide_at } = self.controls
            && self.media.playing()
        {
            // A release can reach poll before its drag handler. Count held time
            // as activity so the control survives the release frame as well.
            if self.scrub.is_some()
                || self.adjusting_volume
                || self.panel.is_some()
                || self.dragging
                || tx.pressing()
                || (tx.focus_visible() && tx.focused().is_some())
            {
                self.controls = Controls::shown(now);
            } else if now >= hide_at {
                self.hide(tx);
                dirty = true;
            } else {
                tx.wake_at(hide_at);
            }
        } else if let Controls::Leaving {
            restore_captions_at,
        } = self.controls
        {
            if now >= restore_captions_at {
                self.controls = Controls::Hidden;
                self.send(Command::SubtitlePosition(96));
            } else {
                tx.wake_at(restore_captions_at);
            }
        }
        dirty
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match &event.key {
            Key::Command('o') => self.browse(false, tx),
            Key::Command('w') if self.media.file.is_some() => self.home(tx),
            Key::Function(1) if self.media.file.is_none() => self.shortcuts = !self.shortcuts,
            Key::Escape if self.shortcuts => self.shortcuts = false,
            Key::Escape if self.media.file.is_some() && !self.media.loaded() => self.home(tx),
            _ if !self.media.loaded() => return false,
            Key::Tab if !self.controls.visible() => tx.focus_when_shown("play", true),
            Key::Text(s) if s == " " => self.toggle(tx),
            Key::Media(MediaKey::PlayPause) => self.toggle(tx),
            Key::Right => self.jump(10., tx),
            Key::Left => self.jump(-10., tx),
            Key::Up => self.change_volume(self.media.volume + 5., tx),
            Key::Down => self.change_volume(self.media.volume - 5., tx),
            Key::Text(s) if s.eq_ignore_ascii_case("f") => tx.toggle_full_screen(),
            Key::Text(s) if s.eq_ignore_ascii_case("m") => {
                self.send(Command::Mute(!self.media.muted))
            }
            Key::Text(s) if s.eq_ignore_ascii_case("s") => self.show(Panel::Tracks),
            Key::Escape => {
                if self.panel.take().is_none() {
                    tx.set_full_screen(false)
                }
            }
            _ => return false,
        }
        if self.media.loaded() {
            self.reveal(tx);
        }
        true
    }
}

fn main() {
    rune::set_app_icon_resource(1);
    #[cfg(feature = "playback-test")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--test-playback")) {
        playback_test::native_player();
        return;
    }
    player_window(
        AppSpec::new(
            "KTP",
            (992., 558.),
            || Player::new(std::env::args_os().nth(1).map(PathBuf::from)),
            ui::view,
        ),
        Player::poll,
    )
    .run();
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
    spec.families = system_font::FAMILIES;
    App::new(spec)
        .tab_visits_controls(true)
        .titlebar(Titlebar::new(48.).controls(false))
        .color_scheme(ColorScheme::Dark)
}

//! Pointer proximity and temporary readouts are independent of the media clock.
use crate::{Controls, Feedback, Player};
use rune::{Tx, WheelEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverGroup {
    HomeToolbar,
    HomeSourceMenu,
    HomeList,
    TransportLeft,
    TransportRight,
    Flyout,
    InfoActions,
    SettingsNav,
    SettingsScheme,
    SettingsAccent,
    SettingsDropdown,
    PipLeft,
    PipRight,
    AudioIsland,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoverState {
    pub active: Option<(HoverGroup, usize)>,
}

impl HoverState {
    pub fn index(self, group: HoverGroup) -> Option<usize> {
        self.active.and_then(|(g, i)| (g == group).then_some(i))
    }

    pub fn enter(&mut self, group: HoverGroup, idx: usize, tx: &mut Tx) {
        if self.active != Some((group, idx)) {
            self.active = Some((group, idx));
            tx.animated();
        }
    }

    pub fn leave_group(&mut self, group: HoverGroup, tx: &mut Tx) {
        if matches!(self.active, Some((g, _)) if g == group) {
            self.active = None;
            tx.animated();
        }
    }

    pub fn clear(&mut self) {
        self.active = None;
    }
}

pub struct Island {
    pub expanded: bool,
    pub quiet_chrome: bool,
    pub volume_expanded: bool,
    pub volume_hovered: bool,
    pub volume_stretch: f32,
    pub jump_impulse: f32,
    pub track_impulse: f32,
    pub order_pulse: bool,
    pub audio_island_hovered: bool,
    pub audio_island_hover_w: f32,
    pub audio_island_anchor: crate::ui::DockAnchor,
    volume_collapse_at: Option<f64>,
    stretch_release_at: Option<f64>,
    jump_release_at: Option<f64>,
    track_release_at: Option<f64>,
    order_release_at: Option<f64>,
    collapse_at: Option<f64>,
    wheel: f32,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            expanded: true,
            quiet_chrome: false,
            volume_expanded: false,
            volume_hovered: false,
            volume_stretch: 0.,
            jump_impulse: 0.,
            track_impulse: 0.,
            order_pulse: false,
            audio_island_hovered: false,
            audio_island_hover_w: 0.,
            audio_island_anchor: crate::ui::DockAnchor::default(),
            volume_collapse_at: None,
            stretch_release_at: None,
            jump_release_at: None,
            track_release_at: None,
            order_release_at: None,
            collapse_at: None,
            wheel: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrubPrecision {
    Normal,
    Half,
    Quarter,
    Fine,
}

impl ScrubPrecision {
    pub fn from_lift(lift: f32) -> Self {
        if lift >= 168. {
            Self::Fine
        } else if lift >= 96. {
            Self::Quarter
        } else if lift >= 36. {
            Self::Half
        } else {
            Self::Normal
        }
    }

    pub fn factor(self) -> f64 {
        match self {
            Self::Normal => 1.0,
            Self::Half => 0.5,
            Self::Quarter => 0.25,
            Self::Fine => 0.1,
        }
    }

    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Half => Some("精调 0.5×"),
            Self::Quarter => Some("精调 0.25×"),
            Self::Fine => Some("精调 0.1×"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Scrub {
    pub time: f64,
    last_x: f32,
    pub precision: ScrubPrecision,
    used_fine: bool,
}

impl Scrub {
    pub fn begin(x: f32, time: f64) -> Self {
        Self {
            time,
            last_x: x,
            precision: ScrubPrecision::Normal,
            used_fine: false,
        }
    }

    pub fn drag(&mut self, x: f32, lift: f32, span: f32, duration: f64, abs_time: f64) -> f64 {
        let precision = ScrubPrecision::from_lift(lift);
        self.precision = precision;
        if precision != ScrubPrecision::Normal {
            self.used_fine = true;
        }
        if !self.used_fine {
            self.time = abs_time.clamp(0., duration);
        } else if span > 1. {
            let dx = (x - self.last_x) as f64;
            let dt = (dx / span as f64) * duration * precision.factor();
            self.time = (self.time + dt).clamp(0., duration);
        }
        self.last_x = x;
        self.time
    }
}

pub(crate) fn rubber_band(excess: f32) -> f32 {
    let a = excess.abs();
    if a <= 1e-4 {
        return 0.;
    }
    excess.signum() * (a / (a + 0.55)).clamp(0., 1.)
}

impl Player {
    pub fn expand(&mut self, tx: &mut Tx) {
        self.island.collapse_at = None;
        self.island.quiet_chrome = false;
        if !self.island.expanded {
            self.island.expanded = true;
            if self.controls.visible() {
                self.position_captions();
            }
            tx.animated();
        }
    }

    fn dock_held(&self, tx: &Tx) -> bool {
        self.scrub.is_some()
            || self.adjusting_volume
            || self.panel.is_some()
            || self.dragging
            || tx.pressing()
            || (tx.focus_visible() && tx.focused().is_some())
    }

    fn controls_held(&self, tx: &Tx) -> bool {
        self.dock_held(tx)
            || self.preferences
            || self.playlist_picker
            || self.playlist_modal.is_some()
    }

    pub fn in_island_zone(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let centre = (x - w / 2.).abs();
        let edge = h - y;
        if self.pip {
            return if self.island.expanded {
                edge <= 66.
            } else {
                edge <= 50. && centre <= (w * 0.42).max(105.)
            };
        }
        // Entire bottom edge is a fast path. A larger exit zone avoids
        // oscillation when the pointer is resting on a moving boundary.
        let (reach, depth) = if self.island.expanded {
            (
                crate::ui::island_width(w) * 0.5 + 28.,
                h - crate::ui::dock_top(w, h) + crate::ui::FILE_RISE,
            )
        } else {
            (crate::ui::PILL_MAX_WIDTH * 0.5 + 18., 104.)
        };
        edge <= 48. || (edge <= depth && centre <= reach)
    }

    pub fn proximity(&mut self, x: f32, y: f32, w: f32, h: f32, tx: &mut Tx) {
        if self.in_island_zone(x, y, w, h) || self.panel.is_some() {
            self.expand(tx);
        } else if self.island.expanded && self.island.collapse_at.is_none() {
            let due = tx.clock() + 0.34;
            self.island.collapse_at = Some(due);
            tx.wake_at(due);
        }
    }

    pub fn pointer_move(&mut self, p: rune::PointerEvent, tx: &mut Tx) {
        // Require a slightly larger pointer travel when completely hidden so
        // accidental desk vibrations or touchpad micro-jitter don't bounce subtitles.
        let threshold = if matches!(self.controls, Controls::Hidden) {
            10.
        } else {
            4.
        };
        if p.touch()
            || self
                .pointer
                .is_some_and(|(x, y)| (x - p.x).hypot(y - p.y) < threshold)
        {
            tx.live_only();
            return;
        }
        let was_visible = self.controls.visible();
        let was_quiet = self.island.quiet_chrome;
        let expanded = self.island.expanded;
        self.pointer = Some((p.x, p.y));
        self.proximity(p.x, p.y, p.w, p.h, tx);
        if was_visible && !was_quiet && expanded == self.island.expanded {
            tx.live_only()
        }
        self.reveal(tx);
    }

    pub fn wheel(&mut self, e: WheelEvent, tx: &mut Tx) -> bool {
        if !self.media.loaded()
            || !self.settings.wheel_volume
            || self.preferences
            || self.playlist_picker
            || self.panel.is_some()
            || e.touch
            || e.dy.abs() <= e.dx.abs()
        {
            return false;
        }
        let step = self.settings.volume_step as f32;
        let delta = if e.precise {
            self.island.wheel += e.dy / 9.;
            let quantized = self.island.wheel.trunc();
            self.island.wheel -= quantized;
            quantized.clamp(-step, step)
        } else {
            e.dy.signum() * step
        };
        if delta != 0. {
            self.step_volume(delta as f64, tx);
            if self.settings.quiet_keys {
                self.peek(tx);
            } else {
                self.reveal(tx);
            }
        }
        true
    }

    pub fn kick_volume_stretch(&mut self, dir: f32, tx: &mut Tx) {
        let cur = (self.island.volume_stretch * dir).max(0.);
        self.island.volume_stretch = (cur + 0.54).min(0.95) * dir;
        let due = tx.clock() + 0.14;
        self.island.stretch_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn kick_jump_impulse(&mut self, dir: f32, tx: &mut Tx) {
        self.island.jump_impulse = dir.signum();
        let due = tx.clock() + 0.15;
        self.island.jump_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn kick_track_impulse(&mut self, dir: f32, tx: &mut Tx) {
        self.island.track_impulse = dir.signum();
        let due = tx.clock() + 0.18;
        self.island.track_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn kick_order_pulse(&mut self, tx: &mut Tx) {
        self.island.order_pulse = true;
        let due = tx.clock() + 0.22;
        self.island.order_release_at = Some(due);
        tx.wake_at(due);
        tx.animated();
    }

    pub fn hover_volume(&mut self, over: bool, tx: &mut Tx) {
        self.island.volume_hovered = over;
        if over {
            self.expand_volume(tx);
        } else {
            self.collapse_volume_soon(tx);
        }
    }

    pub fn expand_volume(&mut self, tx: &mut Tx) {
        self.island.volume_collapse_at = None;
        if !self.island.volume_expanded {
            self.island.volume_expanded = true;
            tx.animated();
        }
    }

    pub fn expand_volume_for(&mut self, delay: f64, tx: &mut Tx) {
        let was_open = self.island.volume_expanded;
        self.island.volume_expanded = true;
        if self.island.volume_hovered || self.adjusting_volume {
            self.island.volume_collapse_at = None;
        } else {
            let due = tx.clock() + delay;
            self.island.volume_collapse_at = Some(due);
            tx.wake_at(due);
        }
        if !was_open {
            tx.animated();
        }
    }

    pub fn collapse_volume_soon(&mut self, tx: &mut Tx) {
        if self.island.volume_expanded && !self.island.volume_hovered && !self.adjusting_volume {
            let due = tx.clock() + 0.34;
            self.island.volume_collapse_at = Some(due);
            tx.wake_at(due);
        }
    }

    pub fn clear_collapse_timer(&mut self) {
        self.island.collapse_at = None;
    }

    pub fn reset_volume_bar(&mut self) {
        self.island.volume_expanded = false;
        self.island.volume_hovered = false;
        self.island.volume_collapse_at = None;
        self.island.volume_stretch = 0.;
        self.island.stretch_release_at = None;
    }

    pub fn set_volume_stretch(&mut self, stretch: f32, tx: &mut Tx) {
        let changed = (self.island.volume_stretch - stretch).abs() > 1e-4;
        self.island.volume_stretch = stretch;
        self.island.stretch_release_at = None;
        if changed {
            tx.animated();
        }
    }

    pub fn poll_island(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let dock_held = self.dock_held(tx);
        let controls_held = self.controls_held(tx);
        if let Some(until) = self.island.stretch_release_at {
            if now >= until {
                self.island.stretch_release_at = None;
                if self.island.volume_stretch != 0. {
                    self.island.volume_stretch = 0.;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.jump_release_at {
            if now >= until {
                self.island.jump_release_at = None;
                if self.island.jump_impulse != 0. {
                    self.island.jump_impulse = 0.;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.track_release_at {
            if now >= until {
                self.island.track_release_at = None;
                if self.island.track_impulse != 0. {
                    self.island.track_impulse = 0.;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.order_release_at {
            if now >= until {
                self.island.order_release_at = None;
                if self.island.order_pulse {
                    self.island.order_pulse = false;
                    tx.animated();
                    changed = true;
                }
            } else {
                tx.wake_at(until);
            }
        }
        if let Some(until) = self.island.volume_collapse_at {
            if self.adjusting_volume || self.island.volume_hovered || !self.settings.volume_compact {
                self.island.volume_collapse_at = None;
            } else if now < until {
                tx.wake_at(until);
            } else {
                self.island.volume_collapse_at = None;
                if self.island.volume_expanded {
                    self.island.volume_expanded = false;
                    self.island.volume_stretch = 0.;
                    self.island.stretch_release_at = None;
                    tx.animated();
                    changed = true;
                }
            }
        }
        if let Some(until) = self.island.collapse_at {
            if dock_held {
                self.island.collapse_at = None;
            } else if now < until {
                tx.wake_at(until)
            } else {
                self.island.collapse_at = None;
                self.island.expanded = false;
                self.reset_volume_bar();
                // Dismiss feedback already handled inside the expanded dock so
                // collapsing back to the mini island never replays a stale pill.
                if matches!(
                    self.toast,
                    Some((
                        Feedback::Speed(_)
                            | Feedback::Playing
                            | Feedback::Paused
                            | Feedback::Volume,
                        _
                    ))
                ) {
                    self.toast = None;
                }
                if self.controls.visible() {
                    self.position_captions();
                }
                tx.animated();
                changed = true;
            }
        }
        if let Controls::Shown { hide_at } = self.controls
            && self.media.playing()
            && !self.is_audio_island()
        {
            if controls_held {
                self.controls = Controls::shown(now, self.settings.delay_ms);
            } else if now >= hide_at {
                self.hide(tx);
                changed = true;
            } else {
                tx.wake_at(hide_at)
            }
        } else if let Controls::Leaving {
            restore_captions_at,
        } = self.controls
        {
            if now >= restore_captions_at {
                self.controls = Controls::Hidden;
                self.send(ktp_core::Command::SubtitlePosition(96));
            } else {
                tx.wake_at(restore_captions_at);
            }
        }
        changed
    }

    pub fn clear_settings_search(&mut self) {
        self.settings_search = rune::TextEdit::default();
        self.settings_focus = None;
        self.settings_dropdown = None;
    }

    pub fn escape_settings(&mut self, tx: &mut Tx) {
        if self.settings_dropdown.take().is_some() {
            self.hover.clear();
            tx.animated();
            return;
        }
        if self.settings_search.text.is_empty() {
            self.appearance(false, tx);
        } else {
            self.clear_settings_search();
            tx.animated();
        }
    }

    pub fn settings_key(&mut self, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
        use rune::Key;
        match event.key {
            Key::Command('f') => tx.focus_when_shown("settings-search", true),
            Key::Escape => self.escape_settings(tx),
            Key::Function(1) => {
                self.clear_settings_search();
                self.settings_tab = crate::SettingsTab::Help;
                tx.animated();
            }
            Key::Function(2) | Key::Command('w') => self.appearance(false, tx),
            _ => return false,
        }
        true
    }

    pub fn appearance(&mut self, show: bool, tx: &mut Tx) {
        if show && self.pip {
            self.exit_pip(tx);
        }
        self.panel = None;
        self.source_menu = false;
        self.playlist_modal = None;
        self.playlist_picker = false;
        self.settings_dropdown = None;
        self.hover.clear();
        self.preferences = show;
        tx.blur();
        if show {
            self.clear_collapse_timer();
            self.reset_volume_bar();
            self.seek_hover = None;
        } else {
            self.clear_settings_search();
            if self.media.loaded() {
                self.reveal(tx);
            }
        }
        tx.animated();
    }

    pub fn open_settings(&mut self, tab: crate::SettingsTab, tx: &mut Tx) {
        if self.preferences && self.settings_tab == tab {
            self.appearance(false, tx);
        } else {
            self.settings_tab = tab;
            self.clear_settings_search();
            self.appearance(true, tx);
        }
    }

    pub fn apply_settings(&mut self, next: crate::settings::Settings, tx: &mut Tx) {
        if self.settings.scheme != next.scheme {
            tx.set_color_scheme(next.scheme);
        }
        if self.settings.glass != next.glass {
            tx.set_window_backdrop(next.backdrop());
        }
        self.settings = next;
        self.sync_sampling();
        self.sync_equalizer();
        if let Err(e) = next.save() {
            self.feedback(Feedback::Message(format!("设置未保存 · {e}")), 3., tx);
        }
    }
}

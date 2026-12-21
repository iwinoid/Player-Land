//! Floating Audio Dynamic Island (audio counterpart to Video Picture-in-Picture).
//!
//! Design highlights:
//! - True floating translucent charcoal pill capsule (`PILL_H = 40pt`) over a 100% transparent
//!   click-through native `Overlay` (`OverlayInput::Regions`, `.hit()` strictly on the island).
//! - Circular vinyl disc in BOTH resting (`30 × 30` with a 5pt inset)
//!   and expanded (`56 × 56` circle) states, rotating continuously via Rune's GPU `LoopSpec::rotation`
//!   while playing without interrupting angle across resting <-> expanded morphs.
//! - Resting lyric (or FULL `Title · Artist` during intro/interlude) is optically centered inside
//!   the remaining space to the right of the disc (`[DISC_RIGHT .. sw]`), compensating for the
//!   right semicircular cap, with Apple Music upward roll (`Transition::roll(Edge::Bottom)` +
//!   `0.94` scale + soft vertical `clip_fade`).
//! - Expanded Dynamic Island Card (`min 376 × 158`, dynamically widening up to canvas/screen limit
//!   whenever a lyric line is long so lyrics never truncate):
//!   - Clicking the spinning circular vinyl disc returns directly to the main window (no separate
//!     return button cluttering the top bar).
//!   - Displays compact song title/artist on row 1, live Apple Music rolling lyric on row 2,
//!     persistent scrub timeline on row 3, and transport controls with hover volume on row 4.
//!   - Switching playback order / mute / track / wheel while expanded NEVER collapses the island.
//! - Screen-edge-aware expansion anchoring (`DockAnchor`): blooms downward from top, upward from
//!   bottom, rightward from left, leftward from right, and strictly clamps inside monitor bounds.

use super::*;
use crate::covers::CoverKey;
use crate::settings::{PlayOrder, Settings};
use rune::{
    Drag, Edge, LineCap, LoopSpec, NativeSurface, OverlayPlacement, Phase, Pixels, Shape, Spring,
    WheelEvent, canvas,
};

pub(crate) const AUDIO_OVERLAY_W: f32 = 680.;
pub(crate) const AUDIO_OVERLAY_H: f32 = 192.;

const MARGIN_X: f32 = 16.;
const MARGIN_TOP: f32 = 10.;
const MARGIN_BOTTOM: f32 = 24.;

const PILL_H: f32 = 40.;
const COVER_INSET: f32 = 5.;
const COVER_REST: f32 = PILL_H - 2. * COVER_INSET;
const DISC_RIGHT: f32 = COVER_INSET + COVER_REST;
const PILL_MIN_W: f32 = 156.;
const PILL_MAX_W: f32 = 620.;
/// Optical horizontal padding inside the post-disc zone `[DISC_RIGHT .. sw]`:
/// `REST_RIGHT_PAD` matches the 20pt semicircular end-cap so text sits visually centered
/// between the disc and the curved right edge instead of drifting rightward.
const REST_LEFT_PAD: f32 = 11.;
const REST_RIGHT_PAD: f32 = 20.;

const EXP_W: f32 = 376.;
const EXP_H: f32 = 158.;
const COVER_EXP: f32 = 56.;
const EXP_META_LEFT: f32 = 16. + COVER_EXP + 14.;
const EXP_RIGHT_PAD: f32 = 18.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AnchorX {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AnchorY {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DockAnchor {
    pub(crate) x: AnchorX,
    pub(crate) y: AnchorY,
}

/// Computes the local top-left `(sx, sy)` of a surface `(sw, sh)` inside `(w, h)` anchored to
/// `anchor` with optional elastic pull `(dx, dy)`, strictly clamped inside canvas bounds.
pub(crate) fn anchored_origin(
    w: f32,
    h: f32,
    sw: f32,
    sh: f32,
    anchor: DockAnchor,
    dx: f32,
    dy: f32,
) -> (f32, f32) {
    let base_x = match anchor.x {
        AnchorX::Left => MARGIN_X,
        AnchorX::Center => (w - sw) * 0.5,
        AnchorX::Right => w - MARGIN_X - sw,
    };
    let base_y = match anchor.y {
        AnchorY::Top => MARGIN_TOP,
        AnchorY::Bottom => h - MARGIN_BOTTOM - sh,
    };
    let max_x = (w - sw - 4.).max(4.);
    let max_y = (h - sh - 4.).max(4.);
    let sx = (base_x + dx).clamp(4., max_x);
    let sy = (base_y + dy).clamp(4., max_y);
    (sx, sy)
}

/// Resolves the edge-aware `DockAnchor` and clamped overlay window origin `[win_x, win_y]` in
/// logical global points from the pill's screen rect `[px, py, pw, ph]` and display `work_area`
/// `[wx, wy, ww, wh]`.
pub(crate) fn resolve_anchor_and_frame(
    pill_screen: [f32; 4],
    work_area: [f32; 4],
    canvas_w: f32,
    canvas_h: f32,
) -> (DockAnchor, [f32; 2]) {
    let [px, py, pw, ph] = pill_screen;
    let [wx, wy, ww, wh] = work_area;

    let clamped_px = px.clamp(wx + 8., (wx + ww - pw - 8.).max(wx + 8.));
    let clamped_py = py.clamp(wy + 6., (wy + wh - ph - 6.).max(wy + 6.));

    let dist_left = clamped_px - wx;
    let dist_right = (wx + ww) - (clamped_px + pw);
    let dist_top = clamped_py - wy;
    let dist_bottom = (wy + wh) - (clamped_py + ph);

    let side_threshold = (canvas_w * 0.34).min(230.);
    let x = if dist_left < side_threshold && dist_left <= dist_right {
        AnchorX::Left
    } else if dist_right < side_threshold && dist_right < dist_left {
        AnchorX::Right
    } else {
        AnchorX::Center
    };

    let y = if dist_bottom < EXP_H + 24. || (dist_bottom < dist_top && dist_bottom < wh * 0.35) {
        AnchorY::Bottom
    } else {
        AnchorY::Top
    };

    let anchor = DockAnchor { x, y };
    let (local_x, local_y) = anchored_origin(canvas_w, canvas_h, pw, ph, anchor, 0., 0.);
    let ideal_win_x = clamped_px - local_x;
    let ideal_win_y = clamped_py - local_y;
    let win_x = ideal_win_x.clamp(wx, (wx + ww - canvas_w).max(wx));
    let win_y = ideal_win_y.clamp(wy, (wy + wh - canvas_h).max(wy));
    (anchor, [win_x.round(), win_y.round()])
}

fn work_area_for_point(cx: f32, cy: f32) -> Option<[f32; 4]> {
    let list = rune::displays();
    if list.is_empty() {
        return None;
    }
    let primary_origin = list
        .iter()
        .find(|d| d.primary)
        .map(|d| d.position)
        .unwrap_or((0, 0));
    let to_rect = |d: &rune::Display| -> [f32; 4] {
        let scale = if d.scale.is_finite() && d.scale > 0. {
            d.scale
        } else {
            1.0
        };
        let ((wx, wy), (ww, wh)) = d.work_area();
        [
            ((f64::from(wx) - f64::from(primary_origin.0)) / scale) as f32,
            ((f64::from(wy) - f64::from(primary_origin.1)) / scale) as f32,
            (f64::from(ww) / scale) as f32,
            (f64::from(wh) / scale) as f32,
        ]
    };
    list.iter()
        .map(to_rect)
        .find(|r| cx >= r[0] && cx <= r[0] + r[2] && cy >= r[1] && cy <= r[1] + r[3])
        .or_else(|| list.iter().find(|d| d.primary).map(to_rect))
        .or_else(|| list.first().map(to_rect))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AudioFeedback {
    Volume,
    Jump(f64),
    Speed(f64),
    Order(PlayOrder),
    Track { next: bool, title: String },
}

impl AudioFeedback {
    fn from_feedback(f: &Feedback) -> Option<Self> {
        match f {
            Feedback::Volume => Some(Self::Volume),
            Feedback::Jump(d) => Some(Self::Jump(*d)),
            Feedback::Speed(r) => Some(Self::Speed(*r)),
            Feedback::Order(o) => Some(Self::Order(*o)),
            Feedback::Track { next, title } => Some(Self::Track {
                next: *next,
                title: title.clone(),
            }),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct AudioIslandSnapshot {
    pub(crate) settings: Settings,
    pub(crate) adaptive: Palette,
    pub(crate) playing: bool,
    pub(crate) light: MusicLight,
    pub(crate) ended: bool,
    pub(crate) loaded: bool,
    pub(crate) time: f64,
    pub(crate) progress: f32,
    pub(crate) duration: f64,
    pub(crate) volume: f64,
    pub(crate) muted: bool,
    pub(crate) volume_stretch: f32,
    pub(crate) volume_expanded: bool,
    pub(crate) volume_dragging: bool,
    pub(crate) jump_impulse: f32,
    pub(crate) track_impulse: f32,
    pub(crate) order_pulse: bool,
    pub(crate) play_order: PlayOrder,
    pub(crate) can_prev: bool,
    pub(crate) can_next: bool,
    pub(crate) lyric: Option<(usize, String)>,
    pub(crate) title: String,
    pub(crate) artist: Option<String>,
    pub(crate) album: Option<String>,
    pub(crate) cover: Option<Pixels>,
    pub(crate) cover_rev: u64,
    pub(crate) album_art_only: bool,
    pub(crate) surface: Option<NativeSurface>,
    pub(crate) feedback: Option<AudioFeedback>,
}

impl Default for AudioIslandSnapshot {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            adaptive: Palette::default(),
            playing: false,
            light: MusicLight::default(),
            ended: false,
            loaded: false,
            time: 0.,
            progress: 0.,
            duration: 0.,
            volume: 100.,
            muted: false,
            volume_stretch: 0.,
            volume_expanded: false,
            volume_dragging: false,
            jump_impulse: 0.,
            track_impulse: 0.,
            order_pulse: false,
            play_order: PlayOrder::Sequential,
            can_prev: false,
            can_next: false,
            lyric: None,
            title: String::new(),
            artist: None,
            album: None,
            cover: None,
            cover_rev: 0,
            album_art_only: false,
            surface: None,
            feedback: None,
        }
    }
}

impl AudioIslandSnapshot {
    pub(crate) fn from_player(s: &Player) -> Self {
        let cur = s.scrub.map_or(s.media.time, |sc| sc.time);
        let progress = if s.media.phase == ktp_core::Phase::Ended {
            1.
        } else if s.media.duration > 0. {
            (cur / s.media.duration).clamp(0., 1.) as f32
        } else {
            0.
        };
        let lyric = s
            .lyrics
            .current
            .as_ref()
            .and_then(|l| l.active_at(cur))
            .map(|(idx, line)| (idx, line.text.clone()));
        let (title, artist, album) = if let Some(q) = &s.lyrics.query {
            (q.title.clone(), q.artist.clone(), q.album.clone())
        } else {
            (
                s.name(),
                s.media.audio.as_ref().and_then(|a| a.artist.clone()),
                s.media.audio.as_ref().and_then(|a| a.album.clone()),
            )
        };
        let cover = s
            .media
            .file
            .as_deref()
            .and_then(|f| s.covers.get(&CoverKey::artwork(f)))
            .cloned();
        let surface = s.media.album_art_only.then(|| s.surface.clone());
        let feedback = s
            .toast
            .as_ref()
            .and_then(|(f, _)| AudioFeedback::from_feedback(f));
        Self {
            settings: s.settings,
            adaptive: s.adaptive.at(s.now, s.settings.motion),
            playing: s.media.playing(),
            light: s.music_light,
            ended: s.media.phase == ktp_core::Phase::Ended,
            loaded: s.media.loaded(),
            time: cur,
            progress,
            duration: s.media.duration,
            volume: s.media.volume,
            muted: s.media.muted,
            volume_stretch: s.island.volume_stretch,
            volume_expanded: s.island.volume_expanded,
            volume_dragging: s.adjusting_volume && s.island.volume_expanded,
            jump_impulse: s.island.jump_impulse,
            track_impulse: s.island.track_impulse,
            order_pulse: s.island.order_pulse,
            play_order: s.settings.play_order,
            can_prev: s.queue.can_prev(s.settings.play_order) || cur > 3.,
            can_next: s.queue.can_next(s.settings.play_order),
            lyric,
            title,
            artist,
            album,
            cover,
            cover_rev: s.covers.revision,
            album_art_only: s.media.album_art_only,
            surface,
            feedback,
        }
    }

    fn same_visual(&self, other: &Self) -> bool {
        let same_color = |a: Color, b: Color| {
            (a.r - b.r).abs() < 1e-3
                && (a.g - b.g).abs() < 1e-3
                && (a.b - b.b).abs() < 1e-3
                && (a.a - b.a).abs() < 1e-3
        };
        self.settings == other.settings
            && same_color(self.adaptive.accent, other.adaptive.accent)
            && same_color(self.adaptive.wash, other.adaptive.wash)
            && same_color(self.adaptive.secondary, other.adaptive.secondary)
            && self.playing == other.playing
            && self.light == other.light
            && self.ended == other.ended
            && self.loaded == other.loaded
            && (self.time - other.time).abs() < 0.05
            && (self.progress - other.progress).abs() < 2e-4
            && (self.duration - other.duration).abs() < 0.01
            && (self.volume - other.volume).abs() < 0.05
            && self.muted == other.muted
            && self.volume_expanded == other.volume_expanded
            && self.volume_dragging == other.volume_dragging
            && (self.volume_stretch - other.volume_stretch).abs() < 1e-4
            && (self.jump_impulse - other.jump_impulse).abs() < 1e-4
            && (self.track_impulse - other.track_impulse).abs() < 1e-4
            && self.order_pulse == other.order_pulse
            && self.play_order == other.play_order
            && self.can_prev == other.can_prev
            && self.can_next == other.can_next
            && self.lyric == other.lyric
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.cover.is_some() == other.cover.is_some()
            && self.cover_rev == other.cover_rev
            && self.album_art_only == other.album_art_only
            && self.feedback == other.feedback
    }

    fn needs_spring(&self, prev: &Self) -> bool {
        self.lyric != prev.lyric
            || self.title != prev.title
            || self.artist != prev.artist
            || self.album != prev.album
            || self.feedback != prev.feedback
            || self.playing != prev.playing
            || self.ended != prev.ended
            || (self.volume - prev.volume).abs() >= 0.05
            || self.muted != prev.muted
            || self.volume_expanded != prev.volume_expanded
            || self.volume_dragging != prev.volume_dragging
            || (self.volume_stretch - prev.volume_stretch).abs() > 1e-4
            || (self.jump_impulse - prev.jump_impulse).abs() > 1e-4
            || (self.track_impulse - prev.track_impulse).abs() > 1e-4
            || self.order_pulse != prev.order_pulse
            || self.play_order != prev.play_order
            || self.settings.text_scale != prev.settings.text_scale
            || self.settings.glass != prev.settings.glass
    }

    fn silent(&self) -> bool {
        self.muted || self.volume <= 0.5
    }

    fn volume_readout(&self) -> String {
        if self.silent() {
            "静音".into()
        } else {
            format!("{:.0}%", self.volume)
        }
    }

    /// Deduplicates single-release albums where `album == title` (e.g. `Lost` / `Linkin Park`).
    pub(super) fn subtitle_line(&self) -> Option<String> {
        let artist = self.artist.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let album = self
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(self.title.trim()));
        match (artist, album) {
            (Some(a), Some(al)) => Some(format!("{a} · {al}")),
            (Some(a), None) => Some(a.to_owned()),
            (None, Some(al)) => Some(al.to_owned()),
            (None, None) => None,
        }
    }
}

/// Owned state for the native transparent desktop `Overlay`.
#[derive(Default)]
pub(crate) struct AudioOverlayState {
    pub(crate) snap: AudioIslandSnapshot,
    pub(crate) hovered: bool,
    pub(crate) hover_anchor_w: f32,
    pub(crate) hover_btn: Option<usize>,
    pub(crate) scrub: Option<crate::island::Scrub>,
    pub(crate) anchor: DockAnchor,
    last_screen_rect: Option<[f32; 4]>,
    pending_reanchor: Option<[f32; 4]>,
    reanchor_armed: bool,
    reanchor_at: Option<f64>,
    last_settled_win: Option<[f32; 2]>,
}

impl AudioOverlayState {
    pub(crate) fn apply(&mut self, next: AudioIslandSnapshot, tx: &mut Tx) -> bool {
        if self.snap.same_visual(&next) {
            return false;
        }
        let animate = self.snap.needs_spring(&next);
        self.snap = next;
        if animate {
            tx.animated();
        }
        true
    }

    pub(crate) fn reset_hover(&mut self) {
        self.hovered = false;
        self.hover_anchor_w = 0.;
        self.hover_btn = None;
        self.scrub = None;
    }

    fn observe_screen_rect(&mut self, rect: [f32; 4]) {
        if self.hovered || self.scrub.is_some() || rect[2] < 40. || rect[3] < 20. {
            return;
        }
        let moved = self.last_screen_rect.is_none_or(|prev| {
            (prev[0] - rect[0]).abs() > 2. || (prev[1] - rect[1]).abs() > 2.
        });
        self.last_screen_rect = Some(rect);
        if moved {
            self.pending_reanchor = Some(rect);
            self.reanchor_armed = true;
        }
    }

    fn settle_edge_anchor(&mut self, tx: &mut Tx) -> bool {
        let Some(rect) = self.pending_reanchor.take() else {
            return false;
        };
        self.reanchor_armed = false;
        self.reanchor_at = None;
        let cx = rect[0] + rect[2] * 0.5;
        let cy = rect[1] + rect[3] * 0.5;
        let Some(work) = work_area_for_point(cx, cy) else {
            return false;
        };
        let (next_anchor, win_pos) =
            resolve_anchor_and_frame(rect, work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        let anchor_changed = self.anchor != next_anchor;
        let win_changed = self.last_settled_win != Some(win_pos);
        self.anchor = next_anchor;
        self.last_settled_win = Some(win_pos);
        if anchor_changed || win_changed {
            crate::reposition_audio_overlay(OverlayPlacement::Rect {
                x: win_pos[0],
                y: win_pos[1],
                width: AUDIO_OVERLAY_W,
                height: AUDIO_OVERLAY_H,
            });
            tx.instant();
            return true;
        }
        false
    }
}

pub(crate) fn overlay_poll(st: &mut AudioOverlayState, now: f64, tx: &mut Tx) -> bool {
    if st.reanchor_armed {
        st.reanchor_armed = false;
        let due = now + 0.14;
        st.reanchor_at = Some(due);
        tx.wake_at(due);
    }
    if let Some(due) = st.reanchor_at {
        if now >= due {
            return st.settle_edge_anchor(tx);
        }
        tx.wake_at(due);
    }
    false
}

#[derive(Clone, Copy)]
enum IslandAction {
    TogglePlay,
    Prev,
    Next,
    ToggleMute,
    VolumeHover(bool),
    CycleOrder,
    ExitMini,
    Quit,
    Wheel(WheelEvent),
    DragVolume { raw: f64, dragging: bool },
    ScrubBegin { x: f32, abs: f64 },
    ScrubMove { x: f32, lift: f32, span: f32, dur: f64, abs: f64 },
    ScrubEnd { x: f32, lift: f32, span: f32, dur: f64, abs: f64, cancelled: bool, orig: f64 },
    CapsuleHover { over: bool, resting_w: f32 },
    ButtonHover(Option<usize>),
}

fn dismiss_expanded_toast(s: &mut Player) {
    if matches!(
        s.toast,
        Some((
            Feedback::Order(_) | Feedback::Volume | Feedback::Track { .. },
            _
        ))
    ) {
        s.toast = None;
    }
}

fn dispatch_player(s: &mut Player, action: IslandAction, tx: &mut Tx) {
    match action {
        IslandAction::TogglePlay => s.toggle(tx),
        IslandAction::Prev => s.prev_video(tx),
        IslandAction::Next => s.next_video(tx),
        IslandAction::ToggleMute => s.toggle_mute(tx),
        IslandAction::VolumeHover(over) => {
            if over {
                s.hover.leave_group(HoverGroup::AudioIsland, tx);
            }
            s.hover_volume(over, tx);
        }
        IslandAction::CycleOrder => s.cycle_play_order(tx),
        IslandAction::ExitMini => s.exit_mini(tx),
        IslandAction::Quit => {
            s.remember_position();
            tx.quit();
        }
        IslandAction::Wheel(e) => {
            s.wheel(e, tx);
        }
        IslandAction::DragVolume { raw, dragging } => {
            s.adjusting_volume = dragging;
            s.drag_volume(raw, dragging, tx);
            if !dragging {
                s.collapse_volume_soon(tx);
            }
        }
        IslandAction::ScrubBegin { x, abs } => {
            s.scrub = Some(crate::island::Scrub::begin(x, abs));
            s.seek(abs, false);
        }
        IslandAction::ScrubMove { x, lift, span, dur, abs } => {
            let p = if let Some(sc) = &mut s.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                s.scrub = Some(crate::island::Scrub::begin(x, abs));
                abs
            };
            s.seek(p, false);
            tx.instant();
        }
        IslandAction::ScrubEnd { x, lift, span, dur, abs, cancelled, orig } => {
            let target = if cancelled {
                orig
            } else if let Some(mut sc) = s.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                abs
            };
            s.scrub = None;
            s.seek(target, true);
        }
        IslandAction::CapsuleHover { over, resting_w } => {
            if s.island.audio_island_hovered != over {
                s.island.audio_island_hovered = over;
                s.island.audio_island_hover_w = if over { resting_w } else { 0. };
                if !over {
                    s.hover.leave_group(HoverGroup::AudioIsland, tx);
                    s.hover_volume(false, tx);
                    dismiss_expanded_toast(s);
                }
                tx.animated();
            }
        }
        IslandAction::ButtonHover(idx) => match idx {
            Some(i) => s.hover.enter(HoverGroup::AudioIsland, i, tx),
            None => s.hover.leave_group(HoverGroup::AudioIsland, tx),
        },
    }
}

fn dispatch_overlay(st: &mut AudioOverlayState, action: IslandAction, tx: &mut Tx) {
    match action {
        IslandAction::CapsuleHover { over, resting_w } => {
            if over && st.pending_reanchor.is_some() {
                st.settle_edge_anchor(tx);
            }
            if st.hovered != over {
                st.hovered = over;
                st.hover_anchor_w = if over { resting_w } else { 0. };
                if !over {
                    st.hover_btn = None;
                    // Clear toast already handled inline inside the expanded card so collapsing
                    // back to the lyric pill never replays a stale feedback pill.
                    if matches!(
                        st.snap.feedback,
                        Some(AudioFeedback::Order(_) | AudioFeedback::Volume | AudioFeedback::Track { .. })
                    ) {
                        st.snap.feedback = None;
                    }
                    crate::send_to_main(|s, tx| {
                        s.hover_volume(false, tx);
                        dismiss_expanded_toast(s);
                    });
                }
                tx.animated();
            }
        }
        IslandAction::ButtonHover(idx) => {
            if st.hover_btn != idx {
                st.hover_btn = idx;
                tx.animated();
            }
        }
        IslandAction::ScrubBegin { x, abs } => {
            st.scrub = Some(crate::island::Scrub::begin(x, abs));
            crate::send_to_main(move |s, _| {
                s.seek(abs, false);
            });
        }
        IslandAction::ScrubMove { x, lift, span, dur, abs } => {
            let p = if let Some(sc) = &mut st.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                st.scrub = Some(crate::island::Scrub::begin(x, abs));
                abs
            };
            tx.instant();
            crate::send_to_main(move |s, _| {
                s.seek(p, false);
            });
        }
        IslandAction::ScrubEnd { x, lift, span, dur, abs, cancelled, orig } => {
            let target = if cancelled {
                orig
            } else if let Some(mut sc) = st.scrub {
                sc.drag(x, lift, span, dur, abs)
            } else {
                abs
            };
            st.scrub = None;
            crate::send_to_main(move |s, _| {
                s.seek(target, true);
                s.sync_audio_overlay();
            });
        }
        IslandAction::TogglePlay => crate::send_to_main(|s, tx| {
            s.toggle(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::Prev => crate::send_to_main(|s, tx| {
            s.prev_video(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::Next => crate::send_to_main(|s, tx| {
            s.next_video(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::ToggleMute => crate::send_to_main(|s, tx| {
            s.toggle_mute(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::CycleOrder => crate::send_to_main(|s, tx| {
            s.cycle_play_order(tx);
            s.sync_audio_overlay();
        }),
        IslandAction::ExitMini => crate::send_to_main(|s, tx| s.exit_mini(tx)),
        IslandAction::Quit => {
            st.reset_hover();
            crate::send_to_main(|s, tx| {
                s.remember_position();
                tx.quit();
            });
        }
        IslandAction::Wheel(e) => crate::send_to_main(move |s, tx| {
            s.wheel(e, tx);
            s.sync_audio_overlay();
        }),
        IslandAction::VolumeHover(over) => {
            if over {
                st.hover_btn = None;
                st.snap.volume_expanded = true;
                tx.animated();
            }
            crate::send_to_main(move |s, tx| {
                s.hover_volume(over, tx);
                s.sync_audio_overlay();
            });
        }
        IslandAction::DragVolume { dragging, .. } => {
            st.snap.volume_dragging = dragging && st.hovered;
            crate::send_to_main(move |s, tx| {
                dispatch_player(s, action, tx);
                s.sync_audio_overlay();
            });
        }
    }
}

fn arc_pts(cx: f32, cy: f32, r: f32, start_deg: f32, end_deg: f32, steps: usize) -> Vec<[f32; 2]> {
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let rad = (start_deg + (end_deg - start_deg) * (i as f32 / steps as f32)).to_radians();
        pts.push([cx + r * rad.cos(), cy + r * rad.sin()]);
    }
    pts
}

/// Matte LP vinyl disc with subtle grooves, opposite-quadrant specular sheen arcs, and a center
/// accent label mark so rotation reads clearly even when a track has no embedded cover art.
fn minimal_vinyl(size: f32, accent: Color) -> El {
    let mid = size * 0.5;
    let ring = |r: f32| [mid - r, mid - r, r * 2., r * 2.];
    let sheen_a = arc_pts(mid, mid, mid * 0.78, -56., -16., 12);
    let sheen_b = arc_pts(mid, mid, mid * 0.78, 124., 164., 12);
    let label_mark = arc_pts(mid, mid, mid * 0.30, -30., 55., 10);
    let grooves = Shape::new()
        .view_box(size, size)
        .rounded_rect(ring(mid), mid, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.86), mid * 0.86, white().alpha(0.035))
        .rounded_rect(ring(mid * 0.66), mid * 0.66, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.62), mid * 0.62, white().alpha(0.045))
        .rounded_rect(ring(mid * 0.45), mid * 0.45, accent.alpha(0.90))
        .stroke_with(sheen_a, false, 1.5, LineCap::Round, white().alpha(0.14))
        .stroke_with(sheen_b, false, 1.5, LineCap::Round, white().alpha(0.11))
        .stroke_with(label_mark, false, 1.6, LineCap::Round, Color::BLACK.alpha(0.24))
        .rounded_rect(ring(mid * 0.14), mid * 0.14, Color::srgb(0x141519))
        .rounded_rect(ring(mid * 0.06), mid * 0.06, white().alpha(0.32));
    el().w_full().h_full().child(canvas(grooves).w_full().h_full())
}

fn island_btn<S: 'static>(
    key: &'static str,
    title: &str,
    content: El,
    action: IslandAction,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    el().key(key)
        .label(title)
        .role("button")
        .help(title)
        .focusable(true)
        .focus_ring(1.5, 1., tint())
        .size(30., 30.)
        .center()
        .radius(15.)
        .cursor(Cursor::Pointer)
        .hover(white().alpha(0.12))
        .press(white().alpha(0.20))
        .press_scale(0.93)
        .press_motion(
            Curve::tween(0.07, Easing::EASE_OUT),
            Curve::tween(0.18, Easing::ENTER),
        )
        .on_press(move |s: &mut S, tx: &mut Tx| dispatch(s, action, tx))
        .child(content)
}

/// Continuously rotating circular vinyl record disc used in BOTH resting pill (`30 × 30` inset)
/// and expanded card (`56 × 56` circle). Clicking toggles playback when collapsed and returns
/// directly to the main window when expanded.
fn cover_disc<S: 'static>(
    snap: &AudioIslandSnapshot,
    size: f32,
    expanded: bool,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = theme.accent;
    let radius = size * 0.5;
    let artwork = if let Some(pixels) = &snap.cover {
        el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill)
    } else if snap.album_art_only
        && let Some(surface) = &snap.surface
    {
        el().w_full()
            .h_full()
            .native_surface(surface, SurfaceFit::Fill)
    } else {
        minimal_vinyl(size, accent)
    };

    // Keep the spinning layer keyed consistently across resting <-> expanded so the LP spin
    // phase never jumps or resets during card bloom/collapse!
    let mut spinner = el()
        .key("audio-disc-spin")
        .w_full()
        .h_full()
        .origin(0.5, 0.5)
        .child(artwork);
    if snap.playing && theme.motion {
        spinner = spinner.looping(LoopSpec::rotation(12.0));
    }

    let (label, action) = if expanded {
        ("返回主窗口  P", IslandAction::ExitMini)
    } else if snap.playing {
        ("暂停  空格", IslandAction::TogglePlay)
    } else {
        ("播放  空格", IslandAction::TogglePlay)
    };

    let mut disc = el()
        .key("audio-island-cover")
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(size, size)
        .radius(radius)
        .clip_rounded(radius)
        .cursor(Cursor::Pointer)
        .press_scale(0.92)
        .press_motion(Curve::tween(0.075, Easing::EASE_OUT), Curve::Spring(Spring::new(0.30, 0.16)))
        .on_press(move |s: &mut S, tx: &mut Tx| dispatch(s, action, tx))
        .child(spinner);

    if expanded {
        // Subtle vinyl rim + drop shadow + clean center spindle dot over cover art.
        disc = disc
            .border(1., white().alpha(0.24))
            .shadow(4., 16., Color::BLACK.alpha(0.38))
            .child(el().absolute(0., 0.).size(size, size).radius(radius)
                .border(3., Color::BLACK.alpha(0.48))
                .linear_gradient(2.35, [
                    (0., white().alpha(0.04)), (0.3, white().alpha(0.15)),
                    (0.54, white().alpha(0.)), (1., white().alpha(0.05)),
                ]));
        if snap.cover.is_some() || snap.surface.is_some() {
            disc = disc.child(el().absolute(radius - 3., radius - 3.)
                .size(6., 6.).radius(3.).fill(Color::srgb(0x16161a))
                .border(1., white().alpha(0.58)));
        }
    } else if !snap.playing && snap.loaded {
        disc = disc.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .center()
                .fill(Color::BLACK.alpha(0.46))
                .child(motion_icons::playback_icon(false, white(), 12., theme)),
        );
    }
    disc
}

/// Measures the resting capsule width and optically centered text slot within the remaining
/// space to the right of the disc (`[DISC_RIGHT .. sw]`).
fn resting_metrics(snap: &AudioIslandSnapshot, theme: Theme, max_pill_w: f32) -> (f32, f32, f32) {
    let ct = theme.compact_scale();
    let natural_text_w = if let Some((_, line)) = &snap.lyric {
        rune::text::advance(line, ct.ty_body()).ceil() + 4.
    } else if let Some(artist) = snap.artist.as_deref().filter(|a| !a.is_empty()) {
        let sep_w = rune::text::advance("·", ct.ty_sub()).ceil();
        rune::text::advance(&snap.title, ct.ty_body()).ceil()
            + 5.
            + sep_w
            + 5.
            + rune::text::advance(artist, ct.ty_sub()).ceil()
            + 4.
    } else {
        rune::text::advance(&snap.title, ct.ty_body()).ceil() + 4.
    };

    let sw = (DISC_RIGHT + REST_LEFT_PAD + natural_text_w + REST_RIGHT_PAD)
        .clamp(PILL_MIN_W, max_pill_w);
    let text_left = DISC_RIGHT + REST_LEFT_PAD;
    let slot_w = (sw - text_left - REST_RIGHT_PAD).max(64.);
    (sw, text_left, slot_w)
}

fn featured_text(theme: Theme) -> TextStyle {
    TextStyle::new(theme.font_px(16.), 600.).lh(theme.line_px(23.))
}

/// Computes the dynamic expanded card width so long lyrics (and song metadata) never truncate
/// whenever the monitor/canvas still has horizontal room.
fn expanded_width(
    snap: &AudioIslandSnapshot,
    hover_anchor_w: f32,
    theme: Theme,
    max_card_w: f32,
) -> f32 {
    let ct = theme.compact_scale();
    let lyric_needed = snap.lyric.as_ref().map_or(0.0_f32, |(_, line)| {
        EXP_META_LEFT + rune::text::advance(line, featured_text(ct)).ceil() + 6. + EXP_RIGHT_PAD
    });
    let close_reserve = 38.0_f32;
    let meta_needed = if snap.lyric.is_some() {
        let title_w = rune::text::advance(&snap.title, ct.ty_sub_strong()).ceil();
        let artist_w = snap
            .artist
            .as_deref()
            .filter(|a| !a.is_empty())
            .map_or(0., |a| {
                6. + rune::text::advance(&format!("·  {a}"), ct.ty_sub()).ceil()
            });
        EXP_META_LEFT + title_w + artist_w + 10. + close_reserve + 14.
    } else {
        let title_w = rune::text::advance(&snap.title, featured_text(ct)).ceil();
        let sub_w = snap
            .subtitle_line()
            .map_or(0., |sub| rune::text::advance(&sub, ct.ty_sub()).ceil());
        (EXP_META_LEFT + title_w + 10. + close_reserve + 14.)
            .max(EXP_META_LEFT + sub_w + EXP_RIGHT_PAD)
    };
    EXP_W
        .max(hover_anchor_w)
        .max(lyric_needed)
        .max(meta_needed)
        .min(max_card_w)
}

struct LiveCapsule {
    width: f32,
    height: f32,
    dx: f32,
    dy: f32,
    stretching: bool,
    elastic_snap: bool,
    content: El,
}

fn live_transition(node: El, theme: Theme) -> El {
    if theme.motion {
        node.transition(Transition::scale(0.88).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.28, 0.22)), Curve::linear(0.05))
            .enter_delay(0.02)
    } else {
        node.transition(Transition::none()).mount_whole()
    }
}

fn live_capsule<S: 'static>(
    snap: &AudioIslandSnapshot,
    theme: Theme,
    max_pill_w: f32,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> Option<LiveCapsule> {
    let feedback = snap.feedback.as_ref()?;
    let ct = theme.compact_scale();
    let accent = theme.accent;
    let pad = 16.0_f32;
    let gap = 8.0_f32;
    let value_style = ct.ty_body_num();
    let label_style = ct.ty_body();

    match feedback {
        AudioFeedback::Volume => {
            let stretch = snap.volume_stretch;
            let mag = stretch.abs();
            let base_w = 192.0_f32.min(max_pill_w);
            let width = (base_w + 20. * mag).min(max_pill_w);
            let height = PILL_H - 4.0 * mag;
            let dx = 8.5 * stretch;
            let dy = (PILL_H - height) * 0.5;
            let silent = snap.silent();
            let box_spring = if mag > 1e-4 {
                Spring::new(0.14, 0.0)
            } else {
                Spring::new(0.40, 0.30)
            };
            let nudge_motion = Curve::Spring(box_spring);
            let liquid = transport::volume_fill(
                "audio-live-vol-fill", width, PILL_H,
                if silent { 0. } else { snap.volume }, stretch, theme,
            );
            let readout = snap.volume_readout();
            let readout_style = if silent { label_style } else { value_style };
            let mut inner = row()
                .key("audio-live-vol-row")
                .size(width, height)
                .absolute(0., 0.)
                .px(15.)
                .center_y()
                .justify_between()
                .child(
                    motion_icons::volume_icon(
                        snap.volume,
                        silent,
                        stretch,
                        accent,
                        20.,
                        theme,
                    )
                    .offset(stretch * 1.6, 0.)
                    .offset_motion(nudge_motion),
                )
                .child(
                    styled_text(readout, readout_style)
                        .color(white())
                        .offset(stretch * 2.5, 0.)
                        .offset_motion(nudge_motion),
                );
            if theme.motion {
                inner = inner.frame_motion(Curve::Spring(box_spring));
            }
            let mut box_el = el()
                .key("audio-live-volume")
                .size(width, height)
                .radius(height * 0.5)
                .clip_rounded(height * 0.5)
                .cursor(Cursor::Pointer)
                .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                    let dragging = !matches!(d.phase, Phase::Up);
                    let raw = ((d.x - 10.) / (base_w - 20.).max(40.)) as f64;
                    dispatch(s, IslandAction::DragVolume { raw, dragging }, tx);
                })
                .child(liquid)
                .child(inner);
            if theme.motion {
                box_el = box_el.frame_motion(Curve::Spring(box_spring));
            }
            Some(LiveCapsule {
                width,
                height,
                dx,
                dy,
                stretching: mag > 1e-4,
                elastic_snap: true,
                content: live_transition(box_el, theme),
            })
        }
        AudioFeedback::Jump(delta) => {
            let forward = *delta >= 0.;
            let amount = format!("{delta:+.0}s");
            let width = (pad + 19. + gap + rune::text::advance(&amount, value_style).ceil() + pad)
                .clamp(98., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::jump_icon(
                    forward,
                    snap.jump_impulse,
                    19.,
                    None,
                    theme,
                ))
                .child(styled_text(amount, value_style).color(white()));
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-jump")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        AudioFeedback::Speed(rate) => {
            let rate_text = speed(*rate);
            let width =
                (pad + 20. + gap + rune::text::advance(&rate_text, value_style).ceil() + pad)
                    .clamp(96., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::speed_icon(*rate, accent, 20., theme))
                .child(styled_text(rate_text, value_style).color(white()));
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-speed")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        AudioFeedback::Order(order) => {
            let label = order.label();
            let width = (pad + 19. + gap + rune::text::advance(label, label_style).ceil() + pad)
                .clamp(110., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::order_icon(
                    *order,
                    snap.order_pulse,
                    accent,
                    19.,
                    theme,
                ))
                .child(styled_text(label, label_style).color(white()));
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-order")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        AudioFeedback::Track { next, title } => {
            let width = (pad + 18. + gap + rune::text::advance(title, label_style).ceil() + pad)
                .clamp(120., max_pill_w);
            let inner = row()
                .gap(gap)
                .center_y()
                .child(motion_icons::track_icon(
                    *next,
                    snap.track_impulse,
                    accent,
                    18.,
                    theme,
                ))
                .child(
                    styled_text(title.clone(), label_style)
                        .color(white())
                        .max_w((width - (pad * 2. + 18. + gap)).max(48.))
                        .truncate_middle(),
                );
            Some(LiveCapsule {
                width,
                height: PILL_H,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("audio-live-track")
                        .size(width, PILL_H)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
    }
}

fn resting_content(
    snap: &AudioIslandSnapshot,
    sw: f32,
    text_left: f32,
    slot_w: f32,
    island_spring: Spring,
    theme: Theme,
) -> El {
    let ct = theme.compact_scale();
    let line_h = ct.line_px(20.) + 4.;
    let lyric_node = if let Some((idx, line)) = &snap.lyric {
        let mut node = row()
            .key(format!("audio-lyric-{idx}"))
            .size(slot_w, line_h)
            .center()
            .child(
                styled_text(line.clone(), ct.ty_body())
                    .color(white())
                    .align(Align::Center)
                    .max_w(slot_w)
                    .truncate_fade(),
            );
        if theme.motion {
            node = node
                .transition(Transition::roll(Edge::Bottom).combined(Transition::scale(0.94)))
                .transition_motion(
                    Curve::Spring(Spring::new(0.46, 0.14)),
                    Curve::tween(0.24, Easing::EASE_OUT),
                );
        }
        node
    } else {
        // Show FULL song title + artist without artificial truncation whenever it fits in `slot_w`.
        let mut inner = row().h(line_h).center().gap(5.);
        if let Some(artist) = snap.artist.as_deref().filter(|a| !a.is_empty()) {
            let title_style = ct.ty_body();
            let artist_style = ct.ty_sub();
            let sep_w = rune::text::advance("·", artist_style).ceil();
            let title_full = rune::text::advance(&snap.title, title_style).ceil() + 2.;
            let artist_full = rune::text::advance(artist, artist_style).ceil() + 2.;
            let sep_span = 5. + sep_w + 5.;
            if title_full + sep_span + artist_full <= slot_w + 1. {
                inner = inner
                    .child(styled_text(snap.title.clone(), title_style).color(white()))
                    .child(styled_text("·", artist_style).color(white().alpha(0.46)))
                    .child(styled_text(artist.to_owned(), artist_style).color(white().alpha(0.64)));
            } else {
                let avail = (slot_w - sep_span).max(48.);
                let artist_w = artist_full.min(avail * 0.45).max(36.);
                let title_w = (avail - artist_w).max(36.);
                inner = inner
                    .child(
                        styled_text(snap.title.clone(), title_style)
                            .color(white())
                            .max_w(title_w)
                            .truncate_fade(),
                    )
                    .child(styled_text("·", artist_style).color(white().alpha(0.46)))
                    .child(
                        styled_text(artist.to_owned(), artist_style)
                            .color(white().alpha(0.64))
                            .max_w(artist_w)
                            .truncate_fade(),
                    );
            }
        } else {
            let title_style = ct.ty_body();
            let title_full = rune::text::advance(&snap.title, title_style).ceil() + 2.;
            let mut label = styled_text(snap.title.clone(), title_style)
                .color(white())
                .align(Align::Center);
            if title_full > slot_w + 1. {
                label = label.max_w(slot_w).truncate_middle();
            }
            inner = inner.child(label);
        }
        let mut node = row()
            .key("audio-title-slot")
            .size(slot_w, line_h)
            .center()
            .child(inner);
        if theme.motion {
            node = node
                .transition(Transition::roll(Edge::Bottom).combined(Transition::scale(0.94)))
                .transition_motion(
                    Curve::Spring(Spring::new(0.46, 0.14)),
                    Curve::tween(0.24, Easing::EASE_OUT),
                );
        }
        node
    };

    let mut stage = el()
        .key("audio-lyric-stage")
        .absolute(text_left, 0.)
        .size(slot_w, PILL_H)
        .clip_fade(0., 6., 0., 6.)
        .center()
        .child(lyric_node);
    if theme.motion {
        stage = stage.frame_motion(Curve::Spring(island_spring));
    }

    let mut resting = el()
        .key("audio-resting-body")
        .size(sw, PILL_H)
        .child(stage);
    if theme.motion {
        resting = resting
            .frame_motion(Curve::Spring(island_spring))
            .transition(Transition::opacity())
            .transition_motion(Curve::tween(0.16, Easing::ENTER), Curve::linear(0.05));
    }
    resting
}

/// The left edge and mute target stay put as the slider grows toward Previous.
fn volume_pod<S: 'static>(
    snap: &AudioIslandSnapshot,
    available: f32,
    row_h: f32,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    const SIDE: f32 = 32.;
    let open = !snap.settings.volume_compact
        || snap.volume_expanded
        || matches!(snap.feedback, Some(AudioFeedback::Volume));
    let silent = snap.silent();
    let accent = theme.accent;
    let stretch = if open { snap.volume_stretch } else { 0. };
    let mag = stretch.abs();
    let expanded_w = available.min(146.);
    let resting_w: f32 = if snap.settings.volume_percent {
        82.
    } else {
        SIDE
    };
    let base = if open {
        expanded_w
    } else {
        resting_w.min(expanded_w)
    };
    let width = base + 6. * mag;
    let height = SIDE - 3. * mag;
    let radius = height * 0.5;
    let curve = Curve::Spring(if mag > 1e-4 {
        Spring::new(0.14, 0.0)
    } else if open {
        Spring::new(0.40, 0.24)
    } else {
        Spring::new(0.36, 0.16)
    });
    let mut pod = el()
        .key("audio-volume-pod")
        .absolute(-3. * mag, (row_h - height) * 0.5)
        .size(width, height)
        .radius(radius)
        .clip_rounded(radius)
        .fill(white().alpha(if open { 0.08 } else { 0.065 }))
        .border(
            1.,
            if open {
                accent.alpha(0.54 + mag * 0.18)
            } else {
                white().alpha(0.10)
            },
        )
        .on_hover_change(move |s: &mut S, over, tx| {
            dispatch(s, IslandAction::VolumeHover(over), tx);
        });
    if open {
        let liquid = transport::volume_fill(
            "audio-exp-vol-fill",
            width,
            SIDE,
            if silent { 0. } else { snap.volume },
            stretch,
            theme,
        );
        let mut slider = el()
            .key("audio-live-volume")
            .role("slider")
            .label(format!("音量 {}", snap.volume_readout()))
            .absolute(0., 0.)
            .size(width, height)
            .cursor(Cursor::Pointer)
            .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                let dragging = !matches!(d.phase, Phase::Up);
                let raw = ((d.x - 10.) / (expanded_w - 20.).max(1.)) as f64;
                dispatch(s, IslandAction::DragVolume { raw, dragging }, tx);
            })
            .child(liquid);
        if theme.motion {
            slider = slider
                .frame_motion(curve)
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.05));
        }
        pod = pod.child(slider);
    }
    if width >= 76. {
        let ct = theme.compact_scale();
        let style = if silent {
            ct.ty_sub_strong()
        } else {
            ct.ty_sub_num()
        };
        let mut value = row()
            .key("audio-volume-readout")
            .absolute(SIDE, 0.)
            .size(width - SIDE - 10., height)
            .center_y()
            .justify_end()
            .child(styled_text(snap.volume_readout(), style).color(white()));
        if theme.motion {
            value = value
                .frame_motion(curve)
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.12, Easing::ENTER), Curve::linear(0.05))
                .enter_delay(0.045);
        }
        pod = pod.child(value);
    }
    let mute = island_btn(
        "audio-mute",
        if silent {
            "取消静音  M"
        } else {
            "静音  M"
        },
        motion_icons::volume_icon(snap.volume, silent, stretch, accent, 18., theme),
        IslandAction::ToggleMute,
        dispatch,
    )
    .absolute(0., 0.)
    .size(SIDE, height)
    .radius(radius)
    .hover(Color::TRANSPARENT);
    if theme.motion {
        pod = pod.frame_motion(curve);
    }
    pod.child(mute)
}

#[allow(clippy::too_many_arguments)]
fn expanded_card<S: 'static>(
    snap: &AudioIslandSnapshot,
    scrub: Option<crate::island::Scrub>,
    sw: f32,
    sh: f32,
    hover_btn: Option<usize>,
    island_spring: Spring,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let ct = theme.compact_scale();
    let accent = theme.accent;
    let pad_x = 16.0_f32;
    let top_y = 14.0_f32;
    let close_sz = 28.0_f32;
    let close_x = sw - pad_x - close_sz;

    let plated = |btn: El, idx: usize| {
        btn.hover(Color::TRANSPARENT)
            .on_hover_change(move |s: &mut S, over, tx| {
                if over {
                    dispatch(s, IslandAction::ButtonHover(Some(idx)), tx);
                }
            })
    };

    // Indices for the shared hover plate: 1=close, 3=prev, 4=next, 5=order.
    let close_btn = plated(
        island_btn(
            "audio-close",
            "关闭窗口",
            icon(&CLOSE, 13.).color(white().alpha(0.72)),
            IslandAction::Quit,
            dispatch,
        )
        .size(close_sz, close_sz)
        .radius(close_sz * 0.5),
        1,
    );

    let order_badge = if let Some(AudioFeedback::Order(order)) = snap.feedback {
        let lbl = order.label();
        let bw = rune::text::advance(lbl, ct.ty_caption()).ceil() + 14.;
        let mut chip = el()
            .key("audio-exp-order-badge")
            .h(22.)
            .px(7.)
            .center()
            .radius(11.)
            .fill(accent.alpha(0.16))
            .border(1., accent.alpha(0.36))
            .child(styled_text(lbl, ct.ty_caption()).color(accent));
        if theme.motion {
            chip = chip
                .transition(Transition::scale(0.88).combined(Transition::opacity()))
                .transition_motion(Curve::Spring(Spring::new(0.28, 0.16)), Curve::linear(0.08));
        }
        Some((chip, bw))
    } else {
        None
    };
    let badge_reserve = order_badge.as_ref().map_or(0., |(_, w)| *w + 6.);

    // 1. Right of spinning 56x56 circular vinyl disc:
    //    - When synced lyrics are active: Row 1 = compact `Title · Artist`, Row 2 = live Apple Music rolling lyric!
    //    - During intro / no lyrics: Row 1 = primary `Title`, Row 2 = `Artist · Album` (deduplicated).
    let row1_w = (close_x - EXP_META_LEFT - badge_reserve - 8.).max(72.);
    let row2_w = (sw - EXP_META_LEFT - EXP_RIGHT_PAD).max(80.);

    let header_block = if let Some((idx, line)) = &snap.lyric {
        let mut meta_row = row()
            .key("audio-exp-meta")
            .absolute(EXP_META_LEFT, top_y + 2.)
            .size(row1_w, 20.)
            .center_y()
            .gap(6.);
        if let Some(artist) = snap.artist.as_deref().filter(|a| !a.is_empty()) {
            let artist_txt = format!("·  {artist}");
            let t_full = rune::text::advance(&snap.title, ct.ty_sub_strong()).ceil() + 2.;
            let a_full = rune::text::advance(&artist_txt, ct.ty_sub()).ceil() + 2.;
            if t_full + 6. + a_full <= row1_w + 1. {
                meta_row = meta_row
                    .child(
                        styled_text(snap.title.clone(), ct.ty_sub_strong())
                            .color(white().alpha(0.76)),
                    )
                    .child(styled_text(artist_txt, ct.ty_sub()).color(white().alpha(0.48)));
            } else {
                let avail = (row1_w - 6.).max(40.);
                let aw = a_full.min(avail * 0.42).max(32.);
                let tw = (avail - aw).max(32.);
                meta_row = meta_row
                    .child(
                        styled_text(snap.title.clone(), ct.ty_sub_strong())
                            .color(white().alpha(0.76))
                            .max_w(tw)
                            .truncate_fade(),
                    )
                    .child(
                        styled_text(artist_txt, ct.ty_sub())
                            .color(white().alpha(0.48))
                            .max_w(aw)
                            .truncate_fade(),
                    );
            }
        } else {
            meta_row = meta_row.child(
                styled_text(snap.title.clone(), ct.ty_sub_strong())
                    .color(white().alpha(0.76))
                    .max_w(row1_w)
                    .truncate_fade(),
            );
        }

        let line_h = ct.line_px(20.) + 6.;
        let mut lyric_el = row()
            .key(format!("audio-exp-lyric-{idx}"))
            .size(row2_w, line_h)
            .center_y()
            .child(
                styled_text(line.clone(), featured_text(ct))
                    .color(white())
                    .max_w(row2_w)
                    .truncate_fade(),
            );
        if theme.motion {
            lyric_el = lyric_el
                .transition(Transition::roll(Edge::Bottom).combined(Transition::opacity()))
                .transition_motion(
                    Curve::Spring(Spring::new(0.46, 0.14)),
                    Curve::tween(0.24, Easing::EASE_OUT),
                );
        }
        let mut lyric_stage = el()
            .key("audio-exp-lyric-stage")
            .absolute(EXP_META_LEFT, top_y + 24.)
            .size(row2_w, 32.)
            .clip_fade(0., 5., 0., 5.)
            .center_y()
            .child(lyric_el);
        if theme.motion {
            lyric_stage = lyric_stage.frame_motion(Curve::Spring(island_spring));
        }

        el().size(sw, top_y + COVER_EXP)
            .child(meta_row)
            .child(lyric_stage)
    } else {
        let mut meta = col()
            .key("audio-exp-meta")
            .absolute(EXP_META_LEFT, top_y)
            .size(row1_w, COVER_EXP)
            .justify_center()
            .gap(3.)
            .child(
                styled_text(snap.title.clone(), featured_text(ct))
                    .color(white())
                    .max_w(row1_w)
                    .truncate_fade(),
            );
        if let Some(sub) = snap.subtitle_line() {
            meta = meta.child(
                styled_text(sub, ct.ty_sub())
                    .color(white().alpha(0.60))
                    .max_w(row2_w)
                    .truncate_fade(),
            );
        }
        el().size(sw, top_y + COVER_EXP).child(meta)
    };

    let mut top_right = el()
        .key("audio-exp-top-actions")
        .absolute(close_x - badge_reserve, top_y - 2.)
        .size(close_sz + badge_reserve, close_sz)
        .on_hover_change(move |s: &mut S, over, tx| {
            if !over {
                dispatch(s, IslandAction::ButtonHover(None), tx);
            }
        });
    if hover_btn == Some(1) {
        top_right = top_right.child(sliding_plate(
            "audio-top-hover",
            [badge_reserve, 0., close_sz, close_sz],
            close_sz * 0.5,
            white().alpha(0.13),
            theme,
        ));
    }
    let mut top_right_row = row()
        .size(close_sz + badge_reserve, close_sz)
        .center_y()
        .justify_end()
        .gap(6.);
    if let Some((chip, _)) = order_badge {
        top_right_row = top_right_row.child(chip);
    }
    top_right = top_right.child(top_right_row.child(close_btn));

    // Keep the scrub rail mounted during all volume interactions.
    let timeline_y = (top_y + COVER_EXP + 12.).min(sh - 68.);
    let timeline_w = (sw - pad_x * 2.).max(140.);
    let middle_row = {
        let cur = scrub.map_or(snap.time, |sc| sc.time);
        let dur = snap.duration;
        let ratio = if snap.ended {
            1.
        } else if dur > 0. {
            (cur / dur).clamp(0., 1.) as f32
        } else {
            0.
        };
        let time_style = ct.ty_caption_num();
        let clock_w =
            rune::text::advance(if dur >= 3600. { "0:00:00" } else { "00:00" }, time_style).ceil()
                + 4.;
        let track_w = (timeline_w - clock_w * 2. - 16.).max(60.);
        let knob = 11.0_f32;
        let span = (track_w - knob).max(1.);
        let knob_x = span * ratio;
        let x_to_time = move |x: f32| ((x - knob * 0.5) / span).clamp(0., 1.) as f64 * dur;

        let scrub_rail = el()
            .key("audio-scrub")
            .role("slider")
            .label("播放进度")
            .size(track_w, 22.)
            .cursor(Cursor::Pointer)
            .hover_group()
            .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                if dur <= 0. {
                    return;
                }
                let abs = x_to_time(d.x);
                match d.phase {
                    Phase::Down => {
                        d.data = cur as f32;
                        dispatch(s, IslandAction::ScrubBegin { x: d.x, abs }, tx);
                    }
                    Phase::Move => {
                        dispatch(
                            s,
                            IslandAction::ScrubMove {
                                x: d.x,
                                lift: (-d.dy).max(0.),
                                span,
                                dur,
                                abs,
                            },
                            tx,
                        );
                    }
                    Phase::Up => {
                        dispatch(
                            s,
                            IslandAction::ScrubEnd {
                                x: d.x,
                                lift: (-d.dy).max(0.),
                                span,
                                dur,
                                abs,
                                cancelled: d.cancelled(),
                                orig: d.data as f64,
                            },
                            tx,
                        );
                    }
                }
            })
            .child(
                el().size(track_w, 4.)
                    .absolute(0., 9.)
                    .radius(2.)
                    .fill(white().alpha(0.22))
                    .group_fill(white().alpha(0.32)),
            )
            .child(
                el().key("audio-scrub-played")
                    .size((knob_x + knob * 0.5).clamp(4., track_w), 4.)
                    .absolute(0., 9.)
                    .radius(2.)
                    .fill(accent),
            )
            .child(
                el().size(knob, knob)
                    .absolute(knob_x, 11. - knob * 0.5)
                    .radius(knob * 0.5)
                    .fill(white())
                    .group_opacity(if scrub.is_some() { 1. } else { 0. }, 1.)
                    .shadow(1., 5., Color::BLACK.alpha(0.32)),
            );

        row()
            .key("audio-exp-timeline")
            .absolute(pad_x, timeline_y)
            .size(timeline_w, 22.)
            .center_y()
            .gap(8.)
            .child(
                row()
                    .w(clock_w)
                    .h(20.)
                    .center_y()
                    .child(styled_text(clock(cur), time_style).color(white().alpha(0.80))),
            )
            .child(scrub_rail)
            .child(
                row()
                    .w(clock_w)
                    .h(20.)
                    .justify_end()
                    .center_y()
                    .child(styled_text(clock(dur), time_style).color(white().alpha(0.56))),
            )
    };

    // 3. Bottom transport controls row: [Mute]  ---  [Prev] (Play/Pause) [Next]  ---  [Order]
    let (play_label, play_glyph) = if snap.ended {
        (
            "重新播放  空格",
            icon(&REPLAY, 18.).key("audio-replay-icon").color(ink()),
        )
    } else if snap.playing {
        (
            "暂停  空格",
            motion_icons::playback_icon(true, ink(), 17., theme),
        )
    } else {
        (
            "播放  空格",
            motion_icons::playback_icon(false, ink(), 17., theme),
        )
    };

    let controls_y = (sh - 52.).max(timeline_y + 22.);
    let controls_w = (sw - pad_x * 2.).max(200.);
    let side_btn = 32.0_f32;
    let prev_w = 34.0_f32;
    let play_d = 38.0_f32;
    let center_gap = 10.0_f32;
    let center_w = prev_w + center_gap + play_d + center_gap + prev_w;
    let center_x = ((controls_w - center_w) * 0.5).max(side_btn + 8.);
    let order_x = (controls_w - side_btn).max(center_x + center_w + 8.);

    let volume = volume_pod(snap, center_x - 8., play_d, theme, dispatch);

    let prev_btn = plated(
        island_btn(
            "audio-prev",
            "上一首  PageUp",
            motion_icons::track_icon(
                false,
                snap.track_impulse,
                white().alpha(if snap.can_prev { 0.94 } else { 0.34 }),
                18.,
                theme,
            ),
            IslandAction::Prev,
            dispatch,
        )
        .size(prev_w, prev_w)
        .radius(prev_w * 0.5),
        3,
    )
    .absolute(center_x, (play_d - prev_w) * 0.5);

    let play_btn = island_btn(
        "audio-play",
        play_label,
        play_glyph,
        IslandAction::TogglePlay,
        dispatch,
    )
    .size(play_d, play_d)
    .radius(play_d * 0.5)
    .fill(accent)
    .shadow(3., 12., accent.alpha(0.24))
    .hover_fill(accent.mix(white(), 0.22))
    .press_fill(accent.mix(ink(), 0.18))
    .press_scale(0.93)
    .on_hover_change(move |s: &mut S, over, tx| {
        if over {
            dispatch(s, IslandAction::ButtonHover(None), tx);
        }
    })
    .absolute(center_x + prev_w + center_gap, 0.);

    let next_btn = plated(
        island_btn(
            "audio-next",
            "下一首  PageDown",
            motion_icons::track_icon(
                true,
                snap.track_impulse,
                white().alpha(if snap.can_next { 0.94 } else { 0.34 }),
                18.,
                theme,
            ),
            IslandAction::Next,
            dispatch,
        )
        .size(prev_w, prev_w)
        .radius(prev_w * 0.5),
        4,
    )
    .absolute(
        center_x + prev_w + center_gap + play_d + center_gap,
        (play_d - prev_w) * 0.5,
    );

    let order_btn = plated(
        island_btn(
            "audio-order",
            &format!("{}  L", snap.play_order.label()),
            motion_icons::order_icon(
                snap.play_order,
                snap.order_pulse,
                accent,
                18.,
                theme,
            ),
            IslandAction::CycleOrder,
            dispatch,
        )
        .size(side_btn, side_btn)
        .radius(side_btn * 0.5),
        5,
    )
    .absolute(order_x, (play_d - side_btn) * 0.5);

    let mut controls = el()
        .key("audio-island-controls")
        .absolute(pad_x, controls_y)
        .size(controls_w, play_d)
        .on_hover_change(move |s: &mut S, over, tx| {
            if !over {
                dispatch(s, IslandAction::ButtonHover(None), tx);
            }
        });

    if let Some(h_idx) = hover_btn {
        let plate_rect = match h_idx {
            3 => Some(([center_x, (play_d - prev_w) * 0.5, prev_w, prev_w], prev_w * 0.5)),
            4 => Some((
                [
                    center_x + prev_w + center_gap + play_d + center_gap,
                    (play_d - prev_w) * 0.5,
                    prev_w,
                    prev_w,
                ],
                prev_w * 0.5,
            )),
            5 => Some(([order_x, (play_d - side_btn) * 0.5, side_btn, side_btn], side_btn * 0.5)),
            _ => None,
        };
        if let Some((rect, rad)) = plate_rect {
            controls = controls.child(sliding_plate(
                "audio-island-hover",
                rect,
                rad,
                white().alpha(0.13),
                theme,
            ));
        }
    }

    controls = controls
        .child(volume)
        .child(prev_btn)
        .child(play_btn)
        .child(next_btn)
        .child(order_btn);

    let mut body = el()
        .key("audio-hover-body")
        .size(sw, sh)
        .child(header_block)
        .child(top_right)
        .child(middle_row)
        .child(controls);
    if theme.motion {
        body = body
            .frame_motion(Curve::Spring(island_spring))
            .transition(Transition::offset(0., 5.).combined(Transition::opacity()))
            .transition_motion(Curve::tween(0.20, Easing::ENTER), Curve::linear(0.075))
            .enter_delay(0.045);
    } else {
        body = body.transition(Transition::none()).mount_whole();
    }
    body
}

#[allow(clippy::too_many_arguments)]
fn render_capsule<S: 'static>(
    snap: &AudioIslandSnapshot,
    hovered: bool,
    hover_anchor_w: f32,
    hover_btn: Option<usize>,
    scrub: Option<crate::island::Scrub>,
    anchor: DockAnchor,
    w: f32,
    h: f32,
    theme: Theme,
    dispatch: impl Fn(&mut S, IslandAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = theme.accent;
    let max_pill_w = (w - MARGIN_X * 2.).min(PILL_MAX_W).max(PILL_MIN_W);
    let max_card_w = (w - MARGIN_X * 2.).min(640.).max(260.);
    let max_card_h = (h - MARGIN_TOP - MARGIN_BOTTOM).max(112.);
    let (rest_w, text_left, slot_w) = resting_metrics(snap, theme, max_pill_w);

    // Stay rock-solid expanded when hovered or scrubbing: clicking Order / Mute / Track or
    // scrolling volume inside the expanded card NEVER collapses the island back to a pill!
    let show_expanded = hovered || scrub.is_some() || snap.volume_dragging;
    let live = if show_expanded {
        None
    } else {
        live_capsule(snap, theme, max_pill_w, dispatch)
    };
    let showing_live = live.is_some();

    let (sw, sh, dx, dy, stretching, elastic_snap) = if let Some(act) = &live {
        (
            act.width.min(max_pill_w),
            act.height.min(PILL_H),
            act.dx,
            act.dy,
            act.stretching,
            act.elastic_snap,
        )
    } else if show_expanded {
        let ew = expanded_width(snap, hover_anchor_w, theme, max_card_w);
        let eh = EXP_H.min(max_card_h);
        (ew, eh, 0., 0., false, false)
    } else {
        (rest_w, PILL_H, 0., 0., false, false)
    };

    let (sx, sy) = anchored_origin(w, h, sw, sh, anchor, dx, dy);

    let island_spring = if stretching {
        Spring::new(0.14, 0.0)
    } else if elastic_snap {
        Spring::new(0.40, 0.30)
    } else if showing_live {
        Spring::new(0.32, 0.16)
    } else if show_expanded {
        Spring::new(0.38, 0.12)
    } else {
        Spring::new(0.36, 0.10)
    };

    let content = if let Some(act) = live {
        act.content
    } else if show_expanded {
        expanded_card(snap, scrub, sw, sh, hover_btn, island_spring, theme, dispatch)
    } else {
        resting_content(snap, sw, text_left, slot_w, island_spring, theme)
    };

    let radius = if show_expanded { 28. } else { sh * 0.5 };
    let mut surface = transport::glass(theme)
        .key("audio-island-surface")
        .role("region")
        .label("灵动音乐岛")
        .hit()
        .absolute(sx, sy)
        .size(sw, sh)
        .radius(radius)
        .clip_rounded(radius)
        .on_hover_change(move |s: &mut S, over, tx| {
            dispatch(
                s,
                IslandAction::CapsuleHover {
                    over,
                    resting_w: rest_w,
                },
                tx,
            );
        })
        .on_wheel(move |s: &mut S, e, tx| {
            dispatch(s, IslandAction::Wheel(e), tx);
            true
        })
        .on_drag(move |s: &mut S, d: &mut Drag, tx| match d.phase {
            Phase::Down => {
                d.data = 0.;
                if d.clicks >= 2 {
                    d.data = 1.;
                    dispatch(s, IslandAction::ExitMini, tx);
                }
            }
            Phase::Move => {
                if d.data == 0. && d.dx.hypot(d.dy) >= 4. {
                    d.data = 1.;
                    tx.drag_window();
                }
            }
            Phase::Up => {
                // A tap may arrive without a preceding hover (pen or touch).
                if d.data == 0. && !d.cancelled() && !show_expanded {
                    dispatch(s, IslandAction::CapsuleHover { over: true, resting_w: rest_w }, tx);
                }
            }
        });
    surface = if showing_live {
        surface.border(1.5, accent.alpha(if stretching { 0.74 } else { 0.56 }))
    } else {
        surface.child(snap.light.rim(theme).key("music-rim"))
    };
    surface = surface.child(content);
    if show_expanded {
        surface = surface.continuous_corners();
    }
    if !showing_live {
        // Inset the disc inside the left semicircle without moving the lyric stage.
        let (cover_sz, cover_x, cover_y) = if show_expanded {
            (COVER_EXP, 16., 14.)
        } else {
            (COVER_REST, COVER_INSET, COVER_INSET)
        };
        let mut cover = cover_disc(snap, cover_sz, show_expanded, theme, dispatch)
            .absolute(cover_x, cover_y);
        if theme.motion {
            cover = cover
                .frame_motion(Curve::Spring(island_spring))
                .transition(Transition::scale(0.86).combined(Transition::opacity()))
                .transition_motion(Curve::Spring(Spring::new(0.28, 0.20)), Curve::linear(0.05));
        }
        surface = surface.child(cover);
    }
    if theme.motion {
        surface = surface
            .frame_motion(Curve::Spring(island_spring))
            .press_scale_xy(0.984, 0.963)
            .press_motion(
                Curve::tween(0.075, Easing::EASE_OUT),
                Curve::Spring(Spring::new(0.32, 0.18)),
            );
    }

    let mut root = el()
        .key("audio-island")
        .absolute(0., 0.)
        .size(w, h)
        .fill(Color::TRANSPARENT)
        .child(surface);

    if theme.motion {
        root = root
            .transition(Transition::opacity().combined(Transition::scale(0.965)))
            .transition_motion(Curve::tween(0.20, Easing::ENTER), Curve::linear(0.14));
    }

    // Full-capsule perimeter progress ring (12 o'clock clockwise) in resting pill mode.
    if !showing_live && !show_expanded && snap.duration > 0. {
        let progress = snap.progress;
        let ring = el()
            .key("audio-island-progress")
            .absolute(0., 0.)
            .size(w, h)
            .shape_between(["audio-island-surface".to_owned()], move |rects, _| {
                let Some([[rx, ry, rw, rh]]) = rects else {
                    return Shape::new();
                };
                transport::outline_at(rx, ry, rw, rh, accent).drawn(progress)
            });
        root = root.child(ring);
    }

    root
}

/// Renders the Audio Dynamic Island inside the main window (used by unit tests & `playback_test`).
pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let snap = AudioIslandSnapshot::from_player(s);
    render_capsule(
        &snap,
        s.island.audio_island_hovered,
        s.island.audio_island_hover_w,
        s.hover.index(HoverGroup::AudioIsland),
        s.scrub,
        s.island.audio_island_anchor,
        w,
        h,
        theme,
        dispatch_player,
    )
}

/// Renders the Audio Dynamic Island inside Rune's native transparent floating `Overlay`.
pub(crate) fn overlay_view(st: &AudioOverlayState, cx: &mut Cx<AudioOverlayState>) -> El {
    cx.press_on_return();
    cx.keyboard_focus_only();
    let (w, h) = cx.window_size();
    let settings = st.snap.settings;
    let light = !settings.scheme.is_dark(cx.system_dark());
    let motion = settings.motion;
    cx.reduced_motion(!motion);
    let p = match settings.accent {
        Accent::Video => st.snap.adaptive,
        Accent::Mint => Palette::default(),
        Accent::System => Palette::flat(cx.accent()),
        Accent::Custom => Palette::flat(Color::srgb(settings.custom)),
    };
    let theme = Theme {
        accent: palette::legible(p.accent, false),
        wash: p.wash,
        secondary: palette::legible(p.secondary, false),
        glass: settings.glass,
        motion,
        light,
        scale: settings.text_scale.factor(),
        fg: if light { ink() } else { white() },
        base: Color::srgb(if light { 0xfaf9f5 } else { 0x1e1d1b }),
    };
    let mut root = render_capsule(
        &st.snap,
        st.hovered,
        st.hover_anchor_w,
        st.hover_btn,
        st.scrub,
        st.anchor,
        w,
        h,
        theme,
        dispatch_overlay,
    );
    if let Some(surface) = root.children.first_mut() {
        *surface = std::mem::replace(surface, el()).on_screen_layout(|st: &mut AudioOverlayState, rect| {
            st.observe_screen_rect(rect);
        });
    }
    root
}

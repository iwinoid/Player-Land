//! Full-window audio view. Playback, track selection and the dock stay with Player.
use super::*;
use crate::lyrics::{LyricLine, Lyrics};
use rune::{AnimExt, Drag, LoopSpec, Phase};

#[derive(Clone, Copy, Debug)]
struct VinylScrub {
    last_angle: f32,
    orig_time: f64,
    moved: bool,
    center: [f32; 2],
    secs_per_turn: f64,
}

#[derive(Default)]
pub(crate) struct LyricView {
    pub(super) hidden: bool,
    browsing: Option<f32>,
    resume_at: Option<f64>,
    vinyl_scrub: Option<VinylScrub>,
    vinyl_angle: f32,
}

impl LyricView {
    pub(crate) fn follow(&mut self) {
        self.browsing = None;
        self.resume_at = None;
    }

    pub(crate) fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.resume_at.is_some_and(|due| now >= due) {
            self.follow();
            tx.animated();
            return true;
        }
        false
    }
}

pub(super) fn toggle(s: &mut Player, tx: &mut Tx) {
    s.panel = None;
    s.lyric_view.hidden = !s.lyric_view.hidden;
    s.lyric_view.follow();
    tx.animated();
}

// A fixed reflection over a moving label keeps the light anchored to the room.
fn record(
    d: f32,
    snap: &AudioIslandSnapshot,
    vinyl_angle: f32,
    scratching: bool,
    theme: Theme,
) -> El {
    let dark = Color::srgb(0x090a0d);
    let bright = Color::srgb(0x48494d);
    let rim = if scratching {
        theme.accent.alpha(0.58)
    } else {
        white().alpha(0.16)
    };
    let mut disc = el()
        .key("music-record")
        .size(d, d)
        .radius(d * 0.5)
        .fill(dark)
        .border(if scratching { 1.5 } else { 1. }, rim)
        .shadow(10., 28., Color::BLACK.alpha(0.30))
        .conic_gradient(
            [0.5, 0.5],
            0.,
            [
                (0., dark),
                (0.09, bright),
                (0.135, Color::srgb(0x1d1e21)),
                (0.23, dark),
                (0.38, Color::srgb(0x242528)),
                (0.5, dark),
                (0.595, bright),
                (0.65, Color::srgb(0x1d1e21)),
                (0.72, dark),
                (0.88, Color::srgb(0x242528)),
                (1., dark),
            ],
        );
    for i in 0..18 {
        let r = d * (0.48 - 0.014 * i as f32);
        let pad = d * 0.5 - r;
        disc = disc.child(
            el().absolute(pad, pad)
                .size(2. * r, 2. * r)
                .radius(r)
                .border(if i % 5 == 0 { 1.2 } else { 0.65 }, Color::BLACK.alpha(0.4)),
        );
    }
    let l = d * 0.395;
    let label = el()
        .absolute((d - l) * 0.5, (d - l) * 0.5)
        .size(l, l)
        .radius(l * 0.5)
        .clip_rounded(l * 0.5)
        .fill(theme.accent)
        .gradient(white().alpha(0.18), Color::BLACK.alpha(0.19))
        .child(
            el().absolute(-l * 0.1, l * 0.58)
                .size(l * 1.2, l * 0.26)
                .fill(Color::BLACK.alpha(0.22)),
        )
        .child(
            el().absolute(l * 0.435, l * 0.435)
                .size(l * 0.13, l * 0.13)
                .radius(l * 0.065)
                .fill(dark)
                .border(1., white().alpha(0.42)),
        );
    let mut rotor = el()
        .key("music-rotor")
        .size(d, d)
        .origin(0.5, 0.5)
        .rotate(vinyl_angle)
        .child(label)
        .child(
            el().absolute(d * 0.86, d * 0.32)
                .size(d * 0.013, d * 0.013)
                .radius(d * 0.007)
                .fill(white().alpha(0.48)),
        );
    if snap.playing && theme.motion && !scratching {
        rotor = rotor.looping(LoopSpec::rotation(12.));
    }
    disc.child(rotor)
}

fn album(s: &Player, snap: &AudioIslandSnapshot, d: f32, theme: Theme) -> (El, f32) {
    // Seeking or rebuilding the audio filter graph can briefly detach the
    // full-resolution artwork. Keep the cached cover underneath until it returns.
    let image = if let Some(surface) = &snap.surface
        && (d >= 80. || snap.cover.is_none())
    {
        let mut sleeve = el();
        if let Some(pixels) = &snap.cover {
            sleeve = sleeve.pixels_fit(pixels, SurfaceFit::Fill);
        }
        Some(sleeve.child(
            el().absolute(0., 0.).w_full().h_full().native_surface(surface, SurfaceFit::Fill),
        ))
    } else {
        snap.cover
            .as_ref()
            .map(|pixels| el().pixels_fit(pixels, SurfaceFit::Fill))
    };
    let overhang = if image.is_some() && d >= 80. {
        d * 0.235
    } else {
        0.
    };
    let width = d + overhang;
    let scratching = s.lyric_view.vinyl_scrub.as_ref().is_some_and(|v| v.moved);
    let record_x = if snap.playing || scratching {
        overhang
    } else {
        overhang * 0.46
    };
    let platter_center = [record_x + d * 0.5, d * 0.5];
    let can_scrub = snap.duration > 0. && d >= 72.;
    let mut art = el()
        .key("music-artwork")
        .size(width, d)
        .role("button")
        .label("点击播放/暂停，旋转拖动唱片调节进度")
        .help(if can_scrub {
            "顺时针拖动唱片前进，逆时针拖动后退 · 点击播放/暂停"
        } else {
            "切换播放与暂停  空格"
        })
        .focusable(true)
        .focus_ring(2., 3., theme.accent)
        .cursor(if scratching {
            Cursor::Grabbing
        } else if can_scrub {
            Cursor::Grab
        } else {
            Cursor::Pointer
        })
        .on_drag(move |s: &mut Player, drag: &mut Drag, tx| {
            match drag.phase {
                Phase::Down => {
                    let dx = drag.x - platter_center[0];
                    let dy = drag.y - platter_center[1];
                    let secs_per_turn = (s.media.duration * 0.14).clamp(18., 90.);
                    s.lyric_view.vinyl_scrub = Some(VinylScrub {
                        last_angle: dy.atan2(dx),
                        orig_time: s.media.time,
                        moved: false,
                        center: platter_center,
                        secs_per_turn,
                    });
                }
                Phase::Move => {
                    let Some(mut vs) = s.lyric_view.vinyl_scrub else {
                        return;
                    };
                    if !vs.moved && can_scrub && drag.dx.hypot(drag.dy) >= 5. {
                        vs.moved = true;
                        s.panel = None;
                        s.lyric_view.browsing = None;
                        s.lyric_view.resume_at = None;
                        s.scrub = Some(crate::island::Scrub::begin(drag.x, vs.orig_time));
                        s.seek(vs.orig_time, false);
                    }
                    if vs.moved && s.media.duration > 0. {
                        let rx = drag.x - vs.center[0];
                        let ry = drag.y - vs.center[1];
                        if rx.hypot(ry) >= 10. {
                            let angle = ry.atan2(rx);
                            let mut delta = angle - vs.last_angle;
                            if delta > std::f32::consts::PI {
                                delta -= std::f32::consts::TAU;
                            } else if delta < -std::f32::consts::PI {
                                delta += std::f32::consts::TAU;
                            }
                            vs.last_angle = angle;
                            s.lyric_view.vinyl_angle =
                                (s.lyric_view.vinyl_angle + delta).rem_euclid(std::f32::consts::TAU);
                            let dt = (f64::from(delta) / std::f64::consts::TAU) * vs.secs_per_turn;
                            let cur = s.scrub.map_or(vs.orig_time, |sc| sc.time);
                            let target = (cur + dt).clamp(0., s.media.duration);
                            if let Some(sc) = &mut s.scrub {
                                sc.time = target;
                            } else {
                                s.scrub = Some(crate::island::Scrub::begin(drag.x, target));
                            }
                            s.seek(target, false);
                            tx.instant();
                        }
                    }
                    s.lyric_view.vinyl_scrub = Some(vs);
                }
                Phase::Up => {
                    let Some(vs) = s.lyric_view.vinyl_scrub.take() else {
                        return;
                    };
                    if vs.moved {
                        let target = if drag.cancelled() {
                            vs.orig_time
                        } else {
                            s.scrub.map_or(vs.orig_time, |sc| sc.time)
                        };
                        s.scrub = None;
                        s.media.time = target;
                        s.seek(target, true);
                        tx.animated();
                    } else if !drag.cancelled() {
                        s.toggle(tx);
                    }
                }
            }
        });
    if image.is_none() || overhang > 0. {
        let gap = if image.is_none() { 0. } else { d * 0.035 };
        art = art.child(
            record(
                d - 2. * gap,
                snap,
                s.lyric_view.vinyl_angle,
                scratching,
                theme,
            )
            .absolute(record_x + gap, gap)
            .frame_motion(Curve::Spring(Spring::new(0.58, 0.04))),
        );
    }
    if let Some(image) = image {
        let r = (d * 0.065).clamp(6., 22.);
        art = art.child(
            el().key("music-sleeve")
                .absolute(0., 0.)
                .size(d, d)
                .radius(r)
                .clip_rounded(r)
                .fill(Color::srgb(0x181a20))
                .shadow(12., 30., Color::BLACK.alpha(0.38))
                .child(image.size(d, d))
                .child(el().absolute(0., 0.).size(d, d).radius(r).border_gradient(
                    1.,
                    white().alpha(0.27),
                    white().alpha(0.08),
                )),
        );
    }
    if theme.motion {
        art = art
            .press_scale(if scratching { 1. } else { 0.976 })
            .transition(Transition::scale(0.87).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.52, 0.11)), Curve::linear(0.14))
            .scale(if snap.playing || scratching { 1. } else { 0.955 })
            .scale_motion(Curve::Spring(Spring::new(0.48, 0.08)));
    }
    (art, width)
}

struct Verse {
    index: usize,
    height: f32,
    content: El,
}

fn verse(
    line: &LyricLine,
    index: usize,
    width: f32,
    font: f32,
    active: bool,
    synced: bool,
    centered: bool,
    theme: Theme,
) -> Verse {
    let highlighted = synced && active;
    let line_font = if highlighted {
        font
    } else if synced {
        (font * 0.80).max(13.5)
    } else {
        (font * 0.85).max(14.)
    };
    let sub_font = (line_font * 0.65).max(11.5);
    let original = TextStyle::new(line_font, if highlighted { 650. } else { 400. })
        .lh((line_font * 1.35).ceil());
    let sub = TextStyle::new(
        sub_font,
        if highlighted { 450. } else { 400. },
    )
    .lh((sub_font * 1.42).ceil());
    let text_w = width - 20.;
    let wrapped = |t: &str, style| {
        let h = rune::text::measure(t, &[], style, Some(text_w)).1.ceil();
        let text = styled_text(t, style).w(text_w).h(h).wrap();
        let text = if centered { text.align(Align::Center) } else { text };
        (text, h)
    };
    let inset = (line_font * 0.34).round();
    let mut body = col()
        .key(format!("music-line-{index}"))
        .w(width)
        .px(10.)
        .py(inset)
        .gap(4.)
        .radius(10.);
    let mut height = inset * 2.;
    if line.text.is_empty() {
        let mut dots = row().gap(6.).h(line_font).center_y();
        if centered {
            dots = dots.w(text_w).center();
        }
        for _ in 0..3 {
            dots = dots.child(el().size(6., 6.).radius(3.).fill(theme.accent));
        }
        body = body.child(dots);
        height += line_font;
    } else {
        let (lyric, h) = wrapped(&line.text, original);
        height += h;
        body = body.child(lyric);
        if let Some(translation) = &line.translation {
            let (translated, sub_h) = wrapped(translation, sub);
            height += 4. + sub_h;
            body = body.child(translated.color(white().alpha(if highlighted { 0.80 } else { 0.66 })));
        }
    }
    if synced && !line.text.is_empty() {
        let time = line.time;
        body = body
            .role("button")
            .label(format!("跳到 {}  {}", clock(time), line.text))
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(1.5, -1., theme.accent)
            .hover(white().alpha(0.12))
            .press_scale(0.987)
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                if s.panel.take().is_none() {
                    s.seek(time, true);
                }
                tx.animated();
            });
    }
    let mut verse = body
        .h(height)
        .origin(if centered { 0.5 } else { 0. }, 0.5)
        .scale(if highlighted || !synced { 1. } else { 0.975 })
        .transition(Transition::none());
    if theme.motion {
        verse = verse
            .scale_motion(Curve::Spring(Spring::new(0.46, 0.04)))
            .opacity_motion(Curve::tween(0.32, Easing::EASE_OUT));
    }
    Verse {
        index,
        height,
        content: verse,
    }
}

fn lyrics(s: &Player, song: &Lyrics, width: f32, height: f32, centered: bool, theme: Theme) -> El {
    let time = s.scrub.map_or(s.media.time, |scrub| scrub.time);
    let active = song.position_at(time);
    let end = song.lines.len() - 1;
    let position = s
        .lyric_view
        .browsing
        .unwrap_or(active.unwrap_or(0) as f32)
        .min(end as f32);
    let focus = position.floor() as usize;
    let font = (width * 0.063).min(height * 0.095).clamp(16., 37.) * theme.layout_scale();
    let fade = (height * 0.17).min(74.);
    let mut stage = el()
        .key("music-lyrics")
        .size(width, height)
        .clip_fade(0., fade, 0., fade)
        .on_wheel(move |s: &mut Player, e, tx| {
            if s.preferences || s.playlist_picker || s.panel.is_some() || e.dy.abs() <= e.dx.abs() {
                return false;
            }
            let delta = if e.precise {
                e.dy / (font * 2.1)
            } else {
                e.dy.signum()
            };
            let scroll = &mut s.lyric_view;
            let start = scroll.browsing.unwrap_or(position);
            scroll.browsing = Some((start - delta).clamp(0., end as f32));
            if s.lyrics.current.as_ref().is_some_and(|l| l.synced) {
                let due = tx.clock() + 3.5;
                scroll.resume_at = Some(due);
                tx.wake_at(due);
            }
            tx.animated();
            true
        });

    // Keep a small overscan on both sides. Each line retains its key and its own
    // spring, even as a wrapped line or translation changes the next target.
    let make = |i| {
        verse(
            &song.lines[i],
            i,
            width,
            font,
            active == Some(i),
            song.synced,
            centered,
            theme,
        )
    };
    let current = make(focus);
    let mid = if song.synced {
        height * 0.44
    } else {
        (fade + current.height * 0.5).min(height * 0.5)
    };
    let mut top = mid - current.height * 0.5 - position.fract() * current.height;
    let mut bottom = top + current.height;
    let overscan = font * 3.;
    let mut rows = vec![current];
    for i in (focus + 1)..=end {
        if bottom > height + overscan {
            break;
        }
        let next = make(i);
        bottom += next.height;
        rows.push(next);
    }
    for i in (0..focus).rev() {
        if top < -overscan {
            break;
        }
        let previous = make(i);
        top -= previous.height;
        rows.insert(0, previous);
    }
    for row in rows {
        let dist = row.index as isize - focus as isize;
        let alpha = if !song.synced || s.lyric_view.browsing.is_some() {
            if active == Some(row.index) { 1. } else { 0.74 }
        } else if active == Some(row.index) {
            1.
        } else {
            match dist {
                -1 => 0.50,
                0 | 1 => 0.64,
                2 => 0.44,
                _ => 0.32,
            }
        };
        let mut node = row.content.absolute(0., top).opacity(alpha);
        if song.synced && (top < 0. || top + row.height > height) {
            node = node.focusable(false);
        }
        if theme.motion && s.scrub.is_none() {
            let motion = if s.lyric_view.browsing.is_some() || !song.synced {
                Curve::Spring(Spring::new(0.28, 0.)).into()
            } else {
                let blur = match dist.unsigned_abs() {
                    0 | 1 => 0.,
                    2 => 0.65,
                    _ => 1.1,
                };
                node = node
                    .blur(blur)
                    .blur_motion(Curve::tween(0.32, Easing::EASE_OUT));
                // Let the upper lines move first, then carry the following lines upward.
                let stagger = (dist + 1).clamp(0, 5) as f32 * 0.036;
                Curve::Spring(Spring::new(0.56, 0.025)).delay(stagger)
            };
            node = node.frame_motion(motion);
        }
        stage = stage.child(node);
        top += row.height;
    }
    stage
}

pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let snap = AudioIslandSnapshot::from_player(s);
    let song = s
        .lyrics
        .current
        .as_ref()
        .filter(|l| !s.lyric_view.hidden && !l.lines.is_empty());
    let top = if s.controls.visible() {
        54.
    } else {
        (h * 0.068).min(56.)
    };
    // The resting capsule stays permanently mounted during audio playback, so the stage
    // always clears either the expanded dock or the permanent bottom capsule.
    let bottom = if s.controls.visible() && s.island.expanded {
        dock_top(w, h) - FILE_RISE - 6.
    } else {
        transport::mini_top(w, h) - 10.
    };
    let height = (bottom - top).max(82.);
    let width = (w * 0.855).min(1440.);
    let x = (w - width) * 0.5;
    let stacked = w < 670. || height < 202.;
    let page = el()
        .key("music-page")
        .size(w, h)
        .absolute(0., 0.)
        .child(snap.light.stage(w, h, theme));
    let mut stage = el().key("music-stage").size(width, height).absolute(x, top);
    if stacked && (song.is_some() || height < 215.) {
        if let Some(song) = song {
            let d = (height * 0.19).clamp(40., 68.);
            let (art, art_w) = album(s, &snap, d, theme);
            let header = el()
                .key("music-compact")
                .size(width, d)
                .child(art.absolute((width - art_w) * 0.5, 0.));
            let y = d + 6.;
            stage = stage
                .child(lyrics(s, song, width, height - y, true, theme).absolute(0., y))
                .child(header);
        } else {
            let d = (height - 14.).min(width * 0.68).clamp(52., 180.);
            let (art, art_w) = album(s, &snap, d, theme);
            stage = stage.child(
                el().key("music-compact")
                    .size(width, d)
                    .absolute(0., (height - d) * 0.5)
                    .child(art.absolute((width - art_w) * 0.5, 0.)),
            );
        }
    } else {
        let split = song.is_some();
        let left = if split { width * 0.426 } else { width };
        let d = (height - 24.).min(left * 0.785).min(480.);
        let (art, art_w) = album(s, &snap, d, theme);
        let art_x = (left - art_w) * 0.5;
        let art_y = (height - d) * 0.5;
        stage = stage.child(art.absolute(art_x, art_y));
        if let Some(song) = song {
            let lyric_x = width * 0.488;
            stage =
                stage.child(lyrics(s, song, width - lyric_x, height, false, theme).absolute(lyric_x, 0.));
        }
    }
    if theme.motion {
        stage = stage
            .frame_motion(Curve::Spring(Spring::new(0.46, 0.05)))
            .transition(Transition::opacity().combined(Transition::offset(0., 9.)))
            .transition_motion(Curve::tween(0.32, Easing::ENTER), Curve::linear(0.12));
    }
    page.child(stage)
}

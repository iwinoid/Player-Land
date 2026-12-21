use super::*;
use rune::{Drag, Phase};

pub(super) const COMPACT: f32 = 604.;

pub(super) fn width(w: f32) -> f32 {
    (w - 24.).min((w * 0.79).clamp(640., 980.))
}

fn height(width: f32) -> f32 {
    if width < COMPACT { 82. } else { 90. }
}

pub(super) fn dock_top(w: f32, h: f32) -> f32 {
    h - height(width(w)) - (h * 0.045).clamp(12., 36.)
}

// Keep a 30-point target even when the rail looks like a fine line.
fn rail(key: &'static str, width: f32, value: f64, volume: bool) -> El {
    let knob = if volume { 9. } else { 12. };
    let color = if volume { white() } else { tint() };
    let x = (width - knob) * value.clamp(0., 1.) as f32;
    let line = |length, color| {
        el().size(length, 3.)
            .absolute(0., 13.5)
            .radius(1.5)
            .fill(color)
    };

    el().key(key)
        .role("slider")
        .label(if volume { "音量" } else { "播放进度" })
        .size(width, 30.)
        .cursor(Cursor::Pointer)
        .hover_group()
        .child(line(width, white().alpha(0.29)).group_fill(white().alpha(0.44)))
        .child(line(x + knob / 2., color).key("played"))
        .child(
            el().size(knob, knob)
                .absolute(x, 15. - knob / 2.)
                .radius(knob / 2.)
                .fill(color)
                .group_scale(1.22)
                .group_opacity(if volume { 1. } else { 0. }, 1.)
                .shadow(1., 4., Color::BLACK.alpha(0.25)),
        )
}

fn timeline(s: &Player, w: f32, compact: bool) -> El {
    let cur = s.scrub.unwrap_or(s.media.time);
    let dur = s.media.duration;
    let clock_w = if dur >= 3600. { 64. } else { 44. };
    let inset = if compact { 10. } else { 22. };
    let track = w - 2. * inset - if compact { 2. * (clock_w + 6.) } else { 0. };
    let x_to_time = move |x: f32| ((x - 6.) / (track - 12.)).clamp(0., 1.) as f64 * dur;
    let mut bar = rail("seek", track, if dur > 0. { cur / dur } else { 0. }, false)
        .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
            if dur <= 0. {
                return;
            }
            s.reveal(tx);
            let p = x_to_time(d.x);
            match d.phase {
                Phase::Down => {
                    d.data = s.media.time as f32;
                    s.scrub = Some(p);
                    s.seek(p, false)
                }
                Phase::Move => {
                    s.scrub = Some(p);
                    s.seek(p, false);
                    tx.instant()
                }
                Phase::Up => {
                    s.scrub = None;
                    s.seek(if d.cancelled() { d.data as f64 } else { p }, true)
                }
            }
        })
        .on_pointer_move_local(move |s: &mut Player, p, _| s.seek_hover = Some(x_to_time(p.x)))
        .on_hover_change(|s: &mut Player, over, _| {
            if !over {
                s.seek_hover = None
            }
        });
    if dur > 0. {
        for c in s.media.chapters.iter().skip(1).take(120) {
            let x = 6. + (track - 12.) * (c.start / dur).clamp(0., 1.) as f32;
            if (c.start - cur).abs() / dur * track as f64 > 7. {
                bar = bar.child(el().size(2., 4.).absolute(x - 1., 13.).fill(ink()));
            }
        }
        if let Some(v) = s.scrub.or(s.seek_hover) {
            let x = 6. + (v / dur) as f32 * (track - 12.);
            let chapter = s
                .media
                .chapters
                .iter()
                .rev()
                .find(|c| v >= c.start)
                .map(|c| &c.name);
            let title = match chapter {
                Some(name) => format!("{}   ·   {}", clock(v), name),
                None => clock(v),
            };
            let bubble = if chapter.is_some() { 156. } else { 68. };
            bar = bar.child(floating(
                el().key("preview")
                    .absolute((x - bubble / 2.).clamp(0., track - bubble), -39.)
                    .size(bubble, 31.)
                    .center()
                    .fill(ink().alpha(0.95))
                    .radius(9.)
                    .border(1., white().alpha(0.14))
                    .shadow(3., 12., Color::BLACK.alpha(0.2))
                    .child(label(title, 12., 550.).max_w(bubble - 12.).truncate_fade()),
                4.,
            ));
        }
    }
    if !compact {
        return bar.absolute(inset, 3.);
    }
    let timestamp = |t| {
        el().size(clock_w, 28.)
            .center()
            .child(label(clock(t), 12., 500.))
    };
    row()
        .absolute(inset, 3.)
        .size(w - 2. * inset, 30.)
        .gap(6.)
        .center_y()
        .child(timestamp(cur))
        .child(bar)
        .child(timestamp(dur))
}

fn volume_slider(width: f32, s: &Player) -> El {
    let volume = if s.media.muted {
        0.
    } else {
        s.media.volume / 100.
    };
    rail("volume", width, volume, true).on_drag(move |s: &mut Player, d: &mut Drag, tx| {
        s.adjusting_volume = !matches!(d.phase, Phase::Up);
        s.reveal(tx);
        s.change_volume(((d.x - 4.5) / (width - 9.)) as f64 * 100., tx)
    })
}

pub(super) fn dock(s: &Player, width: f32, x: f32, y: f32, full: bool) -> El {
    let compact = width < COMPACT;
    let cell = if compact { 34. } else { 40. };
    let pad = if compact { 8. } else { 14. };
    let main = if compact { 40. } else { 46. };
    let mid = if compact { 53. } else { 56. };
    let gap = if compact { 2. } else { 15. };
    let active = |kind| {
        if s.panel == Some(kind) {
            tint().alpha(0.16)
        } else {
            Color::TRANSPARENT
        }
    };
    let chapters = button(
        "chapters",
        "章节",
        icon(&LIST, 21.).color(white()),
        |s, _| s.show(Panel::Chapters),
    )
    .w(cell)
    .fill(active(Panel::Chapters));
    let mute = button(
        "mute",
        if s.media.muted {
            "取消静音  M"
        } else {
            "静音  M"
        },
        icon(
            if s.media.muted || s.media.volume == 0. {
                &MUTE
            } else {
                &VOL
            },
            21.,
        )
        .color(white()),
        |s, _| s.send(Command::Mute(!s.media.muted)),
    )
    .w(cell);
    let mut left = row().absolute(pad, mid - 20.).h(40.).center_y();
    let speed_w = if compact { 46. } else { 56. };
    let right_w = if compact {
        cell * 2. + speed_w
    } else {
        cell * 3. + speed_w + 12.
    };
    let mut right = row()
        .absolute(width - pad - right_w, mid - 20.)
        .gap(if compact { 0. } else { 4. })
        .h(40.)
        .center_y();
    if compact {
        left = left.child(chapters).child(mute);
    } else {
        // Long movies need wider clocks. Give the slider only the space left
        // before the fixed, centred transport controls.
        let clock_w = if s.media.duration >= 3600. { 66. } else { 44. };
        let available = (width - main) / 2. - gap - cell - pad - cell - 2. * clock_w - 48.;
        left = left.child(mute);
        if available >= 40. {
            left = left.child(volume_slider(available.min(82.), s));
        }
        left = left.child(
            row()
                .ml(14.)
                .gap(6.)
                .center_y()
                .child(el().w(clock_w).center().child(label(
                    clock(s.scrub.unwrap_or(s.media.time)),
                    13.,
                    550.,
                )))
                .child(label("/", 13., 400.).color(white().alpha(0.38)))
                .child(label(clock(s.media.duration), 13., 450.).color(white().alpha(0.7))),
        );
        right = right.child(chapters);
    }
    let center = row()
        .absolute((width - main) / 2. - cell - gap, mid - main / 2.)
        .center_y()
        .gap(gap)
        .child(
            button(
                "back",
                "后退 10 秒",
                icon(&BACK, 23.).color(white()),
                |s, tx| s.jump(-10., tx),
            )
            .w(cell)
            .hover_scale(1.06),
        )
        .child(
            button(
                "play",
                if s.media.playing() {
                    "暂停  空格"
                } else {
                    "播放  空格"
                },
                icon(if s.media.playing() { &PAUSE } else { &PLAY }, 22.)
                    .key(if s.media.playing() {
                        "pause-icon"
                    } else {
                        "play-icon"
                    })
                    .color(ink())
                    .transition(Transition::scale(0.84).allow_small_scale())
                    .transition_motion(Curve::tween(0.15, Easing::ENTER), Curve::linear(0.09)),
                Player::toggle,
            )
            .size(main, main)
            .radius(main / 2.)
            .fill(tint())
            .shadow(3., 12., tint().alpha(0.17))
            .hover_scale(1.075)
            .press_scale(0.92)
            .hover_fill(Color::srgb(0x9bf6e5))
            .press_fill(Color::srgb(0x45d7be)),
        )
        .child(
            button(
                "next",
                "前进 10 秒",
                icon(&NEXT, 23.).color(white()),
                |s, tx| s.jump(10., tx),
            )
            .w(cell)
            .hover_scale(1.06),
        );
    right = right
        .child(
            button(
                "speed",
                "播放速度",
                label(speed(s.media.speed), if compact { 13. } else { 14. }, 550.),
                |s, _| s.show(Panel::Speed),
            )
            .w(speed_w)
            .fill(active(Panel::Speed)),
        )
        .child(
            button(
                "subs",
                "字幕与音轨  S",
                icon(&SUB, 22.).color(white()),
                |s, _| s.show(Panel::Tracks),
            )
            .w(cell)
            .fill(active(Panel::Tracks)),
        )
        .child(
            button(
                "full",
                if full { "退出全屏  F" } else { "全屏  F" },
                icon(if full { &EXIT } else { &FULL }, 22.).color(white()),
                |_, tx| tx.toggle_full_screen(),
            )
            .w(cell)
            .hover_scale(1.06),
        );

    let surface = el()
        .key("dock")
        .size(width, height(width))
        .absolute(x, y)
        .radius(if compact { 18. } else { 22. })
        .continuous_corners()
        .shadow(9., 29., Color::BLACK.alpha(0.36))
        .backdrop_blur(18.)
        .gradient(
            Color::srgb(0x172129).alpha(0.68),
            Color::srgb(0x070e14).alpha(0.82),
        )
        .border(1., white().alpha(0.16))
        .on_background_press(|s: &mut Player, tx: &mut Tx| {
            s.panel = None;
            s.reveal(tx);
        })
        .child(timeline(s, width, compact))
        .child(left)
        .child(center)
        .child(right);
    // The subtitle move is visible on the next video frame. Give it a head
    // start before an opaque control surface can cover the bottom line.
    let dock = floating(surface, 14.);
    if s.media.sid.is_some() {
        dock.enter_delay(0.045).transition_opacity_motion(
            Curve::ease_in_out(0.19),
            Curve::ease_in_out(crate::FADE_OUT),
        )
    } else {
        dock
    }
}

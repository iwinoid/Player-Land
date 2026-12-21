use super::*;
use rune::{Drag, Phase, Spring, canvas};

const PIP_MINI_H: f32 = 32.;
const PIP_ACTIVE_H: f32 = 34.;
const PIP_BOTTOM_MARGIN: f32 = 12.;

/// Pure water-drop Split Dynamic Island overlay for Picture-in-Picture.
///
/// The Island NEVER grows vertically into a tall multi-row dock:
/// - Hidden when idle (100% pure frameless floating video).
/// - Collapsed (`32pt`): single centered mini island with perimeter progress ring,
///   play/pause status icon, filename, and elapsed time.
/// - Expanded (`34pt`): the center island morphs in-place into `[Prev, Play/Pause, Next]`
///   (keeping its perimeter progress ring!), while left (`[Mute, Order]`) and right
///   (`[Return, Close]`) satellite capsules spring outward from behind its edges like
///   splitting droplets, paired with an ultra-slim bottom-edge scrub line (`2.5pt` at rest).
/// - Live telemetry (volume liquid bar, jump, speed, track, rotate, A-B, or active scrub)
///   morphs the center island directly in place while satellite capsules tuck back in —
///   zero stacked double-islands and ~72% less video obstruction.
pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let controls_visible = s.controls.visible();
    if !controls_visible {
        return el().key("pip-overlay").size(0., 0.);
    }

    let expanded = s.island.expanded;
    let scrubbing = s.scrub.is_some();
    let show_live = pip_live_feedback(s, expanded);
    let split_active = expanded && !show_live && !scrubbing;

    let max_center_w = (w - 24.).clamp(112., 284.);
    let (sw, sh, dx, dy, stretching, elastic_snap, is_live_rim, body) = if scrubbing {
        scrub_island(s, max_center_w, theme)
    } else if show_live {
        if let Some(live) = live_island(s, max_center_w, theme) {
            live
        } else {
            mini_island(s, max_center_w, theme)
        }
    } else if split_active {
        active_center_island(s, w, theme)
    } else {
        mini_island(s, max_center_w, theme)
    };

    let island_spring = if stretching {
        Spring::new(0.14, 0.0)
    } else if elastic_snap {
        Spring::new(0.40, 0.30)
    } else if show_live || scrubbing {
        Spring::new(0.32, 0.16)
    } else if split_active {
        Spring::new(0.38, 0.20)
    } else {
        Spring::new(0.36, 0.18)
    };

    let center_x = (w - sw) * 0.5 + dx;
    let center_y = (h - PIP_BOTTOM_MARGIN - sh + dy).max(8.);

    let mut surface = transport::glass(theme)
        .key("pip-island-surface")
        .size(sw, sh)
        .absolute(center_x, center_y)
        .radius(sh * 0.5)
        .frame_motion(Curve::Spring(island_spring))
        .on_background_press(|s: &mut Player, tx: &mut Tx| {
            s.reveal(tx);
            s.expand(tx);
        });
    if is_live_rim {
        surface = surface.border(
            1.25,
            theme.accent.alpha(if stretching { 0.72 } else { 0.56 }),
        );
    }

    let placed_body = body
        .absolute(center_x, center_y)
        .frame_motion(Curve::Spring(island_spring));

    let mut layer = el()
        .key("pip-overlay")
        .absolute(0., 0.)
        .size(w, h);

    // Show the bottom-edge scrub line ONLY in active/scrubbing mode; in collapsed mini mode,
    // the perimeter progress ring around the mini island is the sole progress indicator.
    if expanded || scrubbing {
        layer = layer.child(bottom_edge_scrubber(s, w, h, theme));
    }

    // Left & right satellite pills spring out from behind the center island when expanded.
    if split_active {
        let gap = if w < 290. { 6. } else { 8. };
        let show_order = w >= 288.;
        let left_sat = left_satellite(s, show_order, theme);
        let left_w = if show_order { 62. } else { PIP_ACTIVE_H };
        let left_x = (center_x - gap - left_w).max(8.);
        let right_sat = right_satellite(s, theme);
        let right_w = 62.;
        let right_x = (center_x + sw + gap).min(w - right_w - 8.);
        let sat_y = (h - PIP_BOTTOM_MARGIN - PIP_ACTIVE_H).max(8.);

        layer = layer
            .child(split_motion(left_sat.absolute(left_x, sat_y), 16., theme))
            .child(split_motion(right_sat.absolute(right_x, sat_y), -16., theme));
    }

    let center_group = el()
        .key("pip-island")
        .absolute(0., 0.)
        .size(w, h)
        .child(surface)
        .child(placed_body)
        .transition(
            Transition::scale(0.92)
                .combined(Transition::offset(0., 8.))
                .combined(Transition::opacity()),
        )
        .transition_motion(
            Curve::Spring(Spring::new(0.36, 0.18)),
            Curve::tween_proportional(crate::FADE_OUT, Easing::EASE_IN_OUT),
        );

    layer.child(center_group)
}

fn pip_live_feedback(s: &Player, expanded: bool) -> bool {
    let Some((feedback, _)) = &s.toast else {
        return false;
    };
    if matches!(feedback, Feedback::Message(_)) {
        return false;
    }
    if expanded && matches!(feedback, Feedback::Playing | Feedback::Paused | Feedback::Order(_)) {
        return false;
    }
    true
}

fn split_motion(el: El, from_dx: f32, theme: Theme) -> El {
    if theme.motion {
        el.transition(
            Transition::offset(from_dx, 0.)
                .combined(Transition::scale(0.68))
                .combined(Transition::opacity()),
        )
        .transition_motion(
            Curve::Spring(Spring::new(0.36, 0.22)),
            Curve::tween(0.16, Easing::EASE_IN_OUT),
        )
    } else {
        el.transition(Transition::none()).mount_whole()
    }
}

fn live_island(
    s: &Player,
    max_w: f32,
    theme: Theme,
) -> Option<(f32, f32, f32, f32, bool, bool, bool, El)> {
    let act = transport::live_activity(s, theme, max_w, None, true)?;
    let mut pill = el()
        .key("pip-live-island")
        .size(act.width, act.height)
        .radius(act.height * 0.5)
        .clip_rounded(act.height * 0.5)
        .child(act.content);
    pill = if theme.motion {
        pill.transition(Transition::scale(0.92).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.28, 0.18)), Curve::linear(0.05))
    } else {
        pill.transition(Transition::none()).mount_whole()
    };
    Some((
        act.width,
        act.height,
        act.dx,
        act.dy,
        act.stretching,
        act.elastic_snap,
        true,
        pill,
    ))
}

fn scrub_island(
    s: &Player,
    max_w: f32,
    theme: Theme,
) -> (f32, f32, f32, f32, bool, bool, bool, El) {
    let ct = theme.compact_scale();
    let cur = s.scrub.map_or(s.media.time, |sc| sc.time);
    let cur_str = clock(cur);
    let dur_str = clock(s.media.duration);
    let cur_style = ct.ty_sub_num();
    let dur_style = ct.ty_sub_num_regular();
    let text_w = rune::text::advance(&cur_str, cur_style).ceil()
        + rune::text::advance(" / ", dur_style).ceil()
        + rune::text::advance(&dur_str, dur_style).ceil();
    let width = (text_w + 28.).clamp(108., max_w);
    let inner = row()
        .key("pip-scrub-readout")
        .size(width, PIP_MINI_H)
        .center()
        .child(styled_text(cur_str, cur_style).color(white()))
        .child(styled_text(" / ", dur_style).color(white().alpha(0.45)))
        .child(styled_text(dur_str, dur_style).color(white().alpha(0.76)));
    let body = el()
        .key("pip-scrub-pill")
        .size(width, PIP_MINI_H)
        .radius(PIP_MINI_H * 0.5)
        .clip_rounded(PIP_MINI_H * 0.5)
        .child(inner);
    (width, PIP_MINI_H, 0., 0., false, false, true, body)
}

fn mini_island(
    s: &Player,
    limit: f32,
    theme: Theme,
) -> (f32, f32, f32, f32, bool, bool, bool, El) {
    let ct = theme.compact_scale();
    let accent = theme.accent;
    const PAD: f32 = 12.;
    const STATUS_W: f32 = 11.;
    const STATUS_GAP: f32 = 6.;
    const GAP: f32 = 18.;
    let name = s.name();
    let elapsed = clock(s.media.time);
    let title_style = ct.ty_sub_strong();
    let stamp_style = ct.ty_caption_num();
    let time_w = rune::text::advance(&elapsed, stamp_style).ceil() + 2.;
    let reserved = 2. * PAD + STATUS_W + STATUS_GAP + GAP + time_w;
    let width = (rune::text::advance(&name, title_style).ceil() + reserved + 1.)
        .clamp(124., limit);
    let playing = s.media.playing();
    let status_color = if playing { accent } else { white().alpha(0.76) };
    let status_icon = el()
        .key("pip-mini-status")
        .size(STATUS_W, STATUS_W)
        .center()
        .child(motion_icons::playback_icon(
            !playing,
            status_color,
            STATUS_W,
            theme,
        ));
    let labels = row()
        .key("pip-mini-labels")
        .absolute(PAD, 0.)
        .size(width - 2. * PAD, PIP_MINI_H)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(STATUS_GAP)
                .center_y()
                .child(status_icon)
                .child(
                    text(name)
                        .key("pip-mini-name")
                        .font(title_style)
                        .color(white())
                        .max_w((width - reserved).max(24.))
                        .truncate_middle(),
                ),
        )
        .child(
            text(elapsed)
                .key("pip-mini-time")
                .font(stamp_style)
                .color(white().alpha(0.86)),
        );
    let labels = if theme.motion {
        labels
            .transition(Transition::opacity())
            .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.045))
            .enter_delay(0.05)
    } else {
        labels.transition(Transition::none()).mount_whole()
    };

    let mut pill = el()
        .key("pip-mini")
        .size(width, PIP_MINI_H)
        .radius(PIP_MINI_H * 0.5)
        .clip_rounded(PIP_MINI_H * 0.5);
    if s.media.duration > 0. {
        let progress = if s.media.phase == ktp_core::Phase::Ended {
            1.
        } else {
            (s.media.time / s.media.duration).clamp(0., 1.) as f32
        };
        let mut ring = canvas(transport::outline_for(width, PIP_MINI_H, accent).drawn(progress))
            .key("pip-mini-progress")
            .absolute(0., 0.)
            .size(width, PIP_MINI_H);
        ring = if theme.motion {
            ring.transition(Transition::opacity())
                .transition_motion(Curve::linear(0.09), Curve::linear(0.04))
                .enter_delay(0.14)
        } else {
            ring.transition(Transition::none())
        };
        pill = pill.child(ring);
    }
    (
        width,
        PIP_MINI_H,
        0.,
        0.,
        false,
        false,
        false,
        pill.child(labels),
    )
}

fn active_center_island(
    s: &Player,
    w: f32,
    theme: Theme,
) -> (f32, f32, f32, f32, bool, bool, bool, El) {
    let accent = theme.accent;
    let tight = w < 290.;
    let side_btn = if tight { 24. } else { 26. };
    let play_size = if tight { 26. } else { 28. };
    let gap = if tight { 3. } else { 4. };
    let pad = if tight { 6. } else { 8. };
    let width = pad * 2. + side_btn * 2. + play_size + gap * 2.;

    let can_prev = s.queue.can_prev(s.settings.play_order) || s.media.time > 3.;
    let can_next = s.queue.can_next(s.settings.play_order);
    let (play_label, play_glyph) = match s.media.phase {
        ktp_core::Phase::Ended => (
            "重新播放  空格",
            icon(&REPLAY, 15.).key("pip-replay-icon").color(ink()),
        ),
        ktp_core::Phase::Playing => (
            "暂停  空格",
            motion_icons::playback_icon(true, ink(), 15., theme),
        ),
        _ => (
            "播放  空格",
            motion_icons::playback_icon(false, ink(), 15., theme),
        ),
    };

    let controls = row()
        .key("pip-controls")
        .size(width, PIP_ACTIVE_H)
        .px(pad)
        .center_y()
        .gap(gap)
        .child(
            button(
                "pip-prev",
                "上一个视频  PageUp",
                motion_icons::track_icon(
                    false,
                    s.island.track_impulse,
                    white().alpha(if can_prev { 0.92 } else { 0.34 }),
                    15.,
                    theme,
                ),
                Player::prev_video,
            )
            .size(side_btn, side_btn)
            .radius(side_btn * 0.5)
            .hover(white().alpha(0.14)),
        )
        .child(
            button("pip-play", play_label, play_glyph, Player::toggle)
                .size(play_size, play_size)
                .radius(play_size * 0.5)
                .fill(accent)
                .press_scale(0.92)
                .hover_fill(accent.mix(white(), 0.22))
                .press_fill(accent.mix(ink(), 0.16)),
        )
        .child(
            button(
                "pip-next",
                "下一个视频  PageDown",
                motion_icons::track_icon(
                    true,
                    s.island.track_impulse,
                    white().alpha(if can_next { 0.92 } else { 0.34 }),
                    15.,
                    theme,
                ),
                Player::next_video,
            )
            .size(side_btn, side_btn)
            .radius(side_btn * 0.5)
            .hover(white().alpha(0.14)),
        );

    let controls = if theme.motion {
        controls
            .transition(Transition::opacity())
            .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.05))
            .enter_delay(0.05)
    } else {
        controls.transition(Transition::none()).mount_whole()
    };

    let pill = el()
        .key("pip-expanded")
        .size(width, PIP_ACTIVE_H)
        .radius(PIP_ACTIVE_H * 0.5)
        .clip_rounded(PIP_ACTIVE_H * 0.5)
        .child(controls);

    (width, PIP_ACTIVE_H, 0., 0., false, false, false, pill)
}

fn left_satellite(s: &Player, show_order: bool, theme: Theme) -> El {
    let accent = theme.accent;
    let width = if show_order { 62. } else { PIP_ACTIVE_H };
    let btn = 26.;
    let pad = (PIP_ACTIVE_H - btn) * 0.5;
    let gap = 2.;

    let mut group = el()
        .key("pip-left")
        .size(width, PIP_ACTIVE_H)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::PipLeft, tx);
            }
        });

    if let Some(idx) = s.hover.index(HoverGroup::PipLeft) {
        let idx = idx.min(usize::from(show_order));
        group = group.child(sliding_plate(
            "pip-left-hover",
            [pad + idx as f32 * (btn + gap), pad, btn, btn],
            btn * 0.5,
            white().alpha(0.14),
            theme,
        ));
    }

    let mut items = row()
        .key("pip-left-row")
        .absolute(pad, pad)
        .size(width - pad * 2., btn)
        .gap(gap)
        .center_y()
        .child(
            button(
                "pip-mute",
                "静音  M（滚轮调音量）",
                motion_icons::volume_icon(
                    s.media.volume,
                    s.media.muted,
                    s.island.volume_stretch,
                    accent,
                    15.5,
                    theme,
                ),
                Player::toggle_mute,
            )
            .size(btn, btn)
            .radius(btn * 0.5)
            .hover(Color::TRANSPARENT)
            .on_hover_change(|s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::PipLeft, 0, tx);
                }
            }),
        );
    if show_order {
        items = items.child(
            button(
                "pip-order",
                &format!("{}  L", s.settings.play_order.label()),
                motion_icons::order_icon(
                    s.settings.play_order,
                    s.island.order_pulse,
                    accent,
                    15.5,
                    theme,
                ),
                Player::cycle_play_order,
            )
            .size(btn, btn)
            .radius(btn * 0.5)
            .hover(Color::TRANSPARENT)
            .on_hover_change(|s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::PipLeft, 1, tx);
                }
            }),
        );
    }

    transport::glass(theme)
        .key("pip-sat-left")
        .size(width, PIP_ACTIVE_H)
        .radius(PIP_ACTIVE_H * 0.5)
        .child(group.child(items))
}

fn right_satellite(s: &Player, theme: Theme) -> El {
    let width = 62.;
    let btn = 26.;
    let pad = (PIP_ACTIVE_H - btn) * 0.5;
    let gap = 2.;

    let mut group = el()
        .key("pip-right")
        .size(width, PIP_ACTIVE_H)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::PipRight, tx);
            }
        });

    if let Some(idx) = s.hover.index(HoverGroup::PipRight) {
        let idx = idx.min(1);
        let fill = if idx == 1 {
            Color::srgb(0xc42b32).alpha(0.86)
        } else {
            white().alpha(0.14)
        };
        group = group.child(sliding_plate(
            "pip-right-hover",
            [pad + idx as f32 * (btn + gap), pad, btn, btn],
            btn * 0.5,
            fill,
            theme,
        ));
    }

    let items = row()
        .key("pip-right-row")
        .absolute(pad, pad)
        .size(width - pad * 2., btn)
        .gap(gap)
        .center_y()
        .child(
            button(
                "pip-exit",
                "返回主窗口  P",
                icon(&PIP_EXIT, 15.).color(white().alpha(0.92)),
                Player::exit_pip,
            )
            .size(btn, btn)
            .radius(btn * 0.5)
            .hover(Color::TRANSPARENT)
            .on_hover_change(|s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::PipRight, 0, tx);
                }
            }),
        )
        .child(
            button(
                "pip-close",
                "关闭",
                icon(&CLOSE, 12.).color(white().alpha(0.88)),
                |_, tx| tx.close_window(),
            )
            .size(btn, btn)
            .radius(btn * 0.5)
            .hover(Color::TRANSPARENT)
            .on_hover_change(|s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::PipRight, 1, tx);
                }
            }),
        );

    transport::glass(theme)
        .key("pip-sat-right")
        .size(width, PIP_ACTIVE_H)
        .radius(PIP_ACTIVE_H * 0.5)
        .child(group.child(items))
}

/// Ultra-slim bottom-edge scrub line flush with the PiP window's bottom border.
/// Takes zero vertical space from the video while preserving full drag-to-seek precision.
fn bottom_edge_scrubber(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let accent = theme.accent;
    let cur = s.scrub.map_or(s.media.time, |sc| sc.time);
    let dur = s.media.duration;
    let hit_h = 10.;
    let bar_h = if s.scrub.is_some() { 4. } else { 2.5 };
    let ratio = if dur > 0. {
        (cur / dur).clamp(0., 1.) as f32
    } else {
        0.
    };
    let fill_w = w * ratio;
    let x_to_time = move |x: f32| (x / w.max(1.)).clamp(0., 1.) as f64 * dur;

    let mut rail = el()
        .key("pip-seek")
        .role("slider")
        .label("播放进度")
        .absolute(0., h - hit_h)
        .size(w, hit_h)
        .cursor(Cursor::Pointer)
        .hover_group()
        .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
            if dur <= 0. {
                return;
            }
            s.reveal(tx);
            let abs = x_to_time(d.x);
            match d.phase {
                Phase::Down => {
                    d.data = s.media.time as f32;
                    s.scrub = Some(crate::island::Scrub::begin(d.x, abs));
                    s.seek(abs, false);
                }
                Phase::Move => {
                    s.scrub = Some(crate::island::Scrub::begin(d.x, abs));
                    s.seek(abs, false);
                    tx.instant();
                }
                Phase::Up => {
                    let target = if d.cancelled() { d.data as f64 } else { abs };
                    s.scrub = None;
                    s.seek(target, true);
                }
            }
        })
        .child(
            el().size(w, bar_h)
                .absolute(0., hit_h - bar_h)
                .fill(white().alpha(0.18))
                .group_fill(white().alpha(0.36)),
        )
        .child(
            el().size(fill_w, bar_h)
                .absolute(0., hit_h - bar_h)
                .fill(accent.alpha(0.92)),
        );

    if dur > 0. {
        match s.ab_loop {
            crate::AbLoop::Off => {}
            crate::AbLoop::PointA(a) => {
                let ax = (w * (a / dur).clamp(0., 1.) as f32 - 1.5).clamp(0., w - 3.);
                rail = rail.child(
                    el().size(3., 7.)
                        .absolute(ax, hit_h - 7.)
                        .radius(1.5)
                        .fill(accent.mix(white(), 0.35)),
                );
            }
            crate::AbLoop::Range { a, b } => {
                let ax = (w * (a / dur).clamp(0., 1.) as f32).clamp(0., w);
                let bx = (w * (b / dur).clamp(0., 1.) as f32).clamp(ax, w);
                rail = rail
                    .child(
                        el().size((bx - ax).max(2.), bar_h)
                            .absolute(ax, hit_h - bar_h)
                            .fill(accent.mix(white(), 0.45)),
                    )
                    .child(
                        el().size(3., 7.)
                            .absolute((ax - 1.5).max(0.), hit_h - 7.)
                            .radius(1.5)
                            .fill(accent.mix(white(), 0.35)),
                    )
                    .child(
                        el().size(3., 7.)
                            .absolute((bx - 1.5).clamp(0., w - 3.), hit_h - 7.)
                            .radius(1.5)
                            .fill(accent.mix(white(), 0.35)),
                    );
            }
        }
    }

    rail = rail.child(
        el().size(8., 8.)
            .absolute((fill_w - 4.).clamp(0., (w - 8.).max(0.)), hit_h - 8.)
            .radius(4.)
            .fill(accent)
            .group_opacity(if s.scrub.is_some() { 1. } else { 0. }, 1.),
    );

    rail.transition(Transition::opacity()).transition_motion(
        Curve::tween(0.18, Easing::ENTER),
        Curve::ease_in_out(crate::FADE_OUT),
    )
}

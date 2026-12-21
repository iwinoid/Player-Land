use super::*;
use rune::{AnimExt, Drag, LineCap, Phase, Shape, Spring, canvas};

fn delay(theme: Theme, seconds: f32) -> f32 {
    if theme.motion { seconds } else { 0. }
}

pub(super) const COMPACT: f32 = 604.;
pub(super) const WIDE_FULL: f32 = 760.;

pub(crate) fn width(w: f32) -> f32 {
    (w - 24.).min((w * 0.79).clamp(640., 980.))
}

fn height(width: f32) -> f32 {
    if width < COMPACT { 82. } else { 90. }
}

pub(crate) fn dock_top(w: f32, h: f32) -> f32 {
    h - height(width(w)) - (h * 0.045).clamp(12., 36.)
}

pub(crate) fn mini_top(w: f32, h: f32) -> f32 {
    dock_top(w, h) + controls_mid(width(w)) - PILL_HEIGHT / 2.
}

// Keep a 30-point target even when the rail looks like a fine line.
fn rail(key: &'static str, width: f32, value: f64, accent: Color, thick: bool) -> El {
    const KNOB: f32 = 12.;
    let bar_h = if thick { 4. } else { 3. };
    let bar_y = 15. - bar_h * 0.5;
    let x = (width - KNOB) * value.clamp(0., 1.) as f32;
    let line = |length, color| {
        el().size(length, bar_h)
            .absolute(0., bar_y)
            .radius(bar_h * 0.5)
            .fill(color)
    };

    el().key(key)
        .role("slider")
        .label("播放进度")
        .size(width, 30.)
        .cursor(Cursor::Pointer)
        .hover_group()
        .child(line(width, white().alpha(0.26)).group_fill(white().alpha(0.42)))
        .child(line(x + KNOB / 2., accent).key("played"))
        .child(
            el().size(KNOB, KNOB)
                .absolute(x, 15. - KNOB / 2.)
                .radius(KNOB / 2.)
                .fill(if thick { white() } else { accent })
                .group_opacity(0., 1.)
                .shadow(1., 5., Color::BLACK.alpha(0.28)),
        )
}

fn timeline(s: &Player, w: f32, compact: bool, theme: Theme) -> El {
    let accent = theme.accent;
    let audio = s.is_audio_media();
    let flanked = compact || audio;
    let ct = theme.compact_scale();
    let cur = s.scrub.map_or(s.media.time, |sc| sc.time);
    let dur = s.media.duration;
    let time_style = ct.ty_sub_num();
    let dur_style = if audio && !compact {
        ct.ty_sub_num_regular()
    } else {
        time_style
    };
    let clock_w =
        rune::text::advance(if dur >= 3600. { "0:00:00" } else { "00:00" }, time_style).ceil() + 4.;
    let inset = if compact {
        10.
    } else if audio {
        20.
    } else {
        22.
    };
    let gap = if compact { 6. } else { 10. };
    let track = w - 2. * inset - if flanked { 2. * (clock_w + gap) } else { 0. };
    let span = (track - 12.).max(1.);
    let x_to_time = move |x: f32| ((x - 6.) / span).clamp(0., 1.) as f64 * dur;
    let mut bar = rail(
        "seek",
        track,
        if dur > 0. { cur / dur } else { 0. },
        accent,
        audio,
    )
    .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
        if dur <= 0. {
            return;
        }
        s.reveal(tx);
        let abs = x_to_time(d.x);
        match d.phase {
            Phase::Down => {
                s.panel = None;
                d.data = s.media.time as f32;
                s.scrub = Some(crate::island::Scrub::begin(d.x, abs));
                s.seek(abs, false)
            }
            Phase::Move => {
                let lift = (-d.dy).max(0.);
                let p = if let Some(sc) = &mut s.scrub {
                    sc.drag(d.x, lift, span, dur, abs)
                } else {
                    s.scrub = Some(crate::island::Scrub::begin(d.x, abs));
                    abs
                };
                s.seek(p, false);
                tx.instant()
            }
            Phase::Up => {
                let target = if d.cancelled() {
                    d.data as f64
                } else if let Some(mut sc) = s.scrub {
                    sc.drag(d.x, (-d.dy).max(0.), span, dur, abs)
                } else {
                    abs
                };
                s.scrub = None;
                s.seek(target, true)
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
        match s.ab_loop {
            crate::AbLoop::PointA(a) => {
                let ax = 6. + (track - 12.) * (a / dur).clamp(0., 1.) as f32;
                bar = bar.child(
                    el().key("ab-marker-a")
                        .size(3., 9.)
                        .absolute(ax - 1.5, 10.5)
                        .radius(1.5)
                        .fill(accent),
                );
            }
            crate::AbLoop::Range { a, b } => {
                let ax = 6. + (track - 12.) * (a / dur).clamp(0., 1.) as f32;
                let bx = 6. + (track - 12.) * (b / dur).clamp(0., 1.) as f32;
                bar = bar
                    .child(
                        el().key("ab-span")
                            .size((bx - ax).max(2.), 5.)
                            .absolute(ax, 12.5)
                            .radius(2.5)
                            .fill(accent.mix(white(), 0.35).alpha(0.85)),
                    )
                    .child(
                        el().key("ab-marker-a")
                            .size(3., 9.)
                            .absolute(ax - 1.5, 10.5)
                            .radius(1.5)
                            .fill(white()),
                    )
                    .child(
                        el().key("ab-marker-b")
                            .size(3., 9.)
                            .absolute(bx - 1.5, 10.5)
                            .radius(1.5)
                            .fill(white()),
                    );
            }
            crate::AbLoop::Off => {}
        }
        for c in s.media.chapters.iter().skip(1).take(120) {
            let x = 6. + (track - 12.) * (c.start / dur).clamp(0., 1.) as f32;
            if (c.start - cur).abs() / dur * track as f64 > 7. {
                bar = bar.child(el().size(2., 4.).absolute(x - 1., 13.).fill(ink()));
            }
        }
        if s.panel != Some(Panel::Info)
            && !has_expanded_live_activity(s, w)
            && let Some(v) = s.scrub.map(|sc| sc.time).or(s.seek_hover)
        {
            let x = 6. + (v / dur) as f32 * (track - 12.);
            let chapter = s
                .media
                .chapters
                .iter()
                .rev()
                .find(|c| v >= c.start)
                .map(|c| &c.name);
            let fine_tag = s.scrub.and_then(|sc| sc.precision.label());
            let title = match (chapter, fine_tag) {
                (Some(name), Some(tag)) => format!("{}  ·  {}  ·  {}", clock(v), tag, name),
                (None, Some(tag)) => format!("{}  ·  {}", clock(v), tag),
                (Some(name), None) => format!("{}   ·   {}", clock(v), name),
                (None, None) => clock(v),
            };
            let style = ct.ty_sub_num();
            let bubble_h = (31. * ct.layout_scale()).round();
            let bubble = if chapter.is_some() {
                if fine_tag.is_some() { 216. } else { 156. }
            } else if fine_tag.is_some() {
                (rune::text::advance(&title, style).ceil() + 24.).max(132.)
            } else {
                (rune::text::advance(&title, style).ceil() + 20.).max(68.)
            }
            .min(track);
            let border = if fine_tag.is_some() {
                accent.alpha(0.55)
            } else {
                white().alpha(0.14)
            };
            bar = bar.child(floating(
                el().key("preview")
                    .absolute(
                        (x - bubble / 2.).clamp(0., (track - bubble).max(0.)),
                        -(bubble_h + 8.),
                    )
                    .size(bubble, bubble_h)
                    .center()
                    .fill(ink().alpha(0.95))
                    .radius(9.)
                    .border(1., border)
                    .shadow(3., 12., Color::BLACK.alpha(0.2))
                    .child(
                        styled_text(title, style)
                            .max_w((bubble - 12.).max(24.))
                            .truncate_fade(),
                    ),
                4.,
            ));
        }
    }
    if !flanked {
        return bar.absolute(inset, 3.);
    }
    let timestamp = |key: &'static str, t, style, color: Color, right: bool| {
        let slot = row().key(key).size(clock_w, 28.).center_y();
        let slot = if right { slot.justify_end() } else { slot };
        slot.child(styled_text(clock(t), style).color(color))
    };
    row()
        .key("timeline-row")
        .absolute(inset, if compact { 3. } else { 5. })
        .size(w - 2. * inset, 30.)
        .gap(gap)
        .center_y()
        .child(timestamp(
            "dock-clock-cur",
            cur,
            time_style,
            white().alpha(0.88),
            true,
        ))
        .child(bar)
        .child(timestamp(
            "dock-clock-dur",
            dur,
            dur_style,
            white().alpha(if audio && !compact { 0.56 } else { 0.80 }),
            false,
        ))
}

/// The music island and video dock use the same liquid level and end-stop rebound.
pub(super) fn volume_fill(
    key: &'static str,
    width: f32,
    height: f32,
    level: f64,
    stretch: f32,
    theme: Theme,
) -> El {
    let ratio = (level / 100.).clamp(0., 1.) as f32;
    let mag = stretch.abs();
    let fill_w = if ratio >= 0.995 { width + 24. } else { width * ratio };
    let mut liquid = el()
        .key(key)
        .size(fill_w, height)
        .absolute(0., 0.)
        .gradient(
            theme.accent.mix(white(), 0.12).alpha(0.62 + 0.12 * mag),
            theme.accent.alpha(0.46 + 0.10 * mag),
        );
    if theme.motion {
        let spring = if mag > 1e-4 {
            Spring::new(0.14, 0.0)
        } else if ratio >= 0.995 || ratio <= 0.005 {
            Spring::new(0.40, 0.30)
        } else {
            Spring::new(0.22, 0.14)
        };
        liquid = liquid.frame_motion(Curve::Spring(spring));
    }
    liquid
}

fn volume_silent(s: &Player) -> bool {
    s.media.muted || s.media.volume <= 0.5
}

fn volume_readout(s: &Player) -> String {
    if volume_silent(s) {
        "静音".into()
    } else {
        format!("{:.0}%", s.media.volume)
    }
}

fn volume_pod_budget(s: &Player, width: f32) -> (f32, f32, f32) {
    let cs = s.settings.text_scale.factor().clamp(0.92, 1.12);
    let cur_style = tnum((12. * cs * 2.).round() * 0.5, 550.).lh((17. * cs).round());
    let clock_sample = if s.media.duration >= 3600. {
        "0:00:00"
    } else {
        "00:00"
    };
    let clock_w = rune::text::advance(clock_sample, cur_style).ceil() + 2.;
    let clock_total = 2. * clock_w + 18.;
    let center_half = if width >= WIDE_FULL { 113. } else { 73. };
    let left_space = (width * 0.5 - center_half - 14.).max(0.);
    let beside_clock_w = (left_space - 10. - clock_total - 8.).max(0.);
    (clock_w, left_space, beside_clock_w)
}

pub(super) fn dock_has_volume_pod(s: &Player, dock_width: f32) -> bool {
    if dock_width < COMPACT {
        return false;
    }
    if s.is_audio_media() {
        // Audio dock flanks clocks beside the progress rail on row 1, leaving clean room for volume.
        let audio_left_space = (dock_width * 0.5 - 122. - 20.).max(0.);
        return audio_left_space >= 124.;
    }
    let (_, left_space, beside_clock_w) = volume_pod_budget(s, dock_width);
    let min_collapsed = if s.settings.volume_percent { 82. } else { 40. };
    if s.settings.volume_compact {
        beside_clock_w >= min_collapsed && left_space >= 140.
    } else {
        beside_clock_w >= 112.
    }
}

const PILL_HEIGHT: f32 = 36.;
const VOLUME_MAX_W: f32 = 168.;
const VOLUME_STRETCH_W: f32 = 16.;
const VOLUME_STRETCH_X: f32 = 6.5;
pub(crate) const FILE_RISE: f32 = PILL_HEIGHT + 8.;
pub(crate) const PILL_MAX_WIDTH: f32 = 320.;

fn pill_limit(dock_width: f32) -> f32 {
    (dock_width * 0.66).floor().min(PILL_MAX_WIDTH)
}

fn controls_mid(width: f32) -> f32 {
    if width < COMPACT { 53. } else { 56. }
}

// Lay out the hover plate from the same widths as the buttons, including the
// wider speed readout. The controls in a group stay put when volume expands.
fn tool_group(
    s: &Player,
    theme: Theme,
    group: HoverGroup,
    gap: f32,
    buttons: Vec<(El, f32)>,
) -> (El, f32) {
    let (key, hover_key) = match group {
        HoverGroup::TransportLeft => ("transport-left", "transport-left-hover"),
        HoverGroup::TransportRight => ("transport-right", "transport-right-hover"),
        _ => unreachable!(),
    };
    let mut container = el()
        .key(key)
        .on_hover_change(move |s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(group, tx);
            }
        });
    let mut strip = row().key(format!("{key}-row")).h(40.).gap(gap).center_y();
    let mut x = 0.;
    for (idx, (item, width)) in buttons.into_iter().enumerate() {
        if idx != 0 {
            x += gap;
        }
        if s.hover.index(group) == Some(idx) {
            container = container.child(sliding_plate(
                hover_key,
                [x, 0., width, 40.],
                11.,
                white().alpha(0.115),
                theme,
            ));
        }
        strip = strip.child(item.w(width).hover(Color::TRANSPARENT).on_hover_change(
            move |s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(group, idx, tx);
                }
            },
        ));
        x += width;
    }
    (container.size(x, 40.).child(strip.w(x)), x)
}

fn expanded_controls(s: &Player, width: f32, full: bool, theme: Theme) -> El {
    let accent = theme.accent;
    let audio = s.is_audio_media();
    let compact = width < COMPACT;
    let wide_full = width >= WIDE_FULL;
    let cell = if wide_full {
        36.
    } else if width < 640. && !compact {
        32.
    } else {
        34.
    };
    let speed_w = if compact {
        46.
    } else if wide_full {
        50.
    } else {
        48.
    };
    let pad = if compact {
        8.
    } else if audio {
        20.
    } else {
        14.
    };
    let main = if compact { 40. } else { 46. };
    let mid = if compact {
        controls_mid(width)
    } else if audio {
        59.
    } else {
        controls_mid(width)
    };
    let active = |kind| {
        if s.panel == Some(kind) {
            accent.alpha(0.16)
        } else {
            Color::TRANSPARENT
        }
    };
    let eq_on = s.active_eq().enabled;
    let eq_btn = button(
        "equalizer",
        &format!("{}  E", s.active_eq_target().panel_title()),
        icon(&EQUALIZER, 20.).color(if s.panel == Some(Panel::Equalizer) || eq_on {
            accent
        } else {
            white()
        }),
        |s, _| s.show(Panel::Equalizer),
    )
    .fill(active(Panel::Equalizer));
    let chapters = button(
        "chapters",
        "播放队列与章节",
        icon(&QUEUE, 21.).color(if s.panel == Some(Panel::Chapters) {
            accent
        } else {
            white()
        }),
        |s, _| s.show(Panel::Chapters),
    )
    .fill(active(Panel::Chapters));
    let order = button(
        "play-order",
        &format!("{} · 切换播放顺序  L", s.settings.play_order.label()),
        motion_icons::order_icon(
            s.settings.play_order,
            s.island.order_pulse,
            accent,
            22.,
            theme,
        ),
        Player::cycle_play_order,
    );
    let mute = button(
        "mute",
        if volume_silent(s) {
            "取消静音  M"
        } else {
            "静音  M"
        },
        motion_icons::volume_icon(
            s.media.volume,
            s.media.muted,
            s.island.volume_stretch,
            accent,
            22.,
            theme,
        ),
        Player::toggle_mute,
    )
    .w(cell);
    let mut subs = Some(if audio && s.lyrics.current.is_some() {
        let visible = !s.lyric_view.hidden;
        button(
            "toggle-lyrics",
            if visible {
                "隐藏歌词"
            } else {
                "显示歌词"
            },
            icon(&LYRICS, 21.).color(if visible { accent } else { white() }),
            music::toggle,
        )
    } else {
        button(
            "subs",
            "字幕与音轨  S",
            icon(&SUB, 21.).color(if s.media.sid.is_some() || s.panel == Some(Panel::Tracks) {
                accent
            } else {
                white()
            }),
            |s, _| s.show(Panel::Tracks),
        )
        .fill(active(Panel::Tracks))
    });
    let mut right_items = Vec::new();
    let mut left_order = None;
    let mut center_order = None;
    let mut center_mirror = None;
    let left = if compact {
        let (group, _) = tool_group(
            s,
            theme,
            HoverGroup::TransportLeft,
            0.,
            vec![(chapters, cell), (order, cell), (mute, cell)],
        );
        group.absolute(pad, mid - 20.)
    } else {
        // Collapsible dynamic volume capsule: shows ONLY the dynamic speaker icon at rest
        // by default (percentage hidden unless enabled in Settings, or revealed while actively
        // expanding/dragging/adjusting the liquid-fill bar).
        const VOL_H: f32 = 34.;
        let ct = theme.compact_scale();
        let show_pct_at_rest = s.settings.volume_percent;
        let collapsed_w: f32 = if show_pct_at_rest { 82. } else { 40. };
        let cur_style = ct.ty_sub_num();
        let dur_style = ct.ty_sub_num_regular();
        let slash_style = ct.ty_sub();
        let (clock_w, raw_left_space, beside_clock_w) = volume_pod_budget(s, width);
        let left_space = if audio {
            (width * 0.5 - 122. - pad).max(0.)
        } else {
            raw_left_space
        };
        if audio {
            // Mirror Play Order and Lyrics/Tracks cleanly around the central Prev / Play / Next trio.
            center_order = Some(order);
            center_mirror = subs.take();
            right_items.push((eq_btn, cell));
            right_items.push((chapters, cell));
        } else {
            // Reserve space for both the resting clock and the fully stretched volume
            // slider so that hovering volume never moves the playback-order target.
            let order_x = left_space - cell - 20.;
            if s.settings.volume_compact
                && order_x >= VOLUME_MAX_W + VOLUME_STRETCH_W + VOLUME_STRETCH_X + 6.
                && beside_clock_w >= collapsed_w + cell + 20.
            {
                left_order = Some(order.w(cell).absolute(pad + order_x, mid - 20.));
            } else {
                right_items.push((order, cell));
            }
            if width >= 560. {
                right_items.push((eq_btn, cell));
            }
            right_items.push((chapters, cell));
        }
        let clock_row = row()
            .h(20.)
            .gap(5.)
            .center_y()
            .child(
                row()
                    .w(clock_w)
                    .h(20.)
                    .justify_end()
                    .center_y()
                    .child(styled_text(
                        clock(s.scrub.map_or(s.media.time, |sc| sc.time)),
                        cur_style,
                    )),
            )
            .child(
                row()
                    .h(20.)
                    .center_y()
                    .child(styled_text("/", slash_style).color(white().alpha(0.38))),
            )
            .child(
                row().w(clock_w).h(20.).center_y().child(
                    styled_text(clock(s.media.duration), dur_style).color(white().alpha(0.70)),
                ),
            );
        if !dock_has_volume_pod(s, width) {
            let mut left_row = row()
                .key("transport-left")
                .absolute(pad, mid - 20.)
                .h(40.)
                .center_y()
                .child(mute);
            if !audio {
                left_row = left_row.child(clock_row.ml(10.));
            }
            left_row
        } else {
            let vol_open =
                !s.settings.volume_compact || s.island.volume_expanded || s.adjusting_volume;
            let hide_clock = audio || (s.settings.volume_compact && vol_open);
            let vol_interacting = s.adjusting_volume
                || s.island.volume_hovered
                || s.island.volume_expanded
                || matches!(s.toast, Some((Feedback::Volume, _)));
            let show_open_readout = show_pct_at_rest || vol_interacting || volume_silent(s);
            let stretch = if vol_open {
                s.island.volume_stretch
            } else {
                0.
            };
            let mag = stretch.abs();
            let stretching = mag > 1e-4;
            let expanded_w = if audio {
                VOLUME_MAX_W.min((left_space - 18.).max(120.))
            } else if hide_clock {
                VOLUME_MAX_W.min((left_space - 22.).max(120.))
            } else {
                beside_clock_w.clamp(112., VOLUME_MAX_W)
            };
            let base_pod_w = if vol_open { expanded_w } else { collapsed_w };
            let pod_w = base_pod_w + if vol_open { VOLUME_STRETCH_W * mag } else { 0. };
            let pod_h = VOL_H - if vol_open { 3.5 * mag } else { 0. };
            let pod_x = if vol_open { VOLUME_STRETCH_X * stretch } else { 0. };
            let pod_y = (40. - pod_h) * 0.5;
            let pod_spring = if stretching {
                Spring::new(0.14, 0.0)
            } else if vol_open {
                Spring::new(0.40, 0.28)
            } else {
                Spring::new(0.38, 0.20)
            };
            let silent = volume_silent(s);
            let readout = volume_readout(s);
            let pod_body = if vol_open {
                let nudge_motion = Curve::Spring(pod_spring);
                let liquid = volume_fill(
                    "dock-vol-fill",
                    pod_w,
                    VOL_H,
                    if silent { 0. } else { s.media.volume },
                    stretch,
                    theme,
                );
                let mut inner = row()
                    .key("dock-vol-row")
                    .size(pod_w, pod_h)
                    .absolute(0., 0.)
                    .px(14.)
                    .center_y()
                    .justify_between()
                    .child(
                        motion_icons::volume_icon(
                            s.media.volume,
                            silent,
                            stretch,
                            accent,
                            20.,
                            theme,
                        )
                        .offset(stretch * 1.6, 0.)
                        .offset_motion(nudge_motion),
                    );
                if show_open_readout {
                    let readout_style = if silent {
                        ct.ty_sub_strong()
                    } else {
                        ct.ty_sub_num()
                    };
                    inner = inner.child(
                        styled_text(readout, readout_style)
                            .color(white())
                            .offset(stretch * 2.5, 0.)
                            .offset_motion(nudge_motion),
                    );
                }
                if theme.motion {
                    inner = inner.frame_motion(Curve::Spring(pod_spring));
                }
                let mut slider = el()
                    .key("volume")
                    .role("slider")
                    .label("音量")
                    .size(pod_w, pod_h)
                    .radius(pod_h / 2.)
                    .clip_rounded(pod_h / 2.)
                    .cursor(Cursor::Pointer)
                    .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
                        let dragging = !matches!(d.phase, Phase::Up);
                        s.adjusting_volume = dragging;
                        s.reveal(tx);
                        let raw = ((d.x - 14.) / (expanded_w - 28.).max(40.)) as f64;
                        s.drag_volume(raw, dragging, tx);
                        if !dragging {
                            s.collapse_volume_soon(tx);
                        }
                    })
                    .child(liquid)
                    .child(inner);
                if theme.motion {
                    slider = slider
                        .frame_motion(Curve::Spring(pod_spring))
                        .transition(Transition::opacity())
                        .transition_motion(
                            Curve::tween(0.14, Easing::ENTER),
                            Curve::linear(0.05),
                        )
                        .enter_delay(0.03);
                } else {
                    slider = slider.transition(Transition::none()).mount_whole();
                }
                slider
            } else {
                let pct_color = if silent { accent } else { white().alpha(0.90) };
                let pill_content = if show_pct_at_rest {
                    row()
                        .size(collapsed_w, VOL_H)
                        .px(11.)
                        .center_y()
                        .justify_between()
                        .child(motion_icons::volume_icon(
                            s.media.volume,
                            silent,
                            0.,
                            accent,
                            20.,
                            theme,
                        ))
                        .child(
                            row()
                                .w(36.)
                                .h(18.)
                                .justify_end()
                                .center_y()
                                .child(
                                    styled_text(
                                        readout,
                                        if silent {
                                            ct.ty_sub_strong()
                                        } else {
                                            ct.ty_sub_num()
                                        },
                                    )
                                    .color(pct_color)
                                    .align(Align::End),
                                ),
                        )
                } else {
                    row()
                        .size(collapsed_w, VOL_H)
                        .center()
                        .child(motion_icons::volume_icon(
                            s.media.volume,
                            silent,
                            0.,
                            accent,
                            20.,
                            theme,
                        ))
                };
                let collapsed = button(
                    "volume-pill",
                    "展开音量调节",
                    pill_content,
                    |s, tx| s.expand_volume_for(2.2, tx),
                )
                .size(collapsed_w, VOL_H)
                .radius(VOL_H / 2.)
                .hover(Color::TRANSPARENT);
                if theme.motion {
                    collapsed
                        .transition(Transition::opacity())
                        .transition_motion(
                            Curve::tween(0.14, Easing::ENTER),
                            Curve::linear(0.045),
                        )
                        .enter_delay(0.05)
                } else {
                    collapsed.transition(Transition::none()).mount_whole()
                }
            };
            let (pod_border_w, pod_border) = if vol_open {
                (1.5, accent.alpha(if stretching { 0.72 } else { 0.54 }))
            } else {
                (1., white().alpha(0.10))
            };
            let mut pod = el()
                .key("volume-pod")
                .absolute(pod_x, pod_y)
                .size(pod_w, pod_h)
                .radius(pod_h / 2.)
                .clip_rounded(pod_h / 2.)
                .fill(white().alpha(if vol_open { 0.08 } else { 0.065 }))
                .border(pod_border_w, pod_border)
                .on_hover_change(Player::hover_volume)
                .child(pod_body);
            if theme.motion {
                pod = pod.frame_motion(Curve::Spring(pod_spring));
            }
            let mut group = el()
                .key("transport-left")
                .absolute(pad, mid - 20.)
                .size(left_space, 40.)
                .child(pod);
            if !hide_clock {
                let mut placed_clock = clock_row.key("dock-clock").absolute(base_pod_w + 10., 10.);
                if theme.motion {
                    placed_clock = placed_clock
                        .frame_motion(Curve::Spring(pod_spring))
                        .transition(Transition::opacity())
                        .transition_motion(
                            Curve::tween(0.14, Easing::ENTER),
                            Curve::linear(0.06),
                        )
                        .enter_delay(0.06);
                } else {
                    placed_clock = placed_clock.transition(Transition::none());
                }
                group = group.child(placed_clock);
            }
            group
        }
    };
    let (play_label, play_glyph) = match s.media.phase {
        ktp_core::Phase::Ended => (
            "重新播放  空格",
            icon(&REPLAY, 24.).key("replay-icon").color(ink()),
        ),
        ktp_core::Phase::Playing => (
            "暂停  空格",
            motion_icons::playback_icon(true, ink(), 23., theme),
        ),
        _ => (
            "播放  空格",
            motion_icons::playback_icon(false, ink(), 23., theme),
        ),
    };
    let step = s.settings.jump_secs;
    let jump = |forward| {
        motion_icons::jump_icon(
            forward,
            s.island.jump_impulse,
            if compact { 23. } else { 24. },
            Some(step),
            theme,
        )
    };
    let play = button("play", play_label, play_glyph, Player::toggle)
        .size(main, main)
        .radius(main / 2.)
        .fill(accent)
        .shadow(3., 12., accent.alpha(0.17))
        .press_scale(0.94)
        .hover_fill(accent.mix(white(), 0.24))
        .press_fill(accent.mix(ink(), 0.18));
    let center = if audio {
        let prev = s.queue.can_prev(s.settings.play_order) || s.media.time > 3.;
        let next = s.queue.can_next(s.settings.play_order);
        let track = |forward, available| {
            motion_icons::track_icon(
                forward,
                s.island.track_impulse,
                white().alpha(if available { 0.96 } else { 0.34 }),
                23.,
                theme,
            )
        };
        if let (Some(order_btn), Some(mirror_btn)) = (center_order, center_mirror) {
            let side = 38.;
            let outer = 36.;
            let inner_gap = 12.;
            let outer_gap = 10.;
            let group_w = outer * 2. + side * 2. + main + outer_gap * 2. + inner_gap * 2.;
            row()
                .key("transport")
                .absolute((width - group_w) * 0.5, mid - main * 0.5)
                .center_y()
                .child(order_btn.w(outer))
                .child(el().w(outer_gap))
                .child(
                    button(
                        "prev-video",
                        "上一首  PageUp",
                        track(false, prev),
                        Player::prev_video,
                    )
                    .w(side),
                )
                .child(el().w(inner_gap))
                .child(play)
                .child(el().w(inner_gap))
                .child(
                    button(
                        "next-video",
                        "下一首  PageDown",
                        track(true, next),
                        Player::next_video,
                    )
                    .w(side),
                )
                .child(el().w(outer_gap))
                .child(mirror_btn.w(outer))
        } else {
            let gap = if compact { 2. } else { 14. };
            let side = if compact { 34. } else { 40. };
            let group_w = main + 2. * (side + gap);
            row()
                .key("transport")
                .absolute((width - group_w) * 0.5, mid - main * 0.5)
                .center_y()
                .gap(gap)
                .child(
                    button(
                        "prev-video",
                        "上一首  PageUp",
                        track(false, prev),
                        Player::prev_video,
                    )
                    .w(side),
                )
                .child(play)
                .child(
                    button(
                        "next-video",
                        "下一首  PageDown",
                        track(true, next),
                        Player::next_video,
                    )
                    .w(side),
                )
        }
    } else if wide_full {
        let can_prev = s.queue.can_prev(s.settings.play_order) || s.media.time > 3.;
        let can_next = s.queue.can_next(s.settings.play_order);
        let c_gap = 8.;
        let track_w = 36.;
        let jump_w = 38.;
        let total_w = track_w * 2. + jump_w * 2. + main + c_gap * 4.;
        row()
            .key("transport")
            .absolute((width - total_w) * 0.5, mid - main * 0.5)
            .center_y()
            .gap(c_gap)
            .child(
                button(
                    "prev-video",
                    "上一个视频  PageUp",
                    motion_icons::track_icon(
                        false,
                        s.island.track_impulse,
                        white().alpha(if can_prev { 0.92 } else { 0.34 }),
                        22.,
                        theme,
                    ),
                    Player::prev_video,
                )
                .w(track_w),
            )
            .child(
                button(
                    "back",
                    &format!("后退 {step} 秒"),
                    jump(false),
                    move |s, tx| s.jump(-(step as f64), tx),
                )
                .w(jump_w),
            )
            .child(play)
            .child(
                button(
                    "next",
                    &format!("前进 {step} 秒"),
                    jump(true),
                    move |s, tx| s.jump(step as f64, tx),
                )
                .w(jump_w),
            )
            .child(
                button(
                    "next-video",
                    "下一个视频  PageDown",
                    motion_icons::track_icon(
                        true,
                        s.island.track_impulse,
                        white().alpha(if can_next { 0.92 } else { 0.34 }),
                        22.,
                        theme,
                    ),
                    Player::next_video,
                )
                .w(track_w),
            )
    } else {
        let c_gap = if compact { 2. } else { 12. };
        let jump_w = if compact { 34. } else { 38. };
        let total_w = jump_w * 2. + main + c_gap * 2.;
        row()
            .key("transport")
            .absolute((width - total_w) * 0.5, mid - main * 0.5)
            .center_y()
            .gap(c_gap)
            .child(
                button(
                    "back",
                    &format!("后退 {step} 秒"),
                    jump(false),
                    move |s, tx| s.jump(-(step as f64), tx),
                )
                .w(jump_w),
            )
            .child(play)
            .child(
                button(
                    "next",
                    &format!("前进 {step} 秒"),
                    jump(true),
                    move |s, tx| s.jump(step as f64, tx),
                )
                .w(jump_w),
            )
    };
    let ct = theme.compact_scale();
    let speed_button = button(
        "speed",
        "播放速度",
        floating(
            styled_text(
                speed(s.media.speed),
                if compact {
                    ct.ty_sub_num()
                } else {
                    ct.ty_body_num()
                },
            )
            .color(
                if s.panel == Some(Panel::Speed) || matches!(s.toast, Some((Feedback::Speed(_), _)))
                {
                    accent
                } else {
                    white()
                },
            )
            .key(format!("rate-{}", s.media.speed)),
            4.,
        ),
        |s, _| s.show(Panel::Speed),
    )
    .fill(active(Panel::Speed));
    right_items.push((speed_button, speed_w));
    if let Some(subs) = subs {
        right_items.push((subs, cell));
    }
    let fullscreen = button(
        "full",
        if full { "退出全屏  F" } else { "全屏  F" },
        motion_icons::fullscreen_icon(full, theme),
        |_, tx| tx.toggle_full_screen(),
    );
    right_items.push((fullscreen, cell));
    let gap = if compact {
        0.
    } else if audio {
        let space = width * 0.5 - 114. - pad - 10.;
        let gaps = (right_items.len() - 1) as f32;
        ((space - speed_w) / gaps - cell).clamp(1., 6.)
    } else {
        let center_half = if wide_full { 113. } else { 73. };
        let space = width * 0.5 - center_half - pad - 10.;
        let gaps = (right_items.len() - 1) as f32;
        ((space - speed_w) / gaps - cell).clamp(1., 7.)
    };
    let (right, right_w) = tool_group(s, theme, HoverGroup::TransportRight, gap, right_items);
    let right = right.absolute(width - pad - right_w, mid - 20.);

    let mut controls = el()
        .key("expanded")
        .size(width, height(width))
        .child(timeline(s, width, compact, theme))
        .child(left);
    if let Some(order) = left_order {
        controls = controls.child(order);
    }
    let controls = controls.child(center).child(right);
    if theme.motion {
        controls
            .transition(Transition::opacity())
            .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.055))
            .enter_delay(0.08)
    } else {
        controls.transition(Transition::none()).mount_whole()
    }
}

// Start at twelve o'clock. Rune trims the entire closed outline by distance,
// so the progress moves at the same speed on the straight sides and both arcs.
pub(super) fn outline_at(x: f32, y: f32, width: f32, height: f32, accent: Color) -> Shape {
    use std::f32::consts::{FRAC_PI_2, PI};
    const STROKE: f32 = 2.;
    if width <= STROKE || height <= STROKE {
        return Shape::new();
    }
    let mid = height / 2.;
    let r = (mid - STROKE / 2.).max(0.5);
    const HALF_ARC_STEPS: usize = 24;
    let mut points = Vec::with_capacity(2 * (HALF_ARC_STEPS + 1) + 1);
    points.push([x + width / 2., y + STROKE / 2.]);
    for (cx, start) in [(x + width - mid, -FRAC_PI_2), (x + mid, FRAC_PI_2)] {
        for step in 0..=HALF_ARC_STEPS {
            let (sin, cos) = (start + PI * step as f32 / HALF_ARC_STEPS as f32).sin_cos();
            points.push([cx + r * cos, y + mid + r * sin]);
        }
    }
    Shape::new().stroke_with(points, true, STROKE, LineCap::Round, accent)
}

pub(super) fn outline_for(width: f32, height: f32, accent: Color) -> Shape {
    outline_at(0., 0., width, height, accent)
}

fn outline(width: f32, accent: Color) -> Shape {
    outline_for(width, PILL_HEIGHT, accent)
}

pub(super) fn has_live_activity(s: &Player) -> bool {
    matches!(
        s.toast,
        Some((
            Feedback::Volume
                | Feedback::Jump(_)
                | Feedback::Speed(_)
                | Feedback::Playing
                | Feedback::Paused
                | Feedback::Order(_)
                | Feedback::Track { .. }
                | Feedback::FrameStep(_)
                | Feedback::Rotate(_)
                | Feedback::AbLoop(_)
                | Feedback::Pip(_),
            _
        ))
    )
}

pub(super) fn has_expanded_live_activity(s: &Player, dock_width: f32) -> bool {
    match s.toast.as_ref().map(|(f, _)| f) {
        Some(
            Feedback::Order(_)
            | Feedback::Jump(_)
            | Feedback::Track { .. }
            | Feedback::FrameStep(_)
            | Feedback::Rotate(_)
            | Feedback::AbLoop(_)
            | Feedback::Pip(_),
        ) => true,
        Some(Feedback::Volume) => !dock_has_volume_pod(s, dock_width),
        _ => false,
    }
}

fn live_transition(el: El, theme: Theme) -> El {
    if theme.motion {
        el.transition(Transition::scale(0.86).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.28, 0.22)), Curve::linear(0.045))
            .enter_delay(0.025)
    } else {
        el.transition(Transition::none()).mount_whole()
    }
}

pub(super) struct LiveActivity {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) dx: f32,
    pub(super) dy: f32,
    pub(super) stretching: bool,
    pub(super) elastic_snap: bool,
    pub(super) content: El,
}

pub(super) fn live_activity(
    s: &Player,
    theme: Theme,
    max_w: f32,
    expanded_dock: Option<f32>,
    compact: bool,
) -> Option<LiveActivity> {
    if expanded_dock.is_some_and(|w| !has_expanded_live_activity(s, w)) {
        return None;
    }
    let (feedback, _) = s.toast.as_ref()?;
    let ct = theme.compact_scale();
    let pill_h = if compact { 30. } else { PILL_HEIGHT };
    let pad = if compact { 12. } else { 16. };
    let gap = if compact { 6. } else { 8. };
    let value_style = if compact {
        ct.ty_sub_num()
    } else {
        ct.ty_body_num()
    };
    let label_style = if compact {
        ct.ty_sub_strong()
    } else {
        ct.ty_body()
    };
    let ic_sm = if compact { 14. } else { 16. };
    let ic_md = if compact { 14.5 } else { 17. };
    let ic_lg = if compact { 16. } else { 19. };
    let draggable = expanded_dock.is_some();
    match feedback {
        Feedback::Volume => {
            let stretch = s.island.volume_stretch;
            let mag = stretch.abs();
            let base_w = (if compact { 144.0_f32 } else { 176.0_f32 }).min(max_w);
            let width = (base_w + 20. * mag).min(max_w + 20.);
            let height = pill_h - (if compact { 3.0 } else { 4.0 }) * mag;
            let dx = 8.5 * stretch;
            let dy = (pill_h - height) * 0.5;
            let silent = volume_silent(s);
            let liquid = volume_fill(
                "live-vol-fill",
                width,
                pill_h,
                if silent { 0. } else { s.media.volume },
                stretch,
                theme,
            );
            let readout = volume_readout(s);
            let readout_style = if silent { label_style } else { value_style };
            let box_spring = if mag > 1e-4 {
                Spring::new(0.14, 0.0)
            } else {
                Spring::new(0.40, 0.30)
            };
            let nudge_motion = Curve::Spring(box_spring);
            let inner = row()
                .key("level")
                .size(width, height)
                .absolute(0., 0.)
                .px(if compact { 12. } else { 15. })
                .center_y()
                .justify_between()
                .frame_motion(Curve::Spring(box_spring))
                .child(
                    motion_icons::volume_icon(
                        s.media.volume,
                        silent,
                        stretch,
                        theme.accent,
                        if compact { 17. } else { 20. },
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
            let mut box_el = el()
                .key("live-volume")
                .size(width, height)
                .radius(height / 2.)
                .clip_rounded(height / 2.)
                .frame_motion(Curve::Spring(box_spring))
                .child(liquid)
                .child(inner);
            if draggable {
                box_el = box_el.cursor(Cursor::Pointer).on_drag(
                    move |s: &mut Player, d: &mut Drag, tx| {
                        let dragging = !matches!(d.phase, Phase::Up);
                        s.adjusting_volume = dragging;
                        s.reveal(tx);
                        let raw = ((d.x - 10.) / (base_w - 20.).max(40.)) as f64;
                        s.drag_volume(raw, dragging, tx);
                    },
                );
            }
            Some(LiveActivity {
                width,
                height,
                dx,
                dy,
                stretching: mag > 1e-4,
                elastic_snap: true,
                content: live_transition(box_el, theme),
            })
        }
        Feedback::Jump(delta) => {
            let forward = *delta >= 0.;
            let amount = format!("{delta:+.0}s");
            let text_w = rune::text::advance(&amount, value_style).ceil();
            // Expanded dock already shows the skip arrows below; keep only the
            // accumulated delta number above to avoid duplicate icons.
            let (width, inner) = if expanded_dock.is_some() {
                let width = (18. + text_w + 18.).clamp(66., max_w);
                let inner = row()
                    .key("level")
                    .center_y()
                    .child(styled_text(amount, value_style).color(white()));
                (width, inner)
            } else {
                let width = (pad + ic_lg + gap + text_w + pad).clamp(if compact { 78. } else { 98. }, max_w);
                let inner = row()
                    .key("level")
                    .gap(gap)
                    .center_y()
                    .child(motion_icons::jump_icon(
                        forward,
                        s.island.jump_impulse,
                        ic_lg,
                        None,
                        theme,
                    ))
                    .child(styled_text(amount, value_style));
                (width, inner)
            };
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-jump")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::Speed(rate) => {
            let rate_text = speed(*rate);
            let sp_ic = if compact { 16.5 } else { 20. };
            let width =
                (pad + sp_ic + gap + rune::text::advance(&rate_text, value_style).ceil() + pad)
                    .clamp(if compact { 76. } else { 96. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(motion_icons::speed_icon(*rate, theme.accent, sp_ic, theme))
                .child(styled_text(rate_text, value_style));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-speed")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::Playing | Feedback::Paused => {
            let playing = matches!(feedback, Feedback::Playing);
            let key = if playing { "playing" } else { "paused" };
            let label_text = if playing { "播放" } else { "暂停" };
            let width =
                (pad + ic_sm + gap + rune::text::advance(label_text, label_style).ceil() + pad)
                    .clamp(if compact { 68. } else { 86. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(motion_icons::playback_icon(
                    !playing,
                    theme.accent,
                    ic_sm,
                    theme,
                ))
                .child(styled_text(label_text, label_style));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key(key).size(width, pill_h).center().child(inner),
                    theme,
                ),
            })
        }
        Feedback::Order(order) => {
            let text_label = order.label();
            let width =
                (pad + ic_lg + gap + rune::text::advance(text_label, label_style).ceil() + pad)
                    .clamp(if compact { 84. } else { 108. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(motion_icons::order_icon(
                    *order,
                    s.island.order_pulse,
                    theme.accent,
                    ic_lg,
                    theme,
                ))
                .child(styled_text(text_label, label_style).key(text_label));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-order")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::Track { next, title } => {
            let text_w = rune::text::advance(title, label_style).ceil();
            let tr_ic = if compact { 15. } else { 18. };
            let width = (pad + tr_ic + gap + text_w + pad)
                .clamp(if compact { 92. } else { 116. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(motion_icons::track_icon(
                    *next,
                    s.island.track_impulse,
                    theme.accent,
                    tr_ic,
                    theme,
                ))
                .child(
                    styled_text(title.clone(), label_style)
                        .max_w((width - (pad * 2. + tr_ic + gap)).max(44.))
                        .truncate_middle(),
                );
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-track")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::FrameStep(forward) => {
            let text_label = if *forward { "下一帧" } else { "上一帧" };
            let width =
                (pad + ic_md + gap + rune::text::advance(text_label, label_style).ceil() + pad)
                    .clamp(if compact { 78. } else { 96. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(motion_icons::track_icon(*forward, 0., theme.accent, ic_md, theme))
                .child(styled_text(text_label, label_style));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-step")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::Rotate(deg) => {
            let text_label = if *deg == 0 {
                "恢复方向".to_owned()
            } else {
                format!("旋转 {deg}°")
            };
            let width =
                (pad + ic_md + gap + rune::text::advance(&text_label, label_style).ceil() + pad)
                    .clamp(if compact { 84. } else { 104. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(icon(&ROTATE, ic_md).color(theme.accent))
                .child(styled_text(text_label, label_style));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-rotate")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::AbLoop(ab) => {
            let text_label = match *ab {
                crate::AbLoop::Off => "已取消 A-B".to_owned(),
                crate::AbLoop::PointA(a) => format!("A 点 {}", clock(a)),
                crate::AbLoop::Range { a, b } => format!("A-B {}–{}", clock(a), clock(b)),
            };
            let width =
                (pad + ic_md + gap + rune::text::advance(&text_label, label_style).ceil() + pad)
                    .clamp(if compact { 88. } else { 112. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(icon(&AB_LOOP, ic_md).color(theme.accent))
                .child(styled_text(text_label, label_style));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-ab")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::Pip(on) => {
            let text_label = if *on { "画中画" } else { "返回主窗口" };
            let glyph = if *on { &PIP } else { &PIP_EXIT };
            let width =
                (pad + ic_md + gap + rune::text::advance(text_label, label_style).ceil() + pad)
                    .clamp(if compact { 76. } else { 96. }, max_w);
            let inner = row()
                .key("level")
                .gap(gap)
                .center_y()
                .child(icon(glyph, ic_md).color(theme.accent))
                .child(styled_text(text_label, label_style));
            Some(LiveActivity {
                width,
                height: pill_h,
                dx: 0.,
                dy: 0.,
                stretching: false,
                elastic_snap: false,
                content: live_transition(
                    el().key("live-pip")
                        .size(width, pill_h)
                        .center()
                        .child(inner),
                    theme,
                ),
            })
        }
        Feedback::Message(_) => None,
    }
}

fn live_badge(s: &Player, theme: Theme, dock_width: f32) -> Option<El> {
    let (feedback, _) = s.toast.as_ref()?;
    let (glyph, value) = match feedback {
        Feedback::Volume if !dock_has_volume_pod(s, dock_width) => (
            Some(motion_icons::volume_icon(
                s.media.volume,
                s.media.muted,
                s.island.volume_stretch,
                theme.accent,
                14.,
                theme,
            )),
            volume_readout(s),
        ),
        Feedback::Jump(delta) => (None, format!("{delta:+.0}s")),
        _ => return None,
    };
    let mut badge = row()
        .key("level")
        .h(24.)
        .px(8.)
        .gap(5.)
        .center_y()
        .radius(12.)
        .fill(theme.accent.alpha(0.16))
        .border(1., theme.accent.alpha(0.36));
    if let Some(g) = glyph {
        badge = badge.child(g);
    }
    badge = badge.child(styled_text(value, theme.compact_scale().ty_caption_num()));
    Some(live_transition(badge, theme))
}

struct MiniCapsule {
    width: f32,
    height: f32,
    dx: f32,
    dy: f32,
    stretching: bool,
    elastic_snap: bool,
    body: El,
}

fn capsule(s: &Player, theme: Theme, dock_width: f32) -> MiniCapsule {
    let accent = theme.accent;
    let audio = s.is_audio_media();
    let limit = if audio {
        (dock_width * 0.72).floor().min(380.)
    } else {
        pill_limit(dock_width)
    };
    let live = live_activity(s, theme, limit, None, false);
    let show_ring = live.is_none() && s.media.duration > 0.;
    let cur = s.scrub.map_or(s.media.time, |sc| sc.time);
    let (width, height, dx, dy, stretching, elastic_snap, content) = if let Some(act) = live {
        (
            act.width,
            act.height,
            act.dx,
            act.dy,
            act.stretching,
            act.elastic_snap,
            act.content,
        )
    } else {
        const PAD: f32 = 16.;
        const STATUS_W: f32 = 13.;
        const STATUS_GAP: f32 = 8.;
        let gap: f32 = if audio { 26. } else { 44. };
        let elapsed = clock(cur);
        let ct = theme.compact_scale();
        let title_style = ct.ty_body();
        let artist_style = ct.ty_sub();
        let stamp = ct.ty_body_num();
        let time_w = rune::text::advance(&elapsed, stamp).ceil() + 2.;
        let reserved = 2. * PAD + STATUS_W + STATUS_GAP + gap + time_w;
        let playing = s.media.playing();
        let status_color = if playing { accent } else { white().alpha(0.76) };
        let status_icon = el()
            .key("mini-status")
            .size(STATUS_W, STATUS_W)
            .center()
            .child(motion_icons::playback_icon(
                !playing,
                status_color,
                STATUS_W,
                theme,
            ));

        let (width, title_node) = if audio {
            let (song_title, song_artist) = s.audio_title_artist();
            let title_full = rune::text::advance(&song_title, title_style).ceil() + 1.;
            if let Some(artist) = song_artist {
                let artist_txt = format!("·  {artist}");
                let artist_full = rune::text::advance(&artist_txt, artist_style).ceil() + 1.;
                let natural = title_full + 6. + artist_full;
                let width = (natural + reserved + 1.).min(limit);
                let avail = (width - reserved).max(32.);
                let label_row = if natural <= avail + 1. {
                    row()
                        .gap(6.)
                        .center_y()
                        .child(
                            text(song_title)
                                .key("mini-name")
                                .font(title_style)
                                .color(white()),
                        )
                        .child(
                            text(artist_txt)
                                .key("mini-artist")
                                .font(artist_style)
                                .color(white().alpha(0.64)),
                        )
                } else {
                    let inner = (avail - 6.).max(28.);
                    let aw = artist_full.min(inner * 0.42).max(28.);
                    let tw = (inner - aw).max(28.);
                    row()
                        .gap(6.)
                        .center_y()
                        .child(
                            text(song_title)
                                .key("mini-name")
                                .font(title_style)
                                .color(white())
                                .max_w(tw)
                                .truncate_fade(),
                        )
                        .child(
                            text(artist_txt)
                                .key("mini-artist")
                                .font(artist_style)
                                .color(white().alpha(0.64))
                                .max_w(aw)
                                .truncate_fade(),
                        )
                };
                (width, label_row)
            } else {
                let width = (title_full + reserved + 1.).min(limit);
                let node = text(song_title)
                    .key("mini-name")
                    .font(title_style)
                    .color(white())
                    .max_w((width - reserved).max(20.))
                    .truncate_fade();
                (width, node)
            }
        } else {
            let name = s.name();
            let width = (rune::text::advance(&name, title_style).ceil() + reserved + 1.).min(limit);
            let node = text(name)
                .key("mini-name")
                .font(title_style)
                .color(white())
                .max_w((width - reserved).max(20.))
                .truncate_middle();
            (width, node)
        };

        let labels = row()
            .key("mini-labels")
            .absolute(PAD, 0.)
            .size(width - 2. * PAD, PILL_HEIGHT)
            .center_y()
            .justify_between()
            .child(
                row()
                    .gap(STATUS_GAP)
                    .center_y()
                    .child(status_icon)
                    .child(title_node),
            )
            .child(
                text(elapsed)
                    .key("mini-time")
                    .font(stamp)
                    .color(white().alpha(0.88)),
            );
        let labels = if theme.motion {
            labels
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.045))
                .enter_delay(0.06)
        } else {
            labels.transition(Transition::none()).mount_whole()
        };
        (width, PILL_HEIGHT, 0., 0., false, false, labels)
    };
    let mut pill = el()
        .key("mini")
        .size(width, height)
        .radius(height / 2.)
        .clip_rounded(height / 2.);
    pill = if theme.motion {
        pill.transition(Transition::scale(0.90).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.28, 0.18)), Curve::linear(0.05))
            .enter_delay(0.05)
    } else {
        pill.transition(Transition::none()).mount_whole()
    };
    if show_ring {
        let progress = if s.media.phase == ktp_core::Phase::Ended {
            1.
        } else {
            (cur / s.media.duration).clamp(0., 1.) as f32
        };
        let mut ring = canvas(outline(width, accent).drawn(progress))
            .key("mini-progress")
            .absolute(0., 0.)
            .size(width, PILL_HEIGHT);
        ring = if theme.motion {
            // The text can appear during contraction. The rim needs its final bounds.
            ring.transition(Transition::opacity())
                .transition_motion(Curve::linear(0.09), Curve::linear(0.04))
                .enter_delay(0.16)
        } else {
            ring.transition(Transition::none())
        };
        pill = pill.child(ring);
    }
    MiniCapsule {
        width,
        height,
        dx,
        dy,
        stretching,
        elastic_snap,
        body: pill.child(content),
    }
}

pub(super) fn glass(theme: Theme) -> El {
    glass_surface(el(), theme)
}

pub(super) fn glass_surface(base: El, theme: Theme) -> El {
    let base = base.shadow(9., 26., Color::BLACK.alpha(0.32));
    if !theme.glass {
        return base
            .fill(Color::srgb(0x191b21))
            .border(1., white().alpha(0.18));
    }
    // Opposed highlights read as a curved edge over both bright and dark footage.
    base.backdrop_blur(rune::BackdropBlur::new(23.).saturate(1.38))
        .linear_gradient(
            172.,
            [
                (0., Color::srgb(0x343740).alpha(0.70)),
                (0.41, Color::srgb(0x171b23).alpha(0.69)),
                (0.90, Color::srgb(0x0c1018).alpha(0.78)),
                (1., Color::srgb(0x202732).alpha(0.74)),
            ],
        )
        .border_linear_gradient(
            1.25,
            126.,
            [
                (0., white().alpha(0.68)),
                (0.18, white().alpha(0.30)),
                (0.44, white().alpha(0.105)),
                (0.71, theme.accent.mix(white(), 0.68).alpha(0.15)),
                (1., white().alpha(0.51)),
            ],
        )
}

fn info_tile(
    key: &'static str,
    title: &str,
    value: String,
    width: f32,
    accent: Option<Color>,
    theme: Theme,
) -> El {
    let ct = theme.compact_scale();
    let tile_h = (52. * ct.layout_scale()).round();
    col()
        .key(key)
        .size(width, tile_h)
        .px(12.)
        .justify_center()
        .gap(2.)
        .radius(11.)
        .continuous_corners()
        .fill(white().alpha(0.06))
        .border(1., white().alpha(0.09))
        .child(
            row()
                .w_full()
                .h(16.)
                .center_y()
                .child(styled_text(title, ct.ty_caption()).color(white().alpha(0.56))),
        )
        .child(
            row().w_full().h(20.).center_y().child(
                styled_text(value.clone(), ct.ty_body_num())
                    .color(accent.unwrap_or_else(white))
                    .max_w(width - 24.)
                    .truncate_fade()
                    .help(value),
            ),
        )
}

fn info_row(
    name: &str,
    value: String,
    width: f32,
    help: Option<String>,
    theme: Theme,
) -> El {
    let ct = theme.compact_scale();
    let row_h = (26. * ct.layout_scale()).round();
    let mut val = styled_text(value.clone(), ct.ty_sub_strong().features("'tnum' 1"))
        .color(white().alpha(0.92))
        .align(Align::End)
        .max_w((width - 86.).max(80.))
        .truncate_fade();
    if let Some(tip) = help {
        val = val.help(tip);
    }
    row()
        .size(width, row_h)
        .center_y()
        .gap(12.)
        .child(
            row()
                .w(74.)
                .h(row_h)
                .center_y()
                .child(styled_text(name, ct.ty_sub()).color(white().alpha(0.56))),
        )
        .child(
            row()
                .grow(1.)
                .min_w(0.)
                .h(row_h)
                .justify_end()
                .center_y()
                .child(val),
        )
}

fn track_summary(s: &Player) -> String {
    let audio = s
        .media
        .aid
        .and_then(|id| s.media.tracks.iter().find(|t| t.audio && t.id == id))
        .map(|t| t.title.clone())
        .unwrap_or_else(|| {
            let count = s.media.tracks.iter().filter(|t| t.audio).count();
            if count == 0 {
                "无音轨".into()
            } else {
                format!("{count} 条音轨")
            }
        });
    let sub = s
        .media
        .sid
        .and_then(|id| s.media.tracks.iter().find(|t| !t.audio && t.id == id))
        .map(|t| t.title.clone())
        .unwrap_or_else(|| "关闭字幕".into());
    format!("{audio}  ·  {sub}")
}

fn playback_summary(s: &Player) -> String {
    let mut text = if s.media.duration > 0. {
        clock(s.media.duration)
    } else {
        "未知时长".into()
    };
    if (s.media.speed - 1.).abs() > 1e-3 {
        text.push_str(&format!("  ·  {}", speed(s.media.speed)));
    }
    if !s.media.chapters.is_empty() {
        text.push_str(&format!("  ·  {} 章节", s.media.chapters.len()));
    }
    text
}

fn info_window(s: &Player, theme: Theme, dock_width: f32, box_w: f32, box_h: f32) -> El {
    let inner_w = box_w - 32.;
    let tile_gap = 8.;
    let tile_w = (inner_w - tile_gap) / 2.;
    let file_name = s.name();
    let file_path = s
        .media
        .file
        .as_deref()
        .map(|p| p.to_string_lossy().into_owned());
    let header_h = 46.;
    let badge = live_badge(s, theme, dock_width);
    let title_max = if badge.is_some() {
        (inner_w - 138.).max(72.)
    } else {
        (inner_w - 72.).max(96.)
    };
    let mut actions = row().gap(4.).center_y();
    if let Some(chip) = badge {
        actions = actions.child(chip).child(el().w(4.));
    }
    let mut action_btns = el()
        .size(64., 30.)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::InfoActions, tx);
            }
        });
    if let Some(idx) = s.hover.index(HoverGroup::InfoActions) {
        let idx = idx.min(1);
        action_btns = action_btns.child(sliding_plate(
            "info-actions-hover",
            [idx as f32 * 34., 0., 30., 30.],
            9.,
            white().alpha(0.115),
            theme,
        ));
    }
    action_btns = action_btns.child(
        row()
            .key("info-actions-row")
            .size(64., 30.)
            .gap(4.)
            .center_y()
            .child(
                button(
                    "open",
                    "打开视频或音频  Ctrl+O",
                    icon(&FOLDER, 16.).color(theme.accent),
                    |s, tx| s.browse(false, tx),
                )
                .size(30., 30.)
                .radius(9.)
                .hover(Color::TRANSPARENT)
                .on_hover_change(|s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::InfoActions, 0, tx);
                    }
                }),
            )
            .child(
                button(
                    "file-info",
                    "收起播放信息  Esc",
                    icon(&CLOSE, 13.).color(white().alpha(0.82)),
                    |s, tx| {
                        s.show(Panel::Info);
                        tx.animated();
                    },
                )
                .size(30., 30.)
                .radius(9.)
                .hover(Color::TRANSPARENT)
                .on_hover_change(|s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::InfoActions, 1, tx);
                    }
                }),
            ),
    );
    actions = actions.child(action_btns);
    let header = row()
        .size(inner_w, header_h)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(9.)
                .center_y()
                .child(el().size(9., 9.).radius(4.5).fill(theme.accent))
                .child(
                    styled_text(&file_name, theme.compact_scale().ty_heading())
                        .max_w(title_max)
                        .truncate_middle()
                        .help(file_name.clone()),
                ),
        )
        .child(actions);
    let mut content = col().w(inner_w).pt(10.).pb(12.);
    if s.is_audio_media() {
        // A JPEG attachment is album artwork, not the codec of the song.
        let audio = s.media.audio.as_ref();
        let codec = audio.and_then(|a| a.codec.clone());
        let rate = audio
            .and_then(|a| a.sample_rate)
            .map(|hz| format!("{hz} Hz"));
        let channels = audio.and_then(|a| a.channels).map(|n| format!("{n} 声道"));
        let bitrate = audio
            .and_then(|a| a.bitrate)
            .map(|bps| format!("{} kbps", bps / 1000));
        let tile = |key, label, value: Option<String>| {
            info_tile(
                key,
                label,
                value.unwrap_or_else(|| "未知".into()),
                tile_w,
                None,
                theme,
            )
        };
        content = content
            .child(
                row()
                    .w(inner_w)
                    .gap(tile_gap)
                    .child(tile("info-audio-codec", "音频编码", codec))
                    .child(tile("info-sample-rate", "采样率", rate)),
            )
            .child(el().h(tile_gap))
            .child(
                row()
                    .w(inner_w)
                    .gap(tile_gap)
                    .child(tile("info-channels", "声道", channels))
                    .child(tile("info-bitrate", "码率", bitrate)),
            )
            .child(el().h(10.));
    } else if let Some(v) = &s.media.video {
        let fps = v
            .fps
            .map(|f| format!("{f:.2} fps"))
            .unwrap_or_else(|| "未知".into());
        let (decoder, dec_accent) = match v.decoder.as_deref() {
            Some("no") => ("软件解码".into(), None),
            None => ("等待解码".into(), None),
            Some(hw) => (format!("硬解 {}", hw.to_uppercase()), Some(theme.accent)),
        };
        content = content
            .child(
                row()
                    .w(inner_w)
                    .gap(tile_gap)
                    .child(info_tile(
                        "info-resolution",
                        "分辨率",
                        format!("{} × {}", v.width, v.height),
                        tile_w,
                        None,
                        theme,
                    ))
                    .child(info_tile(
                        "info-codec",
                        "视频编码",
                        v.codec.clone(),
                        tile_w,
                        None,
                        theme,
                    )),
            )
            .child(el().h(tile_gap))
            .child(
                row()
                    .w(inner_w)
                    .gap(tile_gap)
                    .child(info_tile("info-fps", "帧率", fps, tile_w, None, theme))
                    .child(info_tile(
                        "info-decoder",
                        "解码方式",
                        decoder,
                        tile_w,
                        dec_accent,
                        theme,
                    )),
            )
            .child(el().h(10.));
    } else {
        content = content
            .child(
                el().size(inner_w, 40.)
                    .center()
                    .radius(10.)
                    .fill(white().alpha(0.05))
                    .child(styled_text("暂无视频信息", theme.compact_scale().ty_sub()).color(white().alpha(0.72))),
            )
            .child(el().h(8.));
    }
    content = content
        .child(info_row("播放", playback_summary(s), inner_w, None, theme))
        .child(info_row("音轨与字幕", track_summary(s), inner_w, None, theme))
        .child(info_row("文件", file_name, inner_w, file_path, theme));

    let body_h = (box_h - header_h - 1.).max(0.);
    col()
        .key("info-window")
        .role("dialog")
        .label("播放信息")
        .size(box_w, box_h)
        .px(16.)
        .child(header)
        .child(el().size(inner_w, 1.).fill(white().alpha(0.10)))
        .child(
            col()
                .size(inner_w, body_h)
                .scroll(ScrollSpec::default())
                .child(content),
        )
}

pub(super) fn file_capsule(s: &Player, theme: Theme, w: f32, x: f32, y: f32, full: bool) -> El {
    const PAD: f32 = 16.;
    const ARROW_W: f32 = 40.;
    const DIVIDER: f32 = 1.;
    let details = s.panel == Some(Panel::Info);
    let audio = s.is_audio_media();
    let ct = theme.compact_scale();
    let style = ct.ty_body();
    let artist_style = ct.ty_sub();
    let max_pill = if audio {
        (w * 0.72).floor().min(380.)
    } else {
        pill_limit(w)
    };
    let (label_tip, natural_text_w, audio_parts) = if audio {
        let (title, artist) = s.audio_title_artist();
        if let Some(a) = artist {
            let artist_txt = format!("·  {a}");
            let tw = rune::text::advance(&title, style).ceil() + 1.;
            let aw = rune::text::advance(&artist_txt, artist_style).ceil() + 1.;
            (format!("{title} · {a}"), tw + 6. + aw, Some((title, Some(artist_txt), tw, aw)))
        } else {
            let tw = rune::text::advance(&title, style).ceil() + 1.;
            (title.clone(), tw, Some((title, None, tw, 0.)))
        }
    } else {
        let name = s.name();
        let tw = rune::text::advance(&name, style).ceil() + 1.;
        (name, tw, None)
    };
    let name_w = (natural_text_w + 2. * PAD + 2.).min(max_pill - DIVIDER - ARROW_W);
    let pill_w = name_w + DIVIDER + ARROW_W;

    let bottom = y - 8.;
    let top_limit = if full { 16. } else { 58. };
    let canvas_h = (bottom - top_limit).max(PILL_HEIGHT);
    let win_w = (w - 8.).clamp(288., 392.);
    let natural_h: f32 = if s.is_audio_media() || s.media.video.is_some() {
        (269. * ct.layout_scale()).round()
    } else {
        (195. * ct.layout_scale()).round()
    };
    let win_h = natural_h.min(canvas_h);

    let live = if details {
        None
    } else {
        live_activity(s, theme, pill_limit(w), Some(w), false)
    };
    let showing_live = live.is_some();
    let stretching = live.as_ref().is_some_and(|a| a.stretching);
    let elastic_snap = live.as_ref().is_some_and(|a| a.elastic_snap);

    let (box_w, box_h, dx, dy) = if details {
        (win_w, win_h, 0., 0.)
    } else if let Some(act) = &live {
        (act.width, act.height, act.dx, act.dy)
    } else {
        (pill_w, PILL_HEIGHT, 0., 0.)
    };
    let box_x = (w - box_w) / 2. + dx;
    let box_y = canvas_h - box_h - dy;

    let radius = if details { 21. } else { box_h / 2. };

    let content = if details {
        let panel = info_window(s, theme, w, box_w, box_h).absolute(0., 0.);
        if theme.motion {
            panel
                .transition(Transition::scale(1.035).combined(Transition::opacity()))
                .transition_motion(Curve::Spring(Spring::new(0.40, 0.0)), Curve::linear(0.055))
                .enter_delay(0.045)
        } else {
            panel.transition(Transition::none()).mount_whole()
        }
    } else if let Some(act) = live {
        act.content
    } else {
        let avail = (name_w - 2. * PAD).max(24.);
        let label_content = if let Some((title, artist_txt, _tw, aw)) = audio_parts {
            if let Some(a_txt) = artist_txt {
                if natural_text_w <= avail + 1. {
                    row()
                        .gap(6.)
                        .center_y()
                        .child(text(title).key("file-label").font(style).color(white()))
                        .child(
                            text(a_txt)
                                .key("file-artist")
                                .font(artist_style)
                                .color(white().alpha(0.64)),
                        )
                } else {
                    let inner = (avail - 6.).max(24.);
                    let a_w = aw.min(inner * 0.42).max(24.);
                    let t_w = (inner - a_w).max(24.);
                    row()
                        .gap(6.)
                        .center_y()
                        .child(
                            text(title)
                                .key("file-label")
                                .font(style)
                                .color(white())
                                .max_w(t_w)
                                .truncate_fade(),
                        )
                        .child(
                            text(a_txt)
                                .key("file-artist")
                                .font(artist_style)
                                .color(white().alpha(0.64))
                                .max_w(a_w)
                                .truncate_fade(),
                        )
                }
            } else {
                text(title)
                    .key("file-label")
                    .font(style)
                    .color(white())
                    .max_w(avail)
                    .truncate_fade()
            }
        } else {
            text(label_tip.clone())
                .key("file-label")
                .font(style)
                .color(white())
                .max_w(avail)
                .truncate_middle()
        };
        let filename = button(
            "filename",
            &format!("{label_tip} · 返回最近播放"),
            label_content,
            Player::show_playlist,
        )
        .size(name_w, PILL_HEIGHT)
        .radius(6.)
        .focus_ring(2., -2., theme.accent);
        let arrow = button(
            "file-info",
            "查看播放信息  I",
            icon(&CHEVRON_UP, 19.).color(white()),
            |s, tx| {
                s.show(Panel::Info);
                tx.animated();
            },
        )
        .size(ARROW_W, PILL_HEIGHT)
        .radius(6.)
        .focus_ring(2., -2., theme.accent);
        let bar = row()
            .key("file-actions")
            .size(pill_w, PILL_HEIGHT)
            .center_y()
            .child(filename)
            .child(el().size(DIVIDER, 14.).fill(white().alpha(0.22)))
            .child(arrow);
        if theme.motion {
            bar.transition(Transition::opacity())
                .transition_motion(Curve::tween(0.14, Easing::ENTER), Curve::linear(0.05))
                .enter_delay(0.13)
        } else {
            bar.transition(Transition::none()).mount_whole()
        }
    };

    // Morph the capsule surface with expressive Dynamic Island spring physics:
    // taut tracking during rubber-band pull, elastic snap-back on release, and
    // lively organic bloom into the floating info window.
    let morph_spring = if stretching {
        Spring::new(0.14, 0.0)
    } else if elastic_snap {
        Spring::new(0.40, 0.30)
    } else if showing_live {
        Spring::new(0.32, 0.16)
    } else if details {
        Spring::new(0.42, 0.22)
    } else {
        Spring::new(0.38, 0.22)
    };
    let mut surface = glass(theme)
        .key("file-capsule")
        .size(box_w, box_h)
        .absolute(box_x, box_y)
        .center()
        .continuous_corners()
        .radius(radius)
        .clip_rounded(radius)
        .shadow(
            if details { 14. } else { 8. },
            if details { 38. } else { 24. },
            Color::BLACK.alpha(if details { 0.40 } else { 0.32 }),
        )
        .frame_motion(Curve::Spring(morph_spring))
        .child(content);
    if showing_live {
        surface = surface.border(1.5, theme.accent.alpha(if stretching { 0.72 } else { 0.54 }));
    }
    if details {
        surface = surface.on_press(|_: &mut Player| {});
    }

    let capsule = el()
        .key("file-row")
        .size(w, canvas_h)
        .absolute(x, bottom - canvas_h)
        .child(surface);
    capsule
        .transition(
            Transition::scale(0.92)
                .combined(Transition::offset(0., 8.))
                .combined(Transition::opacity()),
        )
        .transition_motion(
            Curve::Spring(Spring::new(0.36, 0.20)).delay(delay(theme, 0.04)),
            Curve::linear(0.075),
        )
}

pub(super) fn dock(s: &Player, width: f32, x: f32, y: f32, full: bool, theme: Theme) -> El {
    let expanded = s.island.expanded;
    let live = !expanded && has_live_activity(s);
    let (sw, sh, dx, dy, stretching, elastic_snap, body) = if expanded {
        (
            width,
            height(width),
            0.,
            0.,
            false,
            false,
            expanded_controls(s, width, full, theme),
        )
    } else {
        let cap = capsule(s, theme, width);
        (
            cap.width,
            cap.height,
            cap.dx,
            cap.dy,
            cap.stretching,
            cap.elastic_snap,
            cap.body,
        )
    };
    let sx = (width - sw) / 2. + dx;
    let sy = if expanded {
        0.
    } else {
        controls_mid(width) - PILL_HEIGHT / 2. + dy
    };
    let island_spring = if stretching {
        Spring::new(0.14, 0.0)
    } else if elastic_snap {
        Spring::new(0.40, 0.30)
    } else if live {
        Spring::new(0.32, 0.16)
    } else if expanded {
        Spring::new(0.42, 0.22)
    } else {
        Spring::new(0.38, 0.20)
    };
    let glass = glass(theme)
        .key("island-surface")
        .size(sw, sh)
        .absolute(sx, sy)
        .frame_motion(Curve::Spring(island_spring))
        .on_background_press(|s: &mut Player, tx: &mut Tx| {
            s.panel = None;
            s.reveal(tx);
            s.expand(tx);
        });
    let radius = if expanded {
        if width < COMPACT { 23. } else { 28. }
    } else {
        sh / 2.
    };
    let mut glass = glass.radius(radius);
    if expanded {
        glass = glass.continuous_corners();
    } else if live {
        glass = glass.border(1.5, theme.accent.alpha(if stretching { 0.72 } else { 0.54 }));
    }
    if s.is_audio_media() && !live {
        glass = glass.child(
            el().key("music-dock-light")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .clip_rounded(radius)
                .child(s.music_light.rim(theme)),
        );
    }
    let placed_body = if expanded {
        body.absolute(sx, sy)
    } else {
        body.absolute(sx, sy)
            .frame_motion(Curve::Spring(island_spring))
    };
    let surface = el()
        .key("dock")
        .size(width, height(width))
        .absolute(x, y)
        .child(glass)
        .child(placed_body);

    // The subtitle move is visible on the next video frame. Give it a head
    // start before an opaque control surface can cover the bottom line.
    let dock = surface
        .transition(
            Transition::scale(0.95)
                .combined(Transition::offset(0., 14.))
                .combined(Transition::opacity()),
        )
        .transition_motion(
            Curve::Spring(Spring::new(0.38, 0.18)),
            Curve::tween_proportional(crate::FADE_OUT, Easing::EASE_IN_OUT),
        );
    if s.media.sid.is_some() {
        dock.enter_delay(delay(theme, 0.045))
            .transition_opacity_motion(
                Curve::ease_in_out(0.18),
                Curve::ease_in_out(crate::FADE_OUT),
            )
    } else {
        dock
    }
}

#[test]
fn progress_follows_the_perimeter_on_short_and_long_titles() {
    use rune::shape::Op;
    for w in [152., PILL_MAX_WIDTH] {
        let ring = outline(w, white());
        assert!(ring.drawn(0.).is_empty());
        assert_eq!(ring.drawn(1.), ring);
        for (fraction, x, y) in [
            (0.25, w - 1., PILL_HEIGHT / 2.),
            (0.50, w / 2., PILL_HEIGHT - 1.),
            (0.75, 1., PILL_HEIGHT / 2.),
        ] {
            let part = ring.drawn(fraction);
            let [Op::Stroke { points, .. }] = part.ops.as_slice() else {
                panic!("expected a single continuous stroke");
            };
            assert_eq!(points[0], [w / 2., 1.]);
            let [end_x, end_y] = *points.last().unwrap();
            assert!((end_x - x).hypot(end_y - y) < 0.1);
        }
    }
}

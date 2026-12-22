use crate::{Feedback, Panel, Player, icons::*};
use ktp_core::Command;
mod appearance;
mod equalizer;
mod home;
mod motion_icons;
mod light;
pub(crate) use light::MusicLight;
mod music;
mod music_island;
pub(crate) use music::LyricView;
mod pip;
mod update_island;
use crate::{
    island::HoverGroup,
    palette::{self, Palette},
    settings::Accent,
};
pub(crate) use music_island::{
    AUDIO_OVERLAY_H, AUDIO_OVERLAY_W, AudioIslandSnapshot, AudioOverlayState, DockAnchor,
    overlay_poll as audio_overlay_poll, overlay_view as audio_overlay_view,
};
#[cfg(test)]
pub(crate) use music_island::{AnchorX, AnchorY, resolve_anchor_and_frame};
pub(crate) use transport::{FILE_RISE, PILL_MAX_WIDTH, dock_top, width as island_width};

#[derive(Clone, Copy)]
struct Theme {
    accent: Color,
    wash: Color,
    secondary: Color,
    fg: Color,
    base: Color,
    glass: bool,
    motion: bool,
    light: bool,
    scale: f32,
}
impl Theme {
    fn new(s: &Player, cx: &mut Cx<Player>) -> Self {
        let light = !s.settings.scheme.is_dark(cx.system_dark());
        let motion = s.settings.motion;
        cx.reduced_motion(!motion);
        let glass = s.settings.glass;
        let p = match s.settings.accent {
            Accent::Video => s.adaptive.at(s.now, motion),
            Accent::Mint => Palette::default(),
            Accent::System => Palette::flat(cx.accent()),
            Accent::Custom => Palette::flat(Color::srgb(s.settings.custom)),
        };
        Theme {
            accent: palette::legible(p.accent, false),
            wash: p.wash,
            secondary: palette::legible(p.secondary, false),
            glass,
            motion,
            light,
            scale: s.settings.text_scale.factor(),
            fg: if light { ink() } else { white() },
            base: Color::srgb(if light { 0xfaf9f5 } else { 0x1e1d1b }),
        }
    }

    fn highlight(self) -> Color {
        palette::legible(self.accent, self.light)
    }

    fn font_px(self, base: f32) -> f32 {
        (base * self.scale * 2.).round() * 0.5
    }

    fn line_px(self, base: f32) -> f32 {
        (base * self.scale).round()
    }

    /// 20pt / lh 26 — page headings.
    fn ty_display(self) -> TextStyle {
        TextStyle::new(self.font_px(20.), 500.).lh(self.line_px(26.))
    }

    /// 16pt / lh 22 — dialog titles, topbar section title, empty-state heading.
    fn ty_heading(self) -> TextStyle {
        TextStyle::new(self.font_px(16.), 500.).lh(self.line_px(22.))
    }

    /// 14pt / lh 20 — primary interactive text (list titles, setting titles, tabs, flyout rows).
    fn ty_body(self) -> TextStyle {
        TextStyle::new(self.font_px(14.), 450.).lh(self.line_px(20.))
    }

    /// 14pt / lh 20 regular — plain prose & inputs.
    fn ty_body_regular(self) -> TextStyle {
        TextStyle::new(self.font_px(14.), 400.).lh(self.line_px(20.))
    }

    /// 14pt / lh 20 tabular numeral — primary live readouts.
    fn ty_body_num(self) -> TextStyle {
        tnum(self.font_px(14.), 550.).lh(self.line_px(20.))
    }

    /// 12pt / lh 17 — descriptions, footer actions, secondary labels & search fields.
    fn ty_sub(self) -> TextStyle {
        TextStyle::new(self.font_px(12.), 400.).lh(self.line_px(17.))
    }

    /// 12pt / lh 17 medium — segmented options, secondary buttons, island text.
    fn ty_sub_strong(self) -> TextStyle {
        TextStyle::new(self.font_px(12.), 450.).lh(self.line_px(17.))
    }

    /// 12pt / lh 17 tabular numeral — clocks, speeds, active values.
    fn ty_sub_num(self) -> TextStyle {
        tnum(self.font_px(12.), 550.).lh(self.line_px(17.))
    }

    /// 12pt / lh 17 regular tabular numeral — total durations & metadata.
    fn ty_sub_num_regular(self) -> TextStyle {
        tnum(self.font_px(12.), 400.).lh(self.line_px(17.))
    }

    /// 11pt / lh 15 — micro captions, search sub-labels.
    fn ty_caption(self) -> TextStyle {
        TextStyle::new(self.font_px(11.), 400.).lh(self.line_px(15.))
    }

    /// 11pt / lh 15 tabular numeral — keycaps, PiP clocks, badges, RGB channels.
    fn ty_caption_num(self) -> TextStyle {
        tnum(self.font_px(11.), 450.).lh(self.line_px(15.))
    }

    /// Gently damped layout multiplier so rows & cards breathe proportionally across scales.
    fn layout_scale(self) -> f32 {
        self.scale.clamp(0.94, 1.18)
    }

    /// Gently capped scale for floating video overlays (Dynamic Island & PiP).
    fn compact_scale(self) -> Self {
        Self {
            scale: self.scale.clamp(0.92, 1.12),
            ..self
        }
    }
}
mod transport;
use rune::{
    Align, Color, Cursor, Curve, Cx, Easing, El, ScrollSpec, Spring, SurfaceFit, TextStyle,
    Transition, Tx, col, el, icon, row, text,
};
use transport::dock;

fn tint() -> Color {
    palette::mint()
}
fn white() -> Color {
    Color::srgb(0xf3f1ec)
}
fn ink() -> Color {
    Color::srgb(0x1f1e1d)
}

fn tnum(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).features("'tnum' 1")
}

fn styled_text(value: impl Into<String>, style: TextStyle) -> El {
    text(value.into()).font(style).color(white())
}

fn clock(t: f64) -> String {
    let n = t.max(0.) as u64;
    if n < 3600 {
        format!("{:02}:{:02}", n / 60, n % 60)
    } else {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    }
}

fn speed(v: f64) -> String {
    if v.fract() == 0. {
        format!("{v:.1}×")
    } else {
        format!("{v}×")
    }
}

fn floating(surface: El, distance: f32) -> El {
    surface
        .transition(Transition::offset(0., distance).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween_proportional(0.22, Easing::ENTER),
            Curve::tween_proportional(crate::FADE_OUT, Easing::EASE_IN_OUT),
        )
}

/// Unified native-style zoom-down entrance (`scale > 1.0 -> 1.0`) for Settings and playback popups.
fn zoom_popup(surface: El, scale: f32, theme: Theme) -> El {
    if theme.motion {
        surface
            .transition(Transition::scale(scale).combined(Transition::opacity()))
            .transition_motion(
                Curve::Spring(Spring::new(0.42, 0.0)),
                Curve::tween(0.18, Easing::EASE_IN_OUT),
            )
    } else {
        surface.transition(Transition::none()).mount_whole()
    }
}

fn button(
    key: &'static str,
    title: &str,
    content: El,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    el().key(key)
        .label(title)
        .role("button")
        .help(title)
        .focusable(true)
        .focus_ring(2., 2., tint())
        .size(40., 40.)
        .center()
        .radius(11.)
        .continuous_corners()
        .cursor(Cursor::Pointer)
        .hover(white().alpha(0.115))
        .press(white().alpha(0.18))
        .press_scale(0.93)
        .press_motion(
            Curve::tween(0.07, Easing::EASE_OUT),
            Curve::tween(0.18, Easing::ENTER),
        )
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            if s.media.loaded() {
                s.reveal(tx);
            }
            f(s, tx);
        })
        .child(content)
}

fn sliding_plate(key: &'static str, rect: [f32; 4], radius: f32, fill: Color, theme: Theme) -> El {
    let plate = el()
        .key(key)
        .absolute(rect[0], rect[1])
        .size(rect[2], rect[3])
        .radius(radius)
        .continuous_corners()
        .fill(fill);
    if theme.motion {
        plate
            .frame_motion(Curve::Spring(Spring::new(0.22, 0.0)))
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.10, Easing::EASE_OUT),
                Curve::tween(0.14, Easing::EASE_OUT),
            )
    } else {
        plate.transition(Transition::none())
    }
}

enum Header {
    Home,
    Player,
    SettingsPage,
}

fn header(
    kind: Header,
    audio_mode: bool,
    minimize_to_mini: bool,
    w: f32,
    maximized: bool,
    full: bool,
    theme: Theme,
) -> El {
    let fg = if matches!(kind, Header::Player) {
        white()
    } else {
        theme.fg
    };
    let small = w < 610.;
    let side = if small { 12. } else { 22. };
    let win = if small { 36. } else { 46. };
    let mut left = row().gap(8.).center_y();
    let mut buttons = row().center_y();
    if matches!(kind, Header::SettingsPage) {
        left = left
            .child(
                button(
                    "dismiss-settings",
                    "返回  Esc",
                    icon(&RETURN, 19.).color(fg),
                    |s, tx| s.appearance(false, tx),
                )
                .transition(Transition::none())
                .hover(fg.alpha(0.09))
                .press(fg.alpha(0.15)),
            )
            .child(
                styled_text("设置", theme.ty_heading())
                    .color(fg)
                    .transition(Transition::none()),
            );
    } else if matches!(kind, Header::Home) {
        let settings = button(
            "settings",
            "设置  F2",
            icon(&SETTINGS, 19.).color(fg),
            |s, tx| s.appearance(true, tx),
        )
        .transition(Transition::none())
        .size(40., 36.)
        .radius(10.)
        .hover(fg.alpha(0.10))
        .press(fg.alpha(0.16));
        buttons = buttons
            .child(settings)
            .child(
                el().size(1., 15.)
                    .mx(10.)
                    .fill(fg.alpha(0.16))
                    .transition(Transition::none()),
            );
    } else {
        left = left.child(button(
            "home",
            "返回首页  Ctrl+W",
            icon(&RETURN, 20.).color(fg),
            Player::home,
        ));
        let pip = button(
            "pip",
            if audio_mode {
                "灵动音乐岛  P"
            } else {
                "画中画  P"
            },
            icon(if audio_mode { &MARK } else { &PIP }, 19.).color(fg),
            Player::toggle_mini,
        )
        .hover(fg.alpha(0.11));
        let settings = button(
            "settings",
            "设置  F2",
            icon(&SETTINGS, 20.).color(fg),
            |s, tx| s.appearance(true, tx),
        )
        .hover(fg.alpha(0.11));
        buttons = buttons.child(pip).child(settings).child(
            el().size(1., 15.)
                .mx(if small { 5. } else { 10. })
                .fill(fg.alpha(0.24)),
        );
    }
    if !full {
        let route_min = matches!(kind, Header::Player) && minimize_to_mini;
        buttons = buttons
            .child(
                button(
                    "min",
                    if route_min {
                        if audio_mode {
                            "最小化到灵动音乐岛"
                        } else {
                            "最小化到画中画"
                        }
                    } else {
                        "最小化"
                    },
                    icon(&MIN, 15.).color(fg),
                    move |s, tx| {
                        if route_min {
                            s.enter_mini(tx);
                        } else {
                            tx.minimize();
                        }
                    },
                )
                .w(win)
                .hover(fg.alpha(0.11)),
            )
            .child(
                button(
                    "max",
                    if maximized { "还原" } else { "最大化" },
                    icon(if maximized { &RESTORE } else { &MAX }, 15.).color(fg),
                    |_, tx| tx.toggle_maximized(),
                )
                .w(win)
                .hover(fg.alpha(0.11)),
            )
            .child(
                button("close", "关闭", icon(&CLOSE, 15.).color(fg), |_, tx| {
                    tx.close_window()
                })
                .w(win)
                .hover(Color::srgb(0xc42b32)),
            );
    }
    let bar = row()
        .key("titlebar")
        .size(w, 54.)
        .absolute(0., 0.)
        .center_y()
        .justify_between()
        .window_drag()
        .pl(side)
        .pr(4.)
        .child(left.transition(Transition::none()))
        .child(buttons.transition(Transition::none()));
    if matches!(kind, Header::Player) {
        bar
    } else {
        bar.transition(Transition::none()).mount_whole()
    }
}

fn option_row(
    accent: Color,
    row_h: f32,
    key: String,
    a11y_title: String,
    content: El,
    selected: bool,
    opt_idx: usize,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let mut opt = row()
        .key(key)
        .role("button")
        .label(a11y_title)
        .focusable(true)
        .w_full()
        .h(row_h)
        .focus_ring(1.5, 0., accent)
        .center_y()
        .px(11.)
        .gap(8.)
        .justify_between()
        .radius(9.)
        .cursor(Cursor::Pointer)
        .press_scale(0.985)
        .hover(Color::TRANSPARENT)
        .press(white().alpha(0.16))
        .on_hover_change(move |s: &mut Player, over, tx| {
            if over {
                s.hover.enter(HoverGroup::Flyout, opt_idx, tx);
            }
        })
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.panel = None;
            s.hover.clear();
            s.reveal(tx);
            f(s, tx)
        })
        .child(content);
    if selected {
        opt = opt
            .fill(accent.alpha(0.1))
            .child(icon(&CHECK, 17.).color(accent))
    }
    opt
}

fn option(
    theme: Theme,
    row_h: f32,
    max_w: f32,
    key: String,
    title: String,
    selected: bool,
    opt_idx: usize,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let fg = if selected { theme.accent } else { white() };
    let content = styled_text(
        title.clone(),
        theme.compact_scale().ty_body().features("'tnum' 1"),
    )
    .max_w(max_w)
    .truncate_fade()
    .color(fg);
    option_row(theme.accent, row_h, key, title, content, selected, opt_idx, f)
}

fn section(title: &str, h: f32, theme: Theme) -> El {
    row()
        .w_full()
        .h(h)
        .px(10.)
        .center_y()
        .child(styled_text(title, theme.compact_scale().ty_sub_strong()).color(white().alpha(0.68)))
}

fn above_dock(s: &Player, theme: Theme, w: f32, x: f32, y: f32, full: bool) -> Option<El> {
    let ct = theme.compact_scale();
    let ls = ct.layout_scale();
    let sec_h = (28. * ls).round();
    let opt_h = (35. * ls).round();
    let panel_w = (228. * ls.max(1.)).round().min(w - 16.);
    let inner_w = panel_w - 12.;
    let label_max_w = (inner_w - 42.).max(110.);
    let mut items = vec![];
    let mut option_ys = vec![];
    let mut cursor_y = 0.0_f32;
    let push_section = |items: &mut Vec<El>, cursor_y: &mut f32, title: &str| {
        items.push(section(title, sec_h, ct));
        *cursor_y += sec_h;
    };
    let push_opt = |items: &mut Vec<El>, option_ys: &mut Vec<f32>, cursor_y: &mut f32, el: El| {
        option_ys.push(*cursor_y);
        items.push(el);
        *cursor_y += opt_h;
    };
    match s.panel {
        Some(Panel::Speed) => {
            push_section(&mut items, &mut cursor_y, "播放速度");
            for rate in [0.5, 0.75, 1., 1.25, 1.5, 2.] {
                let idx = option_ys.len();
                let item = option(
                    ct,
                    opt_h,
                    label_max_w,
                    format!("speed-{rate}"),
                    speed(rate),
                    s.media.speed == rate,
                    idx,
                    move |s, tx| s.set_speed(rate, tx),
                );
                push_opt(&mut items, &mut option_ys, &mut cursor_y, item);
            }
        }
        Some(Panel::Chapters) => {
            if !s.queue.items.is_empty() {
                let heading = match &s.queue.label {
                    Some(name) => format!("播放队列 · {name}"),
                    None => "播放队列".into(),
                };
                push_section(&mut items, &mut cursor_y, &heading);
                let order_idx = option_ys.len();
                let order_label = format!("播放顺序 · {}", s.settings.play_order.label());
                let order_row_content = row()
                    .gap(8.)
                    .center_y()
                    .child(motion_icons::order_icon(
                        s.settings.play_order,
                        false,
                        theme.accent,
                        16.,
                        theme,
                    ))
                    .child(
                        styled_text(order_label.clone(), ct.ty_sub_strong())
                            .color(white())
                            .max_w((label_max_w - 24.).max(90.))
                            .truncate_fade(),
                    );
                let order_item = option_row(
                    theme.accent,
                    opt_h,
                    "queue-order".into(),
                    order_label,
                    order_row_content,
                    false,
                    order_idx,
                    Player::cycle_play_order,
                );
                push_opt(&mut items, &mut option_ys, &mut cursor_y, order_item);

                for (i, path) in s.queue.items.iter().enumerate() {
                    let selected = i == s.queue.index;
                    let title = crate::library::file_label(path);
                    let idx = option_ys.len();
                    let item = option(
                        ct,
                        opt_h,
                        label_max_w,
                        format!("queue-{i}"),
                        title,
                        selected,
                        idx,
                        move |s, tx| s.open_queue_index(i, None, tx),
                    );
                    push_opt(&mut items, &mut option_ys, &mut cursor_y, item);
                }
            }
            if !s.media.chapters.is_empty() || s.queue.items.is_empty() {
                push_section(&mut items, &mut cursor_y, "章节");
                let current = s
                    .media
                    .chapters
                    .iter()
                    .rposition(|c| c.start <= s.media.time);
                let time_style = ct.ty_sub_num_regular();
                let time_w = rune::text::advance(
                    if s.media.duration >= 3600. {
                        "0:00:00"
                    } else {
                        "00:00"
                    },
                    time_style,
                )
                .ceil()
                    + 2.;
                for (i, c) in s.media.chapters.iter().enumerate() {
                    let start = c.start;
                    let selected = Some(i) == current;
                    let stamp = clock(start);
                    let fg = if selected { theme.accent } else { white() };
                    let row_content = row()
                        .gap(10.)
                        .center_y()
                        .child(row().w(time_w).h(18.).center_y().child(
                            styled_text(stamp.clone(), time_style).color(if selected {
                                theme.accent.alpha(0.86)
                            } else {
                                white().alpha(0.58)
                            }),
                        ))
                        .child(
                            styled_text(c.name.clone(), ct.ty_body())
                                .max_w((inner_w - 50. - time_w).max(60.))
                                .truncate_fade()
                                .color(fg),
                        );
                    let idx = option_ys.len();
                    let item = option_row(
                        theme.accent,
                        opt_h,
                        format!("chap-{i}"),
                        format!("{stamp} {}", c.name),
                        row_content,
                        selected,
                        idx,
                        move |s, _| s.seek(start, true),
                    );
                    push_opt(&mut items, &mut option_ys, &mut cursor_y, item);
                }
                if s.media.chapters.is_empty() {
                    push_section(&mut items, &mut cursor_y, "这部影片没有章节标记");
                }
            }
            let idx = option_ys.len();
            let switch = option(
                ct,
                opt_h,
                label_max_w,
                "switch-playlist".into(),
                "切换播放列表…".into(),
                false,
                idx,
                Player::open_playlist_picker,
            );
            push_opt(&mut items, &mut option_ys, &mut cursor_y, switch);
        }
        Some(Panel::Tracks) => {
            push_section(&mut items, &mut cursor_y, "字幕");
            let idx = option_ys.len();
            let off = option(
                ct,
                opt_h,
                label_max_w,
                "off".into(),
                "关闭字幕".into(),
                s.media.sid.is_none(),
                idx,
                |s, _| s.send(Command::SelectSubtitle(None)),
            );
            push_opt(&mut items, &mut option_ys, &mut cursor_y, off);
            for audio in [false, true] {
                if audio {
                    if !s.media.tracks.iter().any(|t| t.audio) {
                        continue;
                    }
                    push_section(&mut items, &mut cursor_y, "音轨");
                }
                let key = if audio { "aid" } else { "sid" };
                for tr in s.media.tracks.iter().filter(|t| t.audio == audio) {
                    let active = if audio {
                        Some(tr.id) == s.media.aid
                    } else {
                        Some(tr.id) == s.media.sid
                    };
                    let id = tr.id;
                    let idx = option_ys.len();
                    let item = option(
                        ct,
                        opt_h,
                        label_max_w,
                        format!("{key}-{id}"),
                        tr.title.clone(),
                        active,
                        idx,
                        move |s, _| {
                            s.send(if audio {
                                Command::SelectAudio(id)
                            } else {
                                Command::SelectSubtitle(Some(id))
                            })
                        },
                    );
                    push_opt(&mut items, &mut option_ys, &mut cursor_y, item);
                }
                if !audio {
                    let idx = option_ys.len();
                    let ext = option(
                        ct,
                        opt_h,
                        label_max_w,
                        "external".into(),
                        "加载外挂字幕…".into(),
                        false,
                        idx,
                        |s, tx| s.browse(true, tx),
                    );
                    push_opt(&mut items, &mut option_ys, &mut cursor_y, ext);
                }
            }
        }
        Some(Panel::Equalizer) => {
            if !s.island.expanded {
                return None;
            }
            return Some(equalizer::flyout(s, theme, w, x, y));
        }
        // The file capsule morphs smoothly upward into an info window above the dock.
        Some(Panel::Info) => {
            if !s.island.expanded {
                return None;
            }
            return Some(transport::file_capsule(s, theme, w, x, y, full));
        }
        None => {
            if !s.island.expanded
                || s.scrub.is_some()
                || (s.seek_hover.is_some() && !transport::has_expanded_live_activity(s, w))
            {
                return None;
            }
            return Some(transport::file_capsule(s, theme, w, x, y, full));
        }
    }
    let h = (cursor_y + 12.).min(y - 22.);
    let pos = match s.panel {
        Some(Panel::Chapters) if w < transport::COMPACT => (x, y - h - 10.),
        _ => (x + w - panel_w, y - h - 9.),
    };
    let mut content = el()
        .size(inner_w, cursor_y)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::Flyout, tx);
            }
        });
    if let Some(opt_y) = s
        .hover
        .index(HoverGroup::Flyout)
        .and_then(|i| option_ys.get(i).copied())
    {
        content = content.child(sliding_plate(
            "flyout-hover",
            [0., opt_y, inner_w, opt_h],
            9.,
            white().alpha(0.11),
            theme,
        ));
    }
    content = content.child(col().key("flyout-items").w_full().children(items));
    let menu = transport::glass_surface(col(), theme)
        .key("flyout")
        .size(panel_w, h)
        .absolute(pos.0, pos.1)
        .radius(16.)
        .continuous_corners()
        .padding(6.)
        .on_press(|_: &mut Player| {})
        .child(
            col()
                .w_full()
                .h(h - 12.)
                .scroll(ScrollSpec::default())
                .child(content),
        );
    Some(zoom_popup(menu, 1.045, theme))
}

pub fn view(s: &Player, cx: &mut Cx<Player>) -> El {
    cx.press_on_return();
    cx.keyboard_focus_only();
    let (w, h) = cx.window_size();
    let full = cx.is_full_screen();
    let theme = Theme::new(s, cx);
    let bg = if s.media.file.is_some() {
        Color::BLACK
    } else if cx.window_backdrop().is_active() && theme.glass {
        theme.base.alpha(0.80)
    } else {
        theme.base
    };
    let mut root = el()
        .key("window")
        .size(w, h)
        .fill(bg)
        .hover_motion_within(
            Curve::tween(0.12, Easing::EASE_OUT),
            Curve::tween(0.18, Easing::EASE_OUT),
        )
        .on_drop_hover(|s: &mut Player, over, _| {
            s.dragging = over && !s.preferences;
        })
        .on_drop_files(|s: &mut Player, paths, tx| {
            if !s.preferences
                && let Some(file) = paths.first()
            {
                s.open(file.clone(), tx)
            }
        });
    if s.media.file.is_none() {
        if s.settings.motion
            && let Some(frame) = &s.return_frame
            && frame.opacity(s.now) > 0.
        {
            root = root.child(
                el().key("return-frame")
                    .absolute(0., 0.)
                    .size(w, h)
                    .fill(Color::BLACK)
                    .native_surface(&frame.picture, SurfaceFit::Fit)
                    .transition(Transition::none())
                    .opacity(frame.opacity(s.now)),
            );
        }
        let (page, kind) = if s.preferences {
            (appearance::view(s, w, h, theme), Header::SettingsPage)
        } else {
            (home::view(s, w, h, theme), Header::Home)
        };
        root = root.child(page).child(header(
            kind,
            false,
            false,
            w,
            cx.is_maximized(),
            full,
            theme,
        ));
    } else if s.is_audio_island() {
        root = root
            .fill(Color::TRANSPARENT)
            .child(music_island::view(s, w, h, theme));
    } else {
        if !s.preferences && !s.playlist_picker {
            root = root
                .on_pointer_move_local(Player::pointer_move)
                .on_wheel(Player::wheel);
        }
        let audio = s.is_audio_media() && !s.pip;
        let mut screen = el()
            .key("screen")
            .size(w, h)
            .absolute(0., 0.)
            .transition(Transition::none())
            .on_layout_tx(|s: &mut Player, [_, _, width, height], tx| {
                if let Some(video) = &s.video {
                    video.resize(width * tx.scale(), height * tx.scale());
                }
                if s.viewport != Some((width, height)) {
                    s.viewport = Some((width, height));
                    if s.controls.visible() {
                        s.position_captions();
                    }
                }
                tx.live_only();
            })
            .cursor(if s.controls.visible() || s.preferences || s.playlist_picker {
                Cursor::Default
            } else {
                Cursor::Hidden
            });
        screen = if audio {
            screen.child(music::view(s, w, h, theme))
        } else {
            screen.native_surface(&s.surface, SurfaceFit::Fit)
        };
        screen = if s.pip {
            // In PiP, drag anywhere on the video to move the floating window, single-click to
            // toggle the PiP Dynamic Island, or double-click to return to the main window.
            screen.on_drag(|s: &mut Player, d: &mut rune::Drag, tx| match d.phase {
                rune::Phase::Down => {
                    d.data = 0.;
                    if d.clicks >= 2 {
                        d.data = 1.;
                        s.exit_pip(tx);
                    }
                }
                rune::Phase::Move => {
                    if d.data == 0. && d.dx.hypot(d.dy) >= 4. {
                        d.data = 1.;
                        tx.drag_window();
                    }
                }
                rune::Phase::Up => {
                    if !d.cancelled() && d.data == 0. && d.clicks == 1 {
                        s.screen_press(tx);
                    }
                }
            })
        } else {
            screen
                .on_background_press(Player::screen_press)
                .on_double_press(|s: &mut Player, tx: &mut Tx| {
                    s.reveal(tx);
                    tx.toggle_full_screen();
                })
        };
        root = root.child(screen);
        if s.pip {
            root = root.child(pip::view(s, w, h, theme));
        } else if s.preferences {
            root = root.child(appearance::dialog(s, w, h, theme));
        } else if s.playlist_picker {
            root = root.child(home::picker_overlay(s, w, h, theme));
        } else {
            if s.controls.visible() && !full && !s.island.quiet_chrome {
                root = root
                    .child(
                        el().key("shade")
                            .size(w, h.min(112.))
                            .absolute(0., 0.)
                            .transition_motion(
                                Curve::tween(0.2, Easing::ENTER),
                                Curve::ease_in_out(crate::FADE_OUT),
                            )
                            .gradient(Color::srgb(0x030609).alpha(0.69), Color::TRANSPARENT),
                    )
                    .child(floating(
                        header(
                            Header::Player,
                            s.is_audio_media(),
                            s.settings.minimize_to_mini,
                            w,
                            cx.is_maximized(),
                            full,
                            theme,
                        ),
                        -9.,
                    ));
            }
            let switching_track = matches!(s.toast, Some((Feedback::Track { .. }, _)));
            let dock_visible = s.controls.visible() || audio;
            if (s.media.loaded() || switching_track) && dock_visible {
                let width = transport::width(w);
                let x = (w - width) / 2.;
                let y = dock_top(w, h);
                root = root.child(dock(s, width, x, y, full, theme));
                if s.controls.visible()
                    && let Some(overlay) = above_dock(s, theme, width, x, y, full)
                {
                    root = root.child(overlay);
                }
            } else if !s.media.loaded() {
                root = root.child(
                    el().key("loading")
                        .size(w, 48.)
                        .absolute(0., (h - 48.) / 2.)
                        .center()
                        .child(styled_text(if audio { "正在打开音频…" } else { "正在打开视频…" }, theme.ty_body())),
                );
            }
        }
    }

    if s.playlist_modal.is_some() {
        root = root.child(home::playlist_modal(s, w, h, theme));
    }

    let allow_update_island = !s.pip
        && !s.is_audio_island()
        && !full
        && (s.media.file.is_none() || s.controls.visible() || s.preferences || s.updater.expanded);
    if allow_update_island
        && let Some((scrim, island)) = update_island::view(s, w, h, theme)
    {
        if let Some(scrim) = scrim {
            root = root.child(scrim);
        }
        root = root.child(island);
    }

    if let Some((feedback, _)) = &s.toast {
        root = root.child(feedback_view(feedback, w, h, s.media.file.is_some(), theme));
    }
    root
}

fn feedback_view(feedback: &Feedback, w: f32, h: f32, playing: bool, theme: Theme) -> El {
    let Feedback::Message(msg) = feedback else {
        return el();
    };
    let toast = el()
        .key("toast")
        .size(w, 42.)
        .absolute(0., (h * 0.155).max(56.))
        .center()
        .child(
            el().px(16.)
                .h(38.)
                .center()
                .fill(Color::srgb(0x141518).alpha(0.76))
                .radius(12.)
                .border(1., white().alpha(0.14))
                .shadow(5., 16., Color::BLACK.alpha(0.24))
                .child(
                    styled_text(msg, theme.compact_scale().ty_body())
                        .max_w(w - 52.)
                        .truncate_fade(),
                ),
        );
    if playing {
        zoom_popup(toast, 1.04, theme)
    } else {
        floating(toast, -6.)
    }
}

pub(crate) fn pip_subtitle_position(h: f32, _expanded: bool) -> u8 {
    // The PiP Dynamic Island stays a single-row 32–34pt height in both states,
    // so subtitles stay comfortably low and never bounce vertically on hover.
    (100. * (h - 54.) / h).clamp(62., 88.) as u8
}

pub(crate) fn subtitle_position(w: f32, h: f32, expanded: bool) -> u8 {
    // mpv's sub-pos is a percentage of the video output height. The dock's
    // height is in window points and takes a larger fraction in a small window.
    // When collapsed, only the 36pt mini capsule is visible, so keep subtitles
    // closer to their resting position instead of jumping above the full dock.
    if expanded {
        (100. * (dock_top(w, h) - FILE_RISE - 10.) / h).clamp(45., 88.) as u8
    } else {
        (100. * (transport::mini_top(w, h) - 10.) / h).clamp(55., 92.) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, Runtime};

    fn fixture(size: (f32, f32)) -> Runtime<Player> {
        let mut s = Player::new(None);
        s.media.phase = ktp_core::Phase::Playing;
        s.media.duration = 56.;
        s.media.time = 21.;
        s.media.file = Some(std::path::Path::new("video.mkv").into());
        s.media.tracks = vec![ktp_core::Track {
            id: 3,
            title: "中英双语".into(),
            audio: false,
        }]
        .into();
        window(s, size)
    }

    fn window(s: Player, size: (f32, f32)) -> Runtime<Player> {
        let mut rt = Runtime::with_text(
            s,
            view,
            size,
            Env {
                system_dark: true,
                scale: 1.25,
            },
            rune::text::TextSystem::new(crate::system_font::FONTS, crate::system_font::families()),
        );
        rt.on_key = Some(Player::key);
        rt.poll = Some(Player::poll);
        rt.set_tab_visits_controls(true);
        rt.frame(0.);
        rt
    }
    fn tap(rt: &mut Runtime<Player>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
    }

    #[test]
    fn home_has_one_open_action_and_no_video() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = window(Player::new(None), size);
            assert!(rt.state.media.file.is_none() && rt.state.engine.is_none());
            for key in ["file-info", "screen", "dock", "open", "home", "loading", "shortcuts"] {
                assert!(rt.find(key).is_none(), "unexpected {key} on home");
            }
            tap(&mut rt, "welcome-open-video");
            assert!(rt.file_dialog().is_some());
            rt.resolve_file_dialog(None).unwrap();
            rt.frame(0.2);
            assert!(rt.state.media.file.is_none() && rt.file_dialog().is_none());
            // F1 opens the full-page Settings on the Help tab directly.
            rt.key(Key::Function(1).into());
            rt.frame(0.2);
            assert!(
                rt.state.preferences
                    && rt.state.settings_tab == crate::SettingsTab::Help
                    && rt.find("settings-page").is_some()
                    && rt.find("settings-search").is_some()
                    && rt.find("key-guide").is_some()
            );
            rt.key(Key::Escape.into());
            rt.frame(0.3);
            assert!(!rt.state.preferences && rt.find("key-guide").is_none());
            rt.key(Key::Command('o').into());
            rt.frame(0.4);
            assert!(rt.file_dialog().is_some());
        }
    }

    #[test]
    fn home_search_filters_the_visible_source_and_opens_the_original_item() {
        for size in [(992., 558.), (400., 280.)] {
            let mut s = Player::new(None);
            s.ready = true;
            let clip = std::path::Path::new("潮汐 · 第十二集.MKV");
            s.library.record_recent(clip, 10., 76.);
            s.library
                .record_recent(std::path::Path::new("Intro.mp4"), 2., 30.);
            let mut rt = window(s, size);
            rt.window_focus(true);
            let search = rt.find("home-search").unwrap();
            assert!(search.1 < rt.find("recent-0").unwrap().1);
            let frame = |key: &str| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [_, y, _, height] = frame("home-list");
            let [_, bottom_row, _, row_height] = frame("recent-1");
            assert!(bottom_row + row_height <= y + height);
            rt.key(Key::Command('f').into());
            rt.frame(0.1);
            rt.key(Key::Text("潮汐  .mkv".into()).into());
            rt.frame(0.3);
            assert_eq!(rt.find("home-search").unwrap().1, search.1);
            assert!(rt.find("recent-0").is_none() && rt.find("recent-1").is_some());
            assert!(rt.find("clear-recent").is_none());
            rt.key(Key::Text("x".into()).into());
            rt.frame(0.1);
            assert!(rt.find("home-no-results").is_some());
            rt.key(Key::Enter.into());
            rt.frame(0.1);
            assert!(rt.state.media.file.is_none());
            rt.key(Key::Escape.into());
            rt.frame(0.1);
            assert!(rt.state.home_search.text.is_empty() && rt.find("recent-0").is_some());
            tap(&mut rt, "home-search");
            rt.key(Key::Text("十二".into()).into());
            rt.frame(0.1);
            rt.key(Key::Enter.into());
            rt.frame(0.2);
            assert_eq!(rt.state.media.file.as_deref(), Some(clip));
            assert_eq!(rt.state.queue.index, 1);
            assert_eq!(rt.state.queue.items.len(), 2);
            assert!(rt.state.home_search.text.is_empty());
        }
    }

    #[test]
    fn home_toolbar_fills_row_and_keeps_a_square_icon_and_folder_menu() {
        for size in [(400., 280.), (454., 550.), (992., 558.)] {
            let mut s = Player::new(None);
            s.library
                .record_recent(std::path::Path::new("Sample.mp4"), 4., 60.);
            let mut rt = window(s, size);
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [x, _, w, _] = rect("home-toolbar");
            let [left, y, a, h] = rect("tab-recent");
            let [center, _, b, _] = rect("playlist-tab");
            let [open, top, side, height] = rect("pick-file");
            let [search_x, _, search_w, _] = rect("home-search-box");
            assert_eq!(side, height);
            assert_eq!(h, height);
            assert_eq!(top, y);
            assert!(
                (left - search_x).abs() < 0.5,
                "toolbar left ({left}) != search left ({search_x})"
            );
            assert!(
                (open + side - (search_x + search_w)).abs() < 0.5,
                "toolbar right ({}) != search right ({})",
                open + side,
                search_x + search_w
            );
            assert!((a - b).abs() <= 1.0, "tabs must be 50/50 split: {a} vs {b}");
            assert!((left - x - (x + w - open - side)).abs() < 1.);
            assert!((0.0..=8.1).contains(&(center - left - a)));
            assert!((0.0..=8.1).contains(&(open - center - b)));
            assert!(
                !elements
                    .iter()
                    .any(|e| e.text.as_deref() == Some("打开视频"))
            );

            tap(&mut rt, "source-caret");
            rt.frame(0.4);
            assert!(rt.find("source-add-playlist").is_some());
            rt.key(Key::Escape.into());
            rt.frame(0.4);
            assert!(!rt.state.source_menu);
            tap(&mut rt, "source-caret");
            rt.frame(0.4);
            tap(&mut rt, "source-add-playlist");
            rt.frame(0.3);
            assert!(rt.find("playlist-modal").is_some());
            assert!(!rt.state.source_menu);
            rt.key(Key::Escape.into());
            rt.frame(0.3);
            assert!(rt.find("playlist-modal").is_none());
        }
    }

    #[test]
    fn home_empty_welcome_page_shows_brand_actions_and_full_backdrop() {
        let mut rt = window(Player::new(None), (992., 558.));
        assert!(rt.find("home-backdrop").is_some());
        assert!(rt.find("home-brand-logo").is_some());
        assert!(rt.find("home-empty").is_some());
        assert!(rt.find("home-toolbar").is_none());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Player Land")),
            "expected Player Land welcome headline"
        );
        assert!(rt.find("welcome-new-playlist").is_some());
        assert!(rt.find("welcome-open-video").is_some());
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let new_pl_r = rect_of(&rt, "welcome-new-playlist");
        let open_r = rect_of(&rt, "welcome-open-video");
        assert!(
            (new_pl_r[2] - open_r[2]).abs() <= 0.5 && (new_pl_r[3] - open_r[3]).abs() <= 0.5,
            "welcome action buttons must match 50/50 in size: {new_pl_r:?} vs {open_r:?}"
        );

        // Clicking "新建播放列表" opens the playlist creation modal.
        tap(&mut rt, "welcome-new-playlist");
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_none());

        // Clicking "打开文件" opens the media file dialog.
        tap(&mut rt, "welcome-open-video");
        assert!(rt.file_dialog().is_some());
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(0.2);

        // Populating recent history switches to the list card; clicking "清空记录" returns to Welcome!
        rt.update(|s, tx| {
            s.library
                .record_recent(std::path::Path::new("WelcomeDemo.mp4"), 8., 90.);
            tx.instant();
        });
        rt.frame(0.2);
        assert!(rt.find("home-backdrop").is_some());
        assert!(rt.find("home-toolbar").is_some());
        assert!(rt.find("recent-0").is_some());
        tap(&mut rt, "clear-recent");
        rt.frame(0.3);
        assert!(rt.find("welcome-new-playlist").is_some());
        assert!(rt.find("welcome-open-video").is_some());
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let new_pl_r = rect_of(&rt, "welcome-new-playlist");
        let open_r = rect_of(&rt, "welcome-open-video");
        assert!(
            (new_pl_r[2] - open_r[2]).abs() <= 0.5 && (new_pl_r[3] - open_r[3]).abs() <= 0.5,
            "welcome action buttons must match 50/50 in size: {new_pl_r:?} vs {open_r:?}"
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Player Land"))
        );
    }

    #[test]
    fn first_tab_reaches_the_open_button() {
        // On populated Home, the first Tab reaches the toolbar Open button directly.
        let mut s = Player::new(None);
        s.library
            .record_recent(std::path::Path::new("Sample.mp4"), 3., 60.);
        let mut rt = window(s, (992., 558.));
        rt.window_focus(true);
        rt.key(Key::Tab.into());
        rt.frame(0.1);
        assert!(rt.has_focus());
        rt.key(Key::Enter.into());
        rt.frame(0.2);
        assert!(rt.file_dialog().is_some());
    }

    #[test]
    fn drag_feedback_clears_on_leave_and_unattached_subtitle() {
        let mut rt = window(Player::new(None), (400., 280.));
        let point = Some((155., 119.));
        let file = std::path::PathBuf::from("subtitles.srt");
        rt.drag_files(vec![file.clone()], point);
        rt.frame(0.1);
        assert!(rt.state.dragging && rt.find("drop-highlight").is_some());
        rt.drag_files_leave();
        rt.frame(0.2);
        assert!(!rt.state.dragging);
        rt.drop_files(vec![file], point);
        rt.frame(0.3);
        assert!(rt.state.toast.is_some() && rt.state.media.file.is_none());
        assert!(rt.state.engine.is_none() && !rt.state.dragging);
    }

    #[test]
    fn back_clears_current_media_and_playback_inputs() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = fixture(size);
            tap(&mut rt, "home");
            assert!(rt.find("pick-file").is_some());
            assert!(rt.find("screen").is_none() && rt.find("dock").is_none());
            assert!(
                rt.state.media.file.is_none()
                    && !rt.state.media.loaded()
                    && rt.state.media.tracks.is_empty()
            );
            rt.key(Key::Text("s".into()).into());
            rt.frame(0.2);
            assert!(rt.state.panel.is_none());
        }
    }
    #[test]
    fn choose_track_and_speed() {
        for size in [(992., 558.), (424., 304.)] {
            let mut rt = fixture(size);
            tap(&mut rt, "subs");
            assert!(rt.state.panel == Some(Panel::Tracks));
            tap(&mut rt, "sid-3");
            assert!(rt.state.panel.is_none());
            tap(&mut rt, "speed");
            assert!(rt.state.panel == Some(Panel::Speed));
            tap(&mut rt, "speed-1.25");
            assert!(rt.state.panel.is_none());
            tap(&mut rt, "chapters");
            assert!(rt.state.panel == Some(Panel::Chapters));
        }
    }
    #[test]
    fn progress_and_volume_have_independent_hit_areas() {
        let mut rt = fixture((992., 558.));
        let (x, y) = rt.find("seek").unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.1);
        assert!((rt.state.scrub.unwrap().time - 28.).abs() < 0.15);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert!(rt.state.scrub.is_none());
        // Click the collapsed volume pill to expand it, then drag/tap the slider.
        tap(&mut rt, "volume-pill");
        rt.frame(0.45);
        tap(&mut rt, "volume");
        assert!((rt.state.media.volume - 50.).abs() <= 2.);
    }

    #[test]
    fn idle_on_the_bar_hides_until_a_real_move() {
        for full in [false, true] {
            let mut rt = fixture((992., 558.));
            rt.set_full_screen(full);
            rt.frame(0.2);
            let (x, y) = rt.find("seek").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.01);
            assert!(rt.find("preview").is_some());
            rt.frame(2.);
            assert!(rt.find("dock").is_some());
            rt.pointer_move(x, y);
            rt.frame(0.6);
            rt.frame(0.3);
            assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
            assert!(rt.state.seek_hover.is_none());
            assert_eq!(rt.cursor(), Cursor::Hidden);
            rt.pointer_move(x + 1., y - 1.);
            rt.frame(0.1);
            assert!(rt.find("dock").is_none());
            rt.pointer_move(x + 10., y - 32.);
            rt.frame(0.01);
            assert!(rt.find("dock").is_some());
            assert_eq!(rt.find("titlebar").is_some(), !full);
            assert_ne!(rt.cursor(), Cursor::Hidden);
        }
    }

    #[test]
    fn single_press_toggles_overlays_even_when_paused_and_double_requests_full_screen() {
        let mut rt = fixture((400., 280.));
        rt.state.media.phase = ktp_core::Phase::Paused;
        rt.frame(5.);
        assert!(rt.find("dock").is_some());
        tap(&mut rt, "screen");
        rt.frame(0.7);
        assert!(rt.find("dock").is_none());
        assert!(rt.take_full_screen_request().is_none());
        tap(&mut rt, "screen");
        rt.frame(0.7);
        assert!(rt.find("dock").is_some());
        tap(&mut rt, "screen");
        tap(&mut rt, "screen");
        assert!(rt.take_full_screen_request().is_some());
        assert!(rt.find("dock").is_some());
    }

    #[test]
    fn reversing_a_fade_cancels_the_subtitle_move_and_restores_hit_targets() {
        let mut rt = fixture((992., 558.));
        tap(&mut rt, "screen");
        assert!(matches!(rt.state.controls, crate::Controls::Leaving { .. }));
        rt.pointer_move(532., 290.);
        rt.frame(0.03);
        rt.frame(0.4);
        assert!(rt.state.controls.visible() && rt.find("mini").is_some());
        rt.pointer_move(550., 520.);
        rt.frame(0.4);
        tap(&mut rt, "subs");
        assert!(rt.state.panel == Some(Panel::Tracks));
        tap(&mut rt, "screen");
        assert!(rt.state.controls.visible() && rt.state.panel.is_none());
        rt.frame(3.);
        rt.frame(0.25);
        assert!(matches!(rt.state.controls, crate::Controls::Hidden));
    }

    #[test]
    fn play_feedback_stays_on_the_collapsed_island_and_never_duplicates_expanded_dock() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| s.feedback(Feedback::Paused, 0.56, tx));
        rt.set_full_screen(true);
        rt.frame(0.1);
        // Expanded dock already shows the center Play/Pause morph button: no duplicate pause pill above.
        assert!(rt.find("paused").is_none());
        assert!(rt.find("filename").is_some());
        // Collapsed mini island shows the play/pause status icon on the left of all text,
        // and briefly shows live play/pause feedback on state changes.
        rt.pointer_move(496., 270.);
        rt.frame(0.1);
        rt.frame(0.45);
        rt.frame(0.15);
        assert!(rt.find("mini").is_some() && rt.find("mini-status").is_some());
        let elements = rt.elements();
        let status = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("mini-status"))
            .unwrap()
            .rect;
        let name = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("mini-name"))
            .unwrap()
            .rect;
        assert!(
            status[0] + status[2] <= name[0],
            "mini-status should sit to the left of mini-name: {status:?} vs {name:?}"
        );
        rt.update(|s, tx| s.feedback(Feedback::Playing, 0.56, tx));
        rt.frame(0.15);
        assert!(rt.find("playing").is_some() && rt.find("mini").is_some());
        tap(&mut rt, "screen");
        assert!(!rt.state.controls.visible() && rt.state.toast.is_none());
    }

    #[test]
    fn holds_and_menus_suspend_idle_until_released() {
        let mut rt = fixture((992., 558.));
        for key in ["seek", "volume"] {
            rt.pointer_move(460., 513.);
            rt.frame(0.36);
            if key == "volume" {
                tap(&mut rt, "volume-pill");
                rt.frame(0.45);
            }
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.frame(0.05);
            rt.pointer_move(x - 16., y - 82.);
            rt.frame(0.05);
            rt.frame(4.);
            assert!(rt.find(key).is_some(), "hidden during {key} drag");
            rt.pointer_up(x - 16., y - 82.);
            rt.frame(0.05);
            assert!(rt.state.scrub.is_none() && !rt.state.adjusting_volume);
            rt.frame(1.);
            assert!(rt.find("dock").is_some());
        }
        rt.pointer_move(420., 530.);
        rt.frame(0.36);
        tap(&mut rt, "speed");
        rt.frame(4.);
        assert!(rt.find("flyout").is_some());
        tap(&mut rt, "screen");
        assert!(rt.state.panel.is_none() && rt.find("dock").is_some());
        rt.frame(3.);
        assert!(rt.find("dock").is_none());
    }

    #[test]
    fn tab_can_recover_hidden_playback_controls() {
        let mut rt = fixture((992., 558.));
        rt.window_focus(true);
        rt.frame(3.);
        assert!(rt.find("dock").is_none());
        rt.key(Key::Tab.into());
        rt.frame(0.1);
        assert!(rt.has_focus() && rt.find("play").is_some());
        rt.frame(4.);
        assert!(rt.find("dock").is_some());
    }
    #[test]
    fn capsule_removes_transport_targets_until_the_pointer_returns() {
        for (w, h) in [(400., 280.), (992., 558.), (1920., 1080.)] {
            let mut rt = fixture((w, h));
            let play = rt.find("play").unwrap();
            rt.pointer_move(w / 2., h / 2.);
            rt.frame(0.1);
            assert!(rt.find("seek").is_some());
            rt.frame(0.5);
            assert!(rt.find("mini").is_some() && rt.find("mini-progress").is_some());
            for key in [
                "seek",
                "back",
                "play",
                "next",
                "filename",
                "file-info",
                "open",
            ] {
                assert!(
                    rt.find(key).is_none(),
                    "{key} remained active in the capsule"
                );
            }
            rt.pointer_move(w / 2., h - 28.);
            rt.frame(0.1);
            assert_eq!(rt.find("play"), Some(play));
            assert!(rt.find("seek").is_some());
            rt.pointer_move(w / 2., 58.);
            rt.frame(0.1);
            rt.pointer_move(w / 2., h - 28.);
            rt.frame(0.4);
            assert!(rt.find("seek").is_some());
        }
    }

    #[test]
    fn capsule_reserves_the_clock_and_only_shortens_the_filename() {
        let mut rt = fixture((400., 280.));
        let title = "潮汐之外 · 海岸观测记录 第十二集 4K HEVC 中文字幕";
        rt.state.media.file =
            Some(std::path::PathBuf::from(format!("C:/Videos/{title}.mkv")).into());
        rt.state.media.time = 3723.;
        rt.state.media.duration = 7200.;
        rt.pointer_move(200., 110.);
        rt.frame(0.45);
        rt.frame(0.45);
        let elements = rt.elements();
        let by_key = |key: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
        };
        let name = by_key("mini-name");
        let stamp = by_key("mini-time");
        assert_eq!(name.text, Some(format!("{title}.mkv")));
        assert_eq!(stamp.text.as_deref(), Some("1:02:03"));
        assert!(name.rect[0] + name.rect[2] + 42. <= stamp.rect[0]);
        let [x, _, w, h] = by_key("mini").rect;
        assert!(w <= 248. && h <= 36. && stamp.rect[0] + stamp.rect[2] < x + w);
        rt.key(Key::Right.into());
        rt.frame(0.2);
        // Live jump telemetry is displayed directly on the mini island.
        assert!(rt.find("level").is_some() && rt.find("mini").is_some());
        rt.frame(1.1);
        assert!(rt.find("mini-name").is_some());
        rt.update(|s, _| s.media.duration = 0.);
        rt.frame(0.1);
        assert!(rt.find("mini-progress").is_none() && rt.find("mini-time").is_some());
        tap(&mut rt, "mini");
        assert!(rt.find("play").is_some() && rt.find("mini").is_none());
    }

    #[test]
    fn short_capsule_grows_with_the_title_without_changing_the_gap() {
        let mut rt = fixture((992., 558.));
        rt.state.media.phase = ktp_core::Phase::Paused;
        rt.pointer_move(496., 270.);
        rt.frame(0.5);
        let mut last_width = 0.;
        for file in ["A.mp4", "OpenAI V4 - 4K.mp4", "OpenAI V4 - 4K 完整版.mp4"] {
            rt.update(|s, _| s.media.file = Some(std::path::Path::new(file).into()));
            rt.frame(0.4);
            rt.frame(0.4);
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [left, _, name_w, _] = rect("mini-name");
            let gap = rect("mini-time")[0] - left - name_w;
            assert!((42.0..=50.0).contains(&gap), "{file} gap {gap}");
            let width = rect("mini")[2];
            assert!(width > last_width);
            last_width = width;
        }
    }

    #[test]
    fn file_details_animate_only_when_motion_is_enabled() {
        for enabled in [true, false] {
            let mut rt = fixture((992., 558.));
            rt.update(|s, _| {
                s.settings.motion = enabled;
                s.media.video = Some(ktp_core::VideoInfo {
                    width: 1920,
                    height: 1080,
                    codec: "H264".into(),
                    fps: Some(24.),
                    decoder: Some("d3d11va".into()),
                });
            });
            rt.frame(0.4);
            let rect = |rt: &Runtime<Player>| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some("file-capsule"))
                    .unwrap()
                    .rect
            };
            let before = rect(&rt);
            let (x, y) = rt.find("file-info").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.01);
            if !enabled {
                // With motion disabled, the window surface and its content land together with no delay.
                assert!(rt.find("info-window").is_some());
            }
            rt.frame(0.08);
            let during = rect(&rt);
            rt.frame(1.1);
            let after = rect(&rt);
            assert!(before[2] < after[2] && before[3] < after[3]);
            // Bottom edge stays anchored right above the dock while the window grows upward.
            assert!(((before[1] + before[3]) - (after[1] + after[3])).abs() < 1.);
            if !enabled {
                assert_eq!(during[2], after[2]);
                assert_eq!(during[3], after[3]);
            } else {
                assert!(
                    before[2] < during[2] && during[2] < after[2],
                    "width: {} -> {} -> {}",
                    before[2],
                    during[2],
                    after[2]
                );
                assert!(
                    before[3] < during[3] && during[3] < after[3],
                    "height: {} -> {} -> {}",
                    before[3],
                    during[3],
                    after[3]
                );
            }
            // Closing morphs smoothly back down to the capsule.
            tap(&mut rt, "file-info");
            rt.frame(1.1);
            let closed = rect(&rt);
            assert!((closed[2] - before[2]).abs() < 1. && (closed[3] - before[3]).abs() < 1.);
        }
    }

    #[test]
    fn filename_returns_to_recent_from_a_folder_and_records_the_playhead() {
        for (size, motion) in [((400., 280.), false), ((992., 558.), true)] {
            let mut rt = fixture(size);
            rt.update(|s, _| {
                s.settings.motion = motion;
                s.library.playlists.push(crate::library::Playlist {
                    name: "收藏".into(),
                    folders: vec!["收藏".into()],
                    files: Vec::new(),
                });
                s.library.source = crate::library::HomeSource::Playlist(0);
                s.library.record_recent("another.mp4".as_ref(), 11., 40.);
                s.media.time = 21.625;
                s.media.file = Some(
                    std::path::Path::new("远方的海岸线 · 一个很长很长的视频文件名 4K.mkv").into(),
                );
            });
            rt.frame(0.5);
            let name = rt.state.name();
            tap(&mut rt, "filename");
            assert_eq!(rt.state.library.source, crate::library::HomeSource::Recent);
            assert_eq!(rt.state.library.selected_playlist_index(), Some(0));
            assert!(rt.state.media.file.is_none() && rt.file_dialog().is_none());
            assert!(rt.find("recent-0").is_some() && rt.find("info-window").is_none());
            let item = &rt.state.library.recent[0];
            assert_eq!(item.path.to_string_lossy(), name);
            assert_eq!(rt.state.library.frame_ms(&item.path), Some(21625));
            assert_eq!(item.duration, 56.);
        }
    }

    #[test]
    fn filename_and_details_share_one_centered_capsule_with_distinct_targets() {
        for (w, h, full) in [
            (400., 280., false),
            (992., 558., false),
            (1920., 1080., true),
        ] {
            let mut rt = fixture((w, h));
            rt.set_full_screen(full);
            rt.update(|s, _| {
                s.media.video = Some(ktp_core::VideoInfo {
                    width: 3840,
                    height: 2160,
                    codec: "HEVC".into(),
                    fps: Some(59.94),
                    decoder: Some("d3d11va".into()),
                });
            });
            rt.frame(0.4);
            let (x, y) = rt.find("filename").unwrap();
            assert!((y + 26. - dock_top(w, h)).abs() < 1.);
            assert!(rt.find("open").is_none());
            assert!(rt.find("mini").is_none());
            let labels = rt.elements();
            let rect = |key: &str| {
                labels
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [left, top, width, height] = rect("filename");
            let [arrow, arrow_top, side, arrow_h] = rect("file-info");
            let [pill_left, _, pill_width, pill_height] = rect("file-capsule");
            assert!((2. * pill_left + pill_width - w).abs() < 1.);
            assert!((left - pill_left).abs() < 1.);
            assert!((arrow + side - pill_left - pill_width).abs() < 1.);
            assert!((0.0..=2.).contains(&(arrow - left - width)));
            assert!((arrow_top - top).abs() < 1.);
            assert_eq!((arrow_h, height), (pill_height, pill_height));
            assert!(side >= height);
            assert_eq!(
                labels
                    .iter()
                    .filter(|e| e.text.as_deref() == Some("video.mkv"))
                    .count(),
                1
            );
            let (sx, sy) = rt.find("seek").unwrap();
            rt.pointer_move(sx, sy);
            rt.frame(0.12);
            assert!(rt.find("preview").is_some() && rt.find("file-capsule").is_none());
            rt.pointer_move(x, y);
            rt.frame(0.1);
            rt.frame(0.5);
            tap(&mut rt, "file-info");
            rt.frame(0.5);
            assert!(rt.find("info-window").is_some());
            let elements = rt.elements();
            let card = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("file-capsule"))
                .unwrap()
                .rect;
            assert!(
                card[3] > 80.,
                "info window did not expand vertically: {card:?}"
            );
            assert!(
                card[1] >= if full { 14. } else { 54. },
                "info window overlapped titlebar: {card:?}"
            );
            assert!(
                card[1] + card[3] <= dock_top(w, h) - 7.,
                "info window overlapped dock: {card:?}"
            );
            let joined: String = elements
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(
                joined.contains("3840 × 2160")
                    && joined.contains("HEVC")
                    && joined.contains("59.94 fps")
                    && joined.contains("硬解 D3D11VA"),
                "missing metadata in info window: {joined}"
            );
            // Hovering the seek bar does not dismiss or collide with the open info window.
            rt.pointer_move(sx, sy);
            rt.frame(0.12);
            assert!(rt.find("info-window").is_some() && rt.find("preview").is_none());
            tap(&mut rt, "open");
            assert!(rt.file_dialog().is_some() && rt.state.panel.is_none());
            rt.resolve_file_dialog(None).unwrap();
            rt.frame(0.5);
            assert_eq!(rt.state.name(), "video.mkv");
            tap(&mut rt, "file-info");
            rt.frame(0.5);
            tap(&mut rt, "open");
            rt.state.ready = true;
            rt.resolve_file_dialog(Some("下一段.mp4".into())).unwrap();
            rt.frame(0.2);
            assert_eq!(rt.state.name(), "下一段.mp4");
            assert_eq!(rt.state.media.phase, ktp_core::Phase::Opening);
        }
    }

    #[test]
    fn settings_dialog_stays_inside_video_and_intercepts_input() {
        for (w, h) in [(992., 558.), (400., 280.)] {
            let mut rt = fixture((w, h));
            rt.window_focus(true);
            rt.key(Key::Function(2).into());
            rt.frame(0.4);
            let rect = |key: &str| {
                rt.elements()
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [left, top, width, height] = rect("settings-dialog");
            assert!(left > 0. && top > 0. && left + width < w && top + height < h);
            assert_eq!(rect("screen"), [0., 0., w, h]);
            assert!(rt.find("close").is_none() && rt.find("play").is_none());
            assert!(rt.find("dismiss-settings").is_some());
            let volume = rt.state.media.volume;
            rt.wheel_event(
                rune::WheelEvent::new(0., 48.)
                    .at(left * 0.5, h * 0.5)
                    .notch(true),
            );
            rt.frame(0.1);
            assert_eq!(volume, rt.state.media.volume);
            assert!(rt.state.preferences);
            rt.key(Key::Command('f').into());
            rt.frame(0.1);
            rt.key(Key::Text("音量".into()).into());
            rt.frame(0.1);
            assert_eq!(rt.state.settings_search.text, "音量");
            rt.key(Key::Escape.into());
            rt.frame(0.2);
            assert!(rt.state.preferences && rt.state.settings_search.text.is_empty());
            tap(&mut rt, "dismiss-settings");
            rt.frame(0.3);
            assert!(!rt.state.preferences && rt.state.media.playing());
            rt.key(Key::Function(2).into());
            rt.frame(0.4);
            rt.pointer_down(left * 0.5, h * 0.5);
            rt.pointer_up(left * 0.5, h * 0.5);
            rt.frame(0.4);
            assert!(!rt.state.preferences && rt.state.controls.visible());
            assert!(rt.find("screen").is_some() && rt.find("dock").is_some());
            assert!(rt.state.media.playing());
        }
    }

    #[test]
    fn settings_page_supports_navigation_search_and_playback_preferences() {
        let mut rt = window(Player::new(None), (992., 558.));
        tap(&mut rt, "settings");
        rt.frame(0.5);
        assert!(rt.find("settings-page").is_some() && rt.find("settings-search").is_some());
        assert!(rt.find("home-page").is_none() && rt.find("dock").is_none());

        // Island tab: auto-hide delay uses a native dropdown (Esc closes menu without leaving Settings).
        tap(&mut rt, "tab-island");
        rt.frame(0.2);
        assert!(rt.find("delay-dropdown").is_some());
        tap(&mut rt, "delay-dropdown");
        rt.frame(0.15);
        assert!(rt.find("delay-menu").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(rt.state.preferences && rt.find("delay-menu").is_none());
        tap(&mut rt, "delay-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "delay-3");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.delay_ms, 6000);
        assert!(rt.find("delay-menu").is_none());
        tap(&mut rt, "start-expanded");
        assert!(rt.state.settings.start_expanded);

        // Playback tab: play order, jump step, volume step & EQ scope all use aligned native dropdowns.
        tap(&mut rt, "tab-playback");
        rt.frame(0.2);
        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };
        let order_r = rect_of(&rt, "order-dropdown");
        let jump_r = rect_of(&rt, "jump-dropdown");
        let vol_r = rect_of(&rt, "volstep-dropdown");
        let scope_r = rect_of(&rt, "eq-scope-mode-dropdown");
        assert!(
            (order_r[0] - jump_r[0]).abs() < 1.5
                && (jump_r[0] - vol_r[0]).abs() < 1.5
                && (vol_r[0] - scope_r[0]).abs() < 1.5,
            "all Playback dropdown triggers should align cleanly on the right edge"
        );
        tap(&mut rt, "order-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "order-2");
        rt.frame(0.15);
        assert_eq!(
            rt.state.settings.play_order,
            crate::settings::PlayOrder::LoopOne
        );
        tap(&mut rt, "jump-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "jump-3");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.jump_secs, 30);
        tap(&mut rt, "jump-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "jump-2");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.jump_secs, 15);
        tap(&mut rt, "volstep-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "volstep-2");
        rt.frame(0.15);
        assert_eq!(rt.state.settings.volume_step, 10);

        // Sidebar search replaces category tabs directly with exact sub-item matches,
        // allows clicking any sub-item to focus it, and Esc clears search first.
        tap(&mut rt, "settings-search");
        rt.key(Key::Text("外观".into()).into());
        rt.frame(0.15);
        assert_eq!(rt.state.settings_search.text, "外观");
        assert!(rt.find("settings-search-sidebar").is_some());
        assert!(rt.find("tab-appearance").is_none());
        // All 4 Appearance sub-items (窗口主题, 强调色, 透明材质, 界面动效) appear directly in the sidebar.
        for idx in 0..4 {
            assert!(
                rt.find(&format!("search-nav-{idx}")).is_some(),
                "expected exact sub-item search-nav-{idx} in sidebar"
            );
        }
        tap(&mut rt, "search-nav-2");
        rt.frame(0.15);
        assert_eq!(rt.state.settings_focus, Some(2));
        assert!(rt.find("search-focus-2").is_some() && rt.find("glass").is_some());
        tap(&mut rt, "show-all-search-results");
        rt.frame(0.15);
        assert!(rt.state.settings_focus.is_none() && rt.find("search-results").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(
            rt.state.preferences
                && rt.state.settings_search.text.is_empty()
                && rt.find("tab-appearance").is_some()
        );

        tap(&mut rt, "tab-help");
        rt.frame(0.2);
        assert!(rt.find("key-guide").is_some());
        tap(&mut rt, "tab-about");
        rt.frame(0.2);
        assert!(
            rt.find("about-page").is_some()
                && rt.find("about-open-repo").is_some()
                && rt.find("about-open-github").is_some()
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("https://github.com/zhangyuzhangyu233/Player-Land"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Kennie · https://github.com/zhangyuzhangyu233"))
        );
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Player Land · Made by Kennie"))
        );
        tap(&mut rt, "tab-appearance");
        rt.frame(0.2);
        tap(&mut rt, "motion");
        assert!(!rt.state.settings.motion);
        tap(&mut rt, "accent-3");
        assert_eq!(rt.state.settings.accent, Accent::Custom);
        tap(&mut rt, "channel-R");
        assert!((126..=129).contains(&(rt.state.settings.custom >> 16)));
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.preferences);
        assert!(rt.find("home-page").is_some());
    }

    #[test]
    fn wheel_and_keys_use_the_island_when_hidden() {
        let mut rt = fixture((992., 558.));
        rt.state.media.volume = 50.;
        rt.frame(3.);
        rt.wheel_event(rune::WheelEvent::new(0., 48.).at(400., 310.).notch(true));
        rt.frame(0.1);
        assert!(rt.state.media.volume > 50.);
        assert!(rt.find("mini").is_some() && matches!(rt.state.toast, Some((Feedback::Volume, _))));
        assert!(rt.find("live-volume").is_some());
        rt.key(Key::Right.into());
        rt.frame(0.15);
        assert!(matches!(
            rt.state.toast,
            Some((Feedback::Jump(delta), _)) if (delta - 10.).abs() < 1e-3
        ));
        // Rapid consecutive seeks accumulate cleanly on the island.
        rt.key(Key::Right.into());
        rt.frame(0.15);
        assert!(matches!(
            rt.state.toast,
            Some((Feedback::Jump(delta), _)) if (delta - 20.).abs() < 1e-3
        ));
        assert!(rt.find("live-jump").is_some());
        rt.frame(1.2);
        assert!(rt.state.toast.is_none());
    }

    #[test]
    fn expanded_dock_deduplicates_speed_play_volume_and_shows_number_only_jump() {
        let mut rt = fixture((992., 558.));
        rt.update(|s, _| s.media.volume = 64.);
        rt.frame(0.4);
        let texts = |rt: &Runtime<Player>| -> String {
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ")
        };
        // At rest on wide dock, volume is collapsed to an icon-only pill (no percentage by default).
        assert!(rt.find("volume-pill").is_some() && rt.find("volume").is_none());
        assert!(!texts(&rt).contains("64%"));

        // Volume key while expanded expands the dock's own volume pod instead of spawning a duplicate island above.
        rt.key(Key::Up.into());
        rt.frame(0.45);
        let vol_text = texts(&rt);
        assert!(
            rt.find("volume").is_some()
                && rt.find("live-volume").is_none()
                && vol_text.contains("69%"),
            "{vol_text}"
        );
        // Mute updates the dock's volume pod without duplicating above.
        rt.key(Key::Text("m".into()).into());
        rt.frame(0.2);
        assert!(texts(&rt).contains("静音") && rt.find("live-volume").is_none());

        // Rewind while expanded shows ONLY the accumulated delta number above (no duplicate arrow icon inside live-jump).
        rt.key(Key::Left.into());
        rt.frame(0.15);
        let jump_text = texts(&rt);
        assert!(
            rt.find("live-jump").is_some()
                && jump_text.contains("-10s")
                && !jump_text.contains("快退"),
            "{jump_text}"
        );
        // Speed stepping while expanded updates the dock speed button directly, with no duplicate speed island above.
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.15);
        let speed_text = texts(&rt);
        assert!(
            rt.find("live-speed").is_none()
                && rt.find("filename").is_some()
                && speed_text.contains("1.25×"),
            "{speed_text}"
        );
        tap(&mut rt, "settings");
        rt.frame(0.2);
        assert!(rt.state.preferences && rt.find("settings-dialog").is_some());
        assert!(rt.find("screen").is_some() && rt.find("dock").is_none());
        tap(&mut rt, "tab-island");
        rt.frame(0.2);
        tap(&mut rt, "volume-percent");
        assert!(rt.state.settings.volume_percent);
        tap(&mut rt, "volume-compact");
        assert!(!rt.state.settings.volume_compact);
        rt.key(Key::Escape.into());
        rt.frame(0.45);
        assert!(!rt.state.preferences && rt.state.island.expanded);
        assert!(
            rt.find("volume").is_some()
                && rt.find("dock-vol-fill").is_some()
                && rt.find("dock-clock").is_some()
                && rt.find("volume-pill").is_none()
        );
    }

    #[test]
    fn volume_pod_expands_on_hover_and_rubber_bands_past_bounds() {
        let mut rt = fixture((992., 558.));
        rt.state.media.volume = 100.;
        rt.frame(0.4);
        let pod_rect = |rt: &Runtime<Player>| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some("volume-pod"))
                .unwrap()
                .rect
        };
        let collapsed = pod_rect(&rt);
        let order = rt.find("play-order").unwrap();
        assert!(order.0 < rt.find("prev-video").unwrap().0);
        assert!(rt.find("dock-clock").is_some());
        // Hovering the volume pill expands it into the full-capsule liquid-fill style and hides the adjacent clock.
        let (px, py) = rt.find("volume-pill").unwrap();
        rt.pointer_move(px, py);
        rt.frame(0.5);
        assert!(
            rt.state.island.volume_expanded
                && rt.find("volume").is_some()
                && rt.find("dock-vol-fill").is_some()
                && rt.find("dock-clock").is_none()
        );
        let expanded = pod_rect(&rt);
        assert!(
            expanded[2] > collapsed[2] + 60.,
            "expected volume pod to expand: {collapsed:?} -> {expanded:?}"
        );
        // Dragging past 100% rubber-bands the volume pod and snaps back on release.
        let (vx, vy) = rt.find("volume").unwrap();
        rt.pointer_down(vx + 36., vy);
        rt.frame(0.3);
        rt.pointer_move(vx + 110., vy);
        rt.frame(0.3);
        let pulled_high = pod_rect(&rt);
        assert_eq!(rt.find("play-order").unwrap(), order);
        assert!(pulled_high[0] + pulled_high[2] < order.0 - 18.);
        assert!(rt.state.island.volume_stretch > 0.3);
        assert!(
            pulled_high[2] > expanded[2] + 3. && pulled_high[3] < expanded[3] - 0.5,
            "expected rubber-band stretch on volume pod: {expanded:?} -> {pulled_high:?}"
        );
        rt.pointer_up(vx + 110., vy);
        rt.frame(0.95);
        assert_eq!(rt.state.island.volume_stretch, 0.);
        // Leaving hover collapses volume pod smoothly and restores the adjacent clock.
        rt.pointer_move(496., 520.);
        rt.frame(0.5);
        assert!(
            !rt.state.island.volume_expanded
                && rt.find("volume-pill").is_some()
                && rt.find("dock-clock").is_some()
        );
    }

    #[test]
    fn collapsing_after_expanded_speed_or_volume_change_never_replays_toast_on_mini_island() {
        let mut rt = fixture((992., 558.));
        rt.frame(0.2);
        // Adjust speed from the expanded dock's flyout, then leave the dock immediately.
        tap(&mut rt, "speed");
        rt.frame(0.2);
        tap(&mut rt, "speed-1.25");
        assert!(matches!(rt.state.toast, Some((Feedback::Speed(_), _))));
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.35);
        assert!(
            !rt.state.island.expanded
                && rt.state.toast.is_none()
                && rt.find("live-speed").is_none()
                && rt.find("mini-name").is_some(),
            "collapsing after speed change replayed stale speed pill"
        );

        // Same when adjusting speed via keyboard while expanded, then leaving.
        rt.pointer_move(496., 520.);
        rt.frame(0.2);
        assert!(rt.state.island.expanded);
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.05);
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.35);
        assert!(
            !rt.state.island.expanded
                && rt.state.toast.is_none()
                && rt.find("live-speed").is_none()
                && rt.find("mini-name").is_some()
        );

        // Same when adjusting volume while expanded, then leaving.
        rt.pointer_move(496., 520.);
        rt.frame(0.2);
        rt.key(Key::Up.into());
        rt.frame(0.05);
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.35);
        assert!(
            !rt.state.island.expanded
                && rt.state.toast.is_none()
                && rt.find("live-volume").is_none()
                && rt.find("mini-name").is_some()
        );
    }

    #[test]
    fn opening_video_starts_collapsed_and_space_when_hidden_stays_quiet() {
        let dir = std::env::temp_dir().join(format!("ktp-open-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("sample.mp4");
        std::fs::write(&clip, b"0000").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        rt.update(|s, _| {
            s.ready = true;
            s.library.record_recent(&clip, 0., 60.);
        });
        rt.frame(0.1);
        tap(&mut rt, "recent-0");
        assert!(
            rt.state.media.file.is_some() && !rt.state.island.expanded,
            "clicking a video from Home should start in the collapsed mini island"
        );
        // Simulate playback becoming loaded -> mini island displays without jumping to full dock.
        rt.update(|s, tx| {
            let mut snap = s.media.clone();
            snap.phase = ktp_core::Phase::Playing;
            snap.duration = 60.;
            s.update_playback(snap, tx);
        });
        rt.frame(0.2);
        assert!(rt.find("mini").is_some() && !rt.state.island.expanded);

        // Let overlays auto-hide, then press Space -> wakes ONLY the quiet mini island (no titlebar).
        rt.frame(3.0);
        rt.frame(0.25);
        assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
        rt.key(Key::Text(" ".into()).into());
        rt.update(|s, tx| {
            let mut snap = s.media.clone();
            snap.phase = ktp_core::Phase::Paused;
            s.update_playback(snap, tx);
        });
        rt.frame(0.1);
        assert!(
            rt.find("mini").is_some()
                && rt.find("paused").is_some()
                && rt.find("titlebar").is_none(),
            "Space while hidden should wake only the bottom mini island"
        );

        // Hiding while a collapse timer is pending must clear the timer so a quick bottom tap stays expanded.
        rt.pointer_move(496., 520.);
        rt.frame(0.1);
        assert!(rt.state.island.expanded);
        rt.pointer_move(496., 220.);
        rt.frame(0.05);
        tap(&mut rt, "screen");
        rt.frame(0.25);
        assert!(matches!(rt.state.controls, crate::Controls::Hidden));
        // Move to the bottom island zone (real pointer travel) and wait past the old collapse deadline.
        rt.pointer_move(496., 520.);
        rt.frame(0.1);
        rt.frame(0.4);
        assert!(
            rt.state.island.expanded && rt.find("seek").is_some(),
            "stale collapse timer should not collapse a newly expanded dock"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn archives_and_non_media_files_are_rejected_strictly() {
        let dir = std::env::temp_dir().join(format!("ktp-archive-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_file = dir.join("movie.zip");
        std::fs::write(&zip_file, b"PK\x03\x04fake-zip-payload").unwrap();
        let disguised_mp4 = dir.join("disguised.mp4");
        std::fs::write(&disguised_mp4, b"PK\x03\x04disguised-zip-inside-mp4").unwrap();
        let rar_file = dir.join("episode.rar");
        std::fs::write(&rar_file, b"Rar!\x1a\x07\x01\x00fake-rar").unwrap();
        let txt_file = dir.join("readme.txt");
        std::fs::write(&txt_file, b"plain text").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        for bad in [&zip_file, &disguised_mp4, &rar_file, &txt_file] {
            rt.drop_files(vec![bad.clone()], Some((400., 280.)));
            rt.frame(0.1);
            assert!(
                rt.state.media.file.is_none()
                    && rt.state.engine.is_none()
                    && rt.state.library.recent.is_empty(),
                "should reject non-media/archive file: {bad:?}"
            );
            assert!(rt.state.error.is_some() && rt.state.toast.is_some());
        }
        // CLI launch with an archive must also refuse to enter Opening.
        let cli_player = Player::new(Some(zip_file.clone()));
        assert!(cli_player.media.file.is_none() && cli_player.error.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn captions_clear_the_dock() {
        for (w, h) in [(400., 280.), (992., 558.), (1920., 1080.), (3840., 2160.)] {
            let y = subtitle_position(w, h, true) as f32 * h / 100.;
            assert!(y <= dock_top(w, h) - FILE_RISE - 9.);
            let mini_y = subtitle_position(w, h, false) as f32 * h / 100.;
            assert!(
                mini_y > y && mini_y <= transport::mini_top(w, h) - 9.,
                "{w}x{h}: expanded={y}, mini={mini_y}, mini_top={}",
                transport::mini_top(w, h)
            );
        }
    }

    #[test]
    fn hidden_ignores_micro_jitter_and_quiet_telemetry_keeps_titlebar_hidden() {
        let mut rt = fixture((992., 558.));
        rt.pointer_move(496., 280.);
        rt.frame(0.05);
        rt.frame(3.);
        assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
        // A 7pt micro-jitter while completely hidden must not wake overlays.
        rt.pointer_move(502., 283.);
        rt.frame(0.1);
        assert!(rt.find("dock").is_none() && rt.find("titlebar").is_none());
        // Quiet telemetry via keyboard or wheel wakes only the bottom mini island.
        rt.key(Key::Right.into());
        rt.frame(0.1);
        assert!(rt.find("mini").is_some() && rt.find("live-jump").is_some());
        assert!(rt.find("titlebar").is_none());
        rt.wheel_event(rune::WheelEvent::new(0., 48.).at(496., 280.).notch(true));
        rt.frame(0.1);
        assert!(rt.find("live-volume").is_some() && rt.find("titlebar").is_none());
        // A deliberate pointer move restores full chrome including the titlebar.
        rt.pointer_move(560., 280.);
        rt.frame(0.1);
        assert!(rt.find("titlebar").is_some());
    }

    #[test]
    fn bottom_tap_from_hidden_expands_dock_directly() {
        let mut rt = fixture((992., 558.));
        // Park pointer in the middle of the frame, let overlays auto-hide, then click in place.
        rt.pointer_move(496., 220.);
        rt.frame(0.05);
        rt.frame(3.);
        rt.frame(0.25);
        assert!(rt.find("dock").is_none());
        rt.pointer_down(496., 220.);
        rt.pointer_up(496., 220.);
        rt.frame(0.1);
        rt.frame(0.2);
        assert!(rt.find("mini").is_some() && !rt.state.island.expanded);
        // Park pointer in the bottom island zone, let overlays auto-hide, then click in place -> expands directly.
        rt.pointer_move(496., 520.);
        rt.frame(0.1);
        rt.frame(3.);
        rt.frame(0.25);
        assert!(rt.find("dock").is_none());
        rt.pointer_down(496., 520.);
        rt.pointer_up(496., 520.);
        rt.frame(0.1);
        rt.frame(0.2);
        assert!(rt.state.island.expanded && rt.find("seek").is_some());
    }

    #[test]
    fn vertical_fine_scrubbing_scales_precision_without_jumping() {
        let mut rt = fixture((992., 558.));
        rt.state.media.duration = 7200.;
        rt.state.media.time = 3600.;
        rt.frame(0.1);
        let (x, y) = rt.find("seek").unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.05);
        let start_time = rt.state.scrub.unwrap().time;
        // Pull upward 110pt into Quarter (0.25x) fine-scrubbing zone without horizontal move -> no jump.
        rt.pointer_move(x, y - 110.);
        rt.frame(0.05);
        let sc_still = rt.state.scrub.unwrap();
        assert_eq!(sc_still.precision, crate::island::ScrubPrecision::Quarter);
        assert!((sc_still.time - start_time).abs() < 0.01);
        let joined: String = rt
            .elements()
            .iter()
            .filter_map(|e| e.text.as_deref())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            joined.contains("精调 0.25×"),
            "missing fine badge: {joined}"
        );
        // Horizontal drag in 0.25x zone moves at 1/4 of normal rate.
        let normal_delta = 80. / (transport::width(992.) - 44. - 12.) as f64 * 7200.;
        rt.pointer_move(x + 80., y - 110.);
        rt.frame(0.05);
        let moved = rt.state.scrub.unwrap().time - start_time;
        assert!(
            (moved - normal_delta * 0.25).abs() < 1.0,
            "expected ~{}, got {moved}",
            normal_delta * 0.25
        );
        // Pulling higher into 0.1x Fine zone scales further without any discontinuity.
        let before_fine = rt.state.scrub.unwrap().time;
        rt.pointer_move(x + 160., y - 180.);
        rt.frame(0.05);
        let fine_moved = rt.state.scrub.unwrap().time - before_fine;
        assert_eq!(
            rt.state.scrub.unwrap().precision,
            crate::island::ScrubPrecision::Fine
        );
        assert!(
            (fine_moved - normal_delta * 0.1).abs() < 1.0,
            "expected ~{}, got {fine_moved}",
            normal_delta * 0.1
        );
        rt.pointer_up(x + 160., y - 180.);
        rt.frame(0.05);
        assert!(rt.state.scrub.is_none());
    }
    #[test]
    fn sliding_hover_plate_glides_across_row_and_column_button_groups() {
        // Horizontal row with mixed widths: chapters (36) -> speed (50) -> subs (36)
        let mut rt = fixture((992., 558.));
        rt.frame(0.3);
        let (cx, cy) = rt.find("chapters").unwrap();
        let (sx, sy) = rt.find("speed").unwrap();
        let (tx, ty) = rt.find("subs").unwrap();
        let plate_rect = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .map(|e| e.rect)
        };
        rt.pointer_move(cx, cy);
        rt.frame(0.05);
        rt.frame(0.3);
        let at_chap = plate_rect(&rt, "transport-right-hover").unwrap();
        assert!((at_chap[2] - 36.).abs() < 1.);
        rt.pointer_move(sx, sy);
        rt.frame(0.06);
        let mid_glide = plate_rect(&rt, "transport-right-hover").unwrap();
        rt.frame(0.35);
        let at_speed = plate_rect(&rt, "transport-right-hover").unwrap();
        assert!(
            at_chap[0] < mid_glide[0] && mid_glide[0] < at_speed[0],
            "expected smooth horizontal slide: {at_chap:?} -> {mid_glide:?} -> {at_speed:?}"
        );
        assert!((at_speed[2] - 50.).abs() < 1.);
        rt.pointer_move(tx, ty);
        rt.frame(0.35);
        let at_subs = plate_rect(&rt, "transport-right-hover").unwrap();
        assert!(at_subs[0] > at_speed[0] && (at_subs[2] - 36.).abs() < 1.);
        // Leaving the button row fades out the plate.
        rt.pointer_move(496., 200.);
        rt.frame(0.3);
        assert!(plate_rect(&rt, "transport-right-hover").is_none());

        // Vertical column: flyout speed options slide smoothly downward.
        rt.pointer_move(sx, sy);
        rt.frame(0.1);
        tap(&mut rt, "speed");
        rt.frame(0.25);
        let (r0x, r0y) = rt.find("speed-0.5").unwrap();
        let (r1x, r1y) = rt.find("speed-2").unwrap();
        rt.pointer_move(r0x, r0y);
        rt.frame(0.3);
        let at_top = plate_rect(&rt, "flyout-hover").unwrap();
        rt.pointer_move(r1x, r1y);
        rt.frame(0.06);
        let mid_col = plate_rect(&rt, "flyout-hover").unwrap();
        rt.frame(0.35);
        let at_bot = plate_rect(&rt, "flyout-hover").unwrap();
        assert!(
            at_top[1] < mid_col[1] && mid_col[1] < at_bot[1],
            "expected smooth vertical slide: {at_top:?} -> {mid_col:?} -> {at_bot:?}"
        );
    }

    #[test]
    fn animated_island_icons_reflect_volume_waves_jump_impulse_and_speed_gears() {
        // 1. Apple-style progressive volume waves (1 -> 2 -> 3) and mute cross at 0% or muted.
        let mut rt = fixture((992., 558.));
        rt.update(|s, tx| s.change_volume(0., tx));
        rt.frame(0.1);
        let texts = |rt: &Runtime<Player>| -> String {
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert!(rt.find("vol-cone").is_some());
        assert!(rt.find("vol-wave-1").is_none() && rt.find("vol-mute-x").is_some());
        let zero_expanded = texts(&rt);
        assert!(
            zero_expanded.contains("静音") && !zero_expanded.contains("0%"),
            "0% in expanded dock should show 静音 instead of 0%: {zero_expanded}"
        );
        // Collapsed mini island at 0% also shows 静音 + mute icon.
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.4);
        rt.update(|s, tx| s.change_volume(0., tx));
        rt.frame(0.1);
        let zero_mini = texts(&rt);
        assert!(
            rt.find("live-volume").is_some()
                && rt.find("vol-mute-x").is_some()
                && zero_mini.contains("静音")
                && !zero_mini.contains("0%"),
            "0% on collapsed island should show 静音 instead of 0%: {zero_mini}"
        );
        rt.pointer_move(496., 520.);
        rt.frame(0.1);

        rt.update(|s, tx| s.change_volume(20., tx));
        rt.frame(0.1);
        assert!(
            rt.find("vol-wave-1").is_some()
                && rt.find("vol-wave-2").is_none()
                && rt.find("vol-mute-x").is_none()
        );

        rt.update(|s, tx| s.change_volume(50., tx));
        rt.frame(0.1);
        assert!(
            rt.find("vol-wave-1").is_some()
                && rt.find("vol-wave-2").is_some()
                && rt.find("vol-wave-3").is_none()
        );

        rt.update(|s, tx| s.change_volume(85., tx));
        rt.frame(0.1);
        assert!(rt.find("vol-wave-3").is_some());

        rt.key(Key::Text("m".into()).into());
        rt.frame(0.1);
        assert!(rt.find("vol-mute-x").is_some() && rt.find("vol-wave-1").is_none());

        // 2. Only the arrow pointing in the direction of travel receives an impulse.
        rt.key(Key::Right.into());
        rt.frame(0.04);
        assert_eq!(rt.state.island.jump_impulse, 1.);
        assert!(rt.find("jump-arrow").is_some() && rt.find("jump-step").is_some());
        rt.frame(0.2);
        assert_eq!(rt.state.island.jump_impulse, 0.);
        rt.key(Key::Left.into());
        rt.frame(0.04);
        assert_eq!(rt.state.island.jump_impulse, -1.);

        // 3. Speedometer gauge needle maps every gear monotonically with 1.0x straight up (0°).
        assert_eq!(motion_icons::speed_angle_deg(0.5), -110.);
        assert_eq!(motion_icons::speed_angle_deg(0.75), -55.);
        assert_eq!(motion_icons::speed_angle_deg(1.0), 0.);
        assert_eq!(motion_icons::speed_angle_deg(1.25), 37.);
        assert_eq!(motion_icons::speed_angle_deg(1.5), 74.);
        assert_eq!(motion_icons::speed_angle_deg(2.0), 110.);
        // On collapsed mini island, speed stepping shows the animated speedometer gauge.
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.45);
        rt.key(Key::Text("]".into()).into());
        rt.frame(0.1);
        assert!(
            rt.find("speed-dial").is_some()
                && rt.find("speed-fill").is_some()
                && rt.find("speed-needle").is_some()
                && rt.find("speed-hub").is_some()
        );
    }

    #[test]
    fn home_centered_list_supports_recent_linked_folders_and_sliding_hover() {
        let dir = std::env::temp_dir().join(format!("ktp-home-ui-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip_a = dir.join("01_Intro.mp4");
        let clip_b = dir.join("02_Demo.mkv");
        std::fs::write(&clip_a, b"aaaa").unwrap();
        std::fs::write(&clip_b, b"bbbbbbbb").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        assert!(rt.find("home-empty").is_some());
        // Window caption trio has no sliding hover plate.
        let (mx, my) = rt.find("min").unwrap();
        rt.pointer_move(mx, my);
        rt.frame(0.1);
        assert!(rt.find("header-win-hover").is_none());

        // Seed recent history and verify centered list renders rows + sliding vertical hover plate.
        rt.update(|s, _| {
            s.library.record_recent(&clip_a, 12., 120.);
            s.library.record_recent(&clip_b, 45., 300.);
        });
        rt.frame(0.1);
        assert!(rt.find("recent-0").is_some() && rt.find("recent-1").is_some());
        let (r0x, r0y) = rt.find("recent-0").unwrap();
        let (r1x, r1y) = rt.find("recent-1").unwrap();
        rt.pointer_move(r0x, r0y);
        rt.frame(0.25);
        let at_r0 = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-list-hover"))
            .unwrap()
            .rect;
        rt.pointer_move(r1x, r1y);
        rt.frame(0.06);
        let mid = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-list-hover"))
            .unwrap()
            .rect;
        rt.frame(0.3);
        let at_r1 = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("home-list-hover"))
            .unwrap()
            .rect;
        assert!(at_r0[1] < mid[1] && mid[1] < at_r1[1]);

        // Clicking the initial "播放列表" tab opens the Create Playlist modal.
        tap(&mut rt, "add-playlist");
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_some());
        tap(&mut rt, "playlist-name-input");
        rt.key(Key::Text("我的影单".into()).into());
        rt.frame(0.1);
        // Add a local folder source inside the modal.
        tap(&mut rt, "playlist-add-source");
        assert!(rt.file_dialog().is_some());
        rt.resolve_file_dialog(Some(dir.clone())).unwrap();
        rt.frame(0.2);
        assert!(rt.find("draft-folder-0").is_some());
        // Switch source kind to Stream URL directly via the 3-way segmented bar.
        tap(&mut rt, "source-kind-stream");
        rt.frame(0.2);
        tap(&mut rt, "playlist-url-input");
        rt.key(Key::Text("https://cdn.example.com/live/demo.m3u8".into()).into());
        rt.frame(0.1);
        tap(&mut rt, "playlist-add-url");
        rt.frame(0.2);
        assert!(rt.find("draft-file-0").is_some());
        // Confirm creation -> modal closes and playlist becomes active with stream + folder items.
        tap(&mut rt, "confirm-playlist-modal");
        rt.frame(0.3);
        assert!(rt.find("playlist-modal").is_none());
        assert_eq!(rt.state.library.playlists.len(), 1);
        assert_eq!(rt.state.library.playlists[0].name, "我的影单");
        assert!(
            rt.find("playlist-item-0").is_some()
                && rt.find("playlist-item-1").is_some()
                && rt.find("playlist-item-2").is_some()
        );
        // Footer offers "管理来源" to edit the active playlist.
        tap(&mut rt, "edit-playlist");
        rt.frame(0.3);
        assert!(
            rt.find("playlist-modal").is_some()
                && rt.state.playlist_modal.as_ref().unwrap().editing == Some(0)
        );
        tap(&mut rt, "cancel-playlist-modal");
        rt.frame(0.3);

        // Create a second playlist from the dropdown menu.
        let second = dir.join("电影原声");
        std::fs::create_dir(&second).unwrap();
        std::fs::write(second.join("原声带.FLAC"), b"audio").unwrap();
        tap(&mut rt, "source-caret");
        rt.frame(0.3);
        tap(&mut rt, "source-add-playlist");
        rt.frame(0.3);
        tap(&mut rt, "playlist-add-source");
        rt.resolve_file_dialog(Some(second)).unwrap();
        rt.frame(0.2);
        tap(&mut rt, "confirm-playlist-modal");
        rt.frame(0.4);
        assert_eq!(rt.state.library.selected_playlist_index(), Some(1));
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("原声带.FLAC"))
        );
        tap(&mut rt, "source-caret");
        rt.frame(0.3);
        tap(&mut rt, "source-playlist-0");
        rt.frame(0.4);
        assert!(rt.find("playlist-item-2").is_some());

        tap(&mut rt, "home-search");
        rt.key(Key::Text("DEMO .mkv".into()).into());
        rt.frame(0.2);
        assert!(rt.find("playlist-item-2").is_some());
        assert!(rt.find("playlist-item-0").is_none() && rt.find("playlist-item-1").is_none());
        tap(&mut rt, "clear-home-search");
        assert!(rt.find("playlist-item-0").is_some());
        rt.key(Key::Text("Intro".into()).into());
        rt.frame(0.1);
        assert!(rt.find("playlist-item-0").is_none());

        // Switching back to the left "最近播放" tab works cleanly while the playlist tab remembers its selection.
        tap(&mut rt, "tab-recent");
        rt.frame(0.2);
        assert!(rt.find("recent-0").is_some());
        assert_eq!(rt.state.library.selected_playlist_index(), Some(0));
        assert!(rt.state.home_search.text.is_empty());

        // Clicking the playlist tab caret opens the dropdown and supports switching & deleting.
        tap(&mut rt, "source-caret");
        rt.frame(0.2);
        assert!(rt.find("source-dropdown").is_some() && rt.find("source-playlist-0").is_some());
        tap(&mut rt, "source-playlist-0");
        rt.frame(0.2);
        assert!(rt.find("source-dropdown").is_none() && rt.find("playlist-item-0").is_some());

        // Clicking the already-active playlist tab opens the dropdown too, allowing removal.
        tap(&mut rt, "source-picker");
        rt.frame(0.2);
        tap(&mut rt, "remove-playlist-1");
        rt.frame(0.3);
        assert_eq!(rt.state.library.playlists.len(), 1);
        tap(&mut rt, "remove-playlist-0");
        rt.frame(0.2);
        assert!(rt.state.library.playlists.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_labels() {
        assert_eq!(super::clock(59.8), "00:59");
        assert_eq!(super::clock(3600.), "1:00:00");
        assert_eq!(super::clock(6618.), "1:50:18");
    }

    #[test]
    fn expanded_order_feedback_tracks_the_latest_selection_then_restores_the_filename() {
        use crate::settings::PlayOrder;
        for (w, h) in [
            (400., 280.),
            (628., 380.),
            (720., 440.),
            (992., 558.),
            (1920., 1080.),
        ] {
            let mut rt = fixture((w, h));
            rt.set_full_screen(w > 1500.);
            rt.update(|s, _| s.settings.motion = w != 628.);
            rt.frame(0.5);
            let (x, y) = rt.find("filename").unwrap();
            for (order, glyph) in [
                (PlayOrder::LoopAll, "order-loop-all"),
                (PlayOrder::LoopOne, "order-loop-one"),
                (PlayOrder::Shuffle, "order-shuffle"),
                (PlayOrder::Sequential, "order-seq"),
            ] {
                tap(&mut rt, "play-order");
                rt.frame(0.23);
                assert_eq!(rt.state.settings.play_order, order, "width {w}");
                assert!(rt.find("filename").is_none() && rt.find("seek").is_some());
                let (cx, cy) = rt.find("live-order").unwrap();
                assert!((cx - w * 0.5).abs() < 1. && (cy - y).abs() < 1.);
                let els = rt.elements();
                assert!(
                    els.iter()
                        .any(|el| el.text.as_deref() == Some(order.label()))
                );
                assert_eq!(
                    els.iter()
                        .filter(|el| el.key.as_deref() == Some(glyph))
                        .count(),
                    2
                );
            }
            rt.frame(1.3);
            assert!(rt.find("live-order").is_none() && rt.find("file-info").is_some());
            assert!((rt.find("filename").unwrap().0 - x).abs() < 1.);
            let (sx, sy) = rt.find("seek").unwrap();
            rt.pointer_move(sx, sy);
            rt.frame(0.2);
            rt.key(Key::Text("l".into()).into());
            rt.frame(0.2);
            assert!(rt.find("live-order").is_some() && rt.find("preview").is_none());
            rt.frame(1.25);
            assert!(rt.find("live-order").is_none() && rt.find("preview").is_some());
        }
    }

    #[test]
    fn playback_queue_prev_next_order_auto_advance_and_ab_loop() {
        use crate::settings::PlayOrder;
        let dir = std::env::temp_dir().join(format!("ktp-queue-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("01_First.mp4");
        let b = dir.join("02_Second.mp4");
        let c = dir.join("03_Third.mp4");
        for f in [&a, &b, &c] {
            std::fs::write(f, b"0000").unwrap();
        }

        let mut rt = fixture((992., 558.));
        rt.update(|s, _| {
            s.ready = true;
            s.queue.items = vec![a.clone(), b.clone(), c.clone()];
            s.queue.index = 0;
            s.queue.label = Some("剧集".into());
            s.media.file = Some(a.clone().into());
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 10.;
        });
        rt.frame(0.2);
        assert!(
            rt.find("prev-video").is_some()
                && rt.find("next-video").is_some()
                && rt.find("play-order").is_some()
                && rt.find("pip").is_some()
        );

        // Next button advances queue and shows live-track pill with directional impulse.
        tap(&mut rt, "next-video");
        rt.frame(0.05);
        assert_eq!(rt.state.queue.index, 1);
        assert_eq!(rt.state.name(), "02_Second.mp4");
        assert!(rt.find("live-track").is_some());

        // Simulate loaded on track 2, then press Prev key (PageUp) -> returns to track 1.
        rt.update(|s, _| {
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 10.;
        });
        rt.frame(0.1);
        rt.key(Key::PageUp.into());
        rt.frame(0.05);
        assert_eq!(rt.state.queue.index, 0);
        assert_eq!(rt.state.name(), "01_First.mp4");

        // Cycle PlayOrder via dock button (Sequential -> LoopAll -> LoopOne -> Shuffle).
        rt.update(|s, _| {
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 10.;
        });
        rt.frame(0.1);
        tap(&mut rt, "play-order");
        assert_eq!(rt.state.settings.play_order, PlayOrder::LoopAll);
        assert!(rt.find("live-order").is_some() && rt.find("filename").is_none());
        // On collapsed mini island, L key shows the animated live-order island pill.
        rt.pointer_move(496., 220.);
        rt.frame(0.1);
        rt.frame(0.45);
        rt.key(Key::Text("l".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.settings.play_order, PlayOrder::LoopOne);
        assert!(rt.find("live-order").is_some() && rt.find("order-loop-one").is_some());

        // Switch to Shuffle and verify auto-advance on Phase::Ended picks a different video.
        rt.key(Key::Text("l".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.settings.play_order, PlayOrder::Shuffle);
        rt.update(|s, tx| {
            let mut snap = s.media.clone();
            snap.phase = ktp_core::Phase::Ended;
            snap.time = 120.;
            s.update_playback(snap, tx);
        });
        rt.frame(0.1);
        assert_ne!(rt.state.queue.index, 0, "shuffle should advance to another track");

        // Rotate, FrameStep, and A-B loop each render expressive Dynamic Island feedback.
        rt.update(|s, _| {
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 120.;
            s.media.time = 15.;
        });
        rt.frame(0.1);
        rt.key(Key::Text("r".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.rotation, 90);
        assert!(rt.find("live-rotate").is_some());

        rt.key(Key::Text(".".into()).into());
        rt.frame(0.1);
        assert!(rt.find("live-step").is_some());

        rt.key(Key::Text("a".into()).into());
        rt.frame(0.1);
        assert!(matches!(rt.state.ab_loop, crate::AbLoop::PointA(_)));
        assert!(rt.find("live-ab").is_some());
        rt.state.media.time = 35.;
        rt.key(Key::Text("a".into()).into());
        rt.frame(0.1);
        assert!(matches!(rt.state.ab_loop, crate::AbLoop::Range { .. }));
        rt.key(Key::Text("a".into()).into());
        rt.frame(0.1);
        assert_eq!(rt.state.ab_loop, crate::AbLoop::Off);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn picture_in_picture_lives_in_titlebar_and_uses_island_centric_controls() {
        let mut rt = fixture((992., 558.));
        rt.state.media.video = Some(ktp_core::VideoInfo {
            width: 1920,
            height: 1080,
            codec: "H264".into(),
            fps: Some(24.),
            decoder: Some("d3d11va".into()),
        });
        rt.frame(0.2);
        // PiP button lives in the top titlebar (y < 54), not duplicated in the bottom dock.
        let (_, pip_y) = rt.find("pip").unwrap();
        assert!(pip_y < 54., "expected pip in top titlebar, got y={pip_y}");

        tap(&mut rt, "pip");
        rt.frame(0.2);
        assert!(rt.state.pip && !rt.state.island.expanded);
        assert!(
            rt.find("pip-overlay").is_some()
                && rt.find("pip-island-surface").is_some()
                && rt.find("pip-live-island").is_some()
                && rt.find("live-pip").is_some()
                && rt.find("pip-controls").is_none()
                && rt.find("dock").is_none()
                && rt.find("titlebar").is_none()
        );
        // After the brief entrance toast expires, the collapsed PiP Mini Island shows filename + progress ring.
        rt.frame(1.1);
        assert!(
            rt.find("pip-mini").is_some()
                && rt.find("pip-mini-name").is_some()
                && rt.find("pip-mini-progress").is_some()
                && rt.find("live-pip").is_none()
        );
        // Clicking the PiP Mini Island splits into the single-row 34pt active center island
        // flanked by left & right satellite capsules, plus a flush bottom-edge scrub line.
        tap(&mut rt, "pip-island-surface");
        rt.frame(0.3);
        assert!(
            rt.state.island.expanded
                && rt.find("pip-expanded").is_some()
                && rt.find("pip-sat-left").is_some()
                && rt.find("pip-sat-right").is_some()
                && rt.find("pip-seek").is_some()
                && rt.find("pip-mute").is_some()
                && rt.find("pip-order").is_some()
                && rt.find("pip-prev").is_some()
                && rt.find("pip-play").is_some()
                && rt.find("pip-next").is_some()
                && rt.find("pip-exit").is_some()
                && rt.find("pip-close").is_some()
        );
        // Live telemetry (e.g. jump) morphs the center island in-place (retracting satellites),
        // while PlayOrder updates inside the left satellite without hijacking the island.
        rt.key(Key::Right.into());
        rt.frame(0.1);
        assert!(
            rt.find("pip-live-island").is_some()
                && rt.find("live-jump").is_some()
                && rt.find("pip-sat-left").is_none()
        );
        rt.frame(1.1);
        assert!(rt.find("pip-sat-left").is_some() && rt.find("pip-live-island").is_none());
        tap(&mut rt, "pip-order");
        rt.frame(0.1);
        assert!(rt.find("pip-live-island").is_none() && rt.find("pip-sat-left").is_some());

        // Exiting via pip-exit returns cleanly to normal player chrome.
        tap(&mut rt, "pip-exit");
        rt.frame(0.2);
        assert!(!rt.state.pip && rt.find("pip-overlay").is_none() && rt.find("dock").is_some());
        // Keyboard P enters PiP and Esc exits PiP cleanly.
        rt.key(Key::Text("p".into()).into());
        rt.frame(0.15);
        assert!(rt.state.pip);
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        assert!(!rt.state.pip);
    }

    #[test]
    fn in_player_playlist_switcher_reuses_home_card_without_corner_badge() {
        let dir = std::env::temp_dir().join(format!("ktp-picker-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip_a = dir.join("01_Alpha.mp4");
        let clip_b = dir.join("02_Beta.mkv");
        std::fs::write(&clip_a, b"aaaa").unwrap();
        std::fs::write(&clip_b, b"bbbb").unwrap();

        let mut rt = fixture((992., 558.));
        rt.update(|s, _| {
            s.ready = true;
            s.library.record_recent(&clip_a, 10., 120.);
            s.library.create_playlist("测试合集".into(), vec![dir.clone()], vec![]);
        });
        rt.frame(0.2);

        // Queue/Chapters flyout replaces "打开其他视频…" with "切换播放列表…".
        tap(&mut rt, "chapters");
        rt.frame(0.2);
        assert!(rt.find("switch-playlist").is_some() && rt.find("browse").is_none());

        tap(&mut rt, "switch-playlist");
        rt.frame(0.25);
        assert!(
            rt.state.playlist_picker
                && rt.find("playlist-picker").is_some()
                && rt.find("playlist-picker-scrim").is_some()
                && rt.find("titlebar").is_none()
                && rt.find("dock").is_none()
                && rt.state.media.loaded()
        );
        // No KTP corner badge inside the in-player playlist picker.
        assert!(
            !rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("KTP"))
        );
        // Two top tabs inside the picker are also strictly 50/50 split.
        let elements = rt.elements();
        let rect = |k: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(k))
                .unwrap()
                .rect
        };
        assert!((rect("tab-recent")[2] - rect("playlist-tab")[2]).abs() <= 1.0);

        // Esc dismisses the picker without interrupting playback.
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.playlist_picker && rt.state.media.loaded() && rt.find("dock").is_some());

        // Re-opening and clicking a playlist item switches playback and closes the picker.
        tap(&mut rt, "chapters");
        rt.frame(0.2);
        tap(&mut rt, "switch-playlist");
        rt.frame(0.25);
        tap(&mut rt, "playlist-item-1");
        rt.frame(0.2);
        assert!(!rt.state.playlist_picker && rt.state.name() == "02_Beta.mkv");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_scale_setting_scales_typography_and_layout_proportionally() {
        let dir = std::env::temp_dir().join(format!("ktp-text-scale-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("01_Sample.mp4");
        std::fs::write(&clip, b"abcd").unwrap();

        let mut rt = window(Player::new(None), (992., 558.));
        rt.update(|s, _| {
            s.library.record_recent(&clip, 24., 180.);
        });
        rt.frame(0.15);

        let rect_of = |rt: &Runtime<Player>, key: &str| {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let home_row_std = rect_of(&rt, "recent-0")[3];

        // Open Settings -> Appearance and inspect default Standard scale.
        tap(&mut rt, "settings");
        rt.frame(0.25);
        assert_eq!(rt.state.settings.text_scale, crate::settings::TextScale::Standard);
        let nav_h_std = rect_of(&rt, "tab-appearance")[3];
        let search_h_std = rect_of(&rt, "settings-search-box")[3];
        assert!(rt.find("text-scale-dropdown").is_some());

        // Select Large from the native text-scale dropdown (1.24x text, 1.18x clamped layout scale).
        tap(&mut rt, "text-scale-dropdown");
        rt.frame(0.15);
        assert!(rt.find("text-scale-menu").is_some());
        tap(&mut rt, "text-scale-3");
        rt.frame(0.2);
        assert_eq!(rt.state.settings.text_scale, crate::settings::TextScale::Large);
        let nav_h_large = rect_of(&rt, "tab-appearance")[3];
        let search_h_large = rect_of(&rt, "settings-search-box")[3];
        assert!(
            nav_h_large > nav_h_std + 4. && search_h_large > search_h_std + 4.,
            "expected proportional growth: nav {nav_h_std} -> {nav_h_large}, search {search_h_std} -> {search_h_large}"
        );

        // Search "字号" in Settings sidebar -> finds SettingItem::TextScale (INDEX[4]).
        tap(&mut rt, "settings-search");
        rt.key(Key::Text("字号".into()).into());
        rt.frame(0.15);
        assert!(rt.find("search-nav-4").is_some());
        tap(&mut rt, "search-nav-4");
        rt.frame(0.15);
        assert!(rt.find("search-focus-4").is_some());

        // Return Home and verify list row height grew while 50/50 tab alignment holds.
        tap(&mut rt, "dismiss-settings");
        rt.frame(0.25);
        let home_row_large = rect_of(&rt, "recent-0")[3];
        assert!(
            home_row_large > home_row_std + 6.,
            "expected Home row growth: {home_row_std} -> {home_row_large}"
        );
        let recent_tab = rect_of(&rt, "tab-recent");
        let playlist_tab = rect_of(&rt, "playlist-tab");
        let search_box = rect_of(&rt, "home-search-box");
        assert!((recent_tab[2] - playlist_tab[2]).abs() <= 1.0);
        assert!((recent_tab[0] - search_box[0]).abs() <= 1.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn music_window(size: (f32, f32), lrc: &str) -> Runtime<Player> {
        let mut player = Player::new(None);
        player.media.file = Some(std::path::Path::new("潮汐之外.flac").into());
        player.media.duration = 120.;
        player.media.phase = ktp_core::Phase::Playing;
        player.media.time = 11.;
        player.lyrics_key = Some(("潮汐之外.flac".into(), None, None));
        player.lyrics.current = crate::lyrics::parse_lrc(lrc, crate::lyrics::LyricSource::LocalFile);
        player.settings.motion = true;
        let mut rt = window(player, size);
        rt.update(|s, tx| {
            s.reveal(tx);
            s.expand(tx);
        });
        rt.frame(0.9);
        rt
    }

    #[test]
    fn timed_music_lyrics_move_in_sequence_and_follow_the_clock_with_dock_hidden() {
        let mut rt = music_window(
            (994., 558.),
            "[00:01]清晨\n[00:05]小路\n[00:10]风吹来\n[00:15]海浪\n[00:20]树影\n[00:25]远方\n[00:30]回家",
        );
        assert!(rt.find("music-page").is_some() && rt.find("dock").is_some());
        let bounds = |name| {
            rt.elements().into_iter().find(|e| e.key.as_deref() == Some(name)).unwrap().rect
        };
        assert_eq!(bounds("music-atmosphere"), bounds("music-page"));
        assert_eq!(bounds("music-dock-light"), bounds("island-surface"));
        // Audio dock puts timestamps flanking the seek bar on row 1, and mirrors Order & Lyrics around Play.
        let seek_rect = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("seek"))
            .unwrap()
            .rect;
        let cur_clock = rt.find("dock-clock-cur").unwrap();
        let dur_clock = rt.find("dock-clock-dur").unwrap();
        assert!(
            cur_clock.0 < seek_rect[0] && dur_clock.0 > seek_rect[0] + seek_rect[2],
            "audio clocks must flank the progress rail: cur={cur_clock:?} seek={seek_rect:?} dur={dur_clock:?}"
        );
        let order_pt = rt.find("play-order").unwrap();
        let prev_pt = rt.find("prev-video").unwrap();
        let play_pt = rt.find("play").unwrap();
        let next_pt = rt.find("next-video").unwrap();
        let lyrics_pt = rt.find("toggle-lyrics").unwrap();
        assert!(
            order_pt.0 < prev_pt.0 && prev_pt.0 < play_pt.0 && play_pt.0 < next_pt.0 && next_pt.0 < lyrics_pt.0,
            "audio center transport must be symmetric: order={order_pt:?} prev={prev_pt:?} play={play_pt:?} next={next_pt:?} lyrics={lyrics_pt:?}"
        );
        assert!(
            ((play_pt.0 - order_pt.0) - (lyrics_pt.0 - play_pt.0)).abs() < 1.5,
            "order and lyrics buttons must mirror around play: left={} right={}",
            play_pt.0 - order_pt.0,
            lyrics_pt.0 - play_pt.0
        );
        assert!(rt.find("music-title").is_none());
        assert!(rt.find("prev-video").is_some() && rt.find("next-video").is_some());
        tap(&mut rt, "toggle-lyrics");
        rt.frame(0.8);
        assert!(rt.find("music-lyrics").is_none() && rt.find("music-record").is_some());
        tap(&mut rt, "toggle-lyrics");
        rt.update(|s, tx| s.hide(tx));
        rt.frame(0.9);
        // In audio mode, hiding chrome collapses to the permanent bottom capsule rather than disappearing.
        assert!(!rt.state.controls.visible() && !rt.state.island.expanded);
        assert!(rt.find("play").is_none() && rt.find("dock").is_some() && rt.find("mini").is_some());

        let line = |rt: &Runtime<Player>, i| {
            let key = format!("music-line-{i}");
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key.as_str()))
                .unwrap()
        };
        let old = line(&rt, 2);
        let next = line(&rt, 3);
        let later = line(&rt, 4);
        // Only the highlighted lyric is full-size bold; inactive lines are smaller Regular.
        assert!(
            old.rect[3] > next.rect[3] + 4. && old.rect[3] > line(&rt, 1).rect[3] + 4.,
            "active lyric must be taller than inactive lines: active={} prev={} next={}",
            old.rect[3],
            line(&rt, 1).rect[3],
            next.rect[3]
        );
        rt.update(|s, tx| {
            let mut update = s.media.clone();
            update.time = 15.1;
            assert!(s.update_playback(update, tx));
        });
        rt.frame(0.14);
        let first_step = old.rect[1] - line(&rt, 2).rect[1];
        let later_step = later.rect[1] - line(&rt, 4).rect[1];
        assert!(first_step > later_step && first_step < next.rect[1] - old.rect[1],
            "expected a staggered scroll: {first_step} vs {later_step}");
        rt.frame(0.9);
        let active = line(&rt, 3);
        assert!((active.rect[1] - old.rect[1]).abs() < 1.);
        assert!(active.opacity > line(&rt, 2).opacity);
        assert!(
            active.rect[3] > line(&rt, 2).rect[3] + 4.,
            "newly highlighted lyric must grow larger than demoted line: active={} old={}",
            active.rect[3],
            line(&rt, 2).rect[3]
        );
        assert!(rt.find("play").is_none() && rt.find("mini").is_some());

        let (x, y) = rt.find("music-line-3").unwrap();
        let volume = rt.state.media.volume;
        rt.wheel_event(rune::WheelEvent::new(0., -48.).at(x, y).notch(true));
        rt.frame(0.85);
        assert_eq!(rt.state.media.volume, volume);
        assert!(line(&rt, 3).rect[1] < active.rect[1] - 10.);
        rt.frame(3.6);
        rt.frame(0.9);
        assert!((line(&rt, 3).rect[1] - active.rect[1]).abs() < 1.);

        // A click follows the exact seek without waiting for the browsing timeout.
        rt.wheel_event(rune::WheelEvent::new(0., -48.).at(x, y).notch(true));
        rt.frame(0.8);
        tap(&mut rt, "music-line-4");
        rt.frame(0.9);
        let (stage_x, stage_y) = rt.find("music-lyrics").unwrap();
        let (_, current_y) = rt.find("music-line-3").unwrap();
        assert!((current_y - stage_y).abs() < 35.,
            "line={current_y} stage={stage_x}, {stage_y} controls={} remaining={:?}",
            rt.state.controls.visible(), line(&rt, 4).opacity);
    }

    #[test]
    fn music_view_wraps_translations_and_browses_untimed_lyrics_without_seeking() {
        let mut rt = music_window((420., 600.),
            "[00:05]山谷\n[00:10]A long line of lyrics that wraps across the narrow screen\n[00:10]谷底传来的回声\n[00:18]下一行");
        assert!(rt.find("music-compact").is_some());
        let line = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("music-line-1")).unwrap();
        let translation = rt.elements().into_iter().find(|e| e.text.as_deref() == Some("谷底传来的回声")).unwrap();
        assert!(translation.rect[1] > line.rect[1] + 35.);
        assert!(translation.rect[1] + translation.rect[3] <= line.rect[1] + line.rect[3]);
        assert!(rt.find("music-lyrics").unwrap().1 < rt.find("dock").unwrap().1);

        rt.update(|s, tx| {
            s.settings.motion = false;
            s.lyrics.current = crate::lyrics::parse_lrc("一\n二\n三\n四\n五\n六", crate::lyrics::LyricSource::LocalFile);
            tx.instant();
        });
        rt.frame(0.1);
        let (x, y) = rt.find("music-line-1").unwrap();
        rt.wheel_event(rune::WheelEvent::new(0., -48.).at(x, y).notch(true));
        rt.frame(0.1);
        assert!(rt.find("music-line-1").unwrap().1 < y);
        assert_eq!(rt.state.media.time, 11.);
    }

    #[test]
    fn music_without_lyrics_centers_artwork_and_keeps_permanent_song_artist_capsule() {
        for size in [(992., 558.), (400., 280.)] {
            let mut rt = music_window(size, "");
            rt.update(|s, tx| {
                s.lyrics.query = Some(crate::lyrics::SongQuery {
                    title: "七秒钟的记忆".into(),
                    artist: Some("徐良".into()),
                    album: Some("北京巷弄".into()),
                    duration: 120.,
                });
                tx.instant();
            });
            rt.frame(0.2);
            assert!(rt.find("music-lyrics").is_none());
            assert!(rt.find("music-record").is_some());
            // Song title lives on the island capsule only — zero duplicate title under the artwork.
            assert!(rt.find("music-title").is_none());
            let (x, y) = rt.find("music-artwork").unwrap();
            if size.0 > 600. {
                assert!((x - size.0 / 2.).abs() < 1.);
            }
            assert!(y < rt.find("filename").unwrap().1);
            assert!(rt.find("play").is_some());
            let joined = rt
                .elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(joined.contains("七秒钟的记忆") && joined.contains("徐良"));

            // Hiding chrome collapses to the permanent bottom capsule showing Song · Artist.
            rt.update(|s, tx| s.hide(tx));
            rt.frame(0.5);
            assert!(rt.find("mini").is_some() && rt.find("mini-name").is_some());
            let mini_text = rt
                .elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(mini_text.contains("七秒钟的记忆") && mini_text.contains("徐良"));
        }
    }

    #[test]
    fn dragging_vinyl_record_scrubs_timeline_clockwise_and_counterclockwise() {
        let mut rt = music_window(
            (992., 558.),
            "[00:05]第一句\n[00:20]第二句\n[00:40]第三句\n[01:00]第四句",
        );
        rt.update(|s, tx| {
            s.media.duration = 200.;
            s.media.time = 40.;
            s.hide(tx);
        });
        rt.frame(0.6);
        let art = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("music-artwork"))
            .unwrap()
            .rect;
        let cx = art[0] + art[2] * 0.5;
        let cy = art[1] + art[3] * 0.5;
        let r = art[2] * 0.36;

        // 1. Clockwise drag from 12 o'clock -> 3 o'clock -> 6 o'clock moves time FORWARD!
        rt.pointer_move(cx, cy - r);
        rt.pointer_down(cx, cy - r);
        rt.frame(0.05);
        rt.pointer_move(cx + r, cy);
        rt.frame(0.05);
        rt.pointer_move(cx, cy + r);
        rt.frame(0.05);
        let fwd_time = rt.state.scrub.map_or(rt.state.media.time, |sc| sc.time);
        assert!(
            fwd_time > 48.,
            "clockwise vinyl drag must advance timeline forward, got {fwd_time}"
        );
        rt.pointer_up(cx, cy + r);
        rt.frame(0.1);
        assert!(rt.state.scrub.is_none());
        assert!(
            rt.state.media.time > 48.,
            "released clockwise scrub must commit forward time, got {}",
            rt.state.media.time
        );

        // 2. Counter-clockwise drag from 3 o'clock -> 12 o'clock -> 9 o'clock rewinds BACKWARD!
        let before_rewind = rt.state.media.time;
        rt.pointer_move(cx + r, cy);
        rt.pointer_down(cx + r, cy);
        rt.frame(0.05);
        rt.pointer_move(cx, cy - r);
        rt.frame(0.05);
        rt.pointer_move(cx - r, cy);
        rt.frame(0.05);
        let rev_time = rt.state.scrub.map_or(rt.state.media.time, |sc| sc.time);
        assert!(
            rev_time < before_rewind - 8.,
            "counter-clockwise vinyl drag must rewind timeline, before={before_rewind} got={rev_time}"
        );
        rt.pointer_up(cx - r, cy);
        rt.frame(0.1);
        assert!(rt.state.media.time < before_rewind - 8.);
    }

    #[test]
    fn floating_music_island_opens_smoothly_and_rebounds_after_click() {
        let mut state = AudioOverlayState::default();
        state.snap.loaded = true;
        state.snap.title = "Lost".into();
        state.snap.settings.motion = true;
        state.snap.settings.volume_compact = true;
        let mut rt = Runtime::with_text(
            state,
            audio_overlay_view,
            (AUDIO_OVERLAY_W, AUDIO_OVERLAY_H),
            Env {
                system_dark: true,
                scale: 1.25,
            },
            rune::text::TextSystem::new(crate::system_font::FONTS, crate::system_font::families()),
        );
        let surface = |rt: &Runtime<AudioOverlayState>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("audio-island-surface"))
                .unwrap()
        };
        rt.frame(0.);
        rt.frame(1.);
        let resting = surface(&rt).rect;
        let (x, y) = rt.find("audio-island-surface").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.07);
        let opening = surface(&rt).rect;
        rt.frame(0.9);
        let expanded = surface(&rt).rect;
        assert!(resting[3] < opening[3] && opening[3] < expanded[3]);

        // The same surface also handles dragging the floating window.
        rt.pointer_down(x, y);
        rt.frame(0.10);
        let pressed = surface(&rt).rect;
        assert!(
            pressed[2] < expanded[2] && pressed[3] < expanded[3],
            "expected a visible press: {expanded:?} -> {pressed:?}"
        );
        rt.pointer_up(x, y);
        rt.frame(0.07);
        let releasing = surface(&rt).rect;
        assert!(
            pressed[2] < releasing[2] && releasing[2] < expanded[2],
            "expected a gradual release: {pressed:?} -> {releasing:?} -> {expanded:?}"
        );
        rt.frame(0.8);
        assert_eq!(surface(&rt).rect, expanded);

        let (mx, my) = rt.find("audio-mute").unwrap();
        rt.pointer_move(mx, my);
        rt.frame(0.5);
        assert!(rt.state.snap.volume_expanded && rt.find("audio-live-volume").is_some());
        rt.pointer_leave();
        rt.frame(0.9);
        assert_eq!(surface(&rt).rect, resting);
    }

    #[test]
    fn unified_mini_mode_routes_video_to_pip_and_audio_to_lyric_island() {
        let dir = std::env::temp_dir().join(format!("ktp-audio-island-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("03. 张震岳 - 爱我别走.flac");
        let clip = dir.join("04. 潮汐之外.mkv");
        std::fs::write(&song, b"flac").unwrap();
        std::fs::write(&clip, b"mkv").unwrap();
        std::fs::write(
            dir.join("03. 张震岳 - 爱我别走.lrc"),
            "[00:18.50]爱我别走\n[00:35.00]\n[00:52.00]我到了这个时候还是一样 夜里的寂寞容易叫人悲伤\n",
        )
        .unwrap();

        let mut rt = fixture((992., 558.));
        // 1. Video routes to VideoPip.
        tap(&mut rt, "pip");
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::VideoPip);
        assert!(rt.state.pip && rt.find("pip-overlay").is_some() && rt.find("audio-island").is_none());

        // Exit back to main window and load audio with embedded albumart-only video track.
        rt.key(Key::Escape.into());
        rt.frame(0.15);
        rt.update(|s, tx| {
            s.ready = true;
            s.open(song.clone(), tx);
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 284.;
            s.media.time = 5.0;
            s.media.album_art_only = true;
            s.media.video = Some(ktp_core::VideoInfo {
                width: 600,
                height: 600,
                codec: "MJPEG".into(),
                fps: None,
                decoder: None,
            });
            s.media.audio = Some(ktp_core::AudioInfo {
                title: Some("爱我别走".into()),
                artist: Some("张震岳".into()),
                album: Some("秘密基地".into()),
                codec: Some("FLAC".into()),
                sample_rate: Some(44100),
                channels: Some(2),
                bitrate: Some(942_000),
                embedded_lyrics: None,
            });
            s.sync_audio_assets();
        });
        rt.frame(0.15);
        assert!(rt.state.is_audio_media());
        rt.key(Key::Text("i".into()).into());
        rt.frame(0.8);
        assert!(rt.find("info-audio-codec").is_some() && rt.find("info-resolution").is_none());
        assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("44100 Hz")));
        rt.key(Key::Escape.into());
        rt.frame(0.5);
        assert!(
            rt.state.lyrics.current.is_some(),
            "expected local lrc loaded for {:?}",
            rt.state.media.file
        );

        // 2. Audio routes to Top Floating Audio Dynamic Island (even with album_art_only!).
        rt.pointer_leave();
        rt.key(Key::Text("p".into()).into());
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::AudioIsland);
        assert!(
            !rt.state.pip
                && rt.find("audio-island").is_some()
                && rt.find("audio-island-surface").is_some()
                && rt.find("pip-overlay").is_none()
        );
        assert!(rt.find("audio-island-cover").is_some() && rt.find("audio-island-progress").is_some());

        let joined = |rt: &Runtime<Player>| -> String {
            rt.elements()
                .iter()
                .filter_map(|e| e.text.as_deref())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let rect_of = |rt: &Runtime<Player>, key: &str| -> [f32; 4] {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // During intro (5.0s), falls back gracefully to Song Title + Artist.
        let intro = joined(&rt);
        assert!(
            intro.contains("爱我别走") && intro.contains("张震岳"),
            "expected title & artist during intro: {intro}"
        );

        // The inset record stays concentric with the left cap. Lyrics retain their own center.
        rt.update(|s, tx| {
            s.media.time = 19.0;
            tx.instant();
        });
        rt.frame(0.5);
        assert!(
            joined(&rt).contains("爱我别走"),
            "expected short lyric line: {}",
            joined(&rt)
        );
        let canvas_w = rect_of(&rt, "audio-island")[2];
        let short_surf = rect_of(&rt, "audio-island-surface");
        let short_cover = rect_of(&rt, "audio-island-cover");
        let short_stage = rect_of(&rt, "audio-lyric-stage");
        assert!(
            ((short_surf[0] + short_surf[2] * 0.5) - canvas_w * 0.5).abs() <= 1.0,
            "capsule must be horizontally centered on canvas: {short_surf:?} in {canvas_w}"
        );
        assert!(
            (short_cover[0] - short_surf[0] - 5.).abs() <= 0.5
                && (short_cover[1] - short_surf[1] - 5.).abs() <= 0.5
                && (short_cover[2] - 30.).abs() <= 0.5
                && (short_cover[3] - 30.).abs() <= 0.5,
            "expected a 30pt record inset by 5pt: {short_cover:?} in {short_surf:?}"
        );
        // Lyric stage sits optically balanced in the post-disc zone `[disc_right .. surf_right]`
        // (11pt past the 30pt disc right edge, 20pt before the curved right cap).
        let assert_optically_balanced = |surf: [f32; 4], cover: [f32; 4], stage: [f32; 4], tag: &str| {
            let disc_right = cover[0] + cover[2];
            let left_gap = stage[0] - disc_right;
            let right_gap = (surf[0] + surf[2]) - (stage[0] + stage[2]);
            assert!(
                (left_gap - 11.0).abs() <= 1.0 && (right_gap - 20.0).abs() <= 1.0,
                "{tag}: expected optical post-disc margins (left=11, right=20), got left={left_gap}, right={right_gap} (surf={surf:?}, cover={cover:?}, stage={stage:?})"
            );
        };
        assert_optically_balanced(short_surf, short_cover, short_stage, "short lyric");

        // At 40.0s -> empty timestamp interlude resets back to FULL Title + Artist!
        rt.update(|s, tx| {
            s.media.time = 40.0;
            tx.instant();
        });
        rt.frame(0.5);
        assert!(joined(&rt).contains("爱我别走") && joined(&rt).contains("张震岳"));
        let title_surf = rect_of(&rt, "audio-island-surface");
        let title_cover = rect_of(&rt, "audio-island-cover");
        let title_stage = rect_of(&rt, "audio-lyric-stage");
        assert_optically_balanced(title_surf, title_cover, title_stage, "title+artist");

        // At 53.0s -> long lyric dynamically widens the centered pill capsule!
        rt.update(|s, tx| {
            s.media.time = 53.0;
            tx.instant();
        });
        rt.frame(0.5);
        assert!(joined(&rt).contains("我到了这个时候还是一样"));
        let long_surf = rect_of(&rt, "audio-island-surface");
        let long_cover = rect_of(&rt, "audio-island-cover");
        let long_stage = rect_of(&rt, "audio-lyric-stage");
        assert!(
            long_surf[2] > short_surf[2] + 100.,
            "expected capsule width to grow with longer lyric: short={} -> long={}",
            short_surf[2],
            long_surf[2]
        );
        assert!(
            ((long_surf[0] + long_surf[2] * 0.5) - canvas_w * 0.5).abs() <= 1.0,
            "widened capsule must stay centered on canvas: {long_surf:?} in {canvas_w}"
        );
        assert_optically_balanced(long_surf, long_cover, long_stage, "long lyric");

        // Hovering during a short lyric opens the baseline 376px card, and advancing to a long
        // lyric dynamically widens the expanded card in place without truncating!
        rt.update(|s, tx| {
            s.media.time = 19.0;
            tx.instant();
        });
        rt.frame(0.5);
        let short_hover_surf = rect_of(&rt, "audio-island-surface");
        let cx = short_hover_surf[0] + short_hover_surf[2] * 0.5;
        let cy = short_hover_surf[1] + short_hover_surf[3] * 0.5;
        rt.pointer_move(cx, cy);
        rt.frame(0.5);
        let exp_short_surf = rect_of(&rt, "audio-island-surface");
        let exp_cover = rect_of(&rt, "audio-island-cover");
        assert!(
            exp_short_surf[3] >= 120. && exp_short_surf[2] >= 360.,
            "expanded audio island should be a generous card, got {exp_short_surf:?}"
        );
        assert!(
            (exp_cover[2] - exp_cover[3]).abs() <= 0.5 && exp_cover[2] >= 54.,
            "expanded disc must remain a true circular vinyl disc: {exp_cover:?}"
        );
        assert!(
            rt.find("audio-island-controls").is_some()
                && rt.find("audio-scrub").is_some()
                && rt.find("audio-exp-lyric-stage").is_some()
                && rt.find("audio-exit").is_none()
                && rt.find("audio-island-progress").is_none()
        );

        // Let the card finish its entrance before comparing the stationary controls.
        rt.frame(0.6);
        let play = rect_of(&rt, "audio-play");
        let rail = rect_of(&rt, "audio-scrub");
        let mute = rt.find("audio-mute").unwrap();
        rt.pointer_move(mute.0, mute.1);
        rt.frame(0.5);
        let slider = rect_of(&rt, "audio-live-volume");
        assert!(slider[2] > 90. && slider[0] + slider[2] < rect_of(&rt, "audio-prev")[0]);
        assert_eq!(rect_of(&rt, "audio-play"), play);
        assert_eq!(rect_of(&rt, "audio-scrub"), rail);
        assert!(rt.find("audio-exp-vol-fill").is_some());
        let was_muted = rt.state.media.muted;
        tap(&mut rt, "audio-mute");
        assert_ne!(rt.state.media.muted, was_muted);
        let mid = slider[0] + slider[2] * 0.5;
        rt.pointer_move(mid, mute.1);
        rt.pointer_down(mid, mute.1);
        rt.frame(0.1);
        assert!(rt.state.adjusting_volume && (rt.state.media.volume - 50.).abs() <= 1.);
        rt.pointer_move(slider[0] + slider[2] + 24., mute.1);
        rt.frame(0.4);
        assert_eq!(rt.state.media.volume, 100.);
        assert!(rt.state.island.volume_stretch > 0.);
        rt.pointer_up(mid, mute.1);
        rt.frame(0.1);
        assert!(!rt.state.adjusting_volume && rt.state.island.volume_stretch == 0.);
        rt.pointer_move(cx, cy);
        rt.frame(1.5);
        assert!(rt.find("audio-live-volume").is_none() && rt.find("audio-mute").is_some());
        assert_eq!(rect_of(&rt, "audio-scrub"), rail);

        // Advance to long lyric while STILL expanded -> card dynamically widens cleanly!
        rt.update(|s, tx| {
            s.media.time = 53.0;
            tx.instant();
        });
        rt.frame(0.5);
        let exp_surf = rect_of(&rt, "audio-island-surface");
        assert!(joined(&rt).contains("我到了这个时候还是一样"));
        assert!(
            exp_surf[2] > exp_short_surf[2] + 40.,
            "expanded card should dynamically widen for long lyrics: short={} -> long={}",
            exp_short_surf[2],
            exp_surf[2]
        );
        // Never overflows canvas bounds!
        let canvas = rect_of(&rt, "audio-island");
        assert!(
            exp_surf[0] >= 0.
                && exp_surf[1] >= 0.
                && exp_surf[0] + exp_surf[2] <= canvas[2]
                && exp_surf[1] + exp_surf[3] <= canvas[3],
            "expanded audio island must never overflow canvas: {exp_surf:?} in {canvas:?}"
        );

        // Clicking Play Order inside the expanded card NEVER collapses OR shifts the island!
        let before_order_w = exp_surf[2];
        tap(&mut rt, "audio-order");
        rt.frame(0.15);
        let after_order_surf = rect_of(&rt, "audio-island-surface");
        assert!(
            rt.find("audio-island-controls").is_some()
                && rt.find("audio-exp-order-badge").is_some()
                && after_order_surf[3] >= 120.
                && (after_order_surf[2] - before_order_w).abs() < 0.5,
            "switching play order must keep the expanded audio island open & steady: before={before_order_w}, after={after_order_surf:?}"
        );

        // Wheel over the expanded card shows inline liquid volume WITHOUT collapsing the card!
        rt.wheel_event(rune::WheelEvent::new(0., 48.).at(cx, cy).notch(true));
        rt.frame(0.1);
        assert!(
            rt.find("audio-live-volume").is_some()
                && rt.find("audio-scrub").is_some()
                && rt.find("audio-island-controls").is_some()
                && rect_of(&rt, "audio-island-surface")[3] >= 120.
        );

        // Clicking the circular spinning vinyl disc in expanded state returns directly to main window!
        rt.frame(1.5);
        rt.pointer_move(cx, cy);
        rt.frame(0.5);
        tap(&mut rt, "audio-island-cover");
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::None);

        // 3. When minimize_to_mini is enabled, clicking "min" while playing audio enters AudioIsland.
        rt.update(|s, _| s.settings.minimize_to_mini = true);
        rt.frame(0.1);
        tap(&mut rt, "min");
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::AudioIsland);

        // 4. Switching from audio to real video while in AudioIsland auto-routes to VideoPip!
        rt.update(|s, tx| {
            s.open(clip.clone(), tx);
        });
        rt.frame(0.15);
        assert_eq!(rt.state.mini_mode, crate::MiniMode::VideoPip);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_island_edge_aware_expansion_pins_screen_edges_and_never_overflows() {
        let mut rt = window(Player::new(None), (AUDIO_OVERLAY_W, AUDIO_OVERLAY_H));
        rt.update(|s, tx| {
            s.ready = true;
            s.media.file = Some(std::path::Path::new("01. Queen - Bohemian Rhapsody.flac").into());
            s.media.phase = ktp_core::Phase::Playing;
            s.media.duration = 355.;
            s.media.time = 10.;
            s.media.album_art_only = true;
            s.lyrics.query = Some(crate::lyrics::SongQuery {
                title: "Bohemian Rhapsody".into(),
                artist: Some("Queen".into()),
                album: Some("A Night at the Opera".into()),
                duration: 355.,
            });
            s.enter_mini(tx);
        });
        rt.frame(0.3);

        let rect_of = |rt: &Runtime<Player>, key: &str| -> [f32; 4] {
            rt.elements()
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
                .rect
        };

        // 1. Verify FULL song title + artist are displayed cleanly without chopping artist.
        let stage = rect_of(&rt, "audio-lyric-stage");
        let artist_style = TextStyle::new(12., 400.).lh(17.);
        let expected_w = rune::text::advance("Bohemian Rhapsody", TextStyle::new(14., 450.).lh(20.))
            + 5.
            + rune::text::advance("·", artist_style)
            + 5.
            + rune::text::advance("Queen", artist_style);
        assert!(
            stage[2] >= expected_w,
            "resting stage ({}) must fit full title + artist ({expected_w}) without truncation",
            stage[2]
        );

        // 2. Test all 4 edge anchors: pinned edge must stay fixed while expansion blooms inward!
        for (anchor, pin_left, pin_right, pin_top, pin_bottom) in [
            (DockAnchor { x: AnchorX::Center, y: AnchorY::Top }, false, false, true, false),
            (DockAnchor { x: AnchorX::Center, y: AnchorY::Bottom }, false, false, false, true),
            (DockAnchor { x: AnchorX::Left, y: AnchorY::Top }, true, false, true, false),
            (DockAnchor { x: AnchorX::Right, y: AnchorY::Bottom }, false, true, false, true),
        ] {
            rt.update(|s, tx| {
                s.island.audio_island_anchor = anchor;
                s.island.audio_island_hovered = false;
                s.island.audio_island_hover_w = 0.;
                tx.instant();
            });
            rt.frame(0.5);
            let rest = rect_of(&rt, "audio-island-surface");

            rt.update(|s, tx| {
                s.island.audio_island_hovered = true;
                s.island.audio_island_hover_w = rest[2];
                tx.instant();
            });
            rt.frame(0.5);
            let exp = rect_of(&rt, "audio-island-surface");

            assert!(
                exp[0] >= 0.
                    && exp[1] >= 0.
                    && exp[0] + exp[2] <= AUDIO_OVERLAY_W
                    && exp[1] + exp[3] <= AUDIO_OVERLAY_H,
                "expanded card overflowed canvas for {anchor:?}: {exp:?}"
            );
            if pin_top {
                assert!((exp[1] - rest[1]).abs() < 1.0 && exp[1] + exp[3] > rest[1] + rest[3] + 60.);
            }
            if pin_bottom {
                assert!(
                    ((exp[1] + exp[3]) - (rest[1] + rest[3])).abs() < 1.0 && exp[1] < rest[1] - 60.,
                    "bottom anchor must bloom UPWARD: rest={rest:?} exp={exp:?}"
                );
            }
            if pin_left {
                assert!(
                    (exp[0] - rest[0]).abs() < 1.0 && exp[0] + exp[2] > rest[0] + rest[2] + 40.,
                    "left anchor must bloom RIGHTWARD: rest={rest:?} exp={exp:?}"
                );
            }
            if pin_right {
                assert!(
                    ((exp[0] + exp[2]) - (rest[0] + rest[2])).abs() < 1.0 && exp[0] < rest[0] - 40.,
                    "right anchor must bloom LEFTWARD: rest={rest:?} exp={exp:?}"
                );
            }
        }

        // 3. Verify screen-edge auto-detection & clamping against a 1920x1040 monitor work area.
        let work = [0., 0., 1920., 1040.];
        let (a_top, f_top) = resolve_anchor_and_frame([860., 12., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_top, DockAnchor { x: AnchorX::Center, y: AnchorY::Top });
        assert!(f_top[0] >= 0. && f_top[1] >= 0. && f_top[0] + AUDIO_OVERLAY_W <= 1920.);

        let (a_bot, f_bot) = resolve_anchor_and_frame([860., 1010., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_bot, DockAnchor { x: AnchorX::Center, y: AnchorY::Bottom });
        assert!(f_bot[1] + AUDIO_OVERLAY_H <= 1040. && f_bot[1] >= 0.);

        let (a_left, f_left) = resolve_anchor_and_frame([-40., 300., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_left, DockAnchor { x: AnchorX::Left, y: AnchorY::Top });
        assert!(f_left[0] >= 0.);

        let (a_br, f_br) = resolve_anchor_and_frame([1850., 1020., 200., 40.], work, AUDIO_OVERLAY_W, AUDIO_OVERLAY_H);
        assert_eq!(a_br, DockAnchor { x: AnchorX::Right, y: AnchorY::Bottom });
        assert!(f_br[0] + AUDIO_OVERLAY_W <= 1920. && f_br[1] + AUDIO_OVERLAY_H <= 1040.);
    }

    #[test]
    fn scoped_equalizer_isolates_audio_and_video_settings_and_supports_band_drag() {
        use crate::settings::{EqPreset, EqScope, EqScopeMode};

        // 1. Video playback uses Global Video EQ by default from the expanded dock button.
        let mut rt = fixture((992., 558.));
        rt.frame(0.3);
        assert!(rt.find("equalizer").is_some(), "expanded video dock must expose equalizer button");
        tap(&mut rt, "equalizer");
        rt.frame(0.3);
        assert_eq!(rt.state.panel, Some(Panel::Equalizer));
        assert!(rt.find("equalizer-flyout").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("视频均衡器"))
        );

        tap(&mut rt, "eq-preset-builtin-vocal");
        rt.frame(0.2);
        assert!(rt.state.settings.video_eq.enabled);
        assert_eq!(rt.state.settings.video_eq.preset, EqPreset::Vocal);
        assert!(!rt.state.settings.audio_eq.enabled);

        // 2. Switching to audio media activates Global Audio EQ independently.
        rt.update(|s, tx| {
            s.media.video = None;
            s.media.album_art_only = false;
            s.media.audio = Some(ktp_core::AudioInfo {
                title: Some("潮汐之外".into()),
                artist: Some("测试乐队".into()),
                ..Default::default()
            });
            s.media.tracks = vec![ktp_core::Track {
                id: 1,
                title: "FLAC".into(),
                audio: true,
            }]
            .into();
            tx.instant();
        });
        rt.frame(0.3);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("音乐均衡器"))
        );
        tap(&mut rt, "eq-preset-builtin-bass");
        rt.frame(0.2);
        assert!(rt.state.settings.audio_eq.enabled);
        assert_eq!(rt.state.settings.audio_eq.preset, EqPreset::Bass);
        assert_eq!(rt.state.settings.video_eq.preset, EqPreset::Vocal);

        // 3. Dragging band 0 creates a custom curve -> save it into the preset pool!
        let band0 = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("eq-band-0"))
            .unwrap()
            .rect;
        let bx = band0[0] + band0[2] * 0.5;
        let top_y = band0[1] + 14.;
        rt.pointer_down(bx, top_y);
        rt.pointer_move(bx, top_y);
        rt.pointer_up(bx, top_y);
        rt.frame(0.2);
        assert_eq!(rt.state.settings.audio_eq.preset, EqPreset::Custom);
        assert!(rt.state.settings.audio_eq.bands[0] >= 20);

        tap(&mut rt, "eq-action-save");
        rt.frame(0.2);
        assert!(rt.find("eq-save-drawer").is_some());
        rt.update(|s, _| {
            s.eq_save_input = rune::TextEdit::new("我的深夜调音");
        });
        rt.frame(0.1);
        tap(&mut rt, "eq-save-confirm");
        rt.frame(0.2);
        assert!(
            rt.state
                .eq_store
                .presets
                .iter()
                .any(|p| p.name == "我的深夜调音" && p.bands[0] >= 20),
            "custom preset must be saved to preset pool"
        );

        // 4. Import an AI/JSON preset directly through the inline import drawer!
        tap(&mut rt, "eq-action-import");
        rt.frame(0.2);
        assert!(rt.find("eq-import-drawer").is_some());
        rt.update(|s, _| {
            s.eq_import_input = rune::TextEdit::new(
                r#"{"name": "AI 通透女声", "bands": [-1, 0, 1, 2, 3.5, 4, 3, 2, 1, 0]}"#,
            );
        });
        rt.frame(0.1);
        tap(&mut rt, "eq-import-confirm");
        rt.frame(0.2);
        assert!(
            rt.state
                .eq_store
                .presets
                .iter()
                .any(|p| p.name == "AI 通透女声"),
            "imported AI preset must appear in preset pool"
        );
        assert_eq!(rt.state.settings.audio_eq.bands[5], 8);

        // 5. Manage mode lets users delete built-in presets and restore them cleanly.
        tap(&mut rt, "eq-action-manage");
        rt.frame(0.2);
        tap(&mut rt, "eq-del-builtin-jazz");
        rt.frame(0.2);
        assert!(!rt.state.eq_store.presets.iter().any(|p| p.id == "builtin-jazz"));
        assert!(rt.find("eq-action-restore").is_some());
        tap(&mut rt, "eq-action-restore");
        rt.frame(0.2);
        assert!(rt.state.eq_store.presets.iter().any(|p| p.id == "builtin-jazz"));

        // 6. Settings page supports switching scope mode: Global / Playlist / File.
        rt.key(Key::Function(2).into());
        rt.frame(0.3);
        tap(&mut rt, "settings-search");
        rt.key(Key::Text("均衡器".into()).into());
        rt.frame(0.2);
        assert!(rt.find("settings-equalizer").is_some());
        assert_eq!(rt.state.settings.eq_scope_mode, EqScopeMode::Global);
        tap(&mut rt, "eq-scope-mode-dropdown");
        rt.frame(0.15);
        assert!(rt.find("eq-scope-mode-menu").is_some());
        tap(&mut rt, "eq-scope-mode-1");
        rt.frame(0.2);
        assert_eq!(rt.state.settings.eq_scope_mode, EqScopeMode::Playlist);
        tap(&mut rt, "eq-scope-mode-dropdown");
        rt.frame(0.15);
        tap(&mut rt, "eq-scope-mode-2");
        rt.frame(0.2);
        assert_eq!(rt.state.settings.eq_scope_mode, EqScopeMode::File);
        assert_eq!(rt.state.eq_settings_scope, EqScope::Audio);
        tap(&mut rt, "eq-scope-video");
        rt.frame(0.2);
        assert_eq!(rt.state.eq_settings_scope, EqScope::Video);

        // Per-file scope isolates each file's EQ from global audio_eq!
        rt.update(|s, tx| {
            s.appearance(false, tx);
            s.media.file = Some(std::path::PathBuf::from("C:\\Music\\TrackA.flac").into());
            s.panel = Some(Panel::Equalizer);
            s.eq_panel_mode = crate::EqPanelMode::None;
            tx.instant();
        });
        rt.frame(0.2);
        tap(&mut rt, "eq-preset-builtin-rock");
        rt.frame(0.2);
        assert_eq!(
            rt.state
                .eq_store
                .file_get("c:\\music\\tracka.flac")
                .unwrap()
                .bands,
            EqPreset::Rock.half_db_bands()
        );
        // Global audio_eq stayed on the AI preset and was NOT overwritten by per-file edit!
        assert_eq!(rt.state.settings.audio_eq.bands[5], 8);
    }

    #[test]
    fn stress_state_machine_chaos_and_extreme_viewports() {
        let assert_sane_rects = |rt: &Runtime<Player>, ctx: &str| {
            for e in rt.elements() {
                for v in e.rect {
                    assert!(
                        v.is_finite(),
                        "non-finite rect {:?} on {:?} during {ctx}",
                        e.rect,
                        e.key
                    );
                }
                assert!(
                    e.rect[2] >= 0. && e.rect[3] >= 0.,
                    "negative dimensions {:?} on {:?} during {ctx}",
                    e.rect,
                    e.key
                );
            }
        };

        let mut rt = window(Player::new(None), (992., 558.));
        // 1. Welcome -> New Playlist modal -> close -> Settings all tabs & dropdowns across all TextScales.
        for &scale in &[
            crate::settings::TextScale::Compact,
            crate::settings::TextScale::Standard,
            crate::settings::TextScale::Comfortable,
            crate::settings::TextScale::Large,
        ] {
            rt.update(|s, tx| {
                s.settings.text_scale = scale;
                s.settings.scheme = if matches!(scale, crate::settings::TextScale::Large) {
                    rune::ColorScheme::Dark
                } else {
                    rune::ColorScheme::Light
                };
                s.appearance(true, tx);
            });
            rt.frame(0.15);
            for tab in [
                crate::SettingsTab::Appearance,
                crate::SettingsTab::Island,
                crate::SettingsTab::Playback,
                crate::SettingsTab::Library,
                crate::SettingsTab::Help,
                crate::SettingsTab::About,
            ] {
                rt.update(|s, tx| {
                    s.settings_tab = tab;
                    s.settings_dropdown = match tab {
                        crate::SettingsTab::Appearance => Some("text-scale"),
                        crate::SettingsTab::Island => Some("delay"),
                        crate::SettingsTab::Playback => Some("eq-scope-mode"),
                        _ => None,
                    };
                    tx.instant();
                });
                rt.frame(0.1);
                assert_sane_rects(&rt, &format!("settings-{scale:?}-{tab:?}"));
            }
        }

        // 2. Rapidly test extreme viewport sizes across Video, Audio, Settings dialog, EQ, PiP & Audio Island.
        let viewports = [(320., 200.), (400., 280.), (784., 468.), (992., 558.), (1920., 1080.)];
        for (vw, vh) in viewports {
            let mut v_rt = fixture((vw, vh));
            v_rt.frame(0.1);
            assert_sane_rects(&v_rt, &format!("video-{vw}x{vh}"));
            v_rt.update(|s, tx| {
                s.expand(tx);
                s.show(Panel::Equalizer);
                s.set_eq_panel_mode(crate::EqPanelMode::Import, tx);
            });
            v_rt.frame(0.15);
            assert_sane_rects(&v_rt, &format!("video-eq-{vw}x{vh}"));
            v_rt.update(|s, tx| {
                s.appearance(true, tx);
                s.settings_tab = crate::SettingsTab::Playback;
                s.settings_dropdown = Some("jump");
            });
            v_rt.frame(0.15);
            assert_sane_rects(&v_rt, &format!("video-settings-dialog-{vw}x{vh}"));
            v_rt.update(|s, tx| {
                s.appearance(false, tx);
                s.enter_mini(tx);
            });
            v_rt.frame(0.15);
            assert_sane_rects(&v_rt, &format!("video-pip-{vw}x{vh}"));
        }

        // 3. 120-step rapid state-machine chaos storm on Audio + Video + Flyouts + A-B + Rotate + Volume overscroll.
        let mut chaos = fixture((992., 558.));
        chaos.frame(0.1);
        for step in 0..120 {
            chaos.update(|s, tx| match step % 12 {
                0 => s.expand(tx),
                1 => s.show(Panel::Equalizer),
                2 => s.set_eq_panel_mode(crate::EqPanelMode::Save, tx),
                3 => s.set_eq_panel_mode(crate::EqPanelMode::Manage, tx),
                4 => s.show(Panel::Tracks),
                5 => s.show(Panel::Info),
                6 => s.appearance(true, tx),
                7 => s.escape_settings(tx),
                8 => s.rotate_video(tx),
                9 => s.cycle_ab_loop(tx),
                10 => {
                    s.media.volume = if step % 24 == 10 { 0. } else { 100. };
                    s.change_volume(if step % 24 == 10 { -10. } else { 10. }, tx);
                }
                _ => {
                    s.panel = None;
                    s.enter_mini(tx);
                    s.exit_mini(tx);
                }
            });
            chaos.frame(0.05);
            if step % 15 == 0 {
                assert_sane_rects(&chaos, &format!("chaos-step-{step}"));
            }
        }
        assert_sane_rects(&chaos, "chaos-final");
    }

    #[test]
    fn stress_paused_video_and_audio_settle_to_zero_idle_redraw() {
        // Paused video should settle after toast/transition timers expire and stop marking frames dirty.
        let mut vid = fixture((992., 558.));
        vid.update(|s, tx| {
            s.media.phase = ktp_core::Phase::Paused;
            s.toast = None;
            s.return_frame = None;
            tx.instant();
        });
        for _ in 0..30 {
            vid.frame(0.2);
        }
        let mut dirty_count = 0;
        for _ in 0..10 {
            let mut d = false;
            vid.update(|s, tx| {
                d = s.poll(tx.clock(), tx);
            });
            if d {
                dirty_count += 1;
            }
            vid.frame(0.2);
        }
        assert_eq!(
            dirty_count, 0,
            "paused video should not spin idle redraws after settling"
        );

        // Paused audio (main music UI) must also settle cleanly to 0 idle redraws.
        let mut aud = fixture((992., 558.));
        aud.update(|s, tx| {
            s.media.file = Some(std::path::PathBuf::from("C:\\Music\\Test.flac").into());
            s.media.video = None;
            s.media.audio = Some(ktp_core::AudioInfo {
                title: Some("Test".into()),
                artist: Some("Artist".into()),
                album: Some("Album".into()),
                codec: Some("flac".into()),
                sample_rate: Some(48_000),
                channels: Some(2),
                bitrate: Some(900_000),
                embedded_lyrics: None,
            });
            s.media.phase = ktp_core::Phase::Paused;
            s.toast = None;
            s.return_frame = None;
            tx.instant();
        });
        for _ in 0..30 {
            aud.frame(0.2);
        }
        let mut aud_dirty = 0;
        for _ in 0..10 {
            let mut d = false;
            aud.update(|s, tx| {
                d = s.poll(tx.clock(), tx);
            });
            if d {
                aud_dirty += 1;
            }
            aud.frame(0.2);
        }
        assert_eq!(
            aud_dirty, 0,
            "paused audio should not spin idle redraws after settling"
        );
    }

    #[test]
    fn update_island_appears_in_top_bar_expands_notes_and_reopens_from_about() {
        let mut rt = window(Player::new(None), (992., 558.));
        assert!(rt.find("update-island").is_none());

        // Inject a newer GitHub Release with a rich 25+ line multi-section changelog.
        let mut long_notes = String::from("## 新功能与重大改进\n");
        for n in 1..=22 {
            long_notes.push_str(&format!(
                "- 第 {n} 项更新说明：支持长文本自动换行并在更新岛内流畅向下滚动查看更多内容（Player Land v0.2.0 完整日志）\n"
            ));
        }
        rt.update(move |s, tx| {
            s.updater.set_preview_release(
                crate::updater::ReleaseInfo {
                    tag: "v0.2.0".into(),
                    title: "Player Land v0.2.0".into(),
                    notes: long_notes.clone(),
                    url: "https://github.com/zhangyuzhangyu233/Player-Land/releases/tag/v0.2.0".into(),
                    download_url: Some(
                        "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.2.0/PlayerLand-Windows-x64.zip".into(),
                    ),
                    asset_name: Some("PlayerLand-Windows-x64.zip".into()),
                    published_at: Some("2026-12-22".into()),
                    is_patch: false,
                    revision_stamp: None,
                },
                false,
            );
            tx.animated();
        });
        rt.frame(0.2);

        let pill = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island"))
            .expect("top-bar update island pill should be visible")
            .rect;
        assert!(pill[1] < 24. && pill[3] <= 34., "pill should sit cleanly inside top bar: {pill:?}");
        assert!(
            ((pill[0] + pill[2] * 0.5) - 992. * 0.5).abs() < 2.0,
            "pill should be horizontally centered"
        );

        // Clicking the pill morphs the SAME keyed `update-island` smoothly on a spring curve.
        tap(&mut rt, "update-island");
        rt.frame(0.06);
        let mid_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island"))
            .unwrap()
            .rect;
        rt.frame(0.6);
        let full_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island"))
            .unwrap()
            .rect;
        assert!(
            mid_rect[2] > pill[2] && mid_rect[3] > pill[3],
            "update island should continuously morph from pill to expanded card: pill={pill:?} mid={mid_rect:?} full={full_rect:?}"
        );
        assert!(rt.state.updater.expanded);
        assert!(rt.find("update-island-notes").is_some());
        assert!(rt.find("update-island-download").is_some());

        // Verify ALL 22 bullets exist (not cut at 18), wrap within notes_box bounds (zero horizontal overflow),
        // and scroll down smoothly via mouse wheel.
        let notes_rect = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-island-notes"))
            .unwrap()
            .rect;
        let first_before = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-note-1"))
            .unwrap()
            .rect;
        assert!(
            first_before[0] + first_before[2] <= notes_rect[0] + notes_rect[2] + 0.5,
            "wrapped note bullet must not overflow right edge: note={first_before:?} box={notes_rect:?}"
        );
        assert!(
            rt.find("update-note-22").is_some(),
            "long changelog beyond 18 lines must remain accessible by scrolling"
        );
        rt.wheel_event(
            rune::WheelEvent::new(0., -180.)
                .at(notes_rect[0] + notes_rect[2] * 0.5, notes_rect[1] + notes_rect[3] * 0.5)
                .notch(true),
        );
        rt.frame(0.15);
        let first_after = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("update-note-1"))
            .unwrap()
            .rect;
        assert!(
            first_after[1] < first_before[1] - 10.,
            "scrolling down inside update notes should move content upward: before={} after={}",
            first_before[1],
            first_after[1]
        );

        // Esc collapses the expanded update island back to the top-bar pill.
        rt.key(Key::Escape.into());
        rt.frame(0.2);
        assert!(!rt.state.updater.expanded && rt.find("update-island").is_some());

        // Re-expand and click "下载并重启更新" -> starts in-app download progress directly inside the island.
        tap(&mut rt, "update-island");
        rt.frame(0.5);
        tap(&mut rt, "update-island-download");
        rt.frame(0.2);
        assert!(rt.state.updater.download.is_active());
        assert!(rt.find("update-island-progress").is_some());
        // Collapsing while downloading keeps live percentage AND the playback-island perimeter ring visible!
        tap(&mut rt, "update-island-hide-bg");
        rt.frame(0.4);
        assert!(
            !rt.state.updater.expanded
                && rt.find("update-island").is_some()
                && rt.find("update-island-ring").is_some()
        );
        rt.update(|s, tx| {
            s.updater.set_preview_download(crate::updater::DownloadState::Idle);
            tx.instant();
        });
        rt.frame(0.1);

        // Re-expand and dismiss ("稍后提醒") hides the pill for this session.
        tap(&mut rt, "update-island");
        rt.frame(0.5);
        tap(&mut rt, "update-island-dismiss");
        rt.frame(0.2);
        assert!(rt.find("update-island").is_none());

        // Opening Settings -> About -> "查看更新" re-opens the expanded update island.
        tap(&mut rt, "settings");
        rt.frame(0.2);
        tap(&mut rt, "tab-about");
        rt.frame(0.2);
        assert!(rt.find("about-check-update").is_some());
        tap(&mut rt, "about-check-update");
        rt.frame(0.25);
        assert!(rt.state.updater.expanded && rt.find("update-island-notes").is_some());
    }
}

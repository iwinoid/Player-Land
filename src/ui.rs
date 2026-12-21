use crate::{Feedback, Panel, Player, icons::*};
use ktp_core::Command;
mod home;
mod transport;
use rune::{
    Color, Cursor, Curve, Cx, Easing, El, ScrollSpec, SurfaceFit, TextStyle, Transition, Tx, col,
    el, icon, row, text,
};
use transport::{dock, dock_top};

fn tint() -> Color {
    Color::srgb(0x67ecd6)
}
fn white() -> Color {
    Color::srgb(0xf4f9fc)
}
fn ink() -> Color {
    Color::srgb(0x0b161e)
}

fn label(value: impl Into<String>, size: f32, weight: f32) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(white())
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

fn header(s: &Player, w: f32, maximized: bool) -> El {
    let small = w < 610.;
    let side = if small { 12. } else { 22. };
    let win = if small { 36. } else { 46. };
    let mut left = row().gap(5.).center_y();
    let mut buttons = row().center_y();
    if s.media.file.is_none() {
        left = left
            .child(icon(&MARK, 27.).color(tint()))
            .child(label("KTP", 17., 730.));
        let mut keys = row()
            .gap(7.)
            .center_y()
            .child(icon(&KEYBOARD, 19.).color(white()));
        if !small {
            keys = keys.child(label("快捷键", 13., 500.));
        }
        buttons = buttons
            .child(
                button("shortcuts", "键盘快捷键  F1", keys, |s, _| {
                    s.shortcuts = !s.shortcuts;
                })
                .w(if small { 40. } else { 86. })
                .h(34.),
            )
            .child(el().size(1., 15.).mx(10.).fill(white().alpha(0.16)));
    } else {
        left = left.child(button(
            "home",
            "返回首页  Ctrl+W",
            icon(&RETURN, 20.).color(white()),
            Player::home,
        ));
        let name_w = w - 2. * side - win * 3. - 118.;
        left = left.child(
            row()
                .key("file-info")
                .role("button")
                .label("播放信息")
                .h(36.)
                .max_w(name_w)
                .px(7.)
                .gap(6.)
                .radius(10.)
                .center_y()
                .focusable(true)
                .focus_ring(2., 2., tint())
                .cursor(Cursor::Pointer)
                .hover(white().alpha(0.11))
                .fill(if s.panel == Some(Panel::Info) {
                    white().alpha(0.11)
                } else {
                    Color::TRANSPARENT
                })
                .on_press(|s: &mut Player, tx: &mut Tx| {
                    s.show(Panel::Info);
                    s.reveal(tx);
                })
                .child(
                    label(s.name(), if small { 14. } else { 16. }, 550.)
                        .max_w(name_w - 34.)
                        .truncate_fade(),
                )
                .child(icon(&DOWN, 14.).color(white().alpha(0.82)).rotate(
                    if s.panel == Some(Panel::Info) {
                        std::f32::consts::PI
                    } else {
                        0.
                    },
                )),
        );
        buttons = buttons
            .child(button(
                "open",
                "打开视频  Ctrl+O",
                icon(&FOLDER, 20.).color(white()),
                |s, tx| s.browse(false, tx),
            ))
            .child(
                el().size(1., 15.)
                    .mx(if small { 5. } else { 10. })
                    .fill(white().alpha(0.24)),
            );
    }
    buttons = buttons
        .child(
            button(
                "min",
                "最小化",
                icon(&MIN, 15.).color(white()),
                |_, tx| tx.minimize(),
            )
            .w(win),
        )
        .child(
            button(
                "max",
                if maximized { "还原" } else { "最大化" },
                icon(if maximized { &RESTORE } else { &MAX }, 15.).color(white()),
                |_, tx| tx.toggle_maximized(),
            )
            .w(win),
        )
        .child(
            button(
                "close",
                "关闭",
                icon(&CLOSE, 15.).color(white()),
                |_, tx| tx.close_window(),
            )
            .w(win)
            .hover(Color::srgb(0xc42b32)),
        );
    row()
        .key("titlebar")
        .size(w, 54.)
        .absolute(0., 0.)
        .center_y()
        .justify_between()
        .window_drag()
        .pl(side)
        .pr(4.)
        .child(left)
        .child(buttons)
}

fn option(
    key: String,
    title: String,
    selected: bool,
    f: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let mut opt = row()
        .key(key)
        .role("button")
        .label(title.clone())
        .focusable(true)
        .w_full()
        .h(35.)
        .focus_ring(1.5, 0., tint())
        .center_y()
        .px(11.)
        .justify_between()
        .radius(9.)
        .cursor(Cursor::Pointer)
        .press_scale(0.98)
        .hover(white().alpha(0.11))
        .press(white().alpha(0.16))
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.panel = None;
            s.reveal(tx);
            f(s, tx)
        })
        .child(
            label(title, 14., 500.)
                .max_w(176.)
                .truncate_fade()
                .color(if selected { tint() } else { white() }),
        );
    if selected {
        opt = opt
            .fill(tint().alpha(0.1))
            .child(icon(&CHECK, 17.).color(tint()))
    }
    opt
}

fn section(title: &str) -> El {
    row()
        .w_full()
        .h(30.)
        .px(10.)
        .center_y()
        .child(label(title, 12., 600.).color(white().alpha(0.73)))
}

fn popup(s: &Player, kind: Panel, w: f32, x: f32, y: f32) -> El {
    let mut items = vec![];
    match kind {
        Panel::Speed => {
            items.push(section("播放速度"));
            for rate in [0.5, 0.75, 1., 1.25, 1.5, 2.] {
                items.push(option(
                    format!("speed-{rate}"),
                    speed(rate),
                    s.media.speed == rate,
                    move |s, _| s.send(Command::Speed(rate)),
                ));
            }
        }
        Panel::Chapters => {
            items.push(section("章节"));
            let current = s
                .media
                .chapters
                .iter()
                .rposition(|c| c.start <= s.media.time);
            for (i, c) in s.media.chapters.iter().enumerate() {
                let start = c.start;
                items.push(option(
                    format!("chap-{i}"),
                    format!("{}    {}", clock(start), c.name),
                    Some(i) == current,
                    move |s, _| s.seek(start, true),
                ));
            }
            if s.media.chapters.is_empty() {
                items.push(section("这部影片没有章节标记"))
            }
            items.push(option(
                "browse".into(),
                "打开其他视频…".into(),
                false,
                |s, tx| s.browse(false, tx),
            ));
        }
        Panel::Tracks => {
            items.push(section("字幕"));
            items.push(option(
                "off".into(),
                "关闭字幕".into(),
                s.media.sid.is_none(),
                |s, _| s.send(Command::SelectSubtitle(None)),
            ));
            for audio in [false, true] {
                if audio {
                    if !s.media.tracks.iter().any(|t| t.audio) {
                        continue;
                    }
                    items.push(section("音轨"));
                }
                let key = if audio { "aid" } else { "sid" };
                for tr in s.media.tracks.iter().filter(|t| t.audio == audio) {
                    let active = if audio {
                        Some(tr.id) == s.media.aid
                    } else {
                        Some(tr.id) == s.media.sid
                    };
                    let id = tr.id;
                    items.push(option(
                        format!("{key}-{id}"),
                        tr.title.clone(),
                        active,
                        move |s, _| {
                            s.send(if audio {
                                Command::SelectAudio(id)
                            } else {
                                Command::SelectSubtitle(Some(id))
                            })
                        },
                    ));
                }
                if !audio {
                    items.push(option(
                        "external".into(),
                        "加载外挂字幕…".into(),
                        false,
                        |s, tx| s.browse(true, tx),
                    ))
                }
            }
        }
        Panel::Info => {
            items.push(section("播放信息"));
            if let Some(video) = &s.media.video {
                items.push(section(&format!(
                    "{} × {}   ·   {}",
                    video.width, video.height, video.codec
                )));
                if let Some(fps) = video.fps {
                    items.push(section(&format!("帧率    {fps:.2} fps")));
                }
                items.push(section(&match video.decoder.as_deref() {
                    Some("no") => String::from("软件解码"),
                    None => String::from("等待视频解码"),
                    Some(hw) => format!("硬件解码    {}", hw.to_uppercase()),
                }));
            }
            items.push(option(
                "browse".into(),
                "打开视频…".into(),
                false,
                |s, tx| s.browse(false, tx),
            ));
        }
    }
    let panel_w = 226.;
    let available = if kind == Panel::Info {
        y - 64.
    } else {
        y - 22.
    };
    let h = (items.len() as f32 * 35. + 12.).min(available);
    let pos = match kind {
        Panel::Chapters if w < transport::COMPACT => (x, y - h - 10.),
        Panel::Info => (x.min(54.), 52.),
        _ => (x + w - panel_w, y - h - 9.),
    };
    let menu = col()
        .key("flyout")
        .size(panel_w, h)
        .absolute(pos.0, pos.1)
        .radius(16.)
        .continuous_corners()
        .shadow(8., 26., Color::BLACK.alpha(0.28))
        .border(1., white().alpha(0.14))
        .backdrop_blur(16.)
        .fill(Color::srgb(0x111920).alpha(0.87))
        .padding(6.)
        .on_press(|_: &mut Player| {})
        .child(
            col()
                .w_full()
                .h(h - 12.)
                .scroll(ScrollSpec::default())
                .children(items),
        );
    floating(menu, if kind == Panel::Info { -6. } else { 8. })
}

pub fn view(s: &Player, cx: &mut Cx<Player>) -> El {
    cx.press_on_return();
    cx.keyboard_focus_only();
    let (w, h) = cx.window_size();
    let full = cx.is_full_screen();
    let mut root = el()
        .key("window")
        .size(w, h)
        .fill(Color::srgb(0x080e13))
        .hover_motion_within(
            Curve::tween(0.12, Easing::EASE_OUT),
            Curve::tween(0.18, Easing::EASE_OUT),
        )
        .on_drop_hover(|s: &mut Player, over, _| {
            s.dragging = over;
            if over {
                s.shortcuts = false;
            }
        })
        .on_drop_files(|s: &mut Player, paths, tx| {
            if let Some(file) = paths.first() {
                s.open(file.clone(), tx)
            }
        });
    if s.media.file.is_none() {
        root = root
            .child(home::view(s, w, h))
            .child(header(s, w, cx.is_maximized()));
    } else {
        root = root.on_pointer_move_local(Player::pointer_move).child(
            el().key("screen")
                .size(w, h)
                .absolute(0., 0.)
                .on_layout_tx(|s: &mut Player, [_, _, width, height], tx| {
                    if let Some(video) = &s.video {
                        video.resize(width * tx.scale(), height * tx.scale());
                    }
                    let pos = subtitle_position(width, height);
                    if pos != s.caption_pos {
                        s.caption_pos = pos;
                        if s.controls.visible() {
                            s.send(Command::SubtitlePosition(pos));
                        }
                    }
                    tx.live_only();
                })
                .native_surface(&s.surface, SurfaceFit::Fit)
                .cursor(if s.controls.visible() {
                    Cursor::Default
                } else {
                    Cursor::Hidden
                })
                .on_background_press(Player::screen_press)
                .on_double_press(|s: &mut Player, tx: &mut Tx| {
                    s.reveal(tx);
                    tx.toggle_full_screen();
                }),
        );
        if s.controls.visible() && !full {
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
                .child(floating(header(s, w, cx.is_maximized()), -9.));
        }
        if s.media.loaded() && s.controls.visible() {
            let width = transport::width(w);
            let x = (w - width) / 2.;
            let y = dock_top(w, h);
            root = root.child(dock(s, width, x, y, full));
            if let Some(panel) = s.panel {
                root = root.child(popup(s, panel, width, x, y));
            }
        } else if !s.media.loaded() {
            root = root.child(
                el().key("loading")
                    .size(w, 48.)
                    .absolute(0., (h - 48.) / 2.)
                    .center()
                    .child(label("正在打开视频…", 15., 500.)),
            );
        }
    }

    if let Some((feedback, _)) = &s.toast {
        root = root.child(feedback_view(feedback, w, h));
    }
    root
}

fn feedback_view(feedback: &Feedback, w: f32, h: f32) -> El {
    let (symbol, key) = match feedback {
        Feedback::Message(msg) => {
            let toast = el()
                .key("toast")
                .size(w, 42.)
                .absolute(0., (h * 0.155).max(56.))
                .center()
                .child(
                    el().px(16.)
                        .h(38.)
                        .center()
                        .fill(ink().alpha(0.80))
                        .radius(12.)
                        .border(1., white().alpha(0.12))
                        .shadow(5., 16., Color::BLACK.alpha(0.22))
                        .child(label(msg, 14., 500.).max_w(w - 52.).truncate_fade()),
                );
            return floating(toast, -6.);
        }
        Feedback::Playing => (&PLAY, "playing"),
        Feedback::Paused => (&PAUSE, "paused"),
    };
    let side = (h * 0.12).clamp(48., 74.);
    el().key(key)
        .size(side, side)
        .absolute((w - side) / 2., (h - side) / 2.)
        .center()
        .radius(side / 2.)
        .fill(Color::BLACK.alpha(0.5))
        .transition(Transition::asymmetric(
            Transition::scale(0.86).allow_small_scale(),
            Transition::scale(1.10),
        ))
        .transition_motion(
            Curve::tween(0.13, Easing::ENTER),
            Curve::tween(0.21, Easing::EASE_OUT),
        )
        .child(icon(symbol, side * 0.42).color(white()))
}

fn subtitle_position(w: f32, h: f32) -> u8 {
    // mpv's sub-pos is a percentage of the video output height. The dock's
    // height is in window points and takes a larger fraction in a small window.
    (100. * (dock_top(w, h) - 10.) / h).clamp(45., 88.) as u8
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
            rune::text::TextSystem::new(crate::system_font::FONTS, crate::system_font::FAMILIES),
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
            for key in ["file-info", "screen", "dock", "open", "home", "loading"] {
                assert!(rt.find(key).is_none(), "unexpected {key} on home");
            }
            tap(&mut rt, "pick-file");
            assert!(rt.file_dialog().is_some());
            rt.resolve_file_dialog(None).unwrap();
            rt.frame(0.2);
            assert!(rt.state.media.file.is_none() && rt.file_dialog().is_none());
            tap(&mut rt, "shortcuts");
            assert!(rt.find("key-guide").is_some());
            rt.key(Key::Escape.into());
            rt.frame(0.3);
            assert!(rt.find("key-guide").is_none());
            rt.key(Key::Command('o').into());
            rt.frame(0.4);
            assert!(rt.file_dialog().is_some());
        }
    }

    #[test]
    fn first_tab_reaches_the_open_button() {
        let mut rt = window(Player::new(None), (992., 558.));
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
        assert!((rt.state.scrub.unwrap() - 28.).abs() < 0.15);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert!(rt.state.scrub.is_none());
        tap(&mut rt, "volume");
        assert!((rt.state.media.volume - 50.).abs() <= 1.);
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
        assert!(rt.state.controls.visible());
        tap(&mut rt, "subs");
        assert!(rt.state.panel == Some(Panel::Tracks));
        tap(&mut rt, "screen");
        assert!(rt.state.controls.visible() && rt.state.panel.is_none());
        rt.frame(3.);
        rt.frame(0.25);
        assert!(matches!(rt.state.controls, crate::Controls::Hidden));
    }

    #[test]
    fn play_feedback_does_not_intercept_the_video_click() {
        let mut rt = fixture((992., 558.));
        rt.state.toast = Some((Feedback::Paused, 0.42));
        rt.set_full_screen(true);
        rt.frame(0.05);
        assert!(rt.find("paused").is_some());
        tap(&mut rt, "screen");
        assert!(!rt.state.controls.visible() && rt.state.toast.is_none());
    }

    #[test]
    fn holds_and_menus_suspend_idle_until_released() {
        let mut rt = fixture((992., 558.));
        for key in ["seek", "volume"] {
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
    fn captions_clear_the_dock() {
        for (w, h) in [(400., 280.), (992., 558.), (1920., 1080.), (3840., 2160.)] {
            let y = subtitle_position(w, h) as f32 * h / 100.;
            assert!(y <= dock_top(w, h) - 9.);
        }
    }
    #[test]
    fn progress_labels() {
        assert_eq!(super::clock(59.8), "00:59");
        assert_eq!(super::clock(3600.), "1:00:00");
        assert_eq!(super::clock(6618.), "1:50:18");
    }
}

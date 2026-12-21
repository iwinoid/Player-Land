use super::*;

pub(super) fn view(s: &Player, w: f32, h: f32) -> El {
    let compact = h < 400.;
    let side = ((h - 150.) * 0.57).clamp(96., 270.).min(w * 0.6);
    let gap = if compact { 14. } else { 24. };
    let title_h = if compact { 28. } else { 36. };
    let button_h = if compact { 40. } else { 46. };
    let height = side + title_h + gap + button_h;
    let top = ((h - height) / 2. + 9.).max(47.);
    let over = s.dragging;
    let bg = Color::srgb(0x0d1117);
    let mut home = el()
        .key("home-page")
        .absolute(0., 0.)
        .size(w, h)
        .radial_gradient(
            [0.5, (top + side * 0.5) / h],
            [side * 1.72, side * 1.3],
            [
                (0., Color::srgb(if over { 0x16474a } else { 0x133237 })),
                (0.52, Color::srgb(if over { 0x10292e } else { 0x101d24 })),
                (1., bg),
            ],
        );
    if s.shortcuts {
        return home.child(shortcuts(w, h));
    }
    let status = if over {
        "松开即可播放"
    } else {
        "拖入视频即可播放"
    };
    let action = row()
        .center_y()
        .gap(9.)
        .child(icon(&FOLDER, 20.).color(ink()))
        .child(label("打开视频", 15., 600.).color(ink()))
        .child(el().size(1., 14.).mx(4.).fill(ink().alpha(0.24)))
        .child(label("Ctrl+O", 13., 550.).color(ink().alpha(0.72)));
    let open = button("pick-file", "打开视频  Ctrl+O", action, |s, tx| {
        s.browse(false, tx)
    })
    .size(204., button_h)
    .radius(14.)
    .hover_scale(1.024)
    .press_scale(0.97)
    .fill(tint())
    .hover_fill(Color::srgb(0x97f5e5))
    .press_fill(Color::srgb(0x47d5be))
    .shadow(6., 19., Color::srgb(0x0e9d88).alpha(0.13));
    let badge = el()
        .key("home-mark")
        .size(side, side)
        .center()
        .hover_scale(1.045)
        .press_scale(0.965)
        .press_motion(
            Curve::tween(0.08, Easing::EASE_OUT),
            Curve::tween(0.22, Easing::ENTER),
        )
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut Player, tx: &mut Tx| s.browse(false, tx))
        .child(icon(&PRISM, side));
    let title = match &s.error {
        Some(error) if !over => label(error, 14., 500.)
            .color(Color::srgb(0xffb8aa))
            .max_w(w - 44.)
            .truncate_fade()
            .help(error),
        _ => label(status, if compact { 18. } else { 21. }, 500.).color(if over {
            tint()
        } else {
            white()
        }),
    };
    home = home.child(floating(
        col()
            .key("welcome")
            .absolute(0., top)
            .size(w, height)
            .center()
            .child(badge)
            .child(el().h(title_h).w_full().center().child(title))
            .child(el().h(gap))
            .child(open),
        10.,
    ));
    if over {
        home = home.child(
            el().key("drop-highlight")
                .absolute(9., 9.)
                .size(w - 18., h - 18.)
                .radius(14.)
                .border(2., tint().alpha(0.8)),
        );
    }
    home
}

fn shortcuts(w: f32, h: f32) -> El {
    let keys = [
        ("打开视频", "Ctrl+O"),
        ("返回首页", "Ctrl+W"),
        ("显示或隐藏播放栏", "单击画面"),
        ("播放或暂停", "空格"),
        ("后退或前进 10 秒", "←   →"),
        ("降低或提高音量", "↓   ↑"),
        ("静音", "M"),
        ("字幕与音轨", "S"),
        ("切换全屏", "双击画面 / F"),
        ("收起菜单或退出全屏", "Esc"),
    ];
    let row_h = if h < 500. { 31. } else { 36. };
    let height = (keys.len() as f32 * row_h + 62.).min(h - 76.);
    let width = (w - 44.).min(380.);
    let title = row()
        .w_full()
        .h(48.)
        .px(6.)
        .center_y()
        .justify_between()
        .child(label("播放操作", 18., 600.))
        .child(
            button(
                "dismiss-keys",
                "关闭快捷键  Esc",
                icon(&CLOSE, 15.).color(white()),
                |s, _| s.shortcuts = false,
            )
            .size(32., 32.),
        );
    let mut list = col().w_full().h(height - 62.).scroll(ScrollSpec::default());
    for (name, key) in keys {
        list = list.child(
            row()
                .h(row_h)
                .w_full()
                .px(6.)
                .center_y()
                .justify_between()
                .child(label(name, 14., 450.).color(white().alpha(0.88)))
                .child(
                    el().px(8.)
                        .h(23.)
                        .min_w(30.)
                        .center()
                        .radius(5.)
                        .border(1., white().alpha(0.11))
                        .fill(white().alpha(0.055))
                        .child(label(key, 13., 550.)),
                ),
        );
    }
    let guide = el()
        .key("key-guide")
        .absolute(0., 54.)
        .size(w, h - 54.)
        .center()
        .on_press(|s: &mut Player| s.shortcuts = false)
        .child(
            col()
                .size(width, height)
                .px(12.)
                .fill(Color::srgb(0x18222a))
                .radius(16.)
                .continuous_corners()
                .shadow(10., 32., Color::BLACK.alpha(0.24))
                .border(1., white().alpha(0.1))
                .on_press(|_: &mut Player| {})
                .child(title)
                .child(list),
        );
    floating(guide, 10.)
}

use super::*;
use crate::{
    SettingsTab,
    settings::{PlayOrder, Settings, TextScale},
};
use rune::{ColorScheme, Drag, Icon, Phase, text_input};

const TABS: [(SettingsTab, &'static str, &'static str, &'static str, &'static Icon); 6] = [
    (
        SettingsTab::Appearance,
        "tab-appearance",
        "外观",
        "主题色彩、界面字号、背景材质与动效",
        &APPEARANCE,
    ),
    (
        SettingsTab::Island,
        "tab-island",
        "播放岛",
        "控制栏显隐与音量显示",
        &MARK,
    ),
    (
        SettingsTab::Playback,
        "tab-playback",
        "播放",
        "快进步长、音量步进与进度记忆",
        &FILM,
    ),
    (
        SettingsTab::Library,
        "tab-library",
        "媒体库",
        "播放列表、播放历史与默认配置",
        &FOLDER,
    ),
    (
        SettingsTab::Help,
        "tab-help",
        "帮助",
        "键盘快捷键与播放交互说明",
        &KEYBOARD,
    ),
    (
        SettingsTab::About,
        "tab-about",
        "关于",
        "版本信息、运行架构与开源组件鸣谢",
        &INFO,
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingItem {
    Scheme,
    Accent,
    Glass,
    Motion,
    TextScale,
    Delay,
    VolumeCompact,
    VolumePercent,
    StartExpanded,
    QuietKeys,
    PlayOrder,
    JumpSecs,
    VolumeStep,
    WheelVolume,
    RememberPosition,
    LinkFolder,
    ClearRecent,
    ResetSettings,
    HelpPlaybackKeys,
    HelpWindowKeys,
    HelpTips,
    MinimizeToMini,
    OnlineLyrics,
    Equalizer,
    AboutOverview,
    AboutCredits,
}

const INDEX: [(SettingItem, SettingsTab, &'static str, &'static str); 26] = [
    (
        SettingItem::Scheme,
        SettingsTab::Appearance,
        "窗口主题",
        "外观 窗口主题 浅色 深色 暗黑 跟随系统 主题 theme dark light scheme appearance",
    ),
    (
        SettingItem::Accent,
        SettingsTab::Appearance,
        "强调色",
        "外观 强调色 配色 颜色 跟随画面 系统 薄荷 自定义 rgb hex 取色 accent color appearance",
    ),
    (
        SettingItem::Glass,
        SettingsTab::Appearance,
        "透明材质",
        "外观 透明材质 半透明 模糊 磨砂 玻璃 背景 材质 glass blur appearance",
    ),
    (
        SettingItem::Motion,
        SettingsTab::Appearance,
        "界面动效",
        "外观 界面动效 动画 弹簧 过渡 缩放 减弱动态效果 动效 音乐 流光 律动 motion animation appearance",
    ),
    (
        SettingItem::TextScale,
        SettingsTab::Appearance,
        "界面字号",
        "外观 界面字号 字号 字体 大小 缩放 紧凑 标准 舒适 大号 font size text scale typography appearance",
    ),
    (
        SettingItem::Delay,
        SettingsTab::Island,
        "播放时自动隐藏",
        "播放岛 灵动岛 播放时自动隐藏 隐藏 延迟 指针 静止 收起 控制栏 delay hide idle island",
    ),
    (
        SettingItem::VolumeCompact,
        SettingsTab::Island,
        "音量栏自动收起",
        "播放岛 灵动岛 音量栏自动收起 音量 胶囊 液态 隐藏时间 volume compact island",
    ),
    (
        SettingItem::VolumePercent,
        SettingsTab::Island,
        "展开态显示音量百分比",
        "播放岛 灵动岛 展开态显示音量百分比 音量 百分比 进度条 数字 volume percent island",
    ),
    (
        SettingItem::StartExpanded,
        SettingsTab::Island,
        "开播默认展开控制栏",
        "播放岛 灵动岛 开播默认展开控制栏 展开 折叠 初始 打开视频 start expanded island",
    ),
    (
        SettingItem::QuietKeys,
        SettingsTab::Island,
        "静默快捷键唤醒",
        "播放岛 灵动岛 静默快捷键唤醒 静默 标题栏 底部 小岛 唤醒 quiet keys island",
    ),
    (
        SettingItem::PlayOrder,
        SettingsTab::Playback,
        "默认播放顺序",
        "播放 默认播放顺序 顺序 列表循环 单集循环 单曲循环 随机播放 循环 随机 order loop shuffle playback",
    ),
    (
        SettingItem::JumpSecs,
        SettingsTab::Playback,
        "快进 / 快退步长",
        "播放 快进 快退 步长 秒 方向键 跳过 jump seek forward rewind playback",
    ),
    (
        SettingItem::VolumeStep,
        SettingsTab::Playback,
        "音量调节步进",
        "播放 音量调节步进 音量 步进 百分比 上下键 滚轮 volume step playback",
    ),
    (
        SettingItem::WheelVolume,
        SettingsTab::Playback,
        "鼠标滚轮调节音量",
        "播放 鼠标滚轮调节音量 滚轮 音量 wheel volume playback",
    ),
    (
        SettingItem::RememberPosition,
        SettingsTab::Playback,
        "记录播放进度",
        "播放 记录播放进度 进度 记忆 历史 封面 缩略图 remember position playback",
    ),
    (
        SettingItem::LinkFolder,
        SettingsTab::Library,
        "播放列表",
        "媒体库 播放列表 项目 关联 文件夹 流媒体 链接 扫描 本地 playlist project stream folder library",
    ),
    (
        SettingItem::ClearRecent,
        SettingsTab::Library,
        "最近播放记录",
        "媒体库 最近播放记录 清空 历史 记录 缓存 recent history clear library",
    ),
    (
        SettingItem::ResetSettings,
        SettingsTab::Library,
        "恢复默认设置",
        "媒体库 恢复默认设置 重置 还原 默认 配置 reset default library",
    ),
    (
        SettingItem::HelpPlaybackKeys,
        SettingsTab::Help,
        "播放与控制快捷键",
        "帮助 播放与控制快捷键 快捷键 空格 暂停 快进 快退 上一个 下一个 循环 随机 逐帧 旋转 ab 音量 静音 倍速 shortcut help",
    ),
    (
        SettingItem::HelpWindowKeys,
        SettingsTab::Help,
        "窗口与文件快捷键",
        "帮助 窗口与文件快捷键 快捷键 全屏 画中画 pip 字幕 音轨 播放信息 打开 返回首页 设置 esc ctrl f1 f2 shortcut help",
    ),
    (
        SettingItem::HelpTips,
        SettingsTab::Help,
        "交互技巧",
        "帮助 交互技巧 进度精调 精调 灵动岛 拖放 外挂字幕 压缩包 流媒体 tips help",
    ),
    (
        SettingItem::MinimizeToMini,
        SettingsTab::Island,
        "最小化按钮转为悬浮播放",
        "播放岛 灵动岛 最小化 画中画 音乐岛 悬浮 顶部 minimize pip audio island",
    ),
    (
        SettingItem::OnlineLyrics,
        SettingsTab::Playback,
        "自动联网匹配歌词",
        "播放 歌词 lrc 自动 联网 匹配 在线 同步 缓存 音乐 lyrics online music playback",
    ),
    (
        SettingItem::Equalizer,
        SettingsTab::Playback,
        "均衡器与预设池（作用域 / 导入）",
        "播放 均衡器 eq 预设 预设池 自定义 导入 导出 github ai 作用域 全局 播放列表 单曲 单文件 音效 低音 高音 人声 频段 equalizer preset import scope playback",
    ),
    (
        SettingItem::AboutOverview,
        SettingsTab::About,
        "关于 Player Land 与版本信息",
        "关于 版本 更新 检查更新 update release version about player land github kennie zhangyuzhangyu233 仓库 开源 repo 作者 开发者 主页 架构 平台 渲染 内核 数据目录 rust rune d3d12 d3d11",
    ),
    (
        SettingItem::AboutCredits,
        SettingsTab::About,
        "开源组件与技术鸣谢",
        "关于 开源 许可 协议 鸣谢 致谢 第三方 rune libmpv mpv ffmpeg lrclib autoeq equalizerapo open source credits license",
    ),
];

fn tab_meta(tab: SettingsTab) -> (&'static str, &'static Icon) {
    TABS.iter()
        .find(|(t, ..)| *t == tab)
        .map(|(_, _, title, _, glyph)| (*title, *glyph))
        .unwrap_or(("设置", &SETTINGS))
}

fn matches_query(keywords: &str, query: &str) -> bool {
    let haystack = keywords.to_lowercase();
    query
        .split_whitespace()
        .all(|token| haystack.contains(&token.to_lowercase()))
}

fn card_fill(theme: Theme) -> Color {
    if theme.light {
        Color::srgb(0xffffff).alpha(0.72)
    } else {
        white().alpha(0.045)
    }
}

fn card_border(theme: Theme) -> Color {
    theme.fg.alpha(if theme.light { 0.075 } else { 0.08 })
}

fn section_title(width: f32, title: &str, theme: Theme) -> El {
    let h = (24. * theme.layout_scale()).round();
    row()
        .size(width, h)
        .px(2.)
        .center_y()
        .child(styled_text(title, theme.ty_sub_strong()).color(theme.fg.alpha(0.72)))
}

fn setting_card(width: f32, theme: Theme) -> El {
    col()
        .w(width)
        .radius(13.)
        .continuous_corners()
        .clip_rounded(13.)
        .fill(card_fill(theme))
        .border(1., card_border(theme))
}

fn choices<const N: usize>(
    s: &Player,
    theme: Theme,
    width: f32,
    group: &'static str,
    hover_group: HoverGroup,
    hover_key: &'static str,
    active_key: &'static str,
    items: [(&str, Settings); N],
    current: Settings,
) -> El {
    let cell = (width - 3. * (N + 1) as f32) / N as f32;
    let bar_h = (32. * theme.layout_scale()).round();
    let pill_h = bar_h - 6.;
    let active_idx = items.iter().position(|(_, next)| *next == current);
    let mut wrap = el()
        .size(width, bar_h)
        .radius(8.5)
        .fill(theme.fg.alpha(if theme.light { 0.055 } else { 0.07 }))
        .on_hover_change(move |s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(hover_group, tx);
            }
        });
    if let Some(idx) = s.hover.index(hover_group)
        && idx < N
        && Some(idx) != active_idx
    {
        wrap = wrap.child(sliding_plate(
            hover_key,
            [3. + idx as f32 * (cell + 3.), 3., cell, pill_h],
            6.5,
            theme.fg.alpha(0.075),
            theme,
        ));
    }
    if let Some(idx) = active_idx {
        let mut pill = el()
            .key(active_key)
            .absolute(3. + idx as f32 * (cell + 3.), 3.)
            .size(cell, pill_h)
            .radius(6.5)
            .continuous_corners()
            .fill(theme.highlight());
        if theme.motion {
            pill = pill.frame_motion(Curve::Spring(Spring::new(0.28, 0.06)));
        }
        wrap = wrap.child(pill);
    }
    let mut bar = row()
        .key(format!("{group}-bar"))
        .size(width, bar_h)
        .center_y()
        .gap(3.)
        .px(3.);
    for (i, (name, next)) in items.into_iter().enumerate() {
        let active = Some(i) == active_idx;
        let fg = if active {
            if theme.light { white() } else { ink() }
        } else {
            theme.fg.alpha(0.84)
        };
        bar = bar.child(
            el().key(format!("{group}-{i}"))
                .size(cell, pill_h)
                .label(name)
                .role("button")
                .focusable(true)
                .focus_ring(1.5, 1., theme.highlight())
                .center()
                .radius(6.5)
                .cursor(Cursor::Pointer)
                .press_scale(0.98)
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(hover_group, i, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_dropdown = None;
                    s.apply_settings(next, tx);
                    tx.animated();
                })
                .child(styled_text(name, theme.ty_sub_strong().features("'tnum' 1")).color(fg)),
        );
    }
    wrap.child(bar)
}

fn choice_row<const N: usize>(
    s: &Player,
    theme: Theme,
    width: f32,
    wide: bool,
    title: &str,
    desc: &str,
    control_w: f32,
    group: &'static str,
    hover_group: HoverGroup,
    hover_key: &'static str,
    active_key: &'static str,
    items: [(&str, Settings); N],
    divider: bool,
) -> El {
    let wide = wide && width >= 452.;
    let seg_w = if wide {
        (control_w * theme.layout_scale().max(1.)).min(width - 188.)
    } else {
        width - 32.
    };
    let seg = choices(
        s,
        theme,
        seg_w,
        group,
        hover_group,
        hover_key,
        active_key,
        items,
        s.settings,
    );
    let mut item = if wide {
        let text_w = (width - 32. - seg_w - 16.).max(100.);
        row()
            .w(width)
            .px(16.)
            .py(11.)
            .center_y()
            .justify_between()
            .child(
                col()
                    .w(text_w)
                    .gap(2.)
                    .child(styled_text(title, theme.ty_body()).color(theme.fg).max_w(text_w))
                    .child(
                        styled_text(desc, theme.ty_sub())
                            .color(theme.fg.alpha(0.61))
                            .max_w(text_w),
                    ),
            )
            .child(seg)
    } else {
        col()
            .w(width)
            .px(16.)
            .py(11.)
            .gap(8.)
            .child(
                col()
                    .w(width - 32.)
                    .gap(2.)
                    .child(
                        styled_text(title, theme.ty_body())
                            .color(theme.fg)
                            .max_w(width - 32.),
                    )
                    .child(
                        styled_text(desc, theme.ty_sub())
                            .color(theme.fg.alpha(0.61))
                            .max_w(width - 32.),
                    ),
            )
            .child(seg)
    };
    if divider {
        item = item.border_sides([1., 0., 0., 0.], theme.fg.alpha(0.065));
    }
    item
}

/// Reusable native dropdown row block (trigger + right-aligned elevated option menu).
/// Shared by Settings tabs and the Equalizer scope mode selector.
#[allow(clippy::too_many_arguments)]
pub(super) fn dropdown_block<const N: usize>(
    s: &Player,
    theme: Theme,
    inner_w: f32,
    group: &'static str,
    title: &str,
    desc: &str,
    items: [(&'static str, Settings); N],
    trigger_min_w: f32,
) -> El {
    let active_idx = items
        .iter()
        .position(|(_, next)| *next == s.settings)
        .unwrap_or(0);
    let active_label = items[active_idx].0;
    let open = s.settings_dropdown == Some(group);
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let trigger_h = (32. * ls).round();
    let trigger_w = (trigger_min_w * ls.clamp(0.95, 1.12))
        .round()
        .min((inner_w * 0.44).max(116.));
    let text_w = (inner_w - trigger_w - 16.).max(110.);

    let trigger_fill = if open {
        if theme.light {
            Color::srgb(0xffffff)
        } else {
            white().alpha(0.115)
        }
    } else if theme.light {
        Color::srgb(0xffffff).alpha(0.86)
    } else {
        white().alpha(0.068)
    };
    let trigger_border = if open {
        accent.alpha(if theme.light { 0.68 } else { 0.72 })
    } else {
        theme.fg.alpha(if theme.light { 0.12 } else { 0.12 })
    };

    let mut trigger = el()
        .key(format!("{group}-dropdown"))
        .role("button")
        .label(format!("{title}，当前 {active_label}"))
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(trigger_w, trigger_h)
        .radius(8.5)
        .continuous_corners()
        .fill(trigger_fill)
        .border(1., trigger_border)
        .cursor(Cursor::Pointer)
        .hover(theme.fg.alpha(if theme.light { 0.045 } else { 0.095 }))
        .press(theme.fg.alpha(if theme.light { 0.085 } else { 0.14 }))
        .press_scale(0.985)
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.settings_dropdown = if s.settings_dropdown == Some(group) {
                None
            } else {
                Some(group)
            };
            s.hover.clear();
            tx.animated();
        })
        .child(
            row()
                .size(trigger_w, trigger_h)
                .pl(11.)
                .pr(9.)
                .gap(6.)
                .center_y()
                .justify_between()
                .child(
                    styled_text(active_label, theme.ty_sub_strong().features("'tnum' 1"))
                        .color(theme.fg)
                        .max_w((trigger_w - 34.).max(52.))
                        .truncate_fade(),
                )
                .child(
                    icon(if open { &CHEVRON_UP } else { &CHEVRON_DOWN }, 12.).color(if open {
                        accent
                    } else {
                        theme.fg.alpha(0.54)
                    }),
                ),
        );
    if theme.light {
        trigger = trigger.shadow(1., 3., Color::BLACK.alpha(0.045));
    }

    let head = row()
        .w(inner_w)
        .center_y()
        .justify_between()
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(styled_text(title, theme.ty_body()).color(theme.fg).max_w(text_w))
                .child(
                    styled_text(desc, theme.ty_sub())
                        .color(theme.fg.alpha(0.61))
                        .max_w(text_w),
                ),
        )
        .child(trigger);

    let mut block = col().w(inner_w).child(head);
    if open {
        let menu_w = trigger_w.min(inner_w);
        let pad = 3.5_f32;
        let opt_w = menu_w - pad * 2.;
        let opt_h = (28. * ls).round();
        let opt_gap = 1.5_f32;
        let list_h = N as f32 * opt_h + N.saturating_sub(1) as f32 * opt_gap;
        let menu_bg = if theme.light {
            Color::srgb(0xffffff)
        } else {
            Color::srgb(0x24272d)
        };

        let mut list_wrap = el()
            .size(opt_w, list_h)
            .on_hover_change(|s: &mut Player, over, tx| {
                if !over {
                    s.hover.leave_group(HoverGroup::SettingsDropdown, tx);
                }
            });
        if let Some(h_idx) = s.hover.index(HoverGroup::SettingsDropdown)
            && h_idx < N
            && h_idx != active_idx
        {
            list_wrap = list_wrap.child(sliding_plate(
                "settings-dropdown-hover",
                [0., h_idx as f32 * (opt_h + opt_gap), opt_w, opt_h],
                7.,
                theme.fg.alpha(if theme.light { 0.052 } else { 0.075 }),
                theme,
            ));
        }

        let mut opts_col = col().size(opt_w, list_h).gap(opt_gap);
        for (i, (name, next)) in items.into_iter().enumerate() {
            let selected = i == active_idx;
            let mut item_row = row()
                .key(format!("{group}-{i}"))
                .role("menuitem")
                .label(name)
                .focusable(true)
                .focus_ring(1.5, 0., accent)
                .size(opt_w, opt_h)
                .px(9.)
                .gap(8.)
                .center_y()
                .justify_between()
                .radius(7.)
                .continuous_corners()
                .cursor(Cursor::Pointer)
                .press(theme.fg.alpha(0.09))
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::SettingsDropdown, i, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_dropdown = None;
                    s.hover.clear();
                    s.apply_settings(next, tx);
                    tx.animated();
                })
                .child(
                    styled_text(
                        name,
                        if selected {
                            theme.ty_sub_strong().features("'tnum' 1")
                        } else {
                            theme.ty_sub().features("'tnum' 1")
                        },
                    )
                    .color(if selected {
                        accent
                    } else {
                        theme.fg.alpha(0.88)
                    })
                    .max_w((opt_w - 34.).max(52.))
                    .truncate_fade(),
                );
            if selected {
                item_row = item_row
                    .fill(accent.alpha(if theme.light { 0.11 } else { 0.16 }))
                    .child(icon(&CHECK, 13.).color(accent));
            }
            opts_col = opts_col.child(item_row);
        }

        let mut menu_card = el()
            .key(format!("{group}-menu"))
            .role("menu")
            .label(format!("{title}选项"))
            .w(menu_w)
            .padding(pad)
            .radius(10.)
            .continuous_corners()
            .fill(menu_bg)
            .border(1., theme.fg.alpha(if theme.light { 0.11 } else { 0.14 }))
            .shadow(4., 14., Color::BLACK.alpha(if theme.light { 0.09 } else { 0.34 }))
            .on_press(|_: &mut Player| {})
            .child(list_wrap.child(opts_col));
        if theme.motion {
            menu_card = menu_card
                .transition(Transition::offset(0., -4.).combined(Transition::opacity()))
                .transition_motion(
                    Curve::tween(0.16, Easing::ENTER),
                    Curve::tween(0.11, Easing::EXIT),
                );
        }

        block = block.child(row().w(inner_w).justify_end().pt(5.).child(menu_card));
    }
    block
}

#[allow(clippy::too_many_arguments)]
fn dropdown_row<const N: usize>(
    s: &Player,
    theme: Theme,
    width: f32,
    group: &'static str,
    title: &str,
    desc: &str,
    items: [(&'static str, Settings); N],
    divider: bool,
) -> El {
    let mut item = el()
        .w(width)
        .px(16.)
        .py(11.)
        .child(dropdown_block(s, theme, width - 32., group, title, desc, items, 148.));
    if divider {
        item = item.border_sides([1., 0., 0., 0.], theme.fg.alpha(0.065));
    }
    item
}

fn toggle_row(
    theme: Theme,
    width: f32,
    id: &'static str,
    title: &str,
    desc: &str,
    on: bool,
    next: Settings,
    divider: bool,
) -> El {
    let text_w = (width - 88.).max(80.);
    let mut knob = el()
        .size(16., 16.)
        .radius(8.)
        .absolute(if on { 21. } else { 3. }, 3.)
        .fill(if on && !theme.light { ink() } else { white() })
        .shadow(1., 3., Color::BLACK.alpha(0.14));
    if theme.motion {
        knob = knob.frame_motion(Curve::Spring(Spring::new(0.24, 0.04)));
    }
    let switch = el()
        .size(40., 22.)
        .radius(11.)
        .fill(if on {
            theme.highlight()
        } else {
            theme.fg.alpha(0.20)
        })
        .child(knob);
    let mut item = row()
        .key(id)
        .role("button")
        .label(format!("{title}，{}", if on { "已开启" } else { "已关闭" }))
        .focusable(true)
        .focus_ring(1.5, 1., theme.highlight())
        .w(width)
        .px(16.)
        .py(11.)
        .center_y()
        .justify_between()
        .cursor(Cursor::Pointer)
        .hover(theme.fg.alpha(if theme.light { 0.036 } else { 0.048 }))
        .press(theme.fg.alpha(0.075))
        .on_press(move |s: &mut Player, tx: &mut Tx| {
            s.settings_dropdown = None;
            s.apply_settings(next, tx);
            tx.animated();
        })
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(styled_text(title, theme.ty_body()).color(theme.fg).max_w(text_w))
                .child(
                    styled_text(desc, theme.ty_sub())
                        .color(theme.fg.alpha(0.61))
                        .max_w(text_w),
                ),
        )
        .child(switch);
    if divider {
        item = item.border_sides([1., 0., 0., 0.], theme.fg.alpha(0.065));
    }
    item
}

fn action_row(
    theme: Theme,
    width: f32,
    id: &'static str,
    title: &str,
    desc: &str,
    btn_label: &str,
    disabled: bool,
    divider: bool,
    on_press: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let btn_style = theme.ty_sub_strong();
    let btn_h = (30. * theme.layout_scale()).round();
    let btn_w = (rune::text::advance(btn_label, btn_style).ceil() + 28.).clamp(74., 148.);
    let text_w = (width - btn_w - 48.).max(80.);
    let btn = if disabled {
        el().key(id)
            .size(btn_w, btn_h)
            .center()
            .radius(7.5)
            .fill(theme.fg.alpha(0.04))
            .border(1., theme.fg.alpha(0.065))
            .child(styled_text(btn_label, theme.ty_sub()).color(theme.fg.alpha(0.35)))
    } else {
        button(
            id,
            title,
            styled_text(btn_label, btn_style).color(theme.fg),
            move |s, tx| {
                s.settings_dropdown = None;
                on_press(s, tx);
            },
        )
        .size(btn_w, btn_h)
        .radius(7.5)
        .fill(theme.fg.alpha(if theme.light { 0.055 } else { 0.08 }))
        .border(1., theme.fg.alpha(0.10))
        .hover(theme.fg.alpha(if theme.light { 0.09 } else { 0.13 }))
        .press(theme.fg.alpha(0.17))
        .focus_ring(1.5, 1., theme.highlight())
    };
    let mut item = row()
        .w(width)
        .px(16.)
        .py(12.)
        .center_y()
        .justify_between()
        .child(
            col()
                .w(text_w)
                .gap(2.)
                .child(styled_text(title, theme.ty_body()).color(theme.fg).max_w(text_w))
                .child(
                    styled_text(desc, theme.ty_sub())
                        .color(theme.fg.alpha(0.61))
                        .max_w(text_w),
                ),
        )
        .child(btn);
    if divider {
        item = item.border_sides([1., 0., 0., 0.], theme.fg.alpha(0.065));
    }
    item
}

fn rgb_section(settings: Settings, theme: Theme, width: f32) -> El {
    let inner_w = width - 32.;
    let hex = format!("#{:06X}", settings.custom);
    let preview = row()
        .w(inner_w)
        .h(22.)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(8.)
                .center_y()
                .child(
                    el().size(15., 15.)
                        .radius(4.5)
                        .fill(Color::srgb(settings.custom))
                        .border(1., theme.fg.alpha(0.16)),
                )
                .child(styled_text("自定义色值", theme.ty_sub()).color(theme.fg.alpha(0.58))),
        )
        .child(styled_text(hex, theme.ty_caption_num()).color(theme.fg.alpha(0.82)));
    let mut rows = col()
        .w(width)
        .px(16.)
        .py(7.)
        .gap(1.)
        .border_sides([1., 0., 0., 0.], theme.fg.alpha(0.065))
        .child(preview);
    let span = (inner_w - 68.).max(60.);
    for (channel, shift, rgb) in [("R", 16, 0xff706c), ("G", 8, 0x43cc8c), ("B", 0, 0x638cff)] {
        let value = (settings.custom >> shift) & 255u32;
        let color = palette::legible(Color::srgb(rgb), theme.light);
        let x = (span - 12.) * value as f32 / 255.;
        let track = el()
            .key(format!("channel-{channel}"))
            .size(span, 24.)
            .role("slider")
            .label(channel)
            .cursor(Cursor::Pointer)
            .child(
                el().size(span, 3.5)
                    .absolute(0., 10.25)
                    .radius(1.75)
                    .fill(theme.fg.alpha(0.12)),
            )
            .child(
                el().size(x + 6., 3.5)
                    .absolute(0., 10.25)
                    .radius(1.75)
                    .fill(color),
            )
            .child(el().size(12., 12.).absolute(x, 6.).radius(6.).fill(color))
            .on_drag(move |s: &mut Player, d: &mut Drag, tx| {
                if matches!(d.phase, Phase::Down) {
                    d.data = value as f32;
                }
                let v = if d.cancelled() {
                    d.data as u32
                } else {
                    (((d.x - 6.) / (span - 12.)).clamp(0., 1.) * 255.).round() as u32
                };
                s.settings.custom = (s.settings.custom & !(255u32 << shift)) | (v << shift);
                if matches!(d.phase, Phase::Up) {
                    s.apply_settings(s.settings, tx)
                }
                tx.instant();
            });
        rows = rows.child(
            row()
                .size(inner_w, 24.)
                .center_y()
                .gap(10.)
                .child(
                    row()
                        .w(16.)
                        .h(24.)
                        .center_y()
                        .child(
                            styled_text(channel, theme.ty_caption_num())
                                .color(theme.fg.alpha(0.76)),
                        ),
                )
                .child(track)
                .child(
                    row()
                        .w(32.)
                        .h(24.)
                        .justify_end()
                        .center_y()
                        .child(
                            styled_text(value.to_string(), theme.ty_caption_num())
                                .color(theme.fg.alpha(0.76))
                                .align(Align::End),
                        ),
                ),
        );
    }
    rows
}

fn about_info_card(width: f32, rows: &[(&str, String)], theme: Theme) -> El {
    let ls = theme.layout_scale();
    let row_h = (40. * ls).round();
    let label_w = (128. * ls.clamp(0.95, 1.15)).round().min((width * 0.36).max(96.));
    let val_w = (width - 32. - label_w - 14.).max(96.);
    let mut card = setting_card(width, theme);
    for (idx, (name, value)) in rows.iter().enumerate() {
        let mut r = row()
            .w(width)
            .min_h(row_h)
            .px(16.)
            .py(9.)
            .gap(14.)
            .center_y()
            .justify_between()
            .child(
                styled_text(*name, theme.ty_body_regular())
                    .color(theme.fg.alpha(0.86))
                    .max_w(label_w),
            )
            .child(
                styled_text(value.clone(), theme.ty_sub().features("'tnum' 1"))
                    .color(theme.fg.alpha(0.62))
                    .max_w(val_w)
                    .align(Align::End)
                    .truncate_middle(),
            );
        if idx > 0 {
            r = r.border_sides([1., 0., 0., 0.], theme.fg.alpha(0.06));
        }
        card = card.child(r);
    }
    card
}

fn about_overview_section(s: &Player, width: f32, wide: bool, theme: Theme) -> El {
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let inner_w = width - 32.;
    let logo_w = if wide && inner_w >= 410. { 78. } else { 64. };
    let logo = super::home::brand_logo(logo_w);

    let version_badge = el()
        .px(8.)
        .h((22. * ls.clamp(0.95, 1.1)).round())
        .center()
        .radius(6.)
        .fill(accent.alpha(if theme.light { 0.11 } else { 0.16 }))
        .child(styled_text(version.clone(), theme.ty_caption_num()).color(accent));

    let title_row = row()
        .gap(9.)
        .center_y()
        .child(styled_text("Player Land", theme.ty_heading()).color(theme.fg))
        .child(version_badge);

    let hero_info = col()
        .w((inner_w - logo_w - 14.).max(160.))
        .gap(6.)
        .child(title_row)
        .child(styled_text("本地视频与音乐播放器", theme.ty_sub()).color(theme.fg.alpha(0.64)));

    let hero_card = if inner_w >= 292. {
        setting_card(width, theme).px(16.).py(16.).child(
            row()
                .w(inner_w)
                .gap(14.)
                .center_y()
                .child(logo)
                .child(hero_info),
        )
    } else {
        setting_card(width, theme).px(16.).py(16.).child(
            col()
                .w(inner_w)
                .gap(10.)
                .child(logo)
                .child(hero_info),
        )
    };

    let os_label = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let arch_label = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    };
    let data_dir = if cfg!(windows) {
        "%LOCALAPPDATA%\\KTP-Island".to_owned()
    } else {
        "~/.config/ktp-island".to_owned()
    };

    let env_rows = [
        ("软件版本", format!("{version} (Preview)")),
        ("运行平台", format!("{os_label} {arch_label} · Native Rust")),
        ("界面与渲染", "Rune UI · Direct3D 12 / Direct3D 11 共享纹理".into()),
        ("解码与音效内核", "ktp-core · libmpv + FFmpeg libavfilter".into()),
        ("配置与缓存目录", data_dir),
    ];

    let (update_desc, update_btn, update_disabled) = match &s.updater.status {
        crate::updater::UpdateStatus::Idle => (
            "检查并获取最新可用版本".to_owned(),
            "检查更新",
            false,
        ),
        crate::updater::UpdateStatus::Checking => (
            "正在从 GitHub 检查最新版本…".to_owned(),
            "检查中…",
            true,
        ),
        crate::updater::UpdateStatus::UpToDate => (
            format!("当前已是最新版本（{version}）"),
            "重新检查",
            false,
        ),
        crate::updater::UpdateStatus::Available(rel) => (
            if rel.is_patch {
                format!("发现 {} 补丁更新 · 点击展开顶部更新岛查看详情", rel.tag)
            } else {
                format!("发现新版本 {} · 点击展开顶部更新岛查看详情", rel.tag)
            },
            "查看更新",
            false,
        ),
        crate::updater::UpdateStatus::Failed(err) => (err.clone(), "重试检查", false),
    };

    let env_card = about_info_card(width, &env_rows, theme)
        .child(action_row(
            theme,
            width,
            "about-check-update",
            "检查更新",
            &update_desc,
            update_btn,
            update_disabled,
            true,
            |s, tx| {
                s.check_for_updates(true, tx);
            },
        ))
        .child(action_row(
            theme,
            width,
            "about-open-repo",
            "开源仓库",
            crate::updater::REPO_URL,
            "打开仓库",
            false,
            true,
            |s, tx| {
                crate::updater::open_external_url(crate::updater::REPO_URL);
                s.message("正在浏览器中打开 Player Land 仓库", tx);
                tx.animated();
            },
        ))
        .child(action_row(
            theme,
            width,
            "about-open-github",
            "开发者与 GitHub 主页",
            &format!("Kennie · {}", crate::updater::AUTHOR_GITHUB_URL),
            "访问 GitHub",
            false,
            true,
            |s, tx| {
                crate::updater::open_external_url(crate::updater::AUTHOR_GITHUB_URL);
                s.message("正在浏览器中打开 GitHub 主页", tx);
                tx.animated();
            },
        ));

    col()
        .w(width)
        .gap(8.)
        .child(hero_card)
        .child(section_title(width, "应用与运行环境", theme))
        .child(env_card)
}

fn about_credits_section(width: f32, theme: Theme) -> El {
    let credits = [
        ("Rune", "原生跨平台 GPU 界面框架 (anomalyco/rune)".into()),
        ("libmpv / mpv", "音视频解封装、硬件解码、字幕渲染与时间轴内核".into()),
        ("FFmpeg libavfilter", "10 段双二阶均衡器与自动防破音前级音频管线".into()),
        ("LRCLIB", "开放社区同步歌词检索与本地缓存数据源".into()),
        ("AutoEQ / EqualizerAPO", "兼容社区与 AI 生成的均衡器预设导入格式".into()),
    ];
    col()
        .w(width)
        .gap(6.)
        .child(section_title(width, "开源组件与技术鸣谢", theme))
        .child(about_info_card(width, &credits, theme))
        .child(
            row()
                .w(width)
                .px(4.)
                .pt(2.)
                .justify_between()
                .center_y()
                .child(
                    styled_text("Player Land · Made by Kennie", theme.ty_caption())
                        .color(theme.fg.alpha(0.46)),
                )
                .child(
                    styled_text("第三方许可声明随附于 Notices 目录", theme.ty_caption())
                        .color(theme.fg.alpha(0.42)),
                ),
        )
}

fn shortcut_card(width: f32, items: &[(&str, String)], theme: Theme) -> El {
    let ls = theme.layout_scale();
    let row_h = (40. * ls).round();
    let key_h = (24. * ls).round();
    let mut card = setting_card(width, theme);
    for (idx, (name, key)) in items.iter().enumerate() {
        let mut r = row()
            .w(width)
            .h(row_h)
            .px(16.)
            .center_y()
            .justify_between()
            .child(styled_text(*name, theme.ty_body_regular()).color(theme.fg.alpha(0.88)))
            .child(
                el().px(9.)
                    .h(key_h)
                    .min_w(32.)
                    .center()
                    .radius(6.)
                    .border(1., theme.fg.alpha(if theme.light { 0.13 } else { 0.12 }))
                    .fill(theme.fg.alpha(if theme.light { 0.04 } else { 0.06 }))
                    .child(
                        styled_text(key.clone(), theme.ty_caption_num())
                            .color(theme.fg.alpha(0.86)),
                    ),
            );
        if idx > 0 {
            r = r.border_sides([1., 0., 0., 0.], theme.fg.alpha(0.06));
        }
        card = card.child(r);
    }
    card
}

fn render_item(item: SettingItem, s: &Player, width: f32, wide: bool, theme: Theme, divider: bool) -> El {
    let p = s.settings;
    match item {
        SettingItem::Scheme => choice_row(
            s,
            theme,
            width,
            wide,
            "窗口主题",
            "浅色、深色或跟随系统",
            260.,
            "scheme",
            HoverGroup::SettingsScheme,
            "scheme-hover",
            "scheme-active",
            [
                ("跟随系统", Settings { scheme: ColorScheme::System, ..p }),
                ("浅色", Settings { scheme: ColorScheme::Light, ..p }),
                ("深色", Settings { scheme: ColorScheme::Dark, ..p }),
            ],
            divider,
        ),
        SettingItem::Accent => {
            let mut block = col().w(width).child(choice_row(
                s,
                theme,
                width,
                wide,
                "强调色",
                "随画面取色或固定配色",
                260.,
                "accent",
                HoverGroup::SettingsAccent,
                "accent-hover",
                "accent-active",
                [
                    ("跟随画面", Settings { accent: Accent::Video, ..p }),
                    ("系统", Settings { accent: Accent::System, ..p }),
                    ("薄荷", Settings { accent: Accent::Mint, ..p }),
                    ("自定义", Settings { accent: Accent::Custom, ..p }),
                ],
                divider,
            ));
            if p.accent == Accent::Custom {
                block = block.child(rgb_section(p, theme, width));
            }
            block
        }
        SettingItem::Glass => toggle_row(
            theme,
            width,
            "glass",
            "透明材质",
            "为窗口、播放岛和浮层添加半透明效果",
            p.glass,
            Settings { glass: !p.glass, ..p },
            divider,
        ),
        SettingItem::Motion => toggle_row(
            theme,
            width,
            "motion",
            "界面动效",
            "启用音乐流光、播放岛和页面切换动画",
            p.motion,
            Settings { motion: !p.motion, ..p },
            divider,
        ),
        SettingItem::TextScale => dropdown_row(
            s,
            theme,
            width,
            "text-scale",
            "界面字号",
            "按比例调整全界面字体与行高",
            [
                (
                    TextScale::Compact.label(),
                    Settings { text_scale: TextScale::Compact, ..p },
                ),
                (
                    TextScale::Standard.label(),
                    Settings { text_scale: TextScale::Standard, ..p },
                ),
                (
                    TextScale::Comfortable.label(),
                    Settings { text_scale: TextScale::Comfortable, ..p },
                ),
                (
                    TextScale::Large.label(),
                    Settings { text_scale: TextScale::Large, ..p },
                ),
            ],
            divider,
        ),
        SettingItem::Delay => dropdown_row(
            s,
            theme,
            width,
            "delay",
            "播放时自动隐藏",
            "指针静止后收起控制栏",
            [
                ("1.5 秒", Settings { delay_ms: 1500, ..p }),
                ("2.4 秒", Settings { delay_ms: 2400, ..p }),
                ("4 秒", Settings { delay_ms: 4000, ..p }),
                ("6 秒", Settings { delay_ms: 6000, ..p }),
            ],
            divider,
        ),
        SettingItem::VolumeCompact => toggle_row(
            theme,
            width,
            "volume-compact",
            "音量栏自动收起",
            "靠近音量图标或调节音量时展开",
            p.volume_compact,
            Settings { volume_compact: !p.volume_compact, ..p },
            divider,
        ),
        SettingItem::VolumePercent => toggle_row(
            theme,
            width,
            "volume-percent",
            "展开态显示音量百分比",
            "关闭后仅在调节音量时显示百分比",
            p.volume_percent,
            Settings { volume_percent: !p.volume_percent, ..p },
            divider,
        ),
        SettingItem::StartExpanded => toggle_row(
            theme,
            width,
            "start-expanded",
            "开播默认展开控制栏",
            "关闭后仅显示文件名和已播时长",
            p.start_expanded,
            Settings { start_expanded: !p.start_expanded, ..p },
            divider,
        ),
        SettingItem::QuietKeys => toggle_row(
            theme,
            width,
            "quiet-keys",
            "静默快捷键唤醒",
            "快捷键和滚轮只唤醒播放岛，保持标题栏隐藏",
            p.quiet_keys,
            Settings { quiet_keys: !p.quiet_keys, ..p },
            divider,
        ),
        SettingItem::MinimizeToMini => toggle_row(
            theme,
            width,
            "minimize-to-mini",
            "最小化按钮转为悬浮播放",
            "播放时点击最小化，视频转画中画、音频转灵动音乐岛",
            p.minimize_to_mini,
            Settings { minimize_to_mini: !p.minimize_to_mini, ..p },
            divider,
        ),
        SettingItem::OnlineLyrics => toggle_row(
            theme,
            width,
            "online-lyrics",
            "自动联网匹配歌词",
            "本地无歌词时自动在线搜索同步歌词并本地缓存",
            p.online_lyrics,
            Settings { online_lyrics: !p.online_lyrics, ..p },
            divider,
        ),
        SettingItem::PlayOrder => dropdown_row(
            s,
            theme,
            width,
            "order",
            "默认播放顺序",
            "控制列表的播放方式",
            [
                ("顺序播放", Settings { play_order: PlayOrder::Sequential, ..p }),
                ("列表循环", Settings { play_order: PlayOrder::LoopAll, ..p }),
                ("单集循环", Settings { play_order: PlayOrder::LoopOne, ..p }),
                ("随机播放", Settings { play_order: PlayOrder::Shuffle, ..p }),
            ],
            divider,
        ),
        SettingItem::JumpSecs => dropdown_row(
            s,
            theme,
            width,
            "jump",
            "快进 / 快退步长",
            "左右键与底栏按钮",
            [
                ("5 秒", Settings { jump_secs: 5, ..p }),
                ("10 秒", Settings { jump_secs: 10, ..p }),
                ("15 秒", Settings { jump_secs: 15, ..p }),
                ("30 秒", Settings { jump_secs: 30, ..p }),
            ],
            divider,
        ),
        SettingItem::VolumeStep => dropdown_row(
            s,
            theme,
            width,
            "volstep",
            "音量调节步进",
            "上下键与鼠标滚轮",
            [
                ("2%", Settings { volume_step: 2, ..p }),
                ("5%", Settings { volume_step: 5, ..p }),
                ("10%", Settings { volume_step: 10, ..p }),
            ],
            divider,
        ),
        SettingItem::WheelVolume => toggle_row(
            theme,
            width,
            "wheel-volume",
            "鼠标滚轮调节音量",
            "指针在视频画面上时生效",
            p.wheel_volume,
            Settings { wheel_volume: !p.wheel_volume, ..p },
            divider,
        ),
        SettingItem::RememberPosition => toggle_row(
            theme,
            width,
            "remember-position",
            "记录播放进度",
            "暂停或返回首页时保存播放位置和封面",
            p.remember_position,
            Settings { remember_position: !p.remember_position, ..p },
            divider,
        ),
        SettingItem::Equalizer => super::equalizer::settings_card(s, width, theme, divider),
        SettingItem::LinkFolder => action_row(
            theme,
            width,
            "settings-new-playlist",
            "播放列表",
            &format!(
                "已创建 {} 个列表，可添加文件夹、文件或链接",
                s.library.playlists.len()
            ),
            "新建播放列表…",
            false,
            divider,
            |s, tx| {
                s.appearance(false, tx);
                s.open_playlist_modal(tx);
            },
        ),
        SettingItem::ClearRecent => {
            let count = s.library.recent.len();
            action_row(
                theme,
                width,
                "settings-clear-recent",
                "最近播放记录",
                &format!("当前保留 {count} 条播放记录及本地封面缓存"),
                "清空记录",
                count == 0,
                divider,
                |s, tx| {
                    s.home_search = rune::TextEdit::default();
                    s.library.clear_recent();
                    s.covers.clear();
                    s.message("已清空最近播放记录", tx);
                    tx.animated();
                },
            )
        }
        SettingItem::ResetSettings => action_row(
            theme,
            width,
            "reset-settings",
            "恢复默认设置",
            "将外观、播放岛与播放偏好全部还原为初始推荐值",
            "恢复默认",
            s.settings == Settings::default(),
            divider,
            |s, tx| {
                s.eq_store.clear_scoped_overrides();
                let _ = s.eq_store.save();
                s.apply_settings(Settings::default(), tx);
                tx.animated();
            },
        ),
        SettingItem::HelpPlaybackKeys => {
            let step = p.jump_secs;
            let vol_step = p.volume_step;
            let keys = [
                ("播放 / 暂停", "空格".into()),
                ("上一个 / 下一个视频", "PageUp / PageDown 或 Shift+←/→".into()),
                ("切换播放顺序（顺序 / 循环 / 随机）", "L".into()),
                ("后退 / 前进", format!("← / →（{step} 秒）")),
                ("逐帧后退 / 逐帧前进", ",  /  .".into()),
                ("A-B 区间循环", "A".into()),
                ("画面旋转 90°", "R".into()),
                ("降低 / 提高音量", format!("滚轮 / ↑ ↓（{vol_step}%）")),
                ("静音 / 取消静音", "M".into()),
                ("减速 / 加速 / 恢复 1.0×", "[  /  ]  /  \\".into()),
            ];
            col()
                .w(width)
                .gap(4.)
                .child(section_title(width, "播放与控制快捷键", theme))
                .child(shortcut_card(width, &keys, theme))
        }
        SettingItem::HelpWindowKeys => {
            let keys = [
                ("画中画播放器（置顶悬浮）", "P".into()),
                ("显示或隐藏控制栏", "单击画面".into()),
                ("切换全屏", "双击画面 / F".into()),
                ("字幕与音轨面板", "S".into()),
                ("均衡器面板", "E".into()),
                ("播放信息卡片", "I".into()),
                ("打开视频或音频", "Ctrl+O".into()),
                ("搜索当前列表或设置", "Ctrl+F".into()),
                ("返回首页", "Ctrl+W".into()),
                ("设置 / 帮助", "F2 / F1".into()),
                ("关闭面板 / 退出画中画或全屏", "Esc".into()),
            ];
            col()
                .w(width)
                .gap(4.)
                .child(section_title(width, "窗口与文件快捷键", theme))
                .child(shortcut_card(width, &keys, theme))
        }
        SettingItem::HelpTips => {
            let tips = [
                "画中画模式：按 P 或点击顶栏画中画图标，窗口会自动锁定视频比例并置顶悬浮在屏幕角落，双击或按 P 即可还原。",
                "进度精调：拖拽进度条时将指针向上拉动，可进入 0.5× / 0.25× / 0.1× 精细定位。",
                "播放时按 F2 可在画面内调整设置。点击弹窗外部即可回到视频。",
                "拖放打开：支持拖入受支持的视频、音频、文件夹或外挂字幕，自动过滤压缩包等非媒体文件。",
            ];
            let mut card = setting_card(width, theme).px(16.).py(12.).gap(7.);
            for tip in tips {
                card = card.child(styled_text(tip, theme.ty_sub()).color(theme.fg.alpha(0.68)));
            }
            col()
                .w(width)
                .gap(4.)
                .child(section_title(width, "交互技巧", theme))
                .child(card)
        }
        SettingItem::AboutOverview => about_overview_section(s, width, wide, theme),
        SettingItem::AboutCredits => about_credits_section(width, theme),
    }
}

fn page_tab(tab: SettingsTab, s: &Player, width: f32, wide: bool, theme: Theme) -> El {
    let group_card = |items: &[SettingItem]| {
        let mut c = setting_card(width, theme);
        for (i, &it) in items.iter().enumerate() {
            c = c.child(render_item(it, s, width, wide, theme, i > 0));
        }
        c
    };
    match tab {
        SettingsTab::Appearance => col()
            .w(width)
            .gap(8.)
            .child(group_card(&[
                SettingItem::Scheme,
                SettingItem::Accent,
                SettingItem::TextScale,
            ]))
            .child(section_title(width, "材质与动效", theme))
            .child(group_card(&[SettingItem::Glass, SettingItem::Motion])),
        SettingsTab::Island => col()
            .w(width)
            .gap(8.)
            .child(group_card(&[SettingItem::Delay]))
            .child(section_title(width, "展开与唤醒", theme))
            .child(group_card(&[
                SettingItem::VolumeCompact,
                SettingItem::VolumePercent,
                SettingItem::StartExpanded,
                SettingItem::QuietKeys,
                SettingItem::MinimizeToMini,
            ])),
        SettingsTab::Playback => col()
            .w(width)
            .gap(8.)
            .child(group_card(&[
                SettingItem::PlayOrder,
                SettingItem::JumpSecs,
                SettingItem::VolumeStep,
            ]))
            .child(section_title(width, "音效与均衡器", theme))
            .child(group_card(&[SettingItem::Equalizer]))
            .child(section_title(width, "播放体验", theme))
            .child(group_card(&[
                SettingItem::WheelVolume,
                SettingItem::RememberPosition,
                SettingItem::OnlineLyrics,
            ])),
        SettingsTab::Library => col()
            .w(width)
            .gap(8.)
            .child(group_card(&[
                SettingItem::LinkFolder,
                SettingItem::ClearRecent,
            ]))
            .child(section_title(width, "配置与重置", theme))
            .child(group_card(&[SettingItem::ResetSettings])),
        SettingsTab::Help => col()
            .key("key-guide")
            .w(width)
            .gap(12.)
            .child(render_item(SettingItem::HelpPlaybackKeys, s, width, wide, theme, false))
            .child(render_item(SettingItem::HelpWindowKeys, s, width, wide, theme, false))
            .child(render_item(SettingItem::HelpTips, s, width, wide, theme, false)),
        SettingsTab::About => col()
            .key("about-page")
            .w(width)
            .gap(12.)
            .child(render_item(SettingItem::AboutOverview, s, width, wide, theme, false))
            .child(render_item(SettingItem::AboutCredits, s, width, wide, theme, false)),
    }
}

fn page_search(
    query: &str,
    matched_indices: &[usize],
    focused: Option<usize>,
    s: &Player,
    width: f32,
    wide: bool,
    theme: Theme,
) -> El {
    let btn_h = (30. * theme.layout_scale()).round();
    if matched_indices.is_empty() {
        let clear_style = theme.ty_sub_strong();
        let clear_w = (rune::text::advance("清空搜索", clear_style).ceil() + 26.).max(86.);
        return setting_card(width, theme)
            .key("search-empty")
            .px(20.)
            .py(28.)
            .center()
            .gap(10.)
            .child(
                styled_text(format!("未找到与“{query}”相关的设置"), theme.ty_body_regular())
                    .color(theme.fg.alpha(0.64))
                    .max_w(width - 40.)
                    .truncate_middle(),
            )
            .child(
                button(
                    "clear-search-empty",
                    "清空搜索",
                    styled_text("清空搜索", clear_style).color(theme.highlight()),
                    |s, tx| {
                        s.clear_settings_search();
                        tx.animated();
                    },
                )
                .size(clear_w, btn_h)
                .radius(8.)
                .fill(theme.highlight().alpha(0.11))
                .hover(theme.highlight().alpha(0.17)),
            );
    }

    if let Some(focus_idx) = focused {
        let (item, tab, _, _) = INDEX[focus_idx];
        let (tab_title, _) = tab_meta(tab);
        let focus_el = if matches!(tab, SettingsTab::Help | SettingsTab::About) {
            render_item(item, s, width, wide, theme, false)
        } else {
            setting_card(width, theme)
                .border(1.25, theme.highlight().alpha(0.45))
                .child(render_item(item, s, width, wide, theme, false))
        };
        let all_style = theme.ty_sub();
        let all_w = (rune::text::advance("显示全部匹配项", all_style).ceil() + 24.).max(112.);
        let open_label = format!("查看“{tab_title}”全部设置");
        let open_style = theme.ty_sub_strong();
        let open_w = (rune::text::advance(&open_label, open_style).ceil() + 24.).clamp(112., 228.);
        return col()
            .key(format!("search-focus-{focus_idx}"))
            .w(width)
            .gap(12.)
            .child(focus_el)
            .child(
                row()
                    .w(width)
                    .gap(8.)
                    .center_y()
                    .child(
                        button(
                            "show-all-search-results",
                            "显示全部匹配项",
                            styled_text("显示全部匹配项", all_style).color(theme.fg.alpha(0.76)),
                            |s, tx| {
                                s.settings_focus = None;
                                s.hover.clear();
                                tx.animated();
                            },
                        )
                        .size(all_w, btn_h)
                        .radius(8.)
                        .fill(theme.fg.alpha(if theme.light { 0.05 } else { 0.075 }))
                        .hover(theme.fg.alpha(if theme.light { 0.085 } else { 0.12 })),
                    )
                    .child(
                        button(
                            "open-focused-tab",
                            &open_label,
                            styled_text(open_label.clone(), open_style).color(theme.highlight()),
                            move |s, tx| {
                                s.settings_tab = tab;
                                s.clear_settings_search();
                                s.hover.clear();
                                tx.animated();
                            },
                        )
                        .size(open_w, btn_h)
                        .radius(8.)
                        .fill(theme.highlight().alpha(0.11))
                        .hover(theme.highlight().alpha(0.17)),
                    ),
            );
    }

    let mut out = col().key("search-results").w(width).gap(12.);
    for &(tab, _, tab_title, ..) in &TABS {
        let items: Vec<SettingItem> = matched_indices
            .iter()
            .filter_map(|&idx| {
                let (it, t, _, _) = INDEX[idx];
                (t == tab).then_some(it)
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        if matches!(tab, SettingsTab::Help | SettingsTab::About) {
            for it in items {
                out = out.child(render_item(it, s, width, wide, theme, false));
            }
        } else {
            let mut card = setting_card(width, theme);
            for (idx, it) in items.into_iter().enumerate() {
                card = card.child(render_item(it, s, width, wide, theme, idx > 0));
            }
            out = out
                .child(section_title(width, tab_title, theme))
                .child(card);
        }
    }
    out
}

fn search_box(s: &Player, width: f32, theme: Theme) -> El {
    let has_text = !s.settings_search.text.is_empty();
    let box_h = (36. * theme.layout_scale()).round();
    let input_w = width - 32. - if has_text { 35. } else { 8. };
    let mut box_row = row()
        .key("settings-search-box")
        .focus_ring_for("settings-search", 1.5, 0., theme.highlight())
        .focus_ring_always()
        .on_background_press(|_: &mut Player, tx: &mut Tx| {
            tx.focus_when_shown("settings-search", false)
        })
        .size(width, box_h)
        .pl(10.)
        .pr(if has_text { 4. } else { 8. })
        .gap(7.)
        .center_y()
        .radius(9.)
        .continuous_corners()
        .fill(theme.fg.alpha(if theme.light { 0.048 } else { 0.068 }))
        .border(1., theme.fg.alpha(if theme.light { 0.085 } else { 0.095 }))
        .child(icon(&SEARCH, 14.5).color(theme.fg.alpha(0.46)))
        .child(
            text_input(&s.settings_search, theme.ty_sub())
                .key("settings-search")
                .label("搜索设置  Ctrl+F")
                .single_line()
                .size(input_w, (box_h - 8.).max(24.))
                .align_y(Align::Center)
                .color(theme.fg)
                .placeholder("搜索设置", theme.fg.alpha(0.55))
                .caret(theme.highlight(), theme.highlight().alpha(0.24))
                .on_edit(|s: &mut Player| &mut s.settings_search)
                .on_input_change(|s: &mut Player, _| {
                    s.settings_focus = None;
                    s.settings_dropdown = None;
                })
                .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
                    if matches!(e.key, rune::Key::Escape) && !s.settings_search.text.is_empty() {
                        s.clear_settings_search();
                        tx.animated();
                        return true;
                    }
                    false
                }),
        );
    if has_text {
        box_row = box_row.child(
            button(
                "clear-search",
                "清空搜索  Esc",
                icon(&CLOSE, 11.).color(theme.fg.alpha(0.58)),
                |s, tx| {
                    s.clear_settings_search();
                    tx.animated();
                },
            )
            .size(24., 24.)
            .radius(6.)
            .hover(theme.fg.alpha(0.08)),
        );
    }
    box_row
}

pub(super) fn dialog(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let width = (w * 0.81).clamp(700., 878.).min(w - 24.).floor();
    let height = (h * 0.86).clamp(370., 564.).min(h - 24.).floor();
    let inset = if width >= 688. { 22. } else { 14. };
    let radius = if width >= 688. { 20. } else { 16. };
    let header = row()
        .size(width, 60.)
        .px(inset)
        .center_y()
        .justify_between()
        .child(
            row()
                .center_y()
                .gap(9.)
                .child(icon(&SETTINGS, 18.).color(theme.highlight()))
                .child(styled_text("设置", theme.ty_heading()).color(theme.fg)),
        )
        .child(
            row()
                .center_y()
                .gap(10.)
                .child(search_box(s, (width - 154.).min(252.), theme))
                .child(
                    button(
                        "dismiss-settings",
                        "关闭设置  Esc",
                        icon(&CLOSE, 14.).color(theme.fg),
                        |s, tx| s.appearance(false, tx),
                    )
                    .size(32., 32.)
                    .radius(9.)
                    .hover(theme.fg.alpha(0.075))
                    .press(theme.fg.alpha(0.12))
                    .focus_ring(1.5, 1., theme.highlight()),
                ),
        );
    let panel = el()
        .key("settings-dialog")
        .size(width, height)
        .radius(radius)
        .continuous_corners()
        .shadow(10., 32., Color::BLACK.alpha(0.32))
        .border_linear_gradient(1., 135.0_f32.to_radians(), [
            (0., white().alpha(if theme.light { 0.96 } else { 0.36 })),
            (0.52, theme.fg.alpha(0.08)),
            (1., white().alpha(if theme.light { 0.66 } else { 0.19 })),
        ])
        .backdrop_blur(if theme.glass { 28. } else { 0. })
        .fill(theme.base.alpha(if theme.glass { 0.93 } else { 1. }))
        .clip_rounded(radius)
        .on_press(|s: &mut Player, tx: &mut Tx| {
            if s.settings_dropdown.take().is_some() {
                s.hover.clear();
                tx.animated();
            }
        })
        .child(view(s, width, height, theme))
        .child(header);
    let panel = zoom_popup(panel, 1.045, theme);
    let mut scrim = el()
        .key("settings-scrim")
        .role("dialog")
        .label("设置")
        .absolute(0., 0.)
        .size(w, h)
        .center()
        .fill(Color::BLACK.alpha(0.34))
        .modal_tx(false, Player::escape_settings)
        .key_layer(Player::settings_key)
        .on_press(|s: &mut Player, tx: &mut Tx| s.appearance(false, tx))
        .child(panel);
    if theme.motion {
        scrim = scrim
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.20, Easing::EASE_OUT),
                Curve::tween(0.16, Easing::EASE_IN_OUT),
            );
    }
    scrim
}

pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let in_dialog = s.media.file.is_some();
    let top = if in_dialog { 60. } else { 54. };
    let lower_inset = if in_dialog && w >= 688. { 16. } else if in_dialog { 12. } else { 0. };
    let bottom_pad = 16. - lower_inset;
    let wide = w >= 688.;
    let query = s.settings_search.text.trim();
    let searching = !query.is_empty();
    let matched_indices: Vec<usize> = if searching {
        INDEX
            .iter()
            .enumerate()
            .filter_map(|(idx, (_, _, _, kw))| matches_query(kw, query).then_some(idx))
            .collect()
    } else {
        Vec::new()
    };
    let focused = s
        .settings_focus
        .filter(|idx| searching && matched_indices.contains(idx));
    let active_idx = TABS
        .iter()
        .position(|(tab, ..)| *tab == s.settings_tab)
        .unwrap_or(0);
    let (_, _, cur_title, cur_desc, _) = TABS[active_idx];

    let build_right = |content_w: f32, scroll_h: f32| {
        let mut heading = col().w(content_w).gap(3.).pb(12.);
        if (wide && !in_dialog) || searching {
            let (title, summary) = if let Some(idx) = focused {
                (tab_meta(INDEX[idx].1).0, "已定位到匹配的设置".to_owned())
            } else if searching {
                ("搜索结果", format!("共 {} 项", matched_indices.len()))
            } else {
                (cur_title, cur_desc.to_owned())
            };
            heading = heading.child(styled_text(title, theme.ty_display()).color(theme.fg));
            if wide {
                heading = heading
                    .child(styled_text(summary, theme.ty_sub()).color(theme.fg.alpha(0.62)));
            }
        } else {
            heading = el();
        }
        let inline = content_w >= 412.;
        let body = if searching {
            page_search(
                query,
                &matched_indices,
                focused,
                s,
                content_w,
                inline,
                theme,
            )
        } else {
            page_tab(s.settings_tab, s, content_w, inline, theme)
        };
        let page_key = if let Some(focus_idx) = focused {
            format!("settings-page-focus-{focus_idx}")
        } else if searching {
            "settings-page-search".into()
        } else {
            format!("settings-page-{active_idx}")
        };
        let mut inner = col()
            .key(page_key)
            .w(content_w)
            .pb(bottom_pad)
            .child(heading)
            .child(body);
        if theme.motion && !searching {
            inner = inner
                .transition(Transition::offset(0., 5.).combined(Transition::opacity()))
                .transition_motion(Curve::tween(0.18, Easing::ENTER), Curve::linear(0.04));
        }
        col()
            .key(format!("settings-scroll-{active_idx}-{focused:?}-{query}"))
            .size(content_w, scroll_h)
            .scroll(ScrollSpec::default())
            .child(inner)
    };

    let ls = theme.layout_scale();
    let workspace = if wide {
        let container_w = (w - if in_dialog { 44. } else { 56. }).min(972.);
        let container_x = ((w - container_w) * 0.5).floor();
        let rail_w = (container_w * 0.22 * ls.clamp(1., 1.12))
            .round()
            .clamp(156., 224.);
        let gutter = if w < 800. { 16. } else if in_dialog { 19. } else { 24. };
        let start_y = top + if in_dialog { 6. } else { 12. };
        let body_h = h - start_y - lower_inset;
        let content_w = container_w - rail_w - 2. * gutter - 1.;
        let search_h = (36. * ls).round();
        let list_max_h = body_h - if in_dialog { 0. } else { search_h + 12. };

        let sidebar_body = if searching {
            // Directly display exact matching sub-items in the sidebar.
            if matched_indices.is_empty() {
                el().key("settings-search-sidebar-empty")
                    .w(rail_w)
                    .px(10.)
                    .py(12.)
                    .child(styled_text("无匹配设置项", theme.ty_sub()).color(theme.fg.alpha(0.45)))
            } else {
                let hit_h = (46. * ls).round();
                const HIT_GAP: f32 = 4.;
                let total_h = matched_indices.len() as f32 * hit_h
                    + matched_indices.len().saturating_sub(1) as f32 * HIT_GAP;
                let focused_pos =
                    focused.and_then(|f| matched_indices.iter().position(|&i| i == f));
                let mut hit_list = el()
                    .key("settings-search-sidebar")
                    .size(rail_w, total_h)
                    .on_hover_change(|s: &mut Player, over, tx| {
                        if !over {
                            s.hover.leave_group(HoverGroup::SettingsNav, tx);
                        }
                    });
                if let Some(h_pos) = s.hover.index(HoverGroup::SettingsNav)
                    && h_pos < matched_indices.len()
                    && Some(h_pos) != focused_pos
                {
                    hit_list = hit_list.child(sliding_plate(
                        "settings-nav-hover",
                        [0., h_pos as f32 * (hit_h + HIT_GAP), rail_w, hit_h],
                        10.,
                        theme.fg.alpha(if theme.light { 0.048 } else { 0.06 }),
                        theme,
                    ));
                }
                if let Some(f_pos) = focused_pos {
                    let mut active_bg = el()
                        .key("settings-search-active")
                        .absolute(0., f_pos as f32 * (hit_h + HIT_GAP))
                        .size(rail_w, hit_h)
                        .radius(10.)
                        .continuous_corners()
                        .fill(
                            theme
                                .highlight()
                                .alpha(if theme.light { 0.11 } else { 0.14 }),
                        );
                    if theme.motion {
                        active_bg = active_bg.frame_motion(Curve::Spring(Spring::new(0.26, 0.05)));
                    }
                    hit_list = hit_list.child(active_bg);
                }
                let mut rows_col = col()
                    .key("settings-search-rows")
                    .size(rail_w, total_h)
                    .gap(HIT_GAP);
                for (pos, &idx) in matched_indices.iter().enumerate() {
                    let (_, tab, item_title, _) = INDEX[idx];
                    let (tab_title, glyph) = tab_meta(tab);
                    let selected = focused == Some(idx);
                    let fg = if selected {
                        theme.highlight()
                    } else {
                        theme.fg.alpha(0.88)
                    };
                    let ic_color = if selected {
                        theme.highlight()
                    } else {
                        theme.fg.alpha(0.61)
                    };
                    rows_col = rows_col.child(
                        el().key(format!("search-nav-{idx}"))
                            .role("button")
                            .label(format!("{item_title}，{tab_title}"))
                            .focusable(true)
                            .focus_ring(1.5, 1., theme.highlight())
                            .size(rail_w, hit_h)
                            .px(10.)
                            .radius(10.)
                            .cursor(Cursor::Pointer)
                            .press_scale(0.985)
                            .on_hover_change(move |s: &mut Player, over, tx| {
                                if over {
                                    s.hover.enter(HoverGroup::SettingsNav, pos, tx);
                                }
                            })
                            .on_press(move |s: &mut Player, tx: &mut Tx| {
                                s.settings_tab = tab;
                                s.settings_focus = Some(idx);
                                s.settings_dropdown = None;
                                s.hover.clear();
                                tx.animated();
                            })
                            .child(
                                row()
                                    .size(rail_w - 20., hit_h)
                                    .center_y()
                                    .gap(9.)
                                    .child(icon(glyph, 14.5).color(ic_color))
                                    .child(
                                        col()
                                            .w(rail_w - 44.)
                                            .gap(1.)
                                            .child(
                                                styled_text(item_title, theme.ty_body())
                                                    .color(fg)
                                                    .max_w(rail_w - 44.)
                                                    .truncate_fade(),
                                            )
                                            .child(
                                                styled_text(tab_title, theme.ty_caption())
                                                    .color(theme.fg.alpha(0.46)),
                                            ),
                                    ),
                            ),
                    );
                }
                hit_list = hit_list.child(rows_col);
                col()
                    .w(rail_w)
                    .h(list_max_h)
                    .scroll(ScrollSpec::default())
                    .child(col().w(rail_w).pb(bottom_pad).child(hit_list))
            }
        } else {
            let item_h = (38. * ls).round();
            const ITEM_GAP: f32 = 4.;
            let nav_h = TABS.len() as f32 * item_h + (TABS.len() - 1) as f32 * ITEM_GAP;
            let active_y = active_idx as f32 * (item_h + ITEM_GAP);

            let mut nav_list =
                el().size(rail_w, nav_h)
                    .on_hover_change(|s: &mut Player, over, tx| {
                        if !over {
                            s.hover.leave_group(HoverGroup::SettingsNav, tx);
                        }
                    });
            if let Some(h_idx) = s.hover.index(HoverGroup::SettingsNav)
                && h_idx < TABS.len()
                && h_idx != active_idx
            {
                nav_list = nav_list.child(sliding_plate(
                    "settings-nav-hover",
                    [0., h_idx as f32 * (item_h + ITEM_GAP), rail_w, item_h],
                    10.,
                    theme.fg.alpha(if theme.light { 0.048 } else { 0.06 }),
                    theme,
                ));
            }
            let mut active_bg = el()
                .key("settings-nav-active")
                .absolute(0., active_y)
                .size(rail_w, item_h)
                .radius(10.)
                .continuous_corners()
                .fill(
                    theme
                        .highlight()
                        .alpha(if theme.light { 0.11 } else { 0.14 }),
                );
            if theme.motion {
                active_bg = active_bg.frame_motion(Curve::Spring(Spring::new(0.28, 0.05)));
            }
            nav_list = nav_list.child(active_bg);

            let mut items_col = col()
                .key("settings-nav-rows")
                .size(rail_w, nav_h)
                .gap(ITEM_GAP);
            for (idx, (tab, key, title, _, glyph)) in TABS.into_iter().enumerate() {
                let selected = idx == active_idx;
                let fg = if selected {
                    theme.highlight()
                } else {
                    theme.fg.alpha(0.78)
                };
                let ic_color = if selected {
                    theme.highlight()
                } else {
                    theme.fg.alpha(0.60)
                };
                let row_el = row()
                    .size(rail_w - 22., item_h)
                    .center_y()
                    .gap(10.)
                    .child(icon(glyph, 16.).color(ic_color))
                    .child(styled_text(title, theme.ty_body()).color(fg));
                items_col = items_col.child(
                    el().key(key)
                        .role("button")
                        .label(title)
                        .focusable(true)
                        .focus_ring(1.5, 1., theme.highlight())
                        .size(rail_w, item_h)
                        .px(11.)
                        .radius(10.)
                        .cursor(Cursor::Pointer)
                        .press_scale(0.985)
                        .on_hover_change(move |s: &mut Player, over, tx| {
                            if over {
                                s.hover.enter(HoverGroup::SettingsNav, idx, tx);
                            }
                        })
                        .on_press(move |s: &mut Player, tx: &mut Tx| {
                            s.settings_tab = tab;
                            s.clear_settings_search();
                            s.hover.clear();
                            tx.animated();
                        })
                        .child(row_el),
                );
            }
            col()
                .size(rail_w, list_max_h)
                .scroll(ScrollSpec::default())
                .child(nav_list.child(items_col))
        };

        let mut rail = col().size(rail_w, body_h).gap(12.);
        if !in_dialog {
            rail = rail.child(search_box(s, rail_w, theme));
        }
        let rail = rail.child(sidebar_body);

        row()
            .absolute(container_x, start_y)
            .size(container_w, body_h)
            .gap(gutter)
            .child(rail)
            .child(el().size(1., body_h - 10.).fill(theme.fg.alpha(0.09)))
            .child(build_right(content_w, body_h))
    } else {
        // A vertical results list keeps every match reachable on small windows.
        let content_w = w - 28.;
        let search_h = (36. * ls).round();
        let mut content = col()
            .absolute(14., top + 4.)
            .size(content_w, h - top - 4.)
            .gap(10.);
        let mut body_h = h - top - 4. - lower_inset;
        if !in_dialog {
            content = content.child(search_box(s, content_w, theme));
            body_h -= search_h + 10.;
        }
        if !searching {
            let tab_w = (content_w + 4.) / TABS.len() as f32 - 4.;
            let tab_h = (28. * ls).round();
            let strip_h = tab_h + 2.;
            let mut strip = row().size(content_w, strip_h).gap(4.).center_y();
            for (idx, (tab, key, title, ..)) in TABS.into_iter().enumerate() {
                let selected = idx == active_idx;
                strip = strip.child(
                    el().key(key)
                        .role("button")
                        .label(title)
                        .focusable(true)
                        .focus_ring(1.5, 1., theme.highlight())
                        .size(tab_w, tab_h)
                        .center()
                        .radius(7.5)
                        .cursor(Cursor::Pointer)
                        .fill(if selected {
                            theme.highlight()
                        } else {
                            theme.fg.alpha(0.06)
                        })
                        .on_press(move |s: &mut Player, tx: &mut Tx| {
                            s.settings_tab = tab;
                            s.clear_settings_search();
                            s.hover.clear();
                            tx.animated();
                        })
                        .child(styled_text(title, theme.ty_sub_strong()).color(
                            if selected {
                                if theme.light { white() } else { ink() }
                            } else {
                                theme.fg
                            },
                        )),
                );
            }
            content = content.child(strip);
            body_h -= strip_h + 10.;
        }
        content.child(build_right(content_w, body_h))
    };

    let page = el()
        .key("settings-page")
        .role("region")
        .label("设置")
        .absolute(0., 0.)
        .size(w, h)
        .on_background_press(|s: &mut Player, tx: &mut Tx| {
            if s.settings_dropdown.take().is_some() {
                s.hover.clear();
                tx.animated();
            }
        })
        .child(workspace);

    if in_dialog {
        return page;
    }
    zoom_popup(page, 1.035, theme)
}

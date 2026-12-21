use super::*;
use crate::covers::CoverKey;
use crate::library::{self, HomeSource};
use crate::PlaylistSourceKind;
use rune::{ElementShader, Icon, LineCap, ShaderSpec, Shadow, Shape, TextEdit, canvas, edit_access_opt, text_input};
use std::sync::LazyLock;

fn google_fluid_color(t: f32) -> Color {
    let stops = [
        (0.00_f32, Color::srgb(0x4285f4)), // Google Blue
        (0.32_f32, Color::srgb(0x34a853)), // Google Green
        (0.66_f32, Color::srgb(0xfbbc04)), // Google Yellow
        (1.00_f32, Color::srgb(0xea4335)), // Google Red
    ];
    let t = t.clamp(0.0, 1.0);
    for pair in stops.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let f = ((t - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
            return c0.mix(c1, f);
        }
    }
    stops[3].1
}

/// Static Player Land brand logo: our signature Dynamic Island stadium pill wrapped in
/// a Google-2025 4-hue fluid progress ring with a sculpted white play mark inside.
/// Intentionally static (zero idle/hover animation).
pub(super) fn brand_logo(width: f32) -> El {
    let height = (width * (102.0 / 190.0)).round();
    let (cx, cy, hs, rad) = (95.0_f32, 51.0_f32, 44.0_f32, 45.0_f32);
    let stadium_pt = |u: f32| -> [f32; 2] {
        use std::f32::consts::{FRAC_PI_2, PI};
        let top_seg = hs;
        let arc_len = PI * rad;
        let bot_seg = 2.0 * hs;
        let total = 4.0 * hs + 2.0 * arc_len;
        let d = (u.rem_euclid(1.0)) * total;
        if d < top_seg {
            [cx + d, cy - rad]
        } else if d < top_seg + arc_len {
            let a = -FRAC_PI_2 + (d - top_seg) / rad;
            [cx + hs + rad * a.cos(), cy + rad * a.sin()]
        } else if d < top_seg + arc_len + bot_seg {
            let s = d - (top_seg + arc_len);
            [cx + hs - s, cy + rad]
        } else if d < top_seg + 2.0 * arc_len + bot_seg {
            let a = FRAC_PI_2 + (d - (top_seg + arc_len + bot_seg)) / rad;
            [cx - hs + rad * a.cos(), cy + rad * a.sin()]
        } else {
            let s = d - (top_seg + 2.0 * arc_len + bot_seg);
            [cx - hs + s, cy - rad]
        }
    };

    let track_pts: Vec<[f32; 2]> = (0..64)
        .map(|i| stadium_pt(i as f32 / 64.0))
        .collect();
    let mut ring = Shape::new()
        .view_box(190.0, 102.0)
        .stroke_with(
            track_pts,
            true,
            11.4,
            LineCap::Round,
            Color::srgb(0x8a92a1).alpha(0.24),
        );

    const ARC_SEGS: usize = 44;
    const PROGRESS: f32 = 0.74;
    for i in 0..ARC_SEGS {
        let u0 = (i as f32 / ARC_SEGS as f32) * PROGRESS;
        let u1 = ((i + 1) as f32 / ARC_SEGS as f32) * PROGRESS;
        let u_mid = 0.5 * (u0 + u1) / PROGRESS;
        let c = google_fluid_color(u_mid);
        ring = ring.stroke_with(
            vec![stadium_pt(u0), stadium_pt(0.5 * (u0 + u1)), stadium_pt(u1)],
            false,
            11.4,
            LineCap::Round,
            c,
        );
    }

    static BRAND_PLAY: Icon = Icon {
        name: "brand-play",
        view: 100.0,
        body: r#"<path fill="currentColor" d="M32 23 C32 16 39.5 11.7 45.6 15.2 L81.8 36.2 C87.9 39.7 87.9 48.3 81.8 51.8 L45.6 72.8 C39.5 76.3 32 72 32 65 Z" transform="translate(0 6)"/>"#,
    };

    let pad_x = (width * (6.2 / 190.0)).max(1.5);
    let pad_y = (height * (6.2 / 102.0)).max(1.5);
    let core_w = (width - pad_x * 2.0).max(8.0);
    let core_h = (height - pad_y * 2.0).max(8.0);
    let core_r = core_h * 0.5;
    let play_sz = (core_h * 0.62).round();

    let core = el()
        .absolute(pad_x, pad_y)
        .size(core_w, core_h)
        .radius(core_r)
        .clip_rounded(core_r)
        .center()
        .gradient(Color::srgb(0x232732), Color::srgb(0x13161d))
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 1.5,
            spread: 0.0,
            color: Color::WHITE.alpha(0.22),
            inset: true,
        })
        .shadow(6.0, 18.0, Color::BLACK.alpha(0.22))
        .child(icon(&BRAND_PLAY, play_sz).color(Color::WHITE));

    el().key("home-brand-logo")
        .size(width, height)
        .child(core)
        .child(canvas(ring).absolute(0.0, 0.0).size(width, height))
}

// A few quiet miniatures of the player. No controls or text compete with
// the actual actions, and they disappear when space is needed by the library.
fn floating_player(theme: Theme, video: bool, tint: Color) -> El {
    let (w, h) = if video { (122., 72.) } else { (114., 32.) };
    let pane = if theme.light {
        white()
    } else {
        Color::srgb(0x424d60)
    };
    let track = theme.fg.alpha(if theme.light { 0.075 } else { 0.105 });
    let line = |x, y, w, c| el().absolute(x, y).size(w, 3.).radius(1.5).fill(c);
    let card = el()
        .size(w, h)
        .radius(if video { 13. } else { 16. })
        .continuous_corners()
        .fill(pane.alpha(if theme.light { 0.64 } else { 0.28 }))
        .border(0.9, white().alpha(if theme.light { 0.8 } else { 0.08 }))
        .shadow(
            5.,
            18.,
            Color::srgb(0x142b47).alpha(if theme.light { 0.054 } else { 0.16 }),
        );
    if video {
        card.child(
            el().absolute(47., 16.)
                .size(28., 28.)
                .radius(14.)
                .center()
                .fill(tint.alpha(0.105))
                .child(icon(&OPEN_MEDIA, 13.).color(tint.alpha(0.57))),
        )
        .child(line(11., 57., 100., track))
        .child(line(11., 57., 38., tint.alpha(0.45)))
    } else {
        card.child(
            el().absolute(5., 5.)
                .size(22., 22.)
                .radius(11.)
                .center()
                .fill(tint.alpha(0.24))
                .child(el().size(6., 6.).radius(3.).fill(pane.alpha(0.86))),
        )
        .child(line(35., 11., 55., track))
        .child(line(35., 18., 34., track))
        .child(line(51., 0., 32., tint.alpha(0.42)).h(1.5))
    }
}

fn home_backdrop(w: f32, h: f32, dragging: bool, welcome: bool, theme: Theme) -> El {
    static SHORE: LazyLock<ShaderSpec> =
        LazyLock::new(|| ShaderSpec::new(include_str!("shore.wgsl")));
    let paper = if theme.light { 0xf7fbff } else { 0x101927 };
    let tint = if theme.light { 0xd6f2ef } else { 0x12333f };
    let wash = el()
        .absolute(0., 0.)
        .size(w, h)
        .gradient(Color::srgb(paper), Color::srgb(tint))
        .shader(ElementShader::new(&*SHORE).uniform_vec4([
            theme.light as u8 as f32,
            dragging as u8 as f32,
            0.,
            0.,
        ]));
    let mut layer = el()
        .key("home-backdrop")
        .absolute(0., 0.)
        .size(w, h)
        .child(wash);
    if welcome && w >= 724. && h >= 410. {
        let inset = (w * 0.062).min(124.);
        let y = (h * 0.19).max(84.);
        layer = layer
            .child(
                floating_player(theme, false, Color::srgb(0x21b49b))
                    .absolute(inset, y)
                    .rotate(-0.085),
            )
            .child(
                floating_player(theme, true, Color::srgb(0x518fe7))
                    .absolute(w - inset - 122., y - 4.)
                    .rotate(0.069),
            )
            .child(
                floating_player(theme, false, Color::srgb(0xf7aa54))
                    .absolute(w - inset - 142., h * 0.81)
                    .rotate(-0.061),
            );
    }
    layer
}

fn welcome_stage(s: &Player, w: f32, h: f32, compact: bool, theme: Theme) -> El {
    let accent = theme.highlight();
    let light = theme.light;
    let ls = theme.layout_scale();
    let logo_w = if compact { 82. } else { 112. };
    let title_style = TextStyle::new(
        theme.font_px(if compact { 20. } else { 25. }),
        570.,
    )
    .lh(theme.line_px(if compact { 26. } else { 33. }));
    let btn_style = if compact {
        theme.compact_scale().ty_sub_strong()
    } else {
        theme.ty_body()
    };
    let btn_h = (if compact { 35. } else { 40. } * ls.clamp(0.95, 1.14)).round();
    let btn_r = if compact { 9. } else { 11. };
    let icon_sz = if compact { 15. } else { 17. };
    let btn_pad_x = if compact { 14. } else { 20. };

    let new_pl_need = rune::text::advance("新建播放列表", btn_style).ceil() + icon_sz + 8. + btn_pad_x * 2.;
    let open_need = rune::text::advance("打开文件", btn_style).ceil() + icon_sz + 8. + btn_pad_x * 2.;
    let btn_w = new_pl_need
        .max(open_need)
        .max(if compact { 126. } else { 150. })
        .min(((w - 44.) * 0.5).max(112.))
        .round();

    let accent_luma = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    let on_accent = if accent_luma > 0.42 {
        ink()
    } else {
        Color::WHITE
    };
    let primary_btn = button(
        "welcome-open-video",
        "打开文件  Ctrl+O",
        row()
            .center()
            .gap(8.)
            .child(icon(&OPEN_MEDIA, icon_sz).color(on_accent))
            .child(styled_text("打开文件", btn_style).color(on_accent)),
        |s, tx| s.browse(false, tx),
    )
    .size(btn_w, btn_h)
    .radius(btn_r)
    .continuous_corners()
    .fill(accent)
    .shadow(
        4.,
        14.,
        accent.alpha(if light { 0.22 } else { 0.24 }),
    )
    .hover_fill(accent.mix(if accent_luma > 0.42 { Color::WHITE } else { ink() }, 0.12))
    .press_fill(accent.mix(ink(), 0.16))
    .press_scale(0.97)
    .focus_ring(2., 2., accent);

    let secondary_bg = if light {
        Color::WHITE.alpha(0.88)
    } else {
        Color::srgb(0x2a2c33).alpha(0.88)
    };
    let secondary_btn = button(
        "welcome-new-playlist",
        "新建播放列表",
        row()
            .center()
            .gap(8.)
            .child(icon(&LIST, icon_sz).color(accent))
            .child(styled_text("新建播放列表", btn_style).color(theme.fg)),
        Player::open_playlist_modal,
    )
    .size(btn_w, btn_h)
    .radius(btn_r)
    .continuous_corners()
    .fill(secondary_bg)
    .border(1., theme.fg.alpha(if light { 0.11 } else { 0.14 }))
    .shadow(
        3.,
        12.,
        Color::BLACK.alpha(if light { 0.055 } else { 0.22 }),
    )
    .hover(theme.fg.alpha(if light { 0.045 } else { 0.08 }))
    .press(theme.fg.alpha(if light { 0.085 } else { 0.13 }))
    .press_scale(0.97)
    .focus_ring(2., 2., accent);

    let subtitle_text = if s.dragging {
        "松开即可打开播放"
    } else {
        "拖入视频或音乐即可播放"
    };

    let mut stack = col()
        .key("home-empty")
        .center()
        .gap(if compact { 7. } else { 17. })
        .child(brand_logo(logo_w))
        .child(
            col()
                .center()
                .gap(if compact { 4. } else { 6. })
                .child(
                    styled_text("Player Land", title_style)
                        .color(if s.dragging { accent } else { theme.fg })
                        .align(Align::Center),
                )
                .child(
                    styled_text(subtitle_text, theme.ty_sub())
                        .color(if s.dragging {
                            accent
                        } else {
                            theme.fg.alpha(0.66)
                        })
                        .align(Align::Center),
                ),
        )
        .child(
            row()
                .mt(if compact { 4. } else { 9. })
                .center()
                .gap(if compact { 10. } else { 12. })
                .child(primary_btn)
                .child(secondary_btn),
        );

    if let Some(err) = s.error.as_deref().filter(|_| !s.dragging) {
        stack = stack.child(
            el().px(14.)
                .py(6.)
                .radius(10.)
                .fill(Color::srgb(if light { 0xb43222 } else { 0xffa698 }).alpha(0.10))
                .child(
                    styled_text(err, theme.ty_sub())
                        .color(Color::srgb(if light { 0xb43222 } else { 0xffa698 }))
                        .max_w((w - 64.).max(180.))
                        .truncate_fade()
                        .help(err),
                ),
        );
    }

    if let Some(playlist) = s.library.selected_playlist()
        && let Some(idx) = s.library.selected_playlist_index()
        && !s.dragging
    {
        let label = format!("进入播放列表 · {}", playlist.name);
        let chip_style = theme.ty_sub();
        let chip_w = (rune::text::advance(&label, chip_style).ceil() + 42.)
            .clamp(120., (w - 48.).max(120.));
        let chip_h = (30. * ls.clamp(0.95, 1.12)).round();
        stack = stack.child(
            button(
                "welcome-switch-playlist",
                &label,
                row()
                    .center()
                    .gap(6.)
                    .child(icon(&LIST, 14.).color(theme.fg.alpha(0.62)))
                    .child(
                        styled_text(label.clone(), chip_style)
                            .color(theme.fg.alpha(0.72))
                            .max_w((chip_w - 38.).max(60.))
                            .truncate_fade(),
                    ),
                move |s, tx| {
                    s.select_home_source(HomeSource::Playlist(idx));
                    s.source_menu = false;
                    s.hover.clear();
                    tx.animated();
                },
            )
            .size(chip_w, chip_h)
            .radius(9.)
            .continuous_corners()
            .fill(theme.fg.alpha(if light { 0.04 } else { 0.06 }))
            .hover(theme.fg.alpha(if light { 0.075 } else { 0.11 }))
            .press(theme.fg.alpha(if light { 0.11 } else { 0.15 }))
            .press_scale(0.97)
            .focus_ring(1.5, 1., accent),
        );
    }

    let top = 48.0_f32;
    let stage_h = (h - top).max(180.);
    let lift = if compact { 6. } else { (stage_h * 0.14).min(100.) };
    let mut stage = el()
        .key("welcome")
        .absolute(0., top)
        .size(w, stage_h)
        .pb(lift)
        .center()
        .child(stack);

    if theme.motion {
        stage = stage
            .transition(
                Transition::offset(0., 12.)
                    .combined(Transition::scale(0.98))
                    .combined(Transition::opacity()),
            )
            .transition_motion(Curve::tween(0.28, Easing::ENTER), Curve::linear(0.09))
            .mount_whole();
    }
    stage
}

pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let compact = h < 380.;
    let show_welcome = s.library.source == HomeSource::Recent
        && s.library.recent.is_empty()
        && s.home_search.text.trim().is_empty();

    let mut home = el()
        .key("home-page")
        .absolute(0., 0.)
        .size(w, h)
        .child(home_backdrop(w, h, s.dragging, show_welcome, theme));
    if show_welcome {
        home = home.child(welcome_stage(s, w, h, compact, theme));
    } else {
        let built = build_card(s, w, h, compact, false, theme);
        home = home.child(built.card);

        if s.source_menu && !s.dragging {
            let tl = toolbar_layout(built.width, built.header_h, compact);
            let menu_w = tl.playlist_w.clamp(220., 284.);
            let anchor_x = (built.x + tl.playlist_x + tl.playlist_w - menu_w).max(12.);
            home = home.child(playlist_dropdown(
                s,
                w,
                h,
                anchor_x,
                built.y + tl.top_y + tl.btn_h + 6.,
                menu_w,
                theme,
            ));
        }
    }
    if s.dragging {
        home = home.child(
            el().key("drop-highlight")
                .absolute(7., 7.)
                .size(w - 14., h - 14.)
                .radius(15.)
                .fill(theme.wash.alpha(0.04))
                .border(1.5, theme.highlight().alpha(0.74)),
        );
    }
    home
}

/// In-player playlist switcher overlay reusing the Home card layout without the KTP corner badge.
/// Keeps the underlying video playing seamlessly; clicking outside or pressing Esc dismisses it.
pub(super) fn picker_overlay(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let compact = h < 380.;
    let built = build_card(s, w, h, compact, true, theme);
    let mut scrim = el()
        .key("playlist-picker-scrim")
        .role("dialog")
        .label("切换播放列表")
        .absolute(0., 0.)
        .size(w, h)
        .fill(Color::BLACK.alpha(0.36))
        .on_press(|s: &mut Player, tx: &mut Tx| {
            if s.source_menu {
                s.source_menu = false;
                s.hover.clear();
                tx.animated();
            } else {
                s.close_playlist_picker(tx);
            }
        })
        .child(built.card);

    if s.source_menu {
        let tl = toolbar_layout(built.width, built.header_h, compact);
        let menu_w = tl.playlist_w.clamp(220., 284.);
        let anchor_x = (built.x + tl.playlist_x + tl.playlist_w - menu_w).max(12.);
        scrim = scrim.child(playlist_dropdown(
            s,
            w,
            h,
            anchor_x,
            built.y + tl.top_y + tl.btn_h + 6.,
            menu_w,
            theme,
        ));
    }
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

struct BuiltCard {
    card: El,
    x: f32,
    y: f32,
    width: f32,
    header_h: f32,
}

fn build_card(
    s: &Player,
    w: f32,
    h: f32,
    compact: bool,
    in_picker: bool,
    theme: Theme,
) -> BuiltCard {
    let recent = s.library.source == HomeSource::Recent;
    let count = if recent {
        s.library.recent.len()
    } else {
        s.library.playlist_media.len()
    };
    let searching = !s.home_search.text.trim().is_empty();
    let matches = matching_items(s);
    let hits = matches.len();
    let accent = theme.highlight();
    let bg = if theme.light {
        Color::srgb(0xffffff)
    } else {
        Color::srgb(0x1c2430)
    };
    let margin = if w < 520. {
        12.
    } else {
        ((w - 520.) * 0.26 + 12.).min(140.)
    };
    let width = (w - margin * 2.)
        .floor()
        .clamp(352., 780.)
        .min(w - 24.);
    let ls = theme.layout_scale();
    let inset_x = card_inset_x(compact);
    let header_h = if compact {
        (46. * ls.clamp(0.96, 1.12)).round()
    } else {
        (60. * ls.clamp(0.96, 1.14)).round()
    };
    let search_h = if compact {
        (32. * ls.clamp(0.96, 1.12)).round()
    } else {
        (40. * ls.clamp(0.96, 1.14)).round()
    };
    let footer_h = if count == 0 && recent && !searching {
        0.
    } else if compact {
        (32. * ls.clamp(0.96, 1.12)).round()
    } else {
        (42. * ls.clamp(0.96, 1.14)).round()
    };
    let error = s.error.as_deref().filter(|_| !s.dragging);
    let error_h = if error.is_some() { (30. * ls).round() } else { 0. };
    let top_reserve = if in_picker {
        if compact { 16. } else { 24. }
    } else if compact {
        74.
    } else {
        92.
    };
    let available = h - top_reserve;
    // Keep the search box fixed as the list contracts to the matching rows.
    let (height, unfiltered_h) = if count == 0 {
        let empty_h = (h * 0.58).clamp(296., 420.).min(available);
        (empty_h, empty_h)
    } else {
        let (pad, row_h) = list_metrics(compact, theme);
        let fixed = header_h + search_h + error_h + footer_h + 2. * pad;
        let rows = ((available.min(h * 0.78) - fixed) / row_h).floor().max(1.);
        let fit = |n: usize| (fixed + (n as f32).min(rows) * row_h).min(available);
        (fit(hits.max(2).min(count)), fit(count))
    };
    let x = ((w - width) * 0.5).floor();
    let y = if in_picker {
        ((h - unfiltered_h) * 0.5).floor().max(12.)
    } else {
        (54. + (h - 54. - unfiltered_h) * 0.4).floor()
    };
    let body_h = height - header_h - search_h - footer_h - error_h;
    let mut card = col()
        .key(if in_picker { "playlist-picker" } else { "welcome" })
        .absolute(x, y)
        .size(width, height)
        .radius(if compact { 16. } else { 20. })
        .continuous_corners()
        .fill(if s.dragging && !in_picker {
            bg.mix(accent, 0.045)
        } else {
            bg.alpha(if theme.glass { 0.91 } else { 1. })
        })
        .border(
            1.,
            if s.dragging && !in_picker {
                accent
            } else {
                theme.fg.alpha(if in_picker && !theme.light { 0.14 } else { 0.10 })
            },
        )
        .shadow(
            if in_picker { 10. } else { 12. },
            if in_picker { 34. } else { 38. },
            Color::BLACK.alpha(if in_picker {
                0.34
            } else if theme.light {
                0.07
            } else {
                0.24
            }),
        )
        .child(toolbar(s, width, header_h, compact, theme))
        .child(search_field(
            s,
            width,
            search_h,
            inset_x,
            matches.first().map(|m| m.path.to_owned()),
            theme,
        ));
    if in_picker {
        card = card.on_press(|s: &mut Player, tx: &mut Tx| {
            if s.source_menu {
                s.source_menu = false;
                s.hover.clear();
                tx.animated();
            }
        });
    }

    if let Some(err) = error {
        card = card.child(
            row().size(width, error_h).px(inset_x).center_y().child(
                styled_text(err, theme.ty_sub())
                    .color(Color::srgb(if theme.light { 0xb43222 } else { 0xffa698 }))
                    .max_w(width - inset_x * 2.)
                    .truncate_fade()
                    .help(err),
            ),
        );
    }

    card = card.child(if (!in_picker && s.dragging) || (count == 0 && !searching) {
        empty_state(width, body_h, recent, !in_picker && s.dragging, theme)
    } else if hits == 0 {
        let reset_w = (rune::text::advance("清除搜索", theme.ty_sub_strong()).ceil() + 22.).max(72.);
        row()
            .key("home-no-results")
            .size(width, body_h)
            .gap(10.)
            .center()
            .child(styled_text("没有匹配的文件", theme.ty_sub()).color(theme.fg.alpha(0.68)))
            .child(
                button(
                    "reset-filter",
                    "清除搜索",
                    styled_text("清除搜索", theme.ty_sub_strong()).color(accent),
                    Player::clear_home_search,
                )
                .size(reset_w, (28. * ls).round())
                .radius(7.)
                .hover(accent.alpha(0.08)),
            )
    } else {
        video_list(s, matches, width, body_h, compact, theme)
    });

    if footer_h > 0. {
        let sub_style = theme.ty_sub();
        let footer_btn_h = (26. * ls).round();
        let count_text = if searching {
            format!("{hits} / {count} 项")
        } else if recent {
            format!("{count} 个文件")
        } else {
            format!("{count} 个项目")
        };
        let actions = if searching {
            if hits > 0 {
                styled_text("回车播放首项", sub_style)
                    .color(theme.fg.alpha(0.58))
                    .mr(8.)
            } else {
                el()
            }
        } else if recent {
            let clear_w = (rune::text::advance("清空记录", sub_style).ceil() + 18.).max(64.);
            button(
                "clear-recent",
                "清空最近播放",
                styled_text("清空记录", sub_style).color(theme.fg.alpha(0.70)),
                |s, tx| {
                    s.home_search = TextEdit::default();
                    s.library.clear_recent();
                    s.covers.clear();
                    s.hover.clear();
                    tx.animated();
                },
            )
            .size(clear_w, footer_btn_h)
            .radius(8.)
            .focus_ring(1.5, 1., accent)
            .hover(theme.fg.alpha(0.06))
            .press(theme.fg.alpha(0.10))
        } else {
            let active_idx = s.library.selected_playlist_index();
            let mut btns = row().gap(4.).center_y();
            if let Some(idx) = active_idx {
                let edit_w =
                    (rune::text::advance("管理来源", sub_style).ceil() + 34.).max(82.);
                btns = btns.child(
                    button(
                        "edit-playlist",
                        "编辑播放列表来源",
                        row()
                            .center_y()
                            .gap(5.)
                            .child(icon(&EDIT, 13.5).color(theme.fg.alpha(0.70)))
                            .child(styled_text("管理来源", sub_style).color(theme.fg.alpha(0.70))),
                        move |s, tx| s.edit_playlist_modal(idx, tx),
                    )
                    .size(edit_w, footer_btn_h)
                    .radius(8.)
                    .focus_ring(1.5, 1., accent)
                    .hover(theme.fg.alpha(0.06))
                    .press(theme.fg.alpha(0.10)),
                );
            }
            let refresh_w = (rune::text::advance("刷新", sub_style).ceil() + 32.).max(56.);
            btns.child(
                button(
                    "refresh-playlist",
                    "重新扫描播放列表",
                    row()
                        .center_y()
                        .gap(5.)
                        .child(icon(&REFRESH, 14.).color(theme.fg.alpha(0.70)))
                        .child(styled_text("刷新", sub_style).color(theme.fg.alpha(0.70))),
                    |s, tx| {
                        s.library.rescan();
                        s.covers.clear();
                        s.hover.clear();
                        tx.animated();
                    },
                )
                .size(refresh_w, footer_btn_h)
                .radius(8.)
                .focus_ring(1.5, 1., accent)
                .hover(theme.fg.alpha(0.06))
                .press(theme.fg.alpha(0.10)),
            )
        };
        card = card.child(
            row()
                .size(width, footer_h)
                .pl(inset_x)
                .pr(if compact { 6. } else { 10. })
                .center_y()
                .justify_between()
                .border_sides([1., 0., 0., 0.], theme.fg.alpha(0.07))
                .child(styled_text(count_text, sub_style).color(theme.fg.alpha(0.62)))
                .child(actions),
        );
    }
    if in_picker {
        card = zoom_popup(card, 1.045, theme);
    } else if theme.motion {
        card = card
            .transition(
                Transition::offset(0., 14.)
                    .combined(Transition::scale(0.976))
                    .combined(Transition::opacity()),
            )
            .transition_motion(Curve::tween(0.28, Easing::ENTER), Curve::linear(0.09))
            .mount_whole();
    }
    BuiltCard {
        card,
        x,
        y,
        width,
        header_h,
    }
}

struct ToolbarLayout {
    inset_x: f32,
    top_y: f32,
    btn_h: f32,
    recent_w: f32,
    playlist_x: f32,
    playlist_w: f32,
    caret_w: f32,
    open_x: f32,
}

fn card_inset_x(compact: bool) -> f32 {
    if compact { 12. } else { 18. }
}

fn toolbar_layout(width: f32, height: f32, compact: bool) -> ToolbarLayout {
    let narrow = width < 460.;
    let inset_x = card_inset_x(compact);
    let top_y = if compact { 8. } else { 13. };
    let bottom_gap = if compact { 8. } else { 9. };
    let btn_h = (height - top_y - bottom_gap).max(28.);
    let gap = if narrow { 6. } else { 8. };
    let caret_w = if narrow { 30. } else { 38. };
    let content_w = width - inset_x * 2.;
    let tabs_total = (content_w - btn_h - gap * 2.).max(120.);
    // Keep the toolbar aligned edge-to-edge with the search bar and list below,
    // with an exact 50/50 split between Recent and Playlist tabs.
    let recent_w = (tabs_total * 0.5).floor();
    let playlist_w = tabs_total - recent_w;
    let playlist_x = inset_x + recent_w + gap;
    let open_x = width - inset_x - btn_h;
    ToolbarLayout {
        inset_x,
        top_y,
        btn_h,
        recent_w,
        playlist_x,
        playlist_w,
        caret_w,
        open_x,
    }
}

fn toolbar(s: &Player, width: f32, height: f32, compact: bool, theme: Theme) -> El {
    let narrow = width < 460.;
    let tl = toolbar_layout(width, height, compact);
    let h = tl.btn_h;
    let r = if narrow { 9. } else { 10. };
    let tab_rect = |i: usize| {
        if i == 0 {
            [tl.inset_x, tl.top_y, tl.recent_w, h]
        } else {
            [tl.playlist_x, tl.top_y, tl.playlist_w, h]
        }
    };
    let accent = theme.highlight();
    let recent = s.library.source == HomeSource::Recent;
    let text = if narrow {
        theme.compact_scale().ty_sub_strong()
    } else {
        theme.ty_body()
    };
    let icon_size = if narrow { 17. } else { 19. };
    let spacing = if narrow { 5. } else { 8. };
    let caption = |glyph, title: &str, color| {
        row()
            .gap(spacing)
            .center_y()
            .child(icon(glyph, icon_size).color(color))
            .child(styled_text(title, text).color(color))
    };
    let tab = |node: El, i: usize| {
        let [tx, ty, tw, th] = tab_rect(i);
        node.absolute(tx, ty)
            .size(tw, th)
            .radius(r)
            .focus_ring(1.5, 1., accent)
            .hover(Color::TRANSPARENT)
            .press(theme.fg.alpha(0.065))
            .press_scale(0.975)
            .on_hover_change(move |s: &mut Player, over, tx| {
                if over {
                    s.hover.enter(HoverGroup::HomeToolbar, i, tx);
                }
            })
    };
    let mut strip = el()
        .key("home-toolbar")
        .size(width, height)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::HomeToolbar, tx);
            }
        });

    let [ax, ay, aw, ah] = tab_rect(usize::from(!recent));
    let mut active = el()
        .key("home-tab-active")
        .absolute(ax, ay)
        .size(aw, ah)
        .radius(r)
        .continuous_corners()
        .fill(accent.alpha(if theme.light { 0.095 } else { 0.12 }));
    if theme.motion {
        active = active.frame_motion(Curve::Spring(Spring::new(0.26, 0.05)));
    }
    strip = strip.child(active);
    if let Some(i @ 0..=1) = s.hover.index(HoverGroup::HomeToolbar) {
        strip = strip.child(sliding_plate(
            "home-toolbar-hover",
            tab_rect(i),
            r,
            theme.fg.alpha(if theme.light { 0.055 } else { 0.08 }),
            theme,
        ));
    }

    let open = button(
        "pick-file",
        "打开视频或音频  Ctrl+O",
        icon(&OPEN_MEDIA, if narrow { 18. } else { 20. }).color(accent),
        |s, tx| s.browse(false, tx),
    )
    .absolute(tl.open_x, tl.top_y)
    .size(h, h)
    .radius(r)
    .continuous_corners()
    .fill(theme.fg.alpha(if theme.light { 0.045 } else { 0.072 }))
    .focus_ring(1.5, 2., accent)
    .hover(theme.fg.alpha(if theme.light { 0.085 } else { 0.12 }))
    .press(theme.fg.alpha(if theme.light { 0.12 } else { 0.16 }))
    .on_hover_change(|s: &mut Player, over, tx| {
        if over {
            s.hover.leave_group(HoverGroup::HomeToolbar, tx);
        }
    });
    let muted = theme.fg.alpha(0.78);
    let history = button(
        "tab-recent",
        "最近播放",
        caption(&HISTORY, "最近播放", if recent { accent } else { muted }),
        |s, tx| {
            s.select_home_source(HomeSource::Recent);
            s.source_menu = false;
            tx.animated();
        },
    );
    let fg = if recent && !s.source_menu {
        muted
    } else {
        accent
    };
    let caret_w = tl.caret_w;
    let picker_w = tl.playlist_w - caret_w;
    let picker = if let Some(playlist) = s.library.selected_playlist() {
        let name = playlist.name.clone();
        let pl_label = row()
            .center_y()
            .gap(spacing)
            .child(icon(&LIST, icon_size).color(fg))
            .child(
                styled_text(&name, text)
                    .color(fg)
                    .max_w((picker_w - icon_size - spacing - 14.).max(32.))
                    .truncate_fade(),
            );
        button(
            "source-picker",
            &format!("播放列表 · {name}"),
            pl_label,
            |s, tx| {
                if let Some(idx) = s.library.selected_playlist_index() {
                    if s.library.source == HomeSource::Playlist(idx) {
                        s.source_menu = true;
                    } else {
                        s.select_home_source(HomeSource::Playlist(idx));
                    }
                    s.hover.clear();
                    tx.animated();
                }
            },
        )
    } else {
        button(
            "add-playlist",
            "新建播放列表",
            caption(&LIST, "播放列表", fg),
            Player::open_playlist_modal,
        )
    }
    .size(picker_w, h)
    .radius(r)
    .press_scale(0.98)
    .hover(Color::TRANSPARENT)
    .focus_ring(1.5, 1., accent);
    let mut arrow = icon(&CHEVRON_DOWN, 16.).color(fg).rotate(if s.source_menu {
        std::f32::consts::PI
    } else {
        0.
    });
    if theme.motion {
        arrow = arrow.rotate_motion(Curve::ease_in_out(0.18));
    }
    let caret = button("source-caret", "切换播放列表", arrow, |s, tx| {
        s.source_menu = true;
        s.hover.clear();
        tx.animated();
    })
    .size(caret_w, h)
    .radius(r)
    .fill(if s.source_menu {
        accent.alpha(0.10)
    } else {
        Color::TRANSPARENT
    })
    .hover(theme.fg.alpha(0.06))
    .focus_ring(1.5, 1., accent);
    let playlist_tab = row()
        .key("playlist-tab")
        .center_y()
        .child(picker)
        .child(caret)
        .child(
            el().absolute(picker_w, (h - 16.) * 0.5)
                .size(1., 16.)
                .fill(theme.fg.alpha(0.12)),
        );

    // The first Tab still reaches Open, even though it is the rightmost action.
    strip
        .child(open)
        .child(tab(history, 0))
        .child(tab(playlist_tab, 1))
}

fn empty_state(width: f32, height: f32, recent: bool, dragging: bool, theme: Theme) -> El {
    let compact = height < 200.;
    let title = if dragging {
        "松开即可打开"
    } else if recent {
        "将视频或音频拖到这里播放"
    } else {
        "播放列表内暂无媒体"
    };
    let mut empty = col()
        .key("home-empty")
        .center()
        .gap(if compact { 6. } else { 10. });
    if height >= 112. {
        let logo_w = if compact { 76. } else { 96. };
        empty = empty.child(brand_logo(logo_w));
    }
    empty = empty.child(
        styled_text(
            title,
            if compact {
                theme.ty_body()
            } else {
                theme.ty_heading()
            },
        )
        .color(if dragging {
            theme.highlight()
        } else {
            theme.fg
        }),
    );
    if !dragging && (height >= 140. || height < 112.) {
        let hint = if recent {
            "或按 Ctrl + O 选择文件"
        } else {
            "点击下方“管理来源”添加文件夹、音视频或流媒体链接"
        };
        empty = empty.child(styled_text(hint, theme.ty_sub()).color(theme.fg.alpha(0.62)));
    }
    el().key("home-list")
        .size(width, height)
        .center()
        .child(empty)
}

fn cover(
    s: &Player,
    path: &std::path::Path,
    w: f32,
    h: f32,
    progress: Option<f32>,
    theme: Theme,
) -> El {
    let is_stream = library::is_stream_url(path);
    let audio = library::is_audio(path);
    let key = CoverKey::new(&s.library, path);
    let thumb_w = if audio { h } else { w };
    let mut thumb = el()
        .size(thumb_w, h)
        .radius(6.)
        .clip_rounded(6.)
        .fill(theme.highlight().alpha(0.09))
        .center();
    if is_stream {
        thumb = thumb.child(icon(&GLOBE, 18.).color(theme.highlight().alpha(0.84)));
    } else if let Some(pixels) = s.covers.get(&key) {
        thumb = thumb.pixels_fit(pixels, SurfaceFit::Fill);
    } else if !audio
        && let Some(frame) = &s.return_frame
        && frame.key == key
    {
        thumb = thumb.native_surface(&frame.picture, SurfaceFit::Fill);
    } else {
        let glyph = if audio { &MUSIC } else { &FILM };
        thumb = thumb.child(icon(glyph, 18.).color(theme.highlight().alpha(0.8)));
    }
    if let Some(ratio) = progress {
        thumb = thumb.child(
            el().size(thumb_w, 3.)
                .absolute(0., h - 3.)
                .fill(Color::BLACK.alpha(0.48))
                .child(
                    el().size(thumb_w * ratio.clamp(0., 1.), 3.)
                        .fill(theme.accent),
                ),
        );
    }
    let node = el()
        .key(format!(
            "cover-{}-{:?}-{}",
            s.covers.revision,
            key.frame_ms,
            path.display()
        ))
        .size(w, h)
        .center()
        .child(thumb);
    if is_stream {
        node
    } else {
        node.on_visible(move |s: &mut Player, visible, tx| {
            s.covers.visible(&key, visible);
            tx.request_poll();
        })
    }
}

struct HomeItem<'a> {
    key: String,
    path: &'a std::path::Path,
    title: String,
    meta: String,
    progress: Option<f32>,
}

fn matching_items(s: &Player) -> Vec<HomeItem<'_>> {
    let query = s.home_search.text.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let matches = |title: &str| {
        if words.is_empty() {
            return true;
        }
        let name = title.to_lowercase();
        words.iter().all(|word| name.contains(word))
    };
    match s.library.source {
        HomeSource::Recent => s
            .library
            .recent
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| {
                let title = library::file_label(&item.path);
                if !matches(&title) {
                    return None;
                }
                let (meta, progress) = if item.duration > 0. {
                    (
                        format!("{} / {}", clock(item.time), clock(item.duration)),
                        Some((item.time / item.duration) as f32),
                    )
                } else {
                    (library::parent_label(&item.path), None)
                };
                Some(HomeItem {
                    key: format!("recent-{idx}"),
                    path: &item.path,
                    title,
                    meta,
                    progress,
                })
            })
            .collect(),
        HomeSource::Playlist(_) => s
            .library
            .playlist_media
            .iter()
            .enumerate()
            .filter(|(_, item)| matches(&item.name))
            .map(|(idx, item)| HomeItem {
                key: format!("playlist-item-{idx}"),
                path: &item.path,
                title: item.name.clone(),
                meta: if item.is_stream {
                    library::parent_label(&item.path)
                } else {
                    library::format_size(item.size)
                },
                progress: None,
            })
            .collect(),
    }
}

fn search_field(
    s: &Player,
    width: f32,
    height: f32,
    inset: f32,
    first: Option<std::path::PathBuf>,
    theme: Theme,
) -> El {
    let field_w = width - 2. * inset;
    let field_h = height - 2.;
    let clear = !s.home_search.text.is_empty();
    let hint_style = theme.ty_caption_num();
    let suffix_w = if clear {
        26.
    } else {
        (rune::text::advance("Ctrl + F", hint_style).ceil() + 14.).max(54.)
    };
    let accent = theme.highlight();
    let input = text_input(&s.home_search, theme.ty_sub())
        .key("home-search")
        .label("搜索当前列表  Ctrl+F")
        .single_line()
        .size((field_w - 48. - suffix_w).max(60.), field_h - 4.)
        .align_y(Align::Center)
        .color(theme.fg)
        .placeholder("搜索文件名或扩展名", theme.fg.alpha(0.53))
        .caret(accent, accent.alpha(0.22))
        .on_edit(|s: &mut Player| &mut s.home_search)
        .on_input_change(|s: &mut Player, _| s.hover.clear())
        .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
            if e.key != rune::Key::Escape {
                return false;
            }
            if s.home_search.text.is_empty() {
                tx.blur();
            } else {
                s.clear_home_search(tx);
            }
            true
        })
        .on_submit(move |s: &mut Player, tx: &mut Tx| {
            if let Some(path) = &first {
                s.open_from_home(path.clone(), tx);
            }
        });
    let suffix = if clear {
        button(
            "clear-home-search",
            "清除搜索  Esc",
            icon(&CLOSE, 11.).color(theme.fg.alpha(0.70)),
            Player::clear_home_search,
        )
        .size(suffix_w, 26.)
        .radius(7.)
        .hover(theme.fg.alpha(0.08))
    } else {
        el().size(suffix_w, 24.)
            .center()
            .child(styled_text("Ctrl + F", hint_style).color(theme.fg.alpha(0.52)))
    };
    el().size(width, height).px(inset).child(
        row()
            .key("home-search-box")
            .size(field_w, field_h)
            .center_y()
            .pl(11.)
            .pr(6.)
            .gap(8.)
            .radius(10.)
            .continuous_corners()
            .fill(theme.fg.alpha(if theme.light { 0.045 } else { 0.072 }))
            .focus_ring_for("home-search", 1.5, 0., accent)
            .focus_ring_always()
            .on_background_press(|_: &mut Player, tx: &mut Tx| {
                tx.focus_when_shown("home-search", false)
            })
            .child(icon(&SEARCH, 15.).color(theme.fg.alpha(0.58)))
            .child(input)
            .child(suffix),
    )
}

fn list_metrics(compact: bool, theme: Theme) -> (f32, f32) {
    let ls = theme.layout_scale();
    if compact {
        (4., (44. * ls.max(1.)).round())
    } else {
        (6., (64. * ls).round())
    }
}

fn video_list(
    s: &Player,
    matches: Vec<HomeItem<'_>>,
    width: f32,
    height: f32,
    compact: bool,
    theme: Theme,
) -> El {
    let (pad, row_h) = list_metrics(compact, theme);
    let inner_w = width - pad * 2.;
    let (cover_w, cover_h) = if compact { (56., 32.) } else { (80., 45.) };
    let gap = if compact { 8. } else { 12. };
    let meta_style = theme.ty_sub_num_regular();
    let rows: Vec<El> = matches
        .into_iter()
        .enumerate()
        .map(|(idx, item)| {
            let HomeItem {
                key,
                path,
                title,
                meta,
                progress,
            } = item;
            let path = path.to_owned();
            let meta_w = rune::text::advance(&meta, meta_style)
                .ceil()
                .min(inner_w * 0.44);
            let title_w = inner_w - 4. * gap - cover_w - meta_w;
            let art = cover(s, &path, cover_w, cover_h, progress, theme);
            row()
                .key(key)
                .role("button")
                .label(&title)
                .help(path.to_string_lossy().into_owned())
                .focusable(true)
                .focus_ring(1.5, 0., theme.highlight())
                .size(inner_w, row_h)
                .px(gap)
                .gap(gap)
                .center_y()
                .radius(9.)
                .cursor(Cursor::Pointer)
                .hover_group()
                .press(theme.fg.alpha(0.085))
                .on_hover_change(move |s: &mut Player, over, tx| {
                    if over {
                        s.hover.enter(HoverGroup::HomeList, idx, tx);
                    }
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| s.open_from_home(path.clone(), tx))
                .child(art)
                .child(
                    el().size(title_w, row_h).center_y().child(
                        styled_text(title, theme.ty_body())
                            .color(theme.fg)
                            .max_w(title_w)
                            .truncate_middle(),
                    ),
                )
                .child(
                    styled_text(meta, meta_style)
                        .color(theme.fg.alpha(0.64))
                        .align(Align::End)
                        .max_w(meta_w)
                        .truncate_fade(),
                )
        })
        .collect();

    let mut inner = el()
        .size(inner_w, rows.len() as f32 * row_h)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::HomeList, tx);
            }
        });
    if let Some(idx) = s.hover.index(HoverGroup::HomeList)
        && idx < rows.len()
    {
        inner = inner.child(sliding_plate(
            "home-list-hover",
            [0., idx as f32 * row_h, inner_w, row_h],
            9.,
            theme
                .highlight()
                .alpha(if theme.light { 0.065 } else { 0.09 }),
            theme,
        ));
    }
    el().key("home-list")
        .size(width, height)
        .padding(pad)
        .child(
            col()
                .key(format!(
                    "list-{:?}-{}",
                    s.library.source,
                    s.home_search.text.trim()
                ))
                .size(inner_w, height - pad * 2.)
                .scroll(ScrollSpec::default())
                .child(inner.child(col().key("home-list-rows").w_full().children(rows))),
        )
}

fn playlist_dropdown(
    s: &Player,
    w: f32,
    h: f32,
    anchor_x: f32,
    anchor_y: f32,
    menu_w: f32,
    theme: Theme,
) -> El {
    let accent = theme.highlight();
    let anchor_x = anchor_x.min(w - menu_w - 12.).max(12.);
    let inner_w = menu_w - 12.;
    let row_h = (34. * theme.layout_scale()).round();
    let mut items: Vec<El> = Vec::new();
    let mut option_ys: Vec<f32> = Vec::new();
    let mut cursor_y = 0.0_f32;

    if s.library.playlists.is_empty() {
        let empty_h = (30. * theme.layout_scale()).round();
        items.push(
            row().size(inner_w, empty_h).px(9.).center_y().child(
                styled_text("尚未创建播放列表", theme.ty_sub()).color(theme.fg.alpha(0.45)),
            ),
        );
        cursor_y += empty_h;
    } else {
        for (pl_idx, playlist) in s.library.playlists.iter().enumerate() {
            let opt_idx = option_ys.len();
            let active = s.library.source == HomeSource::Playlist(pl_idx);
            let title = playlist.name.clone();
            let tip = format!("{} · {} 个来源", playlist.name, playlist.source_count());
            option_ys.push(cursor_y);
            items.push(
                source_menu_row(
                    format!("source-playlist-{pl_idx}"),
                    &title,
                    icon(&LIST, 13.5).color(if active {
                        theme.fg
                    } else {
                        theme.fg.alpha(0.58)
                    }),
                    active,
                    Some(pl_idx),
                    opt_idx,
                    inner_w,
                    row_h,
                    accent,
                    theme,
                    move |s, tx| {
                        s.select_home_source(HomeSource::Playlist(pl_idx));
                        s.source_menu = false;
                        s.hover.clear();
                        tx.animated();
                    },
                )
                .help(tip),
            );
            cursor_y += row_h;
        }
    }

    items.push(
        el().size(inner_w, 9.)
            .center_y()
            .px(8.)
            .child(el().size(inner_w - 16., 1.).fill(theme.fg.alpha(0.075))),
    );
    cursor_y += 9.;

    let add_idx = option_ys.len();
    option_ys.push(cursor_y);
    items.push(source_menu_row(
        "source-add-playlist",
        "新建播放列表…",
        icon(&PLUS, 13.5).color(theme.fg.alpha(0.68)),
        false,
        None,
        add_idx,
        inner_w,
        row_h,
        accent,
        theme,
        Player::open_playlist_modal,
    ));
    cursor_y += row_h;

    let menu_h = (cursor_y + 12.).min((h - anchor_y - 16.).max(72.));
    let mut content = el()
        .size(inner_w, cursor_y)
        .on_hover_change(|s: &mut Player, over, tx| {
            if !over {
                s.hover.leave_group(HoverGroup::HomeSourceMenu, tx);
            }
        });
    if let Some(opt_y) = s
        .hover
        .index(HoverGroup::HomeSourceMenu)
        .and_then(|i| option_ys.get(i).copied())
    {
        content = content.child(sliding_plate(
            "source-menu-hover",
            [0., opt_y, inner_w, row_h],
            8.,
            theme.fg.alpha(if theme.light { 0.055 } else { 0.09 }),
            theme,
        ));
    }
    content = content.child(col().key("source-menu-rows").w_full().children(items));

    let menu_bg = if theme.light {
        Color::srgb(0xffffff).alpha(if theme.glass { 0.97 } else { 1. })
    } else {
        Color::srgb(0x2a2926).alpha(if theme.glass { 0.95 } else { 1. })
    };
    let menu = col()
        .key("source-dropdown")
        .role("menu")
        .label("播放列表")
        .modal_tx(true, |s: &mut Player, tx| {
            s.source_menu = false;
            s.hover.clear();
            tx.animated();
        })
        .size(menu_w, menu_h)
        .absolute(anchor_x, anchor_y)
        .radius(11.)
        .continuous_corners()
        .shadow(
            8.,
            22.,
            Color::BLACK.alpha(if theme.light { 0.10 } else { 0.34 }),
        )
        .border(1., theme.fg.alpha(0.10))
        .backdrop_blur(if theme.glass { 22. } else { 0. })
        .fill(menu_bg)
        .padding(6.)
        .child(
            col()
                .w_full()
                .h(menu_h - 12.)
                .scroll(ScrollSpec::default())
                .child(content),
        );

    if s.playlist_picker {
        zoom_popup(menu, 1.04, theme)
    } else {
        floating(menu, -4.)
    }
}

#[allow(clippy::too_many_arguments)]
fn source_menu_row(
    key: impl Into<String>,
    title: &str,
    glyph: El,
    active: bool,
    remove_idx: Option<usize>,
    opt_idx: usize,
    width: f32,
    height: f32,
    accent: Color,
    theme: Theme,
    on_select: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let label_max = (width - if remove_idx.is_some() { 90. } else { 50. }).max(60.);
    let mut right = row().gap(4.).center_y();
    if active {
        right = right.child(icon(&CHECK, 13.5).color(accent));
    }
    if let Some(rm_idx) = remove_idx {
        right = right.child(
            el().key(format!("remove-playlist-{rm_idx}"))
                .role("button")
                .label(format!("删除播放列表 {title}"))
                .help("删除此播放列表")
                .focusable(true)
                .focus_ring(1.5, 0., accent)
                .size(22., 22.)
                .center()
                .radius(6.)
                .cursor(Cursor::Pointer)
                .hover(theme.fg.alpha(0.10))
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.home_search = TextEdit::default();
                    s.library.remove_playlist(rm_idx);
                    s.source_menu = !s.library.playlists.is_empty();
                    s.hover.clear();
                    tx.animated();
                })
                .child(icon(&CLOSE, 11.).color(theme.fg.alpha(0.64))),
        );
    }
    row()
        .key(key.into())
        .role("menuitem")
        .label(title)
        .focus_ring(1.5, 0., accent)
        .focusable(true)
        .size(width, height)
        .px(9.)
        .gap(8.)
        .center_y()
        .justify_between()
        .radius(8.)
        .cursor(Cursor::Pointer)
        .press(theme.fg.alpha(0.10))
        .on_hover_change(move |s: &mut Player, over, tx| {
            if over {
                s.hover.enter(HoverGroup::HomeSourceMenu, opt_idx, tx);
            }
        })
        .on_press(on_select)
        .child(
            row().gap(8.).center_y().child(glyph).child(
                styled_text(title, theme.ty_body_regular())
                    .color(if active {
                        theme.fg
                    } else {
                        theme.fg.alpha(0.84)
                    })
                    .max_w(label_max)
                    .truncate_fade(),
            ),
        )
        .child(right)
}

/// Native Player Land modal for creating or editing a Playlist
/// (name + direct 3-way segmented source selector + local folders, files, and stream URLs).
pub(super) fn playlist_modal(s: &Player, w: f32, h: f32, theme: Theme) -> El {
    let Some(draft) = &s.playlist_modal else {
        return el();
    };
    let compact = h < 360. || w < 460.;
    let pad = if compact { 16. } else { 22. };
    let modal_w = (w - 36.).clamp(336., 468.);
    let inner_w = modal_w - pad * 2.;
    let accent = theme.highlight();
    let accent_luma = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    let on_accent = if accent_luma > 0.42 {
        ink()
    } else {
        Color::WHITE
    };
    let editing = draft.editing.is_some();
    let heading = if editing { "编辑播放列表" } else { "新建播放列表" };
    let submit_text = if editing { "保存修改" } else { "创建" };
    let can_submit = !draft.name.text.trim().is_empty()
        || !draft.folders.is_empty()
        || !draft.files.is_empty()
        || (draft.source_kind == PlaylistSourceKind::StreamUrl
            && !draft.url_input.text.trim().is_empty());

    let ls = theme.layout_scale();
    let field_h = (38. * ls).round();
    let modal_header = row()
        .w(inner_w)
        .center_y()
        .justify_between()
        .child(
            col()
                .gap(2.)
                .child(styled_text(heading, theme.ty_heading()).color(theme.fg))
                .child(if compact {
                    el()
                } else {
                    styled_text("支持混合管理本地文件夹、音视频与网络流媒体", theme.ty_caption())
                        .color(theme.fg.alpha(0.54))
                }),
        )
        .child(
            button(
                "dismiss-playlist-modal",
                "关闭  Esc",
                icon(&CLOSE, 13.5).color(theme.fg.alpha(0.58)),
                Player::close_playlist_modal,
            )
            .size(28., 28.)
            .radius(8.)
            .hover(theme.fg.alpha(0.08))
            .press(theme.fg.alpha(0.14)),
        );

    let field_bg = theme.fg.alpha(if theme.light { 0.045 } else { 0.072 });
    let name_section = col()
        .w(inner_w)
        .gap(6.)
        .child(styled_text("列表名称", theme.ty_sub()).color(theme.fg.alpha(0.64)))
        .child(
            row()
                .key("playlist-name-box")
                .size(inner_w, field_h)
                .px(12.)
                .center_y()
                .radius(10.)
                .continuous_corners()
                .fill(field_bg)
                .focus_ring_for("playlist-name-input", 1.5, 0., accent)
                .focus_ring_always()
                .on_background_press(|_: &mut Player, tx: &mut Tx| {
                    tx.focus_when_shown("playlist-name-input", false)
                })
                .child(
                    text_input(&draft.name, theme.ty_body_regular())
                        .key("playlist-name-input")
                        .label("播放列表名称")
                        .single_line()
                        .size(inner_w - 24., (field_h - 10.).max(24.))
                        .align_y(Align::Center)
                        .color(theme.fg)
                        .placeholder("输入名称，或留空自动按来源命名", theme.fg.alpha(0.42))
                        .caret(accent, accent.alpha(0.24))
                        .on_edit_opt(edit_access_opt(|s: &mut Player| {
                            s.playlist_modal.as_mut().map(|d| &mut d.name)
                        }))
                        .on_input_change(|s: &mut Player, _| {
                            if let Some(d) = &mut s.playlist_modal {
                                d.error = None;
                            }
                        })
                        .on_submit(|s: &mut Player, tx: &mut Tx| s.commit_playlist_modal(tx))
                        .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
                            if matches!(e.key, rune::Key::Escape) {
                                s.close_playlist_modal(tx);
                                return true;
                            }
                            false
                        }),
                ),
        );

    // Direct 3-way segmented bar for Folder / Local File / Stream URL (no nested dropdown).
    let seg_pad = 3.0_f32;
    let seg_gap = 3.0_f32;
    let seg_h = (34. * ls).round();
    let seg_cell_w = ((inner_w - seg_pad * 2. - seg_gap * 2.) / 3.).floor();
    let active_idx = match draft.source_kind {
        PlaylistSourceKind::LocalFolder => 0usize,
        PlaylistSourceKind::LocalFile => 1,
        PlaylistSourceKind::StreamUrl => 2,
    };
    let active_x = seg_pad + active_idx as f32 * (seg_cell_w + seg_gap);
    let mut seg_indicator = el()
        .key("playlist-source-indicator")
        .absolute(active_x, seg_pad)
        .size(seg_cell_w, seg_h - seg_pad * 2.)
        .radius(7.5)
        .continuous_corners()
        .fill(if theme.light {
            Color::srgb(0xffffff)
        } else {
            white().alpha(0.11)
        })
        .shadow(
            1.5,
            5.,
            Color::BLACK.alpha(if theme.light { 0.07 } else { 0.22 }),
        );
    if theme.motion {
        seg_indicator = seg_indicator.frame_motion(Curve::Spring(Spring::new(0.26, 0.04)));
    }

    let mut seg_bar = el()
        .key("playlist-source-kind")
        .size(inner_w, seg_h)
        .radius(10.)
        .continuous_corners()
        .fill(field_bg)
        .child(seg_indicator);

    for (idx, (kind, key, label_txt, glyph)) in [
        (PlaylistSourceKind::LocalFolder, "source-kind-folder", "文件夹", &FOLDER),
        (PlaylistSourceKind::LocalFile, "source-kind-file", "本地文件", &FILM),
        (PlaylistSourceKind::StreamUrl, "source-kind-stream", "流媒体", &GLOBE),
    ]
    .into_iter()
    .enumerate()
    {
        let selected = draft.source_kind == kind;
        let x = seg_pad + idx as f32 * (seg_cell_w + seg_gap);
        seg_bar = seg_bar.child(
            row()
                .key(key)
                .role("tab")
                .label(label_txt)
                .focusable(true)
                .focus_ring(1.5, 0., accent)
                .absolute(x, seg_pad)
                .size(seg_cell_w, seg_h - seg_pad * 2.)
                .center()
                .gap(6.)
                .radius(7.5)
                .cursor(Cursor::Pointer)
                .hover(if selected {
                    Color::TRANSPARENT
                } else {
                    theme.fg.alpha(0.05)
                })
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    if let Some(d) = &mut s.playlist_modal {
                        d.source_kind = kind;
                        d.source_picker_open = false;
                        d.error = None;
                        if kind == PlaylistSourceKind::StreamUrl {
                            tx.focus_when_shown("playlist-url-input", false);
                        }
                        tx.animated();
                    }
                })
                .child(icon(glyph, 14.).color(if selected {
                    accent
                } else {
                    theme.fg.alpha(0.58)
                }))
                .child(
                    styled_text(
                        label_txt,
                        if selected {
                            theme.ty_sub_strong()
                        } else {
                            theme.ty_sub()
                        },
                    )
                    .color(if selected {
                        theme.fg
                    } else {
                        theme.fg.alpha(0.68)
                    }),
                ),
        );
    }

    let action_area = match draft.source_kind {
        PlaylistSourceKind::LocalFolder | PlaylistSourceKind::LocalFile => {
            let is_folder = draft.source_kind == PlaylistSourceKind::LocalFolder;
            let glyph = if is_folder { &LINK_FOLDER } else { &FILE_PLUS };
            let title = if is_folder {
                "选择本地文件夹…"
            } else {
                "选择本地音视频文件…"
            };
            let add_h = (40. * ls).round();
            row()
                .key("playlist-add-source")
                .role("button")
                .label(title)
                .focusable(true)
                .focus_ring(1.5, 1., accent)
                .size(inner_w, add_h)
                .center()
                .gap(8.)
                .radius(10.)
                .continuous_corners()
                .cursor(Cursor::Pointer)
                .fill(accent.alpha(if theme.light { 0.075 } else { 0.11 }))
                .border(1., accent.alpha(if theme.light { 0.22 } else { 0.26 }))
                .hover(accent.alpha(if theme.light { 0.12 } else { 0.17 }))
                .press(accent.alpha(if theme.light { 0.18 } else { 0.23 }))
                .press_scale(0.985)
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    if is_folder {
                        s.pick_playlist_folder(tx);
                    } else {
                        s.pick_playlist_file(tx);
                    }
                })
                .child(icon(glyph, 16.).color(accent))
                .child(styled_text(title, theme.ty_body()).color(accent))
        }
        PlaylistSourceKind::StreamUrl => {
            let url_h = (38. * ls).round();
            let add_btn_style = theme.ty_sub_strong();
            let add_btn_w = (rune::text::advance("添加", add_btn_style).ceil() + 34.).max(66.);
            let url_box_w = (inner_w - add_btn_w - 8.).max(150.);
            let has_url = !draft.url_input.text.trim().is_empty();
            row()
                .w(inner_w)
                .h(url_h)
                .gap(8.)
                .center_y()
                .child(
                    row()
                        .size(url_box_w, url_h)
                        .px(11.)
                        .gap(7.)
                        .center_y()
                        .radius(10.)
                        .continuous_corners()
                        .fill(field_bg)
                        .focus_ring_for("playlist-url-input", 1.5, 0., accent)
                        .focus_ring_always()
                        .child(icon(&GLOBE, 14.).color(theme.fg.alpha(0.50)))
                        .child(
                            text_input(&draft.url_input, theme.ty_sub())
                                .key("playlist-url-input")
                                .label("流媒体链接")
                                .single_line()
                                .size((url_box_w - 42.).max(80.), (url_h - 8.).max(24.))
                                .align_y(Align::Center)
                                .color(theme.fg)
                                .placeholder("https://... 或 rtsp://...", theme.fg.alpha(0.42))
                                .caret(accent, accent.alpha(0.24))
                                .on_edit_opt(edit_access_opt(|s: &mut Player| {
                                    s.playlist_modal.as_mut().map(|d| &mut d.url_input)
                                }))
                                .on_input_change(|s: &mut Player, _| {
                                    if let Some(d) = &mut s.playlist_modal {
                                        d.error = None;
                                    }
                                })
                                .on_submit(|s: &mut Player, tx: &mut Tx| {
                                    s.add_playlist_url(tx);
                                })
                                .on_input_key(
                                    |s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
                                        if matches!(e.key, rune::Key::Escape) {
                                            s.close_playlist_modal(tx);
                                            return true;
                                        }
                                        false
                                    },
                                ),
                        ),
                )
                .child(
                    button(
                        "playlist-add-url",
                        "添加流媒体链接",
                        styled_text("添加", add_btn_style).color(if has_url {
                            accent
                        } else {
                            theme.fg.alpha(0.68)
                        }),
                        |s, tx| {
                            s.add_playlist_url(tx);
                        },
                    )
                    .size(add_btn_w, url_h)
                    .radius(10.)
                    .continuous_corners()
                    .fill(if has_url {
                        accent.alpha(if theme.light { 0.11 } else { 0.16 })
                    } else {
                        field_bg
                    })
                    .hover(theme.fg.alpha(if theme.light { 0.09 } else { 0.13 })),
                )
        }
    };

    let source_count = draft.folders.len() + draft.files.len();
    let mut source_section = col()
        .key("playlist-source-box")
        .w(inner_w)
        .gap(8.)
        .child(
            row()
                .w(inner_w)
                .center_y()
                .justify_between()
                .child(styled_text("媒体来源", theme.ty_sub()).color(theme.fg.alpha(0.64)))
                .child(if source_count > 0 {
                    styled_text(format!("已添加 {source_count} 项"), theme.ty_caption())
                        .color(accent)
                } else {
                    el()
                }),
        )
        .child(seg_bar)
        .child(action_area);

    if let Some(err) = &draft.error {
        source_section = source_section.child(
            styled_text(err.clone(), theme.ty_caption())
                .color(Color::srgb(if theme.light { 0xb43222 } else { 0xffa698 }))
                .max_w(inner_w)
                .truncate_fade(),
        );
    }

    if source_count > 0 {
        let list_inner_w = inner_w - 12.;
        let mut rows_col = col().w(list_inner_w).gap(3.);
        for (i, dir) in draft.folders.iter().enumerate() {
            let name = library::file_label(dir);
            rows_col = rows_col.child(draft_source_row(
                format!("draft-folder-{i}"),
                format!("remove-draft-folder-{i}"),
                &FOLDER,
                &name,
                "文件夹",
                list_inner_w,
                theme,
                move |s, tx| {
                    if let Some(d) = &mut s.playlist_modal
                        && i < d.folders.len()
                    {
                        d.folders.remove(i);
                        tx.animated();
                    }
                },
            ));
        }
        for (i, file) in draft.files.iter().enumerate() {
            let is_stream = library::is_stream_url(file);
            let name = library::file_label(file);
            let tag = if is_stream {
                library::parent_label(file)
            } else {
                "本地文件".into()
            };
            let glyph = if is_stream {
                &GLOBE
            } else if library::is_audio(file) {
                &MUSIC
            } else {
                &FILM
            };
            rows_col = rows_col.child(draft_source_row(
                format!("draft-file-{i}"),
                format!("remove-draft-file-{i}"),
                glyph,
                &name,
                &tag,
                list_inner_w,
                theme,
                move |s, tx| {
                    if let Some(d) = &mut s.playlist_modal
                        && i < d.files.len()
                    {
                        d.files.remove(i);
                        tx.animated();
                    }
                },
            ));
        }
        let item_step = (30. * ls).round() + 3.;
        let list_h = (source_count as f32 * item_step).min(if compact { 66. } else { 120. });
        source_section = source_section.child(
            col()
                .w(inner_w)
                .padding(6.)
                .radius(10.)
                .continuous_corners()
                .fill(theme.fg.alpha(if theme.light { 0.025 } else { 0.04 }))
                .child(
                    col()
                        .size(list_inner_w, list_h)
                        .scroll(ScrollSpec::default())
                        .child(rows_col),
                ),
        );
    }

    let cancel_style = theme.ty_body_regular();
    let submit_style = theme.ty_body();
    let btn_h = (36. * ls).round();
    let cancel_w = (rune::text::advance("取消", cancel_style).ceil() + 32.).max(72.);
    let submit_w = (rune::text::advance(submit_text, submit_style).ceil() + 40.).clamp(88., 152.);
    let submit_bg = if can_submit {
        accent
    } else {
        theme.fg.alpha(if theme.light { 0.08 } else { 0.10 })
    };
    let submit_fg = if can_submit {
        on_accent
    } else {
        theme.fg.alpha(0.38)
    };
    let footer = row()
        .w(inner_w)
        .pt(4.)
        .gap(8.)
        .center_y()
        .justify_end()
        .child(
            button(
                "cancel-playlist-modal",
                "取消",
                styled_text("取消", cancel_style).color(theme.fg.alpha(0.72)),
                Player::close_playlist_modal,
            )
            .size(cancel_w, btn_h)
            .radius(10.)
            .continuous_corners()
            .fill(theme.fg.alpha(if theme.light { 0.045 } else { 0.07 }))
            .hover(theme.fg.alpha(if theme.light { 0.08 } else { 0.11 }))
            .press(theme.fg.alpha(0.14)),
        )
        .child(
            button(
                "confirm-playlist-modal",
                submit_text,
                styled_text(submit_text, submit_style).color(submit_fg),
                Player::commit_playlist_modal,
            )
            .size(submit_w, btn_h)
            .radius(10.)
            .continuous_corners()
            .fill(submit_bg)
            .hover_fill(if can_submit {
                accent.mix(if accent_luma > 0.42 { Color::WHITE } else { ink() }, 0.12)
            } else {
                theme.fg.alpha(0.11)
            })
            .press_fill(if can_submit {
                accent.mix(ink(), 0.16)
            } else {
                theme.fg.alpha(0.12)
            }),
        );

    let dialog = col()
        .key("playlist-modal")
        .role("dialog")
        .label(heading)
        .w(modal_w)
        .px(pad)
        .py(if compact { 16. } else { 20. })
        .gap(if compact { 12. } else { 16. })
        .radius(16.)
        .continuous_corners()
        .fill(if theme.light {
            Color::srgb(0xffffff)
        } else {
            Color::srgb(0x252422)
        })
        .border(1., theme.fg.alpha(if theme.light { 0.095 } else { 0.11 }))
        .shadow(
            12.,
            36.,
            Color::BLACK.alpha(if theme.light { 0.15 } else { 0.44 }),
        )
        .on_press(|_: &mut Player| {})
        .child(modal_header)
        .child(name_section)
        .child(source_section)
        .child(footer);

    let dialog = zoom_popup(dialog, 1.045, theme);

    let mut scrim = el()
        .key("playlist-modal-scrim")
        .absolute(0., 0.)
        .size(w, h)
        .center()
        .fill(Color::BLACK.alpha(if theme.light { 0.24 } else { 0.50 }))
        .on_press(Player::close_playlist_modal)
        .child(dialog);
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

#[allow(clippy::too_many_arguments)]
fn draft_source_row(
    key: String,
    remove_key: String,
    glyph: &'static rune::Icon,
    name: &str,
    tag: &str,
    width: f32,
    theme: Theme,
    on_remove: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let row_h = (30. * theme.layout_scale()).round();
    let tag_style = theme.ty_caption();
    let tag_w = rune::text::advance(tag, tag_style).ceil().min(96.);
    let name_w = (width - 66. - tag_w).max(60.);
    row()
        .key(key)
        .size(width, row_h)
        .px(8.)
        .gap(8.)
        .center_y()
        .justify_between()
        .radius(7.)
        .fill(theme.fg.alpha(if theme.light { 0.036 } else { 0.05 }))
        .child(
            row()
                .gap(7.)
                .center_y()
                .child(icon(glyph, 13.5).color(theme.fg.alpha(0.60)))
                .child(
                    styled_text(name, theme.ty_sub())
                        .color(theme.fg.alpha(0.88))
                        .max_w(name_w)
                        .truncate_middle(),
                ),
        )
        .child(
            row()
                .gap(6.)
                .center_y()
                .child(
                    styled_text(tag, tag_style)
                        .color(theme.fg.alpha(0.46))
                        .max_w(tag_w)
                        .truncate_fade(),
                )
                .child(
                    el().key(remove_key)
                        .role("button")
                        .label(format!("移除 {name}"))
                        .focusable(true)
                        .size(20., 20.)
                        .center()
                        .radius(5.)
                        .cursor(Cursor::Pointer)
                        .hover(theme.fg.alpha(0.10))
                        .on_press(on_remove)
                        .child(icon(&CLOSE, 10.).color(theme.fg.alpha(0.60))),
                ),
        )
}

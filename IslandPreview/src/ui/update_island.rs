//! Top-bar Dynamic Update Island:
//! Directly reuses the playback Dynamic Island's frosted translucent glass material
//! (`transport::glass`), 12-o'clock clockwise perimeter progress ring (`transport::outline_for`),
//! and expressive spring physics so the update pill pops out elastically in place, morphs
//! fluidly into the scrollable changelog card, and displays a live perimeter progress ring
//! even when collapsed to background download.

use super::*;
use crate::updater::{
    CURRENT_VERSION, DownloadState, format_bytes_short, format_release_notes,
};
use rune::canvas;

/// Returns `(optional_click_outside_scrim, persistent_update_island)`.
/// Keeping both as siblings on `root` preserves `key("update-island")` across collapsed <->
/// expanded states so Rune runs a true continuous spring morph on the glass shell.
pub(super) fn view(s: &Player, w: f32, h: f32, theme: Theme) -> Option<(Option<El>, El)> {
    let rel = s.updater.visible_release()?;
    if w < 460. {
        return None;
    }

    let expanded = s.updater.expanded;
    let dl = &s.updater.download;
    let ct = theme.compact_scale();
    let accent = theme.accent;
    let accent_luma = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    let on_accent = if accent_luma > 0.42 {
        ink()
    } else {
        Color::WHITE
    };

    // Exact playback Dynamic Island spring curves (lively bloom on expand, taut settle on collapse).
    let morph_spring = if expanded {
        Spring::new(0.42, 0.22)
    } else {
        Spring::new(0.38, 0.22)
    };

    // Collapsed capsule geometry (centered in the 54pt top bar).
    let (pill_prefix, pill_badge) = match dl {
        DownloadState::Downloading { .. } => {
            if let Some(pct) = dl.percent() {
                ("更新下载中".to_owned(), format!("{pct}%"))
            } else {
                ("正在下载更新".to_owned(), rel.tag.clone())
            }
        }
        DownloadState::Extracting => ("正在解压更新".to_owned(), "100%".to_owned()),
        DownloadState::Restarting => ("即将重启更新".to_owned(), "100%".to_owned()),
        DownloadState::Failed(_) => ("更新下载失败".to_owned(), "重试".to_owned()),
        DownloadState::Idle => (
            if rel.is_patch {
                "发现补丁更新".to_owned()
            } else {
                "发现新版本".to_owned()
            },
            rel.tag.clone(),
        ),
    };
    let pill_label = format!("{pill_prefix} {pill_badge}");
    let pill_text_w =
        rune::text::advance(&pill_label, ct.ty_sub_strong().features("'tnum' 1")).ceil();
    let pill_w = (pill_text_w + 48.).clamp(156., (w - 300.).max(156.));
    let pill_h = 32.0_f32;

    // Expanded changelog card geometry (morphs straight out of the top-bar capsule).
    let card_w = 448.0_f32.min(w - 28.).max(320.);
    let pad_x = 18.0_f32;
    let pad_y = 15.0_f32;
    let inner_w = card_w - pad_x * 2.;
    let notes_pad_l = 12.0_f32;
    let notes_pad_r = 16.0_f32;
    let notes_inner_w = (inner_w - notes_pad_l - notes_pad_r).max(180.);
    let bullet_text_w = (notes_inner_w - 13.).max(150.);

    let notes_lines = format_release_notes(&rel.notes);
    let est_rows: f32 = notes_lines
        .iter()
        .map(|(is_heading, line)| {
            let st = if *is_heading {
                ct.ty_sub_strong()
            } else {
                ct.ty_sub()
            };
            let max_w = if *is_heading {
                notes_inner_w
            } else {
                bullet_text_w
            };
            let adv = rune::text::advance(line, st);
            (adv / max_w).ceil().max(1.)
        })
        .sum();
    let max_notes_h = (h * 0.44).clamp(136., 252.);
    let notes_box_h =
        (est_rows * 20. + notes_lines.len() as f32 * 6. + 24.).clamp(78., max_notes_h);

    let show_title = !rel.title.is_empty() && !rel.title.eq_ignore_ascii_case(&rel.tag);
    let title_h = if show_title { 22. } else { 0. };
    let progress_extra_h = match dl {
        DownloadState::Idle => 0.,
        DownloadState::Failed(_) => 26.,
        _ => 34.,
    };
    let card_h = (pad_y * 2.
        + 28.
        + 10.
        + title_h
        + if show_title { 8. } else { 0. }
        + notes_box_h
        + progress_extra_h
        + 12.
        + 32.)
    .min(h - 24.);
    let effective_notes_h = (card_h
        - (pad_y * 2.
            + 28.
            + 10.
            + title_h
            + if show_title { 8. } else { 0. }
            + progress_extra_h
            + 12.
            + 32.))
        .max(68.);

    let (box_w, box_h, box_y, radius) = if expanded {
        (card_w, card_h, 11.0_f32, 22.0_f32)
    } else {
        (pill_w, pill_h, 11.0_f32, pill_h * 0.5)
    };
    let box_x = ((w - box_w) * 0.5).floor();

    let inner = if !expanded {
        let dot_color = if matches!(dl, DownloadState::Failed(_)) {
            Color::srgb(0xff7b72)
        } else {
            accent
        };
        let dot = el()
            .size(7., 7.)
            .radius(3.5)
            .fill(dot_color)
            .shadow(0., 6., dot_color.alpha(0.72));

        let mut pill_body = row()
            .key("update-island-pill-body")
            .size(pill_w, pill_h)
            .pl(13.)
            .pr(11.)
            .gap(7.)
            .center_y()
            .justify_between()
            .child(
                row()
                    .gap(7.)
                    .center_y()
                    .child(dot)
                    .child(
                        row()
                            .gap(5.)
                            .center_y()
                            .child(
                                styled_text(pill_prefix, ct.ty_sub())
                                    .color(white().alpha(0.88)),
                            )
                            .child(
                                styled_text(
                                    pill_badge,
                                    ct.ty_sub_strong().features("'tnum' 1"),
                                )
                                .color(dot_color),
                            ),
                    ),
            )
            .child(icon(&CHEVRON_DOWN, 11.5).color(white().alpha(0.62)));
        if theme.motion {
            pill_body = pill_body
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.16, Easing::ENTER), Curve::linear(0.04))
                .enter_delay(0.05);
        }

        // Exact playback Dynamic Island perimeter progress ring around the collapsed capsule
        // while downloading / extracting / restarting so progress stays unmistakable at a glance!
        let mut pill_stage = el().w_full().h_full().center().child(pill_body);
        if dl.is_active() {
            let frac = dl.fraction().unwrap_or(0.18).clamp(0.02, 1.0);
            let ring_shape = transport::outline_for(pill_w, pill_h, accent).drawn(frac);
            pill_stage = pill_stage.child(
                canvas(ring_shape)
                    .key("update-island-ring")
                    .absolute(0., 0.)
                    .size(pill_w, pill_h),
            );
        }
        pill_stage
    } else {
        let version_badge_text = if rel.is_patch {
            format!("{} 补丁", rel.tag)
        } else {
            format!("v{CURRENT_VERSION} → {}", rel.tag)
        };
        let version_chip = el()
            .px(7.)
            .h(20.)
            .center()
            .radius(6.)
            .fill(accent.alpha(0.18))
            .child(styled_text(version_badge_text, ct.ty_caption_num()).color(accent));

        let mut header_left = row()
            .gap(8.)
            .center_y()
            .child(
                el().size(8., 8.)
                    .radius(4.)
                    .fill(accent)
                    .shadow(0., 7., accent.alpha(0.75)),
            )
            .child(
                styled_text(
                    if rel.is_patch {
                        "发现补丁更新"
                    } else {
                        "发现新版本"
                    },
                    ct.ty_body(),
                )
                .color(white()),
            )
            .child(version_chip);
        if let Some(date) = &rel.published_at {
            header_left = header_left.child(
                styled_text(date.clone(), ct.ty_caption_num()).color(white().alpha(0.50)),
            );
        }

        let header = row()
            .w(inner_w)
            .h(28.)
            .center_y()
            .justify_between()
            .child(header_left)
            .child(
                button(
                    "update-island-close",
                    "收起更新提示  Esc",
                    icon(&CLOSE, 12.5).color(white().alpha(0.76)),
                    |s, tx| {
                        s.updater.expanded = false;
                        tx.animated();
                    },
                )
                .size(26., 26.)
                .radius(8.)
                .hover(white().alpha(0.12))
                .press(white().alpha(0.18)),
            );

        let mut notes_col = col().w(notes_inner_w).gap(6.).pb(4.);
        for (idx, (is_heading, line)) in notes_lines.into_iter().enumerate() {
            if is_heading {
                let mut h_el = styled_text(line, ct.ty_sub_strong())
                    .key(format!("update-note-h-{idx}"))
                    .color(white().alpha(0.94))
                    .w(notes_inner_w)
                    .wrap();
                if idx > 0 {
                    h_el = h_el.pt(4.);
                }
                notes_col = notes_col.child(h_el);
            } else {
                notes_col = notes_col.child(
                    row()
                        .key(format!("update-note-{idx}"))
                        .w(notes_inner_w)
                        .gap(7.)
                        .child(
                            el().mt(6.)
                                .size(4.5, 4.5)
                                .radius(2.25)
                                .fill(accent.alpha(0.88)),
                        )
                        .child(
                            styled_text(line, ct.ty_sub())
                                .color(white().alpha(0.82))
                                .w(bullet_text_w)
                                .wrap(),
                        ),
                );
            }
        }

        let notes_box = col()
            .key("update-island-notes")
            .size(inner_w, effective_notes_h)
            .pl(notes_pad_l)
            .pr(notes_pad_r)
            .py(10.)
            .radius(12.)
            .continuous_corners()
            .clip_rounded(12.)
            .fill(white().alpha(0.06))
            .border(1., white().alpha(0.10))
            .scroll(ScrollSpec::default())
            .child(notes_col);

        // Live in-app download & install progress bar (zero browser jump).
        let progress_block = match dl {
            DownloadState::Idle => None,
            DownloadState::Failed(err) => Some(
                styled_text(err.clone(), ct.ty_caption())
                    .key("update-island-error")
                    .color(Color::srgb(0xffa698))
                    .w(inner_w)
                    .wrap(),
            ),
            DownloadState::Downloading { downloaded, total } => {
                let frac = dl.fraction().unwrap_or(0.22);
                let left_lbl = match total {
                    Some(t) => format!(
                        "正在下载更新 · {} / {}",
                        format_bytes_short(*downloaded),
                        format_bytes_short(*t)
                    ),
                    None => format!("正在下载更新 · {}", format_bytes_short(*downloaded)),
                };
                let right_lbl = dl
                    .percent()
                    .map_or_else(|| "下载中…".into(), |p| format!("{p}%"));
                let mut bar_fill = el()
                    .key("update-progress-fill")
                    .size((inner_w * frac).max(6.), 5.)
                    .radius(2.5)
                    .fill(accent);
                if theme.motion {
                    bar_fill = bar_fill.frame_motion(Curve::Spring(Spring::new(0.24, 0.04)));
                }
                Some(
                    col()
                        .key("update-island-progress")
                        .w(inner_w)
                        .gap(5.)
                        .child(
                            row()
                                .w(inner_w)
                                .center_y()
                                .justify_between()
                                .child(
                                    styled_text(left_lbl, ct.ty_caption_num())
                                        .color(white().alpha(0.78)),
                                )
                                .child(styled_text(right_lbl, ct.ty_caption_num()).color(accent)),
                        )
                        .child(
                            el().size(inner_w, 5.)
                                .radius(2.5)
                                .clip_rounded(2.5)
                                .fill(white().alpha(0.14))
                                .child(bar_fill),
                        ),
                )
            }
            DownloadState::Extracting | DownloadState::Restarting => {
                let msg = if matches!(dl, DownloadState::Extracting) {
                    "正在解压并校验更新包…"
                } else {
                    "更新已就绪，正在自动重启 Player Land…"
                };
                Some(
                    col()
                        .key("update-island-progress")
                        .w(inner_w)
                        .gap(5.)
                        .child(
                            row()
                                .w(inner_w)
                                .center_y()
                                .justify_between()
                                .child(styled_text(msg, ct.ty_caption()).color(white().alpha(0.86)))
                                .child(styled_text("100%", ct.ty_caption_num()).color(accent)),
                        )
                        .child(el().size(inner_w, 5.).radius(2.5).fill(accent)),
                )
            }
        };

        let active_dl = dl.is_active();
        let primary_label = match dl {
            DownloadState::Downloading { .. } => "正在下载…",
            DownloadState::Extracting => "正在安装…",
            DownloadState::Restarting => "正在重启…",
            DownloadState::Failed(_) => "重试更新",
            DownloadState::Idle => "下载并重启更新",
        };
        let primary_w = (rune::text::advance(primary_label, ct.ty_sub_strong()).ceil() + 28.)
            .clamp(108., 156.);
        let primary_btn = if active_dl {
            el().key("update-island-download")
                .size(primary_w, 32.)
                .center()
                .radius(9.)
                .continuous_corners()
                .fill(accent.alpha(0.28))
                .child(styled_text(primary_label, ct.ty_sub_strong()).color(white().alpha(0.78)))
        } else {
            el().key("update-island-download")
                .role("button")
                .label("直接下载新版本并自动重启更新")
                .focusable(true)
                .focus_ring(1.5, 1., accent)
                .size(primary_w, 32.)
                .center()
                .radius(9.)
                .continuous_corners()
                .fill(accent)
                .cursor(Cursor::Pointer)
                .press_scale(0.97)
                .on_press(|s: &mut Player, tx: &mut Tx| {
                    s.start_update_install(tx);
                })
                .child(styled_text(primary_label, ct.ty_sub_strong()).color(on_accent))
        };

        let left_btn = if active_dl {
            button(
                "update-island-hide-bg",
                "收起至顶部岛后台下载",
                styled_text("后台下载", ct.ty_sub()).color(white().alpha(0.78)),
                |s, tx| {
                    s.updater.expanded = false;
                    tx.animated();
                },
            )
            .size(72., 30.)
            .radius(8.)
            .hover(white().alpha(0.10))
            .press(white().alpha(0.16))
        } else {
            button(
                "update-island-dismiss",
                "本次会话不再提示此版本",
                styled_text("稍后提醒", ct.ty_sub()).color(white().alpha(0.68)),
                |s, tx| {
                    s.updater.dismiss();
                    tx.animated();
                },
            )
            .size(72., 30.)
            .radius(8.)
            .hover(white().alpha(0.10))
            .press(white().alpha(0.16))
        };

        let footer = row()
            .w(inner_w)
            .h(32.)
            .center_y()
            .justify_between()
            .child(left_btn)
            .child(primary_btn);

        let mut card_body = col()
            .key("update-island-card-body")
            .size(card_w, card_h)
            .px(pad_x)
            .py(pad_y)
            .gap(10.)
            .child(header);
        if show_title {
            card_body = card_body.child(
                styled_text(rel.title.clone(), ct.ty_sub_strong())
                    .color(white().alpha(0.92))
                    .max_w(inner_w)
                    .truncate_fade(),
            );
        }
        card_body = card_body.child(notes_box);
        if let Some(pb) = progress_block {
            card_body = card_body.child(pb);
        }
        card_body = card_body.child(footer);
        if theme.motion {
            card_body = card_body
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.18, Easing::ENTER), Curve::linear(0.04))
                .enter_delay(0.06);
        }
        card_body
    };

    // Directly reuse `transport::glass(theme)` so the Update Island shares the exact
    // frosted translucent grey-black glass material of our signature Playback Dynamic Island!
    let mut island = transport::glass(theme)
        .key("update-island")
        .role(if expanded { "dialog" } else { "button" })
        .label(if expanded {
            format!("更新内容 {}", rel.tag)
        } else {
            format!("发现新版本 {}，点击查看更新内容", rel.tag)
        })
        .focusable(!expanded)
        .focus_ring(1.5, 1., accent)
        .absolute(box_x, box_y)
        .size(box_w, box_h)
        .radius(radius)
        .continuous_corners()
        .clip_rounded(radius)
        .shadow(
            if expanded { 14. } else { 8. },
            if expanded { 36. } else { 22. },
            Color::BLACK.alpha(if expanded { 0.38 } else { 0.28 }),
        )
        .child(inner);

    if !expanded {
        island = island
            .cursor(Cursor::Pointer)
            .hover(white().alpha(0.06))
            .press(white().alpha(0.11))
            .press_scale(0.95)
            .press_motion(
                Curve::tween(0.075, Easing::EASE_OUT),
                Curve::Spring(Spring::new(0.32, 0.18)),
            )
            .on_press(|s: &mut Player, tx: &mut Tx| {
                s.updater.expanded = true;
                s.settings_dropdown = None;
                s.hover.clear();
                tx.animated();
            });
    } else {
        island = island.on_press(|_: &mut Player| {});
    }

    if theme.motion {
        island = island
            .frame_motion(Curve::Spring(morph_spring))
            // Expressive Dynamic Island pop-out right in place (scales cleanly from a tight core
            // with elastic overshoot, never sliding vertically from top or bottom).
            .transition(Transition::scale(0.35).combined(Transition::opacity()))
            .transition_motion(
                Curve::Spring(Spring::new(0.42, 0.30)),
                Curve::tween(0.14, Easing::EXIT),
            );
    }

    let scrim = expanded.then(|| {
        let mut sc = el()
            .key("update-island-scrim")
            .absolute(0., 0.)
            .size(w, h)
            .fill(Color::BLACK.alpha(if theme.light { 0.12 } else { 0.22 }))
            .on_press(|s: &mut Player, tx: &mut Tx| {
                s.updater.expanded = false;
                tx.animated();
            });
        if theme.motion {
            sc = sc
                .transition(Transition::opacity())
                .transition_motion(
                    Curve::tween(0.18, Easing::EASE_OUT),
                    Curve::tween(0.14, Easing::EASE_IN_OUT),
                );
        }
        sc
    });

    Some((scrim, island))
}

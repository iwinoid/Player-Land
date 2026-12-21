//! Interactive 10-band ISO graphic equalizer with configurable scope (Global / Playlist / File),
//! full preset pool management (built-in + custom + imported), multi-format import (local file,
//! GitHub/URL, raw AI text), JSON export, and smooth Catmull-Rom frequency response curve.
use super::*;
use crate::EqPanelMode;
use crate::eq_store::EqTarget;
use crate::settings::{EqScope, EqScopeMode, Settings};
use rune::{Drag, LineCap, Phase, Shape, ShapeGradient, canvas, text_input};

const FREQ_LABELS: [&str; ktp_core::EQ_BANDS] = [
    "31", "62", "125", "250", "500", "1K", "2K", "4K", "8K", "16K",
];

fn freq_detail(idx: usize) -> &'static str {
    match idx {
        0 => "31 Hz",
        1 => "62 Hz",
        2 => "125 Hz",
        3 => "250 Hz",
        4 => "500 Hz",
        5 => "1 kHz",
        6 => "2 kHz",
        7 => "4 kHz",
        8 => "8 kHz",
        _ => "16 kHz",
    }
}

fn format_db(half_db: i8) -> String {
    let db = f32::from(half_db) * 0.5;
    if half_db > 0 {
        format!("+{db:.1} dB")
    } else if half_db == 0 {
        "0.0 dB".into()
    } else {
        format!("{db:.1} dB")
    }
}

fn catmull_rom(pts: &[[f32; 2]], steps_per_seg: usize) -> Vec<[f32; 2]> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity((pts.len() - 1) * steps_per_seg + 1);
    for i in 0..pts.len() - 1 {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < pts.len() {
            pts[i + 2]
        } else {
            pts[pts.len() - 1]
        };
        for s in 0..steps_per_seg {
            let t = s as f32 / steps_per_seg as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2. * p1[0])
                    + (-p0[0] + p2[0]) * t
                    + (2. * p0[0] - 5. * p1[0] + 4. * p2[0] - p3[0]) * t2
                    + (-p0[0] + 3. * p1[0] - 3. * p2[0] + p3[0]) * t3);
            let y = 0.5
                * ((2. * p1[1])
                    + (-p0[1] + p2[1]) * t
                    + (2. * p0[1] - 5. * p1[1] + 4. * p2[1] - p3[1]) * t2
                    + (-p0[1] + 3. * p1[1] - 3. * p2[1] + p3[1]) * t3);
            out.push([x, y]);
        }
    }
    out.push(*pts.last().unwrap());
    out
}

fn eq_switch(
    key: &'static str,
    label: &str,
    on: bool,
    accent: Color,
    fg: Color,
    dark_surface: bool,
    theme: Theme,
    on_toggle: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let track_w = 40.0_f32;
    let track_h = 22.0_f32;
    let thumb = 16.0_f32;
    let thumb_x = if on { track_w - thumb - 3. } else { 3. };
    let mut knob = el()
        .key(format!("{key}-knob"))
        .absolute(thumb_x, 3.)
        .size(thumb, thumb)
        .radius(thumb * 0.5)
        .fill(
            if on && (0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b) > 0.48 {
                ink()
            } else {
                Color::WHITE
            },
        )
        .shadow(1., 3., Color::BLACK.alpha(0.24));
    if theme.motion {
        knob = knob.frame_motion(Curve::Spring(Spring::new(0.26, 0.04)));
    }
    el().key(key)
        .role("switch")
        .label(label)
        .help(label)
        .focusable(true)
        .focus_ring(1.5, 2., accent)
        .size(track_w, track_h)
        .radius(track_h * 0.5)
        .fill(if on {
            accent
        } else {
            fg.alpha(if dark_surface { 0.16 } else { 0.14 })
        })
        .cursor(Cursor::Pointer)
        .press_scale(0.95)
        .on_press(on_toggle)
        .child(knob)
}

fn mini_tool_btn(
    key: &'static str,
    label: &str,
    active: bool,
    accent: Color,
    fg: Color,
    dark_surface: bool,
    style: TextStyle,
    on_press: impl Fn(&mut Player, &mut Tx) + 'static,
) -> El {
    let w = (rune::text::advance(label, style).ceil() + 18.).max(52.);
    let fill = if active {
        accent.alpha(if dark_surface { 0.18 } else { 0.12 })
    } else {
        fg.alpha(if dark_surface { 0.06 } else { 0.048 })
    };
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .size(w, 24.)
        .center()
        .radius(7.)
        .continuous_corners()
        .fill(fill)
        .border(
            1.,
            if active {
                accent.alpha(0.42)
            } else {
                fg.alpha(if dark_surface { 0.08 } else { 0.07 })
            },
        )
        .cursor(Cursor::Pointer)
        .hover(if active {
            fill
        } else {
            fg.alpha(if dark_surface { 0.11 } else { 0.085 })
        })
        .press_scale(0.96)
        .on_press(on_press)
        .child(styled_text(label, style).color(if active { accent } else { fg.alpha(0.76) }))
}

fn preset_pool_grid(
    s: &Player,
    target: &EqTarget,
    width: f32,
    dark_surface: bool,
    t: Theme,
    accent: Color,
    fg: Color,
    max_visible_rows: usize,
) -> El {
    let eq = s.eq_for_target(target);
    let managing = s.eq_panel_mode == EqPanelMode::Manage;
    let ls = t.layout_scale();
    let cols = if width >= 400. { 5 } else { 4 };
    let chip_gap = 6.0_f32;
    let chip_h = (28. * ls.clamp(0.94, 1.12)).round();

    let matched_id = s.eq_store.matching_preset(eq.bands).map(|p| p.id.as_str());
    let mut rows_col = col().w(width).gap(chip_gap);
    let mut row_count = 0usize;

    for chunk in s.eq_store.presets.chunks(cols) {
        row_count += 1;
        // Fill the final row of presets without stretching a lone custom item.
        let cells = if chunk.len() == 1 { cols } else { chunk.len() };
        let chip_w = (width + chip_gap) / cells as f32 - chip_gap;
        let mut r = row().w(width).gap(chip_gap).center_y();
        for entry in chunk {
            let active = matched_id == Some(entry.id.as_str()) && (eq.enabled || eq.is_flat());
            let entry_id = entry.id.clone();
            let del_id = entry.id.clone();
            let target_click = target.clone();
            let fill = if active {
                accent.alpha(if dark_surface { 0.20 } else { 0.13 })
            } else {
                fg.alpha(if dark_surface { 0.055 } else { 0.045 })
            };
            let border = if managing {
                Color::srgb(0xea4335).alpha(if dark_surface { 0.34 } else { 0.28 })
            } else if active {
                accent.alpha(if dark_surface { 0.52 } else { 0.42 })
            } else {
                fg.alpha(if dark_surface { 0.07 } else { 0.06 })
            };
            let txt_color = if active { accent } else { fg.alpha(0.78) };

            if managing {
                let text_w = (chip_w - 28.).max(26.);
                r = r.child(
                    row()
                        .key(format!("eq-preset-{}", entry.id))
                        .size(chip_w, chip_h)
                        .pl(8.)
                        .pr(4.)
                        .center_y()
                        .justify_between()
                        .radius(8.)
                        .continuous_corners()
                        .fill(fill)
                        .border(1., border)
                        .child(
                            styled_text(entry.name.clone(), t.ty_caption())
                                .color(txt_color)
                                .max_w(text_w)
                                .truncate_fade(),
                        )
                        .child(
                            el().key(format!("eq-del-{}", entry.id))
                                .role("button")
                                .label(format!("删除预设 {}", entry.name))
                                .focusable(true)
                                .size(18., 18.)
                                .center()
                                .radius(5.)
                                .cursor(Cursor::Pointer)
                                .hover(Color::srgb(0xea4335).alpha(0.20))
                                .on_press(move |s: &mut Player, tx: &mut Tx| {
                                    s.delete_eq_preset(&del_id, tx);
                                })
                                .child(
                                    icon(&CLOSE, 9.5)
                                        .color(Color::srgb(if dark_surface { 0xff8a80 } else { 0xc62828 })),
                                ),
                        ),
                );
            } else {
                let tooltip = match entry.source.badge() {
                    Some(tag) => format!("{} · {tag}", entry.name),
                    None => entry.name.clone(),
                };
                r = r.child(
                    el().key(format!("eq-preset-{}", entry.id))
                        .role("button")
                        .label(entry.name.clone())
                        .help(tooltip)
                        .focusable(true)
                        .focus_ring(1.5, 1., accent)
                        .size(chip_w, chip_h)
                        .px(6.)
                        .center()
                        .radius(8.)
                        .continuous_corners()
                        .fill(fill)
                        .border(1., border)
                        .cursor(Cursor::Pointer)
                        .hover(if active {
                            fill
                        } else {
                            fg.alpha(if dark_surface { 0.10 } else { 0.08 })
                        })
                        .press_scale(0.96)
                        .on_press(move |s: &mut Player, tx: &mut Tx| {
                            s.set_eq_preset_entry(&target_click, &entry_id, tx);
                        })
                        .child(
                            styled_text(
                                entry.name.clone(),
                                if active {
                                    t.ty_sub_strong()
                                } else {
                                    t.ty_caption()
                                },
                            )
                            .color(txt_color)
                            .max_w((chip_w - 12.).max(32.))
                            .truncate_fade(),
                        ),
                );
            }
        }
        rows_col = rows_col.child(r);
    }

    if row_count > max_visible_rows {
        let max_h = max_visible_rows as f32 * chip_h
            + max_visible_rows.saturating_sub(1) as f32 * chip_gap
            + 2.;
        col()
            .key("eq-presets")
            .size(width, max_h)
            .scroll(ScrollSpec::default())
            .child(rows_col)
    } else {
        rows_col.key("eq-presets")
    }
}

fn preset_tools_and_drawer(
    s: &Player,
    target: &EqTarget,
    width: f32,
    dark_surface: bool,
    t: Theme,
    accent: Color,
    fg: Color,
    show_export_all: bool,
) -> El {
    let eq = s.eq_for_target(target);
    let unsaved = s.eq_store.matching_preset(eq.bands).is_none();
    let mode = s.eq_panel_mode;
    let style = t.ty_caption();
    let accent_luma = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    let on_accent = if accent_luma > 0.42 {
        ink()
    } else {
        Color::WHITE
    };

    let target_export = target.clone();
    let target_export_all = target.clone();

    let mut bar = row()
        .key("eq-preset-actions")
        .w(width)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(6.)
                .center_y()
                .child(mini_tool_btn(
                    "eq-action-save",
                    if unsaved { "保存当前曲线" } else { "另存为预设" },
                    mode == EqPanelMode::Save || unsaved,
                    accent,
                    fg,
                    dark_surface,
                    style,
                    |s, tx| s.set_eq_panel_mode(EqPanelMode::Save, tx),
                ))
                .child(mini_tool_btn(
                    "eq-action-import",
                    "导入预设",
                    mode == EqPanelMode::Import,
                    accent,
                    fg,
                    dark_surface,
                    style,
                    |s, tx| s.set_eq_panel_mode(EqPanelMode::Import, tx),
                ))
                .child(mini_tool_btn(
                    "eq-action-export",
                    "导出",
                    false,
                    accent,
                    fg,
                    dark_surface,
                    style,
                    move |s, tx| s.export_eq_preset(&target_export, false, tx),
                )),
        );

    let mut right_tools = row().gap(6.).center_y();
    if show_export_all {
        right_tools = right_tools.child(mini_tool_btn(
            "eq-action-export-all",
            "导出预设池",
            false,
            accent,
            fg,
            dark_surface,
            style,
            move |s, tx| s.export_eq_preset(&target_export_all, true, tx),
        ));
    }
    if s.eq_store.has_missing_or_modified_builtins() {
        right_tools = right_tools.child(mini_tool_btn(
            "eq-action-restore",
            "恢复系统预设",
            false,
            accent,
            fg,
            dark_surface,
            style,
            Player::restore_builtin_eq_presets,
        ));
    }
    right_tools = right_tools.child(mini_tool_btn(
        "eq-action-manage",
        if mode == EqPanelMode::Manage { "完成" } else { "管理" },
        mode == EqPanelMode::Manage,
        accent,
        fg,
        dark_surface,
        style,
        |s, tx| s.set_eq_panel_mode(EqPanelMode::Manage, tx),
    ));
    bar = bar.child(right_tools);

    let mut out = col().w(width).gap(8.).child(bar);
    let field_bg = fg.alpha(if dark_surface { 0.075 } else { 0.05 });

    match mode {
        EqPanelMode::Save => {
            let save_w = 56.0_f32;
            let input_w = (width - save_w - 8.).max(140.);
            let target_submit = target.clone();
            let target_btn = target.clone();
            out = out.child(
                row()
                    .key("eq-save-drawer")
                    .w(width)
                    .gap(8.)
                    .center_y()
                    .child(
                        row()
                            .size(input_w, 32.)
                            .px(10.)
                            .center_y()
                            .radius(8.)
                            .continuous_corners()
                            .fill(field_bg)
                            .focus_ring_for("eq-save-input", 1.5, 0., accent)
                            .focus_ring_always()
                            .child(
                                text_input(&s.eq_save_input, t.ty_sub())
                                    .key("eq-save-input")
                                    .label("预设名称")
                                    .single_line()
                                    .size((input_w - 20.).max(80.), 24.)
                                    .align_y(Align::Center)
                                    .color(fg)
                                    .placeholder("输入预设名称（同名将覆盖更新）", fg.alpha(0.45))
                                    .caret(accent, accent.alpha(0.24))
                                    .on_edit(|s: &mut Player| &mut s.eq_save_input)
                                    .on_input_change(|s: &mut Player, _| {
                                        s.eq_panel_error = None;
                                    })
                                    .on_submit(move |s: &mut Player, tx: &mut Tx| {
                                        s.save_current_eq_preset(&target_submit, tx);
                                    })
                                    .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
                                        if matches!(e.key, rune::Key::Escape) {
                                            s.eq_panel_mode = EqPanelMode::None;
                                            s.eq_panel_error = None;
                                            tx.animated();
                                            return true;
                                        }
                                        false
                                    }),
                            ),
                    )
                    .child(
                        el().key("eq-save-confirm")
                            .role("button")
                            .label("保存预设")
                            .focusable(true)
                            .size(save_w, 32.)
                            .center()
                            .radius(8.)
                            .continuous_corners()
                            .fill(accent)
                            .cursor(Cursor::Pointer)
                            .press_scale(0.96)
                            .on_press(move |s: &mut Player, tx: &mut Tx| {
                                s.save_current_eq_preset(&target_btn, tx);
                            })
                            .child(styled_text("保存", t.ty_sub_strong()).color(on_accent)),
                    ),
            );
        }
        EqPanelMode::Import => {
            let go_w = if s.eq_store.importing { 66. } else { 56. };
            let input_w = (width - go_w - 8.).max(140.);
            let target_submit = target.clone();
            let target_go = target.clone();
            let target_file = target.clone();
            let import_row = row()
                .w(width)
                .gap(8.)
                .center_y()
                .child(
                    row()
                        .size(input_w, 32.)
                        .px(10.)
                        .center_y()
                        .radius(8.)
                        .continuous_corners()
                        .fill(field_bg)
                        .focus_ring_for("eq-import-input", 1.5, 0., accent)
                        .focus_ring_always()
                        .child(
                            text_input(&s.eq_import_input, t.ty_sub())
                                .key("eq-import-input")
                                .label("粘贴 GitHub 链接或预设文本")
                                .single_line()
                                .size((input_w - 20.).max(80.), 24.)
                                .align_y(Align::Center)
                                .color(fg)
                                .placeholder("粘贴 GitHub 链接、JSON、AutoEQ 或 AI 生成的频段文本", fg.alpha(0.45))
                                .caret(accent, accent.alpha(0.24))
                                .on_edit(|s: &mut Player| &mut s.eq_import_input)
                                .on_input_change(|s: &mut Player, _| {
                                    s.eq_panel_error = None;
                                })
                                .on_submit(move |s: &mut Player, tx: &mut Tx| {
                                    s.import_eq_from_input(target_submit.clone(), tx);
                                })
                                .on_input_key(|s: &mut Player, e: &rune::KeyEvent, tx: &mut Tx| {
                                    if matches!(e.key, rune::Key::Escape) {
                                        s.eq_panel_mode = EqPanelMode::None;
                                        s.eq_panel_error = None;
                                        tx.animated();
                                        return true;
                                    }
                                    false
                                }),
                        ),
                )
                .child(
                    el().key("eq-import-confirm")
                        .role("button")
                        .label("开始导入")
                        .focusable(true)
                        .size(go_w, 32.)
                        .center()
                        .radius(8.)
                        .continuous_corners()
                        .fill(accent)
                        .cursor(Cursor::Pointer)
                        .press_scale(0.96)
                        .on_press(move |s: &mut Player, tx: &mut Tx| {
                            if !s.eq_store.importing {
                                s.import_eq_from_input(target_go.clone(), tx);
                            }
                        })
                        .child(
                            styled_text(
                                if s.eq_store.importing { "导入中…" } else { "导入" },
                                t.ty_sub_strong(),
                            )
                            .color(on_accent),
                        ),
                );
            let file_row = row()
                .w(width)
                .center_y()
                .justify_between()
                .child(mini_tool_btn(
                    "eq-import-file",
                    "从本地文件导入…",
                    false,
                    accent,
                    fg,
                    dark_surface,
                    style,
                    move |s, tx| s.import_eq_from_file(target_file.clone(), tx),
                ))
                .child(
                    styled_text("支持 GitHub 链接 · JSON · AutoEQ · AI 文本", style)
                        .color(fg.alpha(0.46)),
                );
            out = out.child(
                col()
                    .key("eq-import-drawer")
                    .w(width)
                    .gap(6.)
                    .child(import_row)
                    .child(file_row),
            );
        }
        _ => {}
    }

    if let Some(err) = &s.eq_panel_error {
        out = out.child(
            styled_text(err.clone(), style)
                .color(Color::srgb(if dark_surface { 0xffa698 } else { 0xb43222 }))
                .max_w(width)
                .truncate_fade(),
        );
    }

    out
}

/// Core 10-band Equalizer editor (dynamic preset pool + save/import/export/manage +
/// interactive frequency response graph + status line).
#[allow(clippy::too_many_arguments)]
pub(super) fn editor(
    s: &Player,
    target: EqTarget,
    width: f32,
    dark_surface: bool,
    compact_text: bool,
    max_preset_rows: usize,
    show_export_all: bool,
    theme: Theme,
) -> El {
    let t = if compact_text {
        theme.compact_scale()
    } else {
        theme
    };
    let accent = if dark_surface {
        theme.accent
    } else {
        theme.highlight()
    };
    let fg = if dark_surface { white() } else { theme.fg };
    let eq = s.eq_for_target(&target);

    let presets_grid =
        preset_pool_grid(s, &target, width, dark_surface, t, accent, fg, max_preset_rows);
    let tools_bar = preset_tools_and_drawer(
        s,
        &target,
        width,
        dark_surface,
        t,
        accent,
        fg,
        show_export_all,
    );

    // Interactive 10-band Frequency Response Curve + Vertical Sliders.
    let scale_w = 28.0_f32;
    let plot_w = (width - scale_w - 6.).max(180.);
    let plot_h = if compact_text { 122.0_f32 } else { 136.0_f32 };
    let pad_y = 12.0_f32;
    let usable_h = plot_h - pad_y * 2.;
    let mid_y = pad_y + usable_h * 0.5;
    let col_w = plot_w / ktp_core::EQ_BANDS as f32;

    let y_for = |half_db: i8| -> f32 {
        let norm = (f32::from(half_db) / 24.0).clamp(-1.0, 1.0);
        mid_y - norm * (usable_h * 0.5)
    };
    let half_db_for = move |y: f32| -> i8 {
        let norm = ((mid_y - y) / (usable_h * 0.5)).clamp(-1.0, 1.0);
        (norm * 24.0).round() as i8
    };

    let control_pts: Vec<[f32; 2]> = eq
        .bands
        .iter()
        .enumerate()
        .map(|(i, &b)| [(i as f32 + 0.5) * col_w, y_for(b)])
        .collect();
    let curve_pts = catmull_rom(&control_pts, 8);
    let curve_color = if eq.enabled {
        accent
    } else {
        fg.alpha(0.32)
    };

    let mut graph = Shape::new().view_box(plot_w, plot_h);

    for (idx, frac) in [0.0_f32, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
        let gy = pad_y + usable_h * frac;
        let alpha = if idx == 2 {
            if dark_surface { 0.16 } else { 0.15 }
        } else if dark_surface {
            0.06
        } else {
            0.055
        };
        graph = graph.segment([4., gy], [plot_w - 4., gy], 1., LineCap::Butt, fg.alpha(alpha));
    }

    if curve_pts.len() >= 2 {
        let mut poly = Vec::with_capacity(curve_pts.len() + 2);
        poly.push([curve_pts[0][0], plot_h - pad_y * 0.4]);
        poly.extend_from_slice(&curve_pts);
        poly.push([curve_pts[curve_pts.len() - 1][0], plot_h - pad_y * 0.4]);
        let top_a = if eq.enabled {
            if dark_surface { 0.22 } else { 0.16 }
        } else {
            0.045
        };
        graph = graph.fill_gradient(
            poly,
            ShapeGradient::vertical(curve_color.alpha(top_a), curve_color.alpha(0.0)),
        );
    }

    for (i, &[bx, by]) in control_pts.iter().enumerate() {
        let active_band = s.eq_active_band == Some(i);
        graph = graph.rounded_rect(
            [bx - 1., pad_y, 2., usable_h],
            1.,
            fg.alpha(0.08),
        );
        let seg_top = by.min(mid_y);
        let seg_h = (by - mid_y).abs();
        if seg_h > 0.5 {
            graph = graph.rounded_rect(
                [bx - 1.5, seg_top, 3., seg_h],
                1.5,
                curve_color.alpha(if active_band { 0.78 } else { 0.42 }),
            );
        }
    }

    graph = graph.stroke_with(curve_pts, false, 2.2, LineCap::Round, curve_color);

    let mut plot_stage = el()
        .key("eq-plot")
        .size(plot_w, plot_h)
        .radius(11.)
        .continuous_corners()
        .fill(fg.alpha(if dark_surface { 0.035 } else { 0.03 }))
        .border(1., fg.alpha(if dark_surface { 0.08 } else { 0.075 }))
        .child(canvas(graph).absolute(0., 0.).size(plot_w, plot_h));

    for (idx, &[bx, by]) in control_pts.iter().enumerate() {
        let gain_half = eq.bands[idx];
        let dragging = s.eq_active_band == Some(idx);
        let thumb_d = if dragging { 13.0_f32 } else { 10.5_f32 };
        let mut handle = el()
            .absolute(col_w * 0.5 - thumb_d * 0.5, by - thumb_d * 0.5)
            .size(thumb_d, thumb_d)
            .radius(thumb_d * 0.5)
            .fill(if eq.enabled {
                if dark_surface { Color::WHITE } else { accent }
            } else {
                fg.alpha(0.50)
            })
            .border(
                if dragging { 2.5 } else { 2.0 },
                if eq.enabled {
                    if dark_surface { accent } else { Color::WHITE }
                } else {
                    fg.alpha(0.28)
                },
            )
            .shadow(1.5, 5., Color::BLACK.alpha(0.28));
        if theme.motion && !dragging {
            handle = handle.frame_motion(Curve::Spring(Spring::new(0.24, 0.04)));
        }

        let target_drag = target.clone();
        let mut col_hit = el()
            .key(format!("eq-band-{idx}"))
            .role("slider")
            .label(format!("{} {}", freq_detail(idx), format_db(gain_half)))
            .help(format!("{} · {}（双击归零）", freq_detail(idx), format_db(gain_half)))
            .absolute(bx - col_w * 0.5, 0.)
            .size(col_w, plot_h)
            .cursor(Cursor::Pointer)
            .on_drag(move |s: &mut Player, d: &mut Drag, tx| match d.phase {
                Phase::Down => {
                    if d.clicks >= 2 {
                        s.set_eq_band(&target_drag, idx, 0, true, tx);
                        s.eq_active_band = None;
                    } else {
                        s.eq_active_band = Some(idx);
                        s.set_eq_band(&target_drag, idx, half_db_for(d.y), false, tx);
                    }
                }
                Phase::Move => {
                    s.eq_active_band = Some(idx);
                    s.set_eq_band(&target_drag, idx, half_db_for(d.y), false, tx);
                }
                Phase::Up => {
                    s.eq_active_band = None;
                    s.commit_eq(&target_drag, tx);
                }
            });
        if dragging {
            col_hit = col_hit.child(
                el().absolute(col_w * 0.5 - 12., by - 12.)
                    .size(24., 24.)
                    .radius(12.)
                    .fill(accent.alpha(0.18)),
            );
        }
        plot_stage = plot_stage.child(col_hit.child(handle));
    }

    let db_scale = el()
        .size(scale_w, plot_h)
        .child(
            styled_text("+12", t.ty_caption_num())
                .color(fg.alpha(0.46))
                .absolute(0., pad_y - 7.),
        )
        .child(
            styled_text("  0", t.ty_caption_num())
                .color(fg.alpha(0.62))
                .absolute(0., mid_y - 7.),
        )
        .child(
            styled_text("-12", t.ty_caption_num())
                .color(fg.alpha(0.46))
                .absolute(0., plot_h - pad_y - 8.),
        );

    let mut freq_row = row().w(plot_w).pl(scale_w + 6.).center_y();
    for (idx, lbl) in FREQ_LABELS.iter().enumerate() {
        let active_band = s.eq_active_band == Some(idx);
        freq_row = freq_row.child(
            el().size(col_w, 16.).center().child(
                styled_text(*lbl, t.ty_caption_num()).color(if active_band {
                    accent
                } else {
                    fg.alpha(0.54)
                }),
            ),
        );
    }

    let active_preset_name = s
        .eq_store
        .matching_preset(eq.bands)
        .map(|p| p.name.as_str())
        .unwrap_or("自定义（未保存）");
    let status_left = if let Some(idx) = s.eq_active_band {
        format!("{} · {}", freq_detail(idx), format_db(eq.bands[idx]))
    } else {
        format!("当前作用域：{} · 双击频段归零", s.settings.eq_scope_mode.label())
    };
    let preamp = eq.preamp_db();
    let status_right = if eq.enabled && preamp <= -0.1 {
        format!("防破音前级 {preamp:.1} dB")
    } else if eq.enabled {
        active_preset_name.to_owned()
    } else {
        "已直通原声".into()
    };
    let status_row = row()
        .w(width)
        .center_y()
        .justify_between()
        .child(
            styled_text(status_left, t.ty_caption()).color(if s.eq_active_band.is_some() {
                accent
            } else {
                fg.alpha(0.48)
            }),
        )
        .child(styled_text(status_right, t.ty_caption_num()).color(fg.alpha(0.54)));

    col()
        .w(width)
        .gap(9.)
        .child(presets_grid)
        .child(tools_bar)
        .child(
            col()
                .w(width)
                .gap(4.)
                .child(row().w(width).gap(6.).child(db_scale).child(plot_stage))
                .child(freq_row),
        )
        .child(status_row)
}

/// Floating Equalizer panel anchored cleanly above the expanded playback dock.
pub(super) fn flyout(s: &Player, theme: Theme, dock_w: f32, dock_x: f32, dock_y: f32) -> El {
    let target = s.active_eq_target();
    let eq = s.eq_for_target(&target);
    let ct = theme.compact_scale();
    let panel_w = 456.0_f32.min(dock_w).max(344.);
    let pad_x = 18.0_f32;
    let pad_y = 14.0_f32;
    let inner_w = panel_w - pad_x * 2.;
    let accent = theme.accent;
    let fg = white();

    let badge_txt = target.badge_text();
    let scope_badge = el()
        .px(7.)
        .py(2.)
        .radius(6.)
        .fill(accent.alpha(0.14))
        .child(
            styled_text(badge_txt, ct.ty_caption())
                .color(accent)
                .max_w(136.)
                .truncate_fade(),
        );

    let target_reset = target.clone();
    let target_toggle = target.clone();
    let mut right_actions = row().gap(8.).center_y();
    if !eq.is_flat() {
        right_actions = right_actions.child(
            button(
                "eq-reset",
                "重置各频段为 0 dB",
                styled_text("重置", ct.ty_sub()).color(fg.alpha(0.76)),
                move |s, tx| s.reset_eq(&target_reset, tx),
            )
            .size(46., 26.)
            .radius(7.)
            .hover(fg.alpha(0.10))
            .press(fg.alpha(0.16)),
        );
    }
    right_actions = right_actions.child(eq_switch(
        "eq-toggle",
        if eq.enabled { "关闭均衡器" } else { "开启均衡器" },
        eq.enabled,
        accent,
        fg,
        true,
        theme,
        move |s, tx| s.toggle_eq(&target_toggle, tx),
    ));

    let header = row()
        .w(inner_w)
        .h(28.)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(8.)
                .center_y()
                .child(icon(&EQUALIZER, 17.).color(if eq.enabled { accent } else { fg.alpha(0.72) }))
                .child(styled_text(target.panel_title(), ct.ty_body()).color(fg))
                .child(scope_badge),
        )
        .child(right_actions);

    let extra_h = match s.eq_panel_mode {
        EqPanelMode::Save => 40.,
        EqPanelMode::Import => 72.,
        _ => 0.,
    } + if s.eq_panel_error.is_some() { 22. } else { 0. };
    let preset_rows = s.eq_store.presets.len().div_ceil(4).clamp(1, 2) as f32;
    let preset_h = preset_rows * 28. + (preset_rows - 1.).max(0.) * 6.;
    let ideal_h = pad_y * 2. + 28. + 10. + preset_h + 9. + 26. + extra_h + 9. + 142. + 9. + 18.;
    let top_guard = 56.0_f32;
    let max_h = (dock_y - top_guard - 10.).max(220.);
    let panel_h = ideal_h.min(max_h);
    let panel_x = (dock_x + dock_w - panel_w).max(dock_x);
    let panel_y = (dock_y - panel_h - 10.).max(top_guard);

    let panel = transport::glass_surface(col(), theme)
        .key("equalizer-flyout")
        .role("dialog")
        .label(target.panel_title())
        .size(panel_w, panel_h)
        .absolute(panel_x, panel_y)
        .px(pad_x)
        .py(pad_y)
        .gap(10.)
        .radius(18.)
        .continuous_corners()
        .shadow(12., 32., Color::BLACK.alpha(0.42))
        .on_press(|_: &mut Player| {})
        .child(header)
        .child(
            col()
                .w(inner_w)
                .h((panel_h - pad_y * 2. - 38.).max(120.))
                .scroll(ScrollSpec::default())
                .child(editor(s, target, inner_w, true, true, 2, false, theme)),
        );

    zoom_popup(panel, 1.045, theme)
}

/// Settings page Equalizer card: Scope Mode selector (Global / Playlist / File) +
/// Global Audio/Video selector + full Managed Preset Pool & 10-band curve.
pub(super) fn settings_card(s: &Player, width: f32, theme: Theme, divider: bool) -> El {
    let scope = s.eq_settings_scope;
    let target = EqTarget::Global(scope);
    let eq = s.eq_for_target(&target);
    let accent = theme.highlight();
    let fg = theme.fg;
    let inner_w = width - 32.;
    let ls = theme.layout_scale();

    // 1. Scope Mode dropdown: 全局 / 按播放列表 / 按单个文件
    let pad = 3.0_f32;
    let p = s.settings;
    let override_count = s.eq_store.playlist_eq.len() + s.eq_store.file_eq.len();
    let scope_desc = if override_count > 0 {
        format!(
            "{}（已独立保存 {} 个列表、{} 个文件）",
            s.settings.eq_scope_mode.description(),
            s.eq_store.playlist_eq.len(),
            s.eq_store.file_eq.len()
        )
    } else {
        s.settings.eq_scope_mode.description().to_owned()
    };

    let scope_row = col()
        .key("settings-eq-scope-mode")
        .w(inner_w)
        .pb(12.)
        .border_sides([0., 0., 1., 0.], fg.alpha(0.07))
        .child(super::appearance::dropdown_block(
            s,
            theme,
            inner_w,
            "eq-scope-mode",
            "均衡器作用域",
            &scope_desc,
            [
                (
                    EqScopeMode::Global.label(),
                    Settings { eq_scope_mode: EqScopeMode::Global, ..p },
                ),
                (
                    EqScopeMode::Playlist.label(),
                    Settings { eq_scope_mode: EqScopeMode::Playlist, ..p },
                ),
                (
                    EqScopeMode::File.label(),
                    Settings { eq_scope_mode: EqScopeMode::File, ..p },
                ),
            ],
            148.,
        ));

    // 2. Global Audio / Video segmented toggle + Reset + Switch.
    let seg_w = 132.0_f32;
    let seg_h = (30. * ls.clamp(0.95, 1.10)).round();
    let g_cell_w = ((seg_w - pad * 2. - 3.) * 0.5).floor();
    let active_x = pad + if scope == EqScope::Audio { 0. } else { g_cell_w + 3. };
    let mut ind = el()
        .key("settings-eq-scope-ind")
        .absolute(active_x, pad)
        .size(g_cell_w, seg_h - pad * 2.)
        .radius(6.5)
        .continuous_corners()
        .fill(if theme.light {
            Color::srgb(0xffffff)
        } else {
            white().alpha(0.12)
        })
        .shadow(1., 4., Color::BLACK.alpha(if theme.light { 0.07 } else { 0.22 }));
    if theme.motion {
        ind = ind.frame_motion(Curve::Spring(Spring::new(0.24, 0.04)));
    }
    let mut seg = el()
        .key("settings-eq-scope")
        .size(seg_w, seg_h)
        .radius(9.)
        .continuous_corners()
        .fill(fg.alpha(if theme.light { 0.055 } else { 0.08 }))
        .child(ind);
    for (idx, (sc, key)) in [(EqScope::Audio, "eq-scope-audio"), (EqScope::Video, "eq-scope-video")]
        .into_iter()
        .enumerate()
    {
        let selected = scope == sc;
        let x = pad + idx as f32 * (g_cell_w + 3.);
        seg = seg.child(
            el().key(key)
                .role("tab")
                .label(sc.label())
                .focusable(true)
                .absolute(x, pad)
                .size(g_cell_w, seg_h - pad * 2.)
                .center()
                .radius(6.5)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Player, tx: &mut Tx| {
                    s.settings_dropdown = None;
                    s.eq_settings_scope = sc;
                    s.eq_active_band = None;
                    tx.animated();
                })
                .child(
                    styled_text(
                        sc.label(),
                        if selected {
                            theme.ty_sub_strong()
                        } else {
                            theme.ty_sub()
                        },
                    )
                    .color(if selected { fg } else { fg.alpha(0.62) }),
                ),
        );
    }

    let target_reset = target.clone();
    let target_toggle = target.clone();
    let mut actions = row().gap(8.).center_y().child(seg);
    if !eq.is_flat() {
        actions = actions.child(
            button(
                "settings-eq-reset",
                "重置当前均衡器",
                styled_text("重置", theme.ty_sub()).color(fg.alpha(0.72)),
                move |s, tx| s.reset_eq(&target_reset, tx),
            )
            .size(46., seg_h)
            .radius(8.)
            .hover(fg.alpha(0.07))
            .press(fg.alpha(0.12)),
        );
    }
    actions = actions.child(eq_switch(
        "settings-eq-toggle",
        if eq.enabled { "关闭均衡器" } else { "开启均衡器" },
        eq.enabled,
        accent,
        fg,
        !theme.light,
        theme,
        move |s, tx| s.toggle_eq(&target_toggle, tx),
    ));

    let actions_w = seg_w + 8. + 40. + if !eq.is_flat() { 46. + 8. } else { 0. };
    let stacked = inner_w < actions_w + 154.;
    let header_text_w = if stacked { inner_w } else { inner_w - actions_w - 14. };
    let description = col()
        .w(header_text_w)
        .gap(3.)
        .child(styled_text("均衡器", theme.ty_body()).color(fg))
        .child(
            styled_text(format!("共 {} 个预设", s.eq_store.presets.len()), theme.ty_sub())
                .color(fg.alpha(0.60)),
        );
    let header = if stacked {
        col().w(inner_w).gap(9.).child(description).child(actions)
    } else {
        row().w(inner_w).center_y().justify_between().child(description).child(actions)
    };

    let mut box_el = col()
        .key("settings-equalizer")
        .w(width)
        .px(16.)
        .py(14.)
        .gap(12.)
        .child(scope_row)
        .child(header)
        .child(editor(s, target, inner_w, !theme.light, false, 4, true, theme));
    if divider {
        box_el = box_el.border_sides([1., 0., 0., 0.], fg.alpha(0.07));
    }
    box_el
}

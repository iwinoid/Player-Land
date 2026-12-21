//! Vector controls shared by the playback bar and transient feedback.
use super::*;
use rune::{LineCap, Shape, Spring, canvas};
use std::f32::consts::FRAC_PI_2;

const VIEW: f32 = 24.;

/// Discrete speed gears mapped across a 220° gauge (-110° to +110°, 1.0× dead-center at 0°).
pub(super) const SPEED_GEARS: [(f64, f32); 6] = [
    (0.5, -110.),
    (0.75, -55.),
    (1.0, 0.),
    (1.25, 37.),
    (1.5, 74.),
    (2.0, 110.),
];

/// Maps a playback speed rate to needle angle in degrees (`0°` = 12 o'clock = `1.0×`).
pub(super) fn speed_angle_deg(rate: f64) -> f32 {
    if rate <= SPEED_GEARS[0].0 {
        return SPEED_GEARS[0].1;
    }
    for pair in SPEED_GEARS.windows(2) {
        let (r0, a0) = pair[0];
        let (r1, a1) = pair[1];
        if rate <= r1 {
            let t = ((rate - r0) / (r1 - r0)) as f32;
            return a0 + (a1 - a0) * t;
        }
    }
    SPEED_GEARS[SPEED_GEARS.len() - 1].1
}

/// Number of active volume sound waves (0..=3).
pub(super) fn volume_wave_count(volume: f64, muted: bool) -> u8 {
    if muted || volume <= 0.5 {
        0
    } else if volume < 34. {
        1
    } else if volume < 67. {
        2
    } else {
        3
    }
}

fn arc_points(
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    end_deg: f32,
    steps: usize,
) -> Vec<[f32; 2]> {
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let deg = start_deg + (end_deg - start_deg) * (i as f32 / steps as f32);
        let rad = deg.to_radians();
        pts.push([cx + r * rad.cos(), cy + r * rad.sin()]);
    }
    pts
}

// Rune keeps the current pose and velocity on reversals, even when a playback
// update rebuilds the rest of the controls in the middle of the animation.
fn animated_shape(
    key: &'static str,
    size: f32,
    goal: f32,
    theme: Theme,
    draw: impl Fn(Shape, f32) -> Shape + 'static,
) -> El {
    let glyph = el().key(key).size(size, size);
    if !theme.motion {
        return glyph.shape(draw(Shape::new().view_box(VIEW, VIEW), goal));
    }
    // Native video and the time display also commit non-animated frames.
    // Keep the glyph moving across those commits.
    let spring = Spring::new(0.32, 0.0);
    glyph.reflow_motion(spring).shape_between_morph(
        [],
        goal,
        spring,
        |a, b, t| a + (b - a) * t,
        move |_, pose, shape| draw(shape.view_box(VIEW, VIEW), pose.copied().unwrap_or(goal)),
    )
}

// Each half of the triangle becomes one pause bar. A small overlap at rest
// avoids a hairline through the play icon on fractional DPI scales.
fn playback_shape(shape: Shape, pause: f32, color: Color) -> Shape {
    let bar = |x: f32, play: [[f32; 2]; 8]| {
        let top = [
            [x, 5.],
            [x + 0.12, 4.15],
            [x + 0.56, 3.47],
            [x + 1.42, 3.1],
            [x + 3.8, 3.1],
            [x + 4.64, 3.47],
            [x + 5.08, 4.15],
            [x + 5.2, 5.],
        ];
        let edge: [[f32; 2]; 8] = std::array::from_fn(|i| {
            std::array::from_fn(|j| play[i][j] + (top[i][j] - play[i][j]) * pause)
        });
        edge.into_iter()
            .chain(edge.into_iter().rev().map(|[x, y]| [x, VIEW - y]))
            .collect::<Vec<_>>()
    };
    let left = bar(
        4.9,
        [
            [5.6, 4.4],
            [5.8, 3.45],
            [6.42, 2.83],
            [7.22, 2.68],
            [8.14, 2.98],
            [11.5, 5.11],
            [12.5, 5.75],
            [13., 6.07],
        ],
    );
    let right = bar(
        13.9,
        [
            [11.6, 5.18],
            [12., 5.43],
            [12.5, 5.75],
            [15.5, 7.66],
            [20.2, 10.65],
            [20.7, 11.1],
            [20.93, 11.6],
            [20.98, 11.99],
        ],
    );
    shape.fill(left, color).fill(right, color)
}

pub(super) fn playback_icon(pause: bool, color: Color, size: f32, theme: Theme) -> El {
    animated_shape(
        "playback-glyph",
        size,
        if pause { 1. } else { 0. },
        theme,
        move |shape, p| playback_shape(shape, p, color),
    )
}

pub(super) fn fullscreen_icon(full: bool, theme: Theme) -> El {
    animated_shape(
        "fullscreen-glyph",
        22.,
        if full { 1. } else { 0. },
        theme,
        |mut shape, p| {
            // Each corner pivots in place to point back towards the picture.
            let (sin, cos) = (p * std::f32::consts::PI).sin_cos();
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    let corner = [[-2.5, 2.5], [2.5, 2.5], [2.5, -2.5]].map(|[u, v]| {
                        [
                            12. + x * (5.9 + u * cos - v * sin),
                            12. + y * (5.6 + v * cos + u * sin),
                        ]
                    });
                    shape = shape.stroke(corner, 1.85, white());
                }
            }
            shape
        },
    )
}

/// Progressive speaker icon:
/// - Muted or 0% retracts all waves and pops an accent cross into place
/// - 1–33%, 34–66%, 67–100% progressively spring out 1, 2, and 3 concentric arcs
/// - Rubber-band overpull breathes the cone and outer arcs subtly along `stretch`
pub(super) fn volume_icon(
    volume: f64,
    muted: bool,
    stretch: f32,
    accent: Color,
    size: f32,
    theme: Theme,
) -> El {
    let silent = muted || volume <= 0.5;
    let cone_color = if silent { accent } else { white() };
    let cone_shape = Shape::new()
        .view_box(VIEW, VIEW)
        .fill_svg(
            "M2.6 9.6C2.6 8.8 3.2 8.2 4.0 8.2H6.7L10.7 4.9C11.4 4.3 12.4 4.8 12.4 5.7V18.3C12.4 19.2 11.4 19.7 10.7 19.1L6.7 15.8H4.0C3.2 15.8 2.6 15.2 2.6 14.4Z",
            cone_color,
        );
    let cone_spring = if stretch.abs() > 1e-4 {
        Spring::new(0.14, 0.0)
    } else {
        Spring::new(0.34, 0.26)
    };
    let mut cone = canvas(cone_shape)
        .key("vol-cone")
        .absolute(0., 0.)
        .size(size, size);
    if theme.motion {
        cone = cone
            .offset(stretch * 1.4, 0.)
            .offset_motion(Curve::Spring(cone_spring))
            .scale(1. + stretch.abs() * 0.06)
            .scale_motion(Curve::Spring(cone_spring));
    }

    let waves = volume_wave_count(volume, silent);
    let mut root = el().key("vol-icon").size(size, size).child(cone);

    // Three progressive concentric sound waves radiating from the speaker mouth.
    let specs: [(&'static str, f32, f32, f32); 3] = [
        ("vol-wave-1", 3.3, 44., 0.88),
        ("vol-wave-2", 6.0, 49., 0.80),
        ("vol-wave-3", 8.7, 53., 0.72),
    ];
    for (idx, (key, radius, half_deg, alpha)) in specs.into_iter().enumerate() {
        if waves > idx as u8 {
            let pts = arc_points(12.2, 12.0, radius, -half_deg, half_deg, 16);
            let shape = Shape::new().view_box(VIEW, VIEW).stroke_with(
                pts,
                false,
                1.85,
                LineCap::Round,
                white().alpha(alpha),
            );
            let mut wave = canvas(shape).key(key).absolute(0., 0.).size(size, size);
            if theme.motion {
                let breathe = stretch.max(0.) * (1.0 + idx as f32 * 0.65);
                wave = wave
                    .offset(breathe, 0.)
                    .offset_motion(Curve::Spring(cone_spring))
                    .transition(
                        Transition::scale(0.58)
                            .combined(Transition::offset(-2.4, 0.))
                            .combined(Transition::opacity()),
                    )
                    .transition_motion(
                        Curve::Spring(Spring::new(0.28, 0.26)),
                        Curve::tween(0.11, Easing::EASE_OUT),
                    );
            }
            root = root.child(wave);
        }
    }

    if silent {
        let cross = Shape::new()
            .view_box(VIEW, VIEW)
            .line([15.2, 9.2], [20.8, 14.8], 2.0, LineCap::Round, accent)
            .line([20.8, 9.2], [15.2, 14.8], 2.0, LineCap::Round, accent);
        let mut x_el = canvas(cross)
            .key("vol-mute-x")
            .absolute(0., 0.)
            .size(size, size);
        if theme.motion {
            x_el = x_el
                .transition(Transition::scale(0.55).combined(Transition::opacity()))
                .transition_motion(
                    Curve::Spring(Spring::new(0.28, 0.24)),
                    Curve::tween(0.10, Easing::EASE_OUT),
                );
        }
        root = root.child(x_el);
    }

    root
}

// The number stays upright while just the arrow turns in the direction of travel.
// Only the buttons show the step seconds. The readout already displays the accumulated jump.
pub(super) fn jump_icon(
    forward: bool,
    impulse: f32,
    size: f32,
    step: Option<u32>,
    theme: Theme,
) -> El {
    let direction = if forward { 1. } else { -1. };
    let active = impulse * direction > 0.;
    let color = if active || step.is_none() {
        theme.accent
    } else {
        white()
    };
    let mut arc = arc_points(12., 13.1, 8.4, -30., 270., 40);
    arc.push([14.2, 4.7]);
    let mut head = [[11.3, 1.9], [14.7, 4.7], [11.3, 7.5]];
    if !forward {
        for point in arc.iter_mut().chain(head.iter_mut()) {
            point[0] = VIEW - point[0];
        }
    }
    let path = Shape::new()
        .view_box(VIEW, VIEW)
        .stroke(arc, 1.85, color)
        .stroke(head, 1.85, color);
    let mut arrow = canvas(path)
        .key("jump-arrow")
        .absolute(0., 0.)
        .size(size, size)
        .origin(0.5, 13.1 / VIEW);
    if theme.motion {
        let spring = if active {
            Spring::new(0.14, 0.)
        } else {
            Spring::new(0.28, 0.13)
        };
        arrow = arrow
            .rotate(if active { direction * 0.45 } else { 0. })
            .rotate_motion(Curve::Spring(spring));
    }
    let mut glyph = el()
        .key(if forward {
            "jump-forward"
        } else {
            "jump-rewind"
        })
        .size(size, size)
        .child(arrow);
    if let Some(secs) = step {
        let digits_svg = match secs {
            5 => "M14.1 10.5H10.3L9.9 13.3C10.5 12.9 11.2 12.7 12.0 12.7C13.5 12.7 14.5 13.5 14.5 14.8C14.5 16.1 13.4 16.9 11.8 16.9C10.8 16.9 10.0 16.6 9.5 16.1",
            15 => "M7.5 11.7L9.3 10.5V16.8M16.5 10.5H12.9L12.6 13.2C13.1 12.8 13.8 12.6 14.5 12.6C15.9 12.6 16.8 13.4 16.8 14.7C16.8 16.0 15.8 16.9 14.3 16.9C13.4 16.9 12.7 16.6 12.2 16.1",
            30 => "M7.4 11.2C7.9 10.7 8.6 10.45 9.45 10.45C10.7 10.45 11.5 11.1 11.5 12.05C11.5 12.8 11.0 13.35 10.15 13.55C11.15 13.75 11.75 14.35 11.75 15.2C11.75 16.25 10.8 16.9 9.4 16.9C8.45 16.9 7.7 16.6 7.2 16.05M15.1 10.45C12.7 10.45 12.7 16.9 15.1 16.9C17.5 16.9 17.5 10.45 15.1 10.45Z",
            _ => "M7.65 11.7L9.45 10.5V16.8M14.4 10.45C11.65 10.45 11.65 16.9 14.4 16.9C17.15 16.9 17.15 10.45 14.4 10.45Z",
        };
        let digits = Shape::new()
            .view_box(VIEW, VIEW)
            .stroke_svg(digits_svg, 1.45, LineCap::Round, color);
        glyph = glyph.child(
            canvas(digits)
                .key("jump-step")
                .absolute(0., 0.)
                .size(size, size),
        );
    }
    glyph
}

/// Precision speedometer gauge icon whose needle springs smoothly to point directly
/// at the active playback speed gear (`0.5×` .. `2.0×`, with `1.0×` straight up at 12 o'clock).
pub(super) fn speed_icon(rate: f64, accent: Color, size: f32, theme: Theme) -> El {
    const CX: f32 = 12.0;
    const CY: f32 = 14.2;
    const R: f32 = 8.6;

    // Gauge sweeps from -110° to +110° relative to 12 o'clock (-90° in screen space).
    let screen_start = -90. - 110.;
    let screen_end = -90. + 110.;
    let dial_pts = arc_points(CX, CY, R, screen_start, screen_end, 32);

    // Background dial arc + 6 subtle gear notch ticks at the exact speed angles.
    let mut bg = Shape::new().view_box(VIEW, VIEW).stroke_with(
        dial_pts,
        false,
        1.8,
        LineCap::Round,
        white().alpha(0.24),
    );
    for (gear_rate, deg) in SPEED_GEARS {
        let rad = deg.to_radians() - FRAC_PI_2;
        let inner = if (gear_rate - 1.0).abs() < 1e-3 {
            R - 2.1
        } else {
            R - 1.4
        };
        let outer = R + 0.2;
        bg = bg.line(
            [CX + inner * rad.cos(), CY + inner * rad.sin()],
            [CX + outer * rad.cos(), CY + outer * rad.sin()],
            1.15,
            LineCap::Round,
            white().alpha(if (gear_rate - 1.0).abs() < 1e-3 {
                0.56
            } else {
                0.34
            }),
        );
    }

    let deg = speed_angle_deg(rate);
    let active_arc = animated_shape("speed-fill", size, deg, theme, move |shape, angle| {
        let end = angle.clamp(-110., 110.);
        shape.stroke(
            arc_points(CX, CY, R, screen_start, -90. + end, 32),
            2.,
            accent,
        )
    });
    let needle = animated_shape("speed-needle", size, deg, theme, move |shape, angle| {
        let (sin, cos) = angle.to_radians().sin_cos();
        shape.line(
            [CX, CY],
            [CX + 6.8 * sin, CY - 6.8 * cos],
            2.,
            LineCap::Round,
            white(),
        )
    });

    // Pivot hub dot centered at (CX, CY).
    let hub_pts = arc_points(CX, CY, 1.55, 0., 360., 14);
    let hub = Shape::new().view_box(VIEW, VIEW).fill(hub_pts, accent);

    el().key("speed-icon")
        .size(size, size)
        .child(
            canvas(bg)
                .key("speed-dial")
                .absolute(0., 0.)
                .size(size, size),
        )
        .child(active_arc.absolute(0., 0.))
        .child(needle.absolute(0., 0.))
        .child(
            canvas(hub)
                .key("speed-hub")
                .absolute(0., 0.)
                .size(size, size),
        )
}

/// Crisp Previous / Next track vector glyph with directional spring kick on switch.
pub(super) fn track_icon(
    next: bool,
    impulse: f32,
    color: Color,
    size: f32,
    theme: Theme,
) -> El {
    let dir = if next { 1. } else { -1. };
    let active = impulse * dir > 0.;
    let tri = if next {
        Shape::new().view_box(VIEW, VIEW).fill_svg(
            "M5.5 6.8C5.5 5.65 6.72 4.95 7.72 5.55L15.1 10.65C15.95 11.2 15.95 12.8 15.1 13.35L7.72 18.45C6.72 19.05 5.5 18.35 5.5 17.2Z",
            color,
        )
    } else {
        Shape::new().view_box(VIEW, VIEW).fill_svg(
            "M18.5 6.8C18.5 5.65 17.28 4.95 16.28 5.55L8.9 10.65C8.05 11.2 8.05 12.8 8.9 13.35L16.28 18.45C17.28 19.05 18.5 18.35 18.5 17.2Z",
            color,
        )
    };
    let bar_x = if next { 18.0 } else { 6.0 };
    let bar = Shape::new()
        .view_box(VIEW, VIEW)
        .line([bar_x, 5.8], [bar_x, 18.2], 2.1, LineCap::Round, color);
    let mut tri_el = canvas(tri)
        .key(if next { "track-next-tri" } else { "track-prev-tri" })
        .absolute(0., 0.)
        .size(size, size);
    let mut bar_el = canvas(bar)
        .key(if next { "track-next-bar" } else { "track-prev-bar" })
        .absolute(0., 0.)
        .size(size, size);
    if theme.motion {
        let spring = if active {
            Spring::new(0.15, 0.0)
        } else {
            Spring::new(0.30, 0.16)
        };
        tri_el = tri_el
            .offset(if active { dir * 2.1 } else { 0. }, 0.)
            .offset_motion(Curve::Spring(spring));
        bar_el = bar_el
            .scale(if active { 1.08 } else { 1.0 })
            .scale_motion(Curve::Spring(spring));
    }
    el().key(if next { "track-next" } else { "track-prev" })
        .size(size, size)
        .child(tri_el)
        .child(bar_el)
}

/// Animated playback order icon: Sequential / LoopAll / LoopOne / Shuffle.
pub(super) fn order_icon(
    order: crate::settings::PlayOrder,
    pulse: bool,
    accent: Color,
    size: f32,
    theme: Theme,
) -> El {
    use crate::settings::PlayOrder;
    let color = if order == PlayOrder::Sequential {
        white()
    } else {
        accent
    };
    // Keep the two loop arrows in place so the "1" reads clearly at toolbar size.
    let paths = Shape::new().view_box(VIEW, VIEW);
    let (key, shape) = match order {
        PlayOrder::Sequential => (
            "order-seq",
            paths.stroke_svg(
                "M3 5.5H19 M3 11.5H12 M3 17.5H21 M17.5 14L21 17.5L17.5 21",
                1.9,
                LineCap::Round,
                color,
            ),
        ),
        PlayOrder::LoopAll | PlayOrder::LoopOne => {
            let arrows = paths.stroke_svg(
                "M3 12V10C3 7.52 5.02 5.5 7.5 5.5H20 M16.8 2.3L20 5.5L16.8 8.7 \
                 M21 12V14C21 16.48 18.98 18.5 16.5 18.5H4 M7.2 15.3L4 18.5L7.2 21.7",
                1.9,
                LineCap::Round,
                color,
            );
            if order == PlayOrder::LoopOne {
                (
                    "order-loop-one",
                    arrows.stroke_svg("M10 10.45L12.45 8.8V15.2", 1.95, LineCap::Round, color),
                )
            } else {
                ("order-loop-all", arrows)
            }
        }
        // Break the descending path at the crossover so the two routes stay legible.
        PlayOrder::Shuffle => (
            "order-shuffle",
            paths.stroke_svg(
                "M2.5 18H4.5C10.6 18 11.2 6 17.5 6H21 M17.8 2.8L21 6L17.8 9.2 \
                 M2.5 6H4.5C6.4 6 7.75 7.05 9 8.65 M13.45 15.35C14.6 16.95 15.8 18 17.5 18H21 \
                 M17.8 14.8L21 18L17.8 21.2",
                1.9,
                LineCap::Round,
                color,
            ),
        ),
    };
    let mut glyph = canvas(shape).key(key).size(size, size);
    if theme.motion {
        let spring = if pulse {
            Spring::new(0.16, 0.0)
        } else {
            Spring::new(0.30, 0.22)
        };
        glyph = glyph
            .scale(if pulse { 1.08 } else { 1.0 })
            .scale_motion(Curve::Spring(spring))
            .transition(Transition::scale(0.86).combined(Transition::opacity()))
            .transition_motion(Curve::Spring(Spring::new(0.24, 0.10)), Curve::linear(0.05));
    }
    el().key("order-icon")
        .size(size, size)
        .center()
        .child(glyph)
}

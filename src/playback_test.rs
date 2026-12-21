//! Run on a Windows desktop. Only a caller-supplied KTP_TEST_CLIP starts playback.
use super::*;
use std::cell::Cell;
use std::time::Duration;

thread_local! {
    static STEP: Cell<usize> = const { Cell::new(0) };
    static NEXT: Cell<f64> = const { Cell::new(0.) };
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    static FULL_SCREEN: Cell<bool> = const { Cell::new(false) };
}

fn snapshot(tx: &mut Tx, name: &'static str) {
    CAPTURING.set(true);
    tx.capture_frame(move |_: &mut Player, result, _| {
        CAPTURING.set(false);
        let frame = result.expect("read back window render");
        let file = format!(".build/check/native-{name}");
        eprintln!("{name} {}x{}", frame.width, frame.height);
        if let Some(png) = frame.to_png() {
            std::fs::write(format!("{file}.png"), png).unwrap();
        } else {
            std::fs::write(format!("{file}.rgba"), frame.rgba).unwrap();
        }
    });
}

fn check(s: &mut Player, now: f64, tx: &mut Tx) -> bool {
    let dirty = s.poll(now, tx);
    assert!(s.error.is_none(), "{:?}", s.error);
    assert!(
        now < 24.,
        "waiting for window or playback at step {}",
        STEP.get()
    );
    tx.wake_after(Duration::ZERO);
    if now < NEXT.get() || CAPTURING.get() {
        return dirty;
    }
    let i = STEP.get();
    if matches!(i, 7 | 22) && (!s.media.loaded() || s.media.time < 0.1) {
        return dirty;
    }
    if i == 8 && s.controls.visible() {
        assert!(s.media.playing(), "video ended before the idle timeout");
        return dirty;
    }
    eprintln!(
        "step {i} clock {now:.2} at {:.2}s, {:?}, {:?}",
        s.media.time, s.media.phase, s.media.video
    );
    match i {
        0 => {
            assert!(s.media.file.is_none() && s.engine.is_none() && s.video.is_none());
        }
        1 => {
            assert!(!s.media.loaded() && s.media.file.is_none());
            // Alternate adjacent window widths to make the static views
            // present a new frame even if Windows has occluded this window.
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "home");
        }
        2 => {
            s.key(&Key::Function(1).into(), tx);
            tx.resize_window_instant((992., 558.));
            snapshot(tx, "keys");
        }
        3 => {
            s.key(&Key::Escape.into(), tx);
            assert!(!s.shortcuts);
            s.dragging = true;
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "drop");
        }
        4 => {
            s.dragging = false;
            tx.resize_window_instant((400., 280.));
        }
        5 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "narrow");
        }
        6 => {
            assert!(s.engine.is_none() && s.video.is_none());
            if let Some(path) = std::env::var_os("KTP_TEST_CLIP") {
                tx.resize_window_instant((992., 558.));
                s.open(path.into(), tx);
                s.send(Command::Mute(true));
            } else {
                tx.close_window();
            }
        }
        7 => {
            assert!(s.media.playing() && s.controls.visible());
            snapshot(tx, "playing");
        }
        8 => {
            assert!(s.media.playing() && !s.controls.visible());
        }
        9 => snapshot(tx, "fade-out"),
        10 => {
            assert!(!s.controls.visible() && s.media.playing());
            snapshot(tx, "hidden");
        }
        11 => s.screen_press(tx),
        12 => snapshot(tx, "fade-in"),
        13 => {
            assert!(s.media.playing() && s.controls.visible());
            s.key(&Key::Text(" ".into()).into(), tx);
            s.seek(s.media.duration * 0.38, true);
            s.send(Command::Speed(1.5));
        }
        14 => {
            assert!(matches!(s.toast, Some((Feedback::Paused, _))));
            snapshot(tx, "pause-feedback");
        }
        15 => {
            assert!(
                s.media.phase == Phase::Paused
                    && (s.media.time - s.media.duration * 0.38).abs() < 0.25
                    && s.media.speed == 1.5
            );
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "paused");
        }
        16 => {
            s.show(Panel::Info);
            tx.resize_window_instant((992., 558.));
            snapshot(tx, "motion");
        }
        17 => {
            s.screen_press(tx);
            assert!(s.panel.is_none() && s.controls.visible());
            tx.resize_window_instant((400., 280.));
        }
        18 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "small-player");
        }
        19 => {
            s.screen_press(tx);
            assert!(!s.controls.visible() && s.media.phase == Phase::Paused);
            s.key(&Key::Command('w').into(), tx);
            tx.resize_window_instant((992., 558.));
        }
        20 => {
            assert!(s.media.file.is_none() && !s.media.loaded() && s.media.duration == 0.);
            assert_eq!(s.media.phase, Phase::Idle);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "returned");
        }
        21 => s.open(std::env::var_os("KTP_TEST_CLIP").unwrap().into(), tx),
        22 => {
            assert!(s.media.playing());
            s.key(&Key::Text("f".into()).into(), tx);
        }
        23 => {
            if !FULL_SCREEN.get() {
                return dirty;
            }
            assert!(s.media.playing() && s.controls.visible());
            snapshot(tx, "full-screen");
        }
        24 => {
            s.key(&Key::Escape.into(), tx);
        }
        25 => {
            if FULL_SCREEN.get() {
                return dirty;
            }
            s.home(tx);
        }
        26 => tx.close_window(),
        _ => return dirty,
    }
    STEP.set(i + 1);
    NEXT.set(
        now + match i {
            8 => 0.085,
            10 => 0.075,
            11 => 0.055,
            12 => 0.22,
            13 => 0.22,
            14 => 0.5,
            _ => 0.4,
        },
    );
    true
}

pub(super) fn native_player() {
    std::fs::create_dir_all(".build/check").unwrap();
    eprintln!("UI font: {}", system_font::FAMILIES.0);
    player_window(
        AppSpec::new(
            "KTP playback test",
            (992., 558.),
            || Player::new(None),
            |s, cx| {
                FULL_SCREEN.set(cx.is_full_screen());
                ui::view(s, cx)
            },
        ),
        check,
    )
    .windows_window(rune::WindowsWindowOptions::default().no_activate(true))
    .run();
    let expected = if std::env::var_os("KTP_TEST_CLIP").is_some() {
        27
    } else {
        7
    };
    assert!(STEP.get() >= expected);
}

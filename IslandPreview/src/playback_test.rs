//! Run on a Windows desktop. Only a caller-supplied KTP_TEST_CLIP starts playback.
use super::*;
mod demo;
use std::cell::Cell;
use std::time::Duration;

thread_local! {
    static STEP: Cell<usize> = const { Cell::new(0) };
    static NEXT: Cell<f64> = const { Cell::new(0.) };
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    static CAPTURED_PENDING: Cell<bool> = const { Cell::new(false) };
    static FULL_SCREEN: Cell<bool> = const { Cell::new(false) };
    static SETTINGS_TIME: Cell<f64> = const { Cell::new(0.) };
}

fn snapshot(tx: &mut Tx, name: &'static str) {
    CAPTURING.set(true);
    tx.capture_frame(move |_: &mut Player, result, _| {
        CAPTURING.set(false);
        let frame = result.expect("read back window render");
        let file = format!("QA/native-{name}");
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
        now < 70.,
        "waiting for window or playback at step {}",
        STEP.get()
    );
    tx.wake_after(Duration::ZERO);
    if now < NEXT.get() || CAPTURING.get() {
        return dirty;
    }
    let i = STEP.get();
    // Optional showcase run capturing Light & Dark Welcome + Populated Home pages on the real GPU.
    if i == 0 && std::env::var_os("KTP_TEST_HOME_SHOWCASE").is_some() {
        s.library.clear_recent();
        s.library.playlists.clear();
        s.library.source = crate::library::HomeSource::Recent;
        s.settings.scheme = rune::ColorScheme::Light;
        tx.set_color_scheme(s.settings.scheme);
        tx.resize_window_instant((992., 558.));
        STEP.set(200);
        NEXT.set(now + 0.5);
        return true;
    }
    if (200..=212).contains(&i) {
        match i {
            200 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "welcome-light");
            }
            201 => {
                s.open_playlist_modal(tx);
                tx.resize_window_instant((992., 558.));
            }
            202 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "playlist-modal-light");
            }
            203 => {
                s.settings.scheme = rune::ColorScheme::Dark;
                tx.set_color_scheme(s.settings.scheme);
                tx.resize_window_instant((992., 558.));
            }
            204 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "playlist-modal-dark");
            }
            205 => {
                s.close_playlist_modal(tx);
                tx.resize_window_instant((992., 558.));
            }
            206 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "welcome-dark");
            }
            207 => {
                s.settings.scheme = rune::ColorScheme::Light;
                tx.set_color_scheme(s.settings.scheme);
                s.library
                    .record_recent(std::path::Path::new("Lost.mp4"), 101., 199.);
                s.library
                    .record_recent(std::path::Path::new("Linkin Park - Lost.flac"), 58., 199.);
                s.library
                    .record_recent(std::path::Path::new("Astra-1080p60.mp4"), 1., 45.);
                tx.resize_window_instant((992., 558.));
            }
            208 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "home-light");
            }
            209 => {
                s.settings.scheme = rune::ColorScheme::Dark;
                tx.set_color_scheme(s.settings.scheme);
                tx.resize_window_instant((992., 558.));
            }
            210 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "home-dark");
            }
            211 => {
                s.library.clear_recent();
                s.settings.scheme = rune::ColorScheme::Light;
                tx.set_color_scheme(s.settings.scheme);
                tx.resize_window_instant((400., 280.));
            }
            212 => {
                tx.resize_window_instant((402., 280.));
                snapshot(tx, "welcome-compact");
            }
            _ => {}
        }
        STEP.set(i + 1);
        NEXT.set(now + 0.45);
        return true;
    }
    if i == 213 {
        tx.close_window();
        STEP.set(214);
        return true;
    }
    // Optional silent audio fixture with attached artwork and a timed sidecar.
    if i == 0 && let Some(song) = std::env::var_os("KTP_TEST_SONG") {
        s.settings.online_lyrics = false;
        s.open(song.into(), tx);
        s.send(Command::Mute(true));
        STEP.set(102);
        return true;
    }
    if i == 102 {
        if !s.media.playing() || s.media.time < 0.1 {
            return dirty;
        }
        assert!(s.is_audio_media());
        let key = covers::CoverKey::artwork(s.media.file.as_deref().unwrap());
        if s.covers.get(&key).is_none() {
            return dirty;
        }
        s.seek(46., true);
        STEP.set(103);
        return true;
    }
    if i == 103 {
        if s.media.time < 45.9 {
            return dirty;
        }
        let lyrics = s.lyrics.current.as_ref().unwrap();
        assert_eq!(lyrics.active_at(s.media.time).unwrap().1.time, 45.);
        eprintln!("Audio fixture: embedded cover, synced lyrics and seek at {:.2}s", s.media.time);
        if std::env::var_os("KTP_TEST_SPECTRUM").is_some() {
            s.reveal(tx);
            s.expand(tx);
            STEP.set(250);
            NEXT.set(now + 1.1);
            return true;
        }
        s.send(Command::TogglePause);
        s.ready = false;
        if std::env::var_os("KTP_TEST_EQ_SHOWCASE").is_some() {
            s.expand(tx);
            s.set_eq_preset_entry(
                &crate::eq_store::EqTarget::Global(crate::settings::EqScope::Audio),
                "builtin-bass",
                tx,
            );
            s.set_eq_preset_entry(
                &crate::eq_store::EqTarget::Global(crate::settings::EqScope::Video),
                "builtin-vocal",
                tx,
            );
            s.show(crate::Panel::Equalizer);
            STEP.set(220);
            NEXT.set(now + 0.55);
            return true;
        }
        s.media.time = 12.;
        s.enter_mini(tx);
        STEP.set(73);
        NEXT.set(now + 0.85);
        return true;
    }
    // Optional rhythmic fixture: sample an uninterrupted real stream, including
    // the transparent desktop window. Do not simulate transport timestamps.
    if (250..=259).contains(&i) {
        match i {
            250 => {
                assert!(s.media.music.energy > 0.01);
                assert!(s.media.music.bands[1] != s.media.music.bands[8]);
                snapshot(tx, "flow-expanded");
            }
            251 => s.hide(tx),
            252 => snapshot(tx, "flow-stage"),
            253 => s.enter_mini(tx),
            254 => snapshot(tx, "flow-mini"),
            255 => {
                s.island.audio_island_hovered = true;
                s.island.audio_island_hover_w = 0.;
                tx.animated();
            }
            256 => snapshot(tx, "flow-card"),
            257 => s.send(Command::TogglePause),
            258 => {
                assert!(!s.media.playing());
                assert_eq!(s.media.music, ktp_core::MusicLevels::default());
                snapshot(tx, "flow-paused");
            }
            259 => tx.close_window(),
            _ => unreachable!(),
        }
        STEP.set(i+1);
        NEXT.set(now + if i == 257 { 1.3 } else { 0.55 });
        return true;
    }
    if (220..=241).contains(&i) {
        match i {
            220 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "eq-music-panel");
            }
            221 => {
                // In-player Settings dialog (Playback tab, Light) — mirrors user's screenshot context.
                s.panel = None;
                s.settings.scheme = rune::ColorScheme::Light;
                tx.set_color_scheme(s.settings.scheme);
                s.appearance(true, tx);
                s.settings_tab = crate::SettingsTab::Playback;
                s.settings_dropdown = None;
                tx.resize_window_instant((992., 558.));
            }
            222 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "settings-dialog-playback-light");
            }
            223 => {
                s.settings_dropdown = Some("jump");
                tx.resize_window_instant((992., 558.));
            }
            224 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "settings-dialog-dropdown-open");
            }
            225 => {
                s.home(tx);
                s.settings.scheme = rune::ColorScheme::Light;
                tx.set_color_scheme(s.settings.scheme);
                s.appearance(true, tx);
                s.settings_tab = crate::SettingsTab::Appearance;
                s.settings_dropdown = None;
                tx.resize_window_instant((992., 558.));
            }
            226 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "settings-appearance-light");
            }
            227 => {
                s.settings_tab = crate::SettingsTab::Playback;
                s.settings_dropdown = None;
                tx.resize_window_instant((992., 558.));
            }
            228 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "eq-settings-light");
            }
            229 => {
                s.settings.eq_scope_mode = crate::settings::EqScopeMode::Playlist;
                s.eq_settings_scope = crate::settings::EqScope::Video;
                s.settings.scheme = rune::ColorScheme::Dark;
                tx.set_color_scheme(s.settings.scheme);
                s.settings_dropdown = Some("eq-scope-mode");
                tx.resize_window_instant((992., 558.));
            }
            230 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "eq-settings-dark");
            }
            231 => {
                s.settings_dropdown = None;
                s.settings_tab = crate::SettingsTab::About;
                s.settings.scheme = rune::ColorScheme::Light;
                tx.set_color_scheme(s.settings.scheme);
                tx.resize_window_instant((992., 558.));
            }
            232 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "settings-about-light");
            }
            233 => {
                s.settings.scheme = rune::ColorScheme::Dark;
                tx.set_color_scheme(s.settings.scheme);
                tx.resize_window_instant((992., 558.));
            }
            234 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "settings-about-dark");
            }
            235 => {
                s.settings.scheme = rune::ColorScheme::Light;
                tx.set_color_scheme(s.settings.scheme);
                s.updater.set_preview_release(
                    crate::updater::ReleaseInfo {
                        tag: "v0.2.0".into(),
                        title: "Player Land v0.2.0 · 灵动更新与均衡器".into(),
                        notes: "## 新功能\n- 顶部栏灵动更新岛：复用播放岛弹簧形变逻辑，点击丝滑展开与收起\n- 10 段实时均衡器：支持自定义预设池、GitHub / AI 预设导入与全局/播放列表/单文件三级作用域\n- 设置页全面升级为原生下拉列表与全新关于页（含开发者 GitHub 主页与更新源）\n## 稳定性与性能优化\n- 强化 JSON 递归深度与有界文件读取防护，杜绝超深嵌套或超大文件导致卡顿\n- 大目录媒体扫描与去重升级为线性算法，并过滤伪装成视频的压缩包\n- 音频 8kHz~192kHz 采样率自动按 Nyquist 频率安全重装均衡器滤镜\n- 暂停状态下视频与音频均彻底停帧，零后台空转功耗\n## 体验细节\n- 音乐播放岛胶囊态光学居中与歌词平滑过渡\n- 唱片机支持顺/逆时针拖拽精调进度条".into(),
                        url: "https://github.com/zhangyuzhangyu233/Player-Land/releases/tag/v0.2.0".into(),
                        download_url: Some(
                            "https://github.com/zhangyuzhangyu233/Player-Land/releases/download/v0.2.0/PlayerLand-Windows-x64.zip".into(),
                        ),
                        asset_name: Some("PlayerLand-Windows-x64.zip".into()),
                        published_at: Some("2026-12-22".into()),
                    },
                    false,
                );
                tx.resize_window_instant((992., 558.));
            }
            236 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "update-island-pill");
            }
            237 => {
                s.updater.expanded = true;
                tx.resize_window_instant((992., 558.));
            }
            238 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "update-island-expanded");
            }
            239 => {
                s.updater.set_preview_download(crate::updater::DownloadState::Downloading {
                    downloaded: 31 * 1024 * 1024,
                    total: Some(66 * 1024 * 1024),
                });
                tx.resize_window_instant((992., 558.));
            }
            240 => {
                tx.resize_window_instant((994., 558.));
                snapshot(tx, "update-island-downloading");
            }
            241 => {
                tx.close_window();
            }
            _ => {}
        }
        STEP.set(i + 1);
        NEXT.set(now + 0.45);
        return true;
    }
    if matches!(i, 8 | 41) && (!s.media.loaded() || s.media.time < 0.1) {
        return dirty;
    }
    if i == 9 && s.controls.visible() {
        assert!(s.media.playing(), "video ended before the idle timeout");
        return dirty;
    }
    if (i == 42 && !FULL_SCREEN.get()) || (i == 44 && FULL_SCREEN.get()) {
        return dirty;
    }
    if matches!(i, 39 | 45) {
        let current = &s.library.recent[0];
        let key = covers::CoverKey::new(&s.library, &current.path);
        if s.covers.get(&key).is_none() {
            let held = s
                .return_frame
                .as_ref()
                .expect("lost thumbnail while decoding");
            assert!(held.key == key && held.opacity(now) == 0.);
            if !CAPTURED_PENDING.replace(true) {
                snapshot(tx, "pending-thumbnail");
            }
            return dirty;
        }
        eprintln!("recent frame at {:?} ms", key.frame_ms);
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
        }
        3 => {
            assert!(s.preferences && s.settings_tab == SettingsTab::Help);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "keys");
        }
        4 => {
            s.key(&Key::Escape.into(), tx);
            assert!(!s.preferences);
            s.dragging = true;
            tx.resize_window_instant((992., 558.));
            snapshot(tx, "drop");
        }
        5 => {
            s.dragging = false;
            tx.resize_window_instant((400., 280.));
        }
        6 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "narrow");
        }
        7 => {
            assert!(s.engine.is_none() && s.video.is_none());
            if let Some(path) = std::env::var_os("KTP_TEST_CLIP") {
                tx.resize_window_instant((992., 558.));
                s.open(path.into(), tx);
                s.send(Command::Mute(true));
            } else {
                tx.close_window();
            }
        }
        8 => {
            assert!(s.media.playing() && s.controls.visible());
            if s.media.duration < 10. {
                s.send(Command::Speed(0.5));
            }
            snapshot(tx, "playing");
        }
        9 => {
            assert!(s.media.playing() && !s.controls.visible());
        }
        10 => snapshot(tx, "fade-out"),
        11 => {
            assert!(!s.controls.visible() && s.media.playing());
            snapshot(tx, "hidden");
        }
        12 => s.screen_press(tx),
        13 => snapshot(tx, "fade-in"),
        14 => {
            assert!(s.media.playing() && s.controls.visible());
            s.key(&Key::Text(" ".into()).into(), tx);
            s.seek(s.media.duration * 0.38, true);
            s.send(Command::Speed(1.5));
        }
        15 => {
            assert!(matches!(s.toast, Some((Feedback::Paused, _))));
            snapshot(tx, "pause-feedback");
        }
        16 => {
            assert!(
                s.media.phase == Phase::Paused
                    && (s.media.time - s.media.duration * 0.38).abs() < 0.25
                    && s.media.speed == 1.5
            );
            tx.resize_window_instant((994., 558.));
            assert!(!s.island.expanded);
            let c = s.adaptive.at(now, false).accent;
            eprintln!("accent {:?}, visible {}", c, s.controls.visible());
            assert_ne!(c, palette::mint(), "No sample reached the UI");
            snapshot(tx, "paused");
        }
        17 => {
            s.proximity(490., 530., 992., 558., tx);
            tx.resize_window_instant((992., 558.));
        }
        18 => {
            assert!(s.island.expanded);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "expanded");
        }
        19 => {
            // Video is paused so unmuting to 76% emits no audio while showcasing the liquid-fill pod.
            s.send(Command::Mute(false));
            s.change_volume(76., tx);
            s.expand_volume_for(2.0, tx);
            tx.resize_window_instant((992., 558.));
        }
        20 => {
            assert!(s.island.expanded && s.island.volume_expanded);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "expanded-volume");
        }
        21 => {
            // Re-mute before resuming later; adjust speed while expanded, then collapse -> no speed pill replay.
            s.send(Command::Mute(true));
            s.media.muted = true;
            s.reset_volume_bar();
            s.set_speed(1.25, tx);
            s.proximity(490., 220., 992., 558., tx);
            tx.resize_window_instant((992., 558.));
        }
        22 => {
            assert!(!s.island.expanded && s.toast.is_none());
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "collapsed-after-speed");
            s.proximity(490., 530., 992., 558., tx);
        }
        23 => {
            s.apply_settings(
                Settings {
                    scheme: rune::ColorScheme::Dark,
                    ..s.settings
                },
                tx,
            );
            SETTINGS_TIME.set(s.media.time);
            s.toggle(tx);
            s.open_settings(SettingsTab::Appearance, tx);
            tx.resize_window_instant((992., 558.));
        }
        24 => {
            assert!(s.preferences && s.media.playing() && s.media.time > SETTINGS_TIME.get());
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "appearance");
        }
        25 => {
            s.toggle(tx);
            tx.resize_window_instant((992., 558.));
            s.apply_settings(
                Settings {
                    scheme: rune::ColorScheme::Light,
                    accent: Accent::Custom,
                    ..s.settings
                },
                tx,
            );
        }
        26 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "light");
        }
        27 => {
            s.settings_tab = SettingsTab::Playback;
            tx.resize_window_instant((994., 558.));
        }
        28 => {
            tx.resize_window_instant((992., 558.));
            snapshot(tx, "settings-playback");
        }
        29 => {
            s.appearance(false, tx);
            s.apply_settings(Settings::default(), tx);
            s.show(Panel::Info);
            tx.animated();
            tx.resize_window_instant((992., 558.));
        }
        30 => {
            assert!(!s.preferences && s.media.phase == Phase::Paused);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "file-info");
        }
        31 => {
            assert!(
                s.panel == Some(Panel::Info),
                "play info dismissed before click"
            );
            s.screen_press(tx);
            assert!(s.panel.is_none() && s.controls.visible());
            s.enter_pip(tx);
            s.toast = None;
            s.expand(tx);
            tx.resize_window_instant((420., 236.));
        }
        32 => {
            assert!(s.pip && s.island.expanded);
            tx.resize_window_instant((422., 236.));
            snapshot(tx, "pip");
            // Move pointer to upper video so the PiP Island collapses into the 32pt Mini Island.
            s.proximity(210., 60., 422., 236., tx);
        }
        33 => {
            assert!(s.pip && !s.island.expanded);
            s.reveal(tx);
            tx.resize_window_instant((420., 236.));
            snapshot(tx, "pip-mini");
        }
        34 => {
            s.exit_pip(tx);
            s.toast = None;
            s.expand(tx);
            tx.resize_window_instant((400., 280.));
        }
        35 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "small-player");
        }
        36 => {
            s.proximity(201., 140., 402., 280., tx);
            s.seek(s.media.duration * 0.75, true);
        }
        37 => {
            assert!(!s.island.expanded && s.controls.visible());
            assert!((s.media.time - s.media.duration * 0.75).abs() < 0.25);
            tx.resize_window_instant((400., 280.));
            snapshot(tx, "small-capsule");
        }
        38 => {
            s.screen_press(tx);
            assert!(!s.controls.visible() && s.media.phase == Phase::Paused);
            s.show_playlist(tx);
            tx.resize_window_instant((992., 558.));
        }
        39 => {
            assert!(s.media.file.is_none() && !s.media.loaded() && s.media.duration == 0.);
            assert_eq!(s.media.phase, Phase::Idle);
            assert!(s.return_frame.is_none());
            let current = &s.library.recent[0];
            assert!((current.time - current.duration * 0.75).abs() < 0.25);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "returned");
        }
        40 => s.open(std::env::var_os("KTP_TEST_CLIP").unwrap().into(), tx),
        41 => {
            assert!(s.media.playing());
            s.key(&Key::Text("f".into()).into(), tx);
        }
        42 => {
            assert!(s.media.playing() && s.controls.visible());
            snapshot(tx, "full-screen");
        }
        43 => {
            s.key(&Key::Escape.into(), tx);
        }
        44 => {
            s.key(&Key::Command('w').into(), tx);
        }
        45 => {
            assert_eq!(s.library.recent.len(), 1);
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "replayed");
        }
        46 => {
            // Showcase Settings sidebar exact sub-item search results in Light theme.
            s.apply_settings(
                Settings {
                    scheme: rune::ColorScheme::Light,
                    ..s.settings
                },
                tx,
            );
            s.open_settings(SettingsTab::Appearance, tx);
            s.settings_search = TextEdit::new("外观");
            s.settings_focus = Some(2);
            tx.resize_window_instant((992., 558.));
        }
        47 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "settings-search");
        }
        48 => {
            s.appearance(false, tx);
            s.open_playlist_modal(tx);
            if let Some(d) = &mut s.playlist_modal {
                d.name = TextEdit::new("深夜影院");
                d.folders.push(PathBuf::from("D:/Movies/4K 样片"));
                d.files
                    .push(PathBuf::from("https://live.example.com/hls/master.m3u8"));
            }
            tx.resize_window_instant((992., 558.));
        }
        49 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "create-playlist");
        }
        50 => {
            s.close_playlist_modal(tx);
            if let Some(folder) = std::env::var_os("KTP_TEST_FOLDER") {
                let clip = PathBuf::from(std::env::var_os("KTP_TEST_CLIP").unwrap());
                s.library.add_folder(clip.parent().unwrap().to_owned());
                s.library.add_folder(folder.into());
                tx.resize_window_instant((992., 770.));
            } else {
                s.apply_settings(Settings::default(), tx);
                tx.close_window();
            }
        }
        51 => {
            assert!(!s.library.playlist_media.is_empty());
            let has_cover = s.library.playlist_media.iter().any(|m| {
                s.covers
                    .get(&covers::CoverKey::new(&s.library, &m.path))
                    .is_some()
            });
            assert!(has_cover, "no visible files received cover art");
            tx.resize_window_instant((994., 770.));
            snapshot(tx, "library");
        }
        52 => {
            s.apply_settings(
                Settings {
                    scheme: rune::ColorScheme::Dark,
                    ..s.settings
                },
                tx,
            );
            s.source_menu = true;
            tx.resize_window_instant((992., 558.));
        }
        53 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "folders");
        }
        54 => {
            s.key(&Key::Escape.into(), tx);
            tx.resize_window_instant((400., 280.));
        }
        55 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "library-small");
        }
        56 => {
            s.home_search = TextEdit::new("MP4");
            tx.focus_when_shown("home-search", true);
            tx.resize_window_instant((400., 280.));
        }
        57 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "search-small");
        }
        58 => {
            s.apply_settings(
                Settings {
                    scheme: rune::ColorScheme::Light,
                    ..s.settings
                },
                tx,
            );
            tx.resize_window_instant((992., 558.));
        }
        59 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "home-search");
        }
        60 => {
            s.home_search = TextEdit::new("不存在的文件");
            tx.resize_window_instant((992., 558.));
        }
        61 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "no-results");
        }
        62 => {
            s.open_settings(SettingsTab::Playback, tx);
            tx.resize_window_instant((400., 380.));
        }
        63 => {
            tx.resize_window_instant((402., 380.));
            snapshot(tx, "settings-small");
        }
        64 => {
            s.appearance(false, tx);
            s.select_home_source(library::HomeSource::Recent);
            tx.resize_window_instant((992., 558.));
        }
        65 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "home-recent");
        }
        66 => {
            s.open(std::env::var_os("KTP_TEST_CLIP").unwrap().into(), tx);
            s.send(Command::Mute(true));
            s.open_settings(SettingsTab::Playback, tx);
        }
        67 => tx.resize_window_instant((400., 280.)),
        68 => {
            assert!(s.preferences && s.media.playing());
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "settings-modal-small");
        }
        69 => {
            s.key(&Key::Escape.into(), tx);
        }
        70 => {
            assert!(!s.preferences && s.media.playing());
            s.open_playlist_picker(tx);
            tx.resize_window_instant((992., 558.));
        }
        71 => {
            assert!(s.playlist_picker && s.media.playing());
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "playlist-picker");
        }
        72 => {
            s.key(&Key::Escape.into(), tx);
            assert!(!s.playlist_picker && s.media.playing());
            s.send(ktp_core::Command::Stop);
            s.ready = false;
            s.media.phase = ktp_core::Phase::Playing;
            s.media.album_art_only = true;
            s.media.video = None;
            s.media.duration = 284.;
            s.media.time = 12.0;
            s.adaptive.set_target(
                crate::palette::Palette::flat(rune::Color::srgb(0xf28b54)),
                now - 1.0,
            );
            s.lyrics.query = Some(crate::lyrics::SongQuery {
                title: "爱我别走".into(),
                artist: Some("张震岳".into()),
                album: Some("秘密基地".into()),
                duration: 284.,
            });
            s.lyrics.current = crate::lyrics::parse_lrc(
                "[00:50.00]爱我别走\n[01:58.00]爱我别走 如果你说 你不爱我\n[02:40.00]我到了这个时候还是一样 夜里的寂寞容易叫人悲伤\n",
                crate::lyrics::LyricSource::LocalFile,
            );
            s.enter_mini(tx);
            assert_eq!(s.mini_mode, crate::MiniMode::AudioIsland);
        }
        73 => {
            snapshot(tx, "audio-island-title");
        }
        74 => {
            s.media.time = 52.0;
            tx.animated();
        }
        75 => {
            snapshot(tx, "audio-island-short");
        }
        76 => {
            s.media.time = 136.0;
            tx.animated();
        }
        77 => {
            snapshot(tx, "audio-island");
        }
        78 => {
            s.island.audio_island_hovered = true;
            s.island.audio_island_hover_w = 0.;
            tx.animated();
        }
        79 => {
            snapshot(tx, "audio-island-hover");
        }
        80 => {
            // Very long lyric dynamically widens the expanded card cleanly without truncation.
            s.media.time = 165.0;
            s.cycle_play_order(tx);
            tx.animated();
        }
        81 => {
            snapshot(tx, "audio-island-hover-long");
        }
        82 => {
            s.media.muted = false;
            s.media.volume = 64.;
            s.media.time = 52.;
            s.hover_volume(true, tx);
        }
        83 => {
            assert!(s.island.volume_expanded);
            snapshot(tx, "audio-island-volume");
        }
        84 => {
            s.media.time = 165.;
            s.change_volume(100., tx);
            s.kick_volume_stretch(1., tx);
            tx.animated();
        }
        85 => snapshot(tx, "audio-island-volume-long"),
        86 => s.hover_volume(false, tx),
        87 => {
            assert!(!s.island.volume_expanded);
            snapshot(tx, "audio-island-volume-rest");
        }
        88 if std::env::var_os("KTP_TEST_SONG").is_none() => {
            s.exit_mini(tx);
            tx.close_window();
        }
        88 => {
            s.exit_mini(tx);
            tx.resize_window_instant((992., 558.));
            s.toast = None;
            s.media.time = 46.;
            s.media.volume = 65.;
            s.reveal(tx);
            s.expand(tx);
        }
        89 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "music-page");
        }
        90 => {
            s.hide(tx);
            s.media.time = 51.;
            tx.animated();
        }
        91 => snapshot(tx, "music-flow"),
        92 => {
            tx.resize_window_instant((992., 558.));
            snapshot(tx, "music-focus");
        }
        93 => {
            s.reveal(tx);
            s.expand(tx);
            tx.resize_window_instant((422., 576.));
        }
        94 => {
            tx.resize_window_instant((420., 576.));
            snapshot(tx, "music-narrow");
        }
        95 => {
            tx.resize_window_instant((994., 558.));
            s.lyrics.current = None;
            tx.animated();
        }
        96 => {
            tx.resize_window_instant((992., 558.));
            snapshot(tx, "music-album");
        }
        97 => {
            s.media.album_art_only = false;
            s.media.video = None;
            s.media.file = Some(std::path::Path::new("Instrumental.flac").into());
            s.reveal(tx);
            s.expand(tx);
            tx.animated();
        }
        98 => {
            tx.resize_window_instant((994., 558.));
            snapshot(tx, "music-vinyl");
        }
        99 => {
            s.reveal(tx);
            s.expand(tx);
            tx.resize_window_instant((400., 280.));
            s.lyrics.current = crate::lyrics::parse_lrc(
                "[00:45]越过潮汐，去看海\n[00:50]把月光装进口袋\n[00:55]车窗外的灯火，落进深蓝的海",
                crate::lyrics::LyricSource::LocalFile,
            );
            tx.animated();
        }
        100 => {
            tx.resize_window_instant((402., 280.));
            snapshot(tx, "music-small");
        }
        101 => tx.close_window(),
        _ => return dirty,
    }
    STEP.set(i + 1);
    NEXT.set(
        now + match i {
            2 | 23 | 46 | 48 => 0.65,
            9 => 0.085,
            11 => 0.075,
            12 => 0.055,
            13 => 0.22,
            14 => 0.22,
            15 => 0.85,
            21 => 0.85,
            31 => 0.45,
            32 => 0.85,
            36 => 0.85,
            50 => 2.4,
            72 | 74 | 76 | 78 | 80 | 82 | 84 => 0.65,
            86 | 88 | 91 | 93 | 95 | 97 | 99 => 0.85,
            90 => 0.21,
            _ => 0.4,
        },
    );
    true
}

pub(super) fn native_player() {
    if std::env::var_os("KTP_ISLAND_DEMO").is_some() {
        return demo::run();
    }
    std::fs::create_dir_all("QA").unwrap();
    eprintln!("UI font: {}", system_font::families().0);
    player_window(
        AppSpec::new(
            "Player Land playback test",
            (992., 558.),
            || Player::new(None),
            |s, cx| {
                if STEP.get() == 1 {
                    eprintln!(
                        "window material: {:?}, dark: {}, reduced transparency: {}",
                        cx.window_backdrop(),
                        cx.system_dark(),
                        cx.system_reduced_transparency()
                    );
                }
                FULL_SCREEN.set(cx.is_full_screen());
                ui::view(s, cx)
            },
        ),
        check,
    )
    // Keep scripted playback independent of unrelated desktop pointer motion.
    .window_options(
        WindowOptions::default()
            .transparent(true)
            .click_through(true),
    )
    .windows_window(rune::WindowsWindowOptions::default().no_activate(true))
    .run();
    let expected = if std::env::var_os("KTP_TEST_EQ_SHOWCASE").is_some() {
        240
    } else if std::env::var_os("KTP_TEST_HOME_SHOWCASE").is_some() {
        213
    } else if std::env::var_os("KTP_TEST_SONG").is_some() {
        102
    } else if std::env::var_os("KTP_TEST_CLIP").is_some() {
        if std::env::var_os("KTP_TEST_FOLDER").is_some() {
            89
        } else {
            51
        }
    } else {
        7
    };
    assert!(STEP.get() >= expected);
}

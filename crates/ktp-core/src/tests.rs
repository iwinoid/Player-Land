use super::*;
use std::fs;
use std::sync::mpsc;
use std::time::{Duration, Instant};

struct Files(PathBuf);
impl Files {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ktp-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    // A real PCM stream gives libmpv a clock without a display, sound device or fixtures.
    fn wav(&self, name: &str, secs: u32) -> PathBuf {
        self.wav_rate(name, secs, 8000)
    }
    fn wav_rate(&self, name: &str, secs: u32, rate: u32) -> PathBuf {
        let path = self.0.join(name);
        let byte_rate = rate * 2;
        let n = byte_rate * secs;
        let mut data = b"RIFF".to_vec();
        data.extend((n + 36).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend([1, 0, 1, 0]);
        data.extend(rate.to_le_bytes());
        data.extend(byte_rate.to_le_bytes());
        data.extend([2, 0, 16, 0]);
        data.extend(b"data");
        data.extend(n.to_le_bytes());
        data.resize(data.len() + n as usize, 0);
        fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        for file in fs::read_dir(&self.0).unwrap() {
            fs::remove_file(file.unwrap().path()).unwrap();
        }
        fs::remove_dir(&self.0).unwrap();
    }
}

#[test]
fn audio_without_cover_does_not_generate_a_black_thumbnail() {
    let files = Files::new("audio-cover");
    let path = files.wav("无封面音频.wav", 1);
    assert!(read_cover(&path).unwrap().is_none());
    assert!(read_cover(&files.0.join("missing.wav")).is_err());
}

#[test]
fn video_thumbnail_follows_the_saved_time_instead_of_the_default_cover() {
    let files = Files::new("video-frame");
    let path = files.0.join("场景切换.y4m");
    // Two seconds of red followed by two seconds of blue, with no external encoder.
    let mut data = b"YUV4MPEG2 W16 H16 F4:1 Ip A1:1 C420jpeg\n".to_vec();
    for (y, u, v) in [(81, 90, 240), (41, 240, 110)] {
        for _ in 0..8 {
            data.extend(b"FRAME\n");
            data.extend([y; 256]);
            data.extend([u; 64]);
            data.extend([v; 64]);
        }
    }
    fs::write(&path, data).unwrap();
    let poster = read_cover(&path).unwrap().unwrap();
    let later = read_video_frame(&path, Duration::from_millis(2500))
        .unwrap()
        .unwrap();
    assert!(poster.rgba[0] > 200 && poster.rgba[2] < 50);
    assert!(later.rgba[2] > 200 && later.rgba[0] < 50);
}

struct PlayerTest {
    engine: Engine,
    events: mpsc::Receiver<()>,
    client: Arc<mpv::Client>,
}

impl PlayerTest {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let wake = Arc::new(move || {
            let _ = tx.send(());
        });
        let client = mpv::Client::new(true).unwrap();
        Self {
            engine: Engine::spawn(client.clone(), wake).unwrap(),
            events: rx,
            client,
        }
    }
    #[track_caller]
    fn wait(&self, f: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut last = None;
        loop {
            if self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .is_err()
            {
                panic!("last observed state: {last:?}");
            }
            if let Some(update) = self.engine.take_update() {
                assert_eq!(update.warning, None);
                if f(&update.state) {
                    return update.state;
                }
                last = Some(update.state);
            }
        }
    }
    #[track_caller]
    fn assert_stopped(&self) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.client.property("idle-active").as_deref() != Some("yes") {
            assert!(Instant::now() < deadline, "libmpv still active after stop");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn music_meter_follows_audio_not_the_decode_buffer_and_survives_eq_changes() {
    let files = Files::new("music-meter");
    let path = files.wav("meter.wav", 5);
    let mut data = fs::read(&path).unwrap();
    for (i, sample) in data[44..].chunks_exact_mut(2).enumerate() {
        let t = i as f32 / 8000.;
        let hz = if (1.2..1.65).contains(&t) {
            78.
        } else if (2.8..3.45).contains(&t) {
            2400.
        } else {
            0.
        };
        sample.copy_from_slice(
            &((12000. * (std::f32::consts::TAU * hz * t).sin()) as i16).to_le_bytes(),
        );
    }
    fs::write(&path, data).unwrap();
    let p = PlayerTest::new();
    p.engine.send(Command::Open(path));
    p.wait(|s| s.playing() && s.is_audio_only());
    p.engine.send(Command::MusicMeter(true));
    let first = p.wait(|s| s.music.energy > 0.2 || s.time > 1.9);
    assert!(
        first.time > 0.98
            && first.time < 1.8
            && first.music.bands[1] > 0.28
            && first.music.bands[1] > first.music.bands[6],
        "bass at {}s: {:?}",
        first.time,
        first.music
    );
    p.engine.send(Command::Equalizer(Some([1.; EQ_BANDS])));
    let high = p.wait(|s| s.music.bands[6] > 0.25 || s.time > 3.8);
    assert!(
        high.time > 2.45
            && high.music.bands[6] > 0.25
            && high.music.bands[1] < 0.1
            && high.music.bands[9] == 0.,
        "treble at {}s: {:?}",
        high.time,
        high.music
    );
    p.engine.send(Command::MusicMeter(false));
    p.wait(|s| s.music == MusicLevels::default());
    let chain = p.client.property("af").unwrap();
    assert!(chain.contains("equalizer") && !chain.contains("astats"));
}

#[test]
fn playback_controls_use_the_media_clock() {
    let files = Files::new("clock");
    let path = files.wav("本地 媒体.wav", 6);
    let p = PlayerTest::new();
    p.engine.send(Command::Open(path));
    let loaded = p.wait(|s| s.playing() && s.time > 0.05);
    assert!((loaded.duration - 6.).abs() < 0.1 && loaded.tracks.iter().any(|t| t.audio));
    p.engine.send(Command::TogglePause);
    p.wait(|s| s.phase == Phase::Paused);
    for i in 0..100 {
        p.engine.send(Command::Seek {
            seconds: i as f64 / 100.,
            exact: false,
        });
    }
    p.engine.send(Command::Seek {
        seconds: 2.5,
        exact: true,
    });
    p.engine.send(Command::Speed(1.5));
    p.engine.send(Command::Mute(true));
    p.wait(|s| s.muted && s.speed == 1.5 && (s.time - 2.5).abs() < 0.15);
    p.engine.send(Command::Volume(31.));
    p.engine.send(Command::Jump(1.));
    p.wait(|s| !s.muted && s.volume == 31. && (s.time - 3.5).abs() < 0.15);
    p.engine.send(Command::Rotate(90));
    p.engine.send(Command::TogglePause);
    p.wait(|s| s.playing() && s.time > 3.65);
    p.engine.send(Command::Stop);
    let stopped = p.wait(|s| s.phase == Phase::Idle);
    assert!(stopped.file.is_none() && stopped.tracks.is_empty() && stopped.time == 0.);
    p.assert_stopped();
}

#[test]
fn equalizer_applies_filters_respecting_nyquist_and_clears_cleanly() {
    let files = Files::new("eq");
    let hi_rate = files.wav_rate("hi.wav", 4, 48_000);
    let lo_rate = files.wav_rate("lo.wav", 4, 8_000);
    let p = PlayerTest::new();
    let gains = [6.0, 4.5, 2.0, 0.0, -1.0, 0.5, 2.0, 3.0, 3.5, 2.5];

    p.engine.send(Command::Open(hi_rate));
    p.wait(|s| s.playing() && s.time > 0.05);
    p.engine.send(Command::Equalizer(Some(gains)));
    p.wait(|s| s.playing() && s.time > 0.25);
    let af_hi = p.client.property("af").unwrap_or_default();
    assert!(
        af_hi.contains("equalizer=f=31") && af_hi.contains("equalizer=f=16000"),
        "expected all 10 bands on 48kHz audio, got: {af_hi}"
    );

    // Switching to an 8kHz stream automatically omits bands above Nyquist (~3.84kHz) without error.
    p.engine.send(Command::Open(lo_rate));
    p.wait(|s| s.playing() && s.time > 0.15);
    let af_lo = p.client.property("af").unwrap_or_default();
    assert!(
        af_lo.contains("equalizer=f=31") && !af_lo.contains("equalizer=f=8000"),
        "expected Nyquist-clamped bands on 8kHz audio, got: {af_lo}"
    );

    p.engine.send(Command::Equalizer(None));
    p.wait(|s| s.playing() && s.time > 0.35);
    assert!(p.client.property("af").unwrap_or_default().is_empty());
    p.engine.send(Command::Stop);
    p.wait(|s| s.phase == Phase::Idle);
    p.assert_stopped();
}

#[test]
fn external_subtitle_can_be_selected_and_disabled() {
    let files = Files::new("subtitles");
    let video = files.wav("clock.wav", 8);
    let sub = files.0.join("另一条 字幕.srt");
    fs::write(&sub, "1\n00:00:00,000 --> 00:00:04,000\n校验字幕\n").unwrap();
    let p = PlayerTest::new();
    p.engine.send(Command::Open(video));
    p.wait(Snapshot::playing);
    p.engine.send(Command::AddSubtitle(sub));
    let loaded =
        p.wait(|s| s.sid.is_some() && s.tracks.iter().any(|t| !t.audio && Some(t.id) == s.sid));
    p.engine.send(Command::SelectSubtitle(None));
    p.wait(|s| s.sid.is_none());
    p.engine.send(Command::SelectSubtitle(loaded.sid));
    p.wait(|s| s.sid == loaded.sid);
    p.engine.send(Command::Stop);
    let stopped = p.wait(|s| s.phase == Phase::Idle);
    assert!(stopped.sid.is_none() && stopped.tracks.is_empty());
}

#[test]
fn errors_and_rapid_replacements_do_not_leak_between_files() {
    let files = Files::new("replace");
    let bad = files.0.join("bad.mkv");
    fs::write(&bad, b"invalid container").unwrap();
    let a = files.wav("短.wav", 3);
    let b = files.wav("长.wav", 9);
    let p = PlayerTest::new();
    p.engine.send(Command::Open(bad.clone()));
    p.wait(|s| matches!(s.phase, Phase::Failed(_)));
    p.engine.send(Command::Open(a.clone()));
    p.wait(Snapshot::playing);
    for path in [bad, a.clone(), b.clone(), a, b.clone()] {
        p.engine.send(Command::Open(path));
    }
    let current = p.wait(|s| s.playing() && s.time > 0.1);
    assert_eq!(current.file.as_deref(), Some(b.as_path()));
    assert!((current.duration - 9.).abs() < 0.1);
    p.engine.send(Command::Open(b));
    p.engine.send(Command::Stop);
    p.wait(|s| s.phase == Phase::Idle && s.file.is_none());
    p.assert_stopped();
}

#[test]
fn end_of_file_can_restart_without_reopening() {
    let files = Files::new("restart");
    let p = PlayerTest::new();
    p.engine.send(Command::Open(files.wav("restart.wav", 2)));
    p.wait(Snapshot::playing);
    p.engine.send(Command::Seek {
        seconds: 1.75,
        exact: true,
    });
    p.wait(|s| s.phase == Phase::Ended);
    p.engine.send(Command::TogglePause);
    p.wait(|s| s.playing() && s.time > 0. && s.time < 1.);
}

#[test]
fn only_adjacent_preview_seeks_are_replaced() {
    let mut queue = Mailbox::default();
    for seconds in 0..500 {
        queue.push(Command::Seek {
            seconds: seconds as f64,
            exact: false,
        });
    }
    queue.push(Command::Seek {
        seconds: 12.5,
        exact: true,
    });
    queue.push(Command::TogglePause);
    queue.push(Command::Seek {
        seconds: 13.,
        exact: false,
    });
    assert!(matches!(
        queue.commands.as_slice(),
        [
            Command::Seek {
                seconds: 12.5,
                exact: true
            },
            Command::TogglePause,
            Command::Seek {
                seconds: 13.,
                exact: false
            }
        ]
    ));
}

#[test]
fn media_source_accepts_stream_urls_and_rejects_archives() {
    let files = Files::new("source-guard");
    let wav = files.wav("ok.wav", 1);
    assert!(session::media_source(&wav).is_ok());

    let fake_zip = files.0.join("fake.mp4");
    fs::write(&fake_zip, b"PK\x03\x04zip-payload").unwrap();
    assert!(session::media_source(&fake_zip).is_err());

    let m3u = files.0.join("list.m3u");
    fs::write(&m3u, "#EXTM3U\n").unwrap();
    assert!(session::media_source(&m3u).is_err());

    assert!(session::media_source(Path::new("https://cdn.example.com/live/master.m3u8?k=1")).is_ok());
    assert!(session::media_source(Path::new("rtsp://192.168.1.20:554/stream1")).is_ok());
    assert!(session::media_source(Path::new("https://cdn.example.com/pack.zip")).is_err());
    assert!(session::media_source(Path::new("https://cdn.example.com/bad url.mp4")).is_err());
}

#[test]
fn stress_corrupted_hostile_media_recovers_cleanly() {
    let files = Files::new("stress-corrupt");
    let zero_mp4 = files.0.join("empty.mp4");
    fs::write(&zero_mp4, b"").unwrap();
    let garbage_mkv = files.0.join("corrupt.mkv");
    fs::write(&garbage_mkv, vec![0xDEu8, 0xAD, 0xBE, 0xEF].repeat(256)).unwrap();
    let fake_zip = files.0.join("disguised.mp4");
    fs::write(&fake_zip, b"PK\x03\x04\x14\x00\x00\x00not-a-video").unwrap();
    let garbage_flac = files.0.join("broken.flac");
    fs::write(&garbage_flac, b"fLaC\x00\x00\x00\x22truncated-header").unwrap();
    let missing = files.0.join("does-not-exist-404.mp4");
    let unicode_wav = files.wav_rate("🎵 测试 [4K] (Final) 🚀.wav", 4, 48_000);

    let host = PlayerTest::new();
    for bad in [&zero_mp4, &garbage_mkv, &fake_zip, &garbage_flac, &missing] {
        host.engine.send(Command::Open(bad.clone()));
        let state = host.wait(|s| matches!(s.phase, Phase::Failed(_)));
        assert!(
            matches!(state.phase, Phase::Failed(_)),
            "expected Failed for hostile media {bad:?}, got {:?}",
            state.phase
        );
    }

    // Engine must recover cleanly and play a valid Unicode/Emoji filename immediately afterward.
    host.engine.send(Command::Open(unicode_wav.clone()));
    let playing = host.wait(|s| s.file.as_deref() == Some(unicode_wav.as_path()) && s.playing());
    assert!(playing.duration >= 3.5);
    host.engine.send(Command::Stop);
    host.wait(|s| s.phase == Phase::Idle);
}

#[test]
fn stress_rapid_sample_rate_and_hostile_eq_torture() {
    let files = Files::new("stress-eq-rates");
    let tracks: Vec<PathBuf> = [8_000u32, 44_100, 48_000, 96_000, 192_000]
        .into_iter()
        .map(|sr| files.wav_rate(&format!("tone-{sr}.wav"), 3, sr))
        .collect();

    // Pure spec fuzzing: NaN / Inf / extreme gains / zero sample rate never panic or emit NaN.
    for sr in [None, Some(0), Some(8_000), Some(48_000), Some(192_000)] {
        let spec = equalizer_filter_spec(
            Some([
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                999.0,
                -999.0,
                12.0,
                -12.0,
                0.04,
                -0.04,
                6.5,
            ]),
            sr,
        );
        assert!(!spec.contains("NaN") && !spec.contains("inf"));
    }

    let host = PlayerTest::new();
    for (idx, path) in tracks.iter().enumerate() {
        host.engine.send(Command::Open(path.clone()));
        host.wait(|s| s.file.as_deref() == Some(path.as_path()) && s.playing());

        // Blast 30 rapid EQ updates (including NaN/Inf/extreme gain values) per sample rate.
        for step in 0..30 {
            let gains = match step % 5 {
                0 => Some([12.0; EQ_BANDS]),
                1 => Some([-12.0; EQ_BANDS]),
                2 => Some([
                    f32::NAN,
                    f32::INFINITY,
                    6.0,
                    -4.0,
                    0.0,
                    3.0,
                    99.0,
                    -99.0,
                    2.0,
                    1.0,
                ]),
                3 => None,
                _ => Some([
                    ((step as f32 * 1.7 + idx as f32) % 24.0) - 12.0,
                    4.0,
                    -3.5,
                    2.0,
                    1.5,
                    -2.5,
                    5.0,
                    6.0,
                    -1.0,
                    3.0,
                ]),
            };
            host.engine.send(Command::Equalizer(gains));
        }
        // Finish each track with a clean valid EQ + volume + speed and verify playback stays alive.
        host.engine.send(Command::Speed(1.0));
        host.engine.send(Command::Volume(65.0));
        host.engine
            .send(Command::Equalizer(Some([3.0, 2.0, 1.0, 0.0, -1.0, 0.0, 2.0, 3.0, 2.0, 1.0])));
        host.engine.send(Command::Seek {
            seconds: 1.0,
            exact: true,
        });
        let s = host.wait(|s| {
            s.file.as_deref() == Some(path.as_path()) && s.playing() && s.time >= 0.85
        });
        assert_eq!(s.speed, 1.0);
    }

    // Hostile non-finite playback commands must return user-safe warnings instead of crashing mpv.
    for cmd in [
        Command::Seek {
            seconds: f64::NAN,
            exact: true,
        },
        Command::Speed(f64::NAN),
        Command::Speed(-1.0),
        Command::Volume(f64::INFINITY),
    ] {
        host.engine.send(cmd);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut got_warn = false;
        while Instant::now() < deadline {
            if let Some(u) = host.engine.take_update()
                && u.warning.is_some()
            {
                got_warn = true;
                break;
            }
            let _ = host.events.recv_timeout(Duration::from_millis(50));
        }
        assert!(got_warn, "expected safe warning for non-finite command");
    }

    host.engine.send(Command::Equalizer(None));
    host.engine.send(Command::Stop);
    host.wait(|s| s.phase == Phase::Idle);
}

#[test]
fn stress_rapid_open_stop_seek_storm() {
    let files = Files::new("stress-storm");
    let a = files.wav("track-a.wav", 6);
    let b = files.wav("track-b.wav", 6);
    let c = files.wav("track-c.wav", 6);
    let pool = [&a, &b, &c];

    let host = PlayerTest::new();
    for i in 0..24 {
        let p = pool[i % pool.len()];
        host.engine.send(Command::Open(p.clone()));
        host.engine.send(Command::Seek {
            seconds: (i % 5) as f64,
            exact: false,
        });
        if i % 6 == 5 {
            host.engine.send(Command::Stop);
        }
    }
    // Final authoritative open + exact seek must win over every stale prior open/stop!
    host.engine.send(Command::Open(c.clone()));
    let opened = host.wait(|s| s.file.as_deref() == Some(c.as_path()) && s.playing());
    assert!(opened.duration >= 5.5);
    host.engine.send(Command::Seek {
        seconds: 3.2,
        exact: true,
    });
    let sought = host.wait(|s| s.file.as_deref() == Some(c.as_path()) && s.time >= 3.0);
    assert!(sought.time < 5.0);
    host.engine.send(Command::Stop);
    host.wait(|s| s.phase == Phase::Idle);
}

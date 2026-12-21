use crate::mpv::{Client, Event};
use crate::{AudioInfo, Chapter, Command, Phase, Snapshot, Track, Update, VideoInfo};
use std::{path::Path, sync::Arc};

/// libmpv assigns a fresh playlist entry ID even when the same path is reopened.
/// START_FILE identifies which subsequent FILE_LOADED belongs to our request.
pub(super) struct Session {
    client: Arc<Client>,
    state: Snapshot,
    requested: Option<i64>,
    started: Option<i64>,
    eq_gains: Option<[f32; crate::EQ_BANDS]>,
    eq_applied_sr: Option<u32>,
    meter_channels: Option<u8>,
    meter: Option<crate::meter::Meter>,
}

impl Session {
    pub fn new(client: Arc<Client>) -> Self {
        Self {
            client,
            state: Snapshot::default(),
            requested: None,
            started: None,
            eq_gains: None,
            eq_applied_sr: None,
            meter_channels: None,
            meter: None,
        }
    }

    fn apply_equalizer(&mut self) -> Result<(), String> {
        let sr = self.state.audio.as_ref().and_then(|a| a.sample_rate);
        let spec = crate::equalizer_filter_spec(self.eq_gains, sr);
        self.eq_applied_sr = sr;
        if self.meter.is_some() {
            let separator = if spec.is_empty() { "" } else { "," };
            self.meter_channels = self.state.audio.as_ref().and_then(|a| a.channels);
            let monitor = crate::meter::filter(sr, self.meter_channels);
            let chain = format!("{spec}{separator}{monitor}");
            if let Err(error) = self.set("af", chain) {
                self.meter = None;
                self.state.music = Default::default();
                self.set("af", spec)?;
                return Err(format!("无法启用音乐律动 · {error}"));
            }
            // The null output queues an additional device buffer. The native
            // WASAPI output is driven by the software buffer and device period.
            let buffer = number::<f64>(&self.client, "audio-buffer").unwrap_or_default();
            let queued = if self.client.property("current-ao").as_deref() == Some("null") {
                buffer + 0.2
            } else {
                buffer
            };
            let lead = queued * self.state.speed;
            self.meter = Some(crate::meter::Meter::new(self.state.time, lead));
            return Ok(());
        }
        self.set("af", spec)
    }

    fn reset(&mut self, phase: Phase) {
        self.meter = None;
        self.requested = None;
        self.started = None;
        self.state = Snapshot {
            phase,
            speed: self.state.speed,
            volume: self.state.volume,
            muted: self.state.muted,
            ..Snapshot::default()
        };
    }

    fn set(&self, key: &str, val: impl std::fmt::Display) -> Result<(), String> {
        self.client.command(&["set", key, &val.to_string()])
    }

    fn open(&mut self, path: &Path) -> Result<(), String> {
        let source = media_source(path)?;
        // Clear any prior stream's EQ filter graph before probing the new stream's sample rate
        // so high-frequency bands cannot fail Nyquist init on a low-sample-rate track.
        self.eq_applied_sr = None;
        let _ = self.set("af", "");
        self.client.command(&["loadfile", source, "replace"])?;
        self.requested = Some(
            self.client
                .property("playlist/0/id")
                .and_then(|id| id.parse().ok())
                .ok_or("未能获取视频的播放编号")?,
        );
        self.set("pause", "no")?;
        let _ = self.set("video-rotate", 0);
        self.state.file = Some(path.into());
        Ok(())
    }

    fn seek(&self, seconds: f64, mode: &str) -> Result<(), String> {
        if !seconds.is_finite() {
            return Err("跳转时间无效".into());
        }
        self.client
            .command(&["seek", &format!("{seconds:.3}"), mode])
    }

    fn execute(&mut self, command: Command) -> Result<(), String> {
        use Command::*;
        match command {
            Open(path) => {
                self.reset(Phase::Opening);
                self.open(&path)
            }
            Stop => {
                self.client.command(&["stop"])?;
                self.reset(Phase::Idle);
                Ok(())
            }
            Volume(n) if n.is_finite() => {
                self.set("volume", n.round().clamp(0., 100.))?;
                self.set("mute", "no")
            }
            Volume(_) => Err("音量无效".into()),
            Mute(on) => self.set("mute", if on { "yes" } else { "no" }),
            Speed(rate) if rate.is_finite() && rate > 0. => self.set("speed", rate),
            Speed(_) => Err("播放速度无效".into()),
            Equalizer(gains) => {
                if self.eq_gains == gains
                    && self.eq_applied_sr == self.state.audio.as_ref().and_then(|a| a.sample_rate)
                {
                    return Ok(());
                }
                self.eq_gains = gains;
                self.apply_equalizer()
            }
            MusicMeter(enabled) => {
                let enable = enabled && self.state.is_audio_only();
                if enable == self.meter.is_some() {
                    return Ok(());
                }
                self.meter = enable.then(crate::meter::Meter::default);
                self.state.music = Default::default();
                self.apply_equalizer()
            }
            SubtitlePosition(p) => self.set("sub-pos", p.min(100)),
            _ if !self.state.loaded() => Err("请先打开视频".into()),
            TogglePause if self.state.phase == Phase::Ended => {
                self.seek(0., "absolute+exact")?;
                self.set("pause", "no")
            }
            TogglePause => self.client.command(&["cycle", "pause"]),
            // Paused audio may still have samples buffered from the last speed
            // change. Jump from the displayed timestamp, not the output buffer.
            Jump(delta) if self.state.duration > 0. => {
                let pos = (self.state.time + delta).clamp(0., self.state.duration);
                self.seek(pos, "absolute+exact")
            }
            Jump(seconds) => self.seek(seconds, "relative+exact"),
            Seek { seconds, exact } => {
                let pos = if self.state.duration > 0. {
                    seconds.clamp(0., self.state.duration)
                } else {
                    seconds
                };
                self.seek(
                    pos,
                    if exact {
                        "absolute+exact"
                    } else {
                        "absolute+keyframes"
                    },
                )
            }
            SelectSubtitle(None) => self.set("sid", "no"),
            SelectSubtitle(Some(id)) => self.set("sid", id),
            SelectAudio(id) => self.set("aid", id),
            AddSubtitle(path) => self
                .client
                .command(&["sub-add", local_file(&path)?, "select"]),
            FrameStep(forward) => self
                .client
                .command(&[if forward { "frame-step" } else { "frame-back-step" }]),
            Rotate(deg) => self.set("video-rotate", deg % 360),
        }
    }

    fn refresh(&mut self, key: &str) {
        let c = &self.client;
        let s = &mut self.state;
        match key {
            "pause" | "eof-reached" => {
                s.phase = if c.property("eof-reached").as_deref() == Some("yes") {
                    Phase::Ended
                } else if c.property("pause").as_deref() == Some("yes") {
                    Phase::Paused
                } else {
                    Phase::Playing
                };
            }
            "track-list" => {
                s.tracks = tracks(c);
                s.album_art_only = is_album_art_only(c);
            }
            "chapter-list" => s.chapters = chapters(c),
            "sid" => s.sid = number(c, key),
            "aid" => s.aid = number(c, key),
            "width" | "height" | "video-format" | "container-fps" | "hwdec-current" => {
                s.video = video_info(c);
                s.album_art_only = is_album_art_only(c);
            }
            "metadata"
            | "audio-codec-name"
            | "audio-params/samplerate"
            | "audio-params/channel-count"
            | "audio-bitrate" => {
                s.audio = audio_info(c);
                let sr = s.audio.as_ref().and_then(|a| a.sample_rate);
                let channels = s.audio.as_ref().and_then(|a| a.channels);
                if (self.eq_gains.is_some() && sr != self.eq_applied_sr)
                    || (self.meter.is_some()
                        && (sr != self.eq_applied_sr || channels != self.meter_channels))
                {
                    let _ = self.apply_equalizer();
                }
            }
            "mute" => s.muted = c.property("mute").as_deref() == Some("yes"),
            _ => {
                let Some(value) = number::<f64>(c, key).filter(|n| n.is_finite()) else {
                    return;
                };
                match key {
                    "time-pos" => s.time = value.max(0.),
                    "duration" => s.duration = value.max(0.),
                    "volume" => s.volume = value,
                    "speed" => s.speed = value,
                    _ => unreachable!("unexpected property {key}"),
                }
            }
        }
    }

    fn fail(&mut self, message: String) {
        // A failed replacement must not leave the previous file playing invisibly.
        let error = match self.client.command(&["stop"]) {
            Ok(()) => message,
            Err(e) => format!("{message} · 无法停止播放 {e}"),
        };
        self.reset(Phase::Failed(error));
    }

    pub fn process(&mut self, commands: Vec<Command>) -> Option<Update> {
        let mut dirty = !commands.is_empty();
        let mut warning = None;
        for cmd in commands {
            let lifecycle = matches!(cmd, Command::Open(_) | Command::Stop);
            if lifecycle {
                warning = None;
            }
            if let Err(e) = self.execute(cmd) {
                if lifecycle {
                    self.fail(e)
                } else {
                    warning = Some(e)
                }
            }
        }
        while let Some(event) = self.client.next_event() {
            match event {
                Event::Started(id) => self.started = Some(id),
                Event::Loaded if self.requested.is_some() && self.started == self.requested => {
                    for key in [
                        "pause",
                        "duration",
                        "time-pos",
                        "volume",
                        "mute",
                        "speed",
                        "track-list",
                        "chapter-list",
                        "sid",
                        "aid",
                        "video-format",
                        "metadata",
                    ] {
                        self.refresh(key);
                    }
                    if self.eq_gains.is_some() && self.eq_applied_sr.is_none() {
                        let _ = self.apply_equalizer();
                    }
                    dirty = true;
                }
                Event::Failed(id, error) if Some(id) == self.requested => {
                    self.fail(error);
                    dirty = true;
                }
                Event::Changed(key)
                    if self.state.loaded() || matches!(key, "volume" | "mute" | "speed") =>
                {
                    self.refresh(key);
                    dirty = true;
                }
                Event::Overflow => {
                    self.fail("播放事件队列溢出，请重新打开视频".into());
                    dirty = true;
                }
                _ => {}
            }
        }
        if dirty && let Some(meter) = self.meter.as_mut() {
            if self.state.playing()
                && let Some(sr) = self.state.audio.as_ref().and_then(|a| a.sample_rate)
            {
                self.state.music = meter.sample(&self.client, self.state.time, sr);
            } else {
                self.state.music = Default::default();
            }
        }
        dirty.then(|| Update {
            state: self.state.clone(),
            warning,
        })
    }
}

fn has_archive_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "zip"
                    | "rar"
                    | "7z"
                    | "tar"
                    | "gz"
                    | "tgz"
                    | "bz2"
                    | "tbz2"
                    | "xz"
                    | "txz"
                    | "zst"
                    | "lz4"
                    | "cab"
                    | "iso"
                    | "lzh"
                    | "arj"
                    | "cbz"
                    | "cbr"
                    | "apk"
                    | "jar"
                    | "war"
                    | "ear"
                    | "epub"
                    | "docx"
                    | "xlsx"
                    | "pptx"
            )
        })
}

fn has_playlist_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "m3u" | "m3u8" | "pls" | "xspf" | "asx" | "cue" | "wpl"
            )
        })
}

fn has_archive_magic(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 265];
    let Ok(n) = file.read(&mut buf) else {
        return false;
    };
    let head = &buf[..n];
    head.starts_with(b"PK\x03\x04")
        || head.starts_with(b"PK\x05\x06")
        || head.starts_with(b"PK\x07\x08")
        || head.starts_with(b"Rar!\x1a\x07")
        || head.starts_with(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c])
        || head.starts_with(&[0x1f, 0x8b])
        || head.starts_with(b"BZh")
        || head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00])
        || head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || head.starts_with(b"MSCF")
        || (n >= 262 && &head[257..262] == b"ustar")
}

pub(super) fn is_stream_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "rtsp" | "rtmp" | "rtmps" | "mms"
    ) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return false;
    }
    let clean_path = rest.split(['?', '#']).next().unwrap_or("");
    !has_archive_extension(Path::new(clean_path))
}

pub(super) fn media_source(path: &Path) -> Result<&str, String> {
    if let Some(raw) = path.to_str()
        && is_stream_url(raw)
    {
        return Ok(raw);
    }
    local_file(path)
}

pub(super) fn local_file(path: &Path) -> Result<&str, String> {
    let meta = path.metadata().map_err(|e| format!("无法读取文件 · {e}"))?;
    if !meta.is_file() {
        return Err("请选择本地文件".into());
    }
    if has_archive_extension(path) || has_archive_magic(path) {
        return Err("不支持直接打开压缩包，请先解压后再播放".into());
    }
    if has_playlist_extension(path) {
        return Err("不支持直接打开播放列表文件，请选择视频或音频文件".into());
    }
    path.to_str()
        .ok_or_else(|| "文件路径无法转换为 UTF-8".into())
}

fn number<T: std::str::FromStr>(c: &Client, key: &str) -> Option<T> {
    c.property(key)?.parse().ok()
}

fn video_info(c: &Client) -> Option<VideoInfo> {
    Some(VideoInfo {
        width: number(c, "width")?,
        height: number(c, "height")?,
        codec: c.property("video-format")?.to_uppercase(),
        fps: number::<f64>(c, "container-fps").filter(|f| f.is_finite() && *f > 0.),
        decoder: c.property("hwdec-current"),
    })
}

fn is_album_art_only(c: &Client) -> bool {
    let count = number::<usize>(c, "track-list/count").unwrap_or(0);
    let mut saw_video = false;
    for i in 0..count {
        if c.property(&format!("track-list/{i}/type")).as_deref() != Some("video") {
            continue;
        }
        saw_video = true;
        if c.property(&format!("track-list/{i}/albumart")).as_deref() != Some("yes") {
            return false;
        }
    }
    saw_video
}

fn non_empty(val: Option<String>) -> Option<String> {
    val.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn audio_info(c: &Client) -> Option<AudioInfo> {
    let mut info = AudioInfo {
        title: non_empty(c.property("metadata/by-key/title")),
        artist: non_empty(c.property("metadata/by-key/artist"))
            .or_else(|| non_empty(c.property("metadata/by-key/album_artist"))),
        album: non_empty(c.property("metadata/by-key/album")),
        codec: non_empty(c.property("audio-codec-name")).map(|s| s.to_uppercase()),
        sample_rate: number::<u32>(c, "audio-params/samplerate").filter(|&r| r > 0),
        channels: number::<u8>(c, "audio-params/channel-count").filter(|&ch| ch > 0),
        bitrate: number::<f64>(c, "audio-bitrate")
            .filter(|b| b.is_finite() && *b > 0.)
            .map(|b| b.round() as u32),
        embedded_lyrics: None,
    };
    let mut plain_lyrics: Option<String> = None;
    let meta_count = number::<usize>(c, "metadata/list/count").unwrap_or(0).min(128);
    for i in 0..meta_count {
        let Some(key) = c.property(&format!("metadata/list/{i}/key")) else {
            continue;
        };
        let Some(val) = non_empty(c.property(&format!("metadata/list/{i}/value"))) else {
            continue;
        };
        let lower = key.to_ascii_lowercase();
        match lower.as_str() {
            "title" if info.title.is_none() => info.title = Some(val),
            "artist" | "album_artist" | "albumartist" if info.artist.is_none() => {
                info.artist = Some(val)
            }
            "album" if info.album.is_none() => info.album = Some(val),
            _ if lower.contains("lyric") || lower == "uslt" || lower == "sylt" => {
                if val.contains("[0") || val.contains("[1") || val.contains("[2") {
                    info.embedded_lyrics = Some(val);
                } else if plain_lyrics.is_none() {
                    plain_lyrics = Some(val);
                }
            }
            _ => {}
        }
    }
    if info.embedded_lyrics.is_none() {
        info.embedded_lyrics = plain_lyrics;
    }
    if info == AudioInfo::default() {
        None
    } else {
        Some(info)
    }
}

fn tracks(c: &Client) -> Arc<[Track]> {
    let count = number::<usize>(c, "track-list/count").unwrap_or(0);
    (0..count)
        .filter_map(|i| {
            let get = |key: &str| c.property(&format!("track-list/{i}/{key}"));
            let audio = match get("type").as_deref() {
                Some("audio") => true,
                Some("sub") => false,
                _ => return None,
            };
            let id = get("id")?.parse().ok()?;
            let kind = if audio { "音轨" } else { "字幕" };
            let title = get("title")
                .filter(|t| !t.is_empty())
                .or_else(|| get("lang"))
                .unwrap_or_else(|| format!("{kind} {id}"));
            Some(Track { id, title, audio })
        })
        .collect()
}

fn chapters(c: &Client) -> Arc<[Chapter]> {
    let count = number::<usize>(c, "chapter-list/count").unwrap_or(0);
    (0..count)
        .filter_map(|i| {
            let start = number(c, &format!("chapter-list/{i}/time"))?;
            let name = c
                .property(&format!("chapter-list/{i}/title"))
                .unwrap_or_else(|| format!("章节 {}", i + 1));
            Some(Chapter { name, start })
        })
        .collect()
}

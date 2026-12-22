//! Smart multi-layer lyrics recognition:
//! 1. Local sidecar `.lrc` (exact stem, `./Lyrics/`, `./歌词/`, and fuzzy sibling match; UTF-8 / UTF-16 / GBK)
//! 2. Embedded container lyrics (ID3v2 USLT/SYLT, Vorbis LYRICS, MP4 ©lyr via libmpv metadata)
//! 3. Local disk cache (`%LOCALAPPDATA%\KTP-Island\lyrics\`)
//! 4. Online automatic synced-lyrics lookup (LRCLIB over native WinHTTP, scored by title/artist/duration)

use ktp_core::AudioInfo;
use rune::Waker;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SongQuery {
    pub(crate) title: String,
    pub(crate) artist: Option<String>,
    pub(crate) album: Option<String>,
    pub(crate) duration: f64,
}

impl SongQuery {
    pub(crate) fn from_media(path: &Path, audio: Option<&AudioInfo>, duration: f64) -> Self {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名音频");
        let (parsed_artist, parsed_title) = parse_filename(stem);
        let tag_title = audio
            .and_then(|a| a.title.as_deref())
            .map(clean_title)
            .filter(|s| !s.is_empty());
        let tag_artist = audio
            .and_then(|a| a.artist.as_deref())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let tag_album = audio
            .and_then(|a| a.album.as_deref())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        Self {
            title: tag_title.unwrap_or(parsed_title),
            artist: tag_artist.or(parsed_artist),
            album: tag_album,
            duration,
        }
    }

    fn cache_key(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |h: &mut u64, s: &str| {
            for b in normalize_key(s).bytes() {
                *h ^= u64::from(b);
                *h = h.wrapping_mul(0x0100_0000_01b3);
            }
            *h ^= 0xff;
            *h = h.wrapping_mul(0x0100_0000_01b3);
        };
        mix(&mut h, &self.title);
        if let Some(a) = &self.artist {
            mix(&mut h, a);
        }
        format!("{h:016x}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LyricLine {
    pub(crate) time: f64,
    pub(crate) text: String,
    pub(crate) translation: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LyricSource {
    LocalFile,
    Embedded,
    Cache,
    Online,
}

#[derive(Clone, Debug)]
pub(crate) struct Lyrics {
    pub(crate) lines: Vec<LyricLine>,
    pub(crate) synced: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) source: LyricSource,
}

impl Lyrics {
    /// Include timed instrumental breaks so the full view can hold their position.
    pub(crate) fn position_at(&self, time: f64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        self.lines.partition_point(|line| line.time <= time + 0.08).checked_sub(1)
    }

    /// Returns the currently active synced lyric line at `time` (seconds).
    /// Returns `None` during intro / instrumental interludes (empty timestamp markers) or for unsynced lyrics.
    pub(crate) fn active_at(&self, time: f64) -> Option<(usize, &LyricLine)> {
        let i = self.position_at(time)?;
        let line = &self.lines[i];
        if line.text.trim().is_empty() {
            return None;
        }
        Some((i, line))
    }
}

struct Request {
    generation: u64,
    path: PathBuf,
    query: SongQuery,
    embedded: Option<String>,
    allow_online: bool,
}

struct Response {
    generation: u64,
    lyrics: Option<Lyrics>,
}

pub(crate) struct LyricsService {
    tx: Option<mpsc::Sender<Request>>,
    rx: Option<mpsc::Receiver<Response>>,
    pub(crate) current: Option<Lyrics>,
    pub(crate) query: Option<SongQuery>,
    pub(crate) loading: bool,
    generation: u64,
}

impl Default for LyricsService {
    fn default() -> Self {
        Self {
            tx: None,
            rx: None,
            current: None,
            query: None,
            loading: false,
            generation: 0,
        }
    }
}

impl LyricsService {
    pub(crate) fn load_sidecar(&mut self, lyrics: Lyrics) {
        // A pending metadata lookup must not replace a hand-picked file.
        self.generation = self.generation.wrapping_add(1);
        self.current = Some(lyrics);
        self.loading = false;
    }

    pub(crate) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.current = None;
        self.query = None;
        self.loading = false;
    }

    pub(crate) fn request(
        &mut self,
        path: &Path,
        audio: Option<&AudioInfo>,
        duration: f64,
        allow_online: bool,
        wake: Option<&Waker>,
    ) {
        let query = SongQuery::from_media(path, audio, duration);
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.query = Some(query.clone());
        let embedded = audio.and_then(|a| a.embedded_lyrics.clone());

        // Try instant synchronous local / embedded match first so UI shows lyrics on frame 0
        // without even waiting for a worker round-trip when a local file or tag exists.
        if let Some(local) = find_local_lrc(path, &query) {
            self.current = Some(local);
            self.loading = false;
            return;
        }
        if let Some(raw) = embedded.as_deref()
            && let Some(parsed) = parse_lrc(raw, LyricSource::Embedded)
        {
            self.current = Some(parsed);
            self.loading = false;
            return;
        }

        self.current = None;
        if cfg!(test) || cfg!(feature = "playback-test") || !allow_online {
            self.loading = false;
            return;
        }

        let Some(wake) = wake else {
            self.loading = false;
            return;
        };
        if self.tx.is_none() {
            let (req_tx, req_rx) = mpsc::channel::<Request>();
            let (res_tx, res_rx) = mpsc::channel::<Response>();
            let wake = wake.clone();
            if thread::Builder::new()
                .name("ktp-lyrics".into())
                .spawn(move || worker_loop(req_rx, res_tx, wake))
                .is_ok()
            {
                self.tx = Some(req_tx);
                self.rx = Some(res_rx);
            }
        }
        if let Some(tx) = &self.tx {
            self.loading = true;
            let _ = tx.send(Request {
                generation,
                path: path.to_path_buf(),
                query,
                embedded,
                allow_online,
            });
        }
    }

    pub(crate) fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else {
            return false;
        };
        let mut changed = false;
        while let Ok(res) = rx.try_recv() {
            if res.generation != self.generation {
                continue;
            }
            self.loading = false;
            self.current = res.lyrics;
            changed = true;
        }
        changed
    }
}

fn worker_loop(rx: mpsc::Receiver<Request>, tx: mpsc::Sender<Response>, wake: Waker) {
    while let Ok(mut req) = rx.recv() {
        // Coalesce rapid track skips: only resolve the latest song request.
        while let Ok(newer) = rx.try_recv() {
            req = newer;
        }
        let lyrics = resolve_background(&req);
        if tx
            .send(Response {
                generation: req.generation,
                lyrics,
            })
            .is_err()
        {
            break;
        }
        wake();
    }
}

fn resolve_background(req: &Request) -> Option<Lyrics> {
    if let Some(local) = find_local_lrc(&req.path, &req.query) {
        return Some(local);
    }
    if let Some(raw) = req.embedded.as_deref()
        && let Some(parsed) = parse_lrc(raw, LyricSource::Embedded)
    {
        return Some(parsed);
    }
    if let Some(cached) = read_cache(&req.query) {
        return Some(cached);
    }
    if req.allow_online
        && let Some((raw, parsed)) = fetch_online_lrclib(&req.query)
    {
        write_cache(&req.query, &raw);
        return Some(parsed);
    }
    None
}

fn cache_path(query: &SongQuery) -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("KTP-Island")
            .join("lyrics")
            .join(format!("{}.lrc", query.cache_key())),
    )
}

const MAX_LRC_BYTES: u64 = 2 * 1024 * 1024;

fn read_bounded_bytes(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let meta = fs::metadata(path).ok()?;
    if meta.len() > max_bytes {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(meta.len().min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .ok()?;
    (buf.len() as u64 <= max_bytes).then_some(buf)
}

fn read_cache(query: &SongQuery) -> Option<Lyrics> {
    let path = cache_path(query)?;
    let bytes = read_bounded_bytes(&path, MAX_LRC_BYTES)?;
    let text = decode_text_bytes(&bytes);
    parse_lrc(&text, LyricSource::Cache)
}

fn write_cache(query: &SongQuery, raw: &str) {
    let Some(path) = cache_path(query) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, raw.as_bytes());
}

fn clean_title(raw: &str) -> String {
    let mut s = raw.trim().to_owned();
    // Strip common quality / release suffix brackets at the end: [FLAC], (320k), [Hi-Res]
    loop {
        let trimmed = s.trim_end();
        let next = if let Some(open) = trimmed.rfind('[')
            && trimmed.ends_with(']')
            && open > 0
        {
            let tag = trimmed[open + 1..trimmed.len() - 1].to_ascii_lowercase();
            if is_noise_tag(&tag) {
                Some(trimmed[..open].trim_end().to_owned())
            } else {
                None
            }
        } else if let Some(open) = trimmed.rfind('(')
            && trimmed.ends_with(')')
            && open > 0
        {
            let tag = trimmed[open + 1..trimmed.len() - 1].to_ascii_lowercase();
            if is_noise_tag(&tag) {
                Some(trimmed[..open].trim_end().to_owned())
            } else {
                None
            }
        } else {
            None
        };
        match next {
            Some(v) if !v.is_empty() => s = v,
            _ => break,
        }
    }
    s
}

fn is_noise_tag(tag: &str) -> bool {
    matches!(
        tag.trim(),
        "flac"
            | "mp3"
            | "wav"
            | "alac"
            | "aac"
            | "hi-res"
            | "hires"
            | "lossless"
            | "无损"
            | "320k"
            | "320kbps"
            | "128k"
            | "hq"
            | "sq"
            | "official"
            | "official audio"
            | "official video"
            | "mv"
    ) || tag.contains("24bit")
        || tag.contains("16bit")
        || tag.contains("khz")
}

/// Parses filenames such as `03. 张震岳 - 爱我别走 [FLAC]` into `(Some("张震岳"), "爱我别走")`.
pub(crate) fn parse_filename(stem: &str) -> (Option<String>, String) {
    let cleaned = clean_title(stem);
    // Strip leading track numbers: "01. ", "03 - ", "02_", "12 "
    let without_track = strip_track_prefix(&cleaned);
    for sep in [" - ", " — ", " – ", "－"] {
        if let Some((left, right)) = without_track.split_once(sep) {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() {
                return (Some(l.to_owned()), clean_title(r));
            }
        }
    }
    (None, without_track.to_owned())
}

fn strip_track_prefix(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut digits = 0;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() && digits < 3 {
        digits += 1;
    }
    if digits == 0 || digits >= bytes.len() {
        return s;
    }
    let rest = &s[digits..];
    for delim in [". ", ".", " - ", "- ", "_", "、", " "] {
        if let Some(after) = rest.strip_prefix(delim) {
            let trimmed = after.trim_start();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    s
}

fn normalize_key(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn find_local_lrc(audio_path: &Path, query: &SongQuery) -> Option<Lyrics> {
    let dir = audio_path.parent()?;
    let stem = audio_path.file_stem()?.to_string_lossy();
    let mut candidates = Vec::new();
    for ext in ["lrc", "LRC", "eslrc", "txt"] {
        candidates.push(dir.join(format!("{stem}.{ext}")));
    }
    for sub in ["Lyrics", "lyrics", "歌词"] {
        let sub_dir = dir.join(sub);
        for ext in ["lrc", "LRC"] {
            candidates.push(sub_dir.join(format!("{stem}.{ext}")));
        }
    }
    for cand in candidates {
        if let Some(bytes) = read_bounded_bytes(&cand, MAX_LRC_BYTES) {
            let text = decode_text_bytes(&bytes);
            if let Some(parsed) = parse_lrc(&text, LyricSource::LocalFile) {
                return Some(parsed);
            }
        }
    }
    // Fuzzy match sibling `.lrc` files in the same folder by normalized title + optional artist.
    let title_key = normalize_key(&query.title);
    if title_key.chars().count() < 2 {
        return None;
    }
    let artist_key = query.artist.as_deref().map(normalize_key);
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(i32, PathBuf)> = None;
    for entry in entries.flatten() {
        let p = entry.path();
        let is_lrc = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lrc"));
        if !is_lrc {
            continue;
        }
        let Some(fstem) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let key = normalize_key(fstem);
        if !key.contains(&title_key) {
            continue;
        }
        let mut score = 10;
        if key == title_key {
            score += 5;
        }
        if let Some(ak) = &artist_key
            && !ak.is_empty()
            && key.contains(ak)
        {
            score += 10;
        }
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, p));
        }
    }
    let (_, matched) = best?;
    let bytes = read_bounded_bytes(&matched, MAX_LRC_BYTES)?;
    let text = decode_text_bytes(&bytes);
    parse_lrc(&text, LyricSource::LocalFile)
}

pub(crate) fn decode_text_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    #[cfg(windows)]
    if let Some(gbk) = decode_gbk_win32(bytes) {
        return gbk;
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
fn decode_gbk_win32(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > i32::MAX as usize {
        return None;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            multi_byte_str: *const u8,
            cb_multi_byte: i32,
            wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
    }
    const CP_GB18030: u32 = 54936;
    const CP_GBK: u32 = 936;
    for cp in [CP_GB18030, CP_GBK] {
        let len = unsafe {
            MultiByteToWideChar(
                cp,
                0,
                bytes.as_ptr(),
                bytes.len() as i32,
                std::ptr::null_mut(),
                0,
            )
        };
        if len <= 0 {
            continue;
        }
        let mut wide = vec![0u16; len as usize];
        let written = unsafe {
            MultiByteToWideChar(
                cp,
                0,
                bytes.as_ptr(),
                bytes.len() as i32,
                wide.as_mut_ptr(),
                len,
            )
        };
        if written > 0 {
            wide.truncate(written as usize);
            return Some(String::from_utf16_lossy(&wide));
        }
    }
    None
}

pub(crate) fn parse_lrc(raw: &str, source: LyricSource) -> Option<Lyrics> {
    let raw = raw.trim_start_matches('\u{feff}');
    let mut offset_secs = 0.0_f64;
    let mut entries: Vec<(f64, String)> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut rest = trimmed;
        let mut times = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close) = after_open.find(']') else {
                break;
            };
            let tag = &after_open[..close];
            if let Some(t) = parse_timestamp(tag) {
                times.push(t);
                rest = &after_open[close + 1..];
                continue;
            }
            if let Some(off) = tag
                .strip_prefix("offset:")
                .or_else(|| tag.strip_prefix("OFFSET:"))
                && let Ok(ms) = off.trim().parse::<f64>()
                && ms.is_finite()
            {
                offset_secs = (ms / 1000.0).clamp(-3600.0, 3600.0);
                rest = &after_open[close + 1..];
                continue;
            }
            // Metadata tags like [ar:...], [ti:...], [al:...], [by:...]
            if is_lrc_meta_tag(tag) {
                rest = "";
            }
            break;
        }
        if !times.is_empty() {
            let cleaned = strip_inline_timestamps(rest).trim().to_owned();
            for t in times {
                entries.push((t, cleaned.clone()));
            }
        } else if !rest.is_empty() {
            plain_lines.push(rest.to_owned());
        }
    }

    if !entries.is_empty() {
        for (t, _) in &mut entries {
            *t = (*t + offset_secs).max(0.0);
        }
        entries.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut lines: Vec<LyricLine> = Vec::with_capacity(entries.len());
        for (time, text) in entries {
            if let Some(last) = lines.last_mut()
                && (last.time - time).abs() < 0.05
            {
                if last.text.is_empty() {
                    last.text = text;
                } else if !text.is_empty() && last.text != text && last.translation.is_none() {
                    last.translation = Some(text);
                }
                continue;
            }
            lines.push(LyricLine {
                time,
                text,
                translation: None,
            });
        }
        normalize_bilingual_lines(&mut lines);
        if lines.iter().any(|l| !l.text.is_empty()) {
            return Some(Lyrics {
                lines,
                synced: true,
                source,
            });
        }
    }

    if !plain_lines.is_empty() {
        let lines = plain_lines
            .into_iter()
            .map(|text| LyricLine {
                time: 0.,
                text,
                translation: None,
            })
            .collect();
        return Some(Lyrics {
            lines,
            synced: false,
            source,
        });
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineScript {
    Han,
    Kana,
    Hangul,
    Latin,
    Other,
}

fn classify_script(text: &str) -> LineScript {
    let mut han = 0usize;
    let mut kana = 0usize;
    let mut hangul = 0usize;
    let mut latin = 0usize;
    for ch in text.chars() {
        match ch {
            '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => kana += 1,
            '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' => {
                hangul += 1;
            }
            '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' => {
                han += 1;
            }
            c if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) => latin += 1,
            _ => {}
        }
    }
    if hangul > 0 && hangul >= kana {
        LineScript::Hangul
    } else if kana > 0 {
        LineScript::Kana
    } else if han > 0 && han * 2 >= latin {
        LineScript::Han
    } else if latin > 0 {
        LineScript::Latin
    } else {
        LineScript::Other
    }
}

/// Normalizes real-world bilingual LRC quirks so `line.text` is ALWAYS the original lyric
/// (shown on top in the playback view and exclusively in the top Music Island) and
/// `line.translation` is ALWAYS the matching translation (shown underneath in the playback view):
/// 1. End-timestamp / shifted-by-1 bilingual LRCs (e.g. `[t0]Orig_0`, `[t1]Trans_0`, `[t1]Orig_1`,
///    `[t2]Trans_1`, `[t2]Orig_2`, `[t3]Trans_2`), where each translation shares the NEXT line's
///    timestamp and therefore lands above the wrong original line.
/// 2. Translation-before-original same-timestamp LRCs where a Chinese translation block precedes
///    a foreign-language original block at identical timestamps.
fn normalize_bilingual_lines(lines: &mut Vec<LyricLine>) {
    if lines.len() < 2 {
        return;
    }

    // Pass 1: Detect and repair off-by-one shifted bilingual runs.
    // A shifted run for translation script `trans_script` has:
    //   start:     unpaired non-T (Original_0)
    //   start+1..: paired (T, non-T) = (Translation_i, Original_{i+1})
    //   optional trailing unpaired T (Translation_last)
    // Require strong structural evidence across the song (>= 2 shifted pairs AND at least one
    // run with a trailing orphaned translation line, OR >= 3 shifted pairs anchored by a leading
    // unpaired original line) so normal unshifted bilingual LRCs are never distorted.
    let mut best_trans_script: Option<LineScript> = None;
    let mut best_score = 0usize;
    for candidate in [
        LineScript::Han,
        LineScript::Latin,
        LineScript::Kana,
        LineScript::Hangul,
    ] {
        let mut shifted_pairs = 0usize;
        let mut trailing_orphans = 0usize;
        let mut leading_anchors = 0usize;
        let mut i = 0;
        while i < lines.len() {
            let is_unpaired_orig = lines[i].translation.is_none()
                && !lines[i].text.is_empty()
                && !matches!(classify_script(&lines[i].text), s if s == candidate || s == LineScript::Other);
            if is_unpaired_orig && i + 1 < lines.len() {
                let mut j = i + 1;
                let mut run_pairs = 0usize;
                while j < lines.len() {
                    if let Some(sub) = lines[j].translation.as_deref()
                        && classify_script(&lines[j].text) == candidate
                        && !matches!(classify_script(sub), s if s == candidate || s == LineScript::Other)
                    {
                        run_pairs += 1;
                        j += 1;
                    } else {
                        break;
                    }
                }
                if run_pairs > 0 {
                    shifted_pairs += run_pairs;
                    leading_anchors += 1;
                    if j < lines.len()
                        && lines[j].translation.is_none()
                        && classify_script(&lines[j].text) == candidate
                    {
                        trailing_orphans += 1;
                        j += 1;
                    }
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
        let valid = (shifted_pairs >= 2 && trailing_orphans >= 1)
            || (shifted_pairs >= 3 && leading_anchors >= 1 && trailing_orphans >= 1);
        if valid && shifted_pairs > best_score {
            best_score = shifted_pairs;
            best_trans_script = Some(candidate);
        }
    }

    if let Some(trans_script) = best_trans_script {
        let mut out: Vec<LyricLine> = Vec::with_capacity(lines.len());
        let mut i = 0;
        while i < lines.len() {
            let is_unpaired_orig = lines[i].translation.is_none()
                && !lines[i].text.is_empty()
                && !matches!(classify_script(&lines[i].text), s if s == trans_script || s == LineScript::Other);
            if is_unpaired_orig && i + 1 < lines.len() {
                let mut j = i + 1;
                while j < lines.len() {
                    if let Some(sub) = lines[j].translation.as_deref()
                        && classify_script(&lines[j].text) == trans_script
                        && !matches!(classify_script(sub), s if s == trans_script || s == LineScript::Other)
                    {
                        j += 1;
                    } else {
                        break;
                    }
                }
                if j > i + 1 {
                    let has_trailing_orphan = j < lines.len()
                        && lines[j].translation.is_none()
                        && classify_script(&lines[j].text) == trans_script;
                    let mut carry_orig = lines[i].text.clone();
                    let mut carry_time = lines[i].time;
                    for item in &lines[i + 1..j] {
                        out.push(LyricLine {
                            time: carry_time,
                            text: carry_orig,
                            translation: Some(item.text.clone()),
                        });
                        carry_time = item.time;
                        carry_orig = item.translation.clone().unwrap_or_default();
                    }
                    if has_trailing_orphan {
                        out.push(LyricLine {
                            time: carry_time,
                            text: carry_orig,
                            translation: Some(lines[j].text.clone()),
                        });
                        i = j + 1;
                    } else {
                        out.push(LyricLine {
                            time: carry_time,
                            text: carry_orig,
                            translation: None,
                        });
                        i = j;
                    }
                    continue;
                }
            }
            out.push(lines[i].clone());
            i += 1;
        }
        *lines = out;
        return;
    }

    // Pass 2: Unshifted but reversed bilingual LRCs where Chinese translation was placed
    // before the foreign-language original at the exact same timestamp.
    // Only trigger when ALL cross-script pairs are (Han, Foreign) and unpaired lines in the
    // song are predominantly Foreign (so Chinese songs with English translations stay untouched).
    let mut han_first_pairs = 0usize;
    let mut foreign_first_pairs = 0usize;
    let mut unpaired_han = 0usize;
    let mut unpaired_foreign = 0usize;
    for line in lines.iter() {
        let s0 = classify_script(&line.text);
        if let Some(sub) = line.translation.as_deref() {
            let s1 = classify_script(sub);
            if s0 == LineScript::Han && !matches!(s1, LineScript::Han | LineScript::Other) {
                han_first_pairs += 1;
            } else if !matches!(s0, LineScript::Han | LineScript::Other) && s1 == LineScript::Han {
                foreign_first_pairs += 1;
            }
        } else if s0 == LineScript::Han {
            unpaired_han += 1;
        } else if s0 != LineScript::Other {
            unpaired_foreign += 1;
        }
    }
    if han_first_pairs >= 2
        && foreign_first_pairs == 0
        && unpaired_foreign > unpaired_han.saturating_mul(2)
    {
        for line in lines.iter_mut() {
            if let Some(sub) = line.translation.as_mut() {
                let s0 = classify_script(&line.text);
                let s1 = classify_script(sub);
                if s0 == LineScript::Han && !matches!(s1, LineScript::Han | LineScript::Other) {
                    std::mem::swap(&mut line.text, sub);
                }
            }
        }
    }
}

fn is_lrc_meta_tag(tag: &str) -> bool {
    let Some((k, _)) = tag.split_once(':') else {
        return false;
    };
    matches!(
        k.trim().to_ascii_lowercase().as_str(),
        "ar" | "ti" | "al" | "au" | "by" | "length" | "re" | "ve" | "tool" | "id" | "hash"
    )
}

fn parse_timestamp(tag: &str) -> Option<f64> {
    let (min_s, rest) = tag.trim().split_once(':')?;
    let mins: f64 = min_s.parse().ok()?;
    if mins < 0. || !mins.is_finite() {
        return None;
    }
    let secs: f64 = if let Some((s, frac)) = rest.split_once('.').or_else(|| rest.split_once(':')) {
        let whole: f64 = s.parse().ok()?;
        let frac_val: f64 = frac.parse().ok()?;
        let denom = match frac.len() {
            1 => 10.0,
            2 => 100.0,
            3 => 1000.0,
            _ => 10f64.powi(frac.len().min(6) as i32),
        };
        whole + frac_val / denom
    } else {
        rest.parse().ok()?
    };
    if secs < 0. || !secs.is_finite() {
        return None;
    }
    Some(mins * 60.0 + secs)
}

/// Removes enhanced LRC inline word timestamps such as `<00:12.34>`.
fn strip_inline_timestamps(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('>')
            && parse_timestamp(&after[..close]).is_some()
        {
            rest = &after[close + 1..];
        } else {
            out.push('<');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

// ---------- Online Smart Lyrics Lookup (LRCLIB via native WinHTTP) ----------

fn fetch_online_lrclib(query: &SongQuery) -> Option<(String, Lyrics)> {
    if query.title.trim().is_empty() {
        return None;
    }
    // 1. Exact lookup when we have artist & duration.
    if let Some(artist) = &query.artist
        && !artist.is_empty()
    {
        let mut path = format!(
            "/api/get?track_name={}&artist_name={}",
            url_encode(&query.title),
            url_encode(artist),
        );
        if let Some(album) = &query.album
            && !album.is_empty()
        {
            path.push_str("&album_name=");
            path.push_str(&url_encode(album));
        }
        if query.duration >= 10. {
            path.push_str(&format!("&duration={}", query.duration.round() as u32));
        }
        if let Some(body) = https_get_lrclib(&path)
            && let Some(hit) = parse_lrclib_object(&body)
            && let Some(raw) = hit.synced.or(hit.plain)
            && let Some(parsed) = parse_lrc(&raw, LyricSource::Online)
            && parsed.synced
        {
            return Some((raw, parsed));
        }
    }

    // 2. Smart search fallback (handles missing artist, alternate album names, live/remaster tags).
    let q = match &query.artist {
        Some(artist) if !artist.is_empty() => format!("{} {}", query.title, artist),
        _ => query.title.clone(),
    };
    let search_path = format!("/api/search?q={}", url_encode(&q));
    let body = https_get_lrclib(&search_path)?;
    pick_best_lrclib_search(&body, query)
}

#[derive(Debug)]
struct LrcLibHit {
    track: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<f64>,
    synced: Option<String>,
    plain: Option<String>,
}

fn pick_best_lrclib_search(json_array: &str, query: &SongQuery) -> Option<(String, Lyrics)> {
    let title_key = normalize_key(&query.title);
    let artist_key = query.artist.as_deref().map(normalize_key);
    let album_key = query.album.as_deref().map(normalize_key);

    let mut best: Option<(i32, String, Lyrics)> = None;
    for obj in split_json_objects(json_array) {
        let Some(hit) = parse_lrclib_object(obj) else {
            continue;
        };
        let (is_synced, raw) = match (hit.synced, hit.plain) {
            (Some(s), _) if !s.trim().is_empty() => (true, s),
            (_, Some(p)) if !p.trim().is_empty() => (false, p),
            _ => continue,
        };
        let Some(parsed) = parse_lrc(&raw, LyricSource::Online) else {
            continue;
        };
        let mut score = if is_synced && parsed.synced { 100 } else { 20 };
        if let Some(t) = &hit.track {
            let tk = normalize_key(t);
            if tk == title_key {
                score += 40;
            } else if tk.contains(&title_key) || title_key.contains(&tk) {
                score += 20;
            }
        }
        if let (Some(want_a), Some(got_a)) = (&artist_key, &hit.artist) {
            let ak = normalize_key(got_a);
            if !want_a.is_empty() && (ak == *want_a || ak.contains(want_a) || want_a.contains(&ak)) {
                score += 35;
            }
        }
        if let (Some(want_al), Some(got_al)) = (&album_key, &hit.album) {
            let alk = normalize_key(got_al);
            if !want_al.is_empty()
                && (alk == *want_al || alk.contains(want_al) || want_al.contains(&alk))
            {
                score += 15;
            }
        }
        if query.duration >= 10.
            && let Some(d) = hit.duration
        {
            let diff = (d - query.duration).abs();
            if diff <= 3.0 {
                score += 30;
            } else if diff <= 8.0 {
                score += 15;
            } else if diff > 30.0 {
                score -= 25;
            }
        }
        if best.as_ref().is_none_or(|(s, _, _)| score > *s) {
            best = Some((score, raw, parsed));
        }
    }
    best.map(|(_, raw, parsed)| (raw, parsed))
}

fn parse_lrclib_object(obj: &str) -> Option<LrcLibHit> {
    let synced = json_string_field(obj, "syncedLyrics");
    let plain = json_string_field(obj, "plainLyrics");
    if synced.is_none() && plain.is_none() {
        return None;
    }
    Some(LrcLibHit {
        track: json_string_field(obj, "trackName"),
        artist: json_string_field(obj, "artistName"),
        album: json_string_field(obj, "albumName"),
        duration: json_number_field(obj, "duration"),
        synced,
        plain,
    })
}

fn split_json_objects(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let mut start = None;
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0
                        && let Some(s) = start.take()
                    {
                        out.push(&raw[s..=i]);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn find_json_field_value<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let bytes = obj.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' && obj[i..].starts_with(&needle) {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                return Some(&obj[j..]);
            }
        }
        if b == b'"' {
            in_str = true;
        }
        i += 1;
    }
    None
}

fn json_number_field(obj: &str, key: &str) -> Option<f64> {
    let rest = find_json_field_value(obj, key)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+' && c != 'e' && c != 'E')
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

fn json_string_field(obj: &str, key: &str) -> Option<String> {
    let rest = find_json_field_value(obj, key)?;
    if rest.starts_with("null") {
        return None;
    }
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000c}'),
                'u' => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        hex.push(chars.next()?);
                    }
                    let code = u16::from_str_radix(&hex, 16).ok()?;
                    if (0xd800..=0xdbff).contains(&code) {
                        // Surrogate pair
                        if chars.next() == Some('\\') && chars.next() == Some('u') {
                            let mut low_hex = String::with_capacity(4);
                            for _ in 0..4 {
                                low_hex.push(chars.next()?);
                            }
                            let low = u16::from_str_radix(&low_hex, 16).ok()?;
                            let combined =
                                0x10000 + (((u32::from(code) - 0xd800) << 10) | (u32::from(low) - 0xdc00));
                            if let Some(ch) = char::from_u32(combined) {
                                out.push(ch);
                            }
                        }
                    } else if let Some(ch) = char::from_u32(u32::from(code)) {
                        out.push(ch);
                    }
                }
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(windows)]
fn https_get_lrclib(path_and_query: &str) -> Option<String> {
    use std::ffi::c_void;
    type HInternet = *mut c_void;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access_type: u32,
            proxy: *const u16,
            proxy_bypass: *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            handle: HInternet,
            resolve: i32,
            connect: i32,
            send: i32,
            receive: i32,
        ) -> i32;
        fn WinHttpConnect(
            session: HInternet,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            connect: HInternet,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept_types: *const *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSendRequest(
            request: HInternet,
            headers: *const u16,
            headers_len: u32,
            optional: *const c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: HInternet, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: HInternet,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(request: HInternet, size: *mut u32) -> i32;
        fn WinHttpReadData(
            request: HInternet,
            buffer: *mut u8,
            to_read: u32,
            read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: HInternet) -> i32;
    }

    struct HandleGuard(HInternet);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide("PlayerLand/0.1 (https://github.com/player-land)");
    let host = wide("lrclib.net");
    let verb = wide("GET");
    let object = wide(path_and_query);
    let headers = wide("Accept: application/json\r\n");

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _s = HandleGuard(session);
        WinHttpSetTimeouts(session, 3000, 3500, 3500, 4500);

        let connect = WinHttpConnect(session, host.as_ptr(), 443, 0);
        if connect.is_null() {
            return None;
        }
        let _c = HandleGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return None;
        }
        let _r = HandleGuard(request);

        if WinHttpSendRequest(
            request,
            headers.as_ptr(),
            u32::MAX,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            return None;
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail) == 0 || avail == 0 {
                break;
            }
            if body.len() + avail as usize > 512 * 1024 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(request, chunk.as_mut_ptr(), avail, &mut read) == 0 || read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
        String::from_utf8(body).ok()
    }
}

#[cfg(not(windows))]
fn https_get_lrclib(_path_and_query: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_parser_extracts_artist_and_clean_title() {
        let (artist, title) = parse_filename("03. 张震岳 - 爱我别走 [FLAC]");
        assert_eq!(artist.as_deref(), Some("张震岳"));
        assert_eq!(title, "爱我别走");

        let (a2, t2) = parse_filename("01_秘密基地 (320k)");
        assert_eq!(a2, None);
        assert_eq!(t2, "秘密基地");
    }

    #[test]
    fn lrc_parser_supports_multi_timestamps_offset_bilingual_and_interludes() {
        let raw = "\u{feff}[ti:爱我别走]\n[ar:张震岳]\n[offset:0]\n[00:18.50]我到了这个时候还是一样\n[00:24.00]<00:24.00>夜里的寂寞<00:26.10>容易叫人悲伤\n[00:35.00]\n[00:52.00][02:10.00]爱我别走 如果你说\n[00:52.00]Love me, don't go\n";
        let lyrics = parse_lrc(raw, LyricSource::LocalFile).unwrap();
        assert!(lyrics.synced);
        assert!(lyrics.active_at(5.0).is_none());
        assert_eq!(
            lyrics.active_at(19.0).unwrap().1.text,
            "我到了这个时候还是一样"
        );
        assert_eq!(
            lyrics.active_at(25.0).unwrap().1.text,
            "夜里的寂寞容易叫人悲伤"
        );
        // Empty timestamp marker clears lyric during instrumental interlude.
        assert!(lyrics.active_at(40.0).is_none());
        let (_, chorus) = lyrics.active_at(53.0).unwrap();
        assert_eq!(chorus.text, "爱我别走 如果你说");
        assert_eq!(chorus.translation.as_deref(), Some("Love me, don't go"));
        assert_eq!(lyrics.active_at(131.0).unwrap().1.text, "爱我别走 如果你说");
    }

    #[test]
    fn local_lrc_discovery_matches_exact_and_fuzzy_siblings() {
        let dir = std::env::temp_dir().join(format!("ktp-lyrics-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let song = dir.join("03. 爱我别走.flac");
        fs::write(&song, b"").unwrap();
        fs::write(
            dir.join("张震岳 - 爱我别走.lrc"),
            "[00:10.00]我到了这个时候还是一样\n",
        )
        .unwrap();
        let query = SongQuery {
            title: "爱我别走".into(),
            artist: Some("张震岳".into()),
            album: Some("秘密基地".into()),
            duration: 284.,
        };
        let found = find_local_lrc(&song, &query).unwrap();
        assert_eq!(found.source, LyricSource::LocalFile);
        assert_eq!(
            found.active_at(12.0).unwrap().1.text,
            "我到了这个时候还是一样"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lrclib_json_parser_picks_best_synced_candidate() {
        let json = r#"[
            {"trackName":"爱我别走 (Live)","artistName":"张震岳","duration":310.0,"plainLyrics":"plain only"},
            {"trackName":"\u7231\u6211\u522b\u8d70","artistName":"\u5f20\u9707\u5cb3","albumName":"\u79d8\u5bc6\u57fa\u5730","duration":284.0,"syncedLyrics":"[00:18.50]\u6211\u5230\u4e86\u8fd9\u4e2a\u65f6\u5019\u8fd8\u662f\u4e00\u6837\n[00:52.00]\u7231\u6211\u522b\u8d70"}
        ]"#;
        let query = SongQuery {
            title: "爱我别走".into(),
            artist: Some("张震岳".into()),
            album: Some("秘密基地".into()),
            duration: 284.0,
        };
        let (_, lyrics) = pick_best_lrclib_search(json, &query).unwrap();
        assert!(lyrics.synced);
        assert_eq!(lyrics.active_at(53.0).unwrap().1.text, "爱我别走");
    }

    #[test]
    fn stress_hostile_lrc_json_and_oversized_files_never_panic_or_corrupt() {
        // 1. NaN / Inf offsets must not collapse timestamps to 0 or Inf.
        let nan_lrc = "[offset:NaN]\n[00:10.00]第一句\n[00:25.00]第二句\n";
        let l1 = parse_lrc(nan_lrc, LyricSource::LocalFile).unwrap();
        assert_eq!(l1.active_at(12.0).unwrap().1.text, "第一句");
        assert_eq!(l1.active_at(26.0).unwrap().1.text, "第二句");

        let inf_lrc = "[offset:inf]\n[00:10.00]正常句\n";
        let l2 = parse_lrc(inf_lrc, LyricSource::LocalFile).unwrap();
        assert_eq!(l2.active_at(11.0).unwrap().1.text, "正常句");

        // 2. Massive 5,000-line synced LRC parses and binary-searches cleanly.
        let mut big = String::with_capacity(180_000);
        for i in 0..5000 {
            let mins = i / 60;
            let secs = i % 60;
            big.push_str(&format!("[{mins:02}:{secs:02}.50]Line {i} 歌词测试\n"));
        }
        let parsed = parse_lrc(&big, LyricSource::LocalFile).unwrap();
        assert_eq!(parsed.lines.len(), 5000);
        assert_eq!(parsed.active_at(125.7).unwrap().1.text, "Line 125 歌词测试");

        // 3. Malformed stray closing braces in external JSON must not underflow depth.
        let malformed = "}}}}{{\"trackName\":\"OK\",\"duration\":120,\"syncedLyrics\":\"[00:05.00]Hello\"}}}}";
        let objs = split_json_objects(malformed);
        assert_eq!(objs.len(), 1);
        assert!(parse_lrclib_object(objs[0]).is_some());

        // 4. Oversized > 2 MB .lrc file is rejected cleanly without OOM.
        let big_file = std::env::temp_dir().join(format!("ktp-oversize-{}.lrc", std::process::id()));
        fs::write(&big_file, vec![b'A'; (MAX_LRC_BYTES as usize) + 4096]).unwrap();
        assert!(read_bounded_bytes(&big_file, MAX_LRC_BYTES).is_none());
        let _ = fs::remove_file(&big_file);
    }

    #[test]
    fn bilingual_shifted_lrc_realigns_original_above_translation() {
        let raw = "\
[00:15.00]APT APT
[00:15.00]Uh uh huh uh huh
[00:19.00]Kissy face kissy face
[00:21.50]嘟嘴示吻，亲亲表情
[00:21.50]Sent to your phone but
[00:24.00]虽然发到了你的手机
[00:24.00]I'm trying to kiss your lips for real
[00:26.50]但我想献上真实一吻
[00:26.50]Red hearts red hearts
[00:29.00]红色爱心，红色爱心
";
        let lyrics = parse_lrc(raw, LyricSource::Embedded).unwrap();
        assert_eq!(lyrics.lines.len(), 5);
        assert_eq!(lyrics.lines[0].text, "APT APT");
        assert_eq!(lyrics.lines[0].translation.as_deref(), Some("Uh uh huh uh huh"));

        assert_eq!(lyrics.lines[1].text, "Kissy face kissy face");
        assert_eq!(lyrics.lines[1].translation.as_deref(), Some("嘟嘴示吻，亲亲表情"));
        assert!((lyrics.lines[1].time - 19.0).abs() < 1e-3);

        assert_eq!(lyrics.lines[2].text, "Sent to your phone but");
        assert_eq!(lyrics.lines[2].translation.as_deref(), Some("虽然发到了你的手机"));
        assert!((lyrics.lines[2].time - 21.5).abs() < 1e-3);

        assert_eq!(lyrics.lines[3].text, "I'm trying to kiss your lips for real");
        assert_eq!(lyrics.lines[3].translation.as_deref(), Some("但我想献上真实一吻"));

        assert_eq!(lyrics.lines[4].text, "Red hearts red hearts");
        assert_eq!(lyrics.lines[4].translation.as_deref(), Some("红色爱心，红色爱心"));

        // Top Music Island uses `active_at(t).1.text`, so it must receive ONLY the original lyric.
        let (_, active) = lyrics.active_at(22.0).unwrap();
        assert_eq!(active.text, "Sent to your phone but");
    }

    #[test]
    fn bilingual_reversed_same_timestamp_swaps_original_above_translation() {
        let raw = "\
[00:10.00]APT APT
[00:12.00]Uh uh huh uh huh
[00:15.00]Yeah yeah
[00:19.00]嘟嘴示吻，亲亲表情
[00:19.00]Kissy face kissy face
[00:21.50]虽然发到了你的手机
[00:21.50]Sent to your phone but
";
        let lyrics = parse_lrc(raw, LyricSource::LocalFile).unwrap();
        let (_, l1) = lyrics.active_at(19.5).unwrap();
        assert_eq!(l1.text, "Kissy face kissy face");
        assert_eq!(l1.translation.as_deref(), Some("嘟嘴示吻，亲亲表情"));
        let (_, l2) = lyrics.active_at(22.0).unwrap();
        assert_eq!(l2.text, "Sent to your phone but");
        assert_eq!(l2.translation.as_deref(), Some("虽然发到了你的手机"));
    }
}

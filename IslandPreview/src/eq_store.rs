//! Managed Equalizer preset pool, multi-format importer (Player Land JSON, AutoEQ /
//! EqualizerAPO GraphicEQ & ParametricEQ, AI text / CSV, GitHub URLs), exporter, and
//! per-playlist / per-file scoped EQ persistence.
use crate::settings::{EqPreset, EqualizerSettings};
use rune::Waker;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::{fs, io};

const MAX_FILE_OVERRIDES: usize = 400;
const MAX_PLAYLIST_OVERRIDES: usize = 200;
const MAX_PRESETS: usize = 128;
pub const MAX_IMPORT_BYTES: u64 = 512 * 1024;
const MAX_JSON_DEPTH: usize = 64;

/// Reads a UTF-8 text file with a strict upper size bound to prevent OOM / UI freezes.
pub fn read_bounded_text(path: &Path, max_bytes: u64) -> Result<String, String> {
    use std::io::Read;
    let meta = fs::metadata(path).map_err(|e| format!("无法读取文件信息 · {e}"))?;
    if meta.len() > max_bytes {
        return Err(format!("文件体积过大（超过 {} KB）", max_bytes / 1024));
    }
    let file = fs::File::open(path).map_err(|e| format!("无法打开文件 · {e}"))?;
    let mut buf = Vec::with_capacity(meta.len().min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取文件内容失败 · {e}"))?;
    if buf.len() as u64 > max_bytes {
        return Err(format!("文件体积过大（超过 {} KB）", max_bytes / 1024));
    }
    String::from_utf8(buf).map_err(|_| "文件不是有效的 UTF-8 文本".into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EqPresetSource {
    BuiltIn,
    User,
    Imported(String),
}

impl EqPresetSource {
    pub fn badge(&self) -> Option<&str> {
        match self {
            Self::BuiltIn => None,
            Self::User => Some("自定义"),
            Self::Imported(tag) => Some(tag.as_str()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EqPresetEntry {
    pub id: String,
    pub name: String,
    pub bands: [i8; ktp_core::EQ_BANDS],
    pub source: EqPresetSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EqTarget {
    Global(crate::settings::EqScope),
    Playlist(String),
    File { key: String, label: String, audio: bool },
}

impl EqTarget {
    pub fn badge_text(&self) -> String {
        match self {
            Self::Global(crate::settings::EqScope::Audio) => "音乐全局".into(),
            Self::Global(crate::settings::EqScope::Video) => "视频全局".into(),
            Self::Playlist(name) => format!("列表 · {name}"),
            Self::File { label, audio, .. } => {
                if *audio {
                    format!("单曲 · {label}")
                } else {
                    format!("单视频 · {label}")
                }
            }
        }
    }

    pub fn panel_title(&self) -> &'static str {
        match self {
            Self::Global(scope) => scope.panel_title(),
            Self::Playlist(_) => "列表均衡器",
            Self::File { audio: true, .. } => "单曲均衡器",
            Self::File { audio: false, .. } => "视频均衡器",
        }
    }
}

pub struct EqStore {
    pub presets: Vec<EqPresetEntry>,
    pub playlist_eq: Vec<(String, EqualizerSettings)>,
    pub file_eq: Vec<(String, EqualizerSettings)>,
    next_id: u64,
    pending_import: Arc<Mutex<Option<Result<ImportedBatch, String>>>>,
    pub importing: bool,
}

pub struct ImportedBatch {
    pub entries: Vec<EqPresetEntry>,
    pub origin: String,
}

impl Default for EqStore {
    fn default() -> Self {
        Self {
            presets: default_builtin_presets(),
            playlist_eq: Vec::new(),
            file_eq: Vec::new(),
            next_id: 1,
            pending_import: Arc::new(Mutex::new(None)),
            importing: false,
        }
    }
}

pub fn default_builtin_presets() -> Vec<EqPresetEntry> {
    EqPreset::ALL
        .into_iter()
        .filter(|&p| p != EqPreset::Custom)
        .map(|p| EqPresetEntry {
            id: format!("builtin-{}", format!("{p:?}").to_ascii_lowercase()),
            name: p.label().to_owned(),
            bands: p.half_db_bands(),
            source: EqPresetSource::BuiltIn,
        })
        .collect()
}

impl EqStore {
    fn storage_path() -> io::Result<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("找不到本地应用数据目录"))?;
        Ok(PathBuf::from(base).join("KTP-Island").join("eq_store.json"))
    }

    pub fn initial() -> Self {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return Self::default();
        }
        match Self::storage_path().and_then(|p| Self::read(&p)) {
            Ok(store) => store,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                eprintln!("读取均衡器预设库失败，使用默认预设：{e}");
                Self::default()
            }
        }
    }

    pub fn save(&self) -> io::Result<()> {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return Ok(());
        }
        self.write(&Self::storage_path()?)
    }

    pub fn has_missing_or_modified_builtins(&self) -> bool {
        for b in default_builtin_presets() {
            match self.presets.iter().find(|p| p.id == b.id) {
                Some(cur) if cur.name == b.name && cur.bands == b.bands => {}
                _ => return true,
            }
        }
        false
    }

    pub fn restore_builtins(&mut self) {
        let defaults = default_builtin_presets();
        let custom_only: Vec<EqPresetEntry> = self
            .presets
            .drain(..)
            .filter(|p| !defaults.iter().any(|b| b.id == p.id))
            .collect();
        self.presets = defaults;
        self.presets.extend(custom_only);
    }

    pub fn matching_preset(&self, bands: [i8; ktp_core::EQ_BANDS]) -> Option<&EqPresetEntry> {
        self.presets.iter().find(|p| p.bands == bands)
    }

    pub fn save_custom_preset(
        &mut self,
        raw_name: &str,
        bands: [i8; ktp_core::EQ_BANDS],
    ) -> Result<String, &'static str> {
        let name = raw_name.trim();
        if name.is_empty() {
            return Err("请输入预设名称");
        }
        if let Some(existing) = self
            .presets
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(name))
        {
            existing.name = name.to_owned();
            existing.bands = bands;
            return Ok(existing.id.clone());
        }
        let id = self.alloc_id("user");
        self.presets.push(EqPresetEntry {
            id: id.clone(),
            name: name.to_owned(),
            bands,
            source: EqPresetSource::User,
        });
        Ok(id)
    }

    pub fn delete_preset(&mut self, id: &str) -> bool {
        let before = self.presets.len();
        self.presets.retain(|p| p.id != id);
        self.presets.len() != before
    }

    pub fn merge_imported(&mut self, incoming: Vec<EqPresetEntry>) -> usize {
        let mut count = 0usize;
        for mut entry in incoming {
            if let Some(existing) = self
                .presets
                .iter_mut()
                .find(|p| p.name.eq_ignore_ascii_case(&entry.name))
            {
                existing.bands = entry.bands;
                existing.source = entry.source;
            } else {
                entry.id = self.alloc_id("imp");
                self.presets.push(entry);
            }
            count += 1;
        }
        count
    }

    pub fn playlist_get(&self, name: &str) -> Option<EqualizerSettings> {
        self.playlist_eq
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| *v)
    }

    pub fn playlist_set(&mut self, name: &str, eq: EqualizerSettings) {
        if let Some(slot) = self
            .playlist_eq
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
        {
            slot.1 = eq;
        } else {
            self.playlist_eq.push((name.to_owned(), eq));
        }
    }

    pub fn file_get(&self, key: &str) -> Option<EqualizerSettings> {
        self.file_eq
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| *v)
    }

    pub fn file_set(&mut self, key: &str, eq: EqualizerSettings) {
        if let Some(pos) = self
            .file_eq
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            self.file_eq.remove(pos);
        }
        self.file_eq.insert(0, (key.to_owned(), eq));
        self.file_eq.truncate(MAX_FILE_OVERRIDES);
    }

    pub fn clear_scoped_overrides(&mut self) {
        self.playlist_eq.clear();
        self.file_eq.clear();
    }

    pub fn start_url_import(&mut self, raw_url: String, wake: Option<Waker>) -> Result<(), String> {
        let normalized = normalize_import_url(&raw_url)?;
        let default_name = url_fallback_name(&normalized);
        let origin = if normalized.contains("githubusercontent.com") || raw_url.contains("github.com") {
            "GitHub".to_owned()
        } else {
            "在线导入".to_owned()
        };
        let slot = Arc::clone(&self.pending_import);
        if let Ok(mut guard) = slot.lock() {
            *guard = None;
        }
        self.importing = true;
        let _ = std::thread::Builder::new()
            .name("eq-import".into())
            .spawn(move || {
                let res = fetch_url_text(&normalized).and_then(|body| {
                    let entries = parse_presets_text(&body, &default_name, &origin)?;
                    Ok(ImportedBatch { entries, origin })
                });
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(res);
                }
                if let Some(w) = wake {
                    w();
                }
            });
        Ok(())
    }

    pub fn take_import_result(&mut self) -> Option<Result<ImportedBatch, String>> {
        let out = self
            .pending_import
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        if out.is_some() {
            self.importing = false;
        }
        out
    }

    fn alloc_id(&mut self, prefix: &str) -> String {
        loop {
            let candidate = format!("{prefix}-{}", self.next_id);
            self.next_id += 1;
            if !self.presets.iter().any(|p| p.id == candidate) {
                return candidate;
            }
        }
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::from("{\n  \"format\": \"player-land-eq-store\",\n  \"version\": 1,\n  \"presets\": [\n");
        for (i, p) in self.presets.iter().enumerate() {
            let comma = if i + 1 < self.presets.len() { "," } else { "" };
            let (kind, tag) = match &p.source {
                EqPresetSource::BuiltIn => ("builtin", ""),
                EqPresetSource::User => ("user", ""),
                EqPresetSource::Imported(s) => ("imported", s.as_str()),
            };
            out.push_str(&format!(
                "    {{\"id\": {}, \"name\": {}, \"source\": {}, \"tag\": {}, \"bands\": [{}]}}{comma}\n",
                json_quote(&p.id),
                json_quote(&p.name),
                json_quote(kind),
                json_quote(tag),
                format_db_array(p.bands),
            ));
        }
        out.push_str("  ],\n  \"playlists\": [\n");
        for (i, (k, eq)) in self.playlist_eq.iter().enumerate() {
            let comma = if i + 1 < self.playlist_eq.len() { "," } else { "" };
            out.push_str(&format!(
                "    {{\"key\": {}, \"enabled\": {}, \"bands\": [{}]}}{comma}\n",
                json_quote(k),
                eq.enabled,
                format_db_array(eq.bands),
            ));
        }
        out.push_str("  ],\n  \"files\": [\n");
        for (i, (k, eq)) in self.file_eq.iter().enumerate() {
            let comma = if i + 1 < self.file_eq.len() { "," } else { "" };
            out.push_str(&format!(
                "    {{\"key\": {}, \"enabled\": {}, \"bands\": [{}]}}{comma}\n",
                json_quote(k),
                eq.enabled,
                format_db_array(eq.bands),
            ));
        }
        out.push_str("  ]\n}\n");
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, out)?;
        fs::rename(temp, path)
    }

    fn read(path: &Path) -> io::Result<Self> {
        let data = read_bounded_text(path, MAX_IMPORT_BYTES)
            .map_err(|msg| io::Error::new(io::ErrorKind::InvalidData, msg))?;
        let root = parse_json(&data)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "均衡器预设文件格式无效"))?;
        let obj = root
            .as_object()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "均衡器预设文件格式无效"))?;
        let mut store = Self {
            presets: Vec::new(),
            playlist_eq: Vec::new(),
            file_eq: Vec::new(),
            next_id: 1,
            pending_import: Arc::new(Mutex::new(None)),
            importing: false,
        };
        if let Some(arr) = obj.get("presets").and_then(JVal::as_array) {
            let mut seen_ids = std::collections::HashSet::new();
            for item in arr.iter().take(MAX_PRESETS) {
                let Some(o) = item.as_object() else {
                    continue;
                };
                let Some(name) = o.get("name").and_then(JVal::as_str).map(str::trim) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let Some(bands) = o.get("bands").and_then(parse_json_bands) else {
                    continue;
                };
                let mut id = o
                    .get("id")
                    .and_then(JVal::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| store.alloc_id("user"));
                if !seen_ids.insert(id.clone()) {
                    id = store.alloc_id("user");
                    seen_ids.insert(id.clone());
                }
                let source = match o.get("source").and_then(JVal::as_str) {
                    Some("builtin") => EqPresetSource::BuiltIn,
                    Some("imported") => {
                        let tag = o
                            .get("tag")
                            .and_then(JVal::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("导入");
                        EqPresetSource::Imported(tag.to_owned())
                    }
                    _ => EqPresetSource::User,
                };
                store.presets.push(EqPresetEntry {
                    id,
                    name: name.to_owned(),
                    bands,
                    source,
                });
            }
        }
        if store.presets.is_empty() {
            store.presets = default_builtin_presets();
        }
        let read_scoped = |field: &str| -> Vec<(String, EqualizerSettings)> {
            let mut out = Vec::new();
            if let Some(arr) = obj.get(field).and_then(JVal::as_array) {
                for item in arr {
                    let Some(o) = item.as_object() else {
                        continue;
                    };
                    let Some(key) = o.get("key").and_then(JVal::as_str).filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let enabled = o.get("enabled").and_then(JVal::as_bool).unwrap_or(false);
                    let Some(bands) = o.get("bands").and_then(parse_json_bands) else {
                        continue;
                    };
                    let mut eq = EqualizerSettings {
                        enabled,
                        preset: EqPreset::Custom,
                        bands,
                    };
                    if let Some(p) = EqPreset::ALL
                        .into_iter()
                        .find(|&p| p != EqPreset::Custom && p.half_db_bands() == bands)
                    {
                        eq.preset = p;
                    }
                    out.push((key.to_owned(), eq));
                }
            }
            out
        };
        store.playlist_eq = read_scoped("playlists");
        store.playlist_eq.truncate(MAX_PLAYLIST_OVERRIDES);
        store.file_eq = read_scoped("files");
        store.file_eq.truncate(MAX_FILE_OVERRIDES);
        Ok(store)
    }
}

/// Exports one or more presets as a clean Player Land JSON document ready to share on GitHub.
pub fn export_presets_json(entries: &[EqPresetEntry]) -> String {
    let mut out = String::from("{\n  \"format\": \"player-land-eq\",\n  \"version\": 1,\n  \"presets\": [\n");
    for (i, p) in entries.iter().enumerate() {
        let comma = if i + 1 < entries.len() { "," } else { "" };
        out.push_str(&format!(
            "    {{\n      \"name\": {},\n      \"bands\": [{}]\n    }}{comma}\n",
            json_quote(&p.name),
            format_db_array(p.bands),
        ));
    }
    out.push_str("  ]\n}\n");
    out
}

pub fn file_scope_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_ascii_lowercase()
}

fn format_db_array(bands: [i8; ktp_core::EQ_BANDS]) -> String {
    bands
        .iter()
        .map(|&v| {
            let db = f32::from(v) * 0.5;
            if db.fract() == 0.0 {
                format!("{db:.1}")
            } else {
                format!("{db:.1}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn db_to_half(db: f64) -> i8 {
    if !db.is_finite() {
        return 0;
    }
    (db.clamp(-12.0, 12.0) * 2.0).round() as i8
}

/// Normalizes user-pasted GitHub / Gist / HTTPS preset URLs into directly fetchable raw URLs.
pub fn normalize_import_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("请输入以 https:// 或 http:// 开头的有效链接".into());
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("链接中不能包含空白字符".into());
    }
    let after_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    let host = after_scheme.split('/').next().unwrap_or("");
    if host.is_empty() || host.starts_with(':') {
        return Err("请输入包含有效域名的链接".into());
    }
    // Transform https://github.com/<owner>/<repo>/blob/<ref>/<path>
    // into https://raw.githubusercontent.com/<owner>/<repo>/<ref>/<path>
    if let Some(rest) = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
    {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 5 && parts[2] == "blob" {
            let tail = parts[3..].join("/");
            return Ok(format!(
                "https://raw.githubusercontent.com/{}/{}/{}",
                parts[0], parts[1], tail
            ));
        }
    }
    // Transform https://gist.github.com/<user>/<id> into raw gist URL.
    if let Some(rest) = url
        .strip_prefix("https://gist.github.com/")
        .or_else(|| url.strip_prefix("http://gist.github.com/"))
    {
        let trimmed = rest.trim_end_matches('/');
        if !trimmed.contains("/raw") {
            return Ok(format!("https://gist.githubusercontent.com/{trimmed}/raw"));
        }
    }
    Ok(url.to_owned())
}

fn url_fallback_name(url: &str) -> String {
    let base = url
        .split('?')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or("导入预设");
    let decoded = percent_decode(base);
    let stem = Path::new(&decoded)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&decoded)
        .trim();
    if stem.is_empty() || stem.eq_ignore_ascii_case("raw") {
        "导入预设".into()
    } else {
        stem.replace(['_', '-'], " ")
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses EQ presets from Player Land JSON, AutoEQ GraphicEQ, EqualizerAPO ParametricEQ,
/// AI-generated frequency tables (`31Hz: +4dB`), or plain 10-band CSV numbers.
pub fn parse_presets_text(
    raw: &str,
    default_name: &str,
    origin: &str,
) -> Result<Vec<EqPresetEntry>, String> {
    if raw.len() as u64 > MAX_IMPORT_BYTES {
        return Err(format!(
            "预设内容体积过大（超过 {} KB）",
            MAX_IMPORT_BYTES / 1024
        ));
    }
    let cleaned = strip_markdown_fences(raw);
    let fallback_name = if default_name.trim().is_empty() {
        "导入预设"
    } else {
        default_name.trim()
    };

    // 1. JSON (Player Land format, single object, preset array, or AI JSON snippet).
    if let Some(val) = parse_json(&cleaned) {
        let entries = extract_json_presets(&val, fallback_name, origin);
        if !entries.is_empty() {
            return Ok(entries);
        }
    }

    // 2. AutoEQ / EqualizerAPO GraphicEQ: "GraphicEQ: 25 -2.1; 31 1.5; ..."
    if let Some(bands) = parse_graphic_eq(&cleaned) {
        let name = extract_title_hint(&cleaned).unwrap_or_else(|| fallback_name.to_owned());
        return Ok(vec![EqPresetEntry {
            id: String::new(),
            name,
            bands,
            source: EqPresetSource::Imported(origin.to_owned()),
        }]);
    }

    // 3. AutoEQ / EqualizerAPO ParametricEQ: "Filter 1: ON PK Fc 105 Hz Gain 4.2 dB Q 0.70"
    if let Some(bands) = parse_parametric_eq(&cleaned) {
        let name = extract_title_hint(&cleaned).unwrap_or_else(|| fallback_name.to_owned());
        return Ok(vec![EqPresetEntry {
            id: String::new(),
            name,
            bands,
            source: EqPresetSource::Imported(origin.to_owned()),
        }]);
    }

    // 4. AI / Human key-value frequency lines ("31Hz: +4.5dB", "1kHz: -1.0", etc.)
    if let Some(bands) = parse_freq_kv_lines(&cleaned) {
        let name = extract_title_hint(&cleaned).unwrap_or_else(|| fallback_name.to_owned());
        return Ok(vec![EqPresetEntry {
            id: String::new(),
            name,
            bands,
            source: EqPresetSource::Imported(origin.to_owned()),
        }]);
    }

    // 5. Plain 10-band numbers (comma / space / bracket separated).
    if let Some(bands) = parse_plain_ten_numbers(&cleaned) {
        let name = extract_title_hint(&cleaned).unwrap_or_else(|| fallback_name.to_owned());
        return Ok(vec![EqPresetEntry {
            id: String::new(),
            name,
            bands,
            source: EqPresetSource::Imported(origin.to_owned()),
        }]);
    }

    Err("未能识别均衡器格式（支持 JSON、AutoEQ / EqualizerAPO、AI 频段文本或 10 段数值）".into())
}

fn strip_markdown_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let body_start = after.find('\n').map_or(0, |n| n + 1);
        let body = &after[body_start..];
        if let Some(end) = body.find("```") {
            return body[..end].trim().to_owned();
        }
    }
    trimmed.to_owned()
}

fn extract_title_hint(text: &str) -> Option<String> {
    for line in text.lines().take(6) {
        let t = line.trim();
        if let Some(rest) = t
            .strip_prefix("# ")
            .or_else(|| t.strip_prefix("Name:"))
            .or_else(|| t.strip_prefix("name:"))
            .or_else(|| t.strip_prefix("名称："))
            .or_else(|| t.strip_prefix("名称:"))
            .or_else(|| t.strip_prefix("预设："))
            .or_else(|| t.strip_prefix("预设:"))
        {
            let name = rest.trim().trim_matches('"').trim_matches('\'');
            if !name.is_empty() && name.len() <= 48 {
                return Some(name.to_owned());
            }
        }
    }
    None
}

fn extract_json_presets(val: &JVal, fallback_name: &str, origin: &str) -> Vec<EqPresetEntry> {
    let mut out = Vec::new();
    let parse_one = |obj: &[(String, JVal)], idx: usize| -> Option<EqPresetEntry> {
        let get = |k: &str| obj.iter().find(|(ek, _)| ek.eq_ignore_ascii_case(k)).map(|(_, v)| v);
        let bands = get("bands")
            .or_else(|| get("gains"))
            .or_else(|| get("eq"))
            .or_else(|| get("values"))
            .and_then(parse_json_bands)
            .or_else(|| parse_json_freq_object(obj))?;
        let name = get("name")
            .or_else(|| get("title"))
            .or_else(|| get("label"))
            .and_then(JVal::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if idx == 0 {
                    fallback_name.to_owned()
                } else {
                    format!("{fallback_name} {}", idx + 1)
                }
            });
        Some(EqPresetEntry {
            id: String::new(),
            name,
            bands,
            source: EqPresetSource::Imported(origin.to_owned()),
        })
    };

    match val {
        JVal::Array(arr) => {
            if let Some(bands) = parse_json_bands(val) {
                out.push(EqPresetEntry {
                    id: String::new(),
                    name: fallback_name.to_owned(),
                    bands,
                    source: EqPresetSource::Imported(origin.to_owned()),
                });
            } else {
                for (i, item) in arr.iter().enumerate() {
                    if let Some(obj) = item.as_object_pairs()
                        && let Some(entry) = parse_one(obj, i)
                    {
                        out.push(entry);
                    }
                }
            }
        }
        JVal::Object(pairs) => {
            if let Some(arr) = pairs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("presets"))
                .and_then(|(_, v)| v.as_array())
            {
                for (i, item) in arr.iter().enumerate() {
                    if let Some(obj) = item.as_object_pairs()
                        && let Some(entry) = parse_one(obj, i)
                    {
                        out.push(entry);
                    }
                }
            } else if let Some(entry) = parse_one(pairs, 0) {
                out.push(entry);
            }
        }
        _ => {}
    }
    out
}

fn parse_json_bands(val: &JVal) -> Option<[i8; ktp_core::EQ_BANDS]> {
    if let Some(arr) = val.as_array() {
        if arr.len() == ktp_core::EQ_BANDS {
            let mut out = [0_i8; ktp_core::EQ_BANDS];
            for (slot, item) in out.iter_mut().zip(arr) {
                let v = item.as_f64()?;
                if !v.is_finite() {
                    return None;
                }
                *slot = db_to_half(v);
            }
            return Some(out);
        }
    } else if let Some(pairs) = val.as_object_pairs() {
        return parse_json_freq_object(pairs);
    }
    None
}

fn parse_json_freq_object(pairs: &[(String, JVal)]) -> Option<[i8; ktp_core::EQ_BANDS]> {
    let mut points = Vec::new();
    for (k, v) in pairs {
        if let (Some(freq), Some(db)) = (parse_freq_hz(k), v.as_f64())
            && db.is_finite()
        {
            points.push((freq, db));
        }
    }
    if points.len() >= 3 {
        Some(resample_log_freq(&points))
    } else {
        None
    }
}

fn parse_freq_hz(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    let s = s.trim_end_matches("hz").trim();
    if let Some(num) = s.strip_suffix('k') {
        let v: f64 = num.trim().parse().ok()?;
        let hz = v * 1000.0;
        (10.0..=30_000.0).contains(&hz).then_some(hz)
    } else {
        let hz: f64 = s.parse().ok()?;
        (10.0..=30_000.0).contains(&hz).then_some(hz)
    }
}

fn resample_log_freq(points: &[(f64, f64)]) -> [i8; ktp_core::EQ_BANDS] {
    let mut sorted: Vec<(f64, f64)> = points
        .iter()
        .copied()
        .filter(|(f, g)| f.is_finite() && *f > 0.0 && g.is_finite())
        .collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = [0_i8; ktp_core::EQ_BANDS];
    if sorted.is_empty() {
        return out;
    }
    for (slot, &target_u32) in out.iter_mut().zip(&ktp_core::EQ_FREQS) {
        let target = f64::from(target_u32);
        let gain = if target <= sorted[0].0 {
            sorted[0].1
        } else if target >= sorted[sorted.len() - 1].0 {
            sorted[sorted.len() - 1].1
        } else {
            let idx = sorted.partition_point(|(f, _)| *f < target);
            let (f0, g0) = sorted[idx - 1];
            let (f1, g1) = sorted[idx];
            let t = ((target.ln() - f0.ln()) / (f1.ln() - f0.ln()).max(1e-6)).clamp(0.0, 1.0);
            g0 + (g1 - g0) * t
        };
        *slot = db_to_half(gain);
    }
    out
}

fn parse_graphic_eq(text: &str) -> Option<[i8; ktp_core::EQ_BANDS]> {
    let line = text
        .lines()
        .find(|l| l.trim_start().to_ascii_lowercase().starts_with("graphiceq:"))?;
    let body = line.split_once(':')?.1;
    let mut points = Vec::new();
    for pair in body.split(';') {
        let mut nums = pair.split_whitespace();
        let Some(f_str) = nums.next() else {
            continue;
        };
        let Some(g_str) = nums.next() else {
            continue;
        };
        if let (Ok(f), Ok(g)) = (f_str.parse::<f64>(), g_str.parse::<f64>())
            && f.is_finite()
            && f > 0.0
            && g.is_finite()
        {
            points.push((f, g));
        }
    }
    (points.len() >= 3).then(|| resample_log_freq(&points))
}

fn parse_parametric_eq(text: &str) -> Option<[i8; ktp_core::EQ_BANDS]> {
    // Parse EqualizerAPO / AutoEQ filters:
    // "Filter 1: ON PK Fc 105 Hz Gain 4.2 dB Q 0.70" (supports PK / LSC / HSC).
    #[derive(Clone, Copy)]
    enum Kind {
        Peak,
        LowShelf,
        HighShelf,
    }
    let mut filters: Vec<(Kind, f64, f64, f64)> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if !t.to_ascii_lowercase().starts_with("filter") {
            continue;
        }
        let tokens: Vec<&str> = t.split_whitespace().collect();
        if !tokens.iter().any(|tok| tok.eq_ignore_ascii_case("on")) {
            continue;
        }
        let kind = if tokens.iter().any(|tok| tok.eq_ignore_ascii_case("lsc") || tok.eq_ignore_ascii_case("ls")) {
            Kind::LowShelf
        } else if tokens.iter().any(|tok| tok.eq_ignore_ascii_case("hsc") || tok.eq_ignore_ascii_case("hs")) {
            Kind::HighShelf
        } else if tokens.iter().any(|tok| tok.eq_ignore_ascii_case("pk") || tok.eq_ignore_ascii_case("peq")) {
            Kind::Peak
        } else {
            continue;
        };
        let find_after = |key: &str| -> Option<f64> {
            let pos = tokens.iter().position(|tok| tok.eq_ignore_ascii_case(key))?;
            tokens.get(pos + 1)?.parse::<f64>().ok()
        };
        let Some(fc) = find_after("fc") else { continue };
        let Some(gain) = find_after("gain") else { continue };
        let q = find_after("q").unwrap_or(1.41).clamp(0.15, 20.0);
        if fc > 10.0 && gain.is_finite() {
            filters.push((kind, fc, gain, q));
        }
    }
    if filters.is_empty() {
        return None;
    }
    let fs = 48_000.0_f64;
    let mut out = [0_i8; ktp_core::EQ_BANDS];
    for (slot, &freq_u32) in out.iter_mut().zip(&ktp_core::EQ_FREQS) {
        let f = f64::from(freq_u32);
        let w = 2.0 * PI * f / fs;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let cos_2w = (2.0 * w).cos();
        let sin_2w = (2.0 * w).sin();
        let mut total_db = 0.0_f64;
        for &(kind, fc, gain_db, q) in &filters {
            let w0 = 2.0 * PI * fc.min(fs * 0.48) / fs;
            let cos_w0 = w0.cos();
            let sin_w0 = w0.sin();
            let a = 10.0_f64.powf(gain_db / 40.0);
            let alpha = sin_w0 / (2.0 * q);
            let (b0, b1, b2, a0, a1, a2) = match kind {
                Kind::Peak => (
                    1.0 + alpha * a,
                    -2.0 * cos_w0,
                    1.0 - alpha * a,
                    1.0 + alpha / a,
                    -2.0 * cos_w0,
                    1.0 - alpha / a,
                ),
                Kind::LowShelf => {
                    let s2 = 2.0 * a.sqrt() * alpha;
                    (
                        a * ((a + 1.0) - (a - 1.0) * cos_w0 + s2),
                        2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                        a * ((a + 1.0) - (a - 1.0) * cos_w0 - s2),
                        (a + 1.0) + (a - 1.0) * cos_w0 + s2,
                        -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                        (a + 1.0) + (a - 1.0) * cos_w0 - s2,
                    )
                }
                Kind::HighShelf => {
                    let s2 = 2.0 * a.sqrt() * alpha;
                    (
                        a * ((a + 1.0) + (a - 1.0) * cos_w0 + s2),
                        -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                        a * ((a + 1.0) + (a - 1.0) * cos_w0 - s2),
                        (a + 1.0) - (a - 1.0) * cos_w0 + s2,
                        2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                        (a + 1.0) - (a - 1.0) * cos_w0 - s2,
                    )
                }
            };
            let num_re = b0 + b1 * cos_w + b2 * cos_2w;
            let num_im = -(b1 * sin_w + b2 * sin_2w);
            let den_re = a0 + a1 * cos_w + a2 * cos_2w;
            let den_im = -(a1 * sin_w + a2 * sin_2w);
            let mag2 = (num_re * num_re + num_im * num_im) / (den_re * den_re + den_im * den_im).max(1e-12);
            total_db += 10.0 * mag2.max(1e-12).log10();
        }
        *slot = db_to_half(total_db);
    }
    Some(out)
}

fn parse_freq_kv_lines(text: &str) -> Option<[i8; ktp_core::EQ_BANDS]> {
    let mut points = Vec::new();
    for line in text.lines() {
        let t = line.trim().trim_start_matches(['-', '*', '•', ' ']);
        let Some((lhs, rhs)) = t
            .split_once(':')
            .or_else(|| t.split_once('：'))
            .or_else(|| t.split_once('='))
        else {
            continue;
        };
        let Some(freq) = parse_freq_hz(lhs) else {
            continue;
        };
        let val_tok = rhs
            .trim()
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .next()
            .unwrap_or("")
            .trim_end_matches(|c: char| matches!(c, 'd' | 'D' | 'b' | 'B'));
        if let Ok(db) = val_tok.parse::<f64>() {
            points.push((freq, db));
        }
    }
    (points.len() >= 3).then(|| resample_log_freq(&points))
}

fn parse_plain_ten_numbers(text: &str) -> Option<[i8; ktp_core::EQ_BANDS]> {
    let mut nums = Vec::new();
    for token in text.split(|c: char| matches!(c, ',' | ';' | '[' | ']' | '(' | ')') || c.is_whitespace()) {
        let t = token
            .trim()
            .trim_end_matches(|c: char| matches!(c, 'd' | 'D' | 'b' | 'B'));
        if t.is_empty() {
            continue;
        }
        if let Ok(v) = t.parse::<f64>() {
            if !v.is_finite() || !(-30.0..=30.0).contains(&v) {
                return None;
            }
            nums.push(v);
        }
    }
    if nums.len() == ktp_core::EQ_BANDS {
        let mut out = [0_i8; ktp_core::EQ_BANDS];
        for (slot, v) in out.iter_mut().zip(nums) {
            *slot = db_to_half(v);
        }
        Some(out)
    } else {
        None
    }
}

// ── Minimal self-contained JSON parser & serializer (zero extra crates) ─────────────────

#[derive(Clone, Debug)]
pub(crate) enum JVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Vec<JVal>),
    Object(Vec<(String, JVal)>),
}

impl JVal {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            Self::Str(s) => s
                .trim()
                .trim_end_matches(|c: char| matches!(c, 'd' | 'D' | 'b' | 'B'))
                .parse()
                .ok(),
            _ => None,
        }
    }
    pub(crate) fn as_array(&self) -> Option<&[JVal]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }
    pub(crate) fn as_object_pairs(&self) -> Option<&[(String, JVal)]> {
        match self {
            Self::Object(p) => Some(p),
            _ => None,
        }
    }
    pub(crate) fn as_object(&self) -> Option<JObj<'_>> {
        self.as_object_pairs().map(JObj)
    }
}

pub(crate) struct JObj<'a>(&'a [(String, JVal)]);
impl<'a> JObj<'a> {
    pub(crate) fn get(&self, key: &str) -> Option<&'a JVal> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

struct JParser<'a> {
    b: &'a [u8],
    i: usize,
    depth: usize,
}

impl<'a> JParser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.i).copied()
    }
    fn parse_val(&mut self) -> Option<JVal> {
        if self.depth >= MAX_JSON_DEPTH {
            return None;
        }
        match self.peek()? {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(JVal::Str),
            b't' if self.b[self.i..].starts_with(b"true") => {
                self.i += 4;
                Some(JVal::Bool(true))
            }
            b'f' if self.b[self.i..].starts_with(b"false") => {
                self.i += 5;
                Some(JVal::Bool(false))
            }
            b'n' if self.b[self.i..].starts_with(b"null") => {
                self.i += 4;
                Some(JVal::Null)
            }
            b'-' | b'+' | b'0'..=b'9' => self.parse_num().map(JVal::Num),
            _ => None,
        }
    }
    fn parse_obj(&mut self) -> Option<JVal> {
        self.depth += 1;
        self.i += 1; // '{'
        let mut pairs = Vec::new();
        if self.peek()? == b'}' {
            self.i += 1;
            self.depth -= 1;
            return Some(JVal::Object(pairs));
        }
        loop {
            if self.peek()? != b'"' {
                return None;
            }
            let key = self.parse_str()?;
            if self.peek()? != b':' {
                return None;
            }
            self.i += 1;
            let val = self.parse_val()?;
            pairs.push((key, val));
            match self.peek()? {
                b',' => {
                    self.i += 1;
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                        self.depth -= 1;
                        return Some(JVal::Object(pairs));
                    }
                }
                b'}' => {
                    self.i += 1;
                    self.depth -= 1;
                    return Some(JVal::Object(pairs));
                }
                _ => return None,
            }
        }
    }
    fn parse_arr(&mut self) -> Option<JVal> {
        self.depth += 1;
        self.i += 1; // '['
        let mut items = Vec::new();
        if self.peek()? == b']' {
            self.i += 1;
            self.depth -= 1;
            return Some(JVal::Array(items));
        }
        loop {
            items.push(self.parse_val()?);
            match self.peek()? {
                b',' => {
                    self.i += 1;
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        self.depth -= 1;
                        return Some(JVal::Array(items));
                    }
                }
                b']' => {
                    self.i += 1;
                    self.depth -= 1;
                    return Some(JVal::Array(items));
                }
                _ => return None,
            }
        }
    }
    fn parse_str(&mut self) -> Option<String> {
        self.i += 1; // '"'
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'"' {
                self.i += 1;
                return Some(out);
            }
            if c == b'\\' {
                self.i += 1;
                let esc = *self.b.get(self.i)?;
                self.i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        self.i += 4;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.b.get(self.i..self.i + 2) == Some(b"\\u")
                            && let Some(low_bytes) = self.b.get(self.i + 2..self.i + 6)
                            && let Ok(low_hex) = std::str::from_utf8(low_bytes)
                            && let Ok(low) = u32::from_str_radix(low_hex, 16)
                            && (0xDC00..=0xDFFF).contains(&low)
                        {
                            self.i += 6;
                            let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            if let Some(ch) = char::from_u32(combined) {
                                out.push(ch);
                            }
                        } else if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else if c < 0x80 {
                // O(1) ASCII fast-path (avoids O(N^2) tail UTF-8 validation on long strings).
                out.push(c as char);
                self.i += 1;
            } else {
                let width = if c & 0xE0 == 0xC0 {
                    2
                } else if c & 0xF0 == 0xE0 {
                    3
                } else if c & 0xF8 == 0xF0 {
                    4
                } else {
                    return None;
                };
                let slice = self.b.get(self.i..self.i + width)?;
                let s = std::str::from_utf8(slice).ok()?;
                out.push_str(s);
                self.i += width;
            }
        }
        None
    }
    fn parse_num(&mut self) -> Option<f64> {
        let start = self.i;
        if self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+') {
            self.i += 1;
        }
        while self.i < self.b.len()
            && matches!(self.b[self.i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        {
            self.i += 1;
        }
        let n: f64 = std::str::from_utf8(&self.b[start..self.i]).ok()?.parse().ok()?;
        n.is_finite().then_some(n)
    }
}

pub(crate) fn parse_json(text: &str) -> Option<JVal> {
    let mut p = JParser {
        b: text.as_bytes(),
        i: 0,
        depth: 0,
    };
    let val = p.parse_val()?;
    p.skip_ws();
    (p.i == p.b.len()).then_some(val)
}

fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ── WinHTTP generic HTTPS/HTTP fetcher for GitHub / remote EQ presets ───────────────────

#[cfg(windows)]
fn fetch_url_text(url: &str) -> Result<String, String> {
    use std::ffi::c_void;

    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("仅支持 http / https 链接".into());
    };
    let (host_port, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host_str, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            (h, p.parse::<u16>().unwrap_or(if https { 443 } else { 80 }))
        }
        _ => (host_port, if https { 443 } else { 80 }),
    };
    if host_str.is_empty() {
        return Err("无效的服务器地址".into());
    }

    type HInternet = *mut c_void;
    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            handle: HInternet,
            resolve: i32,
            connect: i32,
            send: i32,
            recv: i32,
        ) -> i32;
        fn WinHttpSetOption(
            handle: HInternet,
            option: u32,
            buffer: *const c_void,
            buffer_len: u32,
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
            accept: *const *const u16,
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
    let host = wide(host_str);
    let verb = wide("GET");
    let object = wide(path_part);
    let headers = wide("Accept: application/json, text/plain, */*\r\n");

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
    const WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS: u32 = 2;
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
            return Err("无法初始化网络请求".into());
        }
        let _s = HandleGuard(session);
        WinHttpSetTimeouts(session, 4000, 5000, 5000, 7000);
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        WinHttpSetOption(
            session,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );

        let connect = WinHttpConnect(session, host.as_ptr(), port, 0);
        if connect.is_null() {
            return Err("无法连接到远程服务器".into());
        }
        let _c = HandleGuard(connect);

        let flags = if https { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        );
        if request.is_null() {
            return Err("无法创建网络请求".into());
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
            return Err("网络请求发送失败，请检查链接或网络".into());
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
            return Err("远程服务器无响应".into());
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
            || !(200..300).contains(&status)
        {
            return Err(format!("下载失败（HTTP {status}）"));
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail) == 0 || avail == 0 {
                break;
            }
            if body.len() + avail as usize > 512 * 1024 {
                return Err("预设文件体积过大（超过 512 KB）".into());
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(request, body[start..].as_mut_ptr(), avail, &mut read) == 0 {
                return Err("读取远程内容失败".into());
            }
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Ok(String::from_utf8_lossy(&body).into_owned())
    }
}

#[cfg(not(windows))]
fn fetch_url_text(_url: &str) -> Result<String, String> {
    Err("当前平台暂不支持在线下载预设".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_blob_and_gist_urls_normalize_to_raw() {
        assert_eq!(
            normalize_import_url(
                "https://github.com/jaakkopasanen/AutoEQ/blob/master/results/oratory1990/HD650/HD650%20GraphicEQ.txt"
            )
            .unwrap(),
            "https://raw.githubusercontent.com/jaakkopasanen/AutoEQ/master/results/oratory1990/HD650/HD650%20GraphicEQ.txt"
        );
        assert_eq!(
            normalize_import_url("https://gist.github.com/alice/abcdef123456").unwrap(),
            "https://gist.githubusercontent.com/alice/abcdef123456/raw"
        );
    }

    #[test]
    fn parses_json_autoeq_parametric_and_ai_text_formats() {
        // 1. Player Land / AI JSON inside Markdown code fence
        let ai_json = "```json\n{\"name\": \"AI 深夜女声\", \"bands\": [-2, -1, 0, 2.5, 4, 4.5, 3, 1.5, 0, -1]}\n```";
        let p1 = parse_presets_text(ai_json, "fallback", "AI").unwrap();
        assert_eq!(p1.len(), 1);
        assert_eq!(p1[0].name, "AI 深夜女声");
        assert_eq!(p1[0].bands, [-4, -2, 0, 5, 8, 9, 6, 3, 0, -2]);

        // 2. AutoEQ GraphicEQ format
        let graphic = "GraphicEQ: 25 5.0; 31 4.5; 63 3.0; 125 1.0; 250 0.0; 500 -1.0; 1000 0.0; 2000 1.5; 4000 2.5; 8000 3.0; 16000 2.0";
        let p2 = parse_presets_text(graphic, "HD650 AutoEQ", "GitHub").unwrap();
        assert_eq!(p2[0].name, "HD650 AutoEQ");
        assert!(p2[0].bands[0] >= 8 && p2[0].bands[5] == 0);

        // 3. AutoEQ ParametricEQ format
        let para = "Preamp: -4.2 dB\nFilter 1: ON PK Fc 62 Hz Gain 5.0 dB Q 1.41\nFilter 2: ON PK Fc 4000 Hz Gain -3.0 dB Q 1.41\n";
        let p3 = parse_presets_text(para, "Parametric", "GitHub").unwrap();
        assert!(p3[0].bands[1] >= 8, "expected ~+5dB at 62Hz, got {:?}", p3[0].bands);
        assert!(p3[0].bands[7] <= -4, "expected ~-3dB at 4kHz, got {:?}", p3[0].bands);

        // 4. AI human-readable frequency table
        let ai_kv = "# 温暖民谣\n31Hz: +2.0 dB\n62Hz: +3.0 dB\n125Hz: +1.5 dB\n250Hz: 0 dB\n500Hz: -1.0 dB\n1kHz: +1.0 dB\n2kHz: +2.5 dB\n4kHz: +2.0 dB\n8kHz: +1.0 dB\n16kHz: +0.5 dB";
        let p4 = parse_presets_text(ai_kv, "fallback", "AI").unwrap();
        assert_eq!(p4[0].name, "温暖民谣");
        assert_eq!(p4[0].bands[1], 6);

        // 5. Export -> re-import round trip
        let exported = export_presets_json(&p1);
        let round = parse_presets_text(&exported, "x", "导入").unwrap();
        assert_eq!(round[0].name, p1[0].name);
        assert_eq!(round[0].bands, p1[0].bands);
    }

    #[test]
    fn eq_store_persists_custom_pool_and_scoped_overrides() {
        let path = std::env::temp_dir().join(format!("ktp-eq-store-{}.json", std::process::id()));
        let mut store = EqStore::default();
        let id = store
            .save_custom_preset("我的Lo-Fi", [6, 5, 2, 0, -2, -1, 1, 2, 0, -2])
            .unwrap();
        assert!(store.delete_preset("builtin-jazz"));
        assert!(store.has_missing_or_modified_builtins());
        store.playlist_set(
            "秘密基地",
            EqualizerSettings {
                enabled: true,
                preset: EqPreset::Custom,
                bands: [8, 6, 4, 0, 0, 0, 2, 3, 4, 2],
            },
        );
        store.file_set(
            "c:\\music\\song.flac",
            EqualizerSettings {
                enabled: true,
                preset: EqPreset::Vocal,
                bands: EqPreset::Vocal.half_db_bands(),
            },
        );
        store.write(&path).unwrap();

        let loaded = EqStore::read(&path).unwrap();
        assert!(loaded.presets.iter().any(|p| p.id == id && p.name == "我的Lo-Fi"));
        assert!(!loaded.presets.iter().any(|p| p.id == "builtin-jazz"));
        assert_eq!(loaded.playlist_get("秘密基地").unwrap().bands[0], 8);
        assert_eq!(
            loaded.file_get("C:\\MUSIC\\SONG.FLAC").unwrap().preset,
            EqPreset::Vocal
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn stress_hostile_json_nesting_quadratic_string_and_oversized_inputs() {
        // 1. Deep nesting bomb must NOT stack-overflow.
        let deep_arr = format!("{}{}", "[".repeat(5000), "]".repeat(5000));
        assert!(parse_json(&deep_arr).is_none());
        assert!(parse_presets_text(&deep_arr, "x", "fuzz").is_err());

        let deep_obj = format!("{}{}", "{\"a\":".repeat(5000), "1".repeat(1));
        assert!(parse_json(&deep_obj).is_none());

        // 2. 200 KB JSON string must parse in linear O(N) time (< 250ms), not O(N^2) hang.
        let huge_str = format!(
            "{{\"name\":\"{}\",\"bands\":[1,2,3,4,5,6,5,4,3,2]}}",
            "A".repeat(200_000)
        );
        let t0 = std::time::Instant::now();
        let parsed = parse_presets_text(&huge_str, "fallback", "fuzz").unwrap();
        assert_eq!(parsed.len(), 1);
        assert!(
            t0.elapsed().as_millis() < 250,
            "JSON string parser regressed to O(N^2): {} ms",
            t0.elapsed().as_millis()
        );

        // 3. Non-finite JSON overflow (1e999 -> Inf) & hostile GraphicEQ must be rejected.
        assert!(parse_presets_text("[1e999,0,0,0,0,0,0,0,0,0]", "x", "fuzz").is_err());
        assert!(parse_presets_text("GraphicEQ: NaN NaN; -10 5; 0 3", "x", "fuzz").is_err());

        // 4. Oversized > 512 KB paste and file are cleanly rejected.
        let oversized = "1 ".repeat(300_000);
        assert!(parse_presets_text(&oversized, "x", "fuzz").is_err());
        let big_file = std::env::temp_dir().join(format!("ktp-eq-big-{}.json", std::process::id()));
        fs::write(&big_file, vec![b' '; (MAX_IMPORT_BYTES as usize) + 1024]).unwrap();
        assert!(read_bounded_text(&big_file, MAX_IMPORT_BYTES).is_err());
        let _ = fs::remove_file(&big_file);

        // 5. Hostile URLs are rejected cleanly.
        for bad in [
            "file:///C:/Windows/System32/drivers/etc/hosts",
            "javascript:alert(1)",
            "https://github.com/a/b\r\nInjected: 1",
            "ftp://example.com/eq.json",
            "https://",
        ] {
            assert!(normalize_import_url(bad).is_err(), "expected reject for {bad}");
        }

        // 6. Store file with 200 duplicate-ID presets is safely deduplicated and capped.
        let mut items = Vec::new();
        for i in 0..200 {
            items.push(format!(
                "{{\"id\":\"dup\",\"name\":\"P{i}\",\"source\":\"user\",\"bands\":[1,0,0,0,0,0,0,0,0,0]}}"
            ));
        }
        let doc = format!("{{\"version\":1,\"presets\":[{}],\"playlists\":[],\"files\":[]}}", items.join(","));
        let store_path = std::env::temp_dir().join(format!("ktp-eq-cap-{}.json", std::process::id()));
        fs::write(&store_path, doc).unwrap();
        let loaded = EqStore::read(&store_path).unwrap();
        let _ = fs::remove_file(&store_path);
        assert_eq!(loaded.presets.len(), MAX_PRESETS);
        let unique_ids: std::collections::HashSet<&str> =
            loaded.presets.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(unique_ids.len(), MAX_PRESETS);
    }
}

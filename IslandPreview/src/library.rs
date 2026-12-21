//! Persistent recent-playback history and project-style playlists (folders, files, stream URLs).
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MAX_RECENT: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct RecentItem {
    pub path: PathBuf,
    pub time: f64,
    pub duration: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playlist {
    pub name: String,
    pub folders: Vec<PathBuf>,
    /// Explicit media items: individual local video/audio files or stream URLs.
    pub files: Vec<PathBuf>,
}

impl Playlist {
    pub fn source_count(&self) -> usize {
        self.folders.len() + self.files.len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistMedia {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub is_stream: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HomeSource {
    #[default]
    Recent,
    Playlist(usize),
}

#[derive(Default)]
pub struct Library {
    pub recent: Vec<RecentItem>,
    pub playlists: Vec<Playlist>,
    pub source: HomeSource,
    pub last_playlist: usize,
    pub playlist_media: Vec<PlaylistMedia>,
}

pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "wav", "flac", "m4a", "m4b", "aac", "ogg", "oga", "opus", "alac", "wma", "ape", "aif",
    "aiff", "ac3", "dts", "mka", "wv", "dsf", "dff", "amr", "caf", "aifc", "eac3", "mp2",
];

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "wmv", "flv", "ts", "m2ts", "mts", "m4v", "mpg", "mpeg",
    "rmvb", "rm", "3gp", "ogv", "vob", "asf", "f4v", "divx", "mxf",
];

pub const MEDIA_EXTS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "wmv", "flv", "ts", "m2ts", "mts", "m4v", "mpg", "mpeg",
    "rmvb", "rm", "3gp", "ogv", "vob", "asf", "f4v", "divx", "mxf", "mp3", "wav", "flac", "m4a",
    "m4b", "aac", "ogg", "oga", "opus", "alac", "wma", "ape", "aif", "aiff", "ac3", "dts", "mka",
    "wv", "dsf", "dff", "amr", "caf", "aifc", "eac3", "mp2",
];

const ARCHIVE_EXTS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4", "cab", "iso",
    "lzh", "arj", "cbz", "cbr", "apk", "jar", "war", "ear", "epub", "docx", "xlsx", "pptx",
];

pub fn is_stream_url_str(raw: &str) -> bool {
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
    !authority.is_empty()
}

pub fn is_stream_url(path: &Path) -> bool {
    path.to_str().is_some_and(is_stream_url_str)
}

fn stream_has_archive_ext(raw: &str) -> bool {
    let clean = raw
        .trim()
        .split_once("://")
        .map(|(_, rest)| rest.split(['?', '#']).next().unwrap_or(""))
        .unwrap_or("");
    Path::new(clean)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ARCHIVE_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub fn validate_stream_url(raw: &str) -> Result<PathBuf, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请输入流媒体链接");
    }
    if !is_stream_url_str(trimmed) {
        return Err("请输入有效的 http / https / rtsp / rtmp 流媒体地址");
    }
    if stream_has_archive_ext(trimmed) {
        return Err("不支持直接添加压缩包链接");
    }
    Ok(PathBuf::from(trimmed))
}

pub fn stream_host(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((_, rest)) = trimmed.split_once("://") else {
        return "网络流".into();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() {
        "网络流".into()
    } else {
        host.to_owned()
    }
}

pub fn stream_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((_, rest)) = trimmed.split_once("://") else {
        return trimmed.to_owned();
    };
    let clean = rest.split(['?', '#']).next().unwrap_or("");
    let path_part = clean.split_once('/').map(|(_, p)| p).unwrap_or("");
    if let Some(seg) = path_part
        .rsplit('/')
        .find(|s| !s.is_empty())
        .filter(|s| s.len() <= 80)
    {
        return seg.to_owned();
    }
    stream_host(trimmed)
}

pub fn is_audio(path: &Path) -> bool {
    if is_stream_url(path) {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| AUDIO_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| VIDEO_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub fn is_media(path: &Path) -> bool {
    is_video(path) || is_audio(path)
}

pub fn has_archive_magic(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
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

pub fn validate_media(path: &Path) -> Result<(), &'static str> {
    if let Some(raw) = path.to_str()
        && is_stream_url_str(raw)
    {
        return validate_stream_url(raw).map(|_| ());
    }
    let archive_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ARCHIVE_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)));
    if archive_ext {
        return Err("不支持直接打开压缩包，请先解压后再播放");
    }
    if !is_media(path) {
        return Err("不支持的文件格式，请打开视频或音频文件");
    }
    // Only inspect file magic bytes when the extension looks like media (catches renamed archives
    // without opening thousands of unrelated .jpg/.txt/.nfo files during large folder scans).
    if has_archive_magic(path) {
        return Err("不支持直接打开压缩包，请先解压后再播放");
    }
    Ok(())
}

pub fn file_label(path: &Path) -> String {
    if let Some(raw) = path.to_str()
        && is_stream_url_str(raw)
    {
        return stream_label(raw);
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

pub fn parent_label(path: &Path) -> String {
    if let Some(raw) = path.to_str()
        && is_stream_url_str(raw)
    {
        return stream_host(raw);
    }
    path.parent().map(file_label).unwrap_or_default()
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.;
    const MB: f64 = 1024. * 1024.;
    const GB: f64 = 1024. * 1024. * 1024.;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    if is_stream_url(a) || is_stream_url(b) {
        return a == b;
    }
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

fn sanitize_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect()
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::with_capacity(paths.len());
    let mut out: Vec<PathBuf> = Vec::with_capacity(paths.len());
    for p in paths {
        let key = if is_stream_url(&p) || !cfg!(windows) {
            p.to_string_lossy().into_owned()
        } else {
            p.to_string_lossy().to_ascii_lowercase()
        };
        if seen.insert(key) {
            out.push(p);
        }
    }
    out
}

fn scan_folder(dir: &Path) -> Vec<PlaylistMedia> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if validate_media(&path).is_err() || !path.is_file() {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let name = file_label(&path);
        out.push(PlaylistMedia {
            path,
            name,
            size,
            is_stream: false,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Returns valid media siblings in the same folder as `path`, sorted alphabetically.
pub fn scan_siblings(path: &Path) -> Vec<PathBuf> {
    if is_stream_url(path) {
        return Vec::new();
    }
    let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Vec::new();
    };
    scan_folder(parent).into_iter().map(|m| m.path).collect()
}

fn scan_playlist(playlist: &Playlist) -> Vec<PlaylistMedia> {
    let mut out = Vec::new();
    // 1. Explicit curated items (stream URLs & picked local files) stay in user order at top.
    for path in &playlist.files {
        if validate_media(path).is_err() {
            continue;
        }
        if out.iter().any(|m: &PlaylistMedia| same_path(&m.path, path)) {
            continue;
        }
        let is_stream = is_stream_url(path);
        if !is_stream && !path.is_file() {
            continue;
        }
        let size = if is_stream {
            0
        } else {
            fs::metadata(path).map(|m| m.len()).unwrap_or(0)
        };
        out.push(PlaylistMedia {
            path: path.clone(),
            name: file_label(path),
            size,
            is_stream,
        });
    }
    // 2. Scanned local folders follow, sorted alphabetically and deduplicated.
    let mut scanned = Vec::new();
    for dir in &playlist.folders {
        for item in scan_folder(dir) {
            if !out.iter().any(|m| same_path(&m.path, &item.path))
                && !scanned
                    .iter()
                    .any(|m: &PlaylistMedia| same_path(&m.path, &item.path))
            {
                scanned.push(item);
            }
        }
    }
    scanned.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.extend(scanned);
    out
}

impl Library {
    fn storage_path() -> io::Result<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("找不到本地应用数据目录"))?;
        Ok(PathBuf::from(base).join("KTP-Island").join("library.tsv"))
    }

    pub fn initial() -> Self {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return Self::default();
        }
        match Self::storage_path().and_then(|p| Self::read(&p)) {
            Ok(mut lib) => {
                lib.rescan();
                lib
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                eprintln!("读取媒体库记录失败，使用空列表：{e}");
                Self::default()
            }
        }
    }

    fn read(path: &Path) -> io::Result<Self> {
        let data = fs::read_to_string(path)?;
        let mut lib = Self::default();
        for line in data.lines() {
            let mut parts = line.split('\t');
            match parts.next() {
                Some("R") => {
                    let Some(time) = parts.next().and_then(|s| s.parse::<f64>().ok()) else {
                        continue;
                    };
                    let Some(duration) = parts.next().and_then(|s| s.parse::<f64>().ok()) else {
                        continue;
                    };
                    let Some(raw) = parts.next() else {
                        continue;
                    };
                    if time.is_finite()
                        && duration.is_finite()
                        && !raw.is_empty()
                        && lib.recent.len() < MAX_RECENT
                    {
                        let p = PathBuf::from(raw);
                        if validate_media(&p).is_ok()
                            && !lib.recent.iter().any(|r| same_path(&r.path, &p))
                        {
                            lib.recent.push(RecentItem {
                                path: p,
                                time: time.max(0.),
                                duration: duration.max(0.),
                            });
                        }
                    }
                }
                Some("P") => {
                    if let Some(raw_name) = parts.next() {
                        let name = sanitize_name(raw_name);
                        if !name.is_empty() {
                            lib.playlists.push(Playlist {
                                name,
                                folders: Vec::new(),
                                files: Vec::new(),
                            });
                        }
                    }
                }
                Some("PD") => {
                    if let Some(raw) = parts.next()
                        && !raw.is_empty()
                        && let Some(pl) = lib.playlists.last_mut()
                    {
                        let p = PathBuf::from(raw);
                        if !pl.folders.iter().any(|f| same_path(f, &p)) {
                            pl.folders.push(p);
                        }
                    }
                }
                Some("PF") => {
                    if let Some(raw) = parts.next()
                        && !raw.is_empty()
                        && let Some(pl) = lib.playlists.last_mut()
                    {
                        let p = PathBuf::from(raw);
                        if validate_media(&p).is_ok() && !pl.files.iter().any(|f| same_path(f, &p))
                        {
                            pl.files.push(p);
                        }
                    }
                }
                // Backward compatibility: migrate legacy linked folders into playlists.
                Some("F") => {
                    if let Some(raw) = parts.next()
                        && !raw.is_empty()
                    {
                        let p = PathBuf::from(raw);
                        let exists = lib
                            .playlists
                            .iter()
                            .any(|pl| pl.folders.len() == 1 && pl.files.is_empty() && same_path(&pl.folders[0], &p));
                        if !exists {
                            lib.playlists.push(Playlist {
                                name: file_label(&p),
                                folders: vec![p],
                                files: Vec::new(),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(lib)
    }

    pub fn save(&self) {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return;
        }
        if let Ok(path) = Self::storage_path()
            && let Err(e) = self.write(&path)
        {
            eprintln!("保存媒体库记录失败：{e}");
        }
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for r in &self.recent {
            let raw = r.path.to_string_lossy();
            if raw.contains(['\t', '\r', '\n']) {
                continue;
            }
            out.push_str(&format!("R\t{:.3}\t{:.3}\t{raw}\n", r.time, r.duration));
        }
        for pl in &self.playlists {
            let name = sanitize_name(&pl.name);
            if name.is_empty() {
                continue;
            }
            out.push_str(&format!("P\t{name}\n"));
            for dir in &pl.folders {
                let raw = dir.to_string_lossy();
                if !raw.contains(['\t', '\r', '\n']) {
                    out.push_str(&format!("PD\t{raw}\n"));
                }
            }
            for file in &pl.files {
                let raw = file.to_string_lossy();
                if !raw.contains(['\t', '\r', '\n']) {
                    out.push_str(&format!("PF\t{raw}\n"));
                }
            }
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, out)?;
        fs::rename(temp, path)
    }

    pub fn record_recent(&mut self, path: &Path, time: f64, duration: f64) {
        if let Some(pos) = self.recent.iter().position(|r| same_path(&r.path, path)) {
            // Opening a file before its first playback update keeps the saved position.
            let opening = time == 0. && duration == 0.;
            let prev = &self.recent[pos];
            if pos == 0 && (opening || (prev.time == time && prev.duration == duration)) {
                return;
            }
            let mut item = self.recent.remove(pos);
            if duration > 0. {
                item.duration = duration;
            }
            if !opening {
                item.time = time;
            }
            self.recent.insert(0, item);
        } else {
            self.recent.insert(
                0,
                RecentItem {
                    path: path.to_path_buf(),
                    time: time.max(0.),
                    duration: duration.max(0.),
                },
            );
            self.recent.truncate(MAX_RECENT);
        }
        self.save();
    }

    pub fn frame_ms(&self, path: &Path) -> Option<u64> {
        if is_audio(path) || is_stream_url(path) {
            return None;
        }
        let item = self.recent.iter().find(|r| same_path(&r.path, path))?;
        if item.time == 0. && item.duration == 0. {
            return None;
        }
        let ms = (item.time * 1000.).round() as u64;
        // EOF is just past the last displayable frame.
        Some(if item.duration > 0. {
            ms.min(((item.duration * 1000.).round() as u64).saturating_sub(1))
        } else {
            ms
        })
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
        self.save();
    }

    pub fn create_playlist(
        &mut self,
        name: String,
        folders: Vec<PathBuf>,
        files: Vec<PathBuf>,
    ) -> usize {
        let folders = dedup_paths(folders);
        let files = dedup_paths(
            files
                .into_iter()
                .filter(|p| validate_media(p).is_ok())
                .collect(),
        );
        let mut clean = sanitize_name(&name);
        if clean.is_empty() {
            clean = folders
                .first()
                .or(files.first())
                .map(|p| file_label(p))
                .unwrap_or_else(|| format!("播放列表 {}", self.playlists.len() + 1));
        }
        self.playlists.push(Playlist {
            name: clean,
            folders,
            files,
        });
        let idx = self.playlists.len() - 1;
        self.select_source(HomeSource::Playlist(idx));
        self.save();
        idx
    }

    pub fn update_playlist(
        &mut self,
        idx: usize,
        name: String,
        folders: Vec<PathBuf>,
        files: Vec<PathBuf>,
    ) {
        let Some(pl) = self.playlists.get_mut(idx) else {
            return;
        };
        let folders = dedup_paths(folders);
        let files = dedup_paths(
            files
                .into_iter()
                .filter(|p| validate_media(p).is_ok())
                .collect(),
        );
        let mut clean = sanitize_name(&name);
        if clean.is_empty() {
            clean = folders
                .first()
                .or(files.first())
                .map(|p| file_label(p))
                .unwrap_or_else(|| pl.name.clone());
        }
        pl.name = clean;
        pl.folders = folders;
        pl.files = files;
        self.select_source(HomeSource::Playlist(idx));
        self.save();
    }

    /// Convenience helper for drag-dropping a directory onto the window.
    pub fn add_folder(&mut self, dir: PathBuf) -> usize {
        if let Some(existing) = self.playlists.iter().position(|pl| {
            pl.folders.len() == 1 && pl.files.is_empty() && same_path(&pl.folders[0], &dir)
        }) {
            self.select_source(HomeSource::Playlist(existing));
            return existing;
        }
        let name = file_label(&dir);
        self.create_playlist(name, vec![dir], Vec::new())
    }

    pub fn remove_playlist(&mut self, idx: usize) {
        if idx >= self.playlists.len() {
            return;
        }
        self.playlists.remove(idx);
        self.source = match self.source {
            HomeSource::Recent => HomeSource::Recent,
            HomeSource::Playlist(cur) if cur == idx => HomeSource::Recent,
            HomeSource::Playlist(cur) if cur > idx => HomeSource::Playlist(cur - 1),
            HomeSource::Playlist(cur) => HomeSource::Playlist(cur),
        };
        if self.playlists.is_empty() {
            self.last_playlist = 0;
        } else if self.last_playlist >= self.playlists.len() {
            self.last_playlist = self.playlists.len() - 1;
        } else if self.last_playlist > idx {
            self.last_playlist -= 1;
        }
        self.rescan();
        self.save();
    }

    pub fn select_source(&mut self, source: HomeSource) {
        self.source = match source {
            HomeSource::Playlist(idx) if idx < self.playlists.len() => {
                self.last_playlist = idx;
                HomeSource::Playlist(idx)
            }
            _ => HomeSource::Recent,
        };
        self.rescan();
    }

    pub fn selected_playlist_index(&self) -> Option<usize> {
        if self.playlists.is_empty() {
            return None;
        }
        match self.source {
            HomeSource::Playlist(idx) if idx < self.playlists.len() => Some(idx),
            _ => Some(self.last_playlist.min(self.playlists.len() - 1)),
        }
    }

    pub fn selected_playlist(&self) -> Option<&Playlist> {
        self.selected_playlist_index()
            .and_then(|idx| self.playlists.get(idx))
    }

    pub fn rescan(&mut self) {
        self.playlist_media = match self.source {
            HomeSource::Recent => Vec::new(),
            HomeSource::Playlist(idx) => self
                .playlists
                .get(idx)
                .map(scan_playlist)
                .unwrap_or_default(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_frame_survives_reload_and_tracks_replays_through_the_end() {
        let tsv = std::env::temp_dir().join(format!("ktp-frames-{}.tsv", std::process::id()));
        let path = Path::new("试映.mp4");
        let mut lib = Library::default();
        lib.record_recent(path, 0., 0.);
        assert_eq!(lib.frame_ms(path), None);
        lib.record_recent(path, 4.752, 12.);
        lib.record_recent(Path::new("音乐.flac"), 9., 31.);
        lib.write(&tsv).unwrap();
        let mut loaded = Library::read(&tsv).unwrap();
        fs::remove_file(tsv).unwrap();
        assert_eq!(loaded.frame_ms(Path::new("音乐.flac")), None);
        assert_eq!(loaded.frame_ms(path), Some(4752));
        loaded.record_recent(path, 0., 0.);
        assert_eq!(loaded.recent[0].path, path);
        assert_eq!(loaded.frame_ms(path), Some(4752));
        loaded.record_recent(path, 12., 12.);
        assert_eq!(loaded.frame_ms(path), Some(11999));
        loaded.record_recent(path, 0., 12.);
        assert_eq!(loaded.frame_ms(path), Some(0));
        assert_eq!(loaded.recent.len(), 2);
    }

    #[test]
    fn playlists_support_folders_files_streams_persistence_and_legacy_migration() {
        let dir = std::env::temp_dir().join(format!("ktp-lib-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sub = dir.join("extra");
        fs::create_dir_all(&sub).unwrap();
        fs::write(dir.join("B_Movie.mkv"), b"12345678").unwrap();
        fs::write(dir.join("a_clip.mp4"), b"1234").unwrap();
        fs::write(dir.join("电影原声.FLAC"), b"audio").unwrap();
        fs::write(dir.join("notes.txt"), b"ignore").unwrap();
        let single_file = sub.join("单集.mp4");
        fs::write(&single_file, b"single").unwrap();
        let stream = validate_stream_url("https://live.example.com/channel/master.m3u8?k=1").unwrap();
        assert!(validate_stream_url("https://example.com/archive.zip").is_err());
        assert!(validate_stream_url("not a url").is_err());

        let mut lib = Library::default();
        lib.record_recent(&dir.join("a_clip.mp4"), 12.5, 120.);
        lib.record_recent(&dir.join("B_Movie.mkv"), 45., 3600.);
        assert_eq!(lib.recent.len(), 2);
        assert_eq!(file_label(&lib.recent[0].path), "B_Movie.mkv");

        let idx = lib.create_playlist(
            "周末影院".into(),
            vec![dir.clone()],
            vec![stream.clone(), single_file.clone()],
        );
        assert_eq!(idx, 0);
        assert_eq!(lib.source, HomeSource::Playlist(0));
        assert_eq!(lib.playlists[0].name, "周末影院");
        // Explicit items come first (stream + single file), followed by scanned folder files.
        assert_eq!(lib.playlist_media.len(), 5);
        assert!(lib.playlist_media[0].is_stream);
        assert_eq!(lib.playlist_media[0].name, "master.m3u8");
        assert_eq!(lib.playlist_media[1].name, "单集.mp4");
        assert_eq!(lib.playlist_media[2].name, "a_clip.mp4");
        assert_eq!(lib.playlist_media[3].name, "B_Movie.mkv");
        assert_eq!(lib.playlist_media[4].name, "电影原声.FLAC");

        let tsv = dir.join("library.tsv");
        lib.write(&tsv).unwrap();
        let mut loaded = Library::read(&tsv).unwrap();
        assert_eq!(loaded.recent.len(), 2);
        assert_eq!(loaded.playlists.len(), 1);
        assert_eq!(loaded.playlists[0].name, "周末影院");
        loaded.select_source(HomeSource::Playlist(0));
        assert_eq!(loaded.playlist_media.len(), 5);

        // Legacy F\t lines migrate automatically into playlists on read.
        let legacy_tsv = dir.join("legacy.tsv");
        fs::write(&legacy_tsv, format!("F\t{}\n", dir.display())).unwrap();
        let mut migrated = Library::read(&legacy_tsv).unwrap();
        assert_eq!(migrated.playlists.len(), 1);
        assert_eq!(migrated.playlists[0].folders, vec![dir.clone()]);
        migrated.select_source(HomeSource::Playlist(0));
        assert_eq!(migrated.playlist_media.len(), 3);

        loaded.remove_playlist(0);
        assert_eq!(loaded.source, HomeSource::Recent);
        assert!(loaded.playlists.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stress_large_folder_scan_and_dedup_stays_fast_and_blocks_disguised_archives() {
        let dir = std::env::temp_dir().join(format!("ktp-stress-lib-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Populate 1,500 files: 750 valid media + 700 non-media + 50 zip-disguised .mp4 files.
        for i in 0..750 {
            let ext = if i % 2 == 0 { "mp4" } else { "flac" };
            fs::write(dir.join(format!("media_{i:04}.{ext}")), b"ok").unwrap();
        }
        for i in 0..700 {
            fs::write(dir.join(format!("sidecar_{i:04}.jpg")), b"img").unwrap();
        }
        for i in 0..50 {
            fs::write(dir.join(format!("trap_{i:02}.mp4")), b"PK\x03\x04zip-trap").unwrap();
        }

        let start = std::time::Instant::now();
        let scanned = scan_folder(&dir);
        let scan_ms = start.elapsed().as_millis();
        assert_eq!(scanned.len(), 750, "must accept only the 750 real media files");
        assert!(
            scan_ms < 2000,
            "scanning 1,500 files took too long: {scan_ms} ms"
        );

        // Stress O(N) deduplication on 4,000 paths with case variants.
        let mut raw = Vec::with_capacity(4000);
        for i in 0..2000 {
            raw.push(dir.join(format!("Clip_{i:04}.mp4")));
            raw.push(dir.join(format!("clip_{i:04}.MP4")));
        }
        let d_start = std::time::Instant::now();
        let deduped = dedup_paths(raw);
        let d_ms = d_start.elapsed().as_millis();
        assert_eq!(deduped.len(), if cfg!(windows) { 2000 } else { 4000 });
        assert!(d_ms < 250, "dedup_paths regressed to quadratic: {d_ms} ms");

        let _ = fs::remove_dir_all(&dir);
    }
}

use rune::{ColorScheme, WindowBackdrop};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    Video,
    System,
    Mint,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayOrder {
    #[default]
    Sequential,
    LoopAll,
    LoopOne,
    Shuffle,
}

impl PlayOrder {
    pub fn next(self) -> Self {
        match self {
            Self::Sequential => Self::LoopAll,
            Self::LoopAll => Self::LoopOne,
            Self::LoopOne => Self::Shuffle,
            Self::Shuffle => Self::Sequential,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sequential => "顺序播放",
            Self::LoopAll => "列表循环",
            Self::LoopOne => "单集循环",
            Self::Shuffle => "随机播放",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextScale {
    Compact,
    #[default]
    Standard,
    Comfortable,
    Large,
}

impl TextScale {
    pub fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.92,
            Self::Standard => 1.0,
            Self::Comfortable => 1.12,
            Self::Large => 1.24,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "紧凑",
            Self::Standard => "标准",
            Self::Comfortable => "舒适",
            Self::Large => "大号",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EqScopeMode {
    #[default]
    Global,
    Playlist,
    File,
}

impl EqScopeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Global => "全局",
            Self::Playlist => "按播放列表",
            Self::File => "按单个文件",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Global => "所有音乐与视频分别共用各自的全局均衡器配置",
            Self::Playlist => "每个播放列表独立保存专属均衡器，未归属列表的文件回退至全局",
            Self::File => "为每个音视频文件单独记忆均衡器曲线，首次打开时继承列表或全局配置",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EqScope {
    #[default]
    Audio,
    Video,
}

impl EqScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "音乐",
            Self::Video => "视频",
        }
    }

    pub fn panel_title(self) -> &'static str {
        match self {
            Self::Audio => "音乐均衡器",
            Self::Video => "视频均衡器",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EqPreset {
    #[default]
    Flat,
    Vocal,
    Bass,
    Cinema,
    Night,
    Pop,
    Rock,
    Jazz,
    Classical,
    Custom,
}

impl EqPreset {
    pub const ALL: [Self; 10] = [
        Self::Flat,
        Self::Vocal,
        Self::Bass,
        Self::Cinema,
        Self::Night,
        Self::Pop,
        Self::Rock,
        Self::Jazz,
        Self::Classical,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "原声",
            Self::Vocal => "人声清晰",
            Self::Bass => "低音增强",
            Self::Cinema => "影院声场",
            Self::Night => "夜间轻音",
            Self::Pop => "流行",
            Self::Rock => "摇滚",
            Self::Jazz => "爵士",
            Self::Classical => "古典",
            Self::Custom => "自定义",
        }
    }

    /// Gain curve in 0.5 dB integer steps (`-24..=24` -> `-12.0..=+12.0` dB).
    pub fn half_db_bands(self) -> [i8; ktp_core::EQ_BANDS] {
        match self {
            Self::Flat | Self::Custom => [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            Self::Vocal => [-4, -2, 0, 4, 8, 9, 6, 3, 0, -2],
            Self::Bass => [12, 11, 8, 4, 0, -1, 0, 2, 3, 2],
            Self::Cinema => [9, 7, 3, 0, -2, 1, 4, 7, 8, 6],
            Self::Night => [-8, -5, 0, 4, 6, 5, 2, -2, -5, -8],
            Self::Pop => [3, 6, 7, 3, -1, -2, 2, 5, 6, 4],
            Self::Rock => [9, 7, 3, -2, -3, 1, 5, 8, 9, 7],
            Self::Jazz => [5, 3, 1, 3, -2, -2, 1, 3, 5, 6],
            Self::Classical => [6, 4, 2, 0, -1, -1, 0, 3, 6, 7],
        }
    }

    fn from_str(raw: &str) -> Option<Self> {
        match raw {
            "Flat" => Some(Self::Flat),
            "Vocal" => Some(Self::Vocal),
            "Bass" => Some(Self::Bass),
            "Cinema" => Some(Self::Cinema),
            "Night" => Some(Self::Night),
            "Pop" => Some(Self::Pop),
            "Rock" => Some(Self::Rock),
            "Jazz" => Some(Self::Jazz),
            "Classical" => Some(Self::Classical),
            "Custom" => Some(Self::Custom),
            _ => None,
        }
    }

    fn match_bands(bands: [i8; ktp_core::EQ_BANDS]) -> Self {
        for preset in Self::ALL {
            if preset != Self::Custom && preset.half_db_bands() == bands {
                return preset;
            }
        }
        Self::Custom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EqualizerSettings {
    pub enabled: bool,
    pub preset: EqPreset,
    /// 10 ISO bands (`31..16K Hz`) stored in 0.5 dB steps (`-24..=24` -> `-12.0..=+12.0` dB).
    pub bands: [i8; ktp_core::EQ_BANDS],
}

impl EqualizerSettings {
    pub fn gains_db(self) -> [f32; ktp_core::EQ_BANDS] {
        self.bands.map(|v| f32::from(v) * 0.5)
    }

    pub fn active_gains_db(self) -> Option<[f32; ktp_core::EQ_BANDS]> {
        self.enabled.then(|| self.gains_db())
    }

    pub fn is_flat(self) -> bool {
        self.bands.iter().all(|&b| b == 0)
    }

    pub fn preamp_db(self) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let max_boost = self
            .bands
            .iter()
            .copied()
            .fold(0_i8, i8::max)
            .max(0) as f32
            * 0.5;
        -(max_boost * 0.65).clamp(0.0, 9.0)
    }

    pub fn set_band(&mut self, idx: usize, half_db: i8) {
        if idx >= self.bands.len() {
            return;
        }
        self.bands[idx] = half_db.clamp(-24, 24);
        self.enabled = true;
        self.preset = EqPreset::match_bands(self.bands);
    }

    pub fn reset(&mut self) {
        self.preset = EqPreset::Flat;
        self.bands = [0; ktp_core::EQ_BANDS];
    }

    fn format_bands(self) -> String {
        self.bands
            .iter()
            .map(i8::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }

    fn parse_bands(raw: &str) -> Option<[i8; ktp_core::EQ_BANDS]> {
        let mut out = [0_i8; ktp_core::EQ_BANDS];
        let mut iter = raw.split(',');
        for slot in &mut out {
            let v: i8 = iter.next()?.trim().parse().ok()?;
            *slot = v.clamp(-24, 24);
        }
        if iter.next().is_some() {
            return None;
        }
        Some(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub scheme: ColorScheme,
    pub accent: Accent,
    pub custom: u32,
    pub text_scale: TextScale,
    pub glass: bool,
    pub motion: bool,
    pub delay_ms: u32,
    pub volume_compact: bool,
    pub volume_percent: bool,
    pub start_expanded: bool,
    pub quiet_keys: bool,
    pub minimize_to_mini: bool,
    pub jump_secs: u32,
    pub volume_step: u32,
    pub wheel_volume: bool,
    pub remember_position: bool,
    pub online_lyrics: bool,
    pub play_order: PlayOrder,
    pub eq_scope_mode: EqScopeMode,
    pub audio_eq: EqualizerSettings,
    pub video_eq: EqualizerSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scheme: ColorScheme::System,
            accent: Accent::Video,
            custom: 0x8b9cff,
            text_scale: TextScale::Standard,
            glass: true,
            motion: true,
            delay_ms: 2400,
            volume_compact: true,
            volume_percent: false,
            start_expanded: false,
            quiet_keys: true,
            minimize_to_mini: false,
            jump_secs: 10,
            volume_step: 5,
            wheel_volume: true,
            remember_position: true,
            online_lyrics: true,
            play_order: PlayOrder::Sequential,
            eq_scope_mode: EqScopeMode::Global,
            audio_eq: EqualizerSettings::default(),
            video_eq: EqualizerSettings::default(),
        }
    }
}

impl Settings {
    pub fn backdrop(self) -> WindowBackdrop {
        if !self.glass {
            return WindowBackdrop::None;
        }
        if cfg!(windows) {
            WindowBackdrop::Mica
        } else if cfg!(target_os = "linux") {
            WindowBackdrop::Blur
        } else {
            WindowBackdrop::None
        }
    }

    fn path() -> io::Result<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("找不到本地应用数据目录"))?;
        Ok(PathBuf::from(base)
            .join("KTP-Island")
            .join("appearance.ini"))
    }
    pub fn initial() -> Self {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return Self::default();
        }
        static INITIAL: OnceLock<Settings> = OnceLock::new();
        *INITIAL.get_or_init(|| match Self::path().and_then(|p| Self::read(&p)) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                eprintln!("读取外观设置失败，使用默认主题：{e}");
                Self::default()
            }
        })
    }

    fn read(path: &Path) -> io::Result<Self> {
        let mut settings = Self::default();
        let data = fs::read_to_string(path)?;
        for line in data.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let invalid = || io::Error::new(io::ErrorKind::InvalidData, "外观设置值无效");
            let (key, v) = line.split_once('=').ok_or_else(invalid)?;
            match key {
                "theme" => {
                    settings.scheme = match v {
                        "System" => ColorScheme::System,
                        "Light" => ColorScheme::Light,
                        "Dark" => ColorScheme::Dark,
                        _ => return Err(invalid()),
                    }
                }
                "accent" => {
                    settings.accent = match v {
                        "Video" => Accent::Video,
                        "System" => Accent::System,
                        "Mint" => Accent::Mint,
                        "Custom" => Accent::Custom,
                        _ => return Err(invalid()),
                    }
                }
                "rgb" if v.len() == 6 => {
                    settings.custom = u32::from_str_radix(v, 16).map_err(|_| invalid())?
                }
                "text_scale" => {
                    settings.text_scale = match v {
                        "Compact" => TextScale::Compact,
                        "Standard" => TextScale::Standard,
                        "Comfortable" => TextScale::Comfortable,
                        "Large" => TextScale::Large,
                        _ => return Err(invalid()),
                    }
                }
                "glass" => settings.glass = v.parse().map_err(|_| invalid())?,
                "motion" => settings.motion = v.parse().map_err(|_| invalid())?,
                "idle" => {
                    settings.delay_ms = v
                        .parse::<u32>()
                        .ok()
                        .filter(|v| [1500, 2400, 4000, 6000].contains(v))
                        .ok_or_else(invalid)?
                }
                "volume_compact" => settings.volume_compact = v.parse().map_err(|_| invalid())?,
                "volume_percent" => settings.volume_percent = v.parse().map_err(|_| invalid())?,
                "start_expanded" => settings.start_expanded = v.parse().map_err(|_| invalid())?,
                "quiet_keys" => settings.quiet_keys = v.parse().map_err(|_| invalid())?,
                "minimize_to_mini" => {
                    settings.minimize_to_mini = v.parse().map_err(|_| invalid())?
                }
                "jump_secs" => {
                    settings.jump_secs = v
                        .parse::<u32>()
                        .ok()
                        .filter(|v| [5, 10, 15, 30].contains(v))
                        .ok_or_else(invalid)?
                }
                "volume_step" => {
                    settings.volume_step = v
                        .parse::<u32>()
                        .ok()
                        .filter(|v| [2, 5, 10].contains(v))
                        .ok_or_else(invalid)?
                }
                "wheel_volume" => settings.wheel_volume = v.parse().map_err(|_| invalid())?,
                "remember_position" => {
                    settings.remember_position = v.parse().map_err(|_| invalid())?
                }
                "online_lyrics" => settings.online_lyrics = v.parse().map_err(|_| invalid())?,
                "play_order" => {
                    settings.play_order = match v {
                        "Sequential" => PlayOrder::Sequential,
                        "LoopAll" => PlayOrder::LoopAll,
                        "LoopOne" => PlayOrder::LoopOne,
                        "Shuffle" => PlayOrder::Shuffle,
                        _ => return Err(invalid()),
                    }
                }
                "eq_scope_mode" => {
                    settings.eq_scope_mode = match v {
                        "Global" => EqScopeMode::Global,
                        "Playlist" => EqScopeMode::Playlist,
                        "File" => EqScopeMode::File,
                        _ => return Err(invalid()),
                    }
                }
                "audio_eq_enabled" => {
                    settings.audio_eq.enabled = v.parse().map_err(|_| invalid())?
                }
                "audio_eq_preset" => {
                    settings.audio_eq.preset = EqPreset::from_str(v).ok_or_else(invalid)?
                }
                "audio_eq_bands" => {
                    settings.audio_eq.bands = EqualizerSettings::parse_bands(v).ok_or_else(invalid)?
                }
                "video_eq_enabled" => {
                    settings.video_eq.enabled = v.parse().map_err(|_| invalid())?
                }
                "video_eq_preset" => {
                    settings.video_eq.preset = EqPreset::from_str(v).ok_or_else(invalid)?
                }
                "video_eq_bands" => {
                    settings.video_eq.bands = EqualizerSettings::parse_bands(v).ok_or_else(invalid)?
                }
                _ => return Err(invalid()),
            }
        }
        Ok(settings)
    }

    pub fn save(self) -> io::Result<()> {
        if cfg!(test) || cfg!(feature = "playback-test") {
            return Ok(());
        }
        self.write(&Self::path()?)
    }
    fn write(self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let data = format!(
            "theme={:?}\naccent={:?}\nrgb={:06x}\ntext_scale={:?}\nglass={}\nmotion={}\nidle={}\nvolume_compact={}\nvolume_percent={}\nstart_expanded={}\nquiet_keys={}\nminimize_to_mini={}\njump_secs={}\nvolume_step={}\nwheel_volume={}\nremember_position={}\nonline_lyrics={}\nplay_order={:?}\neq_scope_mode={:?}\naudio_eq_enabled={}\naudio_eq_preset={:?}\naudio_eq_bands={}\nvideo_eq_enabled={}\nvideo_eq_preset={:?}\nvideo_eq_bands={}\n",
            self.scheme,
            self.accent,
            self.custom,
            self.text_scale,
            self.glass,
            self.motion,
            self.delay_ms,
            self.volume_compact,
            self.volume_percent,
            self.start_expanded,
            self.quiet_keys,
            self.minimize_to_mini,
            self.jump_secs,
            self.volume_step,
            self.wheel_volume,
            self.remember_position,
            self.online_lyrics,
            self.play_order,
            self.eq_scope_mode,
            self.audio_eq.enabled,
            self.audio_eq.preset,
            self.audio_eq.format_bands(),
            self.video_eq.enabled,
            self.video_eq.preset,
            self.video_eq.format_bands()
        );
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, data)?;
        fs::rename(temp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reopen_appearance() {
        let path = std::env::temp_dir().join(format!("ktp-island-{}.ini", std::process::id()));
        let prefs = Settings {
            scheme: ColorScheme::Light,
            accent: Accent::Custom,
            custom: 0x053fc1,
            text_scale: TextScale::Comfortable,
            glass: false,
            motion: false,
            delay_ms: 4000,
            volume_compact: false,
            volume_percent: true,
            start_expanded: true,
            quiet_keys: false,
            minimize_to_mini: true,
            jump_secs: 15,
            volume_step: 10,
            wheel_volume: false,
            remember_position: false,
            online_lyrics: false,
            play_order: PlayOrder::Shuffle,
            eq_scope_mode: EqScopeMode::Playlist,
            audio_eq: EqualizerSettings {
                enabled: true,
                preset: EqPreset::Bass,
                bands: EqPreset::Bass.half_db_bands(),
            },
            video_eq: EqualizerSettings {
                enabled: true,
                preset: EqPreset::Custom,
                bands: [-4, -2, 0, 4, 7, 8, 5, 2, 0, -2],
            },
        };
        Settings::default().write(&path).unwrap();
        prefs.write(&path).unwrap();
        assert_eq!(Settings::read(&path).unwrap(), prefs);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn stress_corrupted_appearance_ini_fails_safely_without_panicking() {
        let dir = std::env::temp_dir().join(format!("ktp-ini-fuzz-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cases: &[&[u8]] = &[
            b"\xff\xfe\x00\x01binary-garbage",
            b"theme=Exploit\n",
            b"rgb=nothex\n",
            b"idle=99999999999999999999999\n",
            b"audio_eq_bands=1,2,3\n",
            b"unknown_key=123\n",
            b"text_scale=Giant\n",
        ];
        for (i, payload) in cases.iter().enumerate() {
            let p = dir.join(format!("bad-{i}.ini"));
            fs::write(&p, payload).unwrap();
            assert!(Settings::read(&p).is_err(), "bad case {i} should fail safely");
        }
        // Empty / comment-only ini safely resolves to defaults.
        let empty = dir.join("empty.ini");
        fs::write(&empty, "\n   \n").unwrap();
        assert_eq!(Settings::read(&empty).unwrap(), Settings::default());

        let _ = fs::remove_dir_all(&dir);
    }
}

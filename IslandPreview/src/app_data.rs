//! Application-owned data and cache root.
use std::io;
use std::path::PathBuf;

pub fn root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("KTP-Island"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config").join("KTP-Island"))
    }
}

pub fn dir() -> io::Result<PathBuf> {
    root().ok_or_else(|| io::Error::other("找不到本地应用数据目录"))
}

pub fn display_root() -> &'static str {
    if cfg!(windows) {
        r"%LOCALAPPDATA%\KTP-Island"
    } else {
        "~/.config/KTP-Island"
    }
}

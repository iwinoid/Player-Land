#![windows_subsystem = "windows"]

use std::ffi::{OsStr, c_void};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

const APP_NAME: &str = "Player Land";
const APP_VERSION: &str = "0.1.0";
const APP_PUBLISHER: &str = "Kennie";
const APP_HOMEPAGE: &str = "https://github.com/zhangyuzhangyu233";
const MAIN_EXE: &str = "PlayerLand.exe";
const TRAILER_MAGIC: &[u8; 8] = b"PLNDINST";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
struct InstallOptions {
    dir: PathBuf,
    desktop_shortcut: bool,
    start_menu_shortcut: bool,
    register_uninstall: bool,
    launch_after: bool,
}

fn default_install_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(local).join("Programs").join(APP_NAME)
    } else {
        PathBuf::from(r"C:\Player Land")
    }
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Extracts the ZIP payload appended to the end of this installer executable.
fn extract_embedded_zip(
    dest_zip: &Path,
    mut on_progress: impl FnMut(u32),
) -> Result<(), String> {
    let exe_path = std::env::current_exe().map_err(|e| format!("无法读取安装程序路径：{e}"))?;
    let mut f = File::open(&exe_path).map_err(|e| format!("无法打开安装程序：{e}"))?;
    let total_len = f
        .metadata()
        .map_err(|e| format!("无法获取安装程序大小：{e}"))?
        .len();
    if total_len < 16 {
        return Err("安装包数据损坏（缺少尾部校验信息）".into());
    }
    f.seek(SeekFrom::End(-16))
        .map_err(|e| format!("无法定位安装包载荷：{e}"))?;
    let mut trailer = [0u8; 16];
    f.read_exact(&mut trailer)
        .map_err(|e| format!("无法读取安装包校验信息：{e}"))?;
    if &trailer[8..16] != TRAILER_MAGIC {
        return Err("此安装程序未附带安装包数据，请重新构建安装包。".into());
    }
    let payload_len = u64::from_le_bytes(trailer[0..8].try_into().unwrap());
    if payload_len == 0 || payload_len + 16 > total_len {
        return Err("安装包内嵌数据长度异常。".into());
    }
    let payload_start = total_len - 16 - payload_len;
    f.seek(SeekFrom::Start(payload_start))
        .map_err(|e| format!("无法跳转到内嵌数据：{e}"))?;

    let mut out = File::create(dest_zip).map_err(|e| format!("无法创建临时文件：{e}"))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut remaining = payload_len;
    let mut copied: u64 = 0;
    let mut checked_magic = false;
    while remaining > 0 {
        let to_read = remaining.min(buf.len() as u64) as usize;
        let n = f
            .read(&mut buf[..to_read])
            .map_err(|e| format!("读取安装包数据失败：{e}"))?;
        if n == 0 {
            return Err("安装包数据不完整。".into());
        }
        if !checked_magic {
            checked_magic = true;
            if !buf[..n].starts_with(b"PK\x03\x04") {
                return Err("内嵌安装包格式无效（非 ZIP 载荷）。".into());
            }
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("写入临时安装包失败：{e}"))?;
        remaining -= n as u64;
        copied += n as u64;
        let pct = 5 + ((copied as f64 / payload_len as f64) * 35.0) as u32;
        on_progress(pct.min(40));
    }
    out.flush()
        .map_err(|e| format!("保存临时安装包失败：{e}"))?;
    Ok(())
}

fn extract_zip_to(zip_path: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| format!("无法创建目标目录：{e}"))?;
    if let Ok(status) = Command::new("tar.exe")
        .arg("-xf")
        .arg(zip_path)
        .arg("-C")
        .arg(dest)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        && status.success()
    {
        return Ok(());
    }
    let ps = format!(
        "Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
        ps_quote(&zip_path.to_string_lossy()),
        ps_quote(&dest.to_string_lossy())
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("解压安装文件失败：{e}"))?;
    if !status.success() {
        return Err("解压安装文件失败，请检查磁盘空间或目录权限。".into());
    }
    Ok(())
}

fn copy_dir_contents(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("无法创建目录 {}：{e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("无法读取解压目录：{e}"))? {
        let entry = entry.map_err(|e| format!("遍历文件失败：{e}"))?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_contents(&p, &target)?;
        } else {
            fs::copy(&p, &target).map_err(|e| {
                format!(
                    "无法写入 {}（请先关闭正在运行的 Player Land）：{e}",
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

fn write_uninstaller(install_dir: &Path) -> Result<PathBuf, String> {
    let uninstall_ps1 = install_dir.join("Uninstall.ps1");
    let dir_q = ps_quote(&install_dir.to_string_lossy());
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms\r\n\
         $res = [System.Windows.Forms.MessageBox]::Show('确定要卸载 {APP_NAME} ({APP_VERSION}) 吗？\r\n（您的个人设置与播放列表记录可按需保留）', '卸载 {APP_NAME}', [System.Windows.Forms.MessageBoxButtons]::YesNo, [System.Windows.Forms.MessageBoxIcon]::Question)\r\n\
         if ($res -ne [System.Windows.Forms.DialogResult]::Yes) {{ exit 0 }}\r\n\
         Get-Process -Name 'PlayerLand','KTP-Island' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue\r\n\
         Start-Sleep -Milliseconds 350\r\n\
         $desktopLnk = Join-Path ([Environment]::GetFolderPath('Desktop')) '{APP_NAME}.lnk'\r\n\
         $startDir = Join-Path ([Environment]::GetFolderPath('Programs')) '{APP_NAME}'\r\n\
         Remove-Item -LiteralPath $desktopLnk -Force -ErrorAction SilentlyContinue\r\n\
         Remove-Item -LiteralPath $startDir -Recurse -Force -ErrorAction SilentlyContinue\r\n\
         Remove-Item -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PlayerLand' -Force -ErrorAction SilentlyContinue\r\n\
         $installDir = {dir_q}\r\n\
         Start-Process -FilePath 'cmd.exe' -WindowStyle Hidden -ArgumentList \"/c ping 127.0.0.1 -n 2 >nul & rmdir /s /q `\"$installDir`\"\"\r\n\
         [System.Windows.Forms.MessageBox]::Show('{APP_NAME} 已完成卸载。', '卸载完成', [System.Windows.Forms.MessageBoxButtons]::OK, [System.Windows.Forms.MessageBoxIcon]::Information) | Out-Null\r\n"
    );
    fs::write(&uninstall_ps1, script.as_bytes())
        .map_err(|e| format!("无法生成卸载脚本：{e}"))?;
    Ok(uninstall_ps1)
}

fn register_shortcuts_and_uninstall(
    opts: &InstallOptions,
    exe_path: &Path,
    uninstall_ps1: &Path,
    size_kb: u64,
) -> Result<(), String> {
    if !opts.desktop_shortcut && !opts.start_menu_shortcut && !opts.register_uninstall {
        return Ok(());
    }
    let exe_q = ps_quote(&exe_path.to_string_lossy());
    let dir_q = ps_quote(&opts.dir.to_string_lossy());
    let uninst_q = ps_quote(&uninstall_ps1.to_string_lossy());
    let mut ps = String::from("$ErrorActionPreference = 'Stop'\r\n$ws = New-Object -ComObject WScript.Shell\r\n");

    if opts.desktop_shortcut {
        ps.push_str(&format!(
            "$d = Join-Path ([Environment]::GetFolderPath('Desktop')) '{APP_NAME}.lnk'\r\n\
             $s = $ws.CreateShortcut($d)\r\n\
             $s.TargetPath = {exe_q}\r\n\
             $s.WorkingDirectory = {dir_q}\r\n\
             $s.IconLocation = ({exe_q} + ',0')\r\n\
             $s.Description = '{APP_NAME} 原生影音播放器'\r\n\
             $s.Save()\r\n"
        ));
    }
    if opts.start_menu_shortcut {
        ps.push_str(&format!(
            "$sm = Join-Path ([Environment]::GetFolderPath('Programs')) '{APP_NAME}'\r\n\
             New-Item -ItemType Directory -Force -Path $sm | Out-Null\r\n\
             $s1 = $ws.CreateShortcut((Join-Path $sm '{APP_NAME}.lnk'))\r\n\
             $s1.TargetPath = {exe_q}\r\n\
             $s1.WorkingDirectory = {dir_q}\r\n\
             $s1.IconLocation = ({exe_q} + ',0')\r\n\
             $s1.Save()\r\n\
             $s2 = $ws.CreateShortcut((Join-Path $sm '卸载 {APP_NAME}.lnk'))\r\n\
             $s2.TargetPath = 'powershell.exe'\r\n\
             $s2.Arguments = ('-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"' + {uninst_q} + '\"')\r\n\
             $s2.IconLocation = ({exe_q} + ',0')\r\n\
             $s2.Save()\r\n"
        ));
    }
    if opts.register_uninstall {
        ps.push_str(&format!(
            "$reg = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PlayerLand'\r\n\
             New-Item -Path $reg -Force | Out-Null\r\n\
             Set-ItemProperty -Path $reg -Name 'DisplayName' -Value '{APP_NAME}'\r\n\
             Set-ItemProperty -Path $reg -Name 'DisplayVersion' -Value '{APP_VERSION}'\r\n\
             Set-ItemProperty -Path $reg -Name 'Publisher' -Value '{APP_PUBLISHER}'\r\n\
             Set-ItemProperty -Path $reg -Name 'URLInfoAbout' -Value '{APP_HOMEPAGE}'\r\n\
             Set-ItemProperty -Path $reg -Name 'InstallLocation' -Value {dir_q}\r\n\
             Set-ItemProperty -Path $reg -Name 'DisplayIcon' -Value ({exe_q} + ',0')\r\n\
             Set-ItemProperty -Path $reg -Name 'UninstallString' -Value ('powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"' + {uninst_q} + '\"')\r\n\
             Set-ItemProperty -Path $reg -Name 'EstimatedSize' -Type DWord -Value {size_kb}\r\n\
             Set-ItemProperty -Path $reg -Name 'NoModify' -Type DWord -Value 1\r\n\
             Set-ItemProperty -Path $reg -Name 'NoRepair' -Type DWord -Value 1\r\n"
        ));
    }

    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("写入快捷方式或卸载信息失败：{e}"))?;
    if !status.success() {
        return Err("创建快捷方式或注册卸载项失败。".into());
    }
    Ok(())
}

fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(path) else {
        return 0;
    };
    let mut sum = 0;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            sum += dir_size_bytes(&p);
        } else if let Ok(m) = entry.metadata() {
            sum += m.len();
        }
    }
    sum
}

fn perform_install(
    opts: &InstallOptions,
    mut report: impl FnMut(u32, &str),
) -> Result<PathBuf, String> {
    if opts.dir.as_os_str().is_empty() {
        return Err("请选择有效的安装目录。".into());
    }
    let stage = std::env::temp_dir().join(format!("PlayerLand-Setup-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("无法创建临时目录：{e}"))?;

    let zip_path = stage.join("payload.zip");
    let extract_dir = stage.join("extracted");

    report(5, "正在读取安装包数据…");
    extract_embedded_zip(&zip_path, |pct| report(pct, "正在读取安装包数据…"))?;

    report(45, "正在解压程序文件，请稍候…");
    extract_zip_to(&zip_path, &extract_dir)?;

    // Unwrap single top-level folder inside ZIP (e.g. `PlayerLand\`).
    let payload_root = {
        let direct = extract_dir.join(MAIN_EXE);
        if direct.is_file() {
            extract_dir.clone()
        } else {
            fs::read_dir(&extract_dir)
                .ok()
                .and_then(|rd| {
                    rd.flatten()
                        .map(|e| e.path())
                        .find(|p| p.is_dir() && p.join(MAIN_EXE).is_file())
                })
                .ok_or_else(|| "安装包内未找到 PlayerLand.exe".to_owned())?
        }
    };

    report(75, "正在复制到目标安装目录…");
    copy_dir_contents(&payload_root, &opts.dir)?;

    report(88, "正在生成卸载程序与快捷方式…");
    let uninstall_ps1 = write_uninstaller(&opts.dir)?;
    let exe_path = opts.dir.join(MAIN_EXE);
    let size_kb = (dir_size_bytes(&opts.dir) / 1024).max(1024);
    register_shortcuts_and_uninstall(opts, &exe_path, &uninstall_ps1, size_kb)?;

    let _ = fs::remove_dir_all(&stage);
    report(100, "安装完成！");

    if opts.launch_after && exe_path.is_file() {
        let _ = Command::new(&exe_path).current_dir(&opts.dir).spawn();
    }
    Ok(exe_path)
}

// ── Native Win32 DPI-Aware Setup Wizard GUI (ComCtl32 v6, zero external crates) ────────

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hmenu = *mut c_void;
type Hfont = *mut c_void;
type Hbrush = *mut c_void;
type Hicon = *mut c_void;
type Hcursor = *mut c_void;
type Hdc = *mut c_void;

const WS_OVERLAPPED: u32 = 0x0000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_PUSHBUTTON: u32 = 0x0000;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const SS_ICON: u32 = 0x0003;
const ES_AUTOHSCROLL: u32 = 0x0080;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_APP: u32 = 0x8000;
const WM_APP_PROGRESS: u32 = WM_APP + 1;
const WM_APP_DONE: u32 = WM_APP + 2;
const WM_APP_ERROR: u32 = WM_APP + 3;

const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;
const PBM_SETRANGE: u32 = 0x0401;
const PBM_SETPOS: u32 = 0x0402;
const STM_SETICON: u32 = 0x0170;

const ID_EDIT_DIR: usize = 101;
const ID_BTN_BROWSE: usize = 102;
const ID_CHK_DESKTOP: usize = 103;
const ID_CHK_START: usize = 104;
const ID_CHK_LAUNCH: usize = 105;
const ID_PROGRESS: usize = 106;
const ID_STATUS: usize = 107;
const ID_BTN_INSTALL: usize = 108;
const ID_BTN_CANCEL: usize = 109;

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: Hicon,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
struct InitCommonControlsEx {
    dw_size: u32,
    dw_icc: u32,
}

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: Hwnd,
    pidl_root: *const c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: *const c_void,
    l_param: isize,
    i_image: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: Hmenu,
        instance: Hinstance,
        param: *mut c_void,
    ) -> Hwnd;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn EnableWindow(hwnd: Hwnd, enable: i32) -> i32;
    fn GetDlgItem(hwnd: Hwnd, id: i32) -> Hwnd;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, utype: u32) -> i32;
    fn LoadCursorW(instance: Hinstance, name: *const u16) -> Hcursor;
    fn LoadImageW(
        instance: Hinstance,
        name: *const u16,
        img_type: u32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> *mut c_void;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDpiForSystem() -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        ori: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_prec: u32,
        clip_prec: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Hfont;
    fn CreateSolidBrush(color: u32) -> Hbrush;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn SetTextColor(hdc: Hdc, color: u32) -> u32;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn InitCommonControlsEx(icc: *const InitCommonControlsEx) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoTaskMemFree(pv: *mut c_void);
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

struct UiShared {
    installing: bool,
    finished: bool,
    status_text: String,
    error_text: Option<String>,
    bg_brush: usize,
}

static SHARED: std::sync::OnceLock<Arc<Mutex<UiShared>>> = std::sync::OnceLock::new();

fn shared() -> &'static Arc<Mutex<UiShared>> {
    SHARED.get_or_init(|| {
        let brush = unsafe { CreateSolidBrush(0x00FBF9F8) } as usize;
        Arc::new(Mutex::new(UiShared {
            installing: false,
            finished: false,
            status_text: "准备就绪，将安装至您的用户目录（无需管理员权限）。".into(),
            error_text: None,
            bg_brush: brush,
        }))
    })
}

fn s_px(v: i32, dpi: u32) -> i32 {
    ((v as i64 * dpi as i64) / 96) as i32
}

unsafe fn set_font(hwnd: Hwnd, font: Hfont) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}

unsafe fn browse_folder(owner: Hwnd) -> Option<PathBuf> {
    let mut display = [0u16; 260];
    let title = wide("选择 Player Land 安装目录");
    let mut bi = BrowseInfoW {
        hwnd_owner: owner,
        pidl_root: std::ptr::null(),
        psz_display_name: display.as_mut_ptr(),
        lpsz_title: title.as_ptr(),
        ul_flags: 0x0001 | 0x0040, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
        lpfn: std::ptr::null(),
        l_param: 0,
        i_image: 0,
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&mut bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = [0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
        CoTaskMemFree(pidl);
        if ok == 0 {
            return None;
        }
        let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
        let chosen = PathBuf::from(String::from_utf16_lossy(&path_buf[..len]));
        let has_name = chosen
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(APP_NAME));
        Some(if has_name { chosen } else { chosen.join(APP_NAME) })
    }
}

unsafe extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        let dpi = GetDpiForSystem().max(96);
        let sc = |v: i32| s_px(v, dpi);
        match msg {
            WM_CREATE => {
                let hinst = GetModuleHandleW(std::ptr::null());
                let font_face = wide("Microsoft YaHei UI");
                let f_title = CreateFontW(
                    -sc(20), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, font_face.as_ptr(),
                );
                let f_body = CreateFontW(
                    -sc(13), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, font_face.as_ptr(),
                );
                let f_sub = CreateFontW(
                    -sc(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, font_face.as_ptr(),
                );

                // Embedded 48x48 Player Land icon in header.
                let icon_ctrl = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    std::ptr::null(),
                    WS_CHILD | WS_VISIBLE | SS_ICON,
                    sc(24),
                    sc(22),
                    sc(48),
                    sc(48),
                    hwnd,
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                let hicon = LoadImageW(hinst, 1usize as *const u16, 1, sc(48), sc(48), 0);
                if !hicon.is_null() {
                    SendMessageW(icon_ctrl, STM_SETICON, hicon as usize, 0);
                }

                let title = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    wide(&format!("{APP_NAME}  v{APP_VERSION}")).as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    sc(86),
                    sc(22),
                    sc(390),
                    sc(28),
                    hwnd,
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(title, f_title);

                let subtitle = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    wide("原生影音播放器 · 灵动播放岛、双轨悬浮播放与 10 段实时均衡器").as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    sc(86),
                    sc(50),
                    sc(400),
                    sc(20),
                    hwnd,
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(subtitle, f_sub);

                let lbl_dir = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    wide("安装位置").as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    sc(24),
                    sc(92),
                    sc(120),
                    sc(20),
                    hwnd,
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(lbl_dir, f_body);

                let default_dir = default_install_dir();
                let edit_dir = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    wide("EDIT").as_ptr(),
                    wide(&default_dir.to_string_lossy()).as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                    sc(24),
                    sc(116),
                    sc(378),
                    sc(28),
                    hwnd,
                    ID_EDIT_DIR as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(edit_dir, f_body);

                let btn_browse = CreateWindowExW(
                    0,
                    wide("BUTTON").as_ptr(),
                    wide("浏览…").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                    sc(410),
                    sc(115),
                    sc(82),
                    sc(30),
                    hwnd,
                    ID_BTN_BROWSE as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(btn_browse, f_body);

                let make_chk = |id: usize, label: &str, y: i32| {
                    let c = CreateWindowExW(
                        0,
                        wide("BUTTON").as_ptr(),
                        wide(label).as_ptr(),
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
                        sc(24),
                        sc(y),
                        sc(360),
                        sc(22),
                        hwnd,
                        id as Hmenu,
                        hinst,
                        std::ptr::null_mut(),
                    );
                    set_font(c, f_body);
                    SendMessageW(c, BM_SETCHECK, BST_CHECKED, 0);
                };
                make_chk(ID_CHK_DESKTOP, "创建桌面快捷方式", 160);
                make_chk(ID_CHK_START, "创建开始菜单快捷方式与卸载入口", 188);
                make_chk(ID_CHK_LAUNCH, "安装完成后立即启动 Player Land", 216);

                let progress = CreateWindowExW(
                    0,
                    wide("msctls_progress32").as_ptr(),
                    std::ptr::null(),
                    WS_CHILD | WS_VISIBLE,
                    sc(24),
                    sc(256),
                    sc(468),
                    sc(16),
                    hwnd,
                    ID_PROGRESS as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                );
                SendMessageW(progress, PBM_SETRANGE, 0, (100isize) << 16);

                let status = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    wide("准备就绪，将安装至您的用户目录（无需管理员权限）。").as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    sc(24),
                    sc(278),
                    sc(468),
                    sc(20),
                    hwnd,
                    ID_STATUS as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(status, f_sub);

                let btn_install = CreateWindowExW(
                    0,
                    wide("BUTTON").as_ptr(),
                    wide("立即安装").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
                    sc(292),
                    sc(312),
                    sc(110),
                    sc(32),
                    hwnd,
                    ID_BTN_INSTALL as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(btn_install, f_body);

                let btn_cancel = CreateWindowExW(
                    0,
                    wide("BUTTON").as_ptr(),
                    wide("取消").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                    sc(410),
                    sc(312),
                    sc(82),
                    sc(32),
                    hwnd,
                    ID_BTN_CANCEL as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                );
                set_font(btn_cancel, f_body);
                0
            }
            WM_CTLCOLORSTATIC => {
                let hdc = w as Hdc;
                SetBkMode(hdc, 1); // TRANSPARENT
                SetTextColor(hdc, 0x00222222);
                shared().lock().unwrap().bg_brush as isize
            }
            WM_COMMAND => {
                let id = w & 0xFFFF;
                match id {
                    ID_BTN_BROWSE => {
                        if let Some(dir) = browse_folder(hwnd) {
                            let edit = GetDlgItem(hwnd, ID_EDIT_DIR as i32);
                            SetWindowTextW(edit, wide(&dir.to_string_lossy()).as_ptr());
                        }
                    }
                    ID_BTN_CANCEL => {
                        let busy = shared().lock().unwrap().installing;
                        if !busy {
                            DestroyWindow(hwnd);
                        }
                    }
                    ID_BTN_INSTALL => {
                        let (busy, finished) = {
                            let g = shared().lock().unwrap();
                            (g.installing, g.finished)
                        };
                        if finished {
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        if busy {
                            return 0;
                        }
                        let mut buf = [0u16; 1024];
                        let n = GetWindowTextW(
                            GetDlgItem(hwnd, ID_EDIT_DIR as i32),
                            buf.as_mut_ptr(),
                            buf.len() as i32,
                        );
                        let dir = PathBuf::from(String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim());
                        let checked = |cid: usize| {
                            SendMessageW(GetDlgItem(hwnd, cid as i32), BM_GETCHECK, 0, 0) as usize
                                == BST_CHECKED
                        };
                        let opts = InstallOptions {
                            dir,
                            desktop_shortcut: checked(ID_CHK_DESKTOP),
                            start_menu_shortcut: checked(ID_CHK_START),
                            register_uninstall: true,
                            launch_after: checked(ID_CHK_LAUNCH),
                        };

                        shared().lock().unwrap().installing = true;
                        for cid in [
                            ID_EDIT_DIR,
                            ID_BTN_BROWSE,
                            ID_CHK_DESKTOP,
                            ID_CHK_START,
                            ID_CHK_LAUNCH,
                            ID_BTN_INSTALL,
                            ID_BTN_CANCEL,
                        ] {
                            EnableWindow(GetDlgItem(hwnd, cid as i32), 0);
                        }
                        SetWindowTextW(
                            GetDlgItem(hwnd, ID_BTN_INSTALL as i32),
                            wide("正在安装…").as_ptr(),
                        );

                        let hwnd_num = hwnd as usize;
                        std::thread::spawn(move || {
                            let h = hwnd_num as Hwnd;
                            let res = perform_install(&opts, |pct, text| {
                                shared().lock().unwrap().status_text = text.to_owned();
                                PostMessageW(h, WM_APP_PROGRESS, pct as usize, 0);
                            });
                            match res {
                                Ok(_) => {
                                    let mut g = shared().lock().unwrap();
                                    g.installing = false;
                                    g.finished = true;
                                    g.status_text = "安装完成！点击“完成”关闭向导。".into();
                                    drop(g);
                                    PostMessageW(h, WM_APP_DONE, 0, 0);
                                }
                                Err(err) => {
                                    let mut g = shared().lock().unwrap();
                                    g.installing = false;
                                    g.error_text = Some(err.clone());
                                    g.status_text = format!("安装失败：{err}");
                                    drop(g);
                                    PostMessageW(h, WM_APP_ERROR, 0, 0);
                                }
                            }
                        });
                    }
                    _ => {}
                }
                0
            }
            WM_APP_PROGRESS => {
                let text = shared().lock().unwrap().status_text.clone();
                SendMessageW(GetDlgItem(hwnd, ID_PROGRESS as i32), PBM_SETPOS, w, 0);
                SetWindowTextW(GetDlgItem(hwnd, ID_STATUS as i32), wide(&text).as_ptr());
                0
            }
            WM_APP_DONE => {
                SendMessageW(GetDlgItem(hwnd, ID_PROGRESS as i32), PBM_SETPOS, 100, 0);
                let text = shared().lock().unwrap().status_text.clone();
                SetWindowTextW(GetDlgItem(hwnd, ID_STATUS as i32), wide(&text).as_ptr());
                let btn = GetDlgItem(hwnd, ID_BTN_INSTALL as i32);
                SetWindowTextW(btn, wide("完成").as_ptr());
                EnableWindow(btn, 1);
                0
            }
            WM_APP_ERROR => {
                let err = shared()
                    .lock()
                    .unwrap()
                    .error_text
                    .clone()
                    .unwrap_or_else(|| "未知错误".into());
                SetWindowTextW(
                    GetDlgItem(hwnd, ID_STATUS as i32),
                    wide(&format!("安装失败：{err}")).as_ptr(),
                );
                for cid in [
                    ID_EDIT_DIR,
                    ID_BTN_BROWSE,
                    ID_CHK_DESKTOP,
                    ID_CHK_START,
                    ID_CHK_LAUNCH,
                    ID_BTN_INSTALL,
                    ID_BTN_CANCEL,
                ] {
                    EnableWindow(GetDlgItem(hwnd, cid as i32), 1);
                }
                SetWindowTextW(
                    GetDlgItem(hwnd, ID_BTN_INSTALL as i32),
                    wide("重试安装").as_ptr(),
                );
                MessageBoxW(
                    hwnd,
                    wide(&err).as_ptr(),
                    wide("Player Land 安装失败").as_ptr(),
                    0x10, // MB_ICONERROR
                );
                0
            }
            WM_CLOSE => {
                let busy = shared().lock().unwrap().installing;
                if !busy {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn run_gui() {
    unsafe {
        CoInitializeEx(std::ptr::null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let icc = InitCommonControlsEx {
            dw_size: std::mem::size_of::<InitCommonControlsEx>() as u32,
            dw_icc: 0x0020, // ICC_PROGRESS_CLASS
        };
        InitCommonControlsEx(&icc);

        let hinst = GetModuleHandleW(std::ptr::null());
        let cls_name = wide("PlayerLandSetupWindow");
        let hicon = LoadImageW(hinst, 1usize as *const u16, 1, 0, 0, 0x0040);
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: hicon,
            h_cursor: LoadCursorW(std::ptr::null_mut(), 32512usize as *const u16),
            hbr_background: shared().lock().unwrap().bg_brush as Hbrush,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: hicon,
        };
        RegisterClassExW(&wc);

        let dpi = GetDpiForSystem().max(96);
        let win_w = s_px(532, dpi);
        let win_h = s_px(396, dpi);
        let screen_w = GetSystemMetrics(0);
        let screen_h = GetSystemMetrics(1);
        let x = ((screen_w - win_w) / 2).max(0);
        let y = ((screen_h - win_h) / 2).max(0);

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            wide(&format!("{APP_NAME} 安装向导")).as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            x,
            y,
            win_w,
            win_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);

        let mut msg = std::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silent = args.iter().any(|a| a == "--silent" || a.eq_ignore_ascii_case("/S"));
    if silent {
        let mut opts = InstallOptions {
            dir: default_install_dir(),
            desktop_shortcut: true,
            start_menu_shortcut: true,
            register_uninstall: true,
            launch_after: false,
        };
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if let Some(d) = a.strip_prefix("--dir=") {
                opts.dir = PathBuf::from(d);
            } else if a == "--dir" && i + 1 < args.len() {
                i += 1;
                opts.dir = PathBuf::from(&args[i]);
            } else if a == "--no-shortcuts" {
                opts.desktop_shortcut = false;
                opts.start_menu_shortcut = false;
            } else if a == "--no-registry" {
                opts.register_uninstall = false;
            } else if a == "--launch" {
                opts.launch_after = true;
            }
            i += 1;
        }
        if let Err(err) = perform_install(&opts, |_, _| {}) {
            eprintln!("Player Land silent install failed: {err}");
            std::process::exit(1);
        }
        return;
    }
    run_gui();
}

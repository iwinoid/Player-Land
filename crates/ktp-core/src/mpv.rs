//! Only the playback thread drains the event queue. The renderer shares the core via Arc,
//! so the native handle outlives every call, including render_context_free.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::sync::Arc;
use std::sync::OnceLock;
use std::thread::{self, Thread};

type Handle = *mut c_void;

#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    tag: u64,
    data: *const c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
    entry: i64,
}

unsafe extern "C" {
    fn mpv_create() -> Handle;
    fn mpv_initialize(ctx: Handle) -> c_int;
    fn mpv_terminate_destroy(ctx: Handle);
    fn mpv_error_string(code: c_int) -> *const c_char;
    fn mpv_set_option_string(ctx: Handle, key: *const c_char, value: *const c_char) -> c_int;
    fn mpv_get_property_string(ctx: Handle, key: *const c_char) -> *mut c_char;
    fn mpv_observe_property(ctx: Handle, tag: u64, key: *const c_char, format: c_int) -> c_int;
    fn mpv_command(ctx: Handle, args: *const *const c_char) -> c_int;
    fn mpv_wait_event(ctx: Handle, timeout: f64) -> *const RawEvent;
    fn mpv_set_wakeup_callback(ctx: Handle, cb: Option<extern "C" fn(Handle)>, data: Handle);
    fn mpv_free(data: Handle);
}

pub fn check(code: c_int) -> Result<(), String> {
    if code >= 0 {
        Ok(())
    } else {
        // mpv_error_string returns a static, null-terminated description for every code.
        Err(unsafe { CStr::from_ptr(mpv_error_string(code)) }
            .to_string_lossy()
            .into_owned())
    }
}

pub struct Client {
    handle: Handle,
    worker: OnceLock<Thread>,
}

// libmpv permits concurrent commands and rendering. Only one thread drains events.
// No event pointers escape next_event and the callback is removed before drop.
unsafe impl Send for Client {}
unsafe impl Sync for Client {}

extern "C" fn notify(data: Handle) {
    // The Arc allocation keeps this address stable through callback removal.
    unsafe { &*data.cast::<Thread>() }.unpark();
}

impl Drop for Client {
    fn drop(&mut self) {
        unsafe {
            mpv_set_wakeup_callback(self.handle, None, ptr::null_mut());
            mpv_terminate_destroy(self.handle);
        }
    }
}

const WATCH: &[&str] = &[
    "time-pos",
    "duration",
    "pause",
    "volume",
    "mute",
    "speed",
    "eof-reached",
    "track-list",
    "chapter-list",
    "sid",
    "aid",
    "hwdec-current",
    "video-format",
    "width",
    "height",
    "container-fps",
    "metadata",
    "audio-codec-name",
    "audio-params/samplerate",
    "audio-params/channel-count",
    "audio-bitrate",
];

pub enum Event {
    Changed(&'static str),
    Started(i64),
    Loaded,
    PlaybackRestart,
    Failed(i64, String),
    Overflow,
}

impl Client {
    pub fn new(headless: bool) -> Result<Arc<Self>, String> {
        let handle = unsafe { mpv_create() };
        if handle.is_null() {
            return Err("无法创建 libmpv 实例".into());
        }
        let client = Arc::new(Self {
            handle,
            worker: OnceLock::new(),
        });
        for (key, value) in [
            (c"config", c"no"),
            (c"load-scripts", c"no"),
            (c"osc", c"no"),
            (c"vo", if headless { c"null" } else { c"libmpv" }),
            (c"hwdec", if headless { c"no" } else { c"auto" }),
            (c"idle", c"yes"),
            (c"keep-open", c"yes"),
            (c"directory-mode", c"ignore"),
            (c"volume", c"68"),
            (c"osd-level", c"0"),
            (c"sub-auto", c"exact"),
            (c"slang", c"zh,chi,zho,chs,zh-Hans,eng,en"),
            (c"sub-font", c"Microsoft YaHei"),
            (c"sub-font-size", c"36"),
            (c"sub-bold", c"yes"),
            (c"sub-border-size", c"1.8"),
            (c"sub-pos", c"75"),
            (c"sub-shadow-offset", c"1.2"),
        ] {
            check(unsafe { mpv_set_option_string(handle, key.as_ptr(), value.as_ptr()) })
                .map_err(|e| format!("{} · {e}", key.to_string_lossy()))?;
        }
        if headless {
            check(unsafe { mpv_set_option_string(handle, c"ao".as_ptr(), c"null".as_ptr()) })?;
        }
        check(unsafe { mpv_initialize(handle) })?;
        for (i, name) in WATCH.iter().enumerate() {
            let name = CString::new(*name).unwrap();
            check(unsafe { mpv_observe_property(handle, i as u64, name.as_ptr(), 0) })?;
        }
        Ok(client)
    }

    pub fn attach_worker(&self) {
        let worker = self.worker.get_or_init(thread::current);
        unsafe {
            mpv_set_wakeup_callback(
                self.handle,
                Some(notify),
                ptr::from_ref(worker).cast_mut().cast(),
            )
        };
    }

    pub fn raw(&self) -> Handle {
        self.handle
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        // Separate arguments keep spaces, Chinese filenames and quotes literal.
        let values: Vec<CString> = args
            .iter()
            .map(|v| CString::new(*v))
            .collect::<Result<_, _>>()
            .map_err(|_| "路径包含空字符")?;
        let mut ptrs: Vec<_> = values.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        // Serialize control commands on the worker. Opening/decoding stays asynchronous.
        check(unsafe { mpv_command(self.handle, ptrs.as_ptr()) })
    }

    pub fn property(&self, name: &str) -> Option<String> {
        let key = CString::new(name).expect("internal property name");
        let data = unsafe { mpv_get_property_string(self.handle, key.as_ptr()) };
        if data.is_null() {
            return None;
        } // e.g. track properties before a file is loaded
        let value = unsafe { CStr::from_ptr(data) }
            .to_string_lossy()
            .into_owned();
        unsafe { mpv_free(data.cast()) };
        Some(value)
    }

    pub fn next_event(&self) -> Option<Event> {
        loop {
            let e = unsafe { &*mpv_wait_event(self.handle, 0.0) };
            match e.id {
                0 => return None,
                6 => return Some(Event::Started(unsafe { *e.data.cast::<i64>() })),
                7 => {
                    let end = unsafe { &*e.data.cast::<EndFile>() };
                    if end.reason == 4 {
                        let error = check(end.error)
                            .err()
                            .unwrap_or_else(|| "媒体读取失败".into());
                        return Some(Event::Failed(end.entry, error));
                    }
                    if end.reason == 5 {
                        return Some(Event::Failed(
                            end.entry,
                            "不支持直接打开压缩包或播放列表文件".into(),
                        ));
                    }
                }
                8 => return Some(Event::Loaded),
                21 => return Some(Event::PlaybackRestart),
                22 => return Some(Event::Changed(WATCH[e.tag as usize])),
                24 => return Some(Event::Overflow),
                _ => {}
            }
        }
    }
}

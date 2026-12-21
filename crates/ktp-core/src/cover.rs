//! Local media artwork. Run this on a worker, independently of the playing file.
//! A paused null output keeps audio silent and lets libmpv scale before readback.
use crate::{
    mpv::{self, Client, Event},
    session::local_file,
};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    path::Path,
    ptr, slice, thread,
    time::{Duration, Instant},
};

pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Prefer the attached picture, otherwise sample beyond the video's opening frames.
/// Audio without artwork has no thumbnail.
pub fn read_cover(file: &Path) -> Result<Option<Cover>, String> {
    decode_cover(file, None)
}

/// Decode the video at a saved playhead, even if the file has an attached poster.
pub fn read_video_frame(file: &Path, position: Duration) -> Result<Option<Cover>, String> {
    decode_cover(file, Some(position))
}

fn decode_cover(file: &Path, position: Option<Duration>) -> Result<Option<Cover>, String> {
    let path = local_file(file)?;
    let c = Client::new(true)?;
    if let Some(time) = position {
        c.command(&["set", "hr-seek", "yes"])?;
        c.command(&["set", "start", &format!("{:.3}", time.as_secs_f64())])?;
    } else {
        c.command(&["set", "start", "12%"])?;
    }
    for (key, value) in [
        ("pause", "yes"),
        ("sid", "no"),
        ("sub-auto", "no"),
        ("cover-art-auto", "no"),
        ("audio-file-auto", "no"),
        ("access-references", "no"),
        ("vd-lavc-threads", "2"),
        (
            "vf",
            "lavfi=[scale=192:192:force_original_aspect_ratio=decrease]",
        ),
    ] {
        c.command(&["set", key, value])?;
    }
    c.attach_worker();
    c.command(&["loadfile", path, "replace"])?;
    let deadline = Instant::now() + Duration::from_secs(5);
    wait_for_frame(&c, deadline)?;

    let count = c
        .property("track-list/count")
        .and_then(|n| n.parse::<usize>().ok())
        .ok_or("无法读取媒体轨道")?;
    let mut video = false;
    for i in 0..count {
        let get = |key: &str| c.property(&format!("track-list/{i}/{key}"));
        if get("type").as_deref() != Some("video") {
            continue;
        }
        video = true;
        if position.is_none() && get("albumart").as_deref() == Some("yes") {
            if get("selected").as_deref() != Some("yes") {
                let id = get("id").ok_or("无法读取封面轨道编号")?;
                c.command(&["loadfile", path, "replace", "-1", &format!("vid={id}")])?;
                wait_for_frame(&c, deadline)?;
            }
            break;
        }
    }
    if !video {
        return Ok(None);
    }
    screenshot(&c).map(Some)
}

fn wait_for_frame(client: &Client, deadline: Instant) -> Result<(), String> {
    loop {
        while let Some(event) = client.next_event() {
            match event {
                Event::PlaybackRestart => return Ok(()),
                Event::Failed(_, e) => return Err(e),
                Event::Overflow => return Err("封面解码事件溢出".into()),
                _ => {}
            }
        }
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or("读取封面超时")?;
        thread::park_timeout(remaining);
    }
}

// The result of screenshot-raw is a libmpv-owned mpv_node map (client.h).
#[repr(C)]
struct Node {
    data: Value,
    format: c_int,
}
#[repr(C)]
union Value {
    integer: i64,
    string: *const c_char,
    map: *const Map,
    bytes: *const Bytes,
}
#[repr(C)]
struct Map {
    len: c_int,
    values: *const Node,
    keys: *const *const c_char,
}
#[repr(C)]
struct Bytes {
    data: *const u8,
    size: usize,
}

unsafe extern "C" {
    fn mpv_command_ret(ctx: *mut c_void, args: *const *const c_char, result: *mut Node) -> c_int;
    fn mpv_free_node_contents(node: *mut Node);
}

fn screenshot(client: &Client) -> Result<Cover, String> {
    let args = [c"screenshot-raw".as_ptr(), c"video".as_ptr(), ptr::null()];
    let mut result = Node {
        data: Value { integer: 0 },
        format: 0,
    };
    mpv::check(unsafe { mpv_command_ret(client.raw(), args.as_ptr(), &mut result) })?;
    // Copy pixels while the map is alive and release it even on unsupported formats.
    let frame = unsafe { copy_pixels(&result) };
    unsafe { mpv_free_node_contents(&mut result) };
    frame
}

/// The node and every referenced allocation must be live libmpv output.
unsafe fn copy_pixels(result: &Node) -> Result<Cover, String> {
    if result.format != 8 {
        return Err("未返回封面数据".into());
    }
    // MPV_FORMAT_NODE_MAP guarantees parallel arrays of keys and values.
    let map = unsafe { &*result.data.map };
    let (mut w, mut h, mut stride) = (0, 0, 0);
    let mut bytes = None;
    let mut format = None;
    for i in 0..map.len as usize {
        let key = unsafe { CStr::from_ptr(*map.keys.add(i)) };
        let node = unsafe { &*map.values.add(i) };
        match (key.to_bytes(), node.format) {
            (b"w", 4) => w = unsafe { node.data.integer },
            (b"h", 4) => h = unsafe { node.data.integer },
            (b"stride", 4) => stride = unsafe { node.data.integer },
            (b"format", 1) => format = Some(unsafe { CStr::from_ptr(node.data.string) }),
            (b"data", 9) => bytes = Some(unsafe { &*node.data.bytes }),
            _ => {}
        }
    }
    let bytes = bytes.ok_or("封面缺少像素数据")?;
    if format != Some(c"bgr0")
        || !(1..=192).contains(&w)
        || !(1..=192).contains(&h)
        || stride < 4 * w
        || stride > 4096
        || (h * stride) as usize > bytes.size
    {
        return Err("封面尺寸或格式不受支持".into());
    }
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let pixels = unsafe { slice::from_raw_parts(bytes.data, (h * stride) as usize) };
    for line in pixels.chunks_exact(stride as usize) {
        for p in line[..w as usize * 4].chunks_exact(4) {
            rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    Ok(Cover {
        width: w as u32,
        height: h as u32,
        rgba,
    })
}

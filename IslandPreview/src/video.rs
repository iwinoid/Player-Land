//! libmpv renders to D3D11 on the adapter chosen by Rune. The bridge queues
//! a fenced GPU copy for the D3D12 compositor. Only sparse UI colour samples cross back to the CPU.
mod sampler;
use ktp_core::RenderSource;
use rune::native_surface::windows::{D3d11FrameBridge, adapter_luid};
use rune::{NativeSurface, Waker};
use rune_win_com::*;
use rune_win32::Win32::Foundation::LUID;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

fn device((high, low): (i32, u32)) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let mut dev = None;
    let mut ctx = None;
    // Use exactly the DXGI adapter presenting the window, including on hybrid GPUs.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory1().map_err(|e| format!("DXGI {e:?}"))?;
        let adapter: IDXGIAdapter1 = factory
            .EnumAdapterByLuid(LUID {
                HighPart: high,
                LowPart: low,
            })
            .map_err(|e| format!("选择显卡失败 {e:?}"))?;
        D3D11CreateDevice(
            Some(&adapter),
            D3D_DRIVER_TYPE_UNKNOWN,
            ptr::null_mut(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .map_err(|e| format!("D3D11 {e:?}"))?;
    }
    Ok((
        dev.ok_or("D3D11 设备不可用")?,
        ctx.ok_or("D3D11 上下文不可用")?,
    ))
}

fn target(device: &ID3D11Device, size: u64) -> Result<ID3D11Texture2D, String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: (size >> 32) as u32,
        Height: size as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
        ..Default::default()
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| format!("创建视频纹理失败 {e:?}"))?;
    texture.ok_or_else(|| "显卡没有返回视频纹理".into())
}

#[derive(Default)]
struct Signals {
    quit: AtomicBool,
    generation: AtomicU64,
    size: AtomicU64,
}

pub enum Status {
    Ready,
    NoColor(String),
    Failed(String),
}

pub struct Video {
    signals: Arc<Signals>,
    worker: Option<JoinHandle<()>>,
    pub samples: mpsc::Receiver<sampler::Sample>,
    pub status: mpsc::Receiver<Status>,
}

impl Video {
    pub fn start(source: RenderSource, surface: NativeSurface, wake: Waker) -> Self {
        let signals = Arc::new(Signals::default());
        let shared = signals.clone();
        let (tx, status) = mpsc::channel();
        let (out, samples) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            let send = |status| {
                if tx.send(status).is_ok() {
                    wake()
                }
            };
            if let Err(e) = render(source, surface, &shared, &wake, out, &send) {
                send(Status::Failed(e));
            }
        });
        Self {
            signals,
            samples,
            worker: Some(worker),
            status,
        }
    }

    pub fn sampling(&self, generation: u64) {
        if self.signals.generation.swap(generation, Ordering::AcqRel) != generation {
            self.worker.as_ref().unwrap().thread().unpark();
        }
    }
    pub fn resize(&self, w: f32, h: f32) {
        if w < 2.0 || h < 2.0 {
            return;
        }
        let size = ((w.round() as u64) << 32) | h.round() as u64;
        if self.signals.size.swap(size, Ordering::Relaxed) != size {
            self.worker.as_ref().unwrap().thread().unpark();
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.signals.quit.store(true, Ordering::Release);
        let worker = self.worker.take().unwrap();
        worker.thread().unpark();
        if worker.join().is_err() {
            eprintln!("视频渲染线程意外退出");
        }
    }
}

fn render(
    source: RenderSource,
    surface: NativeSurface,
    signals: &Signals,
    wake: &Waker,
    out: mpsc::SyncSender<sampler::Sample>,
    notify: impl Fn(Status),
) -> Result<(), String> {
    let started = Instant::now();
    let adapter = loop {
        if signals.quit.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Some(luid) = adapter_luid() {
            break luid;
        }
        if started.elapsed() > Duration::from_secs(12) {
            return Err("Rune 未初始化 Direct3D 12 显卡".into());
        }
        thread::park_timeout(Duration::from_millis(10));
    };
    let (dev, immediate) = device(adapter)?;
    // mpv's decoder and the texture bridge share this immediate context.
    let threading: ID3D11Multithread = immediate
        .cast()
        .map_err(|e| format!("D3D11 多线程保护不可用 · {e:?}"))?;
    unsafe { threading.SetMultithreadProtected(true) };
    let mut bridge = D3d11FrameBridge::new(&dev)?;
    // Drop the render context before releasing the device.
    let ctx = unsafe { source.d3d11(dev.as_raw()) }?;
    let mut framebuffer = None;
    let mut previous = 0;
    let mut id = 0;
    let mut sampler = match sampler::Sampler::new(&dev, out) {
        Ok(v) => Some(v),
        Err(e) => {
            notify(Status::NoColor(e));
            None
        }
    };
    notify(Status::Ready);
    while !signals.quit.load(Ordering::Acquire) {
        let size = signals.size.load(Ordering::Relaxed);
        let changed = size != previous;
        if changed {
            framebuffer = Some(target(&dev, size)?);
            previous = size;
        }
        let update = ctx.needs_frame();
        if let Some(frame) = &framebuffer
            && (changed || update)
        {
            // The framebuffer is a live render target allocated from dev above.
            unsafe { ctx.draw(frame.as_raw()) }?;
            id += 1;
            let texture = bridge.import_slice(&immediate, frame, 0)?;
            surface.push_shared(texture, id)?;
        }
        if let Some(s) = &mut sampler {
            if let Some(frame) = &framebuffer {
                s.submit(
                    &immediate,
                    frame,
                    size,
                    signals.generation.load(Ordering::Acquire),
                    changed || update,
                );
            }
            match s.collect(&immediate, wake) {
                Ok(true) => {
                    thread::park_timeout(Duration::from_millis(8));
                    continue;
                }
                Err(e) => {
                    notify(Status::NoColor(e));
                    sampler = None;
                }
                Ok(false) => {
                    if let Some(timeout) = s.retry_after() {
                        thread::park_timeout(timeout);
                        continue;
                    }
                }
            }
        }
        thread::park();
    }
    Ok(())
}

//! Sparse GPU readback. Each of 16 × 9 cells contributes one 4 × 4 patch.
//! No extra full-frame textures, no blocking Map and no compositor/UI pixels.
use super::*;
use std::sync::mpsc::SyncSender;

const W: usize = 64;
const H: usize = 36;
const PATCH: u32 = 4;
const DO_NOT_WAIT: u32 = 0x10_0000;
const STILL_DRAWING: u32 = 0x887a_000a;

pub struct Sample {
    pub generation: u64,
    pub pixels: Box<[[u8; 4]; W * H]>,
}

pub(super) struct Sampler {
    staging: ID3D11Texture2D,
    output: SyncSender<Sample>,
    pending: Option<u64>,
    due: Instant,
    last: u64,
    dirty: bool,
}

impl Sampler {
    pub fn new(dev: &ID3D11Device, output: SyncSender<Sample>) -> Result<Self, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: W as u32,
            Height: H as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut tex = None;
        unsafe { dev.CreateTexture2D(&desc, None, Some(&mut tex)) }
            .map_err(|e| format!("创建取色纹理失败 {e:?}"))?;
        Ok(Self {
            staging: tex.ok_or("取色纹理为空")?,
            output,
            pending: None,
            due: Instant::now(),
            last: 0,
            dirty: false,
        })
    }

    // If the last frame before a pause came in during the rate limit, finish
    // sampling it when the timer expires. Idle frames then require no wakeups.
    pub fn submit(
        &mut self,
        ctx: &ID3D11DeviceContext,
        frame: &ID3D11Texture2D,
        size: u64,
        generation: u64,
        fresh: bool,
    ) {
        if generation == 0 {
            self.last = 0;
            self.dirty = false;
            return;
        }
        self.dirty |= fresh || self.last != generation;
        if !self.dirty
            || self.pending.is_some()
            || (self.last == generation && Instant::now() < self.due)
        {
            return;
        }
        self.dirty = false;
        let (w, h) = ((size >> 32) as u32, size as u32);
        if w < W as u32 || h < H as u32 {
            return;
        }
        self.due = Instant::now() + Duration::from_millis(120);
        self.last = generation;
        for j in 0..9 {
            for i in 0..16 {
                let left = (2 * i + 1) * w / 32 - PATCH / 2;
                let top = (2 * j + 1) * h / 18 - PATCH / 2;
                let area = D3D11_BOX {
                    left,
                    top,
                    front: 0,
                    right: left + PATCH,
                    bottom: top + PATCH,
                    back: 1,
                };
                // Both resources are single-sampled BGRA8 and each region is in bounds.
                unsafe {
                    ctx.CopySubresourceRegion(
                        &self.staging,
                        0,
                        i * PATCH,
                        j * PATCH,
                        0,
                        frame,
                        0,
                        Some(&area),
                    )
                };
            }
        }
        self.pending = Some(generation);
    }

    pub fn retry_after(&self) -> Option<Duration> {
        self.dirty
            .then(|| self.due.saturating_duration_since(Instant::now()))
    }

    // Returns true only while a copy is still outstanding.
    pub fn collect(&mut self, ctx: &ID3D11DeviceContext, wake: &Waker) -> Result<bool, String> {
        let Some(generation) = self.pending else {
            return Ok(false);
        };
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        match unsafe {
            ctx.Map(
                &self.staging,
                0,
                D3D11_MAP_READ,
                DO_NOT_WAIT,
                Some(&mut map),
            )
        } {
            Err(hr) if hr.0 as u32 == STILL_DRAWING => return Ok(true),
            Err(hr) => return Err(format!("取色回读失败 {hr:?}")),
            Ok(()) => {}
        }
        let mut pixels = Box::new([[0u8; 4]; W * H]);
        // Map supplies H rows with RowPitch bytes per row. Do not include padding.
        unsafe {
            for (y, row) in pixels.chunks_exact_mut(W).enumerate() {
                let src = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                ptr::copy_nonoverlapping(src, row.as_mut_ptr().cast(), W * 4);
            }
            ctx.Unmap(&self.staging, 0);
        }
        self.pending = None;
        if self.output.try_send(Sample { generation, pixels }).is_ok() {
            wake();
        }
        Ok(false)
    }
}

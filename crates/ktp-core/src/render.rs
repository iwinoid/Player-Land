//! The libmpv render API is isolated here. The host owns the D3D11 resources.
use crate::mpv::{Client, check};
use std::{
    ffi::{c_int, c_void},
    ptr,
    sync::Arc,
    thread,
};
type Raw = *mut c_void;
#[repr(C)]
struct Param {
    kind: c_int,
    data: Raw,
}

impl Param {
    const END: Self = Self {
        kind: 0,
        data: ptr::null_mut(),
    };
    // Both mpv_d3d11_init_params and mpv_d3d11_fbo contain a single COM pointer.
    fn d3d(kind: c_int, handle: &mut Raw) -> Self {
        Self {
            kind,
            data: ptr::from_mut(handle).cast(),
        }
    }
}

unsafe extern "C" {
    fn mpv_render_context_create(ctx: *mut Raw, client: Raw, params: *mut Param) -> c_int;
    fn mpv_render_context_set_update_callback(ctx: Raw, cb: Option<extern "C" fn(Raw)>, data: Raw);
    fn mpv_render_context_update(ctx: Raw) -> u64;
    fn mpv_render_context_render(ctx: Raw, params: *mut Param) -> c_int;
    fn mpv_render_context_free(ctx: Raw);
}

/// The render thread must drop this context before releasing its graphics device.
pub struct Context {
    _client: Arc<Client>,
    ptr: Raw,
    // The pointee stays at a stable address until callback removal.
    _thread: Box<thread::Thread>,
}

extern "C" fn unpark(data: Raw) {
    unsafe { &*data.cast::<thread::Thread>() }.unpark();
}

/// A single ownership token for creating the render context on a GPU thread.
pub struct RenderSource(pub(crate) Arc<Client>);

impl RenderSource {
    /// # Safety
    /// `device` must be a live multithread-protected ID3D11Device for the lifetime
    /// of this context. All subsequent rendering must stay on this thread.
    pub unsafe fn d3d11(self, device: *mut c_void) -> Result<Context, String> {
        let mut raw = device;
        let mut params = [
            Param {
                kind: 1,
                data: c"d3d11".as_ptr().cast_mut().cast(),
            },
            Param::d3d(21, &mut raw),
            Param::END,
        ];
        let mut ctx = ptr::null_mut();
        let mut thread = Box::new(thread::current());
        unsafe {
            check(mpv_render_context_create(
                &mut ctx,
                self.0.raw(),
                params.as_mut_ptr(),
            ))?;
            mpv_render_context_set_update_callback(
                ctx,
                Some(unpark),
                ptr::from_mut(&mut *thread).cast(),
            );
        }
        Ok(Context {
            _client: self.0,
            ptr: ctx,
            _thread: thread,
        })
    }
}

impl Context {
    pub fn needs_frame(&self) -> bool {
        unsafe { mpv_render_context_update(self.ptr) & 1 != 0 }
    }

    /// # Safety
    /// `target` must point to a renderable ID3D11Texture2D from the device
    /// passed to d3d11 and remain live until this call returns.
    pub unsafe fn draw(&self, target: *mut c_void) -> Result<(), String> {
        let mut raw = target;
        let mut params = [Param::d3d(22, &mut raw), Param::END];
        check(unsafe { mpv_render_context_render(self.ptr, params.as_mut_ptr()) })
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            mpv_render_context_set_update_callback(self.ptr, None, ptr::null_mut());
            mpv_render_context_free(self.ptr);
        }
    }
}

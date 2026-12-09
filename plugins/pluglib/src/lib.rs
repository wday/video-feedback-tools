//! pluglib — shared GL safety plumbing and runtime core loaders for all FFGL plugins.
//!
//! Responsibilities:
//!   1. `api()` / `vc_api()` — fallible runtime loaders for `delay-core` and
//!      `varispeed-core` with ABI version handshakes and clean passthrough degradation.
//!   2. `ensure_gl_loaded()`, `current_gl_context()` & `is_gl_context_current()` — GL symbol
//!      loading (retried, never latched off) and same-context checks before `Drop` deletes.
//!   3. `GlStateGuard` — RAII save/restore of Resolume's shared OpenGL context state.
//!   4. `QuadGeometry`, `ShaderProgram`, `OutputProgram`, `passthrough_blit`,
//!      `extract_valid_input_texture`, and `FrameIdTracker`.

mod loader;
mod vc_loader;

pub use loader::{api, Api, EXPECTED_DC_ABI_VERSION};
pub use vc_loader::{vc_api, VcApi, EXPECTED_VC_ABI_VERSION};

use std::ffi::{c_void, CString};
use std::ptr;
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

use ffgl_core::{FFGLData, GLInput};
use gl::types::*;

/// Maximum info-log buffer allocated when reading a GL shader/program error log.
const MAX_GL_INFO_LOG_BYTES: usize = 65_536;

/// High-bit tag separating monotonic fallback frame IDs from millisecond `host_time` IDs
/// when a host never invokes `Op::SetTime`.
const FALLBACK_FRAME_ID_TAG: u64 = 1u64 << 62;

/// The directory the shared cores live in, given this plugin's own module path.
#[cfg(unix)]
pub(crate) fn core_dir(module: &std::path::Path) -> Option<&std::path::Path> {
    let dir = module.parent()?;
    let bundle = dir
        .parent()
        .filter(|_| dir.ends_with("MacOS"))
        .filter(|contents| contents.ends_with("Contents"))
        .and_then(|contents| contents.parent())
        .filter(|b| b.extension().is_some_and(|e| e == "bundle"));
    match bundle.and_then(|b| b.parent()) {
        Some(effects) => Some(effects),
        None => Some(dir),
    }
}

/// Identity (address) of the OpenGL context current on the calling thread, or `None` if no
/// context is current.
pub fn current_gl_context() -> Option<usize> {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "OpenGL", kind = "framework")]
        extern "C" {
            fn CGLGetCurrentContext() -> *mut c_void;
        }
        // SAFETY: `CGLGetCurrentContext` is a thread-safe query taking no arguments.
        let ctx = unsafe { CGLGetCurrentContext() };
        (!ctx.is_null()).then_some(ctx as usize)
    }

    #[cfg(target_os = "windows")]
    {
        #[link(name = "opengl32")]
        extern "system" {
            fn wglGetCurrentContext() -> *mut c_void;
        }
        // SAFETY: `wglGetCurrentContext` is a thread-safe Win32 query taking no arguments.
        let ctx = unsafe { wglGetCurrentContext() };
        (!ctx.is_null()).then_some(ctx as usize)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::os::raw::c_char;
        extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        }
        // `RTLD_DEFAULT` is `0` (`NULL`) on glibc/musl Linux.
        const RTLD_DEFAULT: *mut c_void = ptr::null_mut();

        // Probe EGL or GLX dynamically without adding a hard link-time dependency.
        // SAFETY: `RTLD_DEFAULT` lookup of standard zero-arg context query functions.
        unsafe {
            for sym_name in [c"eglGetCurrentContext", c"glXGetCurrentContext"] {
                let fn_ptr = dlsym(RTLD_DEFAULT, sym_name.as_ptr());
                if !fn_ptr.is_null() {
                    let get_ctx = std::mem::transmute::<
                        *mut c_void,
                        unsafe extern "C" fn() -> *mut c_void,
                    >(fn_ptr);
                    let ctx = get_ctx();
                    if !ctx.is_null() {
                        return Some(ctx as usize);
                    }
                }
            }
        }
        None
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        None
    }
}

/// Returns `true` only if the calling thread currently has an active OpenGL context.
pub fn has_current_gl_context() -> bool {
    current_gl_context().is_some() && gl::DeleteProgram::is_loaded()
}

/// Returns `true` only if `ctx` (recorded via [`current_gl_context`] when a GL object was
/// created) is the context current on this thread. `Drop` implementations gate `gl::Delete*`
/// on this so a name is never deleted off the GL thread, after teardown, or inside an unrelated
/// context where the same name may refer to a different object. A mismatch leaks the name
/// instead, which is safe.
pub fn is_gl_context_current(ctx: Option<usize>) -> bool {
    ctx.is_some() && current_gl_context() == ctx && gl::DeleteProgram::is_loaded()
}

fn required_gl_symbols_loaded() -> bool {
    gl::GetIntegerv::is_loaded()
        && gl::GetFloatv::is_loaded()
        && gl::GetBooleanv::is_loaded()
        && gl::GetError::is_loaded()
        && gl::IsEnabled::is_loaded()
        && gl::Enable::is_loaded()
        && gl::Disable::is_loaded()
        && gl::ColorMask::is_loaded()
        && gl::ClearColor::is_loaded()
        && gl::Clear::is_loaded()
        && gl::Viewport::is_loaded()
        && gl::GenVertexArrays::is_loaded()
        && gl::BindVertexArray::is_loaded()
        && gl::DeleteVertexArrays::is_loaded()
        && gl::GenBuffers::is_loaded()
        && gl::BindBuffer::is_loaded()
        && gl::BufferData::is_loaded()
        && gl::DeleteBuffers::is_loaded()
        && gl::CreateShader::is_loaded()
        && gl::CompileShader::is_loaded()
        && gl::CreateProgram::is_loaded()
        && gl::LinkProgram::is_loaded()
        && gl::UseProgram::is_loaded()
        && gl::DeleteProgram::is_loaded()
        && gl::GenFramebuffers::is_loaded()
        && gl::BindFramebuffer::is_loaded()
        && gl::BlitFramebuffer::is_loaded()
        && gl::ActiveTexture::is_loaded()
        && gl::BindTexture::is_loaded()
        && gl::DrawArrays::is_loaded()
}

/// Minimum interval between OpenGL symbol-load attempts after a failed load.
pub const GL_LOAD_RETRY_INTERVAL: Duration = Duration::from_secs(2);

struct GlLoadState {
    last_attempt: Option<Instant>,
    logged_failure: bool,
}

/// Whether a new GL symbol-load attempt is due, given the time of the last failed attempt.
#[inline]
pub(crate) fn gl_load_retry_due(last_attempt: Option<Instant>, now: Instant) -> bool {
    last_attempt.is_none_or(|t| now.saturating_duration_since(t) >= GL_LOAD_RETRY_INTERVAL)
}

/// Loads OpenGL function pointers for this plugin DSO on the GL render thread and verifies
/// that all required OpenGL 3.2+ core symbols resolved non-null.
///
/// A failed load is retried at most every [`GL_LOAD_RETRY_INTERVAL`] rather than latched, so
/// a first draw without a usable context does not disable the plugin until the host restarts.
/// Loading only runs while the required symbols are missing, so it never rewrites the pointer
/// table underneath a draw that is already using it.
pub fn ensure_gl_loaded() -> bool {
    static GL_LOAD: Mutex<GlLoadState> = Mutex::new(GlLoadState {
        last_attempt: None,
        logged_failure: false,
    });
    // Fast path (also supports headless EGL harnesses that pre-load `gl::load_with`).
    if required_gl_symbols_loaded() {
        return true;
    }
    let mut state = GL_LOAD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if required_gl_symbols_loaded() {
        return true;
    }
    let now = Instant::now();
    if !gl_load_retry_due(state.last_attempt, now) {
        return false;
    }
    state.last_attempt = Some(now);
    gl_loader::init_gl();
    gl::load_with(|s| gl_loader::get_proc_address(s).cast());
    let ok = required_gl_symbols_loaded();
    if !ok && !state.logged_failure {
        tracing::error!(
            "OpenGL 3.2+ core entry points missing; plugin cannot render (retrying every {}s)",
            GL_LOAD_RETRY_INTERVAL.as_secs()
        );
        state.logged_failure = true;
    }
    ok
}

/// Validated non-zero input texture metadata extracted from `GLInput`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidTexture {
    pub handle: GLuint,
    pub width: u32,
    pub height: u32,
    pub hw_width: u32,
    pub hw_height: u32,
    pub uv_scale: [f32; 2],
    pub texel: [f32; 2],
    pub aspect: f32,
}

/// Validates the first input texture in `frame_data`, rejecting missing textures, zero
/// GL handles, or zero content/hardware dimensions (preventing `0/0 = NaN` UV scales
/// and `1x1` delay-buffer reallocations).
pub fn extract_valid_input_texture(frame_data: &GLInput) -> Option<ValidTexture> {
    let t = frame_data.textures.first()?;
    if t.Handle == 0
        || t.Width == 0
        || t.Height == 0
        || t.HardwareWidth == 0
        || t.HardwareHeight == 0
    {
        return None;
    }
    let uv_x = (t.Width as f32 / t.HardwareWidth as f32).clamp(1e-6, 1.0);
    let uv_y = (t.Height as f32 / t.HardwareHeight as f32).clamp(1e-6, 1.0);
    let tx = 1.0 / (t.HardwareWidth as f32);
    let ty = 1.0 / (t.HardwareHeight as f32);
    let aspect = (t.Width as f32 / t.Height as f32).max(1e-4);
    if !uv_x.is_finite()
        || !uv_y.is_finite()
        || !tx.is_finite()
        || !ty.is_finite()
        || !aspect.is_finite()
    {
        return None;
    }
    Some(ValidTexture {
        handle: t.Handle as GLuint,
        width: t.Width,
        height: t.Height,
        hw_width: t.HardwareWidth,
        hw_height: t.HardwareHeight,
        uv_scale: [uv_x, uv_y],
        texel: [tx, ty],
        aspect,
    })
}

/// Tracks per-frame barrier IDs across hosts that support `Op::SetTime` and hosts that do not.
///
/// The frame ID is `host_time` in whole milliseconds, so sibling Tap/Write instances drawn in
/// the same host frame share it, and a second draw of the same instance in one host frame
/// (e.g. a clip preview plus the output) repeats it, which the cores' barriers de-duplicate
/// so the ring advances once per host frame.
///
/// Only when `host_time` has not changed for [`HOST_TIME_STALL_DRAWS`] consecutive draws (a
/// host that never calls `Op::SetTime`) does it switch to a tagged monotonic draw counter
/// (`FALLBACK_FRAME_ID_TAG | tick`) so delay/varispeed rings never freeze. It returns to host
/// timestamps as soon as `host_time` moves again.
#[derive(Clone, Debug, Default)]
pub struct FrameIdTracker {
    last_host_ms: Option<u64>,
    stalled_draws: u32,
    local_tick: u64,
}

/// Consecutive draws with an unchanged `host_time` after which [`FrameIdTracker`] assumes the
/// host is not driving `Op::SetTime` (~0.5 s at 60 fps).
pub const HOST_TIME_STALL_DRAWS: u32 = 30;

impl FrameIdTracker {
    pub const fn new() -> Self {
        Self {
            last_host_ms: None,
            stalled_draws: 0,
            local_tick: 0,
        }
    }

    pub fn next_frame_id(&mut self, data: &FFGLData) -> u64 {
        let host_ms = data
            .host_time
            .duration_since(UNIX_EPOCH)
            .map(|d| (d.as_millis() as u64) & !FALLBACK_FRAME_ID_TAG)
            .unwrap_or(0);
        self.next_from_host_ms(host_ms)
    }

    pub fn next_from_host_ms(&mut self, host_ms: u64) -> u64 {
        let clean_ms = host_ms & !FALLBACK_FRAME_ID_TAG;
        if self.last_host_ms == Some(clean_ms) {
            self.stalled_draws = self.stalled_draws.saturating_add(1);
        } else {
            self.last_host_ms = Some(clean_ms);
            self.stalled_draws = 0;
        }
        if self.stalled_draws < HOST_TIME_STALL_DRAWS {
            clean_ms
        } else {
            self.local_tick = self.local_tick.wrapping_add(1);
            FALLBACK_FRAME_ID_TAG | (self.local_tick & !FALLBACK_FRAME_ID_TAG)
        }
    }
}

/// RAII guard that snapshots and restores all OpenGL context state touched by any plugin
/// or core (`DRAW_FRAMEBUFFER`, `READ_FRAMEBUFFER`, `VIEWPORT`, `CURRENT_PROGRAM`,
/// `VERTEX_ARRAY_BINDING`, `ARRAY_BUFFER_BINDING`, `ACTIVE_TEXTURE`, `TEXTURE0`/`TEXTURE1`
/// 2D + 2D_ARRAY bindings, `TEXTURE0`/`TEXTURE1` sampler-object bindings, `SCISSOR_TEST`,
/// `BLEND`, `DEPTH_TEST`, `CULL_FACE`, `COLOR_WRITEMASK`, and `COLOR_CLEAR_VALUE`).
///
/// Sampler objects bound by the host or another plugin on units 0/1 are unbound for the plugin's
/// draw, since a bound sampler overrides the texture's own filter and wrap parameters.
pub struct GlStateGuard {
    draw_fbo: GLint,
    read_fbo: GLint,
    viewport: [GLint; 4],
    program: GLint,
    vao: GLint,
    vbo: GLint,
    active_tex: GLint,
    tex0_2d: GLint,
    tex0_2d_array: GLint,
    tex1_2d: GLint,
    tex1_2d_array: GLint,
    /// `Some([unit0, unit1])` sampler bindings when `glBindSampler` (GL 3.3+) is available.
    samplers: Option<[GLint; 2]>,
    scissor_was_on: bool,
    blend_was_on: bool,
    depth_was_on: bool,
    cull_was_on: bool,
    color_mask: [GLboolean; 4],
    clear_color: [GLfloat; 4],
}

impl GlStateGuard {
    /// Captures the host's current GL state and sets a deterministic baseline for plugin draws
    /// (scissor, blend, depth, and cull disabled; full RGBA color mask enabled).
    pub fn save_and_prepare() -> Self {
        let mut draw_fbo: GLint = 0;
        let mut read_fbo: GLint = 0;
        let mut viewport: [GLint; 4] = [0; 4];
        let mut program: GLint = 0;
        let mut vao: GLint = 0;
        let mut vbo: GLint = 0;
        let mut active_tex: GLint = gl::TEXTURE0 as GLint;
        let mut tex0_2d: GLint = 0;
        let mut tex0_2d_array: GLint = 0;
        let mut tex1_2d: GLint = 0;
        let mut tex1_2d_array: GLint = 0;
        let mut sampler_units: [GLint; 2] = [0; 2];
        let samplers_supported = gl::BindSampler::is_loaded();
        let mut color_mask: [GLboolean; 4] = [gl::TRUE; 4];
        let mut clear_color: [GLfloat; 4] = [0.0; 4];

        // SAFETY: Must be called after `ensure_gl_loaded()` on the active GL render thread.
        unsafe {
            gl::GetIntegerv(gl::DRAW_FRAMEBUFFER_BINDING, &mut draw_fbo);
            gl::GetIntegerv(gl::READ_FRAMEBUFFER_BINDING, &mut read_fbo);
            gl::GetIntegerv(gl::VIEWPORT, viewport.as_mut_ptr());
            gl::GetIntegerv(gl::CURRENT_PROGRAM, &mut program);
            gl::GetIntegerv(gl::VERTEX_ARRAY_BINDING, &mut vao);
            gl::GetIntegerv(gl::ARRAY_BUFFER_BINDING, &mut vbo);
            gl::GetIntegerv(gl::ACTIVE_TEXTURE, &mut active_tex);

            gl::ActiveTexture(gl::TEXTURE0);
            gl::GetIntegerv(gl::TEXTURE_BINDING_2D, &mut tex0_2d);
            gl::GetIntegerv(gl::TEXTURE_BINDING_2D_ARRAY, &mut tex0_2d_array);
            if samplers_supported {
                gl::GetIntegerv(gl::SAMPLER_BINDING, &mut sampler_units[0]);
            }

            gl::ActiveTexture(gl::TEXTURE1);
            gl::GetIntegerv(gl::TEXTURE_BINDING_2D, &mut tex1_2d);
            gl::GetIntegerv(gl::TEXTURE_BINDING_2D_ARRAY, &mut tex1_2d_array);
            if samplers_supported {
                gl::GetIntegerv(gl::SAMPLER_BINDING, &mut sampler_units[1]);
            }

            gl::ActiveTexture(gl::TEXTURE0);

            if samplers_supported {
                gl::BindSampler(0, 0);
                gl::BindSampler(1, 0);
            }

            let scissor_was_on = gl::IsEnabled(gl::SCISSOR_TEST) == gl::TRUE;
            let blend_was_on = gl::IsEnabled(gl::BLEND) == gl::TRUE;
            let depth_was_on = gl::IsEnabled(gl::DEPTH_TEST) == gl::TRUE;
            let cull_was_on = gl::IsEnabled(gl::CULL_FACE) == gl::TRUE;

            gl::GetBooleanv(gl::COLOR_WRITEMASK, color_mask.as_mut_ptr());
            gl::GetFloatv(gl::COLOR_CLEAR_VALUE, clear_color.as_mut_ptr());

            if scissor_was_on {
                gl::Disable(gl::SCISSOR_TEST);
            }
            if blend_was_on {
                gl::Disable(gl::BLEND);
            }
            if depth_was_on {
                gl::Disable(gl::DEPTH_TEST);
            }
            if cull_was_on {
                gl::Disable(gl::CULL_FACE);
            }
            gl::ColorMask(gl::TRUE, gl::TRUE, gl::TRUE, gl::TRUE);

            Self {
                draw_fbo,
                read_fbo,
                viewport,
                program,
                vao,
                vbo,
                active_tex,
                tex0_2d,
                tex0_2d_array,
                tex1_2d,
                tex1_2d_array,
                samplers: samplers_supported.then_some(sampler_units),
                scissor_was_on,
                blend_was_on,
                depth_was_on,
                cull_was_on,
                color_mask,
                clear_color,
            }
        }
    }

    #[inline]
    pub fn host_draw_fbo(&self) -> GLuint {
        self.draw_fbo.max(0) as GLuint
    }

    #[inline]
    pub fn host_viewport(&self) -> [GLint; 4] {
        self.viewport
    }
}

impl Drop for GlStateGuard {
    fn drop(&mut self) {
        // SAFETY: Dropped at the end of `draw()` on the active GL render thread.
        unsafe {
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.draw_fbo.max(0) as GLuint);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.read_fbo.max(0) as GLuint);
            gl::Viewport(
                self.viewport[0],
                self.viewport[1],
                self.viewport[2],
                self.viewport[3],
            );

            gl::UseProgram(self.program.max(0) as GLuint);
            gl::BindVertexArray(self.vao.max(0) as GLuint);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo.max(0) as GLuint);

            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, self.tex1_2d.max(0) as GLuint);
            gl::BindTexture(gl::TEXTURE_2D_ARRAY, self.tex1_2d_array.max(0) as GLuint);

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.tex0_2d.max(0) as GLuint);
            gl::BindTexture(gl::TEXTURE_2D_ARRAY, self.tex0_2d_array.max(0) as GLuint);

            if let Some([s0, s1]) = self.samplers {
                gl::BindSampler(0, s0.max(0) as GLuint);
                gl::BindSampler(1, s1.max(0) as GLuint);
            }

            if self.active_tex >= (gl::TEXTURE0 as GLint) {
                gl::ActiveTexture(self.active_tex as GLenum);
            }

            if self.scissor_was_on {
                gl::Enable(gl::SCISSOR_TEST);
            } else {
                gl::Disable(gl::SCISSOR_TEST);
            }
            if self.blend_was_on {
                gl::Enable(gl::BLEND);
            } else {
                gl::Disable(gl::BLEND);
            }
            if self.depth_was_on {
                gl::Enable(gl::DEPTH_TEST);
            } else {
                gl::Disable(gl::DEPTH_TEST);
            }
            if self.cull_was_on {
                gl::Enable(gl::CULL_FACE);
            } else {
                gl::Disable(gl::CULL_FACE);
            }

            gl::ColorMask(
                self.color_mask[0],
                self.color_mask[1],
                self.color_mask[2],
                self.color_mask[3],
            );
            gl::ClearColor(
                self.clear_color[0],
                self.clear_color[1],
                self.clear_color[2],
                self.clear_color[3],
            );
        }
    }
}

/// Zero-shader FBO blit fallback: copies `input_tex` (`0..width`, `0..height`) straight into
/// `host_fbo` at `host_viewport` when shader compilation fails on an incompatible GPU driver.
pub fn passthrough_blit(
    input_tex: GLuint,
    width: u32,
    height: u32,
    host_fbo: GLuint,
    host_viewport: [GLint; 4],
) {
    if input_tex == 0 || width == 0 || height == 0 {
        return;
    }
    // SAFETY: Invoked inside `draw()` under `GlStateGuard` (which restores READ/DRAW FBOs).
    unsafe {
        let mut temp_fbo: GLuint = 0;
        gl::GenFramebuffers(1, &mut temp_fbo);
        if temp_fbo == 0 {
            return;
        }
        gl::BindFramebuffer(gl::READ_FRAMEBUFFER, temp_fbo);
        gl::FramebufferTexture2D(
            gl::READ_FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            input_tex,
            0,
        );
        if gl::CheckFramebufferStatus(gl::READ_FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE {
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, host_fbo);
            gl::BlitFramebuffer(
                0,
                0,
                width as i32,
                height as i32,
                host_viewport[0],
                host_viewport[1],
                host_viewport[0].saturating_add(host_viewport[2]),
                host_viewport[1].saturating_add(host_viewport[3]),
                gl::COLOR_BUFFER_BIT,
                gl::LINEAR,
            );
        }
        gl::FramebufferTexture2D(
            gl::READ_FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            0,
            0,
        );
        gl::BindFramebuffer(gl::READ_FRAMEBUFFER, 0);
        gl::DeleteFramebuffers(1, &temp_fbo);
    }
}

/// Shared fullscreen-quad vertex shader.
pub const VS_SRC: &str = include_str!("shaders/fullscreen.vert.glsl");
/// Shared output pass: `out = clamp(dry*node_input + wet*buffer[layer], 0, 1)`.
pub const FS_OUTPUT: &str = include_str!("shaders/output.frag.glsl");

/// A unit quad (pos + uv) drawn as a triangle strip. Attribute locations are
/// bound to 0/1 at link time so one VAO works across programs.
pub struct QuadGeometry {
    vao: GLuint,
    vbo: GLuint,
    /// GL context the VAO/VBO were created in; `Drop` deletes them only in that context.
    ctx: Option<usize>,
}

impl Default for QuadGeometry {
    fn default() -> Self {
        Self::new()
    }
}

impl QuadGeometry {
    pub fn new() -> Self {
        #[rustfmt::skip]
        static QUAD: [f32; 16] = [
            -1.0, -1.0,   0.0, 0.0,
             1.0, -1.0,   1.0, 0.0,
            -1.0,  1.0,   0.0, 1.0,
             1.0,  1.0,   1.0, 1.0,
        ];
        let mut vao: GLuint = 0;
        let mut vbo: GLuint = 0;
        // SAFETY: Called on the GL render thread after `ensure_gl_loaded()`.
        unsafe {
            gl::GenVertexArrays(1, &mut vao);
            gl::GenBuffers(1, &mut vbo);
            gl::BindVertexArray(vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (QUAD.len() * std::mem::size_of::<f32>()) as isize,
                QUAD.as_ptr().cast(),
                gl::STATIC_DRAW,
            );
            gl::BindVertexArray(0);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
        Self {
            vao,
            vbo,
            ctx: current_gl_context(),
        }
    }

    pub fn setup_attrs(&self, program: GLuint) {
        // SAFETY: `self.vao` and `self.vbo` are valid GL objects on the current context.
        unsafe {
            gl::BindVertexArray(self.vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);

            let pos_attr = gl::GetAttribLocation(program, c"position".as_ptr());
            if pos_attr >= 0 {
                gl::EnableVertexAttribArray(pos_attr as GLuint);
                gl::VertexAttribPointer(
                    pos_attr as GLuint,
                    2,
                    gl::FLOAT,
                    gl::FALSE as GLboolean,
                    (4 * std::mem::size_of::<f32>()) as i32,
                    ptr::null(),
                );
            }

            let uv_attr = gl::GetAttribLocation(program, c"texcoord".as_ptr());
            if uv_attr >= 0 {
                gl::EnableVertexAttribArray(uv_attr as GLuint);
                gl::VertexAttribPointer(
                    uv_attr as GLuint,
                    2,
                    gl::FLOAT,
                    gl::FALSE as GLboolean,
                    (4 * std::mem::size_of::<f32>()) as i32,
                    (2 * std::mem::size_of::<f32>()) as *const c_void,
                );
            }
            gl::BindVertexArray(0);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
    }

    pub fn draw(&self) {
        // SAFETY: Draws 4 vertices from the unit-quad VAO configured by `setup_attrs`.
        unsafe {
            gl::BindVertexArray(self.vao);
            gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
            gl::BindVertexArray(0);
        }
    }
}

impl Drop for QuadGeometry {
    fn drop(&mut self) {
        if is_gl_context_current(self.ctx) {
            // SAFETY: Verified the creating OpenGL context is current on this thread before issuing deletes.
            unsafe {
                if self.vbo != 0 {
                    gl::DeleteBuffers(1, &self.vbo);
                }
                if self.vao != 0 {
                    gl::DeleteVertexArrays(1, &self.vao);
                }
            }
        }
    }
}

/// A compiled + linked GLSL program (`VS_SRC` + fragment shader).
pub struct ShaderProgram {
    pub program: GLuint,
    /// GL context the program was linked in; `Drop` deletes it only in that context.
    ctx: Option<usize>,
}

impl ShaderProgram {
    /// Fallibly compiles `VS_SRC` and `fs_src` and links them into a program, cleaning up
    /// intermediate shader objects on every error path without panicking.
    pub fn try_new(fs_src: &str) -> Result<Self, String> {
        Self::try_new_with_vs(VS_SRC, fs_src)
    }

    /// Fallibly compiles `vs_src` and `fs_src` and links them into a program.
    pub fn try_new_with_vs(vs_src: &str, fs_src: &str) -> Result<Self, String> {
        // SAFETY: Called on the GL render thread after `ensure_gl_loaded()`.
        unsafe {
            let vs = compile_shader(vs_src, gl::VERTEX_SHADER)?;
            let fs = match compile_shader(fs_src, gl::FRAGMENT_SHADER) {
                Ok(id) => id,
                Err(err) => {
                    gl::DeleteShader(vs);
                    return Err(err);
                }
            };
            let res = link_program(vs, fs);
            gl::DeleteShader(vs);
            gl::DeleteShader(fs);
            let program = res?;
            Ok(Self {
                program,
                ctx: current_gl_context(),
            })
        }
    }

    pub fn uniform_loc(&self, name: &str) -> GLint {
        let Ok(c_name) = CString::new(name) else {
            return -1;
        };
        // SAFETY: `c_name` is a valid NUL-terminated string.
        unsafe { gl::GetUniformLocation(self.program, c_name.as_ptr()) }
    }

    pub fn use_program(&self) {
        // SAFETY: Binds `self.program` on the active GL render thread.
        unsafe {
            gl::UseProgram(self.program);
        }
    }

    pub fn unuse(&self) {
        // SAFETY: Unbinds active program on the GL render thread.
        unsafe {
            gl::UseProgram(0);
        }
    }
}

impl Drop for ShaderProgram {
    fn drop(&mut self) {
        if self.program != 0 && is_gl_context_current(self.ctx) {
            // SAFETY: Verified the linking OpenGL context is current on this thread before `gl::DeleteProgram`.
            unsafe {
                gl::DeleteProgram(self.program);
            }
        }
    }
}

/// The shared node-output pass (`FS_OUTPUT`): `clamp(dry*input + wet*buffer[layer])`.
pub struct OutputProgram {
    prog: ShaderProgram,
    loc_input: GLint,
    loc_uv_scale: GLint,
    loc_buffer: GLint,
    loc_layer: GLint,
    loc_dry: GLint,
    loc_wet: GLint,
    loc_gamma: GLint,
}

impl OutputProgram {
    pub fn try_new() -> Result<Self, String> {
        let prog = ShaderProgram::try_new(FS_OUTPUT)?;
        let loc_input = prog.uniform_loc("u_input");
        let loc_uv_scale = prog.uniform_loc("u_uv_scale");
        let loc_buffer = prog.uniform_loc("u_buffer");
        let loc_layer = prog.uniform_loc("u_layer");
        let loc_dry = prog.uniform_loc("u_dry");
        let loc_wet = prog.uniform_loc("u_wet");
        let loc_gamma = prog.uniform_loc("u_gamma");
        Ok(Self {
            prog,
            loc_input,
            loc_uv_scale,
            loc_buffer,
            loc_layer,
            loc_dry,
            loc_wet,
            loc_gamma,
        })
    }

    pub fn setup_quad(&self, quad: &QuadGeometry) {
        quad.setup_attrs(self.prog.program);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        quad: &QuadGeometry,
        input_tex: GLuint,
        uv_scale: [f32; 2],
        buffer_tex: GLuint,
        layer: f32,
        dry: f32,
        wet: f32,
        gamma: f32,
    ) {
        self.prog.use_program();
        // SAFETY: Binds textures and sets uniforms for `self.prog` on the active GL thread.
        unsafe {
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, input_tex);
            gl::Uniform1i(self.loc_input, 0);
            gl::Uniform2f(self.loc_uv_scale, uv_scale[0], uv_scale[1]);

            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D_ARRAY, buffer_tex);
            gl::Uniform1i(self.loc_buffer, 1);
            gl::Uniform1f(self.loc_layer, layer);

            gl::Uniform1f(self.loc_dry, dry);
            gl::Uniform1f(self.loc_wet, wet);
            gl::Uniform1f(self.loc_gamma, gamma);
        }
        quad.draw();
        // SAFETY: Unbinds temporary sampler bindings before returning.
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D_ARRAY, 0);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }
        self.prog.unuse();
    }
}

/// Clamps signed `GLint` info-log length into `0..=MAX_GL_INFO_LOG_BYTES` so negative driver
/// values can never wrap `len as usize` into an 18-exabyte OOM allocation.
#[inline]
pub(crate) fn clamp_info_log_len(len: GLint) -> usize {
    (len.max(0) as usize).min(MAX_GL_INFO_LOG_BYTES)
}

unsafe fn compile_shader(src: &str, ty: GLenum) -> Result<GLuint, String> {
    // SAFETY: Caller guarantees active GL context with loaded shader entry points.
    unsafe {
        let shader = gl::CreateShader(ty);
        if shader == 0 {
            return Err("glCreateShader returned 0".to_string());
        }
        let len_i32 = i32::try_from(src.len()).unwrap_or(i32::MAX);
        let src_ptr = src.as_ptr().cast::<GLchar>();
        gl::ShaderSource(shader, 1, &src_ptr, &len_i32);
        gl::CompileShader(shader);

        let mut status = gl::FALSE as GLint;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut status);
        if status != (gl::TRUE as GLint) {
            let mut len: GLint = 0;
            gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut len);
            let cap = clamp_info_log_len(len);
            let msg = if cap > 0 {
                let mut buf = vec![0u8; cap];
                let mut written: GLsizei = 0;
                gl::GetShaderInfoLog(
                    shader,
                    cap as GLsizei,
                    &mut written,
                    buf.as_mut_ptr().cast::<GLchar>(),
                );
                let actual = (written.max(0) as usize).min(cap);
                String::from_utf8_lossy(&buf[..actual]).into_owned()
            } else {
                "unknown shader compile error".to_string()
            };
            gl::DeleteShader(shader);
            return Err(format!("Shader compile error: {msg}"));
        }
        Ok(shader)
    }
}

unsafe fn link_program(vs: GLuint, fs: GLuint) -> Result<GLuint, String> {
    // SAFETY: Caller guarantees active GL context and valid compiled `vs`/`fs` handles.
    unsafe {
        let program = gl::CreateProgram();
        if program == 0 {
            return Err("glCreateProgram returned 0".to_string());
        }
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);

        gl::BindAttribLocation(program, 0, c"position".as_ptr());
        gl::BindAttribLocation(program, 1, c"texcoord".as_ptr());

        gl::LinkProgram(program);

        let mut status = gl::FALSE as GLint;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut status);
        if status != (gl::TRUE as GLint) {
            let mut len: GLint = 0;
            gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut len);
            let cap = clamp_info_log_len(len);
            let msg = if cap > 0 {
                let mut buf = vec![0u8; cap];
                let mut written: GLsizei = 0;
                gl::GetProgramInfoLog(
                    program,
                    cap as GLsizei,
                    &mut written,
                    buf.as_mut_ptr().cast::<GLchar>(),
                );
                let actual = (written.max(0) as usize).min(cap);
                String::from_utf8_lossy(&buf[..actual]).into_owned()
            } else {
                "unknown program link error".to_string()
            };
            gl::DetachShader(program, vs);
            gl::DetachShader(program, fs);
            gl::DeleteProgram(program);
            return Err(format!("Program link error: {msg}"));
        }
        gl::DetachShader(program, vs);
        gl::DetachShader(program, fs);
        Ok(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffgl_core::ffi::ffgl2::{FFGLTextureStruct, ProcessOpenGLStruct};

    #[cfg(unix)]
    #[test]
    fn bundle_binary_looks_beside_the_bundle() {
        use std::path::Path;
        let m = Path::new("/U/Extra Effects/Delay Tap.bundle/Contents/MacOS/delay_tap");
        assert_eq!(core_dir(m), Some(Path::new("/U/Extra Effects")));
    }

    #[cfg(unix)]
    #[test]
    fn loose_library_looks_beside_itself() {
        use std::path::Path;
        let m = Path::new("/build/target/release/libdelay_tap.dylib");
        assert_eq!(core_dir(m), Some(Path::new("/build/target/release")));
    }

    #[cfg(unix)]
    #[test]
    fn macos_dir_outside_a_bundle_is_not_special() {
        use std::path::Path;
        let m = Path::new("/x/Contents/MacOS/plugin");
        assert_eq!(core_dir(m), Some(Path::new("/x/Contents/MacOS")));
    }

    #[test]
    fn abi_version_handshake_rejects_mismatch() {
        assert!(loader::verify_abi_version("delay_core", 2, 2).is_ok());
        let err = loader::verify_abi_version("delay_core", 2, 1);
        assert!(err.is_err());
    }

    #[test]
    fn info_log_len_clamps_negative_and_huge_values() {
        assert_eq!(clamp_info_log_len(-1), 0);
        assert_eq!(clamp_info_log_len(i32::MIN), 0);
        assert_eq!(clamp_info_log_len(128), 128);
        assert_eq!(clamp_info_log_len(i32::MAX), MAX_GL_INFO_LOG_BYTES);
    }

    #[test]
    fn extract_valid_input_texture_rejects_zero_dims_and_zero_handle() {
        let empty = ProcessOpenGLStruct {
            numInputTextures: 0,
            inputTextures: ptr::null_mut(),
            HostFBO: 0,
        };
        assert!(extract_valid_input_texture(&GLInput::from(&empty)).is_none());

        for bad in [
            FFGLTextureStruct {
                Width: 0,
                Height: 1080,
                HardwareWidth: 1920,
                HardwareHeight: 1080,
                Handle: 1,
            },
            FFGLTextureStruct {
                Width: 1920,
                Height: 0,
                HardwareWidth: 1920,
                HardwareHeight: 1080,
                Handle: 1,
            },
            FFGLTextureStruct {
                Width: 1920,
                Height: 1080,
                HardwareWidth: 0,
                HardwareHeight: 1080,
                Handle: 1,
            },
            FFGLTextureStruct {
                Width: 1920,
                Height: 1080,
                HardwareWidth: 1920,
                HardwareHeight: 1080,
                Handle: 0,
            },
        ] {
            let mut tex = bad;
            let mut p: *mut FFGLTextureStruct = ptr::from_mut(&mut tex);
            let proc_s = ProcessOpenGLStruct {
                numInputTextures: 1,
                inputTextures: &raw mut p,
                HostFBO: 0,
            };
            assert!(extract_valid_input_texture(&GLInput::from(&proc_s)).is_none());
        }

        let mut good = FFGLTextureStruct {
            Width: 1920,
            Height: 1080,
            HardwareWidth: 2048,
            HardwareHeight: 2048,
            Handle: 5,
        };
        let mut p: *mut FFGLTextureStruct = ptr::from_mut(&mut good);
        let proc_s = ProcessOpenGLStruct {
            numInputTextures: 1,
            inputTextures: &raw mut p,
            HostFBO: 0,
        };
        let valid = extract_valid_input_texture(&GLInput::from(&proc_s));
        assert!(valid.is_some());
    }

    #[test]
    fn frame_id_tracker_repeats_id_for_double_draw_in_one_host_frame() {
        // SetTime advancing normally; the instance is drawn twice per host frame (preview + output).
        let mut t = FrameIdTracker::new();
        for frame in 0..(HOST_TIME_STALL_DRAWS as u64 * 3) {
            let ms = 1000 + frame * 16;
            assert_eq!(t.next_from_host_ms(ms), ms);
            assert_eq!(
                t.next_from_host_ms(ms),
                ms,
                "second draw must reuse the frame id"
            );
        }
    }

    #[test]
    fn frame_id_tracker_falls_back_only_after_host_time_stalls() {
        let mut t1 = FrameIdTracker::new();
        let mut t2 = FrameIdTracker::new();

        // Host never updates SetTime (frozen at 1000 ms): host id until the stall threshold.
        for _ in 0..HOST_TIME_STALL_DRAWS {
            assert_eq!(t1.next_from_host_ms(1000), 1000);
            assert_eq!(t2.next_from_host_ms(1000), 1000);
        }

        // Past the threshold, ids advance every draw, in lockstep across instances started together.
        let a1 = t1.next_from_host_ms(1000);
        let b1 = t2.next_from_host_ms(1000);
        assert_eq!(a1, b1);
        assert_ne!(a1, 1000);
        assert_ne!(a1 & FALLBACK_FRAME_ID_TAG, 0);

        let a2 = t1.next_from_host_ms(1000);
        let b2 = t2.next_from_host_ms(1000);
        assert_eq!(a2, b2);
        assert_ne!(a2, a1);

        // Once SetTime resumes advancing, tracker immediately switches back to host timestamps.
        assert_eq!(t1.next_from_host_ms(1016), 1016);
        assert_eq!(t1.next_from_host_ms(1016), 1016);
        assert_eq!(t1.next_from_host_ms(1033), 1033);
    }

    #[test]
    fn gl_load_retry_is_rate_limited_not_latched() {
        let now = Instant::now();
        assert!(gl_load_retry_due(None, now));
        assert!(!gl_load_retry_due(Some(now), now));
        assert!(gl_load_retry_due(Some(now), now + GL_LOAD_RETRY_INTERVAL));
    }

    #[test]
    fn context_gate_rejects_missing_or_foreign_context() {
        // No GL context is current in unit tests.
        assert_eq!(current_gl_context(), None);
        assert!(!is_gl_context_current(None));
        assert!(!is_gl_context_current(Some(0xDEAD_BEEF)));
    }

    #[test]
    fn quad_and_shader_drop_without_gl_context_do_not_crash() {
        // Construct dummy handles without a GL context and ensure Drop skips gl::Delete*.
        let q = QuadGeometry {
            vao: 1,
            vbo: 2,
            ctx: Some(0xDEAD_BEEF),
        };
        let s = ShaderProgram {
            program: 3,
            ctx: Some(0xDEAD_BEEF),
        };
        drop(q);
        drop(s);
    }
}

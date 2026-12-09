use std::ptr;
use std::sync::LazyLock;

use gl::types::*;

use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::parameters::{
    ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};
use ffgl_core::{FFGLData, GLInput};

use pluglib::{
    current_gl_context, ensure_gl_loaded, extract_valid_input_texture, is_gl_context_current,
    passthrough_blit, GlStateGuard, QuadGeometry, ShaderProgram,
};

static VS_SRC: &str = include_str!("shaders/fullscreen.vert.glsl");
static FS_SRC: &str = include_str!("shaders/slew.frag.glsl");

const NUM_PARAMS: usize = 1;

static PARAM_INFOS: LazyLock<[SimpleParamInfo; NUM_PARAMS]> = LazyLock::new(|| {
    [SimpleParamInfo {
        name: c"Rate".to_owned(),
        param_type: ParameterTypes::Standard,
        default: Some(0.1),
        ..Default::default()
    }]
});

pub struct SlewLimiter {
    rate: f32,
    gpu: Option<GpuState>,
    shader_failed: bool,
}

struct GpuState {
    program: ShaderProgram,
    quad: QuadGeometry,
    fbo: GLuint,
    textures: [GLuint; 2],
    tex_width: u32,
    tex_height: u32,
    current: usize,
    seeded: bool,
    loc_input: GLint,
    loc_previous: GLint,
    loc_rate: GLint,
    loc_uv_scale: GLint,
    /// GL context the FBO/textures are created in; `Drop` deletes them only in that context.
    ctx: Option<usize>,
}

impl GpuState {
    fn try_new() -> Result<Self, String> {
        let program = ShaderProgram::try_new_with_vs(VS_SRC, FS_SRC)?;
        let quad = QuadGeometry::new();
        quad.setup_attrs(program.program);

        let loc_input = program.uniform_loc("u_input");
        let loc_previous = program.uniform_loc("u_previous");
        let loc_rate = program.uniform_loc("u_rate");
        let loc_uv_scale = program.uniform_loc("u_uv_scale");

        Ok(Self {
            program,
            quad,
            fbo: 0,
            textures: [0; 2],
            tex_width: 0,
            tex_height: 0,
            current: 0,
            seeded: false,
            loc_input,
            loc_previous,
            loc_rate,
            loc_uv_scale,
            ctx: current_gl_context(),
        })
    }

    fn ensure_textures(&mut self, req_width: u32, req_height: u32) -> bool {
        if req_width == 0 || req_height == 0 {
            return false;
        }

        let mut max_tex: GLint = 0;
        // SAFETY: Invoked inside `draw()` after `ensure_gl_loaded()`.
        unsafe {
            gl::GetIntegerv(gl::MAX_TEXTURE_SIZE, &mut max_tex);
        }
        let max_dim = if max_tex > 0 { max_tex as u32 } else { 4096 };
        let width = req_width.min(max_dim).max(1);
        let height = req_height.min(max_dim).max(1);

        if self.tex_width == width
            && self.tex_height == height
            && self.fbo != 0
            && self.textures[0] != 0
            && self.textures[1] != 0
        {
            return true;
        }

        // Clean up prior allocations and drain stale GL errors.
        // SAFETY: Runs on the active GL render thread under `GlStateGuard`.
        unsafe {
            if self.textures[0] != 0 || self.textures[1] != 0 {
                gl::DeleteTextures(2, self.textures.as_ptr());
                self.textures = [0; 2];
            }
            if self.fbo != 0 {
                gl::DeleteFramebuffers(1, &self.fbo);
                self.fbo = 0;
            }
            for _ in 0..32 {
                if gl::GetError() == gl::NO_ERROR {
                    break;
                }
            }

            gl::GenTextures(2, self.textures.as_mut_ptr());
            if self.textures[0] == 0 || self.textures[1] == 0 {
                gl::DeleteTextures(2, self.textures.as_ptr());
                self.textures = [0; 2];
                return false;
            }

            for &tex in &self.textures {
                gl::BindTexture(gl::TEXTURE_2D, tex);
                gl::TexImage2D(
                    gl::TEXTURE_2D,
                    0,
                    gl::RGBA8 as i32,
                    width as i32,
                    height as i32,
                    0,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    ptr::null(),
                );
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
                gl::TexParameteri(
                    gl::TEXTURE_2D,
                    gl::TEXTURE_WRAP_S,
                    gl::CLAMP_TO_EDGE as i32,
                );
                gl::TexParameteri(
                    gl::TEXTURE_2D,
                    gl::TEXTURE_WRAP_T,
                    gl::CLAMP_TO_EDGE as i32,
                );
            }
            gl::BindTexture(gl::TEXTURE_2D, 0);

            gl::GenFramebuffers(1, &mut self.fbo);
            if self.fbo == 0 || gl::GetError() != gl::NO_ERROR {
                gl::DeleteTextures(2, self.textures.as_ptr());
                if self.fbo != 0 {
                    gl::DeleteFramebuffers(1, &self.fbo);
                }
                self.textures = [0; 2];
                self.fbo = 0;
                return false;
            }

            // Deterministically clear both ping-pong textures via FBO `glClear(0, 0, 0, 0)`
            // (`GlStateGuard` has already disabled scissor and enabled full color writemask)
            // so stale/sensitive GPU memory can never bleed onto the live stage output.
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.fbo);
            gl::ClearColor(0.0, 0.0, 0.0, 0.0);
            for &tex in &self.textures {
                gl::FramebufferTexture2D(
                    gl::DRAW_FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_2D,
                    tex,
                    0,
                );
                if gl::CheckFramebufferStatus(gl::DRAW_FRAMEBUFFER) != gl::FRAMEBUFFER_COMPLETE {
                    gl::FramebufferTexture2D(
                        gl::DRAW_FRAMEBUFFER,
                        gl::COLOR_ATTACHMENT0,
                        gl::TEXTURE_2D,
                        0,
                        0,
                    );
                    gl::DeleteFramebuffers(1, &self.fbo);
                    gl::DeleteTextures(2, self.textures.as_ptr());
                    self.fbo = 0;
                    self.textures = [0; 2];
                    return false;
                }
                gl::Clear(gl::COLOR_BUFFER_BIT);
            }
            gl::FramebufferTexture2D(
                gl::DRAW_FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                0,
                0,
            );
        }

        self.tex_width = width;
        self.tex_height = height;
        self.current = 0;
        self.seeded = false;
        true
    }

    fn render(
        &mut self,
        input_tex: GLuint,
        rate: f32,
        uv_scale: [f32; 2],
        host_fbo: GLuint,
        host_viewport: [GLint; 4],
    ) {
        let prev_tex = self.textures[self.current];
        let write_tex = self.textures[1 - self.current];

        // Seed directly to the first live input frame (`effective_rate = 1.0`) after alloc/resize.
        let effective_rate = if self.seeded {
            let r2 = rate * rate;
            r2 * r2
        } else {
            self.seeded = true;
            1.0
        };

        // Pass 1: render slew result into `write_tex`.
        // SAFETY: Runs on the active GL render thread; `GlStateGuard` restores all state on return.
        unsafe {
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.fbo);
            gl::FramebufferTexture2D(
                gl::DRAW_FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                write_tex,
                0,
            );
            gl::Viewport(0, 0, self.tex_width as i32, self.tex_height as i32);

            self.program.use_program();

            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, input_tex);
            gl::Uniform1i(self.loc_input, 0);

            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, prev_tex);
            gl::Uniform1i(self.loc_previous, 1);

            gl::Uniform1f(self.loc_rate, effective_rate);
            gl::Uniform2f(self.loc_uv_scale, uv_scale[0], uv_scale[1]);
        }

        self.quad.draw();

        // Pass 2: blit `write_tex` to host FBO (`GlStateGuard` restores READ/DRAW FBOs & viewport).
        // SAFETY: Both `self.fbo` (`READ_FRAMEBUFFER`) and `host_fbo` (`DRAW_FRAMEBUFFER`) are valid.
        unsafe {
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.fbo);
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, host_fbo);
            gl::BlitFramebuffer(
                0,
                0,
                self.tex_width as i32,
                self.tex_height as i32,
                host_viewport[0],
                host_viewport[1],
                host_viewport[0].saturating_add(host_viewport[2]),
                host_viewport[1].saturating_add(host_viewport[3]),
                gl::COLOR_BUFFER_BIT,
                gl::LINEAR,
            );
            gl::FramebufferTexture2D(
                gl::READ_FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                0,
                0,
            );
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }
        self.program.unuse();

        self.current = 1 - self.current;
    }
}

impl Drop for GpuState {
    fn drop(&mut self) {
        if is_gl_context_current(self.ctx) {
            // SAFETY: Verified the creating OpenGL context is current on this thread before issuing deletes.
            unsafe {
                if self.textures[0] != 0 || self.textures[1] != 0 {
                    gl::DeleteTextures(2, self.textures.as_ptr());
                }
                if self.fbo != 0 {
                    gl::DeleteFramebuffers(1, &self.fbo);
                }
            }
        }
    }
}

impl SimpleFFGLInstance for SlewLimiter {
    fn new(_inst_data: &FFGLData) -> Self {
        Self {
            rate: 0.1,
            gpu: None,
            shader_failed: false,
        }
    }

    fn draw(&mut self, _data: &FFGLData, frame_data: GLInput) {
        let Some(tex_in) = extract_valid_input_texture(&frame_data) else {
            return;
        };
        if !ensure_gl_loaded() {
            return;
        }

        let guard = GlStateGuard::save_and_prepare();

        if self.gpu.is_none() && !self.shader_failed {
            match GpuState::try_new() {
                Ok(g) => {
                    self.gpu = Some(g);
                }
                Err(err) => {
                    tracing::error!(
                        "slew-limiter shader init failed, latching passthrough: {err}"
                    );
                    self.shader_failed = true;
                }
            }
        }

        if let Some(gpu) = self.gpu.as_mut() {
            if gpu.ensure_textures(tex_in.width, tex_in.height) {
                gpu.render(
                    tex_in.handle,
                    self.rate,
                    tex_in.uv_scale,
                    guard.host_draw_fbo(),
                    guard.host_viewport(),
                );
                return;
            }
        }

        passthrough_blit(
            tex_in.handle,
            tex_in.width,
            tex_in.height,
            guard.host_draw_fbo(),
            guard.host_viewport(),
        );
    }

    fn num_params() -> usize {
        NUM_PARAMS
    }

    fn param_info(index: usize) -> &'static dyn ParamInfo {
        PARAM_INFOS
            .get(index)
            .map(|p| p as &dyn ParamInfo)
            .unwrap_or(&FALLBACK_PARAM_INFO)
    }

    fn get_param(&self, index: usize) -> f32 {
        match index {
            0 => self.rate,
            _ => 0.0,
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if !value.is_finite() {
            return;
        }
        if index == 0 {
            self.rate = value.clamp(0.0, 1.0);
        }
    }

    fn plugin_info() -> ffgl_core::info::PluginInfo {
        ffgl_core::info::PluginInfo {
            unique_id: *b"SlwL",
            name: *b"Slew Limiter    ",
            ty: ffgl_core::info::PluginType::Effect,
            about: "Per-pixel temporal slew limiter".to_string(),
            description: "Limits how fast each pixel can change color".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffgl_core::ffi::ffgl2::FFGLViewportStruct;

    #[test]
    fn params_bounds_nan_rejection_and_drop_safety() {
        let vp = FFGLViewportStruct {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let mut s = SlewLimiter::new(&FFGLData::new(&vp));
        assert_eq!(SlewLimiter::param_info(99).name(), c"");
        assert_eq!(s.get_param(99), 0.0);

        s.set_param(0, f32::NAN);
        assert!((s.get_param(0) - 0.1).abs() < 1e-6);

        s.set_param(0, 5.0);
        assert_eq!(s.get_param(0), 1.0);
        s.set_param(99, 0.5);
    }
}

//! Varispeed Write (`VsWr`) — the record head of the Varispeed atom.

mod params;
mod shader;

use gl::types::*;

use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::{FFGLData, GLInput};

use params::{WriteParams, NUM_PARAMS};
use pluglib::{
    current_gl_context, ensure_gl_loaded, extract_valid_input_texture, is_gl_context_current,
    passthrough_blit, vc_api, FrameIdTracker, GlStateGuard, ValidTexture,
};
use shader::WriteShaders;

const TAPE_SCALE: f32 = 1.0;

pub struct VarispeedWrite {
    params: WriteParams,
    shaders: Option<WriteShaders>,
    shader_failed: bool,
    fbo: GLuint,
    /// GL context `fbo` was created in; `Drop` deletes it only in that context.
    fbo_ctx: Option<usize>,
    frame_tracker: FrameIdTracker,
    frame_count: u64,
    acquired_channel: u32,
}

impl VarispeedWrite {
    fn draw_write(
        &mut self,
        data: &FFGLData,
        tex_in: ValidTexture,
        host_fbo: GLuint,
        host_viewport: [GLint; 4],
    ) {
        let fid = self.frame_tracker.next_frame_id(data);
        let send = self.params.send();

        if let (Some(vc), Some(shaders)) = (vc_api(), self.shaders.as_ref()) {
            let ch = self.params.channel();
            if send > 0.0 && self.fbo != 0 {
                let tape_w = ((tex_in.width as f32 * TAPE_SCALE).round() as u32).max(1);
                let tape_h = ((tex_in.height as f32 * TAPE_SCALE).round() as u32).max(1);
                let record_index = (vc.write_tick)(ch, tape_w, tape_h, fid);
                let tex = (vc.tex)(ch);
                let buf_w = (vc.tex_width)(ch);
                let buf_h = (vc.tex_height)(ch);
                let depth = (vc.depth)();

                if tex != 0 && depth != 0 && buf_w != 0 && buf_h != 0 {
                    let confined = (vc.loop_slot)(ch, fid);
                    let append = (record_index % depth as u64) as u32;
                    let wp = if confined >= 0 {
                        (confined as u32) % depth
                    } else {
                        append
                    };

                    let record = |layer: u32| {
                        // SAFETY: Attaches `tex` layer to `self.fbo` and renders at actual allocated
                        // buffer dimensions (`buf_w x buf_h`) on the active GL thread.
                        unsafe {
                            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.fbo);
                            gl::FramebufferTextureLayer(
                                gl::DRAW_FRAMEBUFFER,
                                gl::COLOR_ATTACHMENT0,
                                tex,
                                0,
                                layer as i32,
                            );
                            gl::Viewport(0, 0, buf_w as i32, buf_h as i32);
                        }
                        shaders.write_pass(tex_in.handle, tex_in.uv_scale, send);
                    };

                    record(wp);

                    if confined >= 0 {
                        let len = (vc.loop_len)(ch, fid);
                        let inside = len > 0 && (append as i64) < len;
                        if !inside && append != wp {
                            record(append);
                        }
                    }

                    // SAFETY: Detaches texture layer from `self.fbo` after recording.
                    unsafe {
                        gl::FramebufferTextureLayer(
                            gl::DRAW_FRAMEBUFFER,
                            gl::COLOR_ATTACHMENT0,
                            0,
                            0,
                            0,
                        );
                    }
                }
            }
        }

        if let Some(shaders) = self.shaders.as_ref() {
            // SAFETY: Restores host DRAW_FRAMEBUFFER and viewport for transparent passthrough.
            unsafe {
                gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, host_fbo);
                gl::Viewport(
                    host_viewport[0],
                    host_viewport[1],
                    host_viewport[2],
                    host_viewport[3],
                );
            }
            shaders.output.draw(
                &shaders.quad,
                tex_in.handle,
                tex_in.uv_scale,
                0,
                0.0,
                1.0,
                0.0,
                1.0,
            );
        }
    }
}

impl SimpleFFGLInstance for VarispeedWrite {
    fn new(_inst_data: &FFGLData) -> Self {
        if let Some(vc) = vc_api() {
            (vc.acquire)(0);
        }

        Self {
            params: WriteParams::new(),
            shaders: None,
            shader_failed: false,
            fbo: 0,
            fbo_ctx: None,
            frame_tracker: FrameIdTracker::new(),
            frame_count: 0,
            acquired_channel: 0,
        }
    }

    fn draw(&mut self, data: &FFGLData, frame_data: GLInput) {
        let Some(tex_in) = extract_valid_input_texture(&frame_data) else {
            return;
        };
        if !ensure_gl_loaded() {
            return;
        }

        let guard = GlStateGuard::save_and_prepare();

        if self.shaders.is_none() && !self.shader_failed {
            match WriteShaders::try_new() {
                Ok(s) => {
                    self.shaders = Some(s);
                    // SAFETY: Active GL context verified by `ensure_gl_loaded()`.
                    unsafe {
                        gl::GenFramebuffers(1, &mut self.fbo);
                    }
                    self.fbo_ctx = current_gl_context();
                }
                Err(err) => {
                    tracing::error!(
                        "varispeed-write shader init failed, latching passthrough: {err}"
                    );
                    self.shader_failed = true;
                }
            }
        }

        if self.shaders.is_none() {
            passthrough_blit(
                tex_in.handle,
                tex_in.width,
                tex_in.height,
                guard.host_draw_fbo(),
                guard.host_viewport(),
            );
            return;
        }

        self.draw_write(data, tex_in, guard.host_draw_fbo(), guard.host_viewport());

        self.frame_count = self.frame_count.wrapping_add(1);
        if self.frame_count.is_multiple_of(300) {
            tracing::info!(
                frame = self.frame_count,
                send = format!("{:.2}", self.params.send()),
                recording = self.params.send() > 0.0,
                tex_w = tex_in.width,
                tex_h = tex_in.height,
                "varispeed-write status"
            );
        }
    }

    fn num_params() -> usize {
        NUM_PARAMS
    }

    fn param_info(index: usize) -> &'static dyn ffgl_core::parameters::ParamInfo {
        params::param_info(index)
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index)
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.params.set(index, value);
        if index == params::PARAM_CHANNEL {
            let new_ch = self.params.channel();
            if new_ch != self.acquired_channel {
                if let Some(vc) = vc_api() {
                    (vc.release)(self.acquired_channel);
                    (vc.acquire)(new_ch);
                }
                self.acquired_channel = new_ch;
            }
        }
    }

    fn plugin_info() -> ffgl_core::info::PluginInfo {
        ffgl_core::info::PluginInfo {
            unique_id: *b"VsWr",
            name: *b"Varispeed Write ",
            ty: ffgl_core::info::PluginType::Effect,
            about: "Varispeed record head: full-ring recorder; Send=0 freezes the loop for varispeed playback".to_string(),
            description: "Varispeed — Write head (pairs with Varispeed Read on the shared tape)".to_string(),
        }
    }
}

impl Drop for VarispeedWrite {
    fn drop(&mut self) {
        if let Some(vc) = vc_api() {
            (vc.release)(self.acquired_channel);
        }
        if self.fbo != 0 && is_gl_context_current(self.fbo_ctx) {
            // SAFETY: Verified the creating OpenGL context is current on this thread before `gl::DeleteFramebuffers`.
            unsafe {
                gl::DeleteFramebuffers(1, &self.fbo);
            }
        }
    }
}

ffgl_core::plugin_main!(ffgl_core::handler::simplified::SimpleFFGLHandler<VarispeedWrite>);

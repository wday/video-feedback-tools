//! Delay Write (`DlyW`) — the record head of the v3 delay line.

mod params;
mod shader;

use std::time::Instant;

use gl::types::*;

use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::{FFGLData, GLInput};

use params::{SyncMode, WriteParams, NUM_PARAMS};
use pluglib::{
    api, current_gl_context, ensure_gl_loaded, extract_valid_input_texture, is_gl_context_current,
    passthrough_blit, FrameIdTracker, GlStateGuard, ValidTexture,
};
use shader::WriteShaders;

const TAPE_SCALE: f32 = 1.0;

pub struct DelayWrite {
    params: WriteParams,
    shaders: Option<WriteShaders>,
    shader_failed: bool,
    fbo: GLuint,
    /// GL context `fbo` was created in; `Drop` deletes it only in that context.
    fbo_ctx: Option<usize>,
    acquired_channel: usize,
    fps_estimate: f32,
    last_frame_time: Option<Instant>,
    frame_tracker: FrameIdTracker,
    frame_count: u64,
    latched_delay: u32,
    last_bpm: f32,
    last_sync_mode: SyncMode,
    last_subdivision: f32,
    last_delay_ms: f32,
    last_delay_frames: u32,
}

impl DelayWrite {
    fn compute_delay_frames(&self, bpm: f32, max: u32) -> u32 {
        let mode = match self.params.sync_mode() {
            SyncMode::Subdivision => delay_dsp::SyncMode::Subdivision,
            SyncMode::Ms => delay_dsp::SyncMode::Ms,
            SyncMode::Frames => delay_dsp::SyncMode::Frames,
        };
        delay_dsp::delay_frames(
            mode,
            self.params.subdivision_beats(),
            self.params.delay_ms(),
            self.params.delay_frames_raw(),
            bpm,
            self.fps_estimate,
            max,
        )
    }

    fn delay_frames(&mut self, bpm: f32, max: u32) -> u32 {
        let max = max.max(1);
        let safe_bpm = if bpm.is_finite() { bpm } else { 120.0 };
        let sync = self.params.sync_mode();
        let subdivision = self.params.subdivision_beats();
        let delay_ms = self.params.delay_ms();
        let delay_raw = self.params.delay_frames_raw();

        let changed = sync != self.last_sync_mode
            || (safe_bpm - self.last_bpm).abs() > 0.5
            || subdivision != self.last_subdivision
            || (delay_ms - self.last_delay_ms).abs() > 0.5
            || delay_raw != self.last_delay_frames
            || self.latched_delay == 0;

        if changed {
            self.latched_delay = self.compute_delay_frames(safe_bpm, max);
            self.last_bpm = safe_bpm;
            self.last_sync_mode = sync;
            self.last_subdivision = subdivision;
            self.last_delay_ms = delay_ms;
            self.last_delay_frames = delay_raw;
        }
        self.latched_delay.clamp(1, max)
    }

    fn update_fps(&mut self) {
        if !self.fps_estimate.is_finite() || self.fps_estimate <= 0.0 {
            self.fps_estimate = 60.0;
        }
        let now = Instant::now();
        if let Some(last) = self.last_frame_time {
            let delta = now.duration_since(last).as_secs_f32();
            if delta > 0.0 && delta < 1.0 {
                let instant_fps = 1.0 / delta;
                if instant_fps.is_finite() {
                    self.fps_estimate += 0.05 * (instant_fps - self.fps_estimate);
                }
            }
        }
        self.last_frame_time = Some(now);
    }

    fn draw_write(
        &mut self,
        data: &FFGLData,
        tex_in: ValidTexture,
        host_fbo: GLuint,
        host_viewport: [GLint; 4],
    ) {
        let fid = self.frame_tracker.next_frame_id(data);

        // Clean passthrough if delay-core is unavailable or quarantined.
        let Some(core) = api() else {
            if let Some(shaders) = self.shaders.as_ref() {
                // SAFETY: Restores host DRAW_FRAMEBUFFER and viewport before passthrough draw.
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
            return;
        };

        let ch = self.params.channel();
        let loop_length = self.delay_frames(data.host_beat.bpm, (core.buffer_depth)());
        let tape_w = ((tex_in.width as f32 * TAPE_SCALE).round() as u32).max(1);
        let tape_h = ((tex_in.height as f32 * TAPE_SCALE).round() as u32).max(1);

        (core.frame_tick)(ch, loop_length, tape_w, tape_h, fid);
        let tex = (core.tex)(ch);
        let buf_size = (core.buf_size)(ch);
        let buf_w = (core.tex_width)(ch);
        let buf_h = (core.tex_height)(ch);
        let frame_index = (core.frame_index)(ch);

        let Some(shaders) = self.shaders.as_ref() else {
            return;
        };

        if tex != 0 && buf_size != 0 && buf_w != 0 && buf_h != 0 && self.fbo != 0 {
            let wp = delay_dsp::Ring::for_buffer(buf_size).write_slot(frame_index);
            let send = self.params.send();
            // SAFETY: Attaches `tex` layer `wp` to `self.fbo` and sets viewport to actual allocated
            // buffer dimensions (handling 4K VRAM-capped downscaling without clipping).
            unsafe {
                gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.fbo);
                gl::FramebufferTextureLayer(
                    gl::DRAW_FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    tex,
                    0,
                    wp as i32,
                );
                gl::Viewport(0, 0, buf_w as i32, buf_h as i32);
            }
            shaders.write_pass(tex_in.handle, tex_in.uv_scale, send);
            // SAFETY: Detach texture layer so `self.fbo` does not hold a stale attachment reference.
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

        // SAFETY: Binds host target FBO and viewport for transparent passthrough output.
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

impl SimpleFFGLInstance for DelayWrite {
    fn new(_inst_data: &FFGLData) -> Self {
        if let Some(core) = api() {
            (core.acquire)(0);
        }

        Self {
            params: WriteParams::new(),
            shaders: None,
            shader_failed: false,
            fbo: 0,
            fbo_ctx: None,
            acquired_channel: 0,
            fps_estimate: 60.0,
            last_frame_time: None,
            frame_tracker: FrameIdTracker::new(),
            frame_count: 0,
            latched_delay: 0,
            last_bpm: 0.0,
            last_sync_mode: SyncMode::Subdivision,
            last_subdivision: 0.0,
            last_delay_ms: 0.0,
            last_delay_frames: 0,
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
                    tracing::error!("delay-write shader init failed, latching passthrough: {err}");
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

        self.update_fps();
        self.draw_write(data, tex_in, guard.host_draw_fbo(), guard.host_viewport());

        self.frame_count = self.frame_count.wrapping_add(1);
        if self.frame_count.is_multiple_of(300) {
            tracing::info!(
                frame = self.frame_count,
                channel = self.params.channel() + 1,
                delay_frames = self.latched_delay,
                send = format!("{:.2}", self.params.send()),
                fps = format!("{:.1}", self.fps_estimate),
                bpm = format!("{:.1}", data.host_beat.bpm),
                tex_w = tex_in.width,
                tex_h = tex_in.height,
                "delay-write status"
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
                if let Some(core) = api() {
                    (core.release)(self.acquired_channel);
                    (core.acquire)(new_ch);
                }
                self.acquired_channel = new_ch;
            }
        }
    }

    fn plugin_info() -> ffgl_core::info::PluginInfo {
        ffgl_core::info::PluginInfo {
            unique_id: *b"DlyW",
            name: *b"Delay Write     ",
            ty: ffgl_core::info::PluginType::Effect,
            about: "Delay record head: writes Send*input to a shared channel (pure write head), passes input through".to_string(),
            description: "v3 delay line — Write head (pairs with Delay Tap on the same Channel)".to_string(),
        }
    }
}

impl Drop for DelayWrite {
    fn drop(&mut self) {
        if let Some(core) = api() {
            (core.release)(self.acquired_channel);
        }
        if self.fbo != 0 && is_gl_context_current(self.fbo_ctx) {
            // SAFETY: Verified the creating OpenGL context is current on this thread before `gl::DeleteFramebuffers`.
            unsafe {
                gl::DeleteFramebuffers(1, &self.fbo);
            }
        }
    }
}

ffgl_core::plugin_main!(ffgl_core::handler::simplified::SimpleFFGLHandler<DelayWrite>);

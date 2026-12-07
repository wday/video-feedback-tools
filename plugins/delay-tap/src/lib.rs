//! Delay Tap (`DlyT`) — the read head of the v3 delay line.

mod params;

use gl::types::*;

use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::{FFGLData, GLInput};

use params::{TapParams, NUM_PARAMS};
use pluglib::{
    api, ensure_gl_loaded, extract_valid_input_texture, passthrough_blit, FrameIdTracker,
    GlStateGuard, OutputProgram, QuadGeometry,
};

pub struct DelayTap {
    params: TapParams,
    quad: Option<QuadGeometry>,
    output: Option<OutputProgram>,
    shader_failed: bool,
    acquired_channel: usize,
    frame_tracker: FrameIdTracker,
    frame_count: u64,
}

impl DelayTap {
    fn draw_tap(
        &mut self,
        frame_id: u64,
        input_tex: GLuint,
        uv_scale: [f32; 2],
        host_fbo: GLuint,
        host_viewport: [GLint; 4],
    ) {
        let (tex, read_pos, wet) = if let Some(core) = api() {
            let ch = self.params.channel();
            (core.frame_tick)(ch, 0, 0, 0, frame_id);
            let tex = (core.tex)(ch);
            let buf_size = (core.buf_size)(ch);
            let frame_index = (core.frame_index)(ch);
            if buf_size == 0 || tex == 0 {
                (0, 0u32, 0.0)
            } else {
                (
                    tex,
                    delay_dsp::Ring::for_buffer(buf_size).read_slot(frame_index),
                    self.params.wet(),
                )
            }
        } else {
            // Core missing/quarantined/ABI-mismatched -> clean dry passthrough.
            (0, 0u32, 0.0)
        };

        let (Some(quad), Some(output)) = (self.quad.as_ref(), self.output.as_ref()) else {
            return;
        };
        // SAFETY: Binds host draw FBO and viewport on the active GL thread.
        unsafe {
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, host_fbo);
            gl::Viewport(
                host_viewport[0],
                host_viewport[1],
                host_viewport[2],
                host_viewport[3],
            );
        }
        output.draw(
            quad,
            input_tex,
            uv_scale,
            tex,
            read_pos as f32,
            self.params.dry(),
            wet,
            self.params.gamma(),
        );
    }
}

impl SimpleFFGLInstance for DelayTap {
    fn new(_inst_data: &FFGLData) -> Self {
        if let Some(core) = api() {
            (core.acquire)(0);
        }

        Self {
            params: TapParams::new(),
            quad: None,
            output: None,
            shader_failed: false,
            acquired_channel: 0,
            frame_tracker: FrameIdTracker::new(),
            frame_count: 0,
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

        if self.output.is_none() && !self.shader_failed {
            match OutputProgram::try_new() {
                Ok(output) => {
                    let quad = QuadGeometry::new();
                    output.setup_quad(&quad);
                    self.quad = Some(quad);
                    self.output = Some(output);
                }
                Err(err) => {
                    tracing::error!("delay-tap shader init failed, latching passthrough: {err}");
                    self.shader_failed = true;
                }
            }
        }

        if self.output.is_none() {
            passthrough_blit(
                tex_in.handle,
                tex_in.width,
                tex_in.height,
                guard.host_draw_fbo(),
                guard.host_viewport(),
            );
            return;
        }

        let fid = self.frame_tracker.next_frame_id(data);
        self.draw_tap(
            fid,
            tex_in.handle,
            tex_in.uv_scale,
            guard.host_draw_fbo(),
            guard.host_viewport(),
        );

        self.frame_count = self.frame_count.wrapping_add(1);
        if self.frame_count.is_multiple_of(300) {
            tracing::info!(
                frame = self.frame_count,
                channel = self.params.channel() + 1,
                dry = format!("{:.2}", self.params.dry()),
                wet = format!("{:.2}", self.params.wet()),
                blend = if (self.params.gamma() - 1.0).abs() < 1e-4 {
                    "perceptual"
                } else {
                    "linear"
                },
                bpm = format!("{:.1}", data.host_beat.bpm),
                "delay-tap status"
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
            unique_id: *b"DlyT",
            name: *b"Delay Tap       ",
            ty: ffgl_core::info::PluginType::Effect,
            about: "Delay read head: Dry*source + Wet*delayed (full lap). Place first in source->Tap->FX->Write".to_string(),
            description: "v3 delay line — Tap head (pairs with Delay Write on the same Channel)".to_string(),
        }
    }
}

impl Drop for DelayTap {
    fn drop(&mut self) {
        if let Some(core) = api() {
            (core.release)(self.acquired_channel);
        }
    }
}

ffgl_core::plugin_main!(ffgl_core::handler::simplified::SimpleFFGLHandler<DelayTap>);

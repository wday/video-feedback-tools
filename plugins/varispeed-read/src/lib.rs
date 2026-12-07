//! Varispeed Read (`VsRd`) — the playback head of the Varispeed atom.

mod params;
mod shader;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use gl::types::*;

use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::{FFGLData, GLInput};

use params::{LoopMode, ReadParams, SyncMode, NUM_PARAMS};
use pluglib::{
    ensure_gl_loaded, extract_valid_input_texture, passthrough_blit, vc_api, FrameIdTracker,
    GlStateGuard, ValidTexture,
};
use shader::ReadShaders;
use varispeed_dsp::{
    advance_age, advance_head, anchor_age, confined_slot, sample_age, sample_confined, warp_offset,
};

const BEATS_PER_BAR: f32 = 4.0;

fn next_owner() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub struct VarispeedRead {
    params: ReadParams,
    shaders: Option<ReadShaders>,
    shader_failed: bool,
    frame_tracker: FrameIdTracker,
    frame_count: u64,
    owner: u64,
    fps_estimate: f32,
    last_frame_time: Option<Instant>,
    latched_loop: u32,
    last_bpm: f32,
    last_sync_mode: SyncMode,
    last_subdivision: f32,
    last_loop_ms: f32,
    last_loop_frames: u32,
    age: f64,
    head: f64,
    prev_record_index: u64,
    have_prev: bool,
    seeded_len: u32,
    last_mode: Option<LoopMode>,
    acquired_channel: u32,
}

impl VarispeedRead {
    fn compute_loop_frames(&self, bpm: f32, max: u32) -> u32 {
        let mode = match self.params.sync_mode() {
            SyncMode::Subdivision => delay_dsp::SyncMode::Subdivision,
            SyncMode::Ms => delay_dsp::SyncMode::Ms,
            SyncMode::Frames => delay_dsp::SyncMode::Frames,
        };
        delay_dsp::delay_frames(
            mode,
            self.params.subdivision_beats(),
            self.params.loop_ms(),
            self.params.loop_frames_raw(),
            bpm,
            self.fps_estimate,
            max,
        )
    }

    fn loop_frames(&mut self, bpm: f32, max: u32) -> u32 {
        let max = max.max(1);
        let safe_bpm = if bpm.is_finite() { bpm } else { 120.0 };
        let sync = self.params.sync_mode();
        let subdivision = self.params.subdivision_beats();
        let loop_ms = self.params.loop_ms();
        let loop_raw = self.params.loop_frames_raw();

        let changed = sync != self.last_sync_mode
            || (safe_bpm - self.last_bpm).abs() > 0.5
            || subdivision != self.last_subdivision
            || (loop_ms - self.last_loop_ms).abs() > 0.5
            || loop_raw != self.last_loop_frames
            || self.latched_loop == 0;

        if changed {
            self.latched_loop = self.compute_loop_frames(safe_bpm, max);
            self.last_bpm = safe_bpm;
            self.last_sync_mode = sync;
            self.last_subdivision = subdivision;
            self.last_loop_ms = loop_ms;
            self.last_loop_frames = loop_raw;
        }
        self.latched_loop.clamp(1, max)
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

    fn sanitize_dsp_state(&mut self) {
        if !self.age.is_finite() {
            self.age = 0.0;
        }
        if !self.head.is_finite() {
            self.head = 0.0;
        }
    }

    fn draw_read(
        &mut self,
        data: &FFGLData,
        tex_in: ValidTexture,
        host_fbo: GLuint,
        host_viewport: [GLint; 4],
    ) {
        self.sanitize_dsp_state();
        let fid = self.frame_tracker.next_frame_id(data);
        let (dry, wet, gamma) = (self.params.dry(), self.params.wet(), self.params.gamma());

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

        let Some(vc) = vc_api() else {
            // Core missing/quarantined/ABI-mismatched -> clean dry passthrough.
            if let Some(shaders) = self.shaders.as_ref() {
                shaders.draw(
                    tex_in.handle,
                    tex_in.uv_scale,
                    0,
                    [0.0; 4],
                    0.0,
                    dry,
                    0.0,
                    gamma,
                );
            }
            return;
        };

        let ch = self.params.channel();
        let depth = (vc.depth)();
        let record_index = (vc.record_index)(ch);
        let tex = (vc.tex)(ch);
        let mode = self.params.loop_mode();

        let max_len = depth.saturating_sub(1).max(1);
        let loop_len = self.loop_frames(data.host_beat.bpm, max_len);

        if mode == LoopMode::Free
            && (self.last_mode != Some(LoopMode::Free) || self.seeded_len != loop_len)
        {
            self.age = anchor_age(loop_len);
        }
        self.seeded_len = loop_len;
        self.last_mode = Some(mode);

        let rate = self.params.rate() as f64;
        let warp = warp_offset(
            data.host_beat.barPhase,
            self.params.warp_rate_beats(),
            BEATS_PER_BAR,
            self.params.warp_depth_frames(),
        ) as f64;

        let sample = match mode {
            LoopMode::Confined => {
                self.head = advance_head(self.head, rate, loop_len);
                (vc.set_loop_slot)(
                    ch,
                    self.owner,
                    confined_slot(self.head, loop_len),
                    loop_len,
                    fid,
                );
                sample_confined(self.head + warp, loop_len, depth)
            }
            LoopMode::Free => {
                if !self.have_prev {
                    self.prev_record_index = record_index;
                    self.have_prev = true;
                }
                let dr = record_index.saturating_sub(self.prev_record_index) as f64;
                self.prev_record_index = record_index;
                self.age = advance_age(self.age, dr, rate, loop_len);
                sample_age(record_index, self.age, warp, loop_len, depth)
            }
        };

        let Some(shaders) = self.shaders.as_ref() else {
            return;
        };

        if tex == 0 || depth == 0 {
            shaders.draw(
                tex_in.handle,
                tex_in.uv_scale,
                0,
                [0.0; 4],
                0.0,
                dry,
                0.0,
                gamma,
            );
        } else {
            let layers = [
                sample.prev as f32,
                sample.layer0 as f32,
                sample.layer1 as f32,
                sample.next as f32,
            ];
            shaders.draw(
                tex_in.handle,
                tex_in.uv_scale,
                tex,
                layers,
                sample.frac,
                dry,
                wet,
                gamma,
            );
        }
    }
}

impl SimpleFFGLInstance for VarispeedRead {
    fn new(_inst_data: &FFGLData) -> Self {
        if let Some(vc) = vc_api() {
            (vc.acquire)(0);
        }

        Self {
            params: ReadParams::new(),
            owner: next_owner(),
            shaders: None,
            shader_failed: false,
            frame_tracker: FrameIdTracker::new(),
            frame_count: 0,
            fps_estimate: 60.0,
            last_frame_time: None,
            latched_loop: 0,
            last_bpm: 0.0,
            last_sync_mode: SyncMode::Subdivision,
            last_subdivision: 0.0,
            last_loop_ms: 0.0,
            last_loop_frames: 0,
            age: 0.0,
            head: 0.0,
            prev_record_index: 0,
            have_prev: false,
            seeded_len: 0,
            last_mode: None,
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
            match ReadShaders::try_new() {
                Ok(s) => {
                    self.shaders = Some(s);
                }
                Err(err) => {
                    tracing::error!(
                        "varispeed-read shader init failed, latching passthrough: {err}"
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

        self.update_fps();
        self.draw_read(data, tex_in, guard.host_draw_fbo(), guard.host_viewport());

        self.frame_count = self.frame_count.wrapping_add(1);
        if self.frame_count.is_multiple_of(300) {
            tracing::info!(
                frame = self.frame_count,
                loop_frames = self.latched_loop,
                rate = format!("{:.2}", self.params.rate()),
                age = format!("{:.1}", self.age),
                dry = format!("{:.2}", self.params.dry()),
                wet = format!("{:.2}", self.params.wet()),
                bpm = format!("{:.1}", data.host_beat.bpm),
                "varispeed-read status"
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
            unique_id: *b"VsRd",
            name: *b"Varispeed Read  ",
            ty: ffgl_core::info::PluginType::Effect,
            about: "Varispeed playback head: variable-rate/freeze loop over a shared tape. Place first: Read->FX->Write".to_string(),
            description: "Varispeed — Read head (pairs with Varispeed Write on the shared tape)".to_string(),
        }
    }
}

impl Drop for VarispeedRead {
    fn drop(&mut self) {
        if let Some(vc) = vc_api() {
            (vc.release)(self.acquired_channel);
        }
    }
}

ffgl_core::plugin_main!(ffgl_core::handler::simplified::SimpleFFGLHandler<VarispeedRead>);

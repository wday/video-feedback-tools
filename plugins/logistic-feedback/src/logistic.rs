use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::{FFGLData, GLInput};

use pluglib::{
    ensure_gl_loaded, extract_valid_input_texture, passthrough_blit, GlStateGuard,
};

use crate::params::{self, LogisticParams, NUM_PARAMS};
use crate::shader::LogisticShader;

pub struct LogisticFeedback {
    params: LogisticParams,
    shader: Option<LogisticShader>,
    shader_failed: bool,
}

impl SimpleFFGLInstance for LogisticFeedback {
    fn new(_inst_data: &FFGLData) -> Self {
        Self {
            params: LogisticParams::new(),
            shader: None,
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

        if self.shader.is_none() && !self.shader_failed {
            match LogisticShader::try_new() {
                Ok(s) => {
                    self.shader = Some(s);
                }
                Err(err) => {
                    tracing::error!(
                        "logistic-feedback shader init failed, latching passthrough: {err}"
                    );
                    self.shader_failed = true;
                }
            }
        }

        let Some(shader) = self.shader.as_ref() else {
            passthrough_blit(
                tex_in.handle,
                tex_in.width,
                tex_in.height,
                guard.host_draw_fbo(),
                guard.host_viewport(),
            );
            return;
        };

        shader.render(
            tex_in.handle,
            self.params.r(),
            self.params.sensitivity(),
            self.params.spatial_mode(),
            self.params.dry_wet(),
            tex_in.texel,
            tex_in.uv_scale,
        );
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
    }

    fn plugin_info() -> ffgl_core::info::PluginInfo {
        ffgl_core::info::PluginInfo {
            unique_id: *b"LgFb",
            name: *b"LogisticFeedback",
            ty: ffgl_core::info::PluginType::Effect,
            about: "Per-pixel logistic map for bifurcation and chaos".to_string(),
            description: "Nonlinear feedback dynamics with spatial modulation".to_string(),
        }
    }
}

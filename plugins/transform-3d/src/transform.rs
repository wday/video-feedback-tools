use ffgl_core::handler::simplified::SimpleFFGLInstance;
use ffgl_core::{FFGLData, GLInput};

use pluglib::{
    ensure_gl_loaded, extract_valid_input_texture, passthrough_blit, GlStateGuard,
};

use crate::params::{self, Transform3DParams, NUM_PARAMS};
use crate::shader::{TransformShader, Uniforms};

pub struct Transform3D {
    params: Transform3DParams,
    shader: Option<TransformShader>,
    shader_failed: bool,
}

impl SimpleFFGLInstance for Transform3D {
    fn new(_inst_data: &FFGLData) -> Self {
        Self {
            params: Transform3DParams::new(),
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
            match TransformShader::try_new() {
                Ok(s) => {
                    self.shader = Some(s);
                }
                Err(err) => {
                    tracing::error!(
                        "transform-3d shader init failed, latching passthrough: {err}"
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
            &Uniforms {
                scale: self.params.scale(),
                perspective: self.params.perspective(),
                rot_x: self.params.rot_x(),
                rot_y: self.params.rot_y(),
                rot_z: self.params.rot_z(),
                anamorph: self.params.anamorph(),
                swirl: self.params.swirl(),
                translate_x: self.params.translate_x(),
                translate_y: self.params.translate_y(),
                edges: self.params.edges(),
                fold: self.params.fold(),
                aspect: tex_in.aspect,
                uv_scale: tex_in.uv_scale,
                texel: tex_in.texel,
            },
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
            unique_id: *b"Tx3D",
            name: *b"Transform 3D    ",
            ty: ffgl_core::info::PluginType::Effect,
            about: "3-axis rotation with Catmull-Rom resampling and mirror folds".to_string(),
            description: "Perspective X/Y/Z rotation, swirl and kaleidoscope edges, \
                          bicubic-sampled for deep feedback loops"
                .to_string(),
        }
    }
}

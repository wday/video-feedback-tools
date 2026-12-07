use gl::types::*;
use pluglib::{QuadGeometry, ShaderProgram};

static VS_SRC: &str = include_str!("shaders/fullscreen.vert.glsl");
static FS_LOGISTIC: &str = include_str!("shaders/logistic.frag.glsl");

pub struct LogisticShader {
    program: ShaderProgram,
    loc_input: GLint,
    loc_r_base: GLint,
    loc_sensitivity: GLint,
    loc_spatial_mode: GLint,
    loc_dry_wet: GLint,
    loc_texel_size: GLint,
    loc_uv_scale: GLint,
    pub quad: QuadGeometry,
}

impl LogisticShader {
    pub fn try_new() -> Result<Self, String> {
        let program = ShaderProgram::try_new_with_vs(VS_SRC, FS_LOGISTIC)?;
        let quad = QuadGeometry::new();
        quad.setup_attrs(program.program);

        let loc_input = program.uniform_loc("u_input");
        let loc_r_base = program.uniform_loc("u_r_base");
        let loc_sensitivity = program.uniform_loc("u_sensitivity");
        let loc_spatial_mode = program.uniform_loc("u_spatial_mode");
        let loc_dry_wet = program.uniform_loc("u_dry_wet");
        let loc_texel_size = program.uniform_loc("u_texel_size");
        let loc_uv_scale = program.uniform_loc("u_uv_scale");

        Ok(Self {
            program,
            loc_input,
            loc_r_base,
            loc_sensitivity,
            loc_spatial_mode,
            loc_dry_wet,
            loc_texel_size,
            loc_uv_scale,
            quad,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        input_tex: GLuint,
        r_base: f32,
        sensitivity: f32,
        spatial_mode: i32,
        dry_wet: f32,
        texel_size: [f32; 2],
        uv_scale: [f32; 2],
    ) {
        self.program.use_program();
        // SAFETY: Activates `TEXTURE0` before binding `input_tex` and sets uniforms on the GL thread.
        unsafe {
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, input_tex);
            gl::Uniform1i(self.loc_input, 0);
            gl::Uniform1f(self.loc_r_base, r_base);
            gl::Uniform1f(self.loc_sensitivity, sensitivity);
            gl::Uniform1i(self.loc_spatial_mode, spatial_mode);
            gl::Uniform1f(self.loc_dry_wet, dry_wet);
            gl::Uniform2f(self.loc_texel_size, texel_size[0], texel_size[1]);
            gl::Uniform2f(self.loc_uv_scale, uv_scale[0], uv_scale[1]);
        }
        self.quad.draw();
        // SAFETY: Unbinds temporary unit-0 texture binding.
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }
        self.program.unuse();
    }
}

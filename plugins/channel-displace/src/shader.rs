use gl::types::*;
use pluglib::{QuadGeometry, ShaderProgram};

static VS_SRC: &str = include_str!("shaders/fullscreen.vert.glsl");
static FS_DISPLACE: &str = include_str!("shaders/displace.frag.glsl");

pub struct DisplaceShader {
    program: ShaderProgram,
    loc_input: GLint,
    loc_amount: GLint,
    loc_pattern: GLint,
    loc_angle: GLint,
    loc_dry_wet: GLint,
    loc_uv_scale: GLint,
    pub quad: QuadGeometry,
}

impl DisplaceShader {
    pub fn try_new() -> Result<Self, String> {
        let program = ShaderProgram::try_new_with_vs(VS_SRC, FS_DISPLACE)?;
        let quad = QuadGeometry::new();
        quad.setup_attrs(program.program);

        let loc_input = program.uniform_loc("u_input");
        let loc_amount = program.uniform_loc("u_amount");
        let loc_pattern = program.uniform_loc("u_pattern");
        let loc_angle = program.uniform_loc("u_angle");
        let loc_dry_wet = program.uniform_loc("u_dry_wet");
        let loc_uv_scale = program.uniform_loc("u_uv_scale");

        Ok(Self {
            program,
            loc_input,
            loc_amount,
            loc_pattern,
            loc_angle,
            loc_dry_wet,
            loc_uv_scale,
            quad,
        })
    }

    pub fn render(
        &self,
        input_tex: GLuint,
        amount: f32,
        pattern: i32,
        angle: f32,
        dry_wet: f32,
        uv_scale: [f32; 2],
    ) {
        self.program.use_program();
        // SAFETY: Binds unit-0 input texture and sets uniforms on the active GL render thread.
        unsafe {
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, input_tex);
            gl::Uniform1i(self.loc_input, 0);
            gl::Uniform1f(self.loc_amount, amount);
            gl::Uniform1i(self.loc_pattern, pattern);
            gl::Uniform1f(self.loc_angle, angle);
            gl::Uniform1f(self.loc_dry_wet, dry_wet);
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

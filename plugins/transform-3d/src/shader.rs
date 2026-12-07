use gl::types::*;
use pluglib::{QuadGeometry, ShaderProgram};

static VS_SRC: &str = include_str!("shaders/fullscreen.vert.glsl");
static FS_TRANSFORM: &str = include_str!("shaders/transform3d.frag.glsl");

pub struct Uniforms {
    pub scale: f32,
    pub perspective: f32,
    pub rot_x: f32,
    pub rot_y: f32,
    pub rot_z: f32,
    pub anamorph: f32,
    pub swirl: f32,
    pub translate_x: f32,
    pub translate_y: f32,
    pub edges: f32,
    pub fold: f32,
    pub aspect: f32,
    pub uv_scale: [f32; 2],
    pub texel: [f32; 2],
}

pub struct TransformShader {
    program: ShaderProgram,
    loc_input: GLint,
    loc_scale: GLint,
    loc_persp: GLint,
    loc_rot_x: GLint,
    loc_rot_y: GLint,
    loc_rot_z: GLint,
    loc_anamorph: GLint,
    loc_swirl: GLint,
    loc_translate_x: GLint,
    loc_translate_y: GLint,
    loc_edges: GLint,
    loc_fold: GLint,
    loc_aspect: GLint,
    loc_uv_scale: GLint,
    loc_texel: GLint,
    pub quad: QuadGeometry,
}

impl TransformShader {
    pub fn try_new() -> Result<Self, String> {
        let program = ShaderProgram::try_new_with_vs(VS_SRC, FS_TRANSFORM)?;
        let quad = QuadGeometry::new();
        quad.setup_attrs(program.program);

        Ok(Self {
            loc_input: program.uniform_loc("u_input"),
            loc_scale: program.uniform_loc("u_scale"),
            loc_persp: program.uniform_loc("u_persp"),
            loc_rot_x: program.uniform_loc("u_rot_x"),
            loc_rot_y: program.uniform_loc("u_rot_y"),
            loc_rot_z: program.uniform_loc("u_rot_z"),
            loc_anamorph: program.uniform_loc("u_anamorph"),
            loc_swirl: program.uniform_loc("u_swirl"),
            loc_translate_x: program.uniform_loc("u_translate_x"),
            loc_translate_y: program.uniform_loc("u_translate_y"),
            loc_edges: program.uniform_loc("u_edges"),
            loc_fold: program.uniform_loc("u_fold"),
            loc_aspect: program.uniform_loc("u_aspect"),
            loc_uv_scale: program.uniform_loc("u_uv_scale"),
            loc_texel: program.uniform_loc("u_texel"),
            program,
            quad,
        })
    }

    pub fn render(&self, input_tex: GLuint, u: &Uniforms) {
        self.program.use_program();
        // SAFETY: Binds unit-0 input texture and sets uniforms on the active GL render thread.
        unsafe {
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, input_tex);
            gl::Uniform1i(self.loc_input, 0);
            gl::Uniform1f(self.loc_scale, u.scale);
            gl::Uniform1f(self.loc_persp, u.perspective);
            gl::Uniform1f(self.loc_rot_x, u.rot_x);
            gl::Uniform1f(self.loc_rot_y, u.rot_y);
            gl::Uniform1f(self.loc_rot_z, u.rot_z);
            gl::Uniform1f(self.loc_anamorph, u.anamorph);
            gl::Uniform1f(self.loc_swirl, u.swirl);
            gl::Uniform1f(self.loc_translate_x, u.translate_x);
            gl::Uniform1f(self.loc_translate_y, u.translate_y);
            gl::Uniform1f(self.loc_edges, u.edges);
            gl::Uniform1f(self.loc_fold, u.fold);
            gl::Uniform1f(self.loc_aspect, u.aspect);
            gl::Uniform2f(self.loc_uv_scale, u.uv_scale[0], u.uv_scale[1]);
            gl::Uniform2f(self.loc_texel, u.texel[0], u.texel[1]);
        }
        self.quad.draw();
        // SAFETY: Unbinds temporary unit-0 texture binding.
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, 0);
        }
        self.program.unuse();
    }
}

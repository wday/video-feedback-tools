use std::sync::LazyLock;

use ffgl_core::parameters::{
    ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 11;
pub const PARAM_SCALE: usize = 0;
pub const PARAM_PERSPECTIVE: usize = 1;
pub const PARAM_ROT_X: usize = 2;
pub const PARAM_ROT_Y: usize = 3;
pub const PARAM_ROT_Z: usize = 4;
pub const PARAM_ANAMORPH: usize = 5;
pub const PARAM_SWIRL: usize = 6;
pub const PARAM_TRANSLATE_X: usize = 7;
pub const PARAM_TRANSLATE_Y: usize = 8;
pub const PARAM_EDGES: usize = 9;
pub const PARAM_FOLD: usize = 10;

pub const EDGE_SOFT_CLIP: f32 = 0.0;
pub const EDGE_MIRROR_PLANE: f32 = 1.0 / 3.0;
pub const EDGE_MIRROR_TILE: f32 = 2.0 / 3.0;
pub const EDGE_MIRROR_BOX: f32 = 1.0;

static PARAM_INFOS: LazyLock<[SimpleParamInfo; NUM_PARAMS]> = LazyLock::new(|| {
    [
        SimpleParamInfo {
            name: c"Scale".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Perspective".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Rotate X".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Rotate Y".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Rotate Z".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Anamorph Rot".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Swirl".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Translate X".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Translate Y".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Edges".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(0.0),
            elements: Some(vec![
                (c"Soft Clip".to_owned(), EDGE_SOFT_CLIP),
                (c"Mirror Plane".to_owned(), EDGE_MIRROR_PLANE),
                (c"Mirror Tile".to_owned(), EDGE_MIRROR_TILE),
                (c"Mirror Box".to_owned(), EDGE_MIRROR_BOX),
            ]),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Fold Tile".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
    ]
});

pub fn param_info(index: usize) -> &'static dyn ParamInfo {
    PARAM_INFOS
        .get(index)
        .map(|p| p as &dyn ParamInfo)
        .unwrap_or(&FALLBACK_PARAM_INFO)
}

pub struct Transform3DParams {
    values: [f32; NUM_PARAMS],
}

impl Default for Transform3DParams {
    fn default() -> Self {
        Self::new()
    }
}

impl Transform3DParams {
    pub fn new() -> Self {
        Self {
            values: [0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.5],
        }
    }

    pub fn get(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, index: usize, value: f32) {
        if !value.is_finite() {
            return;
        }
        if let Some(slot) = self.values.get_mut(index) {
            *slot = value.clamp(0.0, 1.0);
        }
    }

    pub fn scale(&self) -> f32 {
        2.0_f32.powf(self.values[PARAM_SCALE] * 2.0 - 1.0)
    }

    pub fn perspective(&self) -> f32 {
        let v = 1.0 - self.values[PARAM_PERSPECTIVE];
        0.6 + 12.0 * v * v * v
    }

    pub fn rot_x(&self) -> f32 {
        (self.values[PARAM_ROT_X] * 2.0 - 1.0) * std::f32::consts::PI
    }

    pub fn rot_y(&self) -> f32 {
        (self.values[PARAM_ROT_Y] * 2.0 - 1.0) * std::f32::consts::PI
    }

    pub fn rot_z(&self) -> f32 {
        (self.values[PARAM_ROT_Z] * 2.0 - 1.0) * std::f32::consts::PI
    }

    pub fn anamorph(&self) -> f32 {
        (self.values[PARAM_ANAMORPH] * 2.0 - 1.0) * std::f32::consts::PI
    }

    pub fn swirl(&self) -> f32 {
        (self.values[PARAM_SWIRL] * 2.0 - 1.0) * 2.0
    }

    pub fn translate_x(&self) -> f32 {
        self.values[PARAM_TRANSLATE_X] * 2.0 - 1.0
    }

    pub fn translate_y(&self) -> f32 {
        self.values[PARAM_TRANSLATE_Y] * 2.0 - 1.0
    }

    pub fn edges(&self) -> f32 {
        let v = self.values[PARAM_EDGES];
        if v < 1.0 / 6.0 {
            0.0
        } else if v < 0.5 {
            1.0
        } else if v < 5.0 / 6.0 {
            2.0
        } else {
            3.0
        }
    }

    pub fn fold(&self) -> f32 {
        2.0_f32.powf(self.values[PARAM_FOLD] * 4.0 - 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_bounds_and_nan_rejection() {
        let mut p = Transform3DParams::new();
        assert_eq!(p.get(99), 0.0);
        assert_eq!(param_info(99).name(), c"");
        p.set(PARAM_SCALE, f32::NAN);
        assert!((p.scale() - 1.0).abs() < 1e-6);
        p.set(PARAM_SCALE, 2.0);
        assert!((p.scale() - 2.0).abs() < 1e-6);
    }
}

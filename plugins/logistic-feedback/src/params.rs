use std::sync::LazyLock;

use ffgl_core::parameters::{
    ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 4;
pub const PARAM_R: usize = 0;
pub const PARAM_SENSITIVITY: usize = 1;
pub const PARAM_SPATIAL_MODE: usize = 2;
pub const PARAM_DRY_WET: usize = 3;

pub const MODE_OFF: f32 = 0.0;
pub const MODE_RADIAL: f32 = 0.5;
pub const MODE_EDGE: f32 = 1.0;

static PARAM_INFOS: LazyLock<[SimpleParamInfo; NUM_PARAMS]> = LazyLock::new(|| {
    [
        SimpleParamInfo {
            name: c"R".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.75),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Sensitivity".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.0),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Spatial Mode".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(0.0),
            elements: Some(vec![
                (c"Off".to_owned(), MODE_OFF),
                (c"Radial".to_owned(), MODE_RADIAL),
                (c"Edge".to_owned(), MODE_EDGE),
            ]),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Dry/Wet".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(1.0),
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

pub struct LogisticParams {
    values: [f32; NUM_PARAMS],
}

impl Default for LogisticParams {
    fn default() -> Self {
        Self::new()
    }
}

impl LogisticParams {
    pub fn new() -> Self {
        Self {
            values: [0.75, 0.0, 0.0, 1.0],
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

    pub fn r(&self) -> f32 {
        self.values[PARAM_R] * 4.0
    }

    pub fn sensitivity(&self) -> f32 {
        self.values[PARAM_SENSITIVITY]
    }

    pub fn spatial_mode(&self) -> i32 {
        let v = self.values[PARAM_SPATIAL_MODE];
        if v > 0.75 {
            2
        } else if v > 0.25 {
            1
        } else {
            0
        }
    }

    pub fn dry_wet(&self) -> f32 {
        self.values[PARAM_DRY_WET]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_bounds_and_nan_rejection() {
        let mut p = LogisticParams::new();
        assert_eq!(p.get(99), 0.0);
        assert_eq!(param_info(99).name(), c"");
        p.set(PARAM_R, f32::NAN);
        assert_eq!(p.r(), 3.0);
        p.set(PARAM_R, 1.5);
        assert_eq!(p.r(), 4.0);
    }
}

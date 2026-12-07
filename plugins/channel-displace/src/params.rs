use std::sync::LazyLock;

use ffgl_core::parameters::{
    ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 4;
pub const PARAM_AMOUNT: usize = 0;
pub const PARAM_PATTERN: usize = 1;
pub const PARAM_ANGLE: usize = 2;
pub const PARAM_DRY_WET: usize = 3;

static PARAM_INFOS: LazyLock<[SimpleParamInfo; NUM_PARAMS]> = LazyLock::new(|| {
    [
        SimpleParamInfo {
            name: c"Amount".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.0),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Pattern".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(0.0),
            elements: Some(vec![
                (c"Cyclic".to_owned(), 0.0),
                (c"Mutual".to_owned(), 1.0),
            ]),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Angle".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.0),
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

pub struct DisplaceParams {
    values: [f32; NUM_PARAMS],
}

impl Default for DisplaceParams {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplaceParams {
    pub fn new() -> Self {
        Self {
            values: [0.0, 0.0, 0.0, 1.0],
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

    pub fn amount(&self) -> f32 {
        self.values[PARAM_AMOUNT] * 0.1
    }

    pub fn pattern(&self) -> i32 {
        if self.values[PARAM_PATTERN] > 0.5 {
            1
        } else {
            0
        }
    }

    pub fn angle(&self) -> f32 {
        self.values[PARAM_ANGLE] * std::f32::consts::TAU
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
        let mut p = DisplaceParams::new();
        assert_eq!(p.get(99), 0.0);
        assert_eq!(param_info(99).name(), c"");
        p.set(PARAM_AMOUNT, f32::NAN);
        assert_eq!(p.amount(), 0.0);
        p.set(PARAM_AMOUNT, 2.0);
        assert!((p.amount() - 0.1).abs() < 1e-6);
    }
}

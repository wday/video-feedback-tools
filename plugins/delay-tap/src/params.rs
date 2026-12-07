use std::sync::LazyLock;

use ffgl_core::parameters::{
    ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 4;
pub const PARAM_CHANNEL: usize = 0;
pub const PARAM_DRY: usize = 1;
pub const PARAM_WET: usize = 2;
pub const PARAM_BLEND: usize = 3;

pub const LINEAR_GAMMA: f32 = 2.2;

static PARAM_INFOS: LazyLock<[SimpleParamInfo; NUM_PARAMS]> = LazyLock::new(|| {
    [
        SimpleParamInfo {
            name: c"Channel".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(0.0),
            elements: Some(vec![(c"1".to_owned(), 0.0), (c"2".to_owned(), 1.0)]),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Dry".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(1.0),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Wet".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.5),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Blend Space".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(1.0),
            elements: Some(vec![
                (c"Perceptual".to_owned(), 0.0),
                (c"Linear".to_owned(), 1.0),
            ]),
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

pub struct TapParams {
    values: [f32; NUM_PARAMS],
}

impl Default for TapParams {
    fn default() -> Self {
        Self::new()
    }
}

impl TapParams {
    pub fn new() -> Self {
        Self {
            values: [
                0.0, // Channel: 1
                1.0, // Dry: full source
                0.5, // Wet: half feedback
                1.0, // Blend Space: Linear (default)
            ],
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

    pub fn channel(&self) -> usize {
        if self.values[PARAM_CHANNEL] < 0.5 {
            0
        } else {
            1
        }
    }

    pub fn dry(&self) -> f32 {
        self.values[PARAM_DRY]
    }

    pub fn wet(&self) -> f32 {
        self.values[PARAM_WET]
    }

    pub fn gamma(&self) -> f32 {
        if self.values[PARAM_BLEND] < 0.5 {
            1.0
        } else {
            LINEAR_GAMMA
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_bounds_and_nan_rejection() {
        let mut p = TapParams::new();
        assert_eq!(p.get(42), 0.0);
        assert_eq!(param_info(42).name(), c"");
        p.set(PARAM_WET, f32::NAN);
        assert_eq!(p.wet(), 0.5);
        p.set(PARAM_DRY, 2.5);
        assert_eq!(p.dry(), 1.0);
    }
}

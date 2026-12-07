use std::sync::LazyLock;

use ffgl_core::parameters::{
    ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 2;
pub const PARAM_CHANNEL: usize = 0;
pub const PARAM_SEND: usize = 1;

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
            name: c"Send".to_owned(),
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

pub struct WriteParams {
    values: [f32; NUM_PARAMS],
}

impl Default for WriteParams {
    fn default() -> Self {
        Self::new()
    }
}

impl WriteParams {
    pub fn new() -> Self {
        Self {
            values: [
                0.0, // Channel: 1
                1.0, // Send: full record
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

    pub fn channel(&self) -> u32 {
        if self.values[PARAM_CHANNEL] < 0.5 {
            0
        } else {
            1
        }
    }

    pub fn send(&self) -> f32 {
        self.values[PARAM_SEND]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_bounds_and_nan_rejection() {
        let mut p = WriteParams::new();
        assert_eq!(p.get(10), 0.0);
        assert_eq!(param_info(10).name(), c"");
        p.set(PARAM_SEND, f32::NAN);
        assert_eq!(p.send(), 1.0);
        p.set(PARAM_SEND, -5.0);
        assert_eq!(p.send(), 0.0);
    }
}

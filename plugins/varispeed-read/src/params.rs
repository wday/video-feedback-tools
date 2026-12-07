use std::ffi::CString;
use std::sync::LazyLock;

use ffgl_core::parameters::{
    sanitize_cstring, ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 12;
pub const PARAM_CHANNEL: usize = 0;
pub const PARAM_SYNC_MODE: usize = 1;
pub const PARAM_SUBDIVISION: usize = 2;
pub const PARAM_LOOP_MS: usize = 3;
pub const PARAM_LOOP_FRAMES: usize = 4;
pub const PARAM_RATE: usize = 5;
pub const PARAM_DRY: usize = 6;
pub const PARAM_WET: usize = 7;
pub const PARAM_BLEND: usize = 8;
pub const PARAM_WARP_DEPTH: usize = 9;
pub const PARAM_WARP_RATE: usize = 10;
pub const PARAM_LOOP_MODE: usize = 11;

const SUBDIVISIONS: [(&str, f32); 7] = [
    ("1/16", 0.25),
    ("1/8", 0.5),
    ("1/4", 1.0),
    ("1/2", 2.0),
    ("1 bar", 4.0),
    ("2 bars", 8.0),
    ("4 bars", 16.0),
];

const RATES: [(&str, f32); 7] = [
    ("-2x", -2.0),
    ("-1x", -1.0),
    ("-1/2x", -0.5),
    ("Freeze", 0.0),
    ("1/2x", 0.5),
    ("1x", 1.0),
    ("2x", 2.0),
];

const WARP_RATES: [(&str, f32); 5] = [
    ("1 bar", 4.0),
    ("1/2", 2.0),
    ("1/4", 1.0),
    ("1/8", 0.5),
    ("1/16", 0.25),
];

const MAX_LOOP_MS: f32 = 1000.0;
const MAX_LOOP_FRAMES: u32 = 60;
const MAX_WARP_FRAMES: f32 = 30.0;

fn option_elements<const N: usize>(items: &[(&str, f32); N]) -> Vec<(CString, f32)> {
    let denom = (N.saturating_sub(1).max(1)) as f32;
    items
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (sanitize_cstring(name), i as f32 / denom))
        .collect()
}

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
            name: c"Sync Mode".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(0.0),
            elements: Some(vec![
                (c"Subdivision".to_owned(), 0.0),
                (c"Ms".to_owned(), 0.5),
                (c"Frames".to_owned(), 1.0),
            ]),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Subdivision".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(2.0 / 6.0),
            elements: Some(option_elements(&SUBDIVISIONS)),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Loop Ms".to_owned(),
            param_type: ParameterTypes::Integer,
            default: Some(500.0),
            min: Some(1.0),
            max: Some(MAX_LOOP_MS),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Loop Frames".to_owned(),
            param_type: ParameterTypes::Integer,
            default: Some(60.0),
            min: Some(1.0),
            max: Some(MAX_LOOP_FRAMES as f32),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Rate".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(5.0 / 6.0),
            elements: Some(option_elements(&RATES)),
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
        SimpleParamInfo {
            name: c"Warp Depth".to_owned(),
            param_type: ParameterTypes::Standard,
            default: Some(0.0),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Warp Rate".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(2.0 / 4.0),
            elements: Some(option_elements(&WARP_RATES)),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Loop Mode".to_owned(),
            param_type: ParameterTypes::Option,
            default: Some(1.0),
            elements: Some(vec![
                (c"Free".to_owned(), 0.0),
                (c"Confined".to_owned(), 1.0),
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncMode {
    Subdivision,
    Ms,
    Frames,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopMode {
    Free,
    Confined,
}

fn option_index(value: f32, n: usize) -> usize {
    if !value.is_finite() || n <= 1 {
        return 0;
    }
    let clamped = value.clamp(0.0, 1.0);
    ((clamped * (n as f32 - 1.0)).round() as usize).min(n - 1)
}

pub struct ReadParams {
    values: [f32; NUM_PARAMS],
}

impl Default for ReadParams {
    fn default() -> Self {
        Self::new()
    }
}

impl ReadParams {
    pub fn new() -> Self {
        Self {
            values: [
                0.0,       // Channel: 1
                0.0,       // Sync Mode: Subdivision
                2.0 / 6.0, // Subdivision: 1/4
                500.0,     // Loop Ms
                60.0,      // Loop Frames
                5.0 / 6.0, // Rate: 1x
                1.0,       // Dry
                0.5,       // Wet
                1.0,       // Blend Space: Linear
                0.0,       // Warp Depth
                2.0 / 4.0, // Warp Rate: 1/4
                1.0,       // Loop Mode: Confined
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
            *slot = match index {
                PARAM_LOOP_MS => value.clamp(1.0, MAX_LOOP_MS),
                PARAM_LOOP_FRAMES => value.clamp(1.0, MAX_LOOP_FRAMES as f32),
                _ => value.clamp(0.0, 1.0),
            };
        }
    }

    pub fn channel(&self) -> u32 {
        if self.values[PARAM_CHANNEL] < 0.5 {
            0
        } else {
            1
        }
    }

    pub fn sync_mode(&self) -> SyncMode {
        let v = self.values[PARAM_SYNC_MODE];
        if v < 0.33 {
            SyncMode::Subdivision
        } else if v < 0.67 {
            SyncMode::Ms
        } else {
            SyncMode::Frames
        }
    }

    pub fn subdivision_beats(&self) -> f32 {
        SUBDIVISIONS[option_index(self.values[PARAM_SUBDIVISION], SUBDIVISIONS.len())].1
    }

    pub fn loop_ms(&self) -> f32 {
        self.values[PARAM_LOOP_MS]
    }

    pub fn loop_frames_raw(&self) -> u32 {
        (self.values[PARAM_LOOP_FRAMES].round() as u32).clamp(1, MAX_LOOP_FRAMES)
    }

    pub fn rate(&self) -> f32 {
        RATES[option_index(self.values[PARAM_RATE], RATES.len())].1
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
            2.2
        }
    }

    pub fn warp_depth_frames(&self) -> f32 {
        self.values[PARAM_WARP_DEPTH] * MAX_WARP_FRAMES
    }

    pub fn warp_rate_beats(&self) -> f32 {
        WARP_RATES[option_index(self.values[PARAM_WARP_RATE], WARP_RATES.len())].1
    }

    pub fn loop_mode(&self) -> LoopMode {
        if option_index(self.values[PARAM_LOOP_MODE], 2) == 0 {
            LoopMode::Free
        } else {
            LoopMode::Confined
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_bounds_and_nan_rejection() {
        let mut p = ReadParams::new();
        assert_eq!(p.get(100), 0.0);
        assert_eq!(param_info(100).name(), c"");
        p.set(PARAM_RATE, f32::NAN);
        assert_eq!(p.rate(), 1.0);
        p.set(PARAM_LOOP_FRAMES, 5000.0);
        assert_eq!(p.loop_frames_raw(), MAX_LOOP_FRAMES);
    }
}

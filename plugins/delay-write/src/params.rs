use std::sync::LazyLock;

use ffgl_core::parameters::{
     sanitize_cstring, ParamInfo, ParameterTypes, SimpleParamInfo, FALLBACK_PARAM_INFO,
};

pub const NUM_PARAMS: usize = 6;
pub const PARAM_CHANNEL: usize = 0;
pub const PARAM_SYNC_MODE: usize = 1;
pub const PARAM_SUBDIVISION: usize = 2;
pub const PARAM_DELAY_MS: usize = 3;
pub const PARAM_DELAY_FRAMES: usize = 4;
pub const PARAM_SEND: usize = 5;

/// Subdivision options: (label, beats).
const SUBDIVISIONS: [(&str, f32); 7] = [
    ("1/16", 0.25),
    ("1/8", 0.5),
    ("1/4", 1.0),
    ("1/2", 2.0),
    ("1 bar", 4.0),
    ("2 bars", 8.0),
    ("4 bars", 16.0),
];

const MAX_DELAY_MS: f32 = 2000.0;
const MAX_DELAY_FRAMES: u32 = 119;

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
            elements: Some(
                SUBDIVISIONS
                    .iter()
                    .enumerate()
                    .map(|(i, (name, _))| (sanitize_cstring(name), i as f32 / 6.0))
                    .collect(),
            ),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Delay Ms".to_owned(),
            param_type: ParameterTypes::Integer,
            default: Some(500.0),
            min: Some(1.0),
            max: Some(MAX_DELAY_MS),
            ..Default::default()
        },
        SimpleParamInfo {
            name: c"Delay Frames".to_owned(),
            param_type: ParameterTypes::Integer,
            default: Some(30.0),
            min: Some(1.0),
            max: Some(MAX_DELAY_FRAMES as f32),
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncMode {
    Subdivision,
    Ms,
    Frames,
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
                0.0,       // Channel: 1
                0.0,       // Sync Mode: Subdivision
                2.0 / 6.0, // Subdivision: 1/4
                500.0,     // Delay Ms
                30.0,      // Delay Frames
                1.0,       // Send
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
                PARAM_DELAY_MS => value.clamp(1.0, MAX_DELAY_MS),
                PARAM_DELAY_FRAMES => value.clamp(1.0, MAX_DELAY_FRAMES as f32),
                _ => value.clamp(0.0, 1.0),
            };
        }
    }

    pub fn channel(&self) -> usize {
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
        let v = self.values[PARAM_SUBDIVISION].clamp(0.0, 1.0);
        let count = SUBDIVISIONS.len() as f32;
        let index = ((v * count).min(count - 1.0).max(0.0) as usize).min(SUBDIVISIONS.len() - 1);
        SUBDIVISIONS[index].1
    }

    pub fn delay_ms(&self) -> f32 {
        self.values[PARAM_DELAY_MS]
    }

    pub fn delay_frames_raw(&self) -> u32 {
        (self.values[PARAM_DELAY_FRAMES].round() as u32).clamp(1, MAX_DELAY_FRAMES)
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
        assert_eq!(p.get(99), 0.0);
        assert_eq!(param_info(99).name(), c"");

        p.set(PARAM_SEND, f32::NAN);
        p.set(PARAM_DELAY_MS, f32::INFINITY);
        assert_eq!(p.send(), 1.0);
        assert_eq!(p.delay_ms(), 500.0);

        p.set(99, 0.5);
        p.set(PARAM_DELAY_FRAMES, 9999.0);
        assert_eq!(p.delay_frames_raw(), MAX_DELAY_FRAMES);
    }
}

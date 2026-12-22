use serde::{Deserialize, Serialize};

pub const EQ_FREQUENCIES_HZ: [f32; 8] = [
    60.0, 150.0, 400.0, 1000.0, 2400.0, 6000.0, 12000.0, 16000.0,
];
pub const EQ_BAND_LABELS: [&str; 8] = ["60", "150", "400", "1K", "2.4K", "6K", "12K", "16K"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EqualizerPreset {
    #[default]
    #[serde(rename = "Выкл (Flat)")]
    Flat,
    #[serde(rename = "Slowed + Reverb")]
    SlowedReverb,
    #[serde(rename = "Nightcore")]
    Nightcore,
    #[serde(rename = "Bass Boost")]
    BassBoost,
    #[serde(rename = "Вокал")]
    Vocal,
    #[serde(rename = "Электроника")]
    Electronic,
    #[serde(rename = "Рок")]
    Rock,
    #[serde(rename = "Мягкий вечер")]
    SoftEvening,
    #[serde(rename = "Свой")]
    Custom,
}

impl EqualizerPreset {
    pub const ALL: [EqualizerPreset; 9] = [
        Self::Flat,
        Self::SlowedReverb,
        Self::Nightcore,
        Self::BassBoost,
        Self::Vocal,
        Self::Electronic,
        Self::Rock,
        Self::SoftEvening,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Выкл (Flat)",
            Self::SlowedReverb => "Slowed + Reverb",
            Self::Nightcore => "Nightcore",
            Self::BassBoost => "Bass Boost",
            Self::Vocal => "Вокал",
            Self::Electronic => "Электроника",
            Self::Rock => "Рок",
            Self::SoftEvening => "Мягкий вечер",
            Self::Custom => "Свой",
        }
    }

    pub fn config(self) -> EqualizerConfig {
        let (band_gains, speed_rate, pitch_cents, reverb_mix) = match self {
            Self::Flat => ([0.0; 8], 1.0, 0.0, 0.0),
            Self::SlowedReverb => (
                [3.5, 2.5, 0.5, 0.0, -0.5, -1.0, -1.5, -2.0],
                0.84,
                -200.0,
                32.0,
            ),
            Self::Nightcore => (
                [1.5, 0.5, 0.0, 0.5, 1.5, 2.5, 2.0, 1.5],
                1.22,
                250.0,
                0.0,
            ),
            Self::BassBoost => ([8.0, 6.0, 2.5, 0.0, 0.0, 0.5, 1.0, 1.0], 1.0, 0.0, 0.0),
            Self::Vocal => ([-2.5, -1.5, 1.5, 4.5, 5.5, 3.0, 1.0, 0.0], 1.0, 0.0, 0.0),
            Self::Electronic => ([5.5, 4.0, 0.0, -1.0, 1.5, 4.0, 5.0, 4.5], 1.0, 0.0, 0.0),
            Self::Rock => ([4.5, 3.0, -1.0, -0.5, 2.5, 4.5, 5.5, 4.5], 1.0, 0.0, 0.0),
            Self::SoftEvening => (
                [2.5, 2.0, 1.0, 0.0, -1.5, -2.5, -3.5, -4.5],
                1.0,
                0.0,
                12.0,
            ),
            Self::Custom => ([0.0; 8], 1.0, 0.0, 0.0),
        };
        EqualizerConfig {
            preset: self,
            band_gains,
            speed_rate,
            pitch_cents,
            reverb_mix,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqualizerConfig {
    pub preset: EqualizerPreset,
    pub band_gains: [f32; 8],
    pub speed_rate: f32,
    pub pitch_cents: f32,
    pub reverb_mix: f32,
}

impl Default for EqualizerConfig {
    fn default() -> Self {
        EqualizerPreset::Flat.config()
    }
}

impl EqualizerConfig {
    pub fn clamp(&mut self) {
        for g in &mut self.band_gains {
            *g = g.clamp(-12.0, 12.0);
        }
        self.speed_rate = self.speed_rate.clamp(0.60, 1.50);
        self.pitch_cents = self.pitch_cents.clamp(-600.0, 600.0);
        self.reverb_mix = self.reverb_mix.clamp(0.0, 60.0);
    }

    pub fn is_effect_active(&self) -> bool {
        self.preset != EqualizerPreset::Flat
            || (self.speed_rate - 1.0).abs() > 0.01
            || self.pitch_cents.abs() > 5.0
            || self.reverb_mix > 0.5
            || self.band_gains.iter().any(|g| g.abs() > 0.1)
    }

    pub fn apply_preset(&mut self, preset: EqualizerPreset) {
        *self = preset.config();
    }
}

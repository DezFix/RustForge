//! Атмосфера сцены и разрешённые каждому игроку звуковые дорожки.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Weather {
    #[default]
    Clear,
    Rain,
    Snow,
    Fog,
    Leaves,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Atmosphere {
    pub weather: Weather,
    pub intensity: u8,
    pub tint: String,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self {
            weather: Weather::Clear,
            intensity: 50,
            tint: "#ffffff".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioTrack {
    pub id: String,
    pub name: String,
    pub asset: String,
    pub volume: u8,
    pub looping: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SoundSource {
    pub track: AudioTrack,
    pub x: f32,
    pub y: f32,
    pub radius: u16,
    pub enabled: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Playback {
    pub track: String,
    #[ts(type = "number")]
    pub started_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PlaybackStatus {
    Muted,
    Loading,
    Playing,
    Failed,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct SceneAudio {
    pub playlist: Vec<AudioTrack>,
    pub playback: Option<Playback>,
    pub sources: Vec<SoundSource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudibleTrack {
    pub id: String,
    pub asset: String,
    /// Итоговая громкость и стереобаланс с учётом расстояния и стен.
    pub gain: u8,
    pub pan: i8,
    pub looping: bool,
    /// Плейлист синхронизирован, петли на карте начинают играть при приближении.
    #[ts(type = "number | null")]
    pub started_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AudioAction {
    SaveTrack {
        track: AudioTrack,
    },
    SaveSource {
        source: SoundSource,
    },
    Remove {
        id: String,
    },
    Play {
        id: String,
    },
    Stop,
    Advance {
        #[ts(type = "number")]
        started_at: u64,
    },
}

//! Микс считается на сервере. Игроку уходят только слышимые сейчас записи.

use std::collections::HashMap;

use rustforge_core::vision::{blocked, dist};
use rustforge_protocol::ServerMsg;
use rustforge_protocol::atmosphere::{Atmosphere, AudibleTrack, AudioAction, AudioTrack, Playback};

use super::vision::{View, cell_center, segs};
use super::{Inner, Outbound, Table, Visibility, now_ms};

const MAX_TRACKS: usize = 24;
pub(super) type ShownSound = HashMap<String, (String, Vec<AudibleTrack>)>;
type R = Result<(), String>;

impl Table {
    pub(super) fn set_atmosphere(&self, id: &str, mut atmosphere: Atmosphere, darkness: f32) -> R {
        let valid = atmosphere
            .tint
            .strip_prefix('#')
            .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        if !valid || !darkness.is_finite() {
            return Err("Проверьте цвет и тьму сцены.".into());
        }
        atmosphere.intensity = atmosphere.intensity.min(100);
        self.edit_scene(id, |scene| {
            scene.atmosphere = atmosphere;
            scene.lighting.darkness = darkness.clamp(0.0, 1.0);
            Ok(())
        })
    }

    pub(super) fn audio_act(&self, id: &str, action: AudioAction) -> R {
        let mut inner = self.lock();
        let mut scene = inner.scene(id).ok_or("Такой сцены нет.")?.scene.clone();
        let mut audio = scene.audio.take().unwrap_or_default();
        match action {
            AudioAction::SaveTrack { mut track } => {
                inner.check_track(&mut track, true)?;
                if audio.sources.iter().any(|s| s.track.id == track.id) {
                    return Err("Этот id уже занят источником.".into());
                }
                if let Some(old) = audio.playlist.iter_mut().find(|old| old.id == track.id) {
                    if old.asset != track.asset
                        && audio.playback.as_mut().is_some_and(|p| p.track == track.id)
                    {
                        audio.playback = Some(playback(&track.id));
                    }
                    *old = track;
                } else {
                    check_count(audio.playlist.len())?;
                    audio.playlist.push(track);
                }
            }
            AudioAction::SaveSource { mut source } => {
                inner.check_track(&mut source.track, false)?;
                if ![source.x, source.y]
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= 100_000.0)
                    || !(1..=1000).contains(&source.radius)
                    || audio
                        .playlist
                        .iter()
                        .any(|track| track.id == source.track.id)
                {
                    return Err("Проверьте место и радиус источника звука.".into());
                }
                if let Some(old) = audio
                    .sources
                    .iter_mut()
                    .find(|old| old.track.id == source.track.id)
                {
                    *old = source;
                } else {
                    check_count(audio.sources.len())?;
                    audio.sources.push(source);
                }
            }
            AudioAction::Remove { id } => {
                audio.playlist.retain(|track| track.id != id);
                audio.sources.retain(|source| source.track.id != id);
                if audio.playback.as_ref().is_some_and(|p| p.track == id) {
                    audio.playback = None;
                }
            }
            AudioAction::Play { id } => {
                if !audio.playlist.iter().any(|track| track.id == id) {
                    return Err("Дорожки нет в плейлисте.".into());
                }
                audio.playback = Some(playback(&id));
            }
            AudioAction::Stop => audio.playback = None,
            AudioAction::Advance { started_at } => {
                let Some(playing) = audio
                    .playback
                    .as_ref()
                    .filter(|p| p.started_at == started_at)
                else {
                    return Ok(());
                };
                audio.playback = audio
                    .playlist
                    .iter()
                    .position(|track| track.id == playing.track)
                    .and_then(|i| audio.playlist.get(i + 1))
                    .map(|next| playback(&next.id));
            }
        }
        scene.audio = Some(audio);
        inner.store.save_scene(&scene).map_err(|e| e.to_string())?;
        inner.scene_mut(id).expect("scene checked under lock").scene = scene.clone();
        self.send(Outbound::to(Visibility::Master, ServerMsg::Scene { scene }));
        Ok(())
    }

    pub fn sound_asset_for(&self, session: &str, name: &str) -> Option<std::path::PathBuf> {
        let viewer = self.player_by_token(session)?;
        let inner = self.lock();
        inner
            .sound_mix(&viewer)
            .iter()
            .any(|track| track.asset == name)
            .then_some(())
            .or_else(|| inner.cue_for(&viewer, name).then_some(()))
            .and_then(|()| inner.store.asset_path(name))
    }
}

/// Встроенный эмбиент: файл `ambient/<id>.ogg` из веб-интерфейса.
const AMBIENT_PREFIX: &str = "ambient:";

pub(super) fn is_ambient(asset: &str) -> bool {
    asset
        .strip_prefix(AMBIENT_PREFIX)
        .is_some_and(|id| !id.is_empty() && id.len() <= 40 && rustforge_core::is_simple_id(id))
}

impl Inner {
    fn check_track(&self, track: &mut AudioTrack, playlist: bool) -> R {
        track.name = track.name.trim().chars().take(80).collect();
        if !rustforge_core::is_simple_id(&track.id) || track.name.is_empty() {
            return Err("Проверьте название и идентификатор дорожки.".into());
        }
        if playlist && track.asset.starts_with("https://") {
            if track.asset.len() > 4096
                || !url::Url::parse(&track.asset).is_ok_and(|u| {
                    u.has_host() && u.username().is_empty() && u.password().is_none()
                })
            {
                return Err("Введите прямую HTTPS-ссылку на аудио без логина и пароля.".into());
            }
        } else if track.asset.starts_with(AMBIENT_PREFIX) {
            if !is_ambient(&track.asset) {
                return Err("Неизвестный встроенный фон.".into());
            }
        } else if !rustforge_storage::is_sound_asset(&track.asset)
            || self.store.asset_path(&track.asset).is_none()
        {
            return Err(
                "Загрузите WAV, MP3 или Ogg либо укажите HTTPS-ссылку для плейлиста.".into(),
            );
        }
        track.volume = track.volume.min(100);
        Ok(())
    }

    pub(super) fn sound_mix(&self, viewer: &str) -> Vec<AudibleTrack> {
        let sd = self.scene_for(viewer);
        let Some(audio) = &sd.scene.audio else {
            return Vec::new();
        };
        let mut tracks = Vec::new();
        if let Some(p) = &audio.playback
            && let Some(track) = audio.playlist.iter().find(|t| t.id == p.track)
            && track.volume > 0
        {
            tracks.push(audible(track, track.volume, 0, Some(p.started_at)));
        }
        if audio.sources.is_empty() {
            return tracks;
        }
        let g = &sd.scene.grid;
        let listeners: Vec<_> = sd
            .tokens
            .iter()
            .filter(|token| !token.hidden && token.owner.as_deref() == Some(viewer))
            .map(|t| cell_center(g, t.col, t.row, t.size))
            .collect();
        if listeners.is_empty() {
            return tracks;
        }
        let view = View::new(sd, self);
        let walls = segs(&sd.walls, |blocks| blocks.sound);
        for source in audio.sources.iter().filter(|s| s.enabled && !s.hidden) {
            let point = (source.x, source.y);
            if !view.fog_allows(point) {
                continue;
            }
            let radius = f32::from(source.radius.max(1)) * g.size as f32 / g.feet.max(1) as f32;
            let strongest = listeners
                .iter()
                .map(|&listener| {
                    let fade = (1.0 - dist(listener, point) / radius).clamp(0.0, 1.0);
                    let transmission = if blocked(listener, point, &walls) {
                        0.2
                    } else {
                        1.0
                    };
                    let gain =
                        (f32::from(source.track.volume) * fade * fade * transmission).round() as u8;
                    let pan =
                        (((point.0 - listener.0) / radius).clamp(-1.0, 1.0) * 100.0).round() as i8;
                    (gain, pan)
                })
                .max_by_key(|(gain, _)| *gain);
            if let Some((gain, pan)) = strongest.filter(|(gain, _)| *gain > 0) {
                tracks.push(audible(&source.track, gain, pan, None));
            }
        }
        // Звук на карте рядом с героем заглушает общий звук сцены: дорожка
        // остаётся с громкостью 0, чтобы после ухода продолжиться с того же места.
        if tracks.iter().any(|t| t.started_at.is_none())
            && let Some(scene_track) = tracks.iter_mut().find(|t| t.started_at.is_some())
        {
            scene_track.gain = 0;
        }
        tracks
    }

    pub(super) fn sync_sound(&mut self, out: &mut Vec<Outbound>) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|p| p.conn.is_some())
            .map(|p| p.stored.id.clone())
            .collect();
        self.shown_sound.retain(|id, _| ids.contains(id));
        for id in ids {
            let scene_id = self.scene_id_for(&id).to_owned();
            let tracks = self.sound_mix(&id);
            if self
                .shown_sound
                .get(&id)
                .map_or(!tracks.is_empty(), |(scene, old)| {
                    scene != &scene_id || old != &tracks
                })
            {
                self.shown_sound
                    .insert(id.clone(), (scene_id.clone(), tracks.clone()));
                out.push(Outbound::to(
                    Visibility::Only(vec![id]),
                    ServerMsg::SoundMix {
                        scene_id: scene_id.clone(),
                        tracks,
                    },
                ));
            }
        }
    }
}

fn playback(id: &str) -> Playback {
    Playback {
        track: id.into(),
        started_at: now_ms().max(0) as u64,
    }
}

fn audible(track: &AudioTrack, gain: u8, pan: i8, started_at: Option<u64>) -> AudibleTrack {
    AudibleTrack {
        id: track.id.clone(),
        asset: track.asset.clone(),
        gain,
        pan,
        looping: track.looping,
        started_at,
    }
}

fn check_count(count: usize) -> R {
    if count >= MAX_TRACKS {
        return Err("В списке может быть до 24 звуков.".into());
    }
    Ok(())
}

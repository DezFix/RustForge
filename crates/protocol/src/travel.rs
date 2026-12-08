use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::progress::{RestKind, RestTarget};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MapKind {
    #[default]
    Tactical,
    World,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Calendar {
    /// Дата первого дня и минуты кампании с его полуночи.
    pub date: String,
    pub minute: u32,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            date: "1492-01-01".into(),
            minute: 480,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TravelDetour {
    pub world: String,
    pub tactical: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TravelPoint {
    pub id: String,
    pub name: String,
    /// Положение в долях ширины и высоты карты.
    pub x: f32,
    pub y: f32,
    pub region: Option<String>,
    pub tactical: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TravelRoute {
    pub id: String,
    pub from: String,
    pub to: String,
    pub minutes: u16,
    pub region: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EncounterOption {
    pub name: String,
    pub tactical: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TravelRegion {
    pub id: String,
    pub name: String,
    /// 0 отключает проверки. Частота отдельно в пути и на привале.
    pub travel_every: u16,
    pub rest_every: u16,
    pub chance: u8,
    pub encounters: Vec<EncounterOption>,
    /// Таблица случайных результатов мира: если задана, встреча — её бросок.
    #[serde(default)]
    pub table: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorldMapConfig {
    pub points: Vec<TravelPoint>,
    pub routes: Vec<TravelRoute>,
    pub regions: Vec<TravelRegion>,
    /// Список героев группы, которым мастер проводит отдых.
    pub party: Vec<String>,
    pub start: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum TravelJob {
    Route {
        destination: String,
        route: String,
    },
    Rest {
        rest: RestKind,
        heroes: Vec<RestTarget>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TravelPending {
    pub job: TravelJob,
    pub remaining: u32,
    pub region: Option<String>,
    pub started: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TravelEncounter {
    pub region: String,
    pub roll: u8,
    pub entry_roll: u16,
    pub entry: EncounterOption,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct WorldMap {
    pub config: WorldMapConfig,
    pub location: Option<String>,
    pub pending: Option<TravelPending>,
    pub encounter: Option<TravelEncounter>,
    pub checks: BTreeMap<String, u16>,
}

impl WorldMap {
    pub fn remove_tactical_link(&mut self, scene_id: &str) {
        let points = self
            .config
            .points
            .iter_mut()
            .map(|point| &mut point.tactical);
        let encounters = self
            .config
            .regions
            .iter_mut()
            .flat_map(|region| &mut region.encounters)
            .chain(
                self.encounter
                    .iter_mut()
                    .map(|encounter| &mut encounter.entry),
            )
            .map(|entry| &mut entry.tactical);
        for link in points.chain(encounters) {
            if link.as_deref() == Some(scene_id) {
                *link = None;
            }
        }
    }

    pub fn public(&self) -> Self {
        let mut map = self.clone();
        map.config.party.clear();
        map.config.regions.clear();
        map.checks.clear();
        map.encounter = None;
        for point in &mut map.config.points {
            point.region = None;
            point.tactical = None;
        }
        for route in &mut map.config.routes {
            route.region = None;
        }
        if let Some(pending) = &mut map.pending {
            pending.region = None;
            if let TravelJob::Rest { heroes, .. } = &mut pending.job {
                heroes.clear();
            }
        }
        map
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum TravelAction {
    SetMapKind {
        scene: String,
        map_kind: MapKind,
    },
    SaveMap {
        scene: String,
        config: WorldMapConfig,
    },
    SetCalendar {
        scene: String,
        calendar: Calendar,
    },
    Move {
        scene: String,
        route: String,
        origin: String,
    },
    Rest {
        scene: String,
        rest: RestKind,
        heroes: Vec<RestTarget>,
    },
    Resume {
        scene: String,
    },
    Cancel {
        scene: String,
    },
    ResolveEncounter {
        scene: String,
        open: bool,
    },
    OpenLocation {
        scene: String,
    },
    Return {
        scene: String,
    },
}

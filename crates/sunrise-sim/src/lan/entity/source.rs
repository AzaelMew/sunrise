use super::{EntityState, RidingLookup};
use crate::lan::player_record::PlayerBody;
use crate::lan::track::{DataEntry, General, PairingInputs, TrackKey};
use crate::store::entity_store::SyncBits;
use mod_api::EntityTypeKey;
use smallvec::SmallVec;

pub type RowKey = TrackKey<PlayerBody>;

#[derive(Clone, Copy, Debug)]
pub struct TrackFacts {
    pub id: i32,
    pub kind: EntityTypeKey,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub data: i32,
    pub on_ground: bool,
    pub vertical_collision: bool,
    pub horizontal_collision: bool,
    pub precise: bool,
    pub sync_when_precise: bool,
    pub stepped: bool,
    pub improved_cart: bool,
    pub fall_flying: bool,
    pub acceleration: Option<f64>,
    pub leash: Option<i32>,
    pub sync: SyncBits,
    pub in_ticking_range: bool,
    pub spectator: bool,
    pub watching: bool,
    pub hidden: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackIdentity<'a> {
    pub uuid: u128,
    pub custom_kind: Option<&'a str>,
    pub general: Option<General>,
}

pub trait TrackSource {
    fn identity(&self, k: RowKey) -> TrackIdentity<'_>;
    fn facts(&self, k: RowKey) -> TrackFacts;
    fn non_default(&self, k: RowKey, out: &mut Vec<DataEntry>);
    fn pairing_live(&self, k: RowKey, out: &mut PairingInputs);
}

pub(in crate::lan) struct StateSource<'a> {
    pub state: &'a EntityState,
    pub riding: &'a dyn RidingLookup,
}

impl TrackSource for StateSource<'_> {
    fn identity(&self, k: RowKey) -> TrackIdentity<'_> {
        debug_assert_eq!(k.id(), self.state.id as u32);
        TrackIdentity {
            uuid: self.state.uuid,
            custom_kind: self.state.custom_kind.as_deref(),
            general: self.state.general,
        }
    }

    fn facts(&self, k: RowKey) -> TrackFacts {
        debug_assert_eq!(k.id(), self.state.id as u32);
        let s = self.state;
        TrackFacts {
            id: s.id,
            kind: s.kind,
            position: s.position,
            velocity: s.velocity,
            yaw: s.yaw,
            pitch: s.pitch,
            head_yaw: s.head_yaw,
            data: s.data,
            on_ground: s.on_ground,
            vertical_collision: s.vertical_collision,
            horizontal_collision: s.horizontal_collision,
            precise: s.precise,
            sync_when_precise: s.sync_when_precise,
            stepped: s.stepped,
            improved_cart: s.minecart_steps.is_some(),
            fall_flying: s.fall_flying,
            acceleration: s.acceleration,
            leash: s.leash,
            sync: s.sync,
            in_ticking_range: !s.idle,
            spectator: s.spectator,
            watching: s.watching,
            hidden: s.hidden,
        }
    }

    fn non_default(&self, k: RowKey, out: &mut Vec<DataEntry>) {
        debug_assert_eq!(k.id(), self.state.id as u32);
        out.clear();
        if let Some(snapshot) = &self.state.pairing_meta {
            out.extend_from_slice(snapshot.as_slice());
        }
    }

    fn pairing_live(&self, k: RowKey, out: &mut PairingInputs) {
        debug_assert_eq!(k.id(), self.state.id as u32);
        let s = self.state;
        out.add.data = if s.general.is_some() { 0 } else { s.data };
        out.attributes.clear();
        out.attributes.extend(s.attributes.iter().cloned());
        out.equipment.clear();
        if !s.equipment.is_empty() {
            out.equipment.extend(s.equipment.iter().cloned());
            out.equipment.sort_by_key(|&(slot, _)| slot);
        }
        self.riding.passengers(s.id, &mut out.passengers);
        out.vehicle = self.riding.vehicle_of(s.id).map(|v| {
            let mut seats = SmallVec::new();
            self.riding.passengers(v, &mut seats);
            (v, seats)
        });
        out.leash_holder = s.leash;
    }
}

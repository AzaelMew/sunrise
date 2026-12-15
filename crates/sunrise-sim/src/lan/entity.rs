//! Entity tracking (ChunkMap.TrackedEntity / ServerEntity) for a level's clients.
pub mod source;
pub(in crate::lan) use source::StateSource;
pub use source::{RowKey, TrackFacts, TrackIdentity, TrackSource};

use super::track::{
    self, Audience, ConnIncarnation, DataEntry, Delivery, General, GeneralSpawn, LevelAtRest,
    PairingInputs, PairingSnapshot, SentState, TrackClock, TrackKey, TrackOrder, TrackOutput,
    TrackTag, TrackedRow, TrackingView, ViewerCaps, encode_output_for_caps,
};
use crate::lan::player_record::PlayerBody;
use crate::store::{
    base::EntityBase,
    entity_store::{EntityStore, StoreTrackRead, SyncBits},
    key::EntityKey,
    occupant::ServerOccupant,
    riding::RidingGraph,
    section_index::section_for_position,
};
use mod_api::{__private::entity_types, EntityId, EntityTypeKey};
use smallvec::SmallVec;
use std::sync::Arc;
use sunrise_mod_runtime::attachments::{AttachmentSyncInput, Holder as AttachmentHolder};
use sunrise_protocol::{
    buf::pack_degrees,
    general_entity,
    item::Stack,
    packets::configuration::CustomPayload,
    packets::play::{
        self, AddEntity, AttributeSnapshot, EntityPositionSync, MoveEntity, MoveEntityPos,
        MoveEntityPosRot, MoveEntityRot, PositionPath, RotateHead, SetEntityData, SetEntityLink,
        SetEntityMotion, SetEquipment, SetPassengers, UpdateAttributes, VecDelta,
    },
};

/// What the game says about one entity this tick.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityState {
    pub id: i32,
    pub key: Option<EntityKey>,
    pub uuid: u128,
    pub kind: EntityTypeKey,
    /// The mod-declared type id of a custom or general entity; None for a vanilla kind.
    pub custom_kind: Option<String>,
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
    pub velocity: [f64; 3],
    /// NewMinecartBehavior steps drained since its last export; None selects the ordinary move packets.
    pub minecart_steps: Option<Vec<play::MinecartStep>>,
    /// ClientboundAddEntityPacket.data (item frame direction, block state ...).
    pub data: i32,
    /// The dirty synched data entries packed this tick (`SynchedEntityData.packDirty`).
    pub dirty_meta: Vec<DataEntry>,
    /// The non-default synched data now, which the row's pairing snapshot takes after a dirty pack.
    pub pairing_meta: Option<PairingSnapshot>,
    /// The attribute instances that changed since they were last sent (`AttributeMap.getAttributesToSync`).
    pub dirty_attributes: Vec<AttributeSnapshot>,
    /// EquipmentSlot ordinals (0 main hand ... 7 saddle) and their stacks.
    pub equipment: Vec<(u8, Option<Stack>)>,
    /// A living entity's client-syncable attribute instances, by registry id.
    pub attributes: Vec<AttributeSnapshot>,
    /// The game broadcasts equipment changes from the entity tick (`Hub::broadcast_equipment`): the tracker never diffs `equipment`.
    pub equipment_managed: bool,
    /// The game reports every attribute change in `dirty_attributes`: the tracker never diffs `attributes`.
    pub attributes_managed: bool,
    /// `Entity.getRequiresPrecisePosition`: moves are sent as full position syncs.
    pub precise: bool,
    /// `HappyGhast.setServerStillTimeout`: `precise` turning on sends a position sync at once.
    pub sync_when_precise: bool,
    /// `AbstractHurtingProjectile.accelerationPower`, sent with each velocity update; None for any other entity.
    pub acceleration: Option<f64>,
    /// `Entity.verticalCollision` of the last move.
    pub vertical_collision: bool,
    /// `Entity.horizontalCollision` of the last move.
    pub horizontal_collision: bool,
    pub sync: SyncBits,
    pub fall_flying: bool,
    /// A `SteppedInterpolationTracker` entity (`LivingEntity`) sends stepped paths.
    pub stepped: bool,
    /// Outside `DistanceManager.inEntityTickingRange`: its changes are sent only if it changed section or needs sync.
    pub idle: bool,
    /// Where it is and none of its data: an idle entity no client can pair with this tick, never paired.
    pub bare: bool,
    /// `Leashable.getLeashHolder`: the entity holding its lead.
    pub leash: Option<i32>,
    /// `ServerPlayer.isSpectator`: only the clients of other spectators track it.
    pub spectator: bool,
    /// `ServerPlayer.getCamera() != this`: a spectator watching through another entity is shown to nobody.
    pub watching: bool,
    /// A player a native mod hid: only clients whose player has at least this permission level track it.
    pub hidden: Option<u8>,
    /// A native mod's live general row, introduced on `sunrise:general_entity` with its type's settings.
    pub general: Option<General>,
}

impl Default for EntityState {
    fn default() -> Self {
        Self {
            id: 0,
            key: None,
            uuid: 0,
            kind: entity_types::MARKER,
            custom_kind: None,
            position: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            head_yaw: 0.0,
            on_ground: false,
            velocity: [0.0; 3],
            minecart_steps: None,
            data: 0,
            dirty_meta: Vec::new(),
            pairing_meta: None,
            dirty_attributes: Vec::new(),
            equipment: Vec::new(),
            attributes: Vec::new(),
            equipment_managed: false,
            attributes_managed: false,
            precise: false,
            sync_when_precise: false,
            acceleration: None,
            vertical_collision: false,
            horizontal_collision: false,
            sync: SyncBits::EMPTY,
            fall_flying: false,
            stepped: false,
            idle: false,
            bare: false,
            leash: None,
            spectator: false,
            watching: false,
            hidden: None,
            general: None,
        }
    }
}

impl EntityState {
    /// The entity `id` of type `kind` as a fresh state has it, keeping the vectors' allocations.
    pub fn reset(&mut self, id: i32, uuid: u128, kind: EntityTypeKey) {
        self.id = id;
        self.key = None;
        self.uuid = uuid;
        self.kind = kind;
        self.custom_kind = None;
        self.position = [0.0; 3];
        (self.yaw, self.pitch, self.head_yaw) = (0.0, 0.0, 0.0);
        self.on_ground = false;
        self.velocity = [0.0; 3];
        self.minecart_steps = None;
        self.data = 0;
        self.dirty_meta.clear();
        self.pairing_meta = None;
        self.dirty_attributes.clear();
        self.equipment.clear();
        self.attributes.clear();
        self.equipment_managed = false;
        self.attributes_managed = false;
        self.precise = false;
        self.sync_when_precise = false;
        self.acceleration = None;
        self.vertical_collision = false;
        self.horizontal_collision = false;
        self.sync = SyncBits::EMPTY;
        self.fall_flying = false;
        self.stepped = false;
        self.idle = false;
        self.bare = false;
        self.leash = None;
        self.spectator = false;
        self.watching = false;
        self.hidden = None;
        self.general = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowAck {
    pub id: u32,
    pub key: Option<EntityKey>,
    pub player_body: Option<PlayerBody>,
    pub sync: SyncBits,
    pub drained_data: bool,
    pub drained_attributes: bool,
    pub drained_cart_steps: bool,
}

/// The states a level describes its entities with, kept from tick to tick:
/// each tick's are written over the last tick's in place, so the strings and
/// vectors in them are reused instead of being made and freed again for every
/// entity on every tick.
#[derive(Default)]
pub struct States {
    list: Vec<EntityState>,
    len: usize,
}

impl States {
    /// Start a new tick's states.
    pub fn clear(&mut self) {
        self.len = 0;
    }
    /// The next entity's state, reset (`EntityState::reset`).
    pub fn add(&mut self, id: i32, uuid: u128, kind: EntityTypeKey) -> &mut EntityState {
        if self.len == self.list.len() {
            self.list.push(EntityState::default());
        }
        let e = &mut self.list[self.len];
        self.len += 1;
        e.reset(id, uuid, kind);
        e
    }
    /// The next entity's state for a mod-declared type `custom_kind` built on `kind`.
    pub fn add_custom(
        &mut self,
        id: i32,
        uuid: u128,
        kind: EntityTypeKey,
        custom_kind: &str,
    ) -> &mut EntityState {
        let e = self.add(id, uuid, kind);
        e.custom_kind = Some(custom_kind.to_owned());
        e
    }
    pub fn push(&mut self, e: EntityState) {
        match self.list.get_mut(self.len) {
            Some(slot) => *slot = e,
            None => self.list.push(e),
        }
        self.len += 1;
    }
    pub fn as_slice(&self) -> &[EntityState] {
        &self.list[..self.len]
    }
    pub fn as_mut_slice(&mut self) -> &mut [EntityState] {
        &mut self.list[..self.len]
    }
    /// Keep only the states `keep` accepts, preserving their order and the
    /// pooled backing allocations.
    pub fn retain(&mut self, mut keep: impl FnMut(&EntityState) -> bool) {
        let mut write = 0;
        for read in 0..self.len {
            if keep(&self.list[read]) {
                if write != read {
                    self.list.swap(write, read);
                }
                write += 1;
            }
        }
        self.len = write;
    }
}

impl Extend<EntityState> for States {
    fn extend<I: IntoIterator<Item = EntityState>>(&mut self, states: I) {
        for e in states {
            self.push(e);
        }
    }
}

/// `AbstractArrow`: every update sends its position and rotation.
fn is_arrow(kind: EntityTypeKey) -> bool {
    kind == entity_types::ARROW
        || kind == entity_types::SPECTRAL_ARROW
        || kind == entity_types::TRIDENT
}

/// Who rides what this tick (`Entity.getPassengers`, `isPassenger`).
#[derive(Default)]
pub struct Riding {
    /// Each vehicle's passengers, in order.
    pub passengers: crate::fast_hash::FxHashMap<i32, Vec<i32>>, // LOOKUP
    /// Each passenger's vehicle.
    pub vehicle: crate::fast_hash::FxHashMap<i32, i32>, // LOOKUP
    /// The passengers each vehicle player's own client was last told it
    /// carries (a mob a mod seated on it): no tracker tells a client of its
    /// own entity. Kept across `clear`; empty in every vanilla game.
    pub told_self: crate::fast_hash::FxHashMap<i32, Vec<i32>>, // LOOKUP
}

impl Riding {
    pub fn clear(&mut self) {
        self.passengers.clear();
        self.vehicle.clear();
    }
    /// `passenger` rides `vehicle`, after the ones already riding it.
    pub fn add(&mut self, vehicle: i32, passenger: i32) {
        self.passengers.entry(vehicle).or_default().push(passenger);
        self.vehicle.insert(passenger, vehicle);
    }
    pub fn passengers(&self, id: i32) -> &[i32] {
        self.passengers.get(&id).map_or(&[], Vec::as_slice)
    }
}

/// The tracker's reads of who rides what, by wire id (`Entity.getPassengers`, `getVehicle`).
pub trait RidingLookup {
    /// Replaces `out` with `vehicle`'s passengers in seat order.
    fn passengers(&self, vehicle: i32, out: &mut SmallVec<[i32; 4]>);
    fn vehicle_of(&self, passenger: i32) -> Option<i32>;
    fn is_passenger(&self, id: i32) -> bool {
        self.vehicle_of(id).is_some()
    }
}

impl RidingLookup for Riding {
    fn passengers(&self, vehicle: i32, out: &mut SmallVec<[i32; 4]>) {
        out.clear();
        out.extend_from_slice(Riding::passengers(self, vehicle));
    }
    fn vehicle_of(&self, passenger: i32) -> Option<i32> {
        self.vehicle.get(&passenger).copied()
    }
}

/// What [`RidingWire`] reads of a level's store: its riding graph, occupants by wire id and entity bases.
pub trait RidingStore {
    fn riding_graph(&self) -> &RidingGraph<ServerOccupant>;
    fn occupant(&self, id: EntityId) -> Option<ServerOccupant>;
    fn entity_base(&self, key: EntityKey) -> Option<&EntityBase>;
}

impl RidingStore for EntityStore<ServerOccupant> {
    fn riding_graph(&self) -> &RidingGraph<ServerOccupant> {
        self.riding()
    }
    fn occupant(&self, id: EntityId) -> Option<ServerOccupant> {
        self.by_id(id)
    }
    fn entity_base(&self, key: EntityKey) -> Option<&EntityBase> {
        self.base(key)
    }
}

impl RidingStore for StoreTrackRead<'_> {
    fn riding_graph(&self) -> &RidingGraph<ServerOccupant> {
        self.riding()
    }
    fn occupant(&self, id: EntityId) -> Option<ServerOccupant> {
        self.by_id(id)
    }
    fn entity_base(&self, key: EntityKey) -> Option<&EntityBase> {
        self.base(key)
    }
}

/// A level's `RidingGraph` read by wire id in seat order (`Entity.java` `passengers`), with the players' wire ids beside it.
pub struct RidingWire<'a, S: RidingStore + ?Sized = EntityStore<ServerOccupant>> {
    store: &'a S,
    players: &'a [(PlayerBody, i32)],
}

impl<'a, S: RidingStore + ?Sized> RidingWire<'a, S> {
    /// `players` holds every player body that may ride or carry here with its entity id (`Hub::fill_rider_wires`).
    pub fn new(store: &'a S, players: &'a [(PlayerBody, i32)]) -> Self {
        Self { store, players }
    }

    fn occupant_of(&self, id: i32) -> Option<ServerOccupant> {
        if let Some(&(body, _)) = self.players.iter().find(|&&(_, wire)| wire == id) {
            return Some(ServerOccupant::Player(body));
        }
        match self
            .store
            .occupant(EntityId::new(u32::try_from(id).ok()?)?)?
        {
            ServerOccupant::Entity(key) => Some(ServerOccupant::Entity(key)),
            ServerOccupant::Player(_) => None,
        }
    }

    fn wire_of(&self, occupant: ServerOccupant) -> Option<i32> {
        match occupant {
            ServerOccupant::Entity(key) => {
                self.store.entity_base(key).map(|base| base.id.get() as i32)
            }
            ServerOccupant::Player(body) => self
                .players
                .iter()
                .find(|&&(b, _)| b == body)
                .map(|&(_, wire)| wire),
        }
    }

    fn push_passengers_of(&self, vehicle: ServerOccupant, out: &mut SmallVec<[i32; 4]>) {
        // ORDER-FREE: passengers_of returns a Vec slice in Entity.passengers order.
        for &rider in self.store.riding_graph().passengers_of(vehicle) {
            if let Some(wire) = self.wire_of(rider) {
                out.push(wire);
            }
        }
    }

    pub fn passengers_of_wire(&self, vehicle: i32) -> SmallVec<[i32; 4]> {
        let mut out = SmallVec::new();
        RidingLookup::passengers(self, vehicle, &mut out);
        out
    }
}

impl RidingWire<'_, EntityStore<ServerOccupant>> {
    /// Fills `out` (keeping `told_self`) with every vehicle's seats, for callers that keep a `Riding`.
    pub fn populate_riding(&self, out: &mut Riding) {
        out.clear();
        let mut seats = SmallVec::new();
        let vehicles = self
            .store
            .iter_live_bases()
            .map(|(key, _)| ServerOccupant::Entity(key))
            .chain(
                self.players
                    .iter()
                    .map(|&(body, _)| ServerOccupant::Player(body)),
            );
        for vehicle in vehicles {
            if !self.store.riding().has_passengers(vehicle) {
                continue;
            }
            let Some(vehicle_wire) = self.wire_of(vehicle) else {
                continue;
            };
            seats.clear();
            self.push_passengers_of(vehicle, &mut seats);
            for &passenger in &seats {
                out.add(vehicle_wire, passenger);
            }
        }
    }
}

impl<S: RidingStore + ?Sized> RidingLookup for RidingWire<'_, S> {
    fn passengers(&self, vehicle: i32, out: &mut SmallVec<[i32; 4]>) {
        out.clear();
        if let Some(vehicle) = self.occupant_of(vehicle) {
            self.push_passengers_of(vehicle, out);
        }
    }
    fn vehicle_of(&self, passenger: i32) -> Option<i32> {
        let passenger = self.occupant_of(passenger)?;
        self.wire_of(self.store.riding_graph().vehicle_of(passenger)?)
    }
}

/// How pairing introduces an entity to a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `AddEntity` with the registry id of its type.
    Type(i32),
    /// A native mod's general row (#792), whose type no client registry holds: a
    /// `sunrise:general_entity` spawn, to the clients that read it.
    General,
}

impl Viewer<'_> {
    /// Whether this client may be paired with an entity introduced as `kind`.
    fn pairs_with(&self, kind: Kind) -> bool {
        kind != Kind::General || self.general_entity
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ServerEntity {
    tracked: Arc<Tracked>,
    kind: Option<Kind>,
    custom_kind: Option<String>,
    general_rotation: Option<[f32; 2]>,
    range: i32,
    arrow: bool,
    precise: bool,
    tracked_steps: Vec<([f64; 3], i32)>,
    ticks_since_step: i32,
    was_riding: bool,
    teleport_delay: u32,
    leash: Option<i32>,
    spectator: bool,
    watching: bool,
    hidden: Option<u8>,
    seen: u64,
    index: usize,
    admitted_key: Option<EntityKey>,
    attributes: Vec<AttributeSnapshot>,
    equipment: Vec<(u8, Option<Stack>)>,
}

fn section_pack(position: [f64; 3]) -> u64 {
    section_for_position(sunrise_core::geometry::Vec3::new(
        position[0],
        position[1],
        position[2],
    ))
}

/// VecDeltaCodec.encode.
fn encode(v: f64) -> i64 {
    sunrise_core::jmath::round(v * 4096.0)
}

/// `VecDeltaCodec.tryEncode`: linear when `steps` is empty, else step by step
/// from the previous raw coordinate; None when a delta is too big for a short.
fn try_encode_steps(
    base: [f64; 3],
    steps: &[([f64; 3], i32)],
    linear: [f64; 3],
) -> Option<VecDelta> {
    let delta = |from: [f64; 3], to: [f64; 3]| {
        let d = [0, 1, 2].map(|k| encode(to[k]) - encode(from[k]));
        d.iter()
            .all(|v| i16::try_from(*v).is_ok())
            .then(|| d.map(|v| v as i16))
    };
    if steps.is_empty() {
        delta(base, linear).map(VecDelta::Linear)
    } else {
        let mut from = base;
        let mut out = Vec::with_capacity(steps.len());
        for &(p, ticks) in steps {
            out.push((delta(from, p)?, ticks));
            from = p;
        }
        Some(VecDelta::Stepped(out))
    }
}

/// `VecDelta.hasDeltaX` and `hasDeltaZ` (any step's, for a stepped delta), as
/// the nonzero x and z `full_precision_required` reads.
fn delta_axes(delta: &VecDelta) -> [i64; 3] {
    match delta {
        VecDelta::Linear(d) => d.map(i64::from),
        VecDelta::Stepped(steps) => [
            i64::from(steps.iter().any(|(d, _)| d[0] != 0)),
            0,
            i64::from(steps.iter().any(|(d, _)| d[2] != 0)),
        ],
    }
}

/// `ClientboundEntityPositionSyncPacket.of`: the position, or the stepped path when `steps` is not empty.
fn position_sync(e: &EntityState, steps: &[([f64; 3], i32)]) -> EntityPositionSync {
    EntityPositionSync {
        id: e.id,
        path: if steps.is_empty() {
            PositionPath::Linear(e.position)
        } else {
            PositionPath::Stepped(steps.to_vec())
        },
        yaw: e.yaw,
        pitch: e.pitch,
        on_ground: e.on_ground,
    }
}

/// `ServerEntity.isFullPrecisionEncodingRequired`: an item whose last move was
/// stopped by a block rests where the collision solver left it, which is not on
/// the 1/4096 grid a delta decodes to; vanilla sends its exact position instead.
/// The axis pairs are vanilla's own: a vertical stop looks at x and z, a
/// horizontal one at z and x.
fn full_precision_required(e: &EntityState, delta: [i64; 3]) -> bool {
    if e.kind != entity_types::ITEM {
        return false;
    }
    let loss = |v: f64| encode(v) as f64 / 4096.0 - v;
    let vertical =
        delta[0] != 0 && loss(e.position[0]) != 0.0 || delta[2] != 0 && loss(e.position[2]) != 0.0;
    let horizontal =
        delta[0] != 0 && loss(e.position[2]) != 0.0 || delta[2] != 0 && loss(e.position[0]) != 0.0;
    e.vertical_collision && vertical || e.horizontal_collision && horizontal
}

impl ServerEntity {
    #[cfg(test)]
    pub(crate) fn fixture(uuid: u128) -> Self {
        Self {
            tracked: Arc::new(Tracked {
                uuid,
                kind: Arc::from(""),
            }),
            kind: None,
            custom_kind: None,
            general_rotation: None,
            range: 0,
            arrow: false,
            precise: false,
            tracked_steps: Vec::new(),
            ticks_since_step: -1,
            was_riding: false,
            teleport_delay: 0,
            leash: None,
            spectator: false,
            watching: false,
            hidden: None,
            seen: 0,
            index: 0,
            admitted_key: None,
            attributes: Vec::new(),
            equipment: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn leash_for_test(&self) -> Option<i32> {
        self.leash
    }

    #[cfg(test)]
    pub(crate) fn set_leash_for_test(&mut self, leash: Option<i32>) {
        self.leash = leash;
    }

    fn general_spawn(&self) -> Option<GeneralSpawn> {
        if self.kind != Some(Kind::General) {
            return None;
        }
        Some(GeneralSpawn {
            type_key: self.custom_kind.clone()?,
            rotation: self.general_rotation?,
        })
    }

    fn add_step(&mut self, position: [f64; 3]) {
        if self.ticks_since_step > 0 {
            self.tracked_steps.push((position, self.ticks_since_step));
            self.ticks_since_step = 0;
        }
    }
}

pub(crate) fn build_row(
    key: RowKey,
    delivery: Delivery,
    source: &mut impl TrackSource,
    mut kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
) -> Option<TrackedRow<PlayerBody>> {
    let identity = source.identity(key);
    let facts = source.facts(key);
    let (range, clock) = if let Some(general) = identity.general {
        let clock = TrackClock {
            tick_count: 0,
            update_interval: general.interval,
            tracking_range: u8::try_from(general.range).unwrap_or(u8::MAX),
            track_deltas: true,
        };
        (general.range, clock)
    } else {
        let clock = track::clock_for_kind(facts.kind);
        (i32::from(clock.tracking_range), clock)
    };
    if range == 0 {
        return None;
    }
    let resolved_kind = if identity.general.is_some() {
        Some(Kind::General)
    } else {
        kind(facts.kind, identity.custom_kind).map(Kind::Type)
    };
    let registry_name: Arc<str> = match identity.custom_kind {
        Some(custom) => Arc::from(custom),
        None => Arc::from(
            crate::store::classes_generated::kind_spec(facts.kind).map_or("", |spec| spec.id),
        ),
    };
    let tracked = Arc::new(Tracked {
        uuid: identity.uuid,
        kind: registry_name,
    });
    let last_sent = SentState {
        position: facts.position,
        velocity: facts.velocity,
        yaw: pack_degrees(facts.yaw),
        pitch: pack_degrees(facts.pitch),
        head_yaw: pack_degrees(facts.head_yaw),
        on_ground: facts.on_ground,
        passengers: SmallVec::new(),
    };
    let mut non_default = Vec::new();
    source.non_default(key, &mut non_default);
    let pairing = PairingSnapshot::new(non_default);
    let mut live = PairingInputs {
        add: AddEntity {
            id: facts.id,
            uuid: identity.uuid,
            kind: 0,
            position: last_sent.position,
            velocity: last_sent.velocity,
            pitch: last_sent.pitch,
            yaw: last_sent.yaw,
            head_yaw: last_sent.head_yaw,
            data: 0,
        },
        data: pairing.clone(),
        attributes: Vec::new(),
        equipment: SmallVec::new(),
        passengers: SmallVec::new(),
        vehicle: None,
        leash_holder: None,
        tracked: Arc::clone(&tracked),
        general: None,
    };
    source.pairing_live(key, &mut live);
    let aux = ServerEntity {
        tracked,
        kind: resolved_kind,
        custom_kind: identity
            .general
            .is_some()
            .then(|| identity.custom_kind.map(str::to_owned))
            .flatten(),
        general_rotation: identity
            .general
            .is_some()
            .then_some([facts.yaw, facts.pitch]),
        range,
        arrow: is_arrow(facts.kind),
        precise: facts.precise,
        tracked_steps: Vec::new(),
        ticks_since_step: if facts.stepped { -1 } else { 0 },
        was_riding: false,
        teleport_delay: 0,
        leash: facts.leash,
        spectator: facts.spectator,
        watching: facts.watching,
        hidden: facts.hidden,
        seen: 0,
        index: 0,
        admitted_key: None,
        attributes: live.attributes,
        equipment: live.equipment.into_vec(),
    };
    Some(TrackedRow::new(
        key,
        last_sent,
        clock,
        delivery,
        pairing,
        section_pack(facts.position),
        aux,
    ))
}

fn build_pairing_inputs(
    row: &TrackedRow<PlayerBody>,
    e: &EntityState,
    source: &StateSource<'_>,
) -> Option<Arc<PairingInputs>> {
    let kind = row.aux.kind?;
    let general = match kind {
        Kind::Type(_) => None,
        Kind::General => {
            let Some(general) = row.aux.general_spawn() else {
                log::warn!("Sunrise: general entity {} has no type id", e.id);
                return None;
            };
            let spawn = general_entity::Message::Spawn {
                id: e.id,
                uuid: row.aux.tracked.uuid,
                type_key: general.type_key.clone(),
                position: row.last_sent.position,
                rotation: general.rotation,
                velocity: row.last_sent.velocity,
            };
            if let Err(error) = general_entity::encode(&spawn) {
                log::warn!("Sunrise: general entity {} not paired: {error}", e.id);
                return None;
            }
            Some(general)
        }
    };
    let add_kind = match kind {
        Kind::Type(registry_id) => registry_id,
        Kind::General => -1,
    };
    let mut inputs = PairingInputs {
        add: AddEntity {
            id: e.id,
            uuid: row.aux.tracked.uuid,
            kind: add_kind,
            position: row.last_sent.position,
            velocity: row.last_sent.velocity,
            pitch: row.last_sent.pitch,
            yaw: row.last_sent.yaw,
            head_yaw: row.last_sent.head_yaw,
            data: 0,
        },
        data: row.pairing.clone(),
        attributes: Vec::new(),
        equipment: SmallVec::new(),
        passengers: SmallVec::new(),
        vehicle: None,
        leash_holder: None,
        tracked: Arc::clone(&row.aux.tracked),
        general,
    };
    source.pairing_live(row.key, &mut inputs);
    if e.attributes_managed {
        inputs.attributes = row.aux.attributes.clone();
        for dirty in &e.dirty_attributes {
            match inputs
                .attributes
                .iter_mut()
                .find(|a| a.attribute == dirty.attribute)
            {
                Some(slot) => *slot = dirty.clone(),
                None => inputs.attributes.push(dirty.clone()),
            }
        }
    }
    if e.equipment_managed {
        inputs.equipment.clear();
        if !row.aux.equipment.is_empty() {
            inputs.equipment.extend(row.aux.equipment.iter().cloned());
            inputs.equipment.sort_by_key(|&(slot, _)| slot);
        }
    }
    Some(Arc::new(inputs))
}

fn encode_general_pair_packets(
    id: u32,
    inputs: &PairingInputs,
    general: &GeneralSpawn,
    caps: ViewerCaps,
) -> SmallVec<[Vec<u8>; 8]> {
    let mut packets = SmallVec::new();
    let spawn = general_entity::Message::Spawn {
        id: id as i32,
        uuid: inputs.add.uuid,
        type_key: general.type_key.clone(),
        position: inputs.add.position,
        rotation: general.rotation,
        velocity: inputs.add.velocity,
    };
    let Ok(data) = general_entity::encode(&spawn) else {
        return packets;
    };
    packets.push(
        play::Clientbound::CustomPayload(CustomPayload {
            channel: general_entity::CHANNEL.into(),
            data,
        })
        .encode(),
    );
    let values = inputs.data.project(caps);
    if !values.is_empty() {
        packets.push(
            play::Clientbound::SetEntityData(SetEntityData {
                id: id as i32,
                values,
            })
            .encode(),
        );
    }
    if !inputs.attributes.is_empty() {
        packets.push(
            play::Clientbound::UpdateAttributes(UpdateAttributes {
                id: id as i32,
                values: inputs.attributes.clone(),
            })
            .encode(),
        );
    }
    if !inputs.equipment.is_empty() {
        packets.push(
            play::Clientbound::SetEquipment(SetEquipment {
                id: id as i32,
                slots: inputs.equipment.to_vec(),
            })
            .encode(),
        );
    }
    if !inputs.passengers.is_empty() {
        packets.push(
            play::Clientbound::SetPassengers(SetPassengers {
                vehicle: id as i32,
                passengers: inputs.passengers.to_vec(),
            })
            .encode(),
        );
    }
    if let Some((vehicle, passengers)) = &inputs.vehicle {
        packets.push(
            play::Clientbound::SetPassengers(SetPassengers {
                vehicle: *vehicle,
                passengers: passengers.to_vec(),
            })
            .encode(),
        );
    }
    if let Some(holder) = inputs.leash_holder {
        packets.push(
            play::Clientbound::SetEntityLink(SetEntityLink {
                source: id as i32,
                dest: holder,
            })
            .encode(),
        );
    }
    packets
}

fn encode_pair_for_caps(id: u32, output: &TrackOutput, caps: ViewerCaps) -> SmallVec<[Vec<u8>; 8]> {
    if let TrackOutput::Pair { inputs, .. } = output
        && let Some(general) = &inputs.general
    {
        return encode_general_pair_packets(id, inputs, general, caps);
    }
    encode_output_for_caps(output, caps)
}

fn merge_equipment_slots(dst: &mut Vec<(u8, Option<Stack>)>, items: &[(u8, Option<Stack>)]) {
    for (slot, stack) in items {
        let at = dst.iter().position(|(kept, _)| kept == slot);
        match (at, stack) {
            (Some(at), Some(_)) => dst[at].1.clone_from(stack),
            (None, Some(_)) => dst.push((*slot, stack.clone())),
            (Some(at), None) => {
                dst.remove(at);
            }
            (None, None) => {}
        }
    }
    dst.sort_by_key(|(slot, _)| *slot);
}

fn stash_equipment_slots(dst: &mut Vec<(u8, Option<Stack>)>, items: &[(u8, Option<Stack>)]) {
    for (slot, stack) in items {
        if let Some((_, kept)) = dst.iter_mut().find(|(kept, _)| kept == slot) {
            kept.clone_from(stack);
        } else {
            dst.push((*slot, stack.clone()));
        }
    }
}

fn emit_trackers(
    row: &TrackedRow<PlayerBody>,
    stream: &mut Vec<TrackOutput>,
    packet: play::Clientbound,
) {
    if row.seen_by().is_empty() {
        return;
    }
    stream.push(TrackOutput::Broadcast {
        id: row.key.id(),
        to: row.seen_by().to_audience(),
        packet,
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_k9_changes(
    row: &mut TrackedRow<PlayerBody>,
    e: &EntityState,
    riding: &dyn RidingLookup,
    rest: &LevelAtRest,
    self_caps: Option<ViewerCaps>,
    store_read: Option<&StoreTrackRead<'_>>,
    stream: &mut Vec<TrackOutput>,
) -> (SyncBits, bool, bool, bool) {
    let (drained_data, drained_attributes, drained_cart_steps) =
        emit_k9_update(row, e, riding, rest, self_caps, store_read, stream);
    if e.sync.contains(SyncBits::VELOCITY) {
        let to = row.seen_by().to_audience_with(row.delivery, self_caps);
        if !to.is_empty() {
            stream.push(TrackOutput::Broadcast {
                id: row.key.id(),
                to,
                packet: play::Clientbound::SetEntityMotion(SetEntityMotion {
                    id: e.id,
                    velocity: e.velocity,
                }),
            });
        }
    }
    (e.sync, drained_data, drained_attributes, drained_cart_steps)
}

#[allow(clippy::too_many_arguments)]
fn emit_k9_update(
    row: &mut TrackedRow<PlayerBody>,
    e: &EntityState,
    riding: &dyn RidingLookup,
    rest: &LevelAtRest,
    self_caps: Option<ViewerCaps>,
    store_read: Option<&StoreTrackRead<'_>>,
    stream: &mut Vec<TrackOutput>,
) -> (bool, bool, bool) {
    if e.precise && !row.aux.precise && e.sync_when_precise {
        row.last_sent.position = e.position;
        emit_trackers(
            row,
            stream,
            play::Clientbound::EntityPositionSync(position_sync(e, &[])),
        );
    }
    row.aux.precise = e.precise;
    let mut passengers: SmallVec<[i32; 4]> = SmallVec::new();
    riding.passengers(e.id, &mut passengers);
    if passengers.as_slice() != row.last_sent.passengers.as_slice() {
        row.last_sent.passengers.clear();
        row.last_sent.passengers.extend_from_slice(&passengers);
        if !row.seen_by().is_empty() {
            stream.push(TrackOutput::Passengers {
                vehicle: row.key.id(),
                to: row.seen_by().to_audience(),
                passengers,
            });
        }
    }
    emit_k9_leash(row, e, stream);
    let flushed = row.clock.tick_count.is_multiple_of(10)
        && (e.kind == entity_types::ITEM_FRAME || e.kind == entity_types::GLOW_ITEM_FRAME);
    let mut drained_data = false;
    let mut drained_attributes = false;
    let mut drained_cart_steps = false;
    if flushed {
        (drained_data, drained_attributes) =
            emit_k9_dirty(row, e, rest, self_caps, store_read, stream);
    }
    let sync_position = e.sync.contains(SyncBits::POSITION);
    if e.stepped {
        row.aux.ticks_since_step += 1;
        if sync_position {
            row.aux.add_step(e.position);
        }
    }
    if sync_position {
        row.clock.advance_sync_position();
    }
    let needs_sync = e.sync.contains(SyncBits::NEEDS);
    let dirty = !flushed && !e.dirty_meta.is_empty();
    if row.clock.interval_due() || dirty || needs_sync {
        let yaw = pack_degrees(e.yaw);
        let pitch = pack_degrees(e.pitch);
        let turned = |a: i8, b: i8| (i32::from(a) - i32::from(b)).abs() >= 1;
        let rotate =
            row.aux.arrow || turned(yaw, row.last_sent.yaw) || turned(pitch, row.last_sent.pitch);
        if riding.is_passenger(e.id) {
            if rotate {
                emit_trackers(
                    row,
                    stream,
                    play::Clientbound::MoveEntityRot(MoveEntityRot(MoveEntity {
                        id: e.id,
                        delta: None,
                        rotation: Some((yaw, pitch)),
                        on_ground: e.on_ground,
                    })),
                );
                row.last_sent.yaw = yaw;
                row.last_sent.pitch = pitch;
            }
            row.aux.tracked_steps.clear();
            row.aux.ticks_since_step = 0;
            row.last_sent.position = e.position;
            if !flushed {
                let (dd, da) = emit_k9_dirty(row, e, rest, self_caps, store_read, stream);
                drained_data |= dd;
                drained_attributes |= da;
            }
            row.aux.was_riding = true;
        } else if let Some(source_steps) = &e.minecart_steps {
            if !flushed {
                let (dd, da) = emit_k9_dirty(row, e, rest, self_caps, store_read, stream);
                drained_data |= dd;
                drained_attributes |= da;
            }
            drained_cart_steps = emit_k9_minecart(row, e, source_steps, yaw, pitch, rotate, stream);
        } else {
            row.aux.teleport_delay += 1;
            let d: f64 = (0..3)
                .map(|k| (e.position[k] - row.last_sent.position[k]).powi(2))
                .sum();
            let send_position = row.aux.arrow
                || d >= f64::from(7.629_394_5e-6_f32)
                || row.clock.tick_count.is_multiple_of(60);
            if e.stepped {
                row.aux.add_step(e.position);
            }
            let packet = if e.precise
                || row.aux.teleport_delay > 400
                || row.aux.was_riding
                || row.last_sent.on_ground != e.on_ground
            {
                row.last_sent.on_ground = e.on_ground;
                row.aux.teleport_delay = 0;
                Some(play::Clientbound::EntityPositionSync(position_sync(
                    e,
                    &row.aux.tracked_steps,
                )))
            } else if send_position {
                let delta =
                    try_encode_steps(row.last_sent.position, &row.aux.tracked_steps, e.position)
                        .filter(|d| !full_precision_required(e, delta_axes(d)));
                if let Some(delta) = delta {
                    let m = MoveEntity {
                        id: e.id,
                        delta: Some(delta),
                        rotation: rotate.then_some((yaw, pitch)),
                        on_ground: e.on_ground,
                    };
                    Some(if rotate {
                        play::Clientbound::MoveEntityPosRot(MoveEntityPosRot(m))
                    } else {
                        play::Clientbound::MoveEntityPos(MoveEntityPos(m))
                    })
                } else {
                    Some(play::Clientbound::EntityPositionSync(position_sync(
                        e,
                        &row.aux.tracked_steps,
                    )))
                }
            } else if rotate {
                Some(play::Clientbound::MoveEntityRot(MoveEntityRot(
                    MoveEntity {
                        id: e.id,
                        delta: None,
                        rotation: Some((yaw, pitch)),
                        on_ground: e.on_ground,
                    },
                )))
            } else {
                None
            };
            row.aux.tracked_steps.clear();
            row.aux.ticks_since_step = 0;
            if row.clock.track_deltas || needs_sync || e.fall_flying {
                let diff: f64 = (0..3)
                    .map(|k| (e.velocity[k] - row.last_sent.velocity[k]).powi(2))
                    .sum();
                let still = e.velocity.iter().all(|v| *v == 0.0);
                if diff > 1.0e-7 || diff > 0.0 && still {
                    row.last_sent.velocity = e.velocity;
                    let motion = play::Clientbound::SetEntityMotion(SetEntityMotion {
                        id: e.id,
                        velocity: e.velocity,
                    });
                    match e.acceleration {
                        Some(power) => {
                            emit_trackers(
                                row,
                                stream,
                                play::Clientbound::BundleDelimiter(
                                    sunrise_protocol::packets::Empty,
                                ),
                            );
                            emit_trackers(row, stream, motion);
                            emit_trackers(
                                row,
                                stream,
                                play::Clientbound::ProjectilePower(play::ProjectilePower {
                                    id: e.id,
                                    power,
                                }),
                            );
                            emit_trackers(
                                row,
                                stream,
                                play::Clientbound::BundleDelimiter(
                                    sunrise_protocol::packets::Empty,
                                ),
                            );
                        }
                        None => emit_trackers(row, stream, motion),
                    }
                }
            }
            if let Some(packet) = packet {
                let (position, rotated) = match &packet {
                    play::Clientbound::EntityPositionSync(_)
                    | play::Clientbound::MoveEntityPosRot(_) => (true, true),
                    play::Clientbound::MoveEntityPos(_) => (true, false),
                    _ => (false, true),
                };
                emit_trackers(row, stream, packet);
                if !flushed {
                    let (dd, da) = emit_k9_dirty(row, e, rest, self_caps, store_read, stream);
                    drained_data |= dd;
                    drained_attributes |= da;
                }
                if position {
                    row.last_sent.position = e.position;
                }
                if rotated {
                    row.last_sent.yaw = yaw;
                    row.last_sent.pitch = pitch;
                }
            } else if !flushed {
                let (dd, da) = emit_k9_dirty(row, e, rest, self_caps, store_read, stream);
                drained_data |= dd;
                drained_attributes |= da;
            }
            row.aux.was_riding = false;
        }
        emit_k9_head(row, e, stream);
    }
    row.clock.step_tick();
    emit_k9_equipment(row, e, stream);
    (drained_data, drained_attributes, drained_cart_steps)
}

fn emit_k9_leash(row: &mut TrackedRow<PlayerBody>, e: &EntityState, stream: &mut Vec<TrackOutput>) {
    if e.leash != row.aux.leash {
        if !row.seen_by().is_empty() {
            stream.push(TrackOutput::Link {
                source: row.key.id(),
                dest: e.leash.unwrap_or(0),
                to: row.seen_by().to_audience(),
            });
        }
        row.aux.leash = e.leash;
    }
}

fn emit_k9_minecart(
    row: &mut TrackedRow<PlayerBody>,
    e: &EntityState,
    source_steps: &[play::MinecartStep],
    yaw: i8,
    pitch: i8,
    rotate: bool,
    stream: &mut Vec<TrackOutput>,
) -> bool {
    if source_steps.is_empty() {
        let distance: f64 = (0..3)
            .map(|k| (e.position[k] - row.last_sent.position[k]).powi(2))
            .sum();
        let motion: f64 = (0..3)
            .map(|k| (e.velocity[k] - row.last_sent.velocity[k]).powi(2))
            .sum();
        if distance >= f64::from(7.629_394_5e-6_f32)
            || row.clock.tick_count.is_multiple_of(60)
            || rotate
            || motion > 1.0e-7
        {
            emit_trackers(
                row,
                stream,
                play::Clientbound::MoveMinecartAlongTrack(play::MoveMinecartAlongTrack {
                    id: e.id,
                    steps: vec![play::MinecartStep {
                        position: e.position,
                        movement: e.velocity,
                        yaw,
                        pitch,
                        weight: 1.0,
                    }],
                }),
            );
        }
        row.last_sent.yaw = yaw;
        row.last_sent.pitch = pitch;
        row.last_sent.position = e.position;
        false
    } else {
        emit_trackers(
            row,
            stream,
            play::Clientbound::MoveMinecartAlongTrack(play::MoveMinecartAlongTrack {
                id: e.id,
                steps: source_steps.to_vec(),
            }),
        );
        row.last_sent.yaw = yaw;
        row.last_sent.pitch = pitch;
        row.last_sent.position = e.position;
        true
    }
}

fn emit_k9_dirty(
    row: &mut TrackedRow<PlayerBody>,
    e: &EntityState,
    rest: &LevelAtRest,
    self_caps: Option<ViewerCaps>,
    store_read: Option<&StoreTrackRead<'_>>,
    stream: &mut Vec<TrackOutput>,
) -> (bool, bool) {
    let mut dirty_attrs: Vec<AttributeSnapshot> = Vec::new();
    for value in &e.dirty_attributes {
        match dirty_attrs
            .iter_mut()
            .find(|kept| kept.attribute == value.attribute)
        {
            Some(kept) => kept.clone_from(value),
            None => dirty_attrs.push(value.clone()),
        }
        match row
            .aux
            .attributes
            .iter_mut()
            .find(|kept| kept.attribute == value.attribute)
        {
            Some(kept) => kept.clone_from(value),
            None => row.aux.attributes.push(value.clone()),
        }
    }
    if !e.attributes_managed && e.attributes != row.aux.attributes {
        for value in &e.attributes {
            if !row.aux.attributes.contains(value) {
                match dirty_attrs
                    .iter_mut()
                    .find(|kept| kept.attribute == value.attribute)
                {
                    Some(kept) => kept.clone_from(value),
                    None => dirty_attrs.push(value.clone()),
                }
            }
        }
        row.aux.attributes.clone_from(&e.attributes);
    }
    let has_data = !e.dirty_meta.is_empty();
    let has_attrs = !dirty_attrs.is_empty();
    if !has_data && !has_attrs {
        return (false, false);
    }
    let dirty_data = if has_data {
        e.dirty_meta.clone()
    } else {
        Vec::new()
    };
    let id = row.key.id();
    row.send_dirty_at_rest(
        rest,
        self_caps,
        dirty_data,
        |out| {
            if let Some(snapshot) = &e.pairing_meta {
                out.extend_from_slice(snapshot.as_slice());
            } else if let Some(read) = store_read {
                read.pack_non_default(id, None, out);
            }
        },
        dirty_attrs,
        stream,
    )
}

fn emit_k9_head(row: &mut TrackedRow<PlayerBody>, e: &EntityState, stream: &mut Vec<TrackOutput>) {
    let head = pack_degrees(e.head_yaw);
    if (i32::from(head) - i32::from(row.last_sent.head_yaw)).abs() >= 1 {
        emit_trackers(
            row,
            stream,
            play::Clientbound::RotateHead(RotateHead {
                id: e.id,
                head_yaw: head,
            }),
        );
        row.last_sent.head_yaw = head;
    }
}

fn emit_k9_equipment(
    row: &mut TrackedRow<PlayerBody>,
    e: &EntityState,
    stream: &mut Vec<TrackOutput>,
) {
    if !e.equipment_managed && e.equipment != row.aux.equipment {
        let mut slots: SmallVec<[(u8, Option<Stack>); 6]> = SmallVec::new();
        for m in &e.equipment {
            if !row.aux.equipment.contains(m) {
                slots.push(m.clone());
            }
        }
        for (slot, _) in &row.aux.equipment {
            if !e.equipment.iter().any(|(k, _)| k == slot) {
                slots.push((*slot, None));
            }
        }
        if !slots.is_empty() && !row.seen_by().is_empty() {
            stream.push(TrackOutput::Equipment {
                id: row.key.id(),
                to: row.seen_by().to_audience(),
                slots,
            });
        }
        row.aux.equipment.clone_from(&e.equipment);
    }
}

#[cfg(test)]
pub(crate) fn seed_transient_order(
    prior: &TrackOrder<PlayerBody>,
    order: &mut TrackOrder<PlayerBody>,
    include_world: bool,
    mut key_and_delivery: impl FnMut(u32) -> Option<(TrackKey<PlayerBody>, Delivery)>,
    mut viewers_of: impl FnMut(u32) -> Audience,
    perm: &mut Vec<u32>,
) {
    perm.clear();
    for (id, existing) in prior.iter() {
        let (key, delivery) = match key_and_delivery(id) {
            Some(pair) => pair,
            None if include_world => (existing.key, existing.delivery),
            None => continue,
        };
        let mut row = existing.clone();
        row.key = key;
        row.delivery = delivery;
        let viewers = viewers_of(id);
        order.seed_row(row, &viewers);
        perm.push(id);
    }
}

#[cfg(test)]
pub(crate) fn write_back_transient_order(
    prior: &mut TrackOrder<PlayerBody>,
    transient: &mut TrackOrder<PlayerBody>,
    perm: &[u32],
) {
    for &id in perm {
        if let Some(updated) = transient.map_mut().remove(id) {
            if let Some(slot) = prior.get_mut(id) {
                *slot = updated;
            } else {
                prior.map_mut().insert(id, updated);
            }
        } else {
            prior.map_mut().remove(id);
        }
    }
    if !transient.is_empty() {
        let added: Vec<u32> = transient.iter().map(|(id, _)| id).collect();
        for id in added {
            if let Some(row) = transient.map_mut().remove(id) {
                prior.map_mut().insert(id, row);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tracked {
    pub uuid: u128,
    /// Its type's registry id (`minecraft:zombie`).
    pub kind: Arc<str>,
}

/// A client started or stopped tracking an entity (`ServerEntity.addPairing`
/// and `removePairing`).
#[derive(Debug)]
pub struct TrackEvent {
    pub start: bool,
    pub entity: i32,
    pub tracked: Arc<Tracked>,
    /// Where its packet ends in the client's output of the pass that made it (`Viewer::out`): the
    /// spawn bundle of a start, the removal of a stop. A mod told of it sends what follows that
    /// packet (`Hub::cut_tracking_out`). None for a stop without a packet of the pass: the caller
    /// removes the entities itself (`Tracker::clear`, `Tracker::forget`).
    pub at: Option<usize>,
    /// The holder and exclusive watermark covered by this viewer's initial attachment state.
    pub attachment_sync_from: Option<(AttachmentHolder, u64)>,
}

/// The entities one client tracks (`TrackedEntity.seenBy`, from the
/// client's side), and what started and stopped since the game last took
/// the events.
#[derive(Default)]
pub struct Tracker {
    seen: crate::fast_hash::FxHashMap<i32, Arc<Tracked>>, // LOOKUP
    events: Vec<TrackEvent>,
    k9_cleared: bool,
    k9_forgotten: Vec<u32>,
}

impl Tracker {
    /// The bytes of its tables, from their capacities.
    pub fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        self.seen.capacity() * (size_of::<(i32, Arc<Tracked>)>() + 1)
            + self.events.capacity() * size_of::<TrackEvent>()
            + self.k9_forgotten.capacity() * size_of::<u32>()
    }
    pub fn is_tracking(&self, id: i32) -> bool {
        self.seen.contains_key(&id)
    }
    pub fn ids(&self) -> Vec<i32> {
        // ORDER-FREE: every caller removes each id from the client alike
        self.seen.keys().copied().collect()
    }
    /// Stop tracking everything without a packet: the caller removes them from the client.
    pub fn clear(&mut self) {
        let events = &mut self.events;
        // ORDER-FREE: each stop is its own event and the caller removes every entity alike
        events.extend(self.seen.drain().map(|(entity, tracked)| TrackEvent {
            start: false,
            entity,
            tracked,
            at: None,
            attachment_sync_from: None,
        }));
        self.k9_cleared = true;
        self.k9_forgotten.clear();
    }
    /// Stop tracking `id` without a packet so the next pass pairs it again if still in range.
    pub fn forget(&mut self, id: i32) -> bool {
        let Some(tracked) = self.seen.remove(&id) else {
            return false;
        };
        self.events.push(TrackEvent {
            start: false,
            entity: id,
            tracked,
            at: None,
            attachment_sync_from: None,
        });
        if !self.k9_cleared {
            self.k9_forgotten.push(id as u32);
        }
        true
    }
    pub fn len(&self) -> usize {
        self.seen.len()
    }
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
    /// Whether a start or stop since the last call has a packet in the pass's output
    /// (`TrackEvent::at`): the output can be cut there for the mods.
    pub fn cut(&self) -> bool {
        self.events.iter().any(|e| e.at.is_some())
    }
    pub(in crate::lan) fn record_pair(
        &mut self,
        id: i32,
        tracked: Arc<Tracked>,
        at: Option<usize>,
        attachment_sync_from: Option<(AttachmentHolder, u64)>,
    ) -> bool {
        if self.seen.insert(id, Arc::clone(&tracked)).is_some() {
            return false;
        }
        self.events.push(TrackEvent {
            start: true,
            entity: id,
            tracked,
            at,
            attachment_sync_from,
        });
        true
    }
    pub(in crate::lan) fn record_unpair(&mut self, id: i32, at: Option<usize>) -> bool {
        let Some(tracked) = self.seen.remove(&id) else {
            return false;
        };
        self.events.push(TrackEvent {
            start: false,
            entity: id,
            tracked,
            at,
            attachment_sync_from: None,
        });
        true
    }
    /// The starts and stops since the last call, in order.
    pub fn take_events(&mut self) -> Vec<TrackEvent> {
        std::mem::take(&mut self.events)
    }
}

/// Who a level's entities are tracked by this tick: a client's position,
/// view distance and chunks.
pub struct Viewer<'a> {
    pub entity_id: i32,
    /// Its player is in spectator mode: it tracks the other spectators too.
    pub spectator: bool,
    /// Its player's permission level: players a native mod hid from lower
    /// levels are not tracked by it.
    pub permission: u8,
    /// Its client is Sunrise's (`Guest::is_sunrise`): it may be sent a native
    /// mod's particle.
    pub sunrise: bool,
    /// Its client reads `sunrise:general_entity` (`Guest::negotiated_general_entity`): only
    /// such a client is paired with a native mod's general row. Another never tracks one: no
    /// spawn, no move and no removal names it.
    pub general_entity: bool,
    /// Connection sender when the viewer is placed in this level and negotiated
    /// `sunrise:attachment_sync` (`Guest::negotiated_attachment_sync`): non-empty
    /// initial synced attachments are prepared against this sender's current epoch
    /// and included inside each entity's pairing bundle.
    pub attachment_sender: Option<super::conn::PlayerSender>,
    /// It accepted a move since the last tick (ChunkMap.move): every pair
    /// of it is checked again.
    pub moved: bool,
    pub position: [f64; 3],
    pub view_distance: i32,
    pub chunks: &'a crate::fast_hash::FxHashSet<(i32, i32)>, // LOOKUP
    /// A client that views this level from another (#3716): its areas here, centre and radius in
    /// chunks, which it tracks from in place of its position (`viewed_levels::entities`), and at
    /// most `MAX_ENTITIES` entities. None for a player in the level.
    pub sources: Option<&'a [((i32, i32), i32)]>,
    /// A player in the level whose client keeps areas of it past its view
    /// (`viewed_levels::own`): their centres and radii, which it also tracks
    /// from, as a viewing client does. Empty for any other.
    pub far: &'a [((i32, i32), i32)],
    pub tracker: &'a mut Tracker,
    /// What the tick sends it, in order.
    pub out: &'a mut Vec<super::Body>,
}

/// One entity as this tick's range checks read it: where it is
/// horizontally, its id, its tracking range in blocks (scaled by
/// `entity-broadcast-range-percentage`) and the chunk it is in (an index
/// into the tick's chunks).
#[derive(Clone, Copy)]
struct Probe {
    x: f64,
    z: f64,
    id: i32,
    range: i32,
    chunk: u32,
    /// Index in the level's input, which also contains untracked entities.
    input: u32,
    spectator: bool,
    watching: bool,
    hidden: Option<u8>,
    /// A general row: seen only by a client that reads its spawn.
    general: bool,
}

/// `MinecraftServer.getScaledTrackingDistance` of a range in chunks, in blocks:
/// `entity-broadcast-range-percentage` (None: 100) applied in a wide integer, so
/// a general type's declared range keeps its share however far it reaches.
pub fn scaled_range(chunks: i32, percent: Option<i32>) -> i32 {
    let blocks = i64::from(chunks) * 16;
    let scaled = percent.map_or(blocks, |p| i64::from(p) * blocks / 100);
    scaled.clamp(0, i64::from(i32::MAX)) as i32
}

/// `ServerPlayer.broadcastToPlayer` (`Entity`'s is `true`): to a spectator,
/// a player is shown only while its camera is itself; to anyone else, a
/// spectator is hidden. A player a native mod hid is shown only to players
/// of at least its level.
fn broadcast_to_player(v: &Viewer, p: &Probe) -> bool {
    super::player_shown::player_shown(v.spectator, v.permission, p.spectator, p.watching, p.hidden)
}

/// TrackedEntity.updatePlayer: within the type's range (capped by the view
/// distance) horizontally, shown to the client (`Entity.broadcastToPlayer`:
/// `ServerPlayer`'s hides a spectator from players who are not spectators;
/// a guest's camera is always its own player, so a spectating client sees
/// every player) and in a chunk the client has. `held` remembers for
/// each of the tick's chunks whether the client has it (0: not looked up
/// yet, 1: no, 2: yes), so each chunk is looked up once per client.
fn sees(v: &Viewer, p: &Probe, chunks: &[(i32, i32)], held: &mut [u8]) -> bool {
    // A general row is introduced on `sunrise:general_entity` alone: a client
    // that cannot read it never sees the row, so the row never takes one of a
    // viewed level's starts or a pairing it could not use.
    if p.general && !v.general_entity {
        return false;
    }
    let near = match v.sources {
        None => {
            let range = f64::from(p.range.min(v.view_distance * 16));
            let (dx, dz) = (v.position[0] - p.x, v.position[2] - p.z);
            dx * dx + dz * dz <= range * range
                || (!v.far.is_empty()
                    && super::viewed_levels::entities::in_reach(
                        v.far,
                        chunks[p.chunk as usize],
                        p.range,
                    ))
        }
        Some(areas) => {
            super::viewed_levels::entities::in_reach(areas, chunks[p.chunk as usize], p.range)
        }
    };
    near && broadcast_to_player(v, p) && {
        let held = &mut held[p.chunk as usize];
        if *held == 0 {
            *held = 1 + u8::from(v.chunks.contains(&chunks[p.chunk as usize]));
        }
        *held == 2
    }
}

#[derive(Default)]
pub struct Entities {
    pub range_percent: Option<i32>,
    tick: u64,
    probes: Vec<Probe>,
    chunks: Vec<(i32, i32)>,
    chunk_index: crate::fast_hash::FxHashMap<(i32, i32), u32>, // LOOKUP
    chunk_members: Vec<Vec<u32>>,
    flags: Vec<Vec<u8>>,
    starts: Vec<Vec<usize>>,
    stops: Vec<Vec<u32>>,
    held: Vec<Vec<u8>>,
    pending_passengers: Vec<i32>,
    active: Vec<usize>,
    gone: Vec<u32>,
    pairs: Vec<bool>,
    moved: Vec<usize>,
    is_moved: Vec<bool>,
    section_changed: Vec<bool>,
    first_pass: Vec<bool>,
    eligible: Vec<bool>,
    leash_changed: Vec<bool>,
    standalone_order: Option<TrackOrder<PlayerBody>>,
    standalone_stream: Vec<TrackOutput>,
    standalone_viewer_meta: Vec<(ConnIncarnation, ViewerCaps)>,
    standalone_present: crate::fast_hash::FxHashSet<u32>, // LOOKUP
    pending_equipment: crate::fast_hash::FxHashMap<u32, Vec<(u8, Option<Stack>)>>, // LOOKUP
    deliver_index: crate::fast_hash::FxHashMap<ConnIncarnation, usize>, // LOOKUP
    unpair_pending: Vec<Vec<i32>>,
    unpair_scratch: Vec<u32>,
    pair_input_lookup: crate::fast_hash::FxHashMap<u32, usize>, // LOOKUP
    drained_dirty: Vec<i32>,
    row_acks: Vec<RowAck>,
}

const SEES: u8 = 1;
const TRACKS: u8 = 2;

pub(in crate::lan) fn bundle_delimiter() -> super::Body {
    static DELIMITER: std::sync::OnceLock<super::Body> = std::sync::OnceLock::new();
    DELIMITER
        .get_or_init(|| {
            super::Body::shared(
                play::Clientbound::BundleDelimiter(sunrise_protocol::packets::Empty).encode(),
            )
        })
        .clone()
}

/// Lazy source of initial synced attachments for an entity that is actually
/// pairing with at least one attachment-capable viewer.
/// Returns `(Holder::Player(uuid), &Attachments)` for tracked players and
/// `(Holder::Entity(id), &Attachments)` for non-player entities, or `None`
/// when the entity has no attachments map.
pub type InitialAttachmentLookup<'a> = dyn Fn(
        &EntityState,
    ) -> Option<(
        sunrise_mod_runtime::attachments::Holder,
        &'a sunrise_mod_runtime::attachments::Attachments,
    )> + Sync
    + 'a;

/// One entity's lazily encoded initial attachment sync payload, shared across
/// all attachment-capable viewers of the same pairing pass.
struct EncodedAttachmentSnapshot {
    holder: sunrise_mod_runtime::attachments::Holder,
    body: Result<Vec<u8>, String>,
}

pub fn report_attachment_sync_refusal(
    holder: sunrise_mod_runtime::attachments::Holder,
    error: impl std::fmt::Display,
) {
    log::warn!("Sunrise: attachment sync for {holder:?} not sent: {error}");
}

fn capture_attachment_projection(
    codec_context: sunrise_mod_runtime::attachments::SharedCodecContext,
    initial: bool,
) -> impl Fn(
    AttachmentHolder,
    &mod_api::JavaString,
    &mod_api::JavaString,
    AttachmentSyncInput<'_>,
) -> Option<mod_api::Compound>
+ Sync {
    let project = mod_api::__private::attachment_sync_projection(codec_context, initial);
    move |holder, namespace, name, input| match project(namespace, name, input) {
        Ok(value) => value,
        Err(error) => {
            report_attachment_sync_refusal(
                holder,
                format_args!(
                    "{}:{}: {error}",
                    namespace.to_string_lossy(),
                    name.to_string_lossy()
                ),
            );
            None
        }
    }
}

pub fn project_attachment_sync(
    holder: AttachmentHolder,
    codec_context: sunrise_mod_runtime::attachments::SharedCodecContext,
    initial: bool,
) -> impl FnMut(
    &mod_api::JavaString,
    &mod_api::JavaString,
    AttachmentSyncInput<'_>,
) -> Option<mod_api::Compound> {
    let project = capture_attachment_projection(codec_context, initial);
    move |namespace, name, input| project(holder, namespace, name, input)
}

fn encode_initial_attachment_snapshot(
    entity: &EntityState,
    attachments: Option<&InitialAttachmentLookup<'_>>,
    project: &impl Fn(
        AttachmentHolder,
        &mod_api::JavaString,
        &mod_api::JavaString,
        AttachmentSyncInput<'_>,
    ) -> Option<mod_api::Compound>,
) -> Option<EncodedAttachmentSnapshot> {
    let (holder, map) = attachments?(entity)?;
    let changes = map.synced(|namespace, name, input| project(holder, namespace, name, input));
    if changes.is_empty() {
        return None;
    }
    let message = sunrise_protocol::attachment_sync::Message {
        holder,
        replace: true,
        changes,
    };
    let body =
        match sunrise_protocol::attachment_sync::encode_retaining(&message, |change, error| {
            report_attachment_sync_refusal(
                holder,
                format_args!(
                    "{}:{}: {error}",
                    change.namespace.to_string_lossy(),
                    change.name.to_string_lossy()
                ),
            );
        }) {
            Ok(Some(body)) => Ok(body),
            Ok(None) => return None,
            Err(error) => Err(error.to_string()),
        };
    Some(EncodedAttachmentSnapshot { holder, body })
}

fn prepare_pairing_attachment_sync(
    sender: &super::conn::PlayerSender,
    snapshot: &EncodedAttachmentSnapshot,
) -> Option<super::Body> {
    use mod_api::{PayloadBytes, PayloadId, PayloadSendError};
    let epoch = sender.payload_transport().epoch()?;
    let result = match &snapshot.body {
        Ok(bytes) => crate::raw_payloads::HostedEndpoint::new(sender.clone())
            .prepare_pairing(
                &epoch,
                &PayloadId(sunrise_protocol::attachment_sync::CHANNEL.into()),
                PayloadBytes(bytes.clone()),
            )
            .map(super::Body::Prepared),
        Err(reason) => Err(PayloadSendError::EncodeFailed(reason.clone())),
    };
    match result {
        Ok(body) => Some(body),
        Err(error) => {
            let refused = !matches!(
                error,
                PayloadSendError::UnsupportedPeer(_)
                    | PayloadSendError::NotNegotiated
                    | PayloadSendError::WrongProtocol(_)
                    | PayloadSendError::StaleEpoch
                    | PayloadSendError::Disconnected
            );
            if refused {
                log::warn!(
                    "Sunrise: attachment sync for {:?} not sent: {error:?}",
                    snapshot.holder
                );
            }
            if matches!(error, PayloadSendError::Backpressure) {
                sender.close();
            }
            None
        }
    }
}

/// A tick's entities: the players' states, then the rest of the level's.
#[derive(Clone, Copy)]
pub(in crate::lan) struct Rows<'a> {
    pub guests: &'a [EntityState],
    pub world: &'a [EntityState],
}

impl<'a> Rows<'a> {
    fn iter(self) -> impl Iterator<Item = &'a EntityState> {
        self.guests.iter().chain(self.world)
    }

    fn get(self, input: usize) -> &'a EntityState {
        match self.guests.get(input) {
            Some(e) => e,
            None => &self.world[input - self.guests.len()],
        }
    }
}

fn fill_standalone_viewer_meta(viewers: &[Viewer], out: &mut Vec<(ConnIncarnation, ViewerCaps)>) {
    out.clear();
    for (idx, v) in viewers.iter().enumerate() {
        let mut dup = 0u64;
        for prev in &viewers[..idx] {
            if prev.entity_id == v.entity_id && prev.sources.is_some() == v.sources.is_some() {
                dup += 1;
            }
        }
        let raw =
            ((v.entity_id as u32 as u64) << 16) | (u64::from(v.sources.is_some()) << 8) | (dup + 1);
        let conn = ConnIncarnation::from_u64(raw).expect("non-zero standalone conn");
        let caps = ViewerCaps {
            sunrise_mod_particles: v.sunrise,
        };
        out.push((conn, caps));
    }
}

fn flush_pending_unpairs(v_idx: usize, viewers: &mut [Viewer], unpair_pending: &mut [Vec<i32>]) {
    if unpair_pending[v_idx].is_empty() {
        return;
    }
    let ids = std::mem::take(&mut unpair_pending[v_idx]);
    let stops = ids.len();
    let v = &mut viewers[v_idx];
    v.out.push(
        play::Clientbound::RemoveEntities(play::RemoveEntities { ids })
            .encode()
            .into(),
    );
    let at = v.out.len();
    for e in v.tracker.events.iter_mut().rev().take(stops) {
        e.at = Some(at);
    }
}

impl Entities {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::lan) fn admit_k9(
        &mut self,
        view: &mut TrackingView<'_, PlayerBody>,
        key: TrackKey<PlayerBody>,
        delivery: Delivery,
        e: &EntityState,
        riding: &dyn RidingLookup,
        initial_viewers: Audience,
        kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
    ) -> bool {
        let id = key.id();
        if view.order().contains(id) {
            return false;
        }
        let mut source = StateSource { state: e, riding };
        let Some(mut row) = build_row(key, delivery, &mut source, kind) else {
            return false;
        };
        row.aux.admitted_key = e.key;
        self.pending_equipment.remove(&id);
        if !initial_viewers.is_empty()
            && let Some(inputs) = build_pairing_inputs(&row, e, &source)
        {
            view.admit(row, initial_viewers, inputs);
        } else {
            view.insert_row(row);
        }
        true
    }

    pub(in crate::lan) fn retire_k9(
        &mut self,
        view: &mut TrackingView<'_, PlayerBody>,
        id: u32,
    ) -> bool {
        self.pending_equipment.remove(&id);
        view.retire(id)
    }

    pub(in crate::lan) fn drop_pending_equipment(&mut self, id: u32) {
        self.pending_equipment.remove(&id);
    }

    /// `LivingEntity.handleEquipmentChanges` already told the trackers: what pairing sends from now on.
    pub(in crate::lan) fn note_sent_equipment(&mut self, id: u32, items: &[(u8, Option<Stack>)]) {
        if let Some(order) = &mut self.standalone_order {
            if let Some(row) = order.get_mut(id) {
                merge_equipment_slots(&mut row.aux.equipment, items);
            }
            return;
        }
        stash_equipment_slots(self.pending_equipment.entry(id).or_default(), items);
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::lan) fn admit_k9_batch(
        &mut self,
        order: &mut TrackOrder<PlayerBody>,
        stream: &mut Vec<TrackOutput>,
        rest: &LevelAtRest,
        entities: &[EntityState],
        riding: &dyn RidingLookup,
        codec_context: &sunrise_mod_runtime::attachments::SharedCodecContext,
        viewers: &mut [Viewer],
        viewer_meta: &[(ConnIncarnation, ViewerCaps)],
        attachments: Option<&InitialAttachmentLookup<'_>>,
        mut kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
    ) {
        for e in entities {
            let id = e.id as u32;
            if order.contains(id) {
                continue;
            }
            let base_range = match &e.general {
                Some(general) => general.range,
                None => i32::from(track::settings_for_kind(e.kind).0),
            };
            if base_range == 0 {
                continue;
            }
            let mut range = base_range;
            let mut seats = SmallVec::new();
            riding.passengers(e.id, &mut seats);
            let mut pending = seats.to_vec();
            while let Some(passenger_id) = pending.pop() {
                if let Some(passenger) = order.get(passenger_id as u32) {
                    range = range.max(passenger.aux.range);
                } else if let Some(passenger) = entities.iter().find(|p| p.id == passenger_id) {
                    let passenger_range = match passenger.general {
                        Some(general) => general.range,
                        None => i32::from(track::settings_for_kind(passenger.kind).0),
                    };
                    range = range.max(passenger_range);
                }
                riding.passengers(passenger_id, &mut seats);
                pending.extend_from_slice(&seats);
            }
            let probe = Probe {
                x: e.position[0],
                z: e.position[2],
                id: e.id,
                range: scaled_range(range, self.range_percent),
                chunk: 0,
                input: 0,
                spectator: e.spectator,
                watching: e.watching,
                hidden: e.hidden,
                general: e.general.is_some(),
            };
            let chunks = [(
                (e.position[0].floor() as i32) >> 4,
                (e.position[2].floor() as i32) >> 4,
            )];
            let mut initial_viewers = Audience::new();
            let mut resolved_kind: Option<Option<Kind>> = None;
            for (v, &(conn, caps)) in viewers.iter().zip(viewer_meta) {
                if v.entity_id == e.id
                    || v.tracker.is_tracking(e.id)
                    || !sees(v, &probe, &chunks, &mut [0])
                {
                    continue;
                }
                let k = *resolved_kind.get_or_insert_with(|| match &e.general {
                    Some(_) => Some(Kind::General),
                    None => kind(e.kind, e.custom_kind.as_deref()).map(Kind::Type),
                });
                if k.is_some_and(|k| v.pairs_with(k)) {
                    initial_viewers.push(conn, caps);
                }
            }
            let mut view = TrackingView::at_rest(order, rest, stream);
            if self.admit_k9(
                &mut view,
                TrackKey::Entity(TrackTag { id }),
                Delivery::Trackers,
                e,
                riding,
                initial_viewers,
                |t, c| match resolved_kind {
                    Some(Some(Kind::Type(id))) => Some(id),
                    Some(None) => None,
                    _ => kind(t, c),
                },
            ) && let Some(row) = order.get_mut(id)
            {
                row.aux.seen = self.tick;
            }
        }
        self.deliver_outputs_to_viewers(
            stream,
            Rows {
                guests: &[],
                world: entities,
            },
            codec_context,
            viewers,
            viewer_meta,
            attachments,
        );
    }

    /// `ChunkMap.addEntity` after this tick's tracking pass: pair now without advancing either clock.
    pub fn pair_after_tick(
        &mut self,
        entities: &[EntityState],
        riding: &dyn RidingLookup,
        codec_context: &sunrise_mod_runtime::attachments::SharedCodecContext,
        viewers: &mut [Viewer],
        attachments: Option<&InitialAttachmentLookup<'_>>,
        kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
    ) {
        let mut order = self.standalone_order.take().unwrap_or_default();
        let mut stream = std::mem::take(&mut self.standalone_stream);
        let mut viewer_meta = std::mem::take(&mut self.standalone_viewer_meta);
        fill_standalone_viewer_meta(viewers, &mut viewer_meta);
        let rest = LevelAtRest::assert_at_rest(0).expect("standalone tracker at rest");
        self.admit_k9_batch(
            &mut order,
            &mut stream,
            &rest,
            entities,
            riding,
            codec_context,
            viewers,
            &viewer_meta,
            attachments,
            kind,
        );
        self.standalone_order = Some(order);
        self.standalone_stream = stream;
        self.standalone_viewer_meta = viewer_meta;
    }

    pub fn len(&self) -> usize {
        self.standalone_order.as_ref().map_or(0, TrackOrder::len)
    }

    pub fn is_empty(&self) -> bool {
        self.standalone_order
            .as_ref()
            .is_none_or(TrackOrder::is_empty)
    }

    /// How many passes the level's tracking has run.
    pub fn ticks(&self) -> u32 {
        self.tick as u32
    }

    pub fn drained_dirty(&self) -> &[i32] {
        &self.drained_dirty
    }

    pub fn take_drained_dirty(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.drained_dirty)
    }

    pub(in crate::lan) fn row_acks(&self) -> &[RowAck] {
        &self.row_acks
    }

    pub(in crate::lan) fn take_row_acks(&mut self) -> Vec<RowAck> {
        std::mem::take(&mut self.row_acks)
    }

    #[cfg(test)]
    pub(in crate::lan) fn active_capacity(&self) -> usize {
        self.active.capacity()
    }

    #[cfg(test)]
    pub(in crate::lan) fn reset_scratch_for_test(&mut self) {
        self.active = Vec::new();
        self.starts = Vec::new();
    }

    /// One tick of ChunkMap.tick for standalone callers and tests using the K9 tracking path.
    pub fn tick(
        &mut self,
        entities: &[EntityState],
        riding: &dyn RidingLookup,
        viewers: &mut [Viewer],
        attachments: Option<&InitialAttachmentLookup<'_>>,
        kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
    ) {
        self.tick_with_context(
            &[],
            entities,
            riding,
            &sunrise_mod_runtime::attachments::SharedCodecContext::empty(),
            viewers,
            attachments,
            kind,
        );
    }

    /// [`Self::tick`] with the players' rows apart and `codec_context` for initial attachment sync.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with_context(
        &mut self,
        guests: &[EntityState],
        world_entities: &[EntityState],
        riding: &dyn RidingLookup,
        codec_context: &sunrise_mod_runtime::attachments::SharedCodecContext,
        viewers: &mut [Viewer],
        attachments: Option<&InitialAttachmentLookup<'_>>,
        kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
    ) {
        let rows = Rows {
            guests,
            world: world_entities,
        };
        let mut order = self.standalone_order.take().unwrap_or_default();
        let mut stream = std::mem::take(&mut self.standalone_stream);
        let mut viewer_meta = std::mem::take(&mut self.standalone_viewer_meta);
        fill_standalone_viewer_meta(viewers, &mut viewer_meta);
        let rest = LevelAtRest::assert_at_rest(0).expect("standalone tracker at rest");
        self.sync_standalone_transitions(
            &mut order,
            &mut stream,
            &rest,
            rows,
            riding,
            viewers,
            &viewer_meta,
            kind,
        );
        self.run_k9_pass(
            &mut order,
            &mut stream,
            &rest,
            None,
            rows,
            riding,
            codec_context,
            viewers,
            &viewer_meta,
            attachments,
        );
        self.standalone_order = Some(order);
        self.standalone_stream = stream;
        self.standalone_viewer_meta = viewer_meta;
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_standalone_transitions(
        &mut self,
        order: &mut TrackOrder<PlayerBody>,
        stream: &mut Vec<TrackOutput>,
        rest: &LevelAtRest,
        rows: Rows<'_>,
        riding: &dyn RidingLookup,
        viewers: &[Viewer],
        viewer_meta: &[(ConnIncarnation, ViewerCaps)],
        mut kind: impl FnMut(EntityTypeKey, Option<&str>) -> Option<i32>,
    ) {
        self.standalone_present.clear();
        let mut view = TrackingView::at_rest(order, rest, stream);
        for e in rows.iter() {
            let id = e.id as u32;
            self.standalone_present.insert(id);
            if !view.order().contains(id) {
                let delivery = if e.kind == entity_types::PLAYER {
                    viewers
                        .iter()
                        .zip(viewer_meta)
                        .find_map(|(v, &(conn, _))| {
                            (v.sources.is_none() && v.entity_id == e.id)
                                .then_some(Delivery::TrackersAndSelf(conn))
                        })
                        .unwrap_or(Delivery::Trackers)
                } else {
                    Delivery::Trackers
                };
                self.admit_k9(
                    &mut view,
                    TrackKey::Entity(TrackTag { id }),
                    delivery,
                    e,
                    riding,
                    Audience::new(),
                    &mut kind,
                );
            }
        }
        self.gone.clear();
        for (id, _) in view.order().iter() {
            if !self.standalone_present.contains(&id) {
                self.gone.push(id);
            }
        }
        let mut retired_idx = 0;
        while retired_idx < self.gone.len() {
            let id = self.gone[retired_idx];
            retired_idx += 1;
            self.retire_k9(&mut view, id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::lan) fn run_k9_pass(
        &mut self,
        order: &mut TrackOrder<PlayerBody>,
        stream: &mut Vec<TrackOutput>,
        rest: &LevelAtRest,
        store_read: Option<&StoreTrackRead<'_>>,
        rows: Rows<'_>,
        riding: &dyn RidingLookup,
        codec_context: &sunrise_mod_runtime::attachments::SharedCodecContext,
        viewers: &mut [Viewer],
        viewer_meta: &[(ConnIncarnation, ViewerCaps)],
        attachments: Option<&InitialAttachmentLookup<'_>>,
    ) {
        let mut laps = crate::spans::laps();
        self.tick = self.tick.wrapping_add(1);
        let now = self.tick;
        self.probes.clear();
        self.chunks.clear();
        self.chunk_index.clear();
        for members in &mut self.chunk_members {
            members.clear();
        }
        self.moved.clear();
        self.is_moved.clear();
        self.section_changed.clear();
        self.first_pass.clear();
        self.eligible.clear();
        self.leash_changed.clear();
        self.drained_dirty.clear();
        self.row_acks.clear();
        if !self.pending_equipment.is_empty() {
            // ORDER-FREE: each entry updates only its own tracked row.
            self.pending_equipment.retain(|&id, items| {
                if let Some(row) = order.get_mut(id) {
                    merge_equipment_slots(&mut row.aux.equipment, items);
                    false
                } else {
                    true
                }
            });
        }
        for (v, &(conn, _)) in viewers.iter_mut().zip(viewer_meta) {
            if v.tracker.k9_cleared {
                self.unpair_scratch.clear();
                for (id, row) in order.iter() {
                    if row.seen_by().contains(conn) {
                        self.unpair_scratch.push(id);
                    }
                }
                let mut view = TrackingView::at_rest(order, rest, stream);
                for &id in &self.unpair_scratch {
                    view.remove_viewer(id, conn);
                }
                v.tracker.k9_cleared = false;
                v.tracker.k9_forgotten.clear();
            } else if !v.tracker.k9_forgotten.is_empty() {
                let mut view = TrackingView::at_rest(order, rest, stream);
                for id in v.tracker.k9_forgotten.drain(..) {
                    view.remove_viewer(id, conn);
                }
            }
        }
        let mut chunk_run: Option<((i32, i32), u32)> = None;
        for (input, e) in rows.iter().enumerate() {
            let key = e.id as u32;
            let Some(row) = order.get_mut(key) else {
                continue;
            };
            let index = self.probes.len();
            let first_pass = row.aux.seen == 0;
            row.aux.seen = now;
            row.aux.index = index;
            let section_key = section_pack(e.position);
            let section_changed = row.last_section != section_key;
            if section_changed {
                row.last_section = section_key;
            }
            let recheck = first_pass
                || section_changed
                || e.spectator != row.aux.spectator
                || e.watching != row.aux.watching
                || e.hidden != row.aux.hidden;
            if recheck {
                row.aux.spectator = e.spectator;
                row.aux.watching = e.watching;
                row.aux.hidden = e.hidden;
                self.moved.push(index);
            }
            self.is_moved.push(recheck);
            self.section_changed.push(section_changed);
            self.first_pass.push(first_pass);
            self.eligible
                .push(section_changed || e.sync.contains(SyncBits::NEEDS) || !e.idle);
            self.leash_changed.push(e.leash != row.aux.leash);
            let range = row.aux.range;
            let at = (
                (e.position[0].floor() as i32) >> 4,
                (e.position[2].floor() as i32) >> 4,
            );
            let chunk = match chunk_run {
                Some((last, chunk)) if last == at => chunk,
                _ => {
                    let next = self.chunks.len() as u32;
                    let chunk = *self.chunk_index.entry(at).or_insert(next);
                    if chunk == next {
                        self.chunks.push(at);
                        if self.chunk_members.len() == chunk as usize {
                            self.chunk_members.push(Vec::new());
                        }
                    }
                    chunk_run = Some((at, chunk));
                    chunk
                }
            };
            self.chunk_members[chunk as usize].push(index as u32);
            self.probes.push(Probe {
                x: e.position[0],
                z: e.position[2],
                id: e.id,
                range: scaled_range(range, self.range_percent),
                chunk,
                input: input as u32,
                spectator: e.spectator,
                watching: e.watching,
                hidden: e.hidden,
                general: e.general.is_some(),
            });
        }
        let mut pending = std::mem::take(&mut self.pending_passengers);
        let mut seats = SmallVec::new();
        // Each vehicle takes its widest indirect passenger's range into its own probe.
        for index in 0..self.probes.len() {
            riding.passengers(self.probes[index].id, &mut seats);
            if seats.is_empty() {
                continue;
            }
            let Some(own) = order.get(self.probes[index].id as u32) else {
                continue;
            };
            let mut range = own.aux.range;
            pending.clear();
            pending.extend_from_slice(&seats);
            while let Some(id) = pending.pop() {
                if let Some(row) = order.get(id as u32).filter(|r| r.aux.seen == now) {
                    range = range.max(row.aux.range);
                }
                riding.passengers(id, &mut seats);
                pending.extend_from_slice(&seats);
            }
            self.probes[index].range = scaled_range(range, self.range_percent);
        }
        self.pending_passengers = pending;
        laps.lap("lan_track_index");
        self.pairs.clear();
        self.pairs.resize(self.probes.len(), false);
        let mut flags = std::mem::take(&mut self.flags);
        flags.resize_with(viewers.len(), Vec::new);
        let mut starts = std::mem::take(&mut self.starts);
        starts.resize_with(viewers.len(), Vec::new);
        let mut stops = std::mem::take(&mut self.stops);
        stops.resize_with(viewers.len(), Vec::new);
        let mut helds = std::mem::take(&mut self.held);
        helds.resize_with(viewers.len(), Vec::new);
        {
            let mut players: Vec<(
                &Viewer,
                ConnIncarnation,
                &mut Vec<u8>,
                &mut Vec<usize>,
                &mut Vec<u32>,
                &mut Vec<u8>,
            )> = viewers
                .iter()
                .zip(viewer_meta.iter().map(|&(conn, _)| conn))
                .zip(&mut flags)
                .zip(&mut starts)
                .zip(&mut stops)
                .zip(&mut helds)
                .map(|(((((viewer, conn), flags), starts), stops), held)| {
                    (viewer, conn, flags, starts, stops, held)
                })
                .collect();
            let (probes, chunks, members, is_moved, moved, order_ref) = (
                &self.probes,
                &self.chunks,
                &self.chunk_members,
                &self.is_moved,
                &self.moved,
                &*order,
            );
            crate::parallel::par_chunks_mut(&mut players, 16, |players| {
                for (v, v_conn, flags, starts, stops, held) in players {
                    let v_conn = *v_conn;
                    flags.clear();
                    starts.clear();
                    stops.clear();
                    held.clear();
                    held.resize(chunks.len(), 0);
                    let (chunks, held) = (&**chunks, held.as_mut_slice());
                    let mut kept = 0;
                    let room = sunrise_protocol::viewed_levels::MAX_ENTITIES;
                    let all = v.moved
                        || order_ref
                            .get(v.entity_id as u32)
                            .is_none_or(|r| r.aux.seen != now || is_moved[r.aux.index]);
                    if all {
                        flags.resize(probes.len(), 0);
                        let reach = v.view_distance + 1;
                        let (vx, vz) = (
                            (v.position[0].floor() as i32) >> 4,
                            (v.position[2].floor() as i32) >> 4,
                        );
                        // ORDER-FREE: the chunk list is a slice and each member sets only its own flag.
                        for (&(cx, cz), members) in chunks.iter().zip(members) {
                            if v.sources.is_none()
                                && ((cx - vx).abs() > reach || (cz - vz).abs() > reach)
                                && !super::viewed_levels::view::covers(v.far, cx, cz)
                            {
                                continue;
                            }
                            for &index in members {
                                let index = index as usize;
                                let p = &probes[index];
                                if p.id == v.entity_id || !sees(v, p, chunks, held) {
                                    continue;
                                }
                                let row_tracks = order_ref
                                    .get(p.id as u32)
                                    .is_some_and(|r| r.seen_by().contains(v_conn));
                                if row_tracks {
                                    flags[index] = SEES | TRACKS;
                                    kept += 1;
                                } else if v.sources.is_none() || starts.len() + kept < room {
                                    flags[index] = SEES;
                                    starts.push(index);
                                }
                            }
                        }
                    } else if v.tracker.seen.len() * 4 > probes.len() {
                        flags.reserve(probes.len());
                        for (index, (p, &entity_moved)) in probes.iter().zip(is_moved).enumerate() {
                            let tracks = order_ref
                                .get(p.id as u32)
                                .is_some_and(|r| r.seen_by().contains(v_conn));
                            let flag = if p.id == v.entity_id
                                || (entity_moved && !sees(v, p, chunks, held))
                            {
                                0
                            } else if tracks {
                                kept += 1;
                                SEES | TRACKS
                            } else if entity_moved {
                                starts.push(index);
                                SEES
                            } else {
                                0
                            };
                            flags.push(flag);
                        }
                    } else {
                        flags.resize(probes.len(), 0);
                        // ORDER-FREE: each tracked entity sets only its own flag.
                        for id in v.tracker.seen.keys() {
                            if let Some(r) = order_ref
                                .get(*id as u32)
                                .filter(|r| r.aux.seen == now && r.seen_by().contains(v_conn))
                            {
                                flags[r.aux.index] = SEES | TRACKS;
                                kept += 1;
                            }
                        }
                        for &index in moved {
                            let p = &probes[index];
                            let tracks = flags[index] & TRACKS != 0;
                            if p.id != v.entity_id && sees(v, p, chunks, held) {
                                if !tracks {
                                    flags[index] = SEES;
                                    starts.push(index);
                                }
                            } else if tracks {
                                flags[index] = 0;
                                kept -= 1;
                            }
                        }
                    }
                    if kept != v.tracker.seen.len() {
                        // ORDER-FREE: removals coalesce into one RemoveEntities packet per viewer.
                        for &id in v.tracker.seen.keys() {
                            if let Some(r) = order_ref
                                .get(id as u32)
                                .filter(|r| r.seen_by().contains(v_conn))
                            {
                                let still_tracked =
                                    r.aux.seen == now && flags[r.aux.index] & TRACKS != 0;
                                if !still_tracked {
                                    stops.push(id as u32);
                                }
                            }
                        }
                    }
                    if v.sources.is_some() {
                        let room = room.saturating_sub(kept);
                        for &index in starts.iter().skip(room) {
                            flags[index] = 0;
                        }
                        starts.truncate(room);
                    }
                }
            });
        }
        for (viewer_stops, &(conn, _)) in stops.iter().zip(viewer_meta) {
            if viewer_stops.is_empty() {
                continue;
            }
            let mut view = TrackingView::at_rest(order, rest, stream);
            for &id in viewer_stops {
                view.remove_viewer(id, conn);
            }
        }
        self.flags = flags;
        self.held = helds;
        for viewer_starts in &starts {
            for &index in viewer_starts {
                self.pairs[index] = true;
            }
        }
        self.starts = starts;
        self.stops = stops;
        let mut active = std::mem::take(&mut self.active);
        active.clear();
        let (eligible, pairs, leash_changed) = (&self.eligible, &self.pairs, &self.leash_changed);
        active.extend(
            order
                .iter()
                .filter(|(_, row)| {
                    row.aux.seen == now
                        && (eligible[row.aux.index]
                            || pairs[row.aux.index]
                            || leash_changed[row.aux.index])
                })
                .map(|(_, row)| row.aux.index),
        );
        laps.lap("lan_track_visibility");
        for &index in &active {
            let e = rows.get(self.probes[index].input as usize);
            let id = e.id as u32;
            let Some(row) = order.get_mut(id) else {
                continue;
            };
            let self_caps = if e.kind == entity_types::PLAYER {
                viewers
                    .iter()
                    .zip(viewer_meta)
                    .find_map(|(v, &(conn, caps))| {
                        (v.sources.is_none() && v.entity_id == e.id).then_some((conn, caps))
                    })
                    .map(|(conn, caps)| {
                        let target = Delivery::TrackersAndSelf(conn);
                        if row.delivery != target {
                            row.delivery = target;
                        }
                        caps
                    })
            } else {
                None
            };
            let pair_new_viewers = |row: &mut TrackedRow<PlayerBody>,
                                    stream: &mut Vec<TrackOutput>,
                                    pairs: bool,
                                    flags: &[Vec<u8>]| {
                if !pairs {
                    return;
                }
                let Some(kind) = row.aux.kind else {
                    return;
                };
                if kind == Kind::General {
                    row.aux.general_rotation = Some([e.yaw, e.pitch]);
                }
                let source = StateSource { state: e, riding };
                let mut cached_inputs: Option<Option<Arc<PairingInputs>>> = None;
                for ((v, v_flags), &(conn, caps)) in viewers.iter().zip(flags).zip(viewer_meta) {
                    let f = v_flags[index];
                    if f & TRACKS != 0 || f & SEES == 0 || !v.pairs_with(kind) {
                        continue;
                    }
                    let inputs = match &cached_inputs {
                        Some(built) => built.as_ref().map(Arc::clone),
                        None => {
                            let built = build_pairing_inputs(row, e, &source);
                            let out = built.as_ref().map(Arc::clone);
                            cached_inputs = Some(built);
                            out
                        }
                    };
                    let Some(inputs) = inputs else {
                        continue;
                    };
                    if row.seen_by().contains(conn) {
                        row.remove_viewer_at_rest(rest, conn, stream);
                    }
                    row.add_viewer_at_rest(rest, conn, caps, inputs, stream);
                }
            };
            let is_eligible = self.eligible[index];
            let run_changes = |row: &mut TrackedRow<PlayerBody>,
                               stream: &mut Vec<TrackOutput>,
                               drained_dirty: &mut Vec<i32>,
                               row_acks: &mut Vec<RowAck>| {
                if !is_eligible {
                    emit_k9_leash(row, e, stream);
                    return;
                }
                let (sync, drained_data, drained_attributes, drained_cart_steps) =
                    emit_k9_changes(row, e, riding, rest, self_caps, store_read, stream);
                if drained_data {
                    drained_dirty.push(e.id);
                }
                if !sync.is_empty() || drained_data || drained_attributes || drained_cart_steps {
                    let player_body = match row.key {
                        TrackKey::Player(player) => Some(player.body),
                        TrackKey::Entity(_) => None,
                    };
                    row_acks.push(RowAck {
                        id,
                        key: row.aux.admitted_key.or(e.key),
                        player_body,
                        sync,
                        drained_data,
                        drained_attributes,
                        drained_cart_steps,
                    });
                }
            };
            if self.first_pass[index] || self.section_changed[index] {
                pair_new_viewers(row, stream, self.pairs[index], &self.flags);
                run_changes(row, stream, &mut self.drained_dirty, &mut self.row_acks);
            } else {
                run_changes(row, stream, &mut self.drained_dirty, &mut self.row_acks);
                pair_new_viewers(row, stream, self.pairs[index], &self.flags);
            }
        }
        self.active = active;
        self.deliver_outputs_to_viewers(
            stream,
            rows,
            codec_context,
            viewers,
            viewer_meta,
            attachments,
        );
        laps.lap("lan_track_diff_encode_fanout");
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::lan) fn deliver_outputs_to_viewers(
        &mut self,
        stream: &mut Vec<TrackOutput>,
        rows: Rows<'_>,
        codec_context: &sunrise_mod_runtime::attachments::SharedCodecContext,
        viewers: &mut [Viewer],
        viewer_meta: &[(ConnIncarnation, ViewerCaps)],
        attachments: Option<&InitialAttachmentLookup<'_>>,
    ) {
        if stream.is_empty() {
            return;
        }
        self.deliver_index.clear();
        for (idx, &(conn, _)) in viewer_meta.iter().enumerate() {
            self.deliver_index.insert(conn, idx);
        }
        self.unpair_pending.resize_with(viewers.len(), Vec::new);
        for pending in &mut self.unpair_pending {
            pending.clear();
        }
        let want_attachments = attachments.is_some()
            && viewers.iter().any(|v| v.attachment_sender.is_some())
            && stream.iter().any(|o| matches!(o, TrackOutput::Pair { .. }));
        let project =
            want_attachments.then(|| capture_attachment_projection(codec_context.clone(), true));
        if want_attachments {
            self.pair_input_lookup.clear();
            for (input, e) in rows.iter().enumerate() {
                self.pair_input_lookup.insert(e.id as u32, input);
            }
        }
        let mut delimiter_cache: Option<super::Body> = None;
        for output in stream.drain(..) {
            match &output {
                TrackOutput::Unpair { id, to } => {
                    for &(conn, _) in to.iter() {
                        let Some(&v_idx) = self.deliver_index.get(&conn) else {
                            continue;
                        };
                        if viewers[v_idx].tracker.record_unpair(*id as i32, None) {
                            self.unpair_pending[v_idx].push(*id as i32);
                        }
                    }
                }
                TrackOutput::Pair { id, to, inputs } => {
                    let id = *id;
                    let split = output.needs_capability_split();
                    let mut sunrise_bodies: Option<SmallVec<[super::Body; 8]>> = None;
                    let mut vanilla_bodies: Option<SmallVec<[super::Body; 8]>> = None;
                    let mut attachment_prepared: Option<
                        Option<((AttachmentHolder, u64), Option<EncodedAttachmentSnapshot>)>,
                    > = None;
                    let tracked = Arc::clone(&inputs.tracked);
                    for &(conn, caps) in to.iter() {
                        let Some(&v_idx) = self.deliver_index.get(&conn) else {
                            continue;
                        };
                        flush_pending_unpairs(v_idx, viewers, &mut self.unpair_pending);
                        let bodies = if !split || caps.sunrise_mod_particles {
                            sunrise_bodies.get_or_insert_with(|| {
                                let eff = if split { ViewerCaps::SUNRISE } else { caps };
                                encode_pair_for_caps(id, &output, eff)
                                    .into_iter()
                                    .map(super::Body::shared)
                                    .collect()
                            })
                        } else {
                            vanilla_bodies.get_or_insert_with(|| {
                                encode_pair_for_caps(id, &output, ViewerCaps::VANILLA)
                                    .into_iter()
                                    .map(super::Body::shared)
                                    .collect()
                            })
                        };
                        if bodies.is_empty() {
                            continue;
                        }
                        let v = &mut viewers[v_idx];
                        let mut attachment_sync_from = None;
                        let prepared_sync = v.attachment_sender.as_ref().and_then(|sender| {
                            let entry = attachment_prepared.get_or_insert_with(|| {
                                let project = project.as_ref()?;
                                let &input = self.pair_input_lookup.get(&id)?;
                                let entity = rows.get(input);
                                let holder = if entity.kind == entity_types::PLAYER {
                                    AttachmentHolder::Player(entity.uuid)
                                } else {
                                    AttachmentHolder::Entity(entity.id as u32)
                                };
                                let from =
                                    sunrise_mod_runtime::attachments::attachment_sync_watermark();
                                Some((
                                    (holder, from),
                                    encode_initial_attachment_snapshot(
                                        entity,
                                        attachments,
                                        project,
                                    ),
                                ))
                            });
                            let (from, snapshot) = entry.as_ref()?;
                            attachment_sync_from = Some(*from);
                            prepare_pairing_attachment_sync(sender, snapshot.as_ref()?)
                        });
                        let delimiter = delimiter_cache.get_or_insert_with(bundle_delimiter);
                        v.out.push(delimiter.clone());
                        v.out.extend(bodies.iter().cloned());
                        if let Some(sync) = prepared_sync {
                            v.out.push(sync);
                        }
                        v.out.push(delimiter.clone());
                        let at = v.out.len();
                        v.tracker.record_pair(
                            id as i32,
                            Arc::clone(&tracked),
                            Some(at),
                            attachment_sync_from,
                        );
                    }
                }
                _ => {
                    let split = output.needs_capability_split();
                    let mut sunrise_bodies: Option<SmallVec<[super::Body; 8]>> = None;
                    let mut vanilla_bodies: Option<SmallVec<[super::Body; 8]>> = None;
                    for &(conn, caps) in output.audience().iter() {
                        let Some(&v_idx) = self.deliver_index.get(&conn) else {
                            continue;
                        };
                        flush_pending_unpairs(v_idx, viewers, &mut self.unpair_pending);
                        let bodies = if !split || caps.sunrise_mod_particles {
                            sunrise_bodies.get_or_insert_with(|| {
                                let eff = if split { ViewerCaps::SUNRISE } else { caps };
                                encode_output_for_caps(&output, eff)
                                    .into_iter()
                                    .map(super::Body::shared)
                                    .collect()
                            })
                        } else {
                            vanilla_bodies.get_or_insert_with(|| {
                                encode_output_for_caps(&output, ViewerCaps::VANILLA)
                                    .into_iter()
                                    .map(super::Body::shared)
                                    .collect()
                            })
                        };
                        viewers[v_idx].out.extend(bodies.iter().cloned());
                    }
                }
            }
        }
        for v_idx in 0..viewers.len() {
            flush_pending_unpairs(v_idx, viewers, &mut self.unpair_pending);
        }
    }
}

#[cfg(test)]
mod general_pair_tests;
#[cfg(test)]
mod late_pair_tests;

#[cfg(test)]
#[path = "entity/send_bench.rs"]
mod send_bench;

#[cfg(test)]
pub(super) fn with_synced_tags(names: &'static [&'static str], run: impl FnOnce()) {
    with_synced_tags_codec(
        names,
        mod_api::AttachmentSyncCodec {
            encode: |value, _, _| Ok(Some(value.clone())),
            decode: |value, _| Ok(value.clone()),
        },
        run,
    );
}

#[cfg(test)]
fn with_synced_tags_codec(
    names: &'static [&'static str],
    codec: mod_api::AttachmentSyncCodec<mod_api::Compound>,
    run: impl FnOnce(),
) {
    struct Declare(
        &'static [&'static str],
        mod_api::AttachmentSyncCodec<mod_api::Compound>,
    );
    #[mod_api::__subscriptions]
    impl mod_api::Hooks for Declare {
        fn register(
            &self,
            registrar: &mut dyn mod_api::Registrar,
            _: &mod_api::RegistrationContext,
        ) {
            for &name in self.0 {
                registrar
                    .register_attachment_type(
                        mod_api::AttachmentDescriptor::new(name, mod_api::Compound::default)
                            .sync(self.1),
                    )
                    .unwrap();
            }
        }
    }
    let mods: mod_api::Mods = vec![mod_api::ModEntry::new(
        "test",
        Box::new(Declare(names, codec)),
    )]
    .into();
    mod_platform::testing::with_mods(mods.clone(), || {
        mod_platform::__private::part_tests::install_parts_fixture(&mods).unwrap();
        run();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sunrise_protocol::entity_data::{Value, serializer};

    #[test]
    fn encode_rounds_ties_toward_positive_infinity() {
        assert_eq!(encode(-2.5 / 4096.0), -2);
        assert_eq!(encode(2.5 / 4096.0), 3);
    }

    fn state(x: f64) -> EntityState {
        EntityState {
            id: 7,
            uuid: 1,
            kind: entity_types::ZOMBIE,
            position: [x, 64.0, 0.0],
            on_ground: true,
            ..EntityState::default()
        }
    }

    fn float_entry(index: u8, value: f32) -> DataEntry {
        DataEntry {
            index,
            serializer: serializer::FLOAT,
            value: Value::Float(value),
        }
    }

    fn int_entry(index: u8, value: i32) -> DataEntry {
        DataEntry {
            index,
            serializer: serializer::INT,
            value: Value::Int(value),
        }
    }

    #[test]
    fn states_are_written_over_last_ticks_in_place() {
        let mut states = States::default();
        let e = states.add(1, 1, entity_types::ZOMBIE);
        e.position = [1.0, 2.0, 3.0];
        e.dirty_meta.push(float_entry(9, 20.0));
        e.equipment.push((0, None));
        let dirty = e.dirty_meta.as_ptr();
        states.push(state(2.0));
        states.clear();
        let e = states.add(3, 3, entity_types::HUSK);
        let fresh = EntityState {
            id: 3,
            uuid: 3,
            kind: entity_types::HUSK,
            ..EntityState::default()
        };
        assert_eq!(*e, fresh);
        assert_eq!(e.dirty_meta.as_ptr(), dirty);
        assert_eq!(states.as_slice(), std::slice::from_ref(&fresh));
        let custom = states.add_custom(4, 4, entity_types::MARKER, "test:thing");
        assert_eq!(custom.custom_kind.as_deref(), Some("test:thing"));
    }

    fn decode_bytes(bytes: &[u8]) -> play::Clientbound {
        let mut r = sunrise_protocol::buf::Reader::new(bytes);
        let id = r.varint().unwrap();
        play::Clientbound::decode(id, r.rest()).unwrap()
    }

    fn added(e: &EntityState) -> TrackedRow<PlayerBody> {
        let key = TrackKey::Entity(TrackTag { id: e.id as u32 });
        let riding = Riding::default();
        let mut source = StateSource {
            state: e,
            riding: &riding,
        };
        let mut row = build_row(key, Delivery::Trackers, &mut source, |_, _| Some(100)).unwrap();
        let rest = LevelAtRest::assert_at_rest(0).expect("test at rest");
        let viewer = ConnIncarnation::from_u64(1).unwrap();
        let inputs = build_pairing_inputs(&row, e, &source).unwrap();
        let mut discard = Vec::new();
        row.add_viewer_at_rest(&rest, viewer, ViewerCaps::SUNRISE, inputs, &mut discard);
        row
    }

    fn pairing_packets(row: &TrackedRow<PlayerBody>, e: &EntityState) -> Vec<play::Clientbound> {
        let riding = Riding::default();
        let source = StateSource {
            state: e,
            riding: &riding,
        };
        let inputs = build_pairing_inputs(row, e, &source).unwrap();
        let output = TrackOutput::Pair {
            id: row.key.id(),
            to: Audience::single(ConnIncarnation::from_u64(1).unwrap(), ViewerCaps::SUNRISE),
            inputs,
        };
        encode_pair_for_caps(row.key.id(), &output, ViewerCaps::SUNRISE)
            .into_iter()
            .map(|bytes| decode_bytes(&bytes))
            .collect()
    }

    fn changes(row: &mut TrackedRow<PlayerBody>, e: &EntityState) -> Vec<play::Clientbound> {
        let rest = LevelAtRest::assert_at_rest(0).expect("test at rest");
        let mut stream = Vec::new();
        emit_k9_changes(row, e, &Riding::default(), &rest, None, None, &mut stream);
        stream
            .iter()
            .flat_map(|output| encode_output_for_caps(output, ViewerCaps::SUNRISE))
            .map(|bytes| decode_bytes(&bytes))
            .collect()
    }

    fn data_packets(out: &[play::Clientbound]) -> Vec<&SetEntityData> {
        out.iter()
            .filter_map(|p| match p {
                play::Clientbound::SetEntityData(d) => Some(d),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn moves_go_out_every_update_interval() {
        let mut s = added(&state(0.0));
        let spawn = pairing_packets(&s, &state(0.0));
        assert!(matches!(spawn[..], [play::Clientbound::AddEntity(_)]));
        assert!(matches!(
            changes(&mut s, &state(0.0))[..],
            [play::Clientbound::MoveEntityPos(_)]
        ));
        assert!(changes(&mut s, &state(0.5)).is_empty());
        assert!(changes(&mut s, &state(0.5)).is_empty());
        assert!(matches!(
            changes(&mut s, &state(0.5))[..],
            [play::Clientbound::MoveEntityPos(_)]
        ));
        for _ in 0..2 {
            changes(&mut s, &state(40.0));
        }
        let jump = changes(&mut s, &state(40.0));
        assert!(matches!(jump[0], play::Clientbound::EntityPositionSync(_)));
    }

    #[test]
    fn a_knocked_back_mob_is_sent_at_once() {
        let mut s = added(&state(0.0));
        changes(&mut s, &state(0.0));
        let mut knocked = state(0.3);
        knocked.velocity = [0.2, 0.3, 0.0];
        knocked.sync = SyncBits::NEEDS;
        let out = changes(&mut s, &knocked);
        assert!(
            matches!(
                out[..],
                [
                    play::Clientbound::SetEntityMotion(_),
                    play::Clientbound::MoveEntityPos(_)
                ]
            ),
            "{out:?}"
        );
    }

    #[test]
    fn a_projectile_marked_hurt_sends_its_motion_after_its_update() {
        let mut e = state(0.0);
        e.kind = entity_types::SNOWBALL;
        let mut s = added(&e);
        changes(&mut s, &e);
        e.velocity = [0.0, -0.03, 0.0];
        e.sync = SyncBits::VELOCITY;
        let out = changes(&mut s, &e);
        assert!(
            matches!(&out[..], [play::Clientbound::SetEntityMotion(m)] if m.velocity == [0.0, -0.03, 0.0]),
            "{out:?}"
        );
        e.sync = SyncBits::EMPTY;
        assert!(changes(&mut s, &e).is_empty());
    }

    #[test]
    fn fireballs_bundle_their_motion_with_their_power() {
        let mut e = state(0.0);
        e.kind = entity_types::FIREBALL;
        e.on_ground = false;
        e.acceleration = Some(0.1);
        let mut s = added(&e);
        e.acceleration = Some(0.05);
        e.velocity = [0.0, 0.0, 0.5];
        let out = changes(&mut s, &e);
        assert!(matches!(
            out[..],
            [
                play::Clientbound::BundleDelimiter(_),
                play::Clientbound::SetEntityMotion(_),
                play::Clientbound::ProjectilePower(play::ProjectilePower { power, .. }),
                play::Clientbound::BundleDelimiter(_),
                play::Clientbound::MoveEntityPos(_),
            ] if power == 0.05
        ));
    }

    #[test]
    fn a_still_timeout_syncs_the_position_at_once() {
        let mut e = state(0.0);
        e.sync_when_precise = true;
        let mut s = added(&e);
        changes(&mut s, &e);
        e.precise = true;
        assert!(matches!(
            changes(&mut s, &e)[..],
            [play::Clientbound::EntityPositionSync(_)]
        ));
        assert!(changes(&mut s, &e).is_empty());
    }

    #[test]
    fn a_changed_attribute_modifier_is_sent_without_dirt() {
        let speed = |modifiers| AttributeSnapshot {
            attribute: 26,
            base: 0.23,
            modifiers,
        };
        let drinking = play::AttributeModifier {
            id: "minecraft:drinking".into(),
            amount: -0.25,
            operation: 0,
        };
        let mut e = state(0.0);
        e.attributes = vec![speed(Vec::new())];
        let mut s = added(&e);
        changes(&mut s, &e);
        e.attributes = vec![speed(vec![drinking])];
        for _ in 0..2 {
            assert!(changes(&mut s, &e).is_empty());
        }
        let out = changes(&mut s, &e);
        assert!(matches!(
            &out[..],
            [play::Clientbound::UpdateAttributes(p)] if p.values == e.attributes
        ));
    }

    #[test]
    fn arrows_send_position_and_rotation_every_update() {
        let mut e = state(0.0);
        e.kind = entity_types::ARROW;
        let mut s = added(&e);
        assert!(matches!(
            changes(&mut s, &e)[..],
            [play::Clientbound::MoveEntityPosRot(_)]
        ));
    }

    #[test]
    fn an_item_stopped_by_a_block_needs_full_precision() {
        let mut item = state(0.0);
        item.kind = entity_types::ITEM;
        item.position = [0.3, 64.0, 0.3];
        assert!(!full_precision_required(&item, [1, 0, 0]));
        item.vertical_collision = true;
        assert!(full_precision_required(&item, [1, 0, 0]));
        item.vertical_collision = false;
        item.horizontal_collision = true;
        assert!(full_precision_required(&item, [1, 0, 0]));
        item.position[2] = 0.5;
        assert!(!full_precision_required(&item, [1, 0, 0]));
        item.position[2] = 0.3;
        assert!(!full_precision_required(&item, [0, 9, 0]));
        item.kind = entity_types::ZOMBIE;
        assert!(!full_precision_required(&item, [1, 0, 0]));
    }

    #[test]
    fn precise_entities_sync_their_position() {
        let mut e = state(0.0);
        e.kind = entity_types::TNT;
        e.precise = true;
        let mut s = added(&e);
        assert!(matches!(
            changes(&mut s, &e)[..],
            [play::Clientbound::EntityPositionSync(_)]
        ));
    }

    #[test]
    fn dirty_data_refreshes_the_pairing_snapshot_and_attributes_send_on_their_own() {
        let speed = |base| AttributeSnapshot {
            attribute: 26,
            base,
            modifiers: Vec::new(),
        };
        let mut e = state(0.0);
        e.attributes = vec![speed(0.23)];
        let mut s = added(&e);
        changes(&mut s, &e);
        e.dirty_attributes = vec![speed(0.3)];
        for _ in 0..2 {
            assert!(changes(&mut s, &e).is_empty());
        }
        let out = changes(&mut s, &e);
        assert!(data_packets(&out).is_empty());
        assert!(matches!(
            &out[..],
            [play::Clientbound::UpdateAttributes(p)] if p.values == vec![speed(0.3)]
        ));
        e.dirty_attributes.clear();
        let health = float_entry(9, 5.0);
        e.dirty_meta = vec![health.clone()];
        e.pairing_meta = Some(PairingSnapshot::new(vec![health.clone()]));
        let out = changes(&mut s, &e);
        assert!(matches!(
            &out[..],
            [play::Clientbound::SetEntityData(d)] if d.values == vec![health.to_wire()]
        ));
        let spawn = pairing_packets(&s, &e);
        assert_eq!(data_packets(&spawn).len(), 1);
    }

    #[test]
    fn an_item_frame_sends_its_dirty_data_every_ten_ticks_once() {
        let mut e = state(0.0);
        e.kind = entity_types::ITEM_FRAME;
        let mut s = added(&e);
        e.dirty_meta = vec![int_entry(10, 3)];
        let out = changes(&mut s, &e);
        assert_eq!(data_packets(&out).len(), 1);
    }

    #[test]
    fn equipment_sends_only_the_changes() {
        let mut e = state(0.0);
        let mut s = added(&e);
        changes(&mut s, &e);
        e.equipment.push((0, Some(Stack::new(5, 1))));
        let out = changes(&mut s, &e);
        assert!(
            out.iter()
                .any(|p| matches!(p, play::Clientbound::SetEquipment(_)))
        );
        assert!(changes(&mut s, &e).is_empty());
        e.equipment.clear();
        let out = changes(&mut s, &e);
        let Some(play::Clientbound::SetEquipment(eq)) = out.first() else {
            panic!("expected equipment");
        };
        assert_eq!(eq.slots, vec![(0, None)]);
    }

    #[test]
    fn a_lead_tied_and_untied_reaches_the_clients() {
        let link = |out: &[play::Clientbound]| {
            out.iter().find_map(|p| match p {
                play::Clientbound::SetEntityLink(l) => Some((l.source, l.dest)),
                _ => None,
            })
        };
        let mut e = state(0.0);
        let mut s = added(&e);
        changes(&mut s, &e);
        e.leash = Some(7);
        assert_eq!(link(&changes(&mut s, &e)), Some((e.id, 7)));
        assert_eq!(link(&changes(&mut s, &e)), None);
        e.leash = None;
        assert_eq!(link(&changes(&mut s, &e)), Some((e.id, 0)));
    }

    struct Client {
        chunks: crate::fast_hash::FxHashSet<(i32, i32)>,
        tracker: Tracker,
        sent: Vec<super::super::Body>,
    }

    impl Client {
        fn new() -> Self {
            Self {
                chunks: (-4..4).flat_map(|x| (-4..4).map(move |z| (x, z))).collect(),
                tracker: Tracker::default(),
                sent: Vec::new(),
            }
        }

        fn tick(&mut self, level: &mut Entities, entities: &[EntityState]) {
            self.sent.clear();
            let mut viewers = [Viewer {
                entity_id: 1,
                spectator: false,
                permission: 0,
                sunrise: true,
                general_entity: true,
                attachment_sender: None,
                moved: false,
                position: [0.0, 64.0, 0.0],
                view_distance: 10,
                chunks: &self.chunks,
                sources: None,
                far: &[],
                tracker: &mut self.tracker,
                out: &mut self.sent,
            }];
            level.tick(entities, &Riding::default(), &mut viewers, None, |_, _| {
                Some(100)
            });
        }
    }

    #[test]
    fn a_client_loses_what_leaves_range_or_the_level() {
        let mut level = Entities::default();
        let mut c = Client::new();
        let mut e = state(0.0);
        c.tick(&mut level, std::slice::from_ref(&e));
        assert!(c.tracker.is_tracking(7));
        e.position[0] = 200.0;
        c.tick(&mut level, std::slice::from_ref(&e));
        assert!(!c.tracker.is_tracking(7));
        e.position[0] = 0.0;
        c.tick(&mut level, std::slice::from_ref(&e));
        c.tick(&mut level, &[]);
        assert!(!c.tracker.is_tracking(7));
        assert!(level.is_empty());
    }

    #[test]
    fn pairing_and_unpairing_are_kept_for_the_game() {
        let mut level = Entities::default();
        let mut c = Client::new();
        let zombie = state(0.0);
        c.tick(&mut level, std::slice::from_ref(&zombie));
        let events = c.tracker.take_events();
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(events[0].start && events[0].entity == 7);
        assert_eq!(&*events[0].tracked.kind, "minecraft:zombie");
        c.tick(&mut level, &[]);
        let events = c.tracker.take_events();
        assert!(
            matches!(&events[..], [e] if !e.start && e.entity == 7),
            "{events:?}"
        );
    }

    fn decode_body(body: &super::super::Body) -> play::Clientbound {
        let mut r = sunrise_protocol::buf::Reader::new(body);
        let id = r.varint().unwrap();
        play::Clientbound::decode(id, r.rest()).unwrap()
    }

    #[test]
    fn vanilla_projection_omits_empty_entity_data_packet() {
        let mod_particle = DataEntry {
            index: 10,
            serializer: serializer::PARTICLE,
            value: Value::Particle(sunrise_protocol::entity_data::Particle {
                id: sunrise_protocol::entity_data::MOD_PARTICLE_ID,
                data: Some(sunrise_protocol::entity_data::ParticleData::Mod {
                    name: "test:spark".into(),
                    options: Vec::new(),
                }),
            }),
        };
        let only_mod = TrackOutput::DirtyData {
            id: 7,
            to: Audience::new(),
            entries: vec![mod_particle.clone()],
        };
        assert_eq!(
            encode_output_for_caps(&only_mod, ViewerCaps::SUNRISE).len(),
            1
        );
        assert!(encode_output_for_caps(&only_mod, ViewerCaps::VANILLA).is_empty());

        let health = float_entry(9, 12.0);
        let mixed = TrackOutput::DirtyData {
            id: 7,
            to: Audience::new(),
            entries: vec![health.clone(), mod_particle],
        };
        assert_eq!(encode_output_for_caps(&mixed, ViewerCaps::SUNRISE).len(), 1);
        let vanilla = encode_output_for_caps(&mixed, ViewerCaps::VANILLA);
        assert_eq!(vanilla.len(), 1);
        assert!(matches!(
            decode_bytes(&vanilla[0]),
            play::Clientbound::SetEntityData(d) if d.id == 7 && d.values == vec![health.to_wire()]
        ));
    }

    #[test]
    fn drained_dirty_tracks_only_entities_that_ran_send_dirty() {
        let mut level = Entities::default();
        let mut c = Client::new();
        let mut zombie = state(0.0);
        zombie.dirty_meta = vec![float_entry(9, 10.0)];
        c.tick(&mut level, std::slice::from_ref(&zombie));
        assert_eq!(level.drained_dirty(), &[7]);
        assert!(matches!(
            level.take_row_acks().as_slice(),
            [ack] if ack.id == 7 && ack.drained_data && !ack.drained_attributes
        ));

        zombie.dirty_meta.clear();
        zombie.idle = true;
        zombie.leash = Some(1);
        c.tick(&mut level, std::slice::from_ref(&zombie));
        assert!(level.drained_dirty().is_empty());
        assert!(level.row_acks().is_empty());
        assert!(c.sent.iter().map(decode_body).any(
            |p| matches!(p, play::Clientbound::SetEntityLink(l) if l.source == 7 && l.dest == 1)
        ));

        zombie.dirty_meta = vec![float_entry(9, 10.0)];
        c.tick(&mut level, std::slice::from_ref(&zombie));
        assert!(level.drained_dirty().is_empty());
        assert!(level.row_acks().is_empty());

        zombie.sync = SyncBits::NEEDS;
        c.tick(&mut level, std::slice::from_ref(&zombie));
        assert_eq!(level.drained_dirty(), &[7]);
        assert_eq!(level.take_drained_dirty(), vec![7]);
        assert!(matches!(
            level.take_row_acks().as_slice(),
            [ack] if ack.id == 7 && ack.sync == SyncBits::NEEDS && ack.drained_data
        ));

        zombie.sync = SyncBits::EMPTY;
        zombie.idle = false;
        c.tick(&mut level, std::slice::from_ref(&zombie));
        assert_eq!(level.drained_dirty(), &[7]);
        assert_eq!(level.take_drained_dirty(), vec![7]);
        assert!(level.drained_dirty().is_empty());

        zombie.dirty_meta.clear();
        c.tick(&mut level, std::slice::from_ref(&zombie));
        assert!(level.drained_dirty().is_empty());
    }

    #[test]
    fn player_receives_own_dirty_data_and_buffered_attributes() {
        let speed = |base| AttributeSnapshot {
            attribute: 26,
            base,
            modifiers: Vec::new(),
        };
        let mut level = Entities::default();
        let chunks: crate::fast_hash::FxHashSet<(i32, i32)> =
            (-4..4).flat_map(|x| (-4..4).map(move |z| (x, z))).collect();
        let mut own_tracker = Tracker::default();
        let mut other_tracker = Tracker::default();
        let mut remote_tracker = Tracker::default();
        let sources: &[((i32, i32), i32)] = &[((0, 0), 4)];
        let mut player = EntityState {
            id: 1,
            uuid: 1,
            kind: entity_types::PLAYER,
            position: [0.0, 64.0, 0.0],
            on_ground: true,
            ..EntityState::default()
        };
        let mut step = |level: &mut Entities,
                        p: &EntityState|
         -> (
            Vec<play::Clientbound>,
            Vec<play::Clientbound>,
            Vec<play::Clientbound>,
        ) {
            let mut own_out = Vec::new();
            let mut other_out = Vec::new();
            let mut remote_out = Vec::new();
            let mut viewers = [
                Viewer {
                    entity_id: 1,
                    spectator: false,
                    permission: 0,
                    sunrise: true,
                    general_entity: true,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut own_tracker,
                    out: &mut own_out,
                },
                Viewer {
                    entity_id: 2,
                    spectator: false,
                    permission: 0,
                    sunrise: true,
                    general_entity: true,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut other_tracker,
                    out: &mut other_out,
                },
                Viewer {
                    entity_id: 1,
                    spectator: false,
                    permission: 0,
                    sunrise: true,
                    general_entity: true,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: Some(sources),
                    far: &[],
                    tracker: &mut remote_tracker,
                    out: &mut remote_out,
                },
            ];
            level.tick(
                std::slice::from_ref(p),
                &Riding::default(),
                &mut viewers,
                None,
                |_, _| Some(100),
            );
            (
                own_out.iter().map(decode_body).collect(),
                other_out.iter().map(decode_body).collect(),
                remote_out.iter().map(decode_body).collect(),
            )
        };

        let (own, _, remote) = step(&mut level, &player);
        assert!(own.is_empty());
        assert!(remote.is_empty());

        player.position[0] = 0.25;
        player.head_yaw = 45.0;
        let health = float_entry(9, 15.0);
        player.dirty_meta = vec![health.clone()];
        let (own, other, remote) = step(&mut level, &player);
        assert!(matches!(
            &own[..],
            [play::Clientbound::SetEntityData(d)] if d.id == 1 && d.values == vec![health.to_wire()]
        ));
        assert!(
            other
                .iter()
                .any(|p| matches!(p, play::Clientbound::SetEntityData(d) if d.id == 1))
        );
        assert!(
            other
                .iter()
                .any(|p| matches!(p, play::Clientbound::MoveEntityPos(_)))
        );
        assert!(remote.is_empty());
        assert_eq!(level.drained_dirty(), &[1]);

        player.dirty_meta.clear();
        let (own, other, _) = step(&mut level, &player);
        assert!(own.is_empty());
        assert!(other.is_empty());

        player.dirty_attributes = vec![speed(0.15)];
        let (own, other, _) = step(&mut level, &player);
        assert!(own.is_empty());
        assert!(other.is_empty());
        assert!(level.row_acks().is_empty());

        player.dirty_attributes = vec![speed(0.2)];
        let (own, other, remote) = step(&mut level, &player);
        assert!(matches!(
            &own[..],
            [play::Clientbound::UpdateAttributes(p)] if p.id == 1 && p.values == vec![speed(0.2)]
        ));
        assert!(matches!(
            &other[..],
            [play::Clientbound::UpdateAttributes(p)] if p.id == 1 && p.values == vec![speed(0.2)]
        ));
        assert!(remote.is_empty());
        assert!(matches!(
            level.take_row_acks().as_slice(),
            [ack] if ack.id == 1 && ack.drained_attributes && !ack.drained_data
        ));

        player.dirty_attributes.clear();
        player.velocity = [0.5, 0.25, 0.0];
        player.sync = SyncBits::VELOCITY;
        let (own, other, remote) = step(&mut level, &player);
        assert!(matches!(
            &own[..],
            [play::Clientbound::SetEntityMotion(m)] if m.id == 1 && m.velocity == [0.5, 0.25, 0.0]
        ));
        assert!(matches!(
            &other[..],
            [play::Clientbound::SetEntityMotion(m)] if m.id == 1 && m.velocity == [0.5, 0.25, 0.0]
        ));
        assert!(remote.is_empty());
        assert!(matches!(
            level.take_row_acks().as_slice(),
            [ack] if ack.id == 1 && ack.sync == SyncBits::VELOCITY
        ));
    }

    #[test]
    fn k9_admit_dirty_mixed_caps_and_retire_flow_through_track_order() {
        let mut level = Entities::default();
        let mut order: TrackOrder<PlayerBody> = TrackOrder::new();
        let mut stream: Vec<TrackOutput> = Vec::new();
        let rest = LevelAtRest::assert_at_rest(0).expect("at rest");
        let riding = Riding::default();
        let codec_context = sunrise_mod_runtime::attachments::SharedCodecContext::empty();
        let chunks: crate::fast_hash::FxHashSet<(i32, i32)> = [(0, 0)].into_iter().collect();
        let mut sunrise_tracker = Tracker::default();
        let mut vanilla_tracker = Tracker::default();
        let mut sunrise_out = Vec::new();
        let mut vanilla_out = Vec::new();
        let viewer_meta = [
            (ConnIncarnation::from_u64(10).unwrap(), ViewerCaps::SUNRISE),
            (ConnIncarnation::from_u64(20).unwrap(), ViewerCaps::VANILLA),
        ];
        let mut zombie = state(0.0);
        zombie.id = 42;
        zombie.uuid = 42;
        {
            let mut view = TrackingView::at_rest(&mut order, &rest, &mut stream);
            assert!(level.admit_k9(
                &mut view,
                TrackKey::Entity(TrackTag { id: 42 }),
                Delivery::Trackers,
                &zombie,
                &riding,
                Audience::new(),
                |_, _| Some(99),
            ));
        }
        assert!(order.contains(42));
        {
            let mut viewers = [
                Viewer {
                    entity_id: 1,
                    spectator: false,
                    permission: 0,
                    sunrise: true,
                    general_entity: true,
                    attachment_sender: None,
                    moved: true,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut sunrise_tracker,
                    out: &mut sunrise_out,
                },
                Viewer {
                    entity_id: 2,
                    spectator: false,
                    permission: 0,
                    sunrise: false,
                    general_entity: false,
                    attachment_sender: None,
                    moved: true,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut vanilla_tracker,
                    out: &mut vanilla_out,
                },
            ];
            level.run_k9_pass(
                &mut order,
                &mut stream,
                &rest,
                None,
                Rows {
                    guests: &[],
                    world: std::slice::from_ref(&zombie),
                },
                &riding,
                &codec_context,
                &mut viewers,
                &viewer_meta,
                None,
            );
        }
        assert!(sunrise_tracker.is_tracking(42));
        assert!(vanilla_tracker.is_tracking(42));
        assert_eq!(order.get(42).unwrap().seen_by().len(), 2);
        sunrise_out.clear();
        vanilla_out.clear();
        let mod_particle = DataEntry {
            index: 12,
            serializer: serializer::PARTICLE,
            value: Value::Particle(sunrise_protocol::entity_data::Particle {
                id: sunrise_protocol::entity_data::MOD_PARTICLE_ID,
                data: Some(sunrise_protocol::entity_data::ParticleData::Mod {
                    name: "test:spark".into(),
                    options: Vec::new(),
                }),
            }),
        };
        let health = float_entry(9, 15.0);
        zombie.dirty_meta = vec![mod_particle.clone(), health.clone()];
        zombie.pairing_meta = Some(PairingSnapshot::new(vec![mod_particle, health.clone()]));
        {
            let mut viewers = [
                Viewer {
                    entity_id: 1,
                    spectator: false,
                    permission: 0,
                    sunrise: true,
                    general_entity: true,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut sunrise_tracker,
                    out: &mut sunrise_out,
                },
                Viewer {
                    entity_id: 2,
                    spectator: false,
                    permission: 0,
                    sunrise: false,
                    general_entity: false,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut vanilla_tracker,
                    out: &mut vanilla_out,
                },
            ];
            level.run_k9_pass(
                &mut order,
                &mut stream,
                &rest,
                None,
                Rows {
                    guests: &[],
                    world: std::slice::from_ref(&zombie),
                },
                &riding,
                &codec_context,
                &mut viewers,
                &viewer_meta,
                None,
            );
        }
        let decode_all = |bodies: &[super::super::Body]| -> Vec<play::Clientbound> {
            bodies
                .iter()
                .map(|b| {
                    let mut r = sunrise_protocol::buf::Reader::new(b);
                    let id = r.varint().unwrap();
                    play::Clientbound::decode(id, r.rest()).unwrap()
                })
                .collect()
        };
        let sunrise_pkts = decode_all(&sunrise_out);
        let vanilla_pkts = decode_all(&vanilla_out);
        let sunrise_data = data_packets(&sunrise_pkts);
        let vanilla_data = data_packets(&vanilla_pkts);
        assert!(
            matches!(sunrise_data.as_slice(), [d] if d.id == 42 && d.values.len() == 2),
            "unexpected sunrise packets: {sunrise_pkts:?}"
        );
        assert!(
            matches!(vanilla_data.as_slice(), [d] if d.id == 42 && d.values == vec![health.to_wire()]),
            "unexpected vanilla packets: {vanilla_pkts:?}"
        );
        assert_eq!(level.drained_dirty(), &[42]);
        sunrise_out.clear();
        vanilla_out.clear();
        {
            let mut view = TrackingView::at_rest(&mut order, &rest, &mut stream);
            assert!(level.retire_k9(&mut view, 42));
        }
        assert!(!order.contains(42));
        assert_eq!(order.drain_retired().collect::<Vec<_>>(), vec![42]);
        {
            let mut viewers = [
                Viewer {
                    entity_id: 1,
                    spectator: false,
                    permission: 0,
                    sunrise: true,
                    general_entity: true,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut sunrise_tracker,
                    out: &mut sunrise_out,
                },
                Viewer {
                    entity_id: 2,
                    spectator: false,
                    permission: 0,
                    sunrise: false,
                    general_entity: false,
                    attachment_sender: None,
                    moved: false,
                    position: [0.0, 64.0, 0.0],
                    view_distance: 10,
                    chunks: &chunks,
                    sources: None,
                    far: &[],
                    tracker: &mut vanilla_tracker,
                    out: &mut vanilla_out,
                },
            ];
            level.deliver_outputs_to_viewers(
                &mut stream,
                Rows {
                    guests: &[],
                    world: &[],
                },
                &codec_context,
                &mut viewers,
                &viewer_meta,
                None,
            );
        }
        assert!(!sunrise_tracker.is_tracking(42));
        assert!(!vanilla_tracker.is_tracking(42));
        assert!(matches!(
            decode_all(&sunrise_out).as_slice(),
            [play::Clientbound::RemoveEntities(r)] if r.ids == [42]
        ));
        assert!(matches!(
            decode_all(&vanilla_out).as_slice(),
            [play::Clientbound::RemoveEntities(r)] if r.ids == [42]
        ));
    }

    #[test]
    fn retired_and_reused_id_delivers_captured_incarnation_without_map_lookup() {
        let mut level = Entities::default();
        let mut order: TrackOrder<PlayerBody> = TrackOrder::new();
        let mut stream: Vec<TrackOutput> = Vec::new();
        let rest = LevelAtRest::assert_at_rest(0).expect("at rest");
        let riding = Riding::default();
        let codec_context = sunrise_mod_runtime::attachments::SharedCodecContext::empty();
        let viewer_conn = ConnIncarnation::from_u64(10).unwrap();
        let audience = Audience::single(viewer_conn, ViewerCaps::SUNRISE);
        let first = EntityState {
            id: 50,
            uuid: 1001,
            kind: entity_types::MARKER,
            custom_kind: Some("mymod:first".into()),
            position: [1.5, 64.0, 2.5],
            yaw: 30.0,
            pitch: -15.0,
            general: Some(General {
                range: 8,
                interval: 3,
            }),
            ..EntityState::default()
        };
        let second = EntityState {
            id: 50,
            uuid: 2002,
            kind: entity_types::ZOMBIE,
            position: [4.5, 64.0, 5.5],
            ..EntityState::default()
        };
        {
            let mut view = TrackingView::at_rest(&mut order, &rest, &mut stream);
            assert!(level.admit_k9(
                &mut view,
                TrackKey::Entity(TrackTag { id: 50 }),
                Delivery::Trackers,
                &first,
                &riding,
                audience.clone(),
                |_, _| Some(99),
            ));
            assert!(level.retire_k9(&mut view, 50));
            assert!(level.admit_k9(
                &mut view,
                TrackKey::Entity(TrackTag { id: 50 }),
                Delivery::Trackers,
                &second,
                &riding,
                audience,
                |_, _| Some(99),
            ));
        }
        let chunks: crate::fast_hash::FxHashSet<(i32, i32)> = [(0, 0)].into_iter().collect();
        let mut tracker = Tracker::default();
        let mut out = Vec::new();
        let viewer_meta = [(viewer_conn, ViewerCaps::SUNRISE)];
        let mut viewers = [Viewer {
            entity_id: 1,
            spectator: false,
            permission: 0,
            sunrise: true,
            general_entity: true,
            attachment_sender: None,
            moved: false,
            position: [0.0, 64.0, 0.0],
            view_distance: 10,
            chunks: &chunks,
            sources: None,
            far: &[],
            tracker: &mut tracker,
            out: &mut out,
        }];
        level.deliver_outputs_to_viewers(
            &mut stream,
            Rows {
                guests: &[],
                world: &[],
            },
            &codec_context,
            &mut viewers,
            &viewer_meta,
            None,
        );
        let events = tracker.take_events();
        assert_eq!(events.len(), 3, "{events:?}");
        assert!(events[0].start && events[0].tracked.uuid == 1001);
        assert_eq!(&*events[0].tracked.kind, "mymod:first");
        assert!(!events[1].start && events[1].tracked.uuid == 1001);
        assert!(events[2].start && events[2].tracked.uuid == 2002);
        assert_eq!(&*events[2].tracked.kind, "minecraft:zombie");
        let packets: Vec<_> = out.iter().map(decode_body).collect();
        assert!(packets.iter().any(|p| matches!(
            p,
            play::Clientbound::CustomPayload(c)
                if c.channel == general_entity::CHANNEL
                    && matches!(
                        general_entity::decode(&c.data).unwrap(),
                        general_entity::Message::Spawn {
                            id: 50,
                            uuid: 1001,
                            rotation,
                            ..
                        } if rotation == [30.0, -15.0]
                    )
        )));
        assert!(
            packets.iter().any(
                |p| matches!(p, play::Clientbound::AddEntity(a) if a.id == 50 && a.uuid == 2002)
            )
        );
    }

    #[test]
    fn transient_order_seed_and_write_back_preserves_fastutil_order_and_excluded_rows() {
        let mut level = Entities::default();
        let mut prior: TrackOrder<PlayerBody> = TrackOrder::new();
        let mut stream: Vec<TrackOutput> = Vec::new();
        let rest = LevelAtRest::assert_at_rest(0).expect("at rest");
        let riding = Riding::default();
        {
            let mut view = TrackingView::at_rest(&mut prior, &rest, &mut stream);
            for id in [10i32, 20, 30] {
                let mut e = state(f64::from(id));
                e.id = id;
                e.uuid = id as u128;
                assert!(level.admit_k9(
                    &mut view,
                    TrackKey::Entity(TrackTag { id: id as u32 }),
                    Delivery::Trackers,
                    &e,
                    &riding,
                    Audience::new(),
                    |_, _| Some(100),
                ));
            }
        }
        let before_order: Vec<u32> = prior.iter().map(|(id, _)| id).collect();
        let conn = ConnIncarnation::from_u64(5).unwrap();
        let mut transient: TrackOrder<PlayerBody> = TrackOrder::new();
        let mut perm = Vec::new();
        seed_transient_order(
            &prior,
            &mut transient,
            false,
            |id| {
                (id == 20).then_some((
                    TrackKey::Entity(TrackTag { id }),
                    Delivery::TrackersAndSelf(conn),
                ))
            },
            |_| Audience::new(),
            &mut perm,
        );
        assert_eq!(perm, vec![20]);
        assert_eq!(transient.len(), 1);
        transient.get_mut(20).unwrap().clock.tick_count = 7;
        let mut added_state = state(40.0);
        added_state.id = 40;
        added_state.uuid = 40;
        {
            let mut view = TrackingView::at_rest(&mut transient, &rest, &mut stream);
            assert!(level.admit_k9(
                &mut view,
                TrackKey::Entity(TrackTag { id: 40 }),
                Delivery::Trackers,
                &added_state,
                &riding,
                Audience::new(),
                |_, _| Some(100),
            ));
        }
        write_back_transient_order(&mut prior, &mut transient, &perm);
        assert_eq!(prior.len(), 4);
        assert_eq!(prior.get(20).unwrap().clock.tick_count, 7);
        assert_eq!(
            prior.get(20).unwrap().delivery,
            Delivery::TrackersAndSelf(conn)
        );
        assert!(prior.contains(10) && prior.contains(30) && prior.contains(40));
        let kept_order: Vec<u32> = prior
            .iter()
            .map(|(id, _)| id)
            .filter(|id| *id != 40)
            .collect();
        assert_eq!(kept_order, before_order);
    }
}

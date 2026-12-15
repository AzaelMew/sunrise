// Included in mobs.rs: the snapshot retains its canonical mobs::Seen path.
/// A snapshot of another entity mobs can see this tick.
#[derive(Clone, Debug)]
pub struct Seen {
    /// Actual registry type, retained without copying its id string.
    pub kind: Arc<MobType>,
    pub in_water: bool,
    pub playing_dead: bool,
    pub last_damage: Option<Damage>,
    pub id: u32,
    pub species: Species,
    pub position: Vec3,
    pub bounds: Aabb,
    pub eye_y: f64,
    pub alive: bool,
    /// `Mob.removed`: the mob has left the level. A removed row is the tick
    /// view's authoritative "gone", unlike `alive` — a dead body still in the
    /// level (`alive` false, `removed` false) has to keep resolving.
    pub removed: bool,
    /// `Entity.isInvulnerable` (the ability flag or the temporary window,
    /// #916), which `asValidTarget` refuses a target by (#1175): a
    /// valid-target rule the tick's view asks.
    pub invulnerable: bool,
    pub baby: bool,
    pub in_love: bool,
    pub tame: bool,
    /// `AbstractHorse.isBred`: the `Bred` flag (`followMommy` reads it).
    pub bred: bool,
    /// A tamed animal's owner (`getOwner`).
    pub owner: Option<[i32; 4]>,
    /// `instanceof Enemy` (what the golems' target predicates test).
    pub hostile: bool,
    pub target: Option<Who>,
    pub health: f32,
    /// `LivingEntity.getMaxHealth`: the current maximum, an effect's
    /// modifier included (what `AbstractHorse.canParent` compares the health
    /// with).
    pub max_health: f32,
    pub variant: u8,
    /// A slime's or magma cube's size.
    pub size: i32,
    /// Dye colour (sheep).
    pub color: u8,
    /// A villager's claimed job site and bed.
    pub job: Option<[i32; 3]>,
    pub bed: Option<[i32; 3]>,
    pub yaw: f32,
    pub velocity: Vec3,
    /// `Entity.getKnownSpeed`: what it moved in its last tick.
    pub known_speed: Vec3,
    /// Who holds this mob's lead.
    pub leash: Option<leash::Holder>,
    /// A llama's caravan head (its id plus one, 0 when not in a caravan).
    pub caravan: u32,
    /// A schooling fish's leader and how many fish follow it.
    pub school: (Option<u32>, i32),
    /// The entity-section seat the store lists this mob at (`EntitySectionStorage` order).
    pub section: crate::store::section_index::SectionSeat,
    /// A wandering trader's despawn delay.
    pub delay: i32,
    /// `getLastHurtByMob` and its timestamp.
    pub hurt_by: Option<(Who, i32)>,
    /// `Entity.isInvisible`: the flag, or the invisibility effect.
    pub invisible: bool,
    /// What decides how visible it is to a mob that looks for it.
    pub cover: visibility::Cover,
    /// `PathfinderMob.isPanicking`: a running panic goal or the brain's
    /// `IS_PANICKING` memory.
    pub panicking: bool,
    /// A raider in an active raid.
    pub active_raid: bool,
    /// A copper golem's `openedChestPos` (`ContainerUser.hasContainerOpen`).
    pub opened_chest: Option<[i32; 3]>,
    /// `isPassenger`.
    pub passenger: bool,
    /// The vehicle it rides (`getVehicle`): a mob's or a boat's id.
    pub vehicle: Option<u32>,
    /// `LivingEntity.getHitbox`: the box, cut below the seat when riding.
    pub hitbox: Aabb,
    /// `isPushable` and pushed by others (`Entity.push(Entity)` moves it).
    pub pushable: bool,
    /// A sleeping villager, wandering trader or fox vetoes its own `push(Entity)`.
    pub sleeping: bool,
    /// A cold strider (`Strider.isSuffocating`).
    pub cold_strider: bool,
    /// `MobCategory` (`monster`, `creature`, ...).
    pub category: &'static str,
    /// A villager's `POTENTIAL_JOB_SITE` and `MEETING_POINT`.
    pub potential_job: Option<[i32; 3]>,
    pub meeting: Option<[i32; 3]>,
    /// A villager's vanilla profession projection, absent for unknown IDs.
    pub profession: Option<u8>,
    pub custom_profession: Option<Arc<str>>,
    /// A llama's strength or a horse's markings.
    pub secondary_variant: u8,
    /// A villager's experience.
    pub xp: i32,
    /// What other villagers read of a villager's state and brain.
    pub villager: Option<Arc<villager::Seen>>,
    /// `MAX_HEALTH`, `JUMP_STRENGTH` and `MOVEMENT_SPEED` base values (a
    /// horse's breeding stock).
    pub stats: [f64; 3],
    /// `Wolf.isInSittingPose`.
    pub sitting: bool,
    /// `Entity.isSilent`.
    pub silent: bool,
    /// `Cat.isLying` or `isRelaxStateOne`.
    pub lying: bool,
    /// Whether this mob carries a passenger or rides a vehicle.
    pub ridden: bool,
    pub is_vehicle: bool,
    /// `Attributes.KNOCKBACK_RESISTANCE`.
    pub knockback_resistance: f64,
    /// The active effects, without namespace (`slowness`, `poison`...).
    pub effects: Vec<&'static str>,
    /// A piglin's `HUNTED_RECENTLY` memory.
    pub hunted_recently: bool,
    /// A piglin's `HURT_BY` memory.
    pub hurt_recently: bool,
    /// `Hoglin.canBeHunted`: an adult hoglin without `CannotBeHunted`.
    pub huntable: bool,
    /// A happy ghast's `isOnStillTimeout` (a player on its back holds it).
    pub still: bool,
    /// Whether something rides this mob.
    pub carrying: bool,
}
impl Seen {
    /// An empty row of `kind` for `Mob::seen_into` to overwrite in full.
    fn blank(kind: Arc<MobType>) -> Self {
        let none_box = Aabb::new(Vec3::ZERO, Vec3::ZERO);
        Self {
            species: kind.species,
            kind,
            in_water: false,
            playing_dead: false,
            last_damage: None,
            id: 0,
            position: Vec3::ZERO,
            bounds: none_box,
            eye_y: 0.0,
            alive: false,
            removed: false,
            invulnerable: false,
            baby: false,
            in_love: false,
            tame: false,
            bred: false,
            owner: None,
            hostile: false,
            target: None,
            health: 0.0,
            max_health: 0.0,
            variant: 0,
            size: 0,
            color: 0,
            job: None,
            bed: None,
            yaw: 0.0,
            velocity: Vec3::ZERO,
            known_speed: Vec3::ZERO,
            leash: None,
            caravan: 0,
            school: (None, 0),
            section: crate::store::section_index::SectionSeat { section: 0, at: 0 },
            delay: 0,
            hurt_by: None,
            invisible: false,
            cover: visibility::Cover::default(),
            panicking: false,
            active_raid: false,
            opened_chest: None,
            passenger: false,
            vehicle: None,
            hitbox: none_box,
            pushable: false,
            sleeping: false,
            cold_strider: false,
            category: "misc",
            potential_job: None,
            meeting: None,
            profession: None,
            custom_profession: None,
            secondary_variant: 0,
            xp: 0,
            villager: None,
            stats: [0.0; 3],
            sitting: false,
            silent: false,
            lying: false,
            ridden: false,
            is_vehicle: false,
            knockback_resistance: 0.0,
            effects: Vec::new(),
            hunted_recently: false,
            hurt_recently: false,
            huntable: false,
            still: false,
            carrying: false,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn assert_same_projection(&self, expected: &Self) {
        let Self {
            kind,
            in_water,
            playing_dead,
            last_damage,
            id,
            species,
            position,
            bounds,
            eye_y,
            alive,
            removed,
            invulnerable,
            baby,
            in_love,
            tame,
            bred,
            owner,
            hostile,
            target,
            health,
            max_health,
            variant,
            size,
            color,
            job,
            bed,
            yaw,
            velocity,
            known_speed,
            leash,
            caravan,
            school,
            section,
            delay,
            hurt_by,
            invisible,
            cover,
            panicking,
            active_raid,
            opened_chest,
            passenger,
            vehicle,
            hitbox,
            pushable,
            sleeping,
            cold_strider,
            category,
            potential_job,
            meeting,
            profession,
            custom_profession,
            secondary_variant,
            xp,
            villager,
            stats,
            sitting,
            silent,
            lying,
            ridden,
            is_vehicle,
            knockback_resistance,
            effects,
            hunted_recently,
            hurt_recently,
            huntable,
            still,
            carrying,
        } = self;
        macro_rules! equal {
            ($($field:ident),* $(,)?) => {
                $(assert_eq!($field, &expected.$field, "{}", stringify!($field));)*
            };
        }
        macro_rules! bits {
            ($($field:ident),* $(,)?) => {
                $(assert_eq!($field.to_bits(), expected.$field.to_bits(), "{}", stringify!($field));)*
            };
        }
        equal!(
            in_water,
            playing_dead,
            id,
            species,
            alive,
            removed,
            invulnerable,
            baby,
            in_love,
            tame,
            bred,
            owner,
            hostile,
            target,
            variant,
            size,
            color,
            job,
            bed,
            leash,
            caravan,
            school,
            section,
            delay,
            hurt_by,
            invisible,
            panicking,
            active_raid,
            opened_chest,
            passenger,
            vehicle,
            pushable,
            sleeping,
            cold_strider,
            category,
            potential_job,
            meeting,
            profession,
            custom_profession,
            secondary_variant,
            xp,
            sitting,
            silent,
            lying,
            ridden,
            is_vehicle,
            effects,
            hunted_recently,
            hurt_recently,
            huntable,
            still,
            carrying
        );
        bits!(eye_y, health, max_health, yaw, knockback_resistance);
        assert!(Arc::ptr_eq(kind, &expected.kind), "kind");
        assert_eq!(
            stats.map(f64::to_bits),
            expected.stats.map(f64::to_bits),
            "stats"
        );
        let vector_bits = |value: Vec3| value.components().map(f64::to_bits);
        let box_bits = |value: Aabb| {
            [
                vector_bits(value.min_position()),
                vector_bits(value.max_position()),
            ]
        };
        assert_eq!(
            vector_bits(*position),
            vector_bits(expected.position),
            "position"
        );
        assert_eq!(
            vector_bits(*velocity),
            vector_bits(expected.velocity),
            "velocity"
        );
        assert_eq!(
            vector_bits(*known_speed),
            vector_bits(expected.known_speed),
            "known speed"
        );
        assert_eq!(box_bits(*bounds), box_bits(expected.bounds), "bounds");
        assert_eq!(box_bits(*hitbox), box_bits(expected.hitbox), "hitbox");
        assert_eq!(cover.head, expected.cover.head, "cover head");
        assert_eq!(
            cover.armor.to_bits(),
            expected.cover.armor.to_bits(),
            "cover armor"
        );
        let damage_bits = |Damage {
                               kind,
                               attacker,
                               from,
                               direct,
                               direct_on_fire,
                               attacker_species,
                           }| {
            (
                kind,
                attacker,
                from.map(|from| from.map(f64::to_bits)),
                direct,
                direct_on_fire,
                attacker_species,
            )
        };
        assert_eq!(
            last_damage.map(damage_bits),
            expected.last_damage.map(damage_bits),
            "last damage"
        );
        match (villager.as_deref(), expected.villager.as_deref()) {
            (Some(actual), Some(expected)) => actual.assert_same_projection(expected),
            (None, None) => {}
            _ => panic!("villager projection presence"),
        }
    }

    /// Whether `canBeCollidedWith` can ever hold for this kind: the slots
    /// [`MobWorld::others_solid`] lists.
    pub fn may_block_mobs(&self) -> bool {
        may_block_mobs(self.species)
    }
    /// This snapshot as an obstacle for [`crate::entity_solids::Solids`].
    pub fn solid_candidate(&self) -> crate::entity_solids::Candidate {
        self.hot().solid_candidate()
    }
    /// `LivingEntity.hasEffect`, by id without namespace.
    pub fn has_effect(&self, effect: &str) -> bool {
        has_effect(&self.effects, effect)
    }
    /// The hot half of this row: what box queries, solids and ride tests read.
    pub fn hot(&self) -> SeenHot {
        SeenHot {
            bounds: self.bounds,
            id: self.id,
            vehicle: self.vehicle,
            species: self.species,
            flags: SeenFlags::of(self),
        }
    }
    /// This row as its aligned hot and cold halves, every value kept exactly.
    pub fn split(self) -> (SeenHot, SeenCold) {
        let hot = self.hot();
        let Self {
            kind,
            in_water: _,
            playing_dead: _,
            last_damage,
            id: _,
            species: _,
            position,
            bounds: _,
            eye_y,
            alive: _,
            removed: _,
            invulnerable: _,
            baby: _,
            in_love,
            tame: _,
            bred,
            owner,
            hostile: _,
            target,
            health,
            max_health,
            variant,
            size,
            color,
            job,
            bed,
            yaw,
            velocity,
            known_speed,
            leash,
            caravan,
            school,
            section,
            delay,
            hurt_by,
            invisible: _,
            cover,
            panicking,
            active_raid,
            opened_chest,
            passenger: _,
            vehicle: _,
            hitbox,
            pushable: _,
            sleeping: _,
            cold_strider,
            category,
            potential_job,
            meeting,
            profession,
            custom_profession,
            secondary_variant,
            xp,
            villager,
            stats,
            sitting,
            silent,
            lying,
            ridden: _,
            is_vehicle: _,
            knockback_resistance,
            effects,
            hunted_recently,
            hurt_recently,
            huntable,
            still: _,
            carrying: _,
        } = self;
        let cold = SeenCold {
            kind,
            last_damage,
            position,
            eye_y,
            in_love,
            bred,
            owner,
            target,
            health,
            max_health,
            variant,
            size,
            color,
            job,
            bed,
            yaw,
            velocity,
            known_speed,
            leash,
            caravan,
            school,
            section,
            delay,
            hurt_by,
            cover,
            panicking,
            active_raid,
            opened_chest,
            hitbox,
            cold_strider,
            category,
            potential_job,
            meeting,
            profession,
            custom_profession,
            secondary_variant,
            xp,
            villager,
            stats,
            sitting,
            silent,
            lying,
            knockback_resistance,
            effects,
            hunted_recently,
            hurt_recently,
            huntable,
        };
        (hot, cold)
    }
}
/// Whether `canBeCollidedWith` can ever hold for `species`.
fn may_block_mobs(species: Species) -> bool {
    matches!(species, Species::Shulker | Species::HappyGhast)
}
fn has_effect(effects: &[&'static str], effect: &str) -> bool {
    effects.contains(&effect)
}
/// How `canBeCollidedWith` tells a mob's species apart.
pub(crate) fn solid_kind(species: Species) -> crate::entity_solids::SolidKind {
    use crate::entity_solids::SolidKind;
    match species {
        Species::Shulker => SolidKind::Shulker,
        Species::HappyGhast => SolidKind::HappyGhast,
        _ => SolidKind::Mob,
    }
}

/// The boolean half of [`SeenHot`]: one bit per row flag a predicate reads without the cold row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SeenFlags(u16);

impl SeenFlags {
    pub const fn bits(self) -> u16 {
        self.0
    }
    pub const fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }
}

macro_rules! seen_flags {
    ($(($flag:ident, $field:ident, $bit:literal)),* $(,)?) => {
        impl SeenFlags {
            $(pub const $flag: Self = Self(1 << $bit);)*
            fn of(row: &Seen) -> Self {
                let mut bits = 0u16;
                $(bits |= u16::from(row.$field) << $bit;)*
                Self(bits)
            }
            fn write_into(self, row: &mut Seen) {
                $(row.$field = self.contains(Self::$flag);)*
            }
        }
        impl SeenHot {
            $(pub const fn $field(&self) -> bool {
                self.flags.contains(SeenFlags::$flag)
            })*
        }
        impl SeenRef<'_> {
            $(pub const fn $field(&self) -> bool {
                self.hot.$field()
            })*
        }
    };
}

seen_flags!(
    (ALIVE, alive, 0),
    (REMOVED, removed, 1),
    (BABY, baby, 2),
    (STILL, still, 3),
    (CARRYING, carrying, 4),
    (PUSHABLE, pushable, 5),
    (PASSENGER, passenger, 6),
    (SLEEPING, sleeping, 7),
    (HOSTILE, hostile, 8),
    (INVISIBLE, invisible, 9),
    (IN_WATER, in_water, 10),
    (IS_VEHICLE, is_vehicle, 11),
    (RIDDEN, ridden, 12),
    (INVULNERABLE, invulnerable, 13),
    (PLAYING_DEAD, playing_dead, 14),
    (TAME, tame, 15),
);

/// The hot half of a [`Seen`] row: exact box, id, species, flags and the wire-valued vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenHot {
    pub bounds: Aabb,
    pub id: u32,
    /// The vehicle it rides (`getVehicle`) as its wire id, as [`Seen::vehicle`].
    pub vehicle: Option<u32>,
    pub species: Species,
    pub flags: SeenFlags,
}

const _: () = assert!(std::mem::size_of::<SeenHot>() <= 64);

impl SeenHot {
    /// [`Seen::may_block_mobs`] from the hot half alone.
    pub fn may_block_mobs(&self) -> bool {
        may_block_mobs(self.species)
    }
    /// [`Seen::solid_candidate`] from the hot half alone.
    pub fn solid_candidate(&self) -> crate::entity_solids::Candidate {
        crate::entity_solids::Candidate {
            id: self.id,
            kind: solid_kind(self.species),
            bounds: self.bounds,
            alive: self.alive(),
            removed: self.removed(),
            baby: self.baby(),
            still: self.still(),
            carrying: self.carrying(),
            pushable: self.pushable(),
            mount: self.vehicle,
        }
    }
    /// The exact bits of what spatial membership depends on: the id and the box.
    fn membership_bits(&self) -> (u32, [u64; 6]) {
        let [min, max] = [self.bounds.min_position(), self.bounds.max_position()];
        let [a, b, c] = min.components().map(f64::to_bits);
        let [d, e, f] = max.components().map(f64::to_bits);
        (self.id, [a, b, c, d, e, f])
    }
}

/// The cold half of a [`Seen`] row: every field [`SeenHot`] does not carry, kept exactly.
#[derive(Clone, Debug)]
pub struct SeenCold {
    pub kind: Arc<MobType>,
    pub last_damage: Option<Damage>,
    pub position: Vec3,
    pub eye_y: f64,
    pub in_love: bool,
    pub bred: bool,
    pub owner: Option<[i32; 4]>,
    pub target: Option<Who>,
    pub health: f32,
    pub max_health: f32,
    pub variant: u8,
    pub size: i32,
    pub color: u8,
    pub job: Option<[i32; 3]>,
    pub bed: Option<[i32; 3]>,
    pub yaw: f32,
    pub velocity: Vec3,
    pub known_speed: Vec3,
    pub leash: Option<leash::Holder>,
    pub caravan: u32,
    pub school: (Option<u32>, i32),
    pub section: crate::store::section_index::SectionSeat,
    pub delay: i32,
    pub hurt_by: Option<(Who, i32)>,
    pub cover: visibility::Cover,
    pub panicking: bool,
    pub active_raid: bool,
    pub opened_chest: Option<[i32; 3]>,
    pub hitbox: Aabb,
    pub cold_strider: bool,
    pub category: &'static str,
    pub potential_job: Option<[i32; 3]>,
    pub meeting: Option<[i32; 3]>,
    pub profession: Option<u8>,
    pub custom_profession: Option<Arc<str>>,
    pub secondary_variant: u8,
    pub xp: i32,
    pub villager: Option<Arc<villager::Seen>>,
    pub stats: [f64; 3],
    pub sitting: bool,
    pub silent: bool,
    pub lying: bool,
    pub knockback_resistance: f64,
    pub effects: Vec<&'static str>,
    pub hunted_recently: bool,
    pub hurt_recently: bool,
    pub huntable: bool,
}

impl SeenCold {
    /// [`Seen::has_effect`].
    pub fn has_effect(&self, effect: &str) -> bool {
        has_effect(&self.effects, effect)
    }
}

/// Validation tokens of a [`SeenColumns`]: each moves on its own and never wraps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SeenEpochs {
    /// Keys, order, ids and boxes: what slot lookups and the grid answer from.
    pub membership: u64,
    /// Flags, species, vehicle and every cold field: what row predicates read.
    pub predicate: u64,
}

/// One row of a [`SeenColumns`], joining its hot and cold halves only on demand.
#[derive(Clone, Copy, Debug)]
pub struct SeenRef<'a> {
    slot: usize,
    key: EntityKey,
    hot: &'a SeenHot,
    cold: &'a SeenCold,
}

impl<'a> SeenRef<'a> {
    pub const fn slot(&self) -> usize {
        self.slot
    }
    pub const fn key(&self) -> EntityKey {
        self.key
    }
    pub const fn hot(&self) -> &'a SeenHot {
        self.hot
    }
    pub const fn cold(&self) -> &'a SeenCold {
        self.cold
    }
    pub const fn id(&self) -> u32 {
        self.hot.id
    }
    pub const fn species(&self) -> Species {
        self.hot.species
    }
    pub const fn bounds(&self) -> Aabb {
        self.hot.bounds
    }
    pub const fn vehicle(&self) -> Option<u32> {
        self.hot.vehicle
    }
    /// [`Seen::may_block_mobs`].
    pub fn may_block_mobs(&self) -> bool {
        self.hot.may_block_mobs()
    }
    /// [`Seen::solid_candidate`].
    pub fn solid_candidate(&self) -> crate::entity_solids::Candidate {
        self.hot.solid_candidate()
    }
    /// [`Seen::has_effect`].
    pub fn has_effect(&self, effect: &str) -> bool {
        self.cold.has_effect(effect)
    }
    /// The full row rebuilt from both halves, bit for bit what was stored.
    pub fn to_seen(&self) -> Seen {
        join(*self.hot, self.cold.clone())
    }
}

/// The inverse of [`Seen::split`].
fn join(hot: SeenHot, cold: SeenCold) -> Seen {
    let SeenCold {
        kind,
        last_damage,
        position,
        eye_y,
        in_love,
        bred,
        owner,
        target,
        health,
        max_health,
        variant,
        size,
        color,
        job,
        bed,
        yaw,
        velocity,
        known_speed,
        leash,
        caravan,
        school,
        section,
        delay,
        hurt_by,
        cover,
        panicking,
        active_raid,
        opened_chest,
        hitbox,
        cold_strider,
        category,
        potential_job,
        meeting,
        profession,
        custom_profession,
        secondary_variant,
        xp,
        villager,
        stats,
        sitting,
        silent,
        lying,
        knockback_resistance,
        effects,
        hunted_recently,
        hurt_recently,
        huntable,
    } = cold;
    let SeenHot {
        bounds,
        id,
        vehicle,
        species,
        flags,
    } = hot;
    let mut row = Seen {
        kind,
        in_water: false,
        playing_dead: false,
        last_damage,
        id,
        species,
        position,
        bounds,
        eye_y,
        alive: false,
        removed: false,
        invulnerable: false,
        baby: false,
        in_love,
        tame: false,
        bred,
        owner,
        hostile: false,
        target,
        health,
        max_health,
        variant,
        size,
        color,
        job,
        bed,
        yaw,
        velocity,
        known_speed,
        leash,
        caravan,
        school,
        section,
        delay,
        hurt_by,
        invisible: false,
        cover,
        panicking,
        active_raid,
        opened_chest,
        passenger: false,
        vehicle,
        hitbox,
        pushable: false,
        sleeping: false,
        cold_strider,
        category,
        potential_job,
        meeting,
        profession,
        custom_profession,
        secondary_variant,
        xp,
        villager,
        stats,
        sitting,
        silent,
        lying,
        ridden: false,
        is_vehicle: false,
        knockback_resistance,
        effects,
        hunted_recently,
        hurt_recently,
        huntable,
        still: false,
        carrying: false,
    };
    flags.write_into(&mut row);
    row
}

impl std::ops::Deref for SeenRef<'_> {
    type Target = SeenCold;
    fn deref(&self) -> &SeenCold {
        self.cold
    }
}

/// The tick's mob snapshot as aligned hot, cold and key columns in snapshot order.
#[derive(Clone, Debug, Default)]
pub struct SeenColumns {
    hot: Vec<SeenHot>,
    cold: Vec<SeenCold>,
    keys: Vec<EntityKey>,
    epochs: SeenEpochs,
}

fn bump(epoch: &mut u64) {
    *epoch = epoch.checked_add(1).expect("seen epoch overflow");
}

impl SeenColumns {
    pub fn len(&self) -> usize {
        self.keys.len()
    }
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
    pub const fn epochs(&self) -> SeenEpochs {
        self.epochs
    }
    /// The hot column in snapshot order, for scans that read no cold field.
    pub fn hot(&self) -> &[SeenHot] {
        &self.hot
    }
    /// The store key of each slot, in snapshot order.
    pub fn keys(&self) -> &[EntityKey] {
        &self.keys
    }
    pub fn get(&self, slot: usize) -> Option<SeenRef<'_>> {
        Some(SeenRef {
            slot,
            key: *self.keys.get(slot)?,
            hot: &self.hot[slot],
            cold: &self.cold[slot],
        })
    }
    /// Every row in snapshot order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = SeenRef<'_>> + ExactSizeIterator {
        (0..self.len()).map(move |slot| SeenRef {
            slot,
            key: self.keys[slot],
            hot: &self.hot[slot],
            cold: &self.cold[slot],
        })
    }
    /// Replaces every row, in order; both epochs move even when old and new are empty.
    pub fn rebuild(&mut self, rows: impl IntoIterator<Item = (EntityKey, Seen)>) {
        self.hot.clear();
        self.cold.clear();
        self.keys.clear();
        for (key, row) in rows {
            self.append(key, row);
        }
        bump(&mut self.epochs.membership);
        bump(&mut self.epochs.predicate);
    }
    /// Appends a new last row.
    pub fn push(&mut self, key: EntityKey, row: Seen) {
        self.append(key, row);
        bump(&mut self.epochs.membership);
        bump(&mut self.epochs.predicate);
    }
    fn append(&mut self, key: EntityKey, row: Seen) {
        let (hot, cold) = row.split();
        self.hot.push(hot);
        self.cold.push(cold);
        self.keys.push(key);
    }
    /// Removes `slot` and shifts every later row down by one, as `Vec::remove` does.
    pub fn remove(&mut self, slot: usize) -> Option<(EntityKey, Seen)> {
        if slot >= self.len() {
            return None;
        }
        let row = join(self.hot.remove(slot), self.cold.remove(slot));
        let key = self.keys.remove(slot);
        bump(&mut self.epochs.membership);
        bump(&mut self.epochs.predicate);
        Some((key, row))
    }
    /// Overwrites `slot`; membership moves only when its key, id or box bits change.
    pub fn replace(&mut self, slot: usize, key: EntityKey, row: Seen) -> Option<Seen> {
        if slot >= self.len() {
            return None;
        }
        let (hot, cold) = row.split();
        let moved =
            self.keys[slot] != key || self.hot[slot].membership_bits() != hot.membership_bits();
        let old = join(
            std::mem::replace(&mut self.hot[slot], hot),
            std::mem::replace(&mut self.cold[slot], cold),
        );
        self.keys[slot] = key;
        if moved {
            bump(&mut self.epochs.membership);
        }
        bump(&mut self.epochs.predicate);
        Some(old)
    }
    /// Sets `slot`'s box; membership moves only when its bits change.
    pub fn set_bounds(&mut self, slot: usize, bounds: Aabb) -> Option<()> {
        let hot = self.hot.get_mut(slot)?;
        let before = hot.membership_bits();
        hot.bounds = bounds;
        if hot.membership_bits() != before {
            bump(&mut self.epochs.membership);
        }
        Some(())
    }
    /// Sets `slot`'s flags; the predicate epoch moves only when a bit changes.
    pub fn set_flags(&mut self, slot: usize, flags: SeenFlags) -> Option<()> {
        let hot = self.hot.get_mut(slot)?;
        if hot.flags != flags {
            hot.flags = flags;
            bump(&mut self.epochs.predicate);
        }
        Some(())
    }
    /// Lends `slot`'s cold half for writing; the predicate epoch moves before the borrow.
    pub fn cold_mut(&mut self, slot: usize) -> Option<&mut SeenCold> {
        let cold = self.cold.get_mut(slot)?;
        bump(&mut self.epochs.predicate);
        Some(cold)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn assert_same_projection(&self, keys: &[EntityKey], rows: &[Seen]) {
        assert_eq!(self.keys, keys, "seen keys");
        assert_eq!(self.hot.len(), rows.len(), "seen hot rows");
        assert_eq!(self.cold.len(), rows.len(), "seen cold rows");
        for (at, expected) in self.iter().zip(rows) {
            at.to_seen().assert_same_projection(expected);
            assert_eq!(*at.hot, expected.hot(), "seen hot row {}", at.slot);
        }
    }
}

#[cfg(test)]
mod seen_columns_tests {
    use super::*;

    fn row(id: u32, x: f64) -> Seen {
        let mut row = Seen::blank(sensor_scan_tests::kind());
        row.id = id;
        row.position = Vec3::new(x, 64.0, 0.5);
        row.bounds = Aabb::new(
            Vec3::new(x - 0.45, 64.0, 0.05),
            Vec3::new(x + 0.45, 65.4, 0.95),
        );
        row.alive = id.is_multiple_of(2);
        row.removed = id.is_multiple_of(3);
        row.still = true;
        row.vehicle = Some(id + 100);
        row.yaw = id as f32 * 1.5;
        row.effects = vec!["slowness"];
        row
    }

    fn key(slot: u32) -> EntityKey {
        EntityKey::from_parts(slot, 7)
    }

    #[test]
    fn columns_rebuild_every_row_exactly_through_edits() {
        let mut rows: Vec<Seen> = (1..=4).map(|id| row(id, id as f64 * 3.0)).collect();
        let mut keys: Vec<EntityKey> = (1..=4).map(key).collect();
        let mut columns = SeenColumns::default();
        columns.rebuild(keys.iter().copied().zip(rows.iter().cloned()));
        columns.assert_same_projection(&keys, &rows);
        let (gone_key, gone) = columns.remove(1).expect("slot 1");
        gone.assert_same_projection(&rows.remove(1));
        assert_eq!(gone_key, keys.remove(1));
        let pushed = row(9, 40.0);
        columns.push(key(9), pushed.clone());
        keys.push(key(9));
        rows.push(pushed);
        columns.assert_same_projection(&keys, &rows);
        let at = columns.get(3).expect("slot 3");
        assert!(!at.alive() && at.removed() && at.has_effect("slowness"));
        assert_eq!(at.solid_candidate().mount, Some(109));
    }

    #[test]
    fn a_turn_without_moving_leaves_membership_alone() {
        let mut columns = SeenColumns::default();
        let before = columns.epochs();
        columns.rebuild(std::iter::empty());
        let empty = columns.epochs();
        assert!(empty.membership > before.membership && empty.predicate > before.predicate);
        columns.push(key(1), row(1, 1.0));
        let pushed = columns.epochs();
        let mut turned = row(1, 1.0);
        turned.yaw += 90.0;
        columns.replace(0, key(1), turned);
        let after_turn = columns.epochs();
        assert_eq!(after_turn.membership, pushed.membership);
        assert!(after_turn.predicate > pushed.predicate);
        columns.set_bounds(0, row(1, 1.0).bounds);
        assert_eq!(columns.epochs(), after_turn);
        columns.set_bounds(0, row(1, 2.0).bounds);
        assert!(columns.epochs().membership > after_turn.membership);
    }
}

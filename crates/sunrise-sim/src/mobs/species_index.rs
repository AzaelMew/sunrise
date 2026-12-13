//! The mob column's dense slots per species, ascending, kept current by the column's observer hooks.
use super::{Mob, Species};
use crate::store::{
    column::{ColumnObserver, SlotColumn},
    key::EntityKey,
};

pub const SPECIES_COUNT: usize = 90;

/// A dense, gap-free number for each species; a new variant fails to compile until it gets one.
pub const fn species_index(species: Species) -> usize {
    match species {
        Species::Tadpole => 0,
        Species::ZombieHorse => 1,
        Species::SkeletonHorse => 2,
        Species::Giant => 3,
        Species::Pig => 4,
        Species::Cow => 5,
        Species::Mooshroom => 6,
        Species::Sheep => 7,
        Species::Chicken => 8,
        Species::Rabbit => 9,
        Species::Horse => 10,
        Species::Donkey => 11,
        Species::Mule => 12,
        Species::Llama => 13,
        Species::TraderLlama => 14,
        Species::Goat => 15,
        Species::Panda => 16,
        Species::PolarBear => 17,
        Species::Fox => 18,
        Species::Wolf => 19,
        Species::Cat => 20,
        Species::Ocelot => 21,
        Species::Parrot => 22,
        Species::Bee => 23,
        Species::Turtle => 24,
        Species::Armadillo => 25,
        Species::Frog => 26,
        Species::Axolotl => 27,
        Species::Squid => 28,
        Species::GlowSquid => 29,
        Species::Cod => 30,
        Species::Salmon => 31,
        Species::TropicalFish => 32,
        Species::Pufferfish => 33,
        Species::Dolphin => 34,
        Species::Bat => 35,
        Species::Villager => 36,
        Species::WanderingTrader => 37,
        Species::IronGolem => 38,
        Species::SnowGolem => 39,
        Species::CopperGolem => 40,
        Species::Zombie => 41,
        Species::Husk => 42,
        Species::Drowned => 43,
        Species::ZombieVillager => 44,
        Species::Skeleton => 45,
        Species::Stray => 46,
        Species::Bogged => 47,
        Species::Parched => 48,
        Species::WitherSkeleton => 49,
        Species::Creeper => 50,
        Species::Spider => 51,
        Species::CaveSpider => 52,
        Species::Enderman => 53,
        Species::Endermite => 54,
        Species::Silverfish => 55,
        Species::Slime => 56,
        Species::MagmaCube => 57,
        Species::Witch => 58,
        Species::Phantom => 59,
        Species::Pillager => 60,
        Species::Vindicator => 61,
        Species::Piglin => 62,
        Species::PiglinBrute => 63,
        Species::ZombifiedPiglin => 64,
        Species::Hoglin => 65,
        Species::Zoglin => 66,
        Species::Ghast => 67,
        Species::Blaze => 68,
        Species::Strider => 69,
        Species::Guardian => 70,
        Species::ElderGuardian => 71,
        Species::Shulker => 72,
        Species::Evoker => 73,
        Species::Illusioner => 74,
        Species::Vex => 75,
        Species::Ravager => 76,
        Species::Wither => 77,
        Species::Camel => 78,
        Species::Allay => 79,
        Species::Breeze => 80,
        Species::Sniffer => 81,
        Species::HappyGhast => 82,
        Species::Warden => 83,
        Species::Creaking => 84,
        Species::CamelHusk => 85,
        Species::Nautilus => 86,
        Species::ZombieNautilus => 87,
        Species::SulfurCube => 88,
        Species::Mannequin => 89,
    }
}

/// Each species' dense slots in the mob column, strictly ascending; trusted only while it matches the column.
#[derive(Clone, Debug)]
pub struct SpeciesIndex {
    by_species: Vec<Vec<u32>>,
    dense_species: Vec<Species>,
    tracked_len: usize,
    tracked_order_epoch: u64,
    tracked_column_epoch: u64,
    tracked_structural_rev: u64,
    species_rev: u64,
    rebuild_count: u64,
    valid: bool,
}

impl Default for SpeciesIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeciesIndex {
    pub fn new() -> Self {
        Self {
            by_species: vec![Vec::new(); SPECIES_COUNT],
            dense_species: Vec::new(),
            tracked_len: 0,
            tracked_order_epoch: 0,
            tracked_column_epoch: 0,
            tracked_structural_rev: 0,
            species_rev: 0,
            rebuild_count: 0,
            valid: true,
        }
    }

    #[inline]
    pub fn slots_of(&self, species: Species) -> &[u32] {
        &self.by_species[species_index(species)]
    }

    /// Bumped by every change to which slots a species holds.
    #[inline]
    pub const fn species_rev(&self) -> u64 {
        self.species_rev
    }

    #[inline]
    pub const fn rebuild_count(&self) -> u64 {
        self.rebuild_count
    }

    pub fn matches_column(&self, column: &SlotColumn<Mob>) -> bool {
        let changes = column.changes();
        self.valid
            && self.tracked_len == column.len()
            && self.tracked_order_epoch == column.order_epoch()
            && self.tracked_column_epoch == changes.epoch()
            && self.tracked_structural_rev == changes.structural_rev()
    }

    /// Rescans `column` in dense order, keeping the buckets' capacity.
    pub fn rebuild_from_column(&mut self, column: &SlotColumn<Mob>) {
        self.clear_buckets();
        self.dense_species.clear();
        for (dense, mob) in column.dense_values().iter().enumerate() {
            let species = mob.species();
            self.by_species[species_index(species)].push(dense as u32);
            self.dense_species.push(species);
        }
        let changes = column.changes();
        self.tracked_len = column.len();
        self.tracked_order_epoch = column.order_epoch();
        self.tracked_column_epoch = changes.epoch();
        self.tracked_structural_rev = changes.structural_rev();
        self.valid = true;
        self.rebuild_count = self.rebuild_count.saturating_add(1);
        self.bump_species_rev();
    }

    fn clear_buckets(&mut self) {
        for bucket in &mut self.by_species {
            bucket.clear();
        }
    }

    fn bump_species_rev(&mut self) {
        advance(&mut self.species_rev, &mut self.valid);
    }

    fn bucket(&mut self, species: Species) -> &mut Vec<u32> {
        &mut self.by_species[species_index(species)]
    }
}

/// Steps a tracked counter; overflow invalidates the index instead of wrapping.
fn advance(counter: &mut u64, valid: &mut bool) {
    match counter.checked_add(1) {
        Some(next) => *counter = next,
        None => *valid = false,
    }
}

/// Inserts `slot` at its ascending position; false when it was already there.
fn insert_sorted(bucket: &mut Vec<u32>, slot: u32) -> bool {
    if bucket.last().is_none_or(|&last| last < slot) {
        bucket.push(slot);
        return true;
    }
    match bucket.binary_search(&slot) {
        Ok(_) => false,
        Err(pos) => {
            bucket.insert(pos, slot);
            true
        }
    }
}

/// Removes `slot`, keeping the rest ascending; false when it was missing.
fn erase_sorted(bucket: &mut Vec<u32>, slot: u32) -> bool {
    match bucket.binary_search(&slot) {
        Ok(pos) => {
            bucket.remove(pos);
            true
        }
        Err(_) => false,
    }
}

impl ColumnObserver<Mob> for SpeciesIndex {
    fn on_insert(&mut self, dense_idx: usize, _key: EntityKey, value: &Mob) {
        if !self.valid || dense_idx != self.tracked_len || dense_idx != self.dense_species.len() {
            self.valid = false;
            return;
        }
        let species = value.species();
        self.dense_species.push(species);
        if !insert_sorted(self.bucket(species), dense_idx as u32) {
            self.valid = false;
            return;
        }
        self.tracked_len += 1;
        advance(&mut self.tracked_structural_rev, &mut self.valid);
        self.bump_species_rev();
    }

    fn on_replace(&mut self, dense_idx: usize, _key: EntityKey, old: &Mob, new: &Mob) {
        if !self.valid || dense_idx >= self.dense_species.len() {
            self.valid = false;
            return;
        }
        advance(&mut self.tracked_structural_rev, &mut self.valid);
        let old_species = self.dense_species[dense_idx];
        if old_species != old.species() {
            self.valid = false;
            return;
        }
        let new_species = new.species();
        if old_species == new_species {
            return;
        }
        let slot = dense_idx as u32;
        if !erase_sorted(self.bucket(old_species), slot)
            || !insert_sorted(self.bucket(new_species), slot)
        {
            self.valid = false;
            return;
        }
        self.dense_species[dense_idx] = new_species;
        self.bump_species_rev();
    }

    fn on_swap_remove(
        &mut self,
        removed_dense: usize,
        _removed_key: EntityKey,
        removed_value: &Mob,
        moved_tail: Option<(usize, EntityKey, &Mob)>,
    ) {
        let len = self.dense_species.len();
        if !self.valid || removed_dense >= len {
            self.valid = false;
            return;
        }
        let removed_species = removed_value.species();
        let hole = removed_dense as u32;
        if self.dense_species[removed_dense] != removed_species
            || !erase_sorted(self.bucket(removed_species), hole)
        {
            self.valid = false;
            return;
        }
        match moved_tail {
            Some((old_tail, _moved_key, moved)) if old_tail != removed_dense => {
                let moved_species = moved.species();
                if old_tail + 1 != len
                    || self.dense_species[old_tail] != moved_species
                    || !erase_sorted(self.bucket(moved_species), old_tail as u32)
                    || !insert_sorted(self.bucket(moved_species), hole)
                {
                    self.valid = false;
                    return;
                }
            }
            Some(_) => {}
            None if removed_dense + 1 == len => {}
            None => {
                self.valid = false;
                return;
            }
        }
        self.dense_species.swap_remove(removed_dense);
        self.tracked_len = self.dense_species.len();
        advance(&mut self.tracked_order_epoch, &mut self.valid);
        advance(&mut self.tracked_structural_rev, &mut self.valid);
        self.bump_species_rev();
    }

    fn on_grant_mut(&mut self, _dense_idx: usize, _key: EntityKey) {}

    fn on_grant_all_mut(&mut self, _len: usize) {}

    fn on_clear(&mut self) {
        self.clear_buckets();
        self.dense_species.clear();
        self.tracked_len = 0;
        advance(&mut self.tracked_order_epoch, &mut self.valid);
        advance(&mut self.tracked_structural_rev, &mut self.valid);
        self.bump_species_rev();
    }

    fn clone_box(&self) -> Box<dyn ColumnObserver<Mob>> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

impl SlotColumn<Mob> {
    /// An empty mob column that keeps a [`SpeciesIndex`] from its first insert.
    pub fn with_species_index() -> Self {
        let mut column = Self::new();
        column.ensure_species_index();
        column
    }

    /// Attaches the index when missing and rescans the column when the index no longer matches it.
    pub fn ensure_species_index(&mut self) -> &SpeciesIndex {
        if self.observer_ref::<SpeciesIndex>().is_none() {
            assert!(
                !self.has_observer(),
                "the mob column already carries another observer"
            );
            self.attach_observer(Box::new(SpeciesIndex::new()));
        }
        let stale = !self
            .observer_ref::<SpeciesIndex>()
            .is_some_and(|index| index.matches_column(self));
        if stale {
            let mut index = std::mem::take(
                self.observer_mut::<SpeciesIndex>()
                    .expect("the species index is attached"),
            );
            index.rebuild_from_column(self);
            *self
                .observer_mut::<SpeciesIndex>()
                .expect("the species index is attached") = index;
        }
        self.observer_ref::<SpeciesIndex>()
            .expect("the species index is attached")
    }

    /// `species`' dense slots, ascending; None when no index is attached or it no longer matches.
    pub fn species_slots(&self, species: Species) -> Option<&[u32]> {
        self.observer_ref::<SpeciesIndex>()
            .filter(|index| index.matches_column(self))
            .map(|index| index.slots_of(species))
    }

    /// Replaces `out` with the keys of every `species` mob, in dense order.
    pub fn species_keys_into(&self, species: Species, out: &mut Vec<EntityKey>) {
        out.clear();
        match self.species_slots(species) {
            Some(slots) => {
                let keys = self.dense_keys();
                out.extend(slots.iter().map(|&slot| keys[slot as usize]));
            }
            None => out.extend(
                self.iter()
                    .filter(|(_, mob)| mob.species() == species)
                    .map(|(key, _)| key),
            ),
        }
    }

    pub fn species_keys(&self, species: Species) -> Vec<EntityKey> {
        let mut keys = Vec::with_capacity(self.species_slots(species).map_or(0, <[u32]>::len));
        self.species_keys_into(species, &mut keys);
        keys
    }

    /// Visits every `species` mob in dense order without allocating.
    pub fn for_each_species_mut(
        &mut self,
        species: Species,
        mut visit: impl FnMut(EntityKey, &mut Mob),
    ) {
        self.ensure_species_index();
        let visited = self.visit_dense_slots_mut::<SpeciesIndex>(
            |index| Some(index.slots_of(species)),
            |key, mob| visit(key, mob),
        );
        if !visited {
            self.iter_mut()
                .filter(|(_, mob)| mob.species() == species)
                .for_each(|(key, mob)| visit(key, mob));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLED: [Species; 4] = [Species::Panda, Species::Fox, Species::Cow, Species::Zombie];

    fn mob(species: Species) -> Mob {
        let mut kind = (*crate::mobs::sensor_scan_tests::kind()).clone();
        kind.species = species;
        Mob::new(std::sync::Arc::new(kind), 0.0)
    }

    fn key(slot: u32) -> EntityKey {
        EntityKey::from_parts(slot, 1)
    }

    fn indexed(species: &[Species]) -> SlotColumn<Mob> {
        let mut col = SlotColumn::<Mob>::with_species_index();
        for (slot, &sp) in species.iter().enumerate() {
            col.insert(key(slot as u32), mob(sp));
        }
        col
    }

    fn scanned(col: &SlotColumn<Mob>, species: Species) -> Vec<EntityKey> {
        col.iter()
            .filter(|(_, m)| m.species() == species)
            .map(|(k, _)| k)
            .collect()
    }

    fn visited(col: &mut SlotColumn<Mob>, species: Species) -> Vec<EntityKey> {
        let mut seen = Vec::new();
        col.for_each_species_mut(species, |k, m| {
            assert_eq!(m.species(), species);
            seen.push(k);
        });
        seen
    }

    fn assert_agrees(col: &mut SlotColumn<Mob>) {
        for sp in SAMPLED {
            let expected = scanned(col, sp);
            assert!(col.species_slots(sp).is_some(), "{sp:?} index went stale");
            assert_eq!(col.species_keys(sp), expected, "{sp:?} keys");
            assert_eq!(visited(col, sp), expected, "{sp:?} visit order");
        }
    }

    #[test]
    fn same_species_tail_moves_into_the_hole_in_ascending_order() {
        let mut col = indexed(&[Species::Panda, Species::Fox, Species::Panda, Species::Panda]);
        assert_eq!(col.species_slots(Species::Panda), Some(&[0, 2, 3][..]));
        col.remove(key(0));
        assert_eq!(col.species_slots(Species::Panda), Some(&[0, 2][..]));
        assert_eq!(col.species_slots(Species::Fox), Some(&[1][..]));
        assert_eq!(col.species_keys(Species::Panda), vec![key(3), key(2)]);
        assert_agrees(&mut col);
    }

    #[test]
    fn other_species_tail_moves_into_the_hole() {
        let mut col = indexed(&[Species::Fox, Species::Panda, Species::Fox, Species::Panda]);
        col.remove(key(0));
        assert_eq!(col.species_slots(Species::Panda), Some(&[0, 1][..]));
        assert_eq!(col.species_slots(Species::Fox), Some(&[2][..]));
        assert_eq!(col.species_keys(Species::Panda), vec![key(3), key(1)]);
        assert_agrees(&mut col);
    }

    #[test]
    fn removing_the_tail_or_the_only_mob_leaves_the_rest() {
        let mut col = indexed(&[Species::Fox, Species::Panda, Species::Panda]);
        col.remove(key(2));
        assert_eq!(col.species_slots(Species::Panda), Some(&[1][..]));
        assert_eq!(col.species_slots(Species::Fox), Some(&[0][..]));
        assert_agrees(&mut col);
        let mut single = indexed(&[Species::Cow]);
        single.remove(key(0));
        assert!(single.is_empty());
        assert_eq!(single.species_slots(Species::Cow), Some(&[][..]));
        assert_agrees(&mut single);
    }

    #[test]
    fn replacing_in_place_moves_the_slot_only_across_species() {
        let mut col = indexed(&[Species::Fox, Species::Panda, Species::Fox]);
        let rev = col.ensure_species_index().species_rev();
        col.insert(key(1), mob(Species::Panda));
        assert_eq!(col.ensure_species_index().species_rev(), rev);
        assert_eq!(col.species_slots(Species::Panda), Some(&[1][..]));
        col.insert(key(0), mob(Species::Panda));
        assert!(col.ensure_species_index().species_rev() > rev);
        assert_eq!(col.species_slots(Species::Panda), Some(&[0, 1][..]));
        assert_eq!(col.species_slots(Species::Fox), Some(&[2][..]));
        assert_agrees(&mut col);
    }

    #[test]
    fn a_late_or_broken_index_is_rebuilt_from_the_column() {
        let kinds = [Species::Zombie, Species::Cow, Species::Zombie, Species::Fox];
        let mut col = SlotColumn::<Mob>::new();
        for (slot, &sp) in kinds.iter().enumerate() {
            col.insert(key(slot as u32), mob(sp));
        }
        assert_eq!(col.species_slots(Species::Zombie), None);
        assert_eq!(
            col.species_keys(Species::Zombie),
            scanned(&col, Species::Zombie)
        );
        assert_eq!(col.ensure_species_index().rebuild_count(), 1);
        assert_eq!(col.species_slots(Species::Zombie), Some(&[0, 2][..]));
        assert_agrees(&mut col);
        col.observer_mut::<SpeciesIndex>().unwrap().valid = false;
        assert_eq!(col.species_slots(Species::Cow), None);
        assert_eq!(col.species_keys(Species::Cow), vec![key(1)]);
        assert_eq!(col.ensure_species_index().rebuild_count(), 2);
        assert_agrees(&mut col);
    }

    #[test]
    fn mixed_inserts_replaces_and_removes_stay_in_column_order() {
        let mut col = SlotColumn::<Mob>::with_species_index();
        let rebuilds = col.ensure_species_index().rebuild_count();
        for step in 0u32..240 {
            let slot = (step * 13 + step / 7) % 24;
            let sp = SAMPLED[((step * 5 + slot) % 4) as usize];
            if (step * 7 + 3) % 5 < 3 {
                col.insert(key(slot), mob(sp));
            } else {
                col.remove(key(slot));
            }
            assert_agrees(&mut col);
        }
        assert_eq!(col.ensure_species_index().rebuild_count(), rebuilds);
    }
}

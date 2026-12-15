//! Mob metadata and live attributes, built on the owning server thread.
use super::*;

/// Snapshots the live attribute dirt of the mobs `lan_entities_kept` found dirty into their states, by state index.
pub(in crate::game) fn snapshot_mob_dirty_attributes(
    lp: &crate::game::server_side::ServerTurn,
    dirty: &[(sunrise_sim::store::key::EntityKey, usize)],
    out: &mut States,
) {
    let mobs = &lp.common.lv.bodies.mobs;
    for &(key, at) in dirty {
        let Some(live) = mobs.get(key).and_then(|m| m.extra.live.built()) else {
            continue;
        };
        out.as_mut_slice()[at].dirty_attributes =
            super::super::lan_attributes::snapshot_dirty_attributes(live);
    }
}

impl crate::game::ServerGame<'_> {
    pub(in crate::game::server_side) fn fill_mob_state(
        &self,
        m: &Mob,
        synced: sunrise_sim::mobs::MobSyncedRef<'_>,
        tracked: bool,
        speeds: &mut super::super::lan_attributes::SpeedByType,
        e: &mut sunrise_sim::lan::entity::EntityState,
    ) {
        // HappyGhast.aiStep: precise while on a still timeout; the tracker syncs its 0 -> >0 edge at once.
        let ghast = m.species() == sunrise_sim::mobs::Species::HappyGhast;
        e.precise = ghast && sunrise_sim::mobs::happy_ghast::on_still_timeout(m);
        e.sync_when_precise = ghast;
        // A tracked row merges `dirty_attributes` into the list it paired with.
        if !tracked {
            self.mob_attributes(m, synced, speeds, &mut e.attributes);
        }
    }
}

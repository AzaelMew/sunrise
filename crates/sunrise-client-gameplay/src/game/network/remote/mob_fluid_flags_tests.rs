use super::previous_tests::{add_entity, move_to};
use crate::game::client_side::native_client_session::tests::logged_client;
use crate::game::client_side::native_entity_refs::tests::with_client_game;
use crate::game::{ClientGame, ClientTurn};
use sunrise_core::geometry::Vec3;
use sunrise_level::chunk::Chunk;
use sunrise_sim::mobs::{MobEvent, living::Fluids};
use sunrise_sim::store::{base::BaseFlags, key::EntityKey};

fn with_mobs(test: impl FnOnce(&mut ClientGame<'_>, &mut ClientTurn)) {
    mod_platform::testing::with_mods(Default::default(), || {
        with_client_game(|game| {
            game.with_here(|game, lp| {
                let _server = logged_client(game, lp);
                game.client
                    .streaming
                    .insert_remote(&mut lp.common.lv.world, Chunk::empty(0, 0));
                test(game, lp);
            })
        });
    });
}

fn wet() -> Fluids {
    Fluids {
        in_water: true,
        ..Fluids::default()
    }
}

fn in_water(game: &ClientGame<'_>, key: EntityKey) -> bool {
    game.replica_base(key)
        .unwrap()
        .flags
        .contains(BaseFlags::IN_WATER)
}

fn set_velocity(game: &mut ClientGame<'_>, key: EntityKey, velocity: Vec3) {
    let mut edit = game.client.replica_store.edit();
    if let Some((mut live, _)) = edit.turn_view(key) {
        live.set_velocity(velocity);
    }
    edit.commit();
}

fn is_splash(events: &[MobEvent]) -> bool {
    !events.is_empty()
        && events
            .iter()
            .all(|event| matches!(event, MobEvent::ParticleAt { .. }))
}

/// A displayed mob's water contact lands in its replica's `IN_WATER` flag, and the entry splash is drawn once and not on the mob's first tick.
#[test]
#[ignore = "daily"]
fn a_displayed_mob_entering_water_sets_its_replica_flag_and_splashes_once() {
    with_mobs(|game, lp| {
        let key = add_entity(game, lp, 601, "minecraft:zombie");
        let first = add_entity(game, lp, 602, "minecraft:zombie");
        for key in [key, first] {
            set_velocity(game, key, Vec3::new(0.0, -0.5, 0.0));
        }
        let mut fx = Vec::new();
        game.client_mob_fluid_step(lp, first, Some(wet()), None, None, &mut fx);
        assert!(
            in_water(game, first),
            "the flag is written on the first tick"
        );
        assert!(fx.is_empty(), "the first tick draws no splash");
        game.client_mob_fluid_step(lp, key, Some(Fluids::default()), None, None, &mut fx);
        assert!(!in_water(game, key));
        assert!(fx.is_empty());
        assert!(!lp.common.lv.bodies.mobs.get(key).unwrap().first_tick);
        game.client_mob_fluid_step(lp, key, Some(wet()), None, None, &mut fx);
        assert!(in_water(game, key), "entering water sets the replica flag");
        assert!(is_splash(&fx), "entering water splashes: {fx:?}");
        fx.clear();
        game.client_mob_fluid_step(lp, key, Some(wet()), None, None, &mut fx);
        assert!(in_water(game, key));
        assert!(fx.is_empty(), "staying in water does not splash again");
        game.client_mob_fluid_step(lp, key, Some(Fluids::default()), None, None, &mut fx);
        assert!(!in_water(game, key), "leaving water clears the flag");
    });
}

/// A drowned's swim animation and a nautilus's bubbles follow the replica's `IN_WATER` flag, not a mob-side copy.
#[test]
#[ignore = "daily"]
fn a_displayed_drowned_and_nautilus_read_the_replica_flag() {
    use sunrise_sim::mobs::{nautilus, undead};
    with_mobs(|game, lp| {
        let drowned = add_entity(game, lp, 611, "minecraft:drowned");
        let nautilus = add_entity(game, lp, 612, "minecraft:nautilus");
        set_velocity(game, nautilus, Vec3::new(0.5, 0.0, 0.0));
        let swimming = lp.common.lv.bodies.mobs.get_mut(drowned).unwrap();
        swimming.extra.flag = true;
        let mut fx = Vec::new();
        for wet_now in [true, false] {
            let fluids = if wet_now { wet() } else { Fluids::default() };
            for key in [drowned, nautilus] {
                game.client_mob_fluid_step(lp, key, Some(fluids), None, None, &mut fx);
            }
            fx.clear();
            let base = game.replica_base(drowned).unwrap();
            let m = lp.common.lv.bodies.mobs.get_mut(drowned).unwrap();
            undead::drowned_client_tick(m, &base);
            assert_eq!(m.extra.swim.in_water, wet_now, "drowned, wet {wet_now}");
            let base = game.replica_base(nautilus).unwrap();
            let m = lp.common.lv.bodies.mobs.get_mut(nautilus).unwrap();
            nautilus::client_tick(m, &base, &mut fx);
            let bubbled = fx
                .iter()
                .any(|event| matches!(event, MobEvent::ParticleAt { kind: "bubble", .. }));
            assert_eq!(bubbled, wet_now, "nautilus, wet {wet_now}: {fx:?}");
        }
    });
}

/// A skipped turn snaps a mob's old pose, but never the driven mount's: `drive_mount` still reads its prior sample.
#[test]
#[ignore = "daily"]
fn a_skipped_turn_keeps_the_driven_mounts_prior_sample() {
    with_mobs(|game, lp| {
        let mount = add_entity(game, lp, 621, "minecraft:horse");
        let other = add_entity(game, lp, 622, "minecraft:zombie");
        for key in [mount, other] {
            move_to(game, key, Vec3::new(9.0, 64.0, 2.5));
        }
        let kept = game.client.replicas.old_living(mount).unwrap();
        game.snap_skipped(lp, mount, Some(mount));
        assert_eq!(game.client.replicas.old_living(mount), Some(kept));
        game.snap_skipped(lp, other, Some(mount));
        let snapped = game.client.replicas.old_living(other).unwrap();
        assert_eq!(snapped.pos, Vec3::new(9.0, 64.0, 2.5));
        game.snap_skipped(lp, mount, None);
        assert_eq!(
            game.client.replicas.old_living(mount).unwrap().pos,
            Vec3::new(9.0, 64.0, 2.5)
        );
    });
}

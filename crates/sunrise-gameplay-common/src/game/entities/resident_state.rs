//! Typed per-family bodies of one level, keyed by the `EntityKey` its `EntityStore` minted.
use super::*;
use sunrise_mod_runtime::attachments::{AttachmentLifetime, HasAttachmentLifetime};
use sunrise_sim::store::{
    barrier::{BarrierActive, StoreBarrier},
    column::SlotColumn,
    family::Family,
    key::EntityKey,
};

/// Hands a callback every family row: `column: Body => Family, Target, holder name, [walked nonliving wind ride saved]`.
#[doc(hidden)]
#[macro_export]
macro_rules! level_family_table {
    ({$($callback:tt)+} $args:tt) => {
        $($callback)+! {
            $args
            mobs: sunrise_sim::mobs::Mob => Mob, Mob, "mob", [y n y y y],
            items: sunrise_sim::entities::ItemEntity => Item, Item, "item", [y y y n y],
            orbs: sunrise_sim::entities::ExperienceOrb => Orb, Orb, "orb", [y y y n y],
            projectiles: sunrise_sim::projectiles::Projectile => Projectile, Projectile, "projectile", [y y y y y],
            tridents: sunrise_sim::thrown_trident::ThrownTrident => Trident, Trident, "trident", [y y y y n],
            rockets: fireworks::Rocket => Rocket, Rocket, "rocket", [y y y y n],
            tnts: tnt_common::PrimedTnt => Tnt, Tnt, "tnt", [y y y y n],
            falling: FallingBlock => Falling, Falling, "falling", [y y y y n],
            boats: boats_common::Boat => Boat, Boat, "boat", [y y y y y],
            carts: minecarts::Minecart => Cart, Cart, "minecart", [y y y y y],
            armor_stands: sunrise_sim::entities::ArmorStand => ArmorStand, Stand, "armorstand", [y n y n y],
            item_frames: sunrise_sim::entities::ItemFrame => ItemFrame, Frame, "itemframe", [n n n n y],
            paintings: sunrise_sim::entities::Painting => Painting, Painting, "painting", [n n n n y],
            cushions: sunrise_sim::entities::Cushion => Cushion, Cushion, "cushion", [n n n n n],
            knots: $crate::leash_knot::Knot => Knot, Knot, "knot", [n n n n n],
            eyes: end_state::EyeOfEnder => EyeOfEnder, Eye, "eye", [n n n n n],
            hooks: fishing_common::Hook => Hook, Hook, "hook", [n n n y n],
            bolts: lightning_common::Bolt => Bolt, Bolt, "bolt", [n n n n n],
            crystals: dragon_common::Crystal => Crystal, Crystal, "crystal", [n n n y n],
            fangs: fangs_common::Fangs => Fangs, Fangs, "fangs", [n n n n n],
            ominous_spawners: ominous_item_spawner_common::OminousItemSpawner => OminousSpawner, Spawner, "spawner", [n n n n n],
            clouds: dragon_common::Breath => Cloud, Cloud, "cloud", [n n n y n],
            dragons: dragon_common::Dragon => Dragon, Dragon, "dragon", [n n n n n],
            others: commands_common::OtherEntity => Other, Other, "other", [n n n n n],
            general: general::GeneralRow => General, General, "general", [y n n y y],
        }
    };
}

/// Runs `$out` on the body `$key` holds in `$family`'s column of `$bodies` when the named set covers the family, else None; `mob =` answers the mob row: `none`, `with` an `Option` that is the answer itself, or `own`, `ref` or `mut` of an `Option` whose body `$out` reads by value, by shared borrow or by mutable borrow.
#[macro_export]
macro_rules! level_body {
    ($set:ident, $get:ident, $bodies:expr, $family:expr, $key:expr, mob = $mode:tt $(($mob:expr))?, $e:ident => $out:expr) => {
        $crate::level_family_table!(
            {$crate::__level_body_arms}
            ($set, $get, $bodies, $family, $key, [$mode $(($mob))?], $e, $out)
        )
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __level_body_arms {
    (
        ($set:ident, $get:ident, $bodies:expr, $family:expr, $key:expr, $mob:tt, $e:ident, $out:expr)
        $($field:ident: $body:ty => $fam:ident, $target:ident, $name:literal, $flags:tt,)*
    ) => {
        match $family {
            $(
                ::sunrise_sim::store::family::Family::$fam => $crate::__level_arm!(
                    $set, $flags, $fam, $mob, $bodies, $field, $get, $key, $e, $out
                ),
            )*
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __level_arm {
    (walked, [$w:ident $n:ident $x:ident $r:ident $s:ident], $($rest:tt)*) => {
        $crate::__level_arm!(@ $w, $($rest)*)
    };
    (nonliving, [$w:ident $n:ident $x:ident $r:ident $s:ident], $($rest:tt)*) => {
        $crate::__level_arm!(@ $n, $($rest)*)
    };
    (wind, [$w:ident $n:ident $x:ident $r:ident $s:ident], $($rest:tt)*) => {
        $crate::__level_arm!(@ $x, $($rest)*)
    };
    (ride, [$w:ident $n:ident $x:ident $r:ident $s:ident], $($rest:tt)*) => {
        $crate::__level_arm!(@ $r, $($rest)*)
    };
    (saved, [$w:ident $n:ident $x:ident $r:ident $s:ident], $($rest:tt)*) => {
        $crate::__level_arm!(@ $s, $($rest)*)
    };
    (@ n, $($rest:tt)*) => {
        None
    };
    (@ y, Mob, [none], $($rest:tt)*) => {
        None
    };
    (@ y, Mob, [with ($m:expr)], $($rest:tt)*) => {
        $m
    };
    (@ y, Mob, [own ($m:expr)], $bodies:expr, $field:ident, $get:ident, $key:expr, $e:ident, $out:expr) => {
        $m.map(|$e| $out)
    };
    (@ y, Mob, [ref ($m:expr)], $bodies:expr, $field:ident, $get:ident, $key:expr, $e:ident, $out:expr) => {
        $m.as_ref().map(|$e| $out)
    };
    (@ y, Mob, [mut ($m:expr)], $bodies:expr, $field:ident, $get:ident, $key:expr, $e:ident, $out:expr) => {
        $m.as_mut().map(|$e| $out)
    };
    (@ y, $fam:ident, $mob:tt, $bodies:expr, $field:ident, $get:ident, $key:expr, $e:ident, $out:expr) => {
        $bodies.$field.$get($key).map(|$e| $out)
    };
}

macro_rules! level_flag {
    (y) => {
        true
    };
    (n) => {
        false
    };
}

macro_rules! level_bodies {
    (
        ()
        $($field:ident: $body:ty => $family:ident, $target:ident, $name:literal, [$walked:ident $nonliving:ident $wind:ident $ride:ident $saved:ident],)*
    ) => {
        /// One column per canonical family; the store owns identity, position and bounds.
        pub struct LevelBodies {
            $(pub $field: SlotColumn<$body>,)*
        }

        impl Default for LevelBodies {
            fn default() -> Self {
                let mut bodies = Self {
                    $($field: SlotColumn::default(),)*
                };
                bodies.mobs.ensure_species_index();
                bodies
            }
        }

        impl LevelBodies {
            /// Drops the body `key` holds in `family`'s column; false when it held none.
            pub fn remove(&mut self, family: Family, key: EntityKey) -> bool {
                match family {
                    $(Family::$family => self.$field.remove(key).is_some(),)*
                }
            }

            #[inline]
            pub fn needs_compact(&self) -> bool {
                false $(|| self.$field.needs_compact())*
            }

            /// Frees vacated slots in every column once the store's barrier allows it.
            pub fn compact(
                &mut self,
                barrier: &StoreBarrier,
            ) -> std::result::Result<usize, BarrierActive> {
                barrier.check_compact()?;
                if !self.needs_compact() {
                    return Ok(0);
                }
                let mut freed = 0;
                $(freed += self.$field.compact(barrier)?;)*
                Ok(freed)
            }

            pub fn clear(&mut self) {
                *self = Self::default();
            }

            /// The attachment lifetime slot of the body `key` holds in `family`'s column; none for a kind without one or an empty slot.
            pub fn attachment_lifetime_mut(
                &mut self,
                family: Family,
                key: EntityKey,
            ) -> Option<&mut AttachmentLifetime> {
                match family {
                    $(Family::$family => Some(self.$field.get_mut(key)?.attachment_lifetime()),)*
                }
            }
        }

        /// The holder name `AttachmentError::UnsupportedHolder` reports for `family`.
        pub const fn holder_family_name(family: Family) -> &'static str {
            match family {
                $(Family::$family => $name,)*
            }
        }

        /// Whether the shared entity walk covers `family` (the `walked` set of `level_body!`).
        pub const fn walks(family: Family) -> bool {
            match family {
                $(Family::$family => level_flag!($walked),)*
            }
        }

        /// Whether a piston moves `family` as a nonliving body (the `nonliving` set).
        pub const fn is_nonliving(family: Family) -> bool {
            match family {
                $(Family::$family => level_flag!($nonliving),)*
            }
        }

        /// Whether a wind burst can push `family` (the `wind` set).
        pub const fn takes_wind(family: Family) -> bool {
            match family {
                $(Family::$family => level_flag!($wind),)*
            }
        }

        /// Whether `family` resets its fall distance when it mounts a vehicle (the `ride` set).
        pub const fn rides_tick_enter(family: Family) -> bool {
            match family {
                $(Family::$family => level_flag!($ride),)*
            }
        }

        /// Whether a first store of `family` binds its saved attachments (the `saved` set).
        pub const fn has_saved_binding(family: Family) -> bool {
            match family {
                $(Family::$family => level_flag!($saved),)*
            }
        }
    };
}

level_family_table!({ level_bodies }());

pub trait ResidentStateGameExt1<'__sg>: crate::game::SideGame<'__sg> {
    /// `Player.drop(stack, false)`, as `ItemUtils.createFilledResult` drops what no longer fits
    /// in the inventory: thrown from the eyes, with no thrower, statistic or drop hook.
    fn drop_plain(
        &mut self,
        lp: &mut crate::game::Turn<Self::TurnSide>,
        stack: ItemStack,
    ) -> Option<u32> {
        self.drop_stack_from_eyes(lp, stack, false)
    }
}
impl<'__sg, G: crate::game::SideGame<'__sg>> ResidentStateGameExt1<'__sg> for G {}

#[cfg(test)]
mod tests {
    use super::*;

    const FAMILIES: [(Family, &str); 25] = [
        (Family::Mob, "mob"),
        (Family::Item, "item"),
        (Family::Orb, "orb"),
        (Family::Projectile, "projectile"),
        (Family::Trident, "trident"),
        (Family::Rocket, "rocket"),
        (Family::Tnt, "tnt"),
        (Family::Falling, "falling"),
        (Family::Boat, "boat"),
        (Family::Cart, "minecart"),
        (Family::ArmorStand, "armorstand"),
        (Family::ItemFrame, "itemframe"),
        (Family::Painting, "painting"),
        (Family::Cushion, "cushion"),
        (Family::Knot, "knot"),
        (Family::EyeOfEnder, "eye"),
        (Family::Hook, "hook"),
        (Family::Bolt, "bolt"),
        (Family::Crystal, "crystal"),
        (Family::Fangs, "fangs"),
        (Family::OminousSpawner, "spawner"),
        (Family::Cloud, "cloud"),
        (Family::Dragon, "dragon"),
        (Family::Other, "other"),
        (Family::General, "general"),
    ];

    fn members(set: fn(Family) -> bool) -> Vec<Family> {
        Family::ALL.into_iter().filter(|f| set(*f)).collect()
    }

    #[test]
    fn holder_names_are_pinned_per_family() {
        for (family, name) in FAMILIES {
            assert_eq!(holder_family_name(family), name, "{family:?}");
        }
    }

    #[test]
    fn walked_set_is_the_twelve_walk_families() {
        assert_eq!(
            members(walks),
            [
                Family::Mob,
                Family::Item,
                Family::Orb,
                Family::Projectile,
                Family::Trident,
                Family::Rocket,
                Family::Tnt,
                Family::Falling,
                Family::Boat,
                Family::Cart,
                Family::ArmorStand,
                Family::General,
            ]
        );
    }

    #[test]
    fn nonliving_set_is_the_nine_piston_bodies() {
        assert_eq!(
            members(is_nonliving),
            [
                Family::Item,
                Family::Orb,
                Family::Projectile,
                Family::Trident,
                Family::Rocket,
                Family::Tnt,
                Family::Falling,
                Family::Boat,
                Family::Cart,
            ]
        );
    }

    #[test]
    fn wind_set_is_the_eleven_families_without_general() {
        assert_eq!(
            members(takes_wind),
            [
                Family::Mob,
                Family::Item,
                Family::Orb,
                Family::Projectile,
                Family::Trident,
                Family::Rocket,
                Family::Tnt,
                Family::Falling,
                Family::Boat,
                Family::Cart,
                Family::ArmorStand,
            ]
        );
    }

    #[test]
    fn ride_set_has_hook_crystal_cloud_and_no_item_orb_stand() {
        assert_eq!(
            members(rides_tick_enter),
            [
                Family::Mob,
                Family::Projectile,
                Family::Trident,
                Family::Rocket,
                Family::Tnt,
                Family::Falling,
                Family::Boat,
                Family::Cart,
                Family::Hook,
                Family::Crystal,
                Family::Cloud,
                Family::General,
            ]
        );
    }

    #[test]
    fn saved_binding_set_is_the_ten_indexed_families() {
        assert_eq!(
            members(has_saved_binding),
            [
                Family::Mob,
                Family::Item,
                Family::Orb,
                Family::Projectile,
                Family::Boat,
                Family::Cart,
                Family::ArmorStand,
                Family::ItemFrame,
                Family::Painting,
                Family::General,
            ]
        );
    }

    #[test]
    fn dispatch_forms_answer_none_over_empty_columns() {
        let mut bodies = LevelBodies::default();
        let key = EntityKey::from_parts(0, 0);
        for family in Family::ALL {
            assert!(
                crate::level_body!(walked, get, &bodies, family, key, mob = none, _e => 1u8)
                    .is_none()
            );
            assert!(crate::level_body!(nonliving, get_mut, &mut bodies, family, key, mob = none, _e => 1u8).is_none());
            assert!(crate::level_body!(wind, get, &bodies, family, key, mob = own(None::<u8>), _e => 1u8).is_none());
            assert!(crate::level_body!(walked, get, &bodies, family, key, mob = with(None::<u8>), _e => 1u8).is_none());
            assert!(crate::level_body!(ride, get, &bodies, family, key, mob = ref(None::<u8>), _e => 1u8).is_none());
            assert!(crate::level_body!(saved, get_mut, &mut bodies, family, key, mob = mut(None::<u8>), _e => 1u8).is_none());
            assert!(bodies.attachment_lifetime_mut(family, key).is_none());
        }
    }
}

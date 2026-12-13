use crate::game::commands_common::Target;
use sunrise_game_data::scoreboard::{self as sb, Scoreboard};
use sunrise_sim::turn_changes::{CheckedRevision, RevisionStamp};
use sunrise_sim::{lan::playerdata::ints_uuid, save::uuid_text, store::base::EntityBase};

/// What `ServerPlayer` last recorded for the criteria that follow the player.
#[derive(Default)]
pub struct Recorded {
    /// `lastRecordedHealthAndAbsorption` (compared as a float).
    pub health_and_absorption: Option<f32>,
    pub(in crate::game) food: Option<i32>,
    pub(in crate::game) air: Option<i32>,
    pub(in crate::game) armor: Option<i32>,
    pub(in crate::game) xp: Option<i32>,
    pub(in crate::game) level: Option<i32>,
}
impl Recorded {
    /// The food, air, armor, xp and level criteria whose value differs from the last
    /// recorded one, recorded as they are returned (`ServerPlayer.doTick`).
    pub fn changed_scores(
        &mut self,
        food: i32,
        air: i32,
        armor: i32,
        xp: i32,
        level: i32,
    ) -> Vec<(&'static str, i32)> {
        let mut out = Vec::new();
        for (criteria, last, value) in [
            (sb::CRITERIA_FOOD, &mut self.food, food),
            (sb::CRITERIA_AIR, &mut self.air, air),
            (sb::CRITERIA_ARMOR, &mut self.armor, armor),
            (sb::CRITERIA_XP, &mut self.xp, xp),
            (sb::CRITERIA_LEVEL, &mut self.level, level),
        ] {
            if *last != Some(value) {
                *last = Some(value);
                out.push((criteria, value));
            }
        }
        out
    }
}
#[derive(Default)]
pub struct ScoreState {
    pub board: Scoreboard,
    /// `/data ... storage`.
    pub storage: sunrise_sim::command_storage::CommandStorage,
    pub stopwatches: sunrise_sim::stopwatches::Stopwatches,
    pub loaded: bool,
    pub recorded: Recorded,
    /// The team revision as of the last settlement; it opens a new epoch instead of wrapping and never goes back.
    committed_team_revision: CheckedRevision,
    /// `board.team_revision()` at the last settlement.
    committed_board_team_rev: u64,
    /// Moves on every aborted board restore, for derived caches that saw the discarded board.
    rollback_revision: CheckedRevision,
    /// Each nested abort still inside an open transaction: the board revision it left and the board steps it discarded.
    nested_aborts: Vec<(u64, u64)>,
}

impl ScoreState {
    /// The committed team revision, moved on by every team change since the last settlement that no abort discarded.
    pub fn team_revision(&self) -> RevisionStamp {
        advanced(
            self.committed_team_revision.stamp(),
            self.pending_team_changes(),
        )
    }

    /// Moves on every aborted board restore, so a cache keyed on it drops what a discarded transaction showed.
    pub fn rollback_revision(&self) -> RevisionStamp {
        self.rollback_revision.stamp()
    }

    /// Installs `board` in place of the current one and opens a new team revision epoch.
    pub fn replace_board(&mut self, board: Scoreboard) {
        self.board = board;
        self.committed_team_revision.reset_epoch();
        self.committed_board_team_rev = self.board.team_revision();
        self.nested_aborts.clear();
    }

    /// World open: everything goes back to a fresh world's state while every revision keeps moving forward.
    pub fn reset_for_world_open(&mut self) {
        self.storage = Default::default();
        self.stopwatches = Default::default();
        self.loaded = false;
        self.recorded = Recorded::default();
        self.replace_board(Scoreboard::default());
    }

    /// Settles every team change since the last settlement into the committed revision; runs once no transaction is open.
    pub fn settle_at_rest(&mut self) {
        let pending = self.pending_team_changes();
        self.fold(pending);
        self.committed_board_team_rev = self.board.team_revision();
        self.nested_aborts.clear();
    }

    /// Puts back the board an aborted transaction saved: the committed revision keeps only the changes made before it opened.
    pub fn restore_aborted_board(&mut self, saved: Scoreboard, root: bool) {
        let saved_rev = saved.team_revision();
        if root {
            let before = saved_rev
                .wrapping_sub(self.committed_board_team_rev)
                .wrapping_sub(self.discarded_through(saved_rev));
            self.fold(before);
            self.board.restore(saved);
            self.committed_board_team_rev = self.board.team_revision();
            self.nested_aborts.clear();
        } else {
            self.board.restore(saved);
            let after = self.board.team_revision();
            while self
                .nested_aborts
                .last()
                .is_some_and(|&(left, _)| left > saved_rev)
            {
                self.nested_aborts.pop();
            }
            self.nested_aborts
                .push((after, after.wrapping_sub(saved_rev)));
        }
        self.rollback_revision.bump();
    }

    fn pending_team_changes(&self) -> u64 {
        self.board
            .team_revision()
            .wrapping_sub(self.committed_board_team_rev)
            .wrapping_sub(self.discarded_through(u64::MAX))
    }

    /// Board steps that nested aborts left at or before board revision `through` discarded.
    fn discarded_through(&self, through: u64) -> u64 {
        self.nested_aborts
            .iter()
            .filter(|&&(left, _)| left <= through)
            .fold(0, |sum, &(_, steps)| sum.wrapping_add(steps))
    }

    fn fold(&mut self, changes: u64) {
        self.committed_team_revision.advance(changes);
    }
}

/// `stamp` moved on by `changes` single steps, opening the next epoch where `rev` would overflow.
fn advanced(stamp: RevisionStamp, changes: u64) -> RevisionStamp {
    match stamp.rev.checked_add(changes) {
        Some(rev) => RevisionStamp::new(stamp.epoch, rev),
        None => RevisionStamp::new(
            stamp
                .epoch
                .checked_add(1)
                .expect("revision epoch exhausted"),
            changes - (u64::MAX - stamp.rev) - 1,
        ),
    }
}

/// `TamableAnimal.getTeam`: a pet's own team, else, when it is tamed, its root
/// owner's, else none. An untamed pet has no owner to take one from.
pub fn pet_team<'a>(board: &'a Scoreboard, own: &str, owner: Option<&str>) -> Option<&'a sb::Team> {
    board
        .players_team(own)
        .or_else(|| board.players_team(owner?))
}
/// A tamed pet's owner (`TamableAnimal.getOwnerReference` while `isTame`).
pub fn tame_owner(m: &sunrise_sim::mobs::Mob) -> Option<[i32; 4]> {
    m.extra.tame.then_some(m.extra.owner).flatten()
}
/// `TamableAnimal.getRootOwner`: the owner, or that owner's own root owner
/// while it is a tamed pet itself. `pet_owner` is the owner of the tamed pet
/// with a UUID, if it has one.
pub fn root_owner(
    mut owner: [i32; 4],
    pet_owner: impl Fn([i32; 4]) -> Option<[i32; 4]>,
) -> [i32; 4] {
    // shortcut: vanilla has no cycle check, this bound stops a hand-made loop.
    for _ in 0..64 {
        match pet_owner(owner) {
            Some(next) => owner = next,
            None => break,
        }
    }
    owner
}

pub trait CommonGameExt1<'__sg>: crate::game::SideGame<'__sg> {
    /// `Entity.getScoreboardName`: another player's profile name
    /// (`Player.getScoreboardName`), any other entity's UUID.
    fn scoreboard_name(&self, id: u32, uuid: [i32; 4]) -> String {
        crate::game::side_ops::player::SideOps::side_remote_player_name(self.side_state(), id)
            .map_or_else(|| uuid_text(uuid), str::to_owned)
    }

    /// `Entity.getTeam`: the team holding this entity's scoreboard name (its UUID).
    fn entity_team<'__loan>(
        &'__loan self,
        lp: &crate::game::Turn<Self::TurnSide>,
        id: u32,
    ) -> Option<&'__loan sb::Team>
    where
        '__sg: '__loan,
    {
        if self.score.board.teams.is_empty() {
            return None;
        }
        let key = self.side_entity_key_of_wire(lp, id)?;
        let uuid = self.side_entity_base(lp, key)?.uuid;
        let own = self.scoreboard_name(id, uuid);
        self.score.board.players_team(&own)
    }

    /// [`mob_team`](Self::mob_team) of a mob at hand, without looking it up.
    fn mob_team_of<'__loan>(
        &'__loan self,
        lp: &crate::game::Turn<Self::TurnSide>,
        m: &sunrise_sim::mobs::Mob,
        base: &EntityBase,
    ) -> Option<&'__loan sb::Team>
    where
        '__sg: '__loan,
    {
        if self.score.board.teams.is_empty() {
            return None;
        }
        self.team_with_owner(lp, base.id.get(), || tame_owner(m))
    }

    /// A mob's own team, else its tamed owner's (`owner` is asked only then).
    fn team_with_owner<'__loan>(
        &'__loan self,
        lp: &crate::game::Turn<Self::TurnSide>,
        id: u32,
        owner: impl FnOnce() -> Option<[i32; 4]>,
    ) -> Option<&'__loan sb::Team>
    where
        '__sg: '__loan,
    {
        let key = self.side_entity_key_of_wire(lp, id)?;
        let uuid = self.side_entity_base(lp, key)?.uuid;
        let own = self.scoreboard_name(id, uuid);
        if let Some(team) = self.score.board.players_team(&own) {
            return Some(team);
        }
        let owner = owner().and_then(|o| self.root_owner_name(lp, o));
        pet_team(&self.score.board, &own, owner.as_deref())
    }

    /// `TamableAnimal.getRootOwner().getScoreboardName`: a pet's owner, through
    /// owners that are tamed pets themselves.
    fn root_owner_name(
        &self,
        lp: &crate::game::Turn<Self::TurnSide>,
        owner: [i32; 4],
    ) -> Option<String> {
        let pet_owner = |uuid: [i32; 4]| {
            let Target::Mob(pet) = self.target_by_uuid(lp, ints_uuid(uuid))? else {
                return None;
            };
            let key = self.side_entity_key_of_wire(lp, pet)?;
            let pet = lp.common.lv.bodies.mobs.get(key).filter(|m| m.extra.tame)?;
            pet.extra.owner
        };
        let root = root_owner(owner, pet_owner);
        Some(match self.target_by_uuid(lp, ints_uuid(root))? {
            Target::Player => self.acting_player_name(lp).to_owned(),
            Target::Guest(conn) => self.command_guest(conn)?.name.clone(),
            Target::Mob(id) => self.scoreboard_name(id, root),
            _ => uuid_text(root),
        })
    }
}
impl<'__sg, G: crate::game::SideGame<'__sg>> CommonGameExt1<'__sg> for G {}

use crate::game::commands_common::CommandsCommonGameExt2 as _;
use crate::game::side_ops::modapi_modding::ModapiModdingSideGameExt as _;

#[cfg(test)]
mod tests {
    use super::*;

    fn settled_with_team() -> ScoreState {
        let mut score = ScoreState::default();
        score.board.add_team("red");
        score.settle_at_rest();
        score
    }

    fn write_objective(board: &mut Scoreboard) {
        board.score_mut("Steve", "kills").value += 1;
    }

    #[test]
    fn a_replaced_board_keeps_the_team_revision_moving_forward() {
        let mut score = ScoreState::default();
        score.board.add_team("red");
        let before = score.team_revision();
        score.replace_board(Scoreboard::default());
        assert_eq!(score.board.team_revision(), 0);
        assert!(score.team_revision() > before);
        score.board.add_to_team("Steve", "red");
        assert!(score.team_revision() > before);
    }

    #[test]
    fn a_wrapping_board_revision_still_moves_the_team_revision_forward() {
        let mut score = ScoreState {
            committed_board_team_rev: u64::MAX,
            ..Default::default()
        };
        let before = score.committed_team_revision.stamp();
        assert_eq!(score.board.team_revision(), 0);
        let wrapped = score.team_revision();
        assert!(wrapped > before);
        score.settle_at_rest();
        assert_eq!(score.team_revision(), wrapped);
        score.board.add_team("red");
        assert!(score.team_revision() > wrapped);
        assert_eq!(
            advanced(RevisionStamp::new(3, u64::MAX - 1), 3),
            RevisionStamp::new(4, 1)
        );
        let mut stepped = CheckedRevision::new();
        for _ in 0..5 {
            stepped.bump();
        }
        assert_eq!(advanced(RevisionStamp::ZERO, 5), stepped.stamp());
    }

    #[test]
    fn world_open_keeps_the_revisions_moving_forward() {
        let mut score = settled_with_team();
        score.loaded = true;
        let (team, rollback) = (score.team_revision(), score.rollback_revision());
        score.reset_for_world_open();
        assert!(score.team_revision() > team);
        assert_eq!(score.rollback_revision(), rollback);
        assert!(!score.loaded);
        assert!(score.board == Scoreboard::default());
    }

    #[test]
    fn a_root_abort_leaves_the_committed_revision_and_moves_the_rollback_revision() {
        for teams in [true, false] {
            let mut score = settled_with_team();
            let (team, rollback) = (score.team_revision(), score.rollback_revision());
            let saved = score.board.clone();
            if teams {
                score.board.add_team("blue");
            } else {
                write_objective(&mut score.board);
            }
            score.restore_aborted_board(saved, true);
            score.settle_at_rest();
            assert_eq!(score.team_revision(), team, "teams written: {teams}");
            assert!(score.rollback_revision() > rollback);
            assert!(score.board.team("blue").is_none());
            assert!(score.board.score("Steve", "kills").is_none());
        }
    }

    #[test]
    fn a_root_commit_moves_the_committed_revision_only_for_team_changes() {
        let mut score = settled_with_team();
        let team = score.team_revision();
        write_objective(&mut score.board);
        score.settle_at_rest();
        assert_eq!(score.team_revision(), team);
        score.board.add_to_team("Steve", "red");
        score.settle_at_rest();
        assert!(score.team_revision() > team);
    }

    #[test]
    fn a_nested_abort_is_discarded_whatever_the_outer_frame_does() {
        for (outer_teams, outer_commits) in
            [(true, true), (true, false), (false, true), (false, false)]
        {
            let mut score = settled_with_team();
            let team = score.team_revision();
            let outer = score.board.clone();
            if outer_teams {
                score.board.add_team("blue");
            } else {
                write_objective(&mut score.board);
            }
            let in_outer = score.team_revision();
            let inner = score.board.clone();
            score.board.add_to_team("Steve", "red");
            score.restore_aborted_board(inner, false);
            assert_eq!(score.team_revision(), in_outer);
            if outer_commits {
                score.settle_at_rest();
                assert_eq!(score.team_revision() > team, outer_teams);
            } else {
                score.restore_aborted_board(outer, true);
                score.settle_at_rest();
                assert_eq!(score.team_revision(), team);
            }
            assert!(score.board.players_team("Steve").is_none());
        }
    }

    #[test]
    fn sibling_nested_aborts_leave_the_root_commit_unmoved() {
        let mut score = settled_with_team();
        let (team, rollback) = (score.team_revision(), score.rollback_revision());
        for name in ["blue", "green"] {
            let saved = score.board.clone();
            score.board.add_team(name);
            score.restore_aborted_board(saved, false);
            assert_eq!(score.team_revision(), team);
        }
        score.settle_at_rest();
        assert_eq!(score.team_revision(), team);
        assert!(score.rollback_revision() > rollback);
        let committed = score.board.clone();
        score.board.add_team("blue");
        let child = score.board.clone();
        score.board.add_team("green");
        score.restore_aborted_board(child, false);
        score.settle_at_rest();
        assert!(score.team_revision() > team);
        assert!(score.board.team("blue").is_some() && committed.team("blue").is_none());
    }

    #[test]
    fn a_root_abort_keeps_team_changes_made_before_it_opened() {
        let mut score = settled_with_team();
        let settled = score.team_revision();
        score.board.add_team("blue");
        let at_rest = score.team_revision();
        assert!(at_rest > settled);
        let sibling = score.board.clone();
        score.board.add_team("green");
        score.restore_aborted_board(sibling, false);
        let root = score.board.clone();
        score.board.add_to_team("Steve", "red");
        score.restore_aborted_board(root, true);
        assert_eq!(score.team_revision(), at_rest);
        score.settle_at_rest();
        assert_eq!(score.team_revision(), at_rest);
        assert!(score.board.team("blue").is_some());
        assert!(score.board.team("green").is_none());
    }
}

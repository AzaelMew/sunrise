//! The server's riding graph by wire id, as the mob code reads it.
use crate::game::server_side::{ServerTurn, players::Players};
use mod_api::EntityId;
use sunrise_sim::mobs::MobRides;
use sunrise_sim::store::{
    entity_store::StoreView,
    key::EntityKey,
    occupant::ServerOccupant,
    owner::{ServerDirectory, ServerTarget},
};

/// One level's riding graph over its store, with wire ids from the server directory and player records.
#[derive(Clone, Copy)]
pub(in crate::game) struct ServerMobRides<'a> {
    store: StoreView<'a, ServerOccupant>,
    directory: &'a ServerDirectory,
    players: &'a Players,
    known: Option<(u32, EntityKey)>,
}

impl<'a> ServerMobRides<'a> {
    /// The riding graph over a level's store and the server's directory and players, for a caller that already borrows those apart.
    pub(in crate::game) fn from_parts(
        store: StoreView<'a, ServerOccupant>,
        directory: &'a ServerDirectory,
        players: &'a Players,
    ) -> Self {
        Self {
            store,
            directory,
            players,
            known: None,
        }
    }

    /// Resolves wire id `wire_id` straight to `key` in this store, for a caller that already holds the entity's row.
    pub(in crate::game) fn with_known_key(mut self, wire_id: u32, key: EntityKey) -> Self {
        self.known = Some((wire_id, key));
        self
    }

    /// The occupant of this level wire id `id` names now; none for a dragon part or another level.
    fn occupant(&self, id: u32) -> Option<ServerOccupant> {
        if let Some((known_id, known_key)) = self.known
            && known_id == id
            && self
                .store
                .base(known_key)
                .is_some_and(|base| base.id.get() == id)
        {
            return Some(ServerOccupant::Entity(known_key));
        }
        match self
            .directory
            .resolve_in(self.store.instance(), EntityId::new(id)?)?
        {
            ServerTarget::Entity(entry) => Some(entry.occupant),
            ServerTarget::Part(_) => None,
        }
    }

    /// The occupant for a row key of this level's store; none once the row is gone.
    fn live_entity_occupant(&self, key: EntityKey) -> Option<ServerOccupant> {
        self.store
            .base(key)
            .is_some()
            .then_some(ServerOccupant::Entity(key))
    }

    /// The wire id of an occupant of this level.
    fn wire(&self, o: ServerOccupant) -> Option<u32> {
        match o {
            ServerOccupant::Entity(key) => self.store.base(key).map(|base| base.id.get()),
            ServerOccupant::Player(body) => self
                .players
                .identity(body.key)
                .map(|identity| identity.entity_id as u32),
        }
    }
}

impl MobRides for ServerMobRides<'_> {
    fn vehicle(&self, id: u32) -> Option<u32> {
        let vehicle = self.store.riding().vehicle_of(self.occupant(id)?)?;
        self.wire(vehicle)
    }

    fn first_passenger(&self, id: u32) -> Option<u32> {
        let passenger = self.store.riding().first_passenger(self.occupant(id)?)?;
        self.wire(passenger)
    }

    fn passenger_count(&self, id: u32) -> usize {
        self.occupant(id).map_or(0, |vehicle| {
            self.store.riding().passengers_of(vehicle).len()
        })
    }

    fn uses_key_lookup(&self) -> bool {
        true
    }

    fn vehicle_of_key(&self, key: EntityKey) -> Option<u32> {
        let occupant = self.live_entity_occupant(key)?;
        let vehicle = self.store.riding().vehicle_of(occupant)?;
        self.wire(vehicle)
    }

    fn first_passenger_of_key(&self, key: EntityKey) -> Option<u32> {
        let occupant = self.live_entity_occupant(key)?;
        let passenger = self.store.riding().first_passenger(occupant)?;
        self.wire(passenger)
    }

    fn passenger_count_of_key(&self, key: EntityKey) -> usize {
        self.live_entity_occupant(key).map_or(0, |vehicle| {
            self.store.riding().passengers_of(vehicle).len()
        })
    }
}

impl crate::game::ServerGame<'_> {
    /// The riding graph of `lp`'s level by wire id.
    pub(in crate::game) fn mob_rides<'a>(&'a self, lp: &'a ServerTurn) -> ServerMobRides<'a> {
        ServerMobRides {
            store: lp.common.lv.store.view(),
            directory: self.server.levels.0.directory(),
            players: &self.server.players,
            known: None,
        }
    }
}

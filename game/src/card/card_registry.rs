use std::collections::HashMap;

use bevy::ecs::resource::Resource;

use crate::def::card::CardDef;

use super::card_id::CardID;

#[derive(Debug, Resource)]
pub struct CardRegistry {
    cards: HashMap<CardID, CardDef>,
}

impl CardRegistry {
    pub fn new() -> Self {
        Self {
            cards: HashMap::new(),
        }
    }

    pub fn insert(&mut self, id: CardID, def: CardDef) {
        self.cards.insert(id, def);
    }

    pub fn get(&self, card_id: &CardID) -> Option<&CardDef> {
        self.cards.get(card_id)
    }

    pub fn registered_ids(&self) -> std::collections::hash_map::Keys<'_, CardID, CardDef> {
        self.cards.keys()
    }
}

impl Default for CardRegistry {
    fn default() -> Self {
        Self::new()
    }
}

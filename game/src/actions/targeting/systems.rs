use bevy::ecs::{
    entity::Entity,
    hierarchy::Children,
    query::QueryData,
};

use crate::{
    board::tile::Occupant,
    board::tile::Position,
    card::{
        Cost, CreatureCard, CurrentAttack, CurrentDefense, CurrentMovementPoints, InHand, OnBoard,
        SpellCard, TrapCard,
    },
    components::{Health, Owner},
    player::{PlayerResources, TurnPlayer},
};

#[derive(QueryData)]
pub struct CreatureQuery {
    pub health: &'static Health,
    pub current_atttack: &'static CurrentAttack,
    pub current_defense: &'static CurrentDefense,
    pub movement_points: &'static CurrentMovementPoints,
    pub entity: Entity,
    pub owner: &'static Owner,
    pub position: &'static OnBoard,
}

#[derive(Debug, QueryData)]
pub struct TileQuery {
    pub entity: Entity,
    pub children: &'static Children,
    pub position: &'static Position,
    pub occupant: Option<&'static Occupant>,
}

#[derive(Debug, QueryData)]
pub struct PlayerQuery {
    pub entity: Entity,
    pub turn_player: Option<&'static TurnPlayer>,
    pub resources: &'static PlayerResources,
}

#[derive(Debug, QueryData)]
pub struct HandQuery {
    pub entity: Entity,
    pub creature: Option<&'static CreatureCard>,
    pub spell: Option<&'static SpellCard>,
    pub trap: Option<&'static TrapCard>,
    pub in_hand: &'static InHand,
    pub cost: Option<&'static Cost>,
}

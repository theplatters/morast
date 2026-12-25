use bevy::prelude::*;

use crate::{
    board::PlayerBase,
    card::{CreatureCard, CurrentAttack, CurrentDefense, InGraveyard, OnBoard},
    components::{Health, Owner},
    player::PlayerResources,
};

/// Marker: this creature has already attacked this turn.
#[derive(Component, Default)]
pub struct HasAttacked;

/// Marker: this creature is currently selecting an attack target.
#[derive(Component, Default)]
pub struct CombatSelected;

#[derive(Message)]
pub struct AttackRequest {
    pub attacker: Entity,
    pub target: Entity,
}

pub fn handle_attack(
    mut requests: MessageReader<AttackRequest>,
    attackers: Query<&CurrentAttack>,
    mut creatures: Query<(&mut CurrentDefense, &Owner), With<CreatureCard>>,
    mut bases: Query<(&mut Health, &Owner), With<PlayerBase>>,
    mut players: Query<&mut PlayerResources>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let Ok(attack) = attackers.get(request.attacker) else {
            continue;
        };

        if let Ok((mut defense, owner)) = creatures.get_mut(request.target) {
            defense.0 = defense.0.saturating_sub(attack.0);
            if defense.0 == 0 {
                commands
                    .entity(request.target)
                    .remove::<OnBoard>()
                    .insert(InGraveyard { owner: owner.0 });
            }
            continue;
        }

        if let Ok((mut health, owner)) = bases.get_mut(request.target) {
            let new_health = health.value().saturating_sub(attack.0);
            health.set_value(new_health);
            if let Ok(mut resources) = players.get_mut(owner.0) {
                resources.health = new_health.min(resources.max_health);
            }
        }
    }
}

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AttackRequest>()
            .add_systems(Update, handle_attack);
    }
}

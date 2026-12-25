use bevy::prelude::*;

use crate::{
    board::PlayerBase,
    components::{Health, Owner},
    player::Player,
};

/// Tracks whether the game has ended and which player won.
#[derive(Resource, Default, Debug)]
pub struct GameOver {
    pub winner: Option<u8>,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct GameOverEvent {
    pub winner: u8,
}

/// Run condition: true once the game has ended.
pub fn is_game_over(game: Option<Res<GameOver>>) -> bool {
    game.is_some_and(|g| g.winner.is_some())
}

/// Consumes [`GameOverEvent`]s and freezes the game state.
pub fn apply_game_over(mut game: ResMut<GameOver>, mut events: MessageReader<GameOverEvent>) {
    for event in events.read() {
        if game.winner.is_none() {
            game.winner = Some(event.winner);
            info!("Game over! Player {} wins", event.winner);
        }
    }
}

/// Detects a player base at zero health and declares the other player the winner.
pub fn detect_base_death(
    bases: Query<(&Health, &Owner), With<PlayerBase>>,
    players: Query<(&Player, Entity)>,
    mut events: MessageWriter<GameOverEvent>,
) {
    for (health, owner) in &bases {
        if health.value() == 0 {
            if let Ok((player, _)) = players.get(owner.0) {
                events.write(GameOverEvent {
                    winner: 1 - player.number,
                });
            }
            return;
        }
    }
}

pub struct GameOverPlugin;

impl Plugin for GameOverPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameOver>()
            .add_message::<GameOverEvent>()
            .add_systems(Update, (detect_base_death, apply_game_over).chain());
    }
}

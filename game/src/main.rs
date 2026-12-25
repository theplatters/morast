use bevy::prelude::*;
use bevy::window::{Window, WindowPlugin, WindowResolution};
use rand::SeedableRng;

mod actions;
mod board;
mod card;
mod combat;
mod components;
mod def;
mod error;
mod events;
mod game_over;
mod phases;
mod player;
mod renderer;
mod stats;
mod turn_controller;

use crate::{
    actions::ActionPlugin,
    board::BoardPlugin,
    card::{add_cards, card_registry::CardRegistry},
    combat::CombatPlugin,
    def::loader::{CardPlugin, LoadState},
    events::GameMessagesPlugin,
    game_over::GameOverPlugin,
    player::{add_player, draw_starting_cards},
    renderer::{
        RendererPlugin, setup_creature_on_board_renderer, setup_selection_visuals,
    },
    stats::StatsPlugin,
    turn_controller::{TurnControllerPlugin, begin_game},
};

#[derive(Resource)]
pub struct GameRng(pub rand::rngs::StdRng);

impl Default for GameRng {
    fn default() -> Self {
        Self(rand::rngs::StdRng::from_os_rng())
    }
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                resolution: WindowResolution::new(1600, 900),
                title: "Morast".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }))
        .init_resource::<CardRegistry>()
        .init_resource::<GameRng>()
        .add_plugins((
            CardPlugin,
            GameMessagesPlugin,
            BoardPlugin,
            TurnControllerPlugin,
            RendererPlugin,
            StatsPlugin,
            ActionPlugin,
            CombatPlugin,
            GameOverPlugin,
        ))
        .add_systems(Startup, add_player)
        .add_systems(
            OnEnter(LoadState::Ready),
            (add_cards, draw_starting_cards, setup_creature_on_board_renderer, setup_selection_visuals, begin_game)
                .chain(),
        )
        .run();
}

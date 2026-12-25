use bevy::{
    app::{Plugin, Startup, Update},
    asset::AssetServer,
    camera::Camera2d,
    color::{Color, Srgba},
    ecs::{
        component::Component,
        entity::{ContainsEntity, Entity},
        error::Result,
        hierarchy::ChildOf,
        lifecycle::{Insert, Remove},
        message::MessageWriter,
        name::Name,
        observer::On,
        query::{Added, With},
        relationship::RelationshipTarget,
        schedule::{
            common_conditions::resource_changed,
            IntoScheduleConfigs,
        },
        system::{Commands, Query, Res, Single},
    },
    log::{info, warn},
    math::{U16Vec2, Vec2},
    picking::{
        Pickable,
        events::{Pointer, Release},
    },
    sprite::{Anchor, Sprite, Text2d},
    text::{TextColor, TextFont},
    transform::components::{GlobalTransform, Transform},
};

use crate::{
    board::{
        Board, BoardRes, PlayerBase,
        effect::EffectType,
        movement::reachable_tiles,
        tile::{EffectsOnTile, Occupant, Position, Tile},
    },
    card::{
        CreatureCard, CurrentAttack, CurrentDefense, CurrentMovementPoints, OnBoard,
        card_id::CardID,
        creature::{AttackPattern, BaseMovementPoints, MovementPattern},
    },
    combat::CombatSelected,
    components::{Health, Owner},
    game_over::GameOver,
    renderer::layout::{
        LayoutConfig, ScreenLayout, compute_screen_layout_on_resize,
        compute_screen_layout_startup,
    },
    turn_controller::{EndTurnPressed, MoveDestination, Origin},
};

pub mod hand;
pub mod layout;

pub struct RendererPlugin;

impl Plugin for RendererPlugin {
    fn build(&self, app: &mut bevy::app::App) {
        app.init_resource::<LayoutConfig>()
            .init_resource::<ScreenLayout>()
            .add_systems(
                Startup,
                (
                    setup_camera,
                    compute_screen_layout_startup,
                    render_board
                        .after(compute_screen_layout_startup)
                        .after(BoardRes::setup_board),
                    render_tiles
                        .after(compute_screen_layout_startup)
                        .after(BoardRes::setup_board),
                    spawn_end_turn_button.after(compute_screen_layout_startup),
                ),
            )
            .add_systems(
                Update,
                (
                    compute_screen_layout_on_resize,
                    apply_board_layout.run_if(resource_changed::<ScreenLayout>),
                    apply_tiles_layout.run_if(resource_changed::<ScreenLayout>),
                    apply_end_turn_layout.run_if(resource_changed::<ScreenLayout>),
                    apply_creature_layout.run_if(resource_changed::<ScreenLayout>),
                    hand::spawn_hand_card_visuals,
                    hand::position_hand_cards,
                    render_effects_on_tile,
                    spawn_game_over_banner.run_if(resource_changed::<GameOver>),
                ),
            );
    }
}

// ============================================================================
// Setup Systems
// ============================================================================

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

pub fn setup_creature_on_board_renderer(
    mut commands: Commands,
    creatures: Query<Entity, With<CardID>>,
) {
    for creature in creatures {
        commands.entity(creature).observe(render_creature_on_board);
    }
}

pub fn setup_selection_visuals(
    mut commands: Commands,
    creatures: Query<Entity, With<CreatureCard>>,
) {
    for creature in &creatures {
        commands
            .entity(creature)
            .observe(on_figure_selected)
            .observe(on_figure_deselected)
            .observe(on_move_destination_selected)
            .observe(on_move_destination_cleared)
            .observe(on_combat_selected)
            .observe(on_combat_deselected)
            .observe(on_creature_left_board);
    }
}

// ============================================================================
// Board Rendering
// ============================================================================

pub fn render_board(
    board: Single<Entity, With<Board>>,
    mut commands: Commands,
    layout: Res<ScreenLayout>,
) {
    let board_color = Color::Srgba(Srgba::rgba_u8(10, 20, 30, 255));
    let board_top_left = layout.board_top_left_world();

    commands.entity(board.entity()).insert((
        Sprite {
            color: board_color,
            custom_size: Some(layout.board_size),
            ..Default::default()
        },
        Transform::from_xyz(board_top_left.x, board_top_left.y, 0.0),
        Anchor::TOP_LEFT,
    ));
}

// ============================================================================
// Tile Rendering
// ============================================================================

pub fn render_tiles(
    mut commands: Commands,
    tiles: Query<(&Position, Entity), Added<Tile>>,
    layout: Res<ScreenLayout>,
    asset_server: Res<AssetServer>,
) {
    for (&Position(U16Vec2 { x, y }), entity) in tiles.iter() {
        commands.entity(entity).insert((
            Sprite {
                image: asset_server.load("tile.png"),
                custom_size: Some(layout.tile_size * Vec2::ONE),
                ..Default::default()
            },
            Transform::from_translation(layout.tile_local_position(U16Vec2::new(x, y))),
            Anchor::TOP_LEFT,
            Pickable::default(),
        ));
    }
}

pub fn render_effects_on_tile(
    tiles_with_effect: Query<&EffectsOnTile, With<Tile>>,
    mut commands: Commands,
    layout: Res<ScreenLayout>,
    asset_server: Res<AssetServer>,
) {
    for tile_effects in tiles_with_effect {
        for effect in tile_effects.iter() {
            commands.entity(effect).insert((
                Sprite {
                    image: asset_server.load("effect.png"),
                    custom_size: Some(layout.tile_size * Vec2::ONE),
                    ..Default::default()
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
            ));
        }
    }
}

// ============================================================================
// Creature Rendering
// ============================================================================

pub fn render_creature_on_board(
    event: On<Insert, OnBoard>,
    creatures: Query<&OnBoard>,
    tiles: Query<(Entity, &Position, &GlobalTransform), With<Tile>>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    layout: Res<ScreenLayout>,
) -> Result {
    let on_board = creatures.get(event.entity)?;
    let (tile_entity, &Position(pos), _global_transform) = tiles.get(on_board.position)?;

    info!("Rendering creature on board at position {}", pos);

    commands.entity(event.entity).insert((
        Sprite {
            image: asset_server.load("knight.png"),
            custom_size: Some(layout.tile_size * Vec2::ONE),
            ..Default::default()
        },
        Transform::from_xyz(
            layout.tile_size / 2.0,
            -layout.tile_size / 2.0,
            2.0,
        ),
        ChildOf(tile_entity),
    ));

    Ok(())
}

// ============================================================================
// Card Rendering
// ============================================================================

/// Marker for the movement-highlight overlay spawned on reachable tiles
/// while a creature is selected.
#[derive(Component)]
struct MovementHighlight;

/// Marker for the pending-destination highlight spawned on the tile that is
/// armed for a move and awaits confirmation.
#[derive(Component)]
struct PendingMoveHighlight;

/// Marker for the stats text spawned next to the currently selected creature.
#[derive(Component)]
struct SelectedCreatureStats;

/// Marker for the red overlay spawned on tiles that can be attacked while a
/// creature is in combat-targeting mode.
#[derive(Component)]
struct AttackHighlight;

/// Marker for the victory banner shown once the game ends.
#[derive(Component)]
struct GameOverBanner;

// ============================================================================
// End Turn Button
// ============================================================================

#[derive(Component)]
struct EndTurnButton;

fn spawn_end_turn_button(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    layout: Res<ScreenLayout>,
) {
    let font = asset_server.load("fonts/FiraSans-Bold.ttf");
    let button_center = layout.end_turn_center_world();

    commands
        .spawn((
            Sprite {
                color: Color::srgb(0.15, 0.35, 0.15),
                custom_size: Some(layout.end_turn_size),
                ..Default::default()
            },
            Transform::from_xyz(button_center.x, button_center.y, 3.0),
            Pickable::default(),
            Name::new("EndTurnButton"),
            EndTurnButton,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text2d::new("End Turn"),
                TextFont {
                    font,
                    font_size: 24.0,
                    ..Default::default()
                },
                TextColor(Color::WHITE),
                // The sprite uses the default CENTER anchor, so the text centers
                // on the button.
                Transform::from_xyz(0.0, 0.0, 0.1),
            ));
        })
        .observe(on_end_turn_clicked);
}

// ============================================================================
// Layout Apply Systems (run when the ScreenLayout resource changes)
// ============================================================================

fn apply_board_layout(
    board: Single<(&mut Sprite, &mut Transform), With<Board>>,
    layout: Res<ScreenLayout>,
) {
    let (mut sprite, mut transform) = board.into_inner();
    let board_top_left = layout.board_top_left_world();
    sprite.custom_size = Some(layout.board_size);
    transform.translation = board_top_left.extend(0.0);
}

fn apply_tiles_layout(
    mut tiles: Query<(&mut Sprite, &mut Transform, &Position), With<Tile>>,
    layout: Res<ScreenLayout>,
) {
    for (mut sprite, mut transform, &Position(pos)) in &mut tiles {
        sprite.custom_size = Some(layout.tile_size * Vec2::ONE);
        transform.translation = layout.tile_local_position(pos);
    }
}

fn apply_end_turn_layout(
    mut button: Single<&mut Transform, With<EndTurnButton>>,
    layout: Res<ScreenLayout>,
) {
    button.translation = layout.end_turn_center_world().extend(3.0);
}

fn apply_creature_layout(
    mut creatures: Query<(&mut Sprite, &mut Transform), With<OnBoard>>,
    layout: Res<ScreenLayout>,
) {
    let offset = Vec2::new(layout.tile_size / 2.0, -layout.tile_size / 2.0);
    for (mut sprite, mut transform) in &mut creatures {
        sprite.custom_size = Some(layout.tile_size * Vec2::ONE);
        transform.translation = offset.extend(2.0);
    }
}

// ============================================================================
// Event Observers
// ============================================================================

fn on_end_turn_clicked(
    _click: On<Pointer<Release>>,
    mut writer: MessageWriter<EndTurnPressed>,
) {
    info!("End turn button clicked");
    writer.write(EndTurnPressed);
}

fn on_figure_selected(
    event: On<Insert, Origin>,
    creatures: Query<
        (
            &OnBoard,
            &Name,
            &MovementPattern,
            &CurrentMovementPoints,
            &CurrentAttack,
            &CurrentDefense,
            &Health,
            &BaseMovementPoints,
        ),
        With<CreatureCard>,
    >,
    tiles: Query<&Position>,
    occupied: Query<(&Position, &Occupant)>,
    effects: Query<(&EffectType, &ChildOf)>,
    board: Res<BoardRes>,
    layout: Res<ScreenLayout>,
    asset_server: Res<AssetServer>,
    mut commands: Commands,
) {
    // Guard: only creatures (not e.g. player bases) get selection visuals.
    let Ok((
        on_board,
        name,
        pattern,
        movement_points,
        attack,
        defense,
        health,
        base_movement,
    )) = creatures.get(event.entity)
    else {
        return;
    };

    let Ok(&Position(current_pos)) = tiles.get(on_board.position) else {
        warn!("Could not resolve position for selected creature");
        return;
    };

    let occupied_positions: Vec<U16Vec2> = occupied.iter().map(|(pos, _)| pos.0).collect();

    let tile_has_slow = effects
        .iter()
        .any(|(effect, co)| co.0 == on_board.position && *effect == EffectType::Slow);

    let reachable = reachable_tiles(
        &board,
        current_pos,
        movement_points.0,
        pattern,
        &occupied_positions,
        tile_has_slow,
    );

    // Overlay a highlight on every reachable tile.
    for pos in reachable {
        let Some(tile_entity) = board.get_tile(&pos) else {
            continue;
        };
        commands.spawn((
            Sprite {
                color: Color::srgba(0.3, 0.8, 0.4, 0.45),
                custom_size: Some(layout.tile_size * Vec2::ONE),
                ..Default::default()
            },
            Transform::from_xyz(layout.tile_size / 2.0, -layout.tile_size / 2.0, 1.0),
            ChildOf(tile_entity),
            MovementHighlight,
        ));
    }

    // Display the creature's stats above its tile.
    commands.spawn((
        Text2d::new(format!(
            "{}\nAtk {}\nDef {}/{}\nMov {}/{}",
            name,
            attack.0,
            defense.0,
            health.value(),
            movement_points.0,
            base_movement.0,
        )),
        TextFont {
            font: asset_server.load("fonts/FiraSans-Bold.ttf"),
            font_size: 14.0,
            ..Default::default()
        },
        TextColor(Color::WHITE),
        Anchor::BOTTOM_CENTER,
        Transform::from_xyz(layout.tile_size / 2.0, 8.0, 3.0),
        ChildOf(on_board.position),
        SelectedCreatureStats,
    ));
}

fn on_figure_deselected(
    _event: On<Remove, Origin>,
    highlights: Query<Entity, With<MovementHighlight>>,
    stats: Query<Entity, With<SelectedCreatureStats>>,
    mut commands: Commands,
) {
    for entity in highlights.iter().chain(stats.iter()) {
        commands.entity(entity).despawn();
    }
}

fn on_move_destination_selected(
    event: On<Insert, MoveDestination>,
    destinations: Query<&MoveDestination>,
    board: Res<BoardRes>,
    layout: Res<ScreenLayout>,
    mut commands: Commands,
) {
    let Ok(dest) = destinations.get(event.entity) else {
        return;
    };
    let Some(tile_entity) = board.get_tile(&dest.0) else {
        return;
    };
    commands.spawn((
        Sprite {
            color: Color::srgba(0.95, 0.8, 0.2, 0.6),
            custom_size: Some(layout.tile_size * Vec2::ONE),
            ..Default::default()
        },
        Transform::from_xyz(layout.tile_size / 2.0, -layout.tile_size / 2.0, 1.0),
        ChildOf(tile_entity),
        PendingMoveHighlight,
    ));
}

fn on_move_destination_cleared(
    _event: On<Remove, MoveDestination>,
    highlights: Query<Entity, With<PendingMoveHighlight>>,
    mut commands: Commands,
) {
    for entity in highlights.iter() {
        commands.entity(entity).despawn();
    }
}

// ============================================================================
// Combat Targeting Visuals
// ============================================================================

/// Spawns a red overlay on every enemy creature/base tile the selected
/// creature can attack (based on its AttackPattern and board position).
fn on_combat_selected(
    event: On<Insert, CombatSelected>,
    creatures: Query<(&OnBoard, &AttackPattern, &Owner), With<CreatureCard>>,
    tiles: Query<&Position>,
    occupants: Query<&Occupant>,
    owners: Query<&Owner>,
    bases: Query<(), With<PlayerBase>>,
    board: Res<BoardRes>,
    layout: Res<ScreenLayout>,
    mut commands: Commands,
) {
    let Ok((on_board, pattern, owner)) = creatures.get(event.entity) else {
        return;
    };
    let Ok(&Position(from)) = tiles.get(on_board.position) else {
        return;
    };

    for pos in pattern.into_tiles(&Position(from)) {
        let Some(tile) = board.get_tile(&pos) else {
            continue;
        };
        let Ok(occupant) = occupants.get(tile) else {
            continue;
        };
        let target = occupant.get();
        let Ok(target_owner) = owners.get(target) else {
            continue;
        };
        if target_owner.0 == owner.0 {
            continue;
        }
        if !creatures.contains(target) && !bases.contains(target) {
            continue;
        }

        commands.spawn((
            Sprite {
                color: Color::srgba(0.9, 0.2, 0.2, 0.5),
                custom_size: Some(layout.tile_size * Vec2::ONE),
                ..Default::default()
            },
            Transform::from_xyz(layout.tile_size / 2.0, -layout.tile_size / 2.0, 1.0),
            ChildOf(tile),
            AttackHighlight,
        ));
    }
}

/// Removes all attack-target highlights when a creature exits combat targeting.
fn on_combat_deselected(
    _event: On<Remove, CombatSelected>,
    highlights: Query<Entity, With<AttackHighlight>>,
    mut commands: Commands,
) {
    for entity in &highlights {
        commands.entity(entity).despawn();
    }
}

/// Removes the creature's sprite/transform/parent when it leaves the board
/// (e.g. destroyed in combat or returned to hand).
fn on_creature_left_board(
    trigger: On<Remove, OnBoard>,
    mut commands: Commands,
) {
    commands
        .entity(trigger.entity)
        .remove::<(Sprite, Transform, ChildOf)>();
}

// ============================================================================
// Game Over Banner
// ============================================================================

/// Spawns a centered victory banner once the game has ended.
fn spawn_game_over_banner(
    game: Res<GameOver>,
    layout: Res<ScreenLayout>,
    asset_server: Res<AssetServer>,
    mut commands: Commands,
) {
    let Some(winner) = game.winner else {
        return;
    };

    let center = layout.window_to_world(Vec2::new(
        layout.window.x * 0.5,
        layout.window.y * 0.5,
    ));
    let font = asset_server.load("fonts/FiraSans-Bold.ttf");

    commands
        .spawn((
            Sprite {
                color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                custom_size: Some(Vec2::new(600.0, 240.0)),
                ..Default::default()
            },
            Transform::from_xyz(center.x, center.y, 20.0),
            GameOverBanner,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text2d::new(format!("Player {} wins!", winner)),
                TextFont {
                    font,
                    font_size: 48.0,
                    ..Default::default()
                },
                TextColor(Color::WHITE),
                Transform::from_xyz(0.0, 0.0, 0.1),
            ));
        });
}

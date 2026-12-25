use bevy::{ecs::hierarchy::ChildOf, math::U16Vec2, prelude::*};

use crate::{
    actions::{
        AddGold, DrawCards,
        execute::{AbilityCursor, AwaitingChoice, AwaitingChoiceKind, drive_abilities},
    },
    board::{
        BoardRes,
        effect::EffectType,
        movement::{MoveRequest, reachable_tiles},
        tile::{Occupant, Position},
    },
    card::{
        CreatureCard, CurrentMovementPoints, InHand, OnBoard, Selected,
        creature::{AttackPattern, MovementPattern},
    },
    combat::{AttackRequest, CombatSelected, HasAttacked},
    components::Owner,
    def::effect::EffectDef,
    game_over::{GameOverEvent, is_game_over},
    player::{Deck, Hand, Player, TurnPlayer},
};

// ============================================================================
// STATES
// ============================================================================

#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum TurnPhase {
    Start,
    #[default]
    Main,
    End,
}

#[derive(SubStates, Default, Debug, Clone, PartialEq, Eq, Hash)]
#[source(TurnPhase = TurnPhase::Main)]
pub enum TurnState {
    #[default]
    Idle,
    CardSelected,
    AwaitingInputs,
    FigureSelected,
    CombatTarget,
}

// ============================================================================
// Routed Messages (state-scoped intents)
// ============================================================================

#[derive(Message, Clone, Copy, Debug)]
pub enum IdleIntent {
    IdleCardClick { card_index: usize },
    IdleBoardClick { entity: Entity },
}

#[derive(Message, Clone, Copy, Debug)]
pub enum CardSelectedIntent {
    CardSelectedBoardClick { position: U16Vec2 },
}

#[derive(Message, Clone, Copy, Debug)]
pub struct FigureSelectedBoardClick {
    pub position: U16Vec2,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CombatTargetBoardClick {
    pub entity: Entity,
    pub position: U16Vec2,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct AwaitingInputsBoardClick {
    pub entity: Entity,
}

#[derive(Message, Clone, Debug)]
pub enum ChoiceMade {
    Option(usize),
    Entities(Vec<Entity>),
}

// ============================================================================
// PLAY COMMANDS
// ============================================================================

#[derive(Message)]
pub struct CardPlayRequested {
    pub card: Entity,
    pub position: U16Vec2,
}

// ============================================================================
// Raw input messages
// ============================================================================

#[derive(Message)]
pub struct BoardClicked {
    pub entity: Entity,
    pub position: U16Vec2,
}

#[derive(Message)]
pub struct CardClicked(pub usize);

#[derive(Message)]
pub struct EndTurnPressed;

#[derive(Message)]
pub struct CancelPressed;

// ============================================================================
// CONSTANTS
// ============================================================================

/// Gold granted to the active player at the start of their turn.
pub const GOLD_PER_TURN: u16 = 1;

// ============================================================================
// PLUGIN
// ============================================================================

pub struct TurnControllerPlugin;

impl Plugin for TurnControllerPlugin {
    fn build(&self, app: &mut App) {
        app
            // States
            .init_state::<TurnPhase>()
            .init_state::<TurnState>()
            // Raw input messages
            .add_message::<BoardClicked>()
            .add_message::<CardClicked>()
            .add_message::<EndTurnPressed>()
            .add_message::<CancelPressed>()
            // Routed intent messages
            .add_message::<IdleIntent>()
            .add_message::<CardSelectedIntent>()
            .add_message::<FigureSelectedBoardClick>()
            .add_message::<CombatTargetBoardClick>()
            .add_message::<AwaitingInputsBoardClick>()
            .add_message::<ChoiceMade>()
            // Commands
            .add_message::<CardPlayRequested>()
            // Systems
            .add_systems(
                Update,
                (
                    handle_end_turn_input.run_if(not(is_game_over)),
                    handle_end_turn_pressed.run_if(not(is_game_over)),
                    handle_cancel_input.run_if(not(is_game_over)),
                    // Routers MUST run before state handlers
                    (card_click_system, board_click_system).run_if(not(is_game_over)),
                    handle_idle_state.run_if(in_state(TurnState::Idle).and(not(is_game_over))),
                    handle_card_selected
                        .run_if(in_state(TurnState::CardSelected).and(not(is_game_over))),
                    handle_figure_selected
                        .run_if(in_state(TurnState::FigureSelected).and(not(is_game_over))),
                    enter_combat
                        .run_if(in_state(TurnState::FigureSelected).and(not(is_game_over))),
                    handle_combat_target
                        .run_if(in_state(TurnState::CombatTarget).and(not(is_game_over))),
                    handle_awaiting_inputs
                        .run_if(in_state(TurnState::AwaitingInputs).and(not(is_game_over))),
                    handle_choice_made
                        .run_if(in_state(TurnState::AwaitingInputs).and(not(is_game_over))),
                    finalize_end_of_turn
                        .run_if(in_state(TurnPhase::End))
                        .after(drive_abilities),
                ),
            )
            // Cleanup on state exit
            .add_systems(OnExit(TurnState::CardSelected), cleanup_selection)
            .add_systems(OnExit(TurnState::AwaitingInputs), cleanup_selection)
            .add_systems(OnEnter(TurnPhase::End), cleanup_selection)
            // Turn lifecycle
            .add_systems(OnEnter(TurnPhase::Start), start_of_turn);
    }
}

fn handle_end_turn_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_phase: ResMut<NextState<TurnPhase>>,
) {
    if keyboard.just_pressed(KeyCode::Enter) {
        info!("Enter pressed - ending turn");
        next_phase.set(TurnPhase::End);
    }
}

fn handle_end_turn_pressed(
    mut pressed: MessageReader<EndTurnPressed>,
    mut next_phase: ResMut<NextState<TurnPhase>>,
) {
    for _ in pressed.read() {
        info!("End turn pressed - ending turn");
        next_phase.set(TurnPhase::End);
    }
}

fn handle_cancel_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<TurnState>>,
    mut next_state: ResMut<NextState<TurnState>>,
    selected: Query<Entity, Or<(With<Selected>, With<Origin>, With<MoveDestination>, With<CombatSelected>)>>,
    mut commands: Commands,
) {
    if keyboard.just_pressed(KeyCode::Escape) {
        for entity in &selected {
            commands.entity(entity).remove::<Selected>();
            commands.entity(entity).remove::<Origin>();
            commands.entity(entity).remove::<MoveDestination>();
            commands.entity(entity).remove::<CombatSelected>();
        }
        match current_state.get() {
            TurnState::AwaitingInputs
            | TurnState::CardSelected
            | TurnState::FigureSelected
            | TurnState::CombatTarget => {
                next_state.set(TurnState::Idle);
            }
            _ => {}
        }
    }
}

// ============================================================================
// Router systems (only these read BoardClicked/CardClicked)
// ============================================================================

#[derive(Component)]
pub struct Origin;

#[derive(Component, Clone, Copy, Debug)]
pub struct MoveDestination(pub U16Vec2);

pub fn board_click_system(
    mut board_clicks: MessageReader<BoardClicked>,
    state: Res<State<TurnState>>,
    mut idle_intents: MessageWriter<IdleIntent>,
    mut card_selected_intents: MessageWriter<CardSelectedIntent>,
    mut figure_selected_clicks: MessageWriter<FigureSelectedBoardClick>,
    mut combat_target_clicks: MessageWriter<CombatTargetBoardClick>,
    mut awaiting_inputs_clicks: MessageWriter<AwaitingInputsBoardClick>,
) {
    for click in board_clicks.read() {
        match state.get() {
            TurnState::Idle => {
                idle_intents.write(IdleIntent::IdleBoardClick {
                    entity: click.entity,
                });
            }
            TurnState::CardSelected => {
                card_selected_intents.write(CardSelectedIntent::CardSelectedBoardClick {
                    position: click.position,
                });
            }
            TurnState::FigureSelected => {
                figure_selected_clicks.write(FigureSelectedBoardClick {
                    position: click.position,
                });
            }
            TurnState::CombatTarget => {
                combat_target_clicks.write(CombatTargetBoardClick {
                    entity: click.entity,
                    position: click.position,
                });
            }
            TurnState::AwaitingInputs => {
                awaiting_inputs_clicks.write(AwaitingInputsBoardClick {
                    entity: click.entity,
                });
            }
        }
    }
}

pub fn card_click_system(
    mut card_clicks: MessageReader<CardClicked>,
    state: Res<State<TurnState>>,
    mut idle_intents: MessageWriter<IdleIntent>,
) {
    for CardClicked(card_index) in card_clicks.read() {
        match state.get() {
            TurnState::Idle => {
                idle_intents.write(IdleIntent::IdleCardClick {
                    card_index: *card_index,
                });
            }
            TurnState::CardSelected
            | TurnState::AwaitingInputs
            | TurnState::FigureSelected
            | TurnState::CombatTarget => {}
        }
    }
}

// ============================================================================
// STATE HANDLERS (now consume routed messages)
// ============================================================================

fn handle_idle_state(
    mut intents: MessageReader<IdleIntent>,
    mut next_state: ResMut<NextState<TurnState>>,
    mut commands: Commands,
    occupants: Query<&Occupant>,
    creatures: Query<(), With<CreatureCard>>,
    owners: Query<&Owner>,
    turn_player: Single<Entity, With<TurnPlayer>>,
    hand: Single<&Hand, With<TurnPlayer>>,
) {
    let turn_player = *turn_player;
    for intent in intents.read().copied() {
        match intent {
            IdleIntent::IdleCardClick { card_index } => {
                let Some(card_entity) = hand.get_card(card_index) else {
                    warn!("Invalid card index: {}", card_index);
                    continue;
                };
                commands.entity(card_entity).insert(Selected);
                next_state.set(TurnState::CardSelected);
                return;
            }
            IdleIntent::IdleBoardClick { entity, .. } => {
                let Ok(occupant) = occupants.get(entity) else {
                    continue;
                };
                let occupant_entity = occupant.get();
                // Only the active player's own creatures can be selected.
                if creatures.contains(occupant_entity)
                    && owners.get(occupant_entity).is_ok_and(|o| o.0 == turn_player)
                {
                    commands.entity(occupant_entity).insert(Origin);
                    next_state.set(TurnState::FigureSelected);
                }
            }
        }
    }
}

fn handle_card_selected(
    mut intents: MessageReader<CardSelectedIntent>,
    mut play_commands: MessageWriter<CardPlayRequested>,
    mut next_state: ResMut<NextState<TurnState>>,
    player_hands: Query<(&Hand, &Player), With<TurnPlayer>>,
    selected_card: Single<Entity, (With<Selected>, With<InHand>)>,
) {
    let Some(&CardSelectedIntent::CardSelectedBoardClick { position }) = intents.read().next()
    else {
        return;
    };

    let Ok((hand, _)) = player_hands.single() else {
        warn!("Could not find player hand");
        next_state.set(TurnState::Idle);
        return;
    };

    if !hand.iter().any(|r| r == *selected_card) {
        warn!("Could not find card in players hand");
        next_state.set(TurnState::Idle);
        return;
    };

    info!("Sending Play command");
    play_commands.write(CardPlayRequested {
        card: *selected_card,
        position,
    });

    next_state.set(TurnState::Idle);
}

fn handle_figure_selected(
    mut board_clicks: MessageReader<FigureSelectedBoardClick>,
    mut play_commands: MessageWriter<MoveRequest>,
    mut next_state: ResMut<NextState<TurnState>>,
    mut commands: Commands,
    selected_figure: Query<
        (
            Entity,
            &OnBoard,
            &MovementPattern,
            &CurrentMovementPoints,
            Option<&MoveDestination>,
        ),
        (With<Origin>, With<OnBoard>),
    >,
    tiles: Query<&Position>,
    board: Res<BoardRes>,
    occupied: Query<(&Position, &Occupant)>,
    effects: Query<(&EffectType, &ChildOf)>,
) {
    let Some(FigureSelectedBoardClick {
        position: next_position,
        ..
    }) = board_clicks.read().next().copied()
    else {
        return;
    };

    let Ok((entity, on_board, pattern, movement_points, move_dest)) = selected_figure.single()
    else {
        warn!("FigureSelected state but no Origin entity found");
        next_state.set(TurnState::Idle);
        return;
    };

    let Ok(&Position(from)) = tiles.get(on_board.position) else {
        warn!("Could not resolve 'from' position");
        next_state.set(TurnState::Idle);
        return;
    };

    let occupied_positions: Vec<U16Vec2> = occupied.iter().map(|(pos, _)| pos.0).collect();

    let tile_has_slow = effects
        .iter()
        .any(|(effect, co)| co.0 == on_board.position && *effect == EffectType::Slow);

    let reachable = reachable_tiles(
        &board,
        from,
        movement_points.0,
        pattern,
        &occupied_positions,
        tile_has_slow,
    );

    match move_dest {
        None => {
            if reachable.contains(&next_position) {
                commands
                    .entity(entity)
                    .insert(MoveDestination(next_position));
                info!(
                    "Move destination {} pending (click again to confirm)",
                    next_position
                );
            } else {
                warn!("Tile {:?} is not a valid move target", next_position);
            }
        }
        Some(dest) => {
            if next_position == dest.0 {
                info!("Confirming move from {} to {}", from, next_position);
                play_commands.write(MoveRequest {
                    entity,
                    from,
                    to: next_position,
                });
                commands.entity(entity).remove::<MoveDestination>();
                commands.entity(entity).remove::<Origin>();
                next_state.set(TurnState::Idle);
            } else if reachable.contains(&next_position) {
                commands
                    .entity(entity)
                    .remove::<MoveDestination>()
                    .insert(MoveDestination(next_position));
                info!("Move destination changed to {}", next_position);
            } else {
                warn!("Tile {:?} is not a valid move target", next_position);
            }
        }
    }
}

fn enter_combat(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<TurnState>>,
    mut commands: Commands,
    figures: Query<Entity, (With<Origin>, With<CreatureCard>, Without<HasAttacked>)>,
) {
    if keyboard.just_pressed(KeyCode::KeyA) {
        let Ok(figure) = figures.single() else {
            return;
        };
        commands.entity(figure).insert(CombatSelected);
        info!("Entering combat targeting for {}", figure);
        next_state.set(TurnState::CombatTarget);
    }
}

fn handle_combat_target(
    mut clicks: MessageReader<CombatTargetBoardClick>,
    mut attacks: MessageWriter<AttackRequest>,
    mut next_state: ResMut<NextState<TurnState>>,
    mut commands: Commands,
    attacker: Query<
        (Entity, &OnBoard, &AttackPattern, &Owner),
        (With<Origin>, With<CombatSelected>, With<CreatureCard>),
    >,
    tiles: Query<&Position>,
    occupants: Query<&Occupant>,
    owners: Query<&Owner>,
    creatures: Query<(), With<CreatureCard>>,
    bases: Query<(), With<crate::board::PlayerBase>>,
) {
    let Some(CombatTargetBoardClick {
        entity: tile,
        position,
    }) = clicks.read().next().copied()
    else {
        return;
    };

    let Ok((attacker_entity, on_board, pattern, owner)) = attacker.single() else {
        warn!("CombatTarget state but no combat-selected creature");
        next_state.set(TurnState::Idle);
        return;
    };

    let Ok(&Position(from)) = tiles.get(on_board.position) else {
        next_state.set(TurnState::Idle);
        return;
    };

    if !pattern.into_tiles(&Position(from)).contains(&position) {
        warn!("Target tile {:?} is out of attack range", position);
        return;
    }

    let Some(target) = occupants.get(tile).ok().map(|o| o.get()) else {
        warn!("No occupant on target tile {:?}", position);
        return;
    };
    let Ok(target_owner) = owners.get(target) else {
        warn!("Target has no owner");
        return;
    };
    if target_owner.0 == owner.0 {
        warn!("Cannot attack your own units");
        return;
    }
    if !creatures.contains(target) && !bases.contains(target) {
        warn!("Target is not a valid attack target");
        return;
    }

    attacks.write(AttackRequest {
        attacker: attacker_entity,
        target,
    });
    commands.entity(attacker_entity).insert(HasAttacked);
    commands.entity(attacker_entity).remove::<CombatSelected>();
    commands.entity(attacker_entity).remove::<Origin>();
    next_state.set(TurnState::Idle);
}

// ============================================================================
// CLEANUP
// ============================================================================

fn handle_awaiting_inputs(
    mut board_clicks: MessageReader<AwaitingInputsBoardClick>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut choice_made: MessageWriter<ChoiceMade>,
) {
    for click in board_clicks.read() {
        choice_made.write(ChoiceMade::Entities(vec![click.entity]));
        return;
    }

    for i in 1..=9 {
        if keyboard.just_pressed(match i {
            1 => KeyCode::Digit1,
            2 => KeyCode::Digit2,
            3 => KeyCode::Digit3,
            4 => KeyCode::Digit4,
            5 => KeyCode::Digit5,
            6 => KeyCode::Digit6,
            7 => KeyCode::Digit7,
            8 => KeyCode::Digit8,
            9 => KeyCode::Digit9,
            _ => unreachable!(),
        }) {
            choice_made.write(ChoiceMade::Option(i - 1));
            return;
        }
    }
}

fn handle_choice_made(
    mut choices: MessageReader<ChoiceMade>,
    awaiting: Query<(Entity, &AwaitingChoice)>,
    mut cursors: Query<&mut AbilityCursor>,
    mut commands: Commands,
    mut next_state: ResMut<NextState<TurnState>>,
) {
    for choice in choices.read() {
        let Some((awaiting_entity, awaiting)) = awaiting.iter().next() else {
            continue;
        };

        match choice {
            ChoiceMade::Option(index) => {
                let AwaitingChoiceKind::Options(options) = &awaiting.kind else {
                    continue;
                };
                let Some(option) = options.get(*index) else {
                    warn!("Choice option {} out of range", index);
                    continue;
                };
                let Ok(mut cursor) = cursors.get_mut(awaiting.cursor) else {
                    continue;
                };
                let Some(EffectDef::Choose { options: defs }) = cursor.stack.first().cloned() else {
                    continue;
                };
                let Some(def) = defs.iter().find(|o| &o.label == option) else {
                    continue;
                };
                cursor.stack.remove(0);
                cursor.stack.splice(0..0, def.effects.clone());
                commands.entity(awaiting_entity).remove::<AwaitingChoice>();
                next_state.set(TurnState::Idle);
                return;
            }
            ChoiceMade::Entities(entities) => {
                let AwaitingChoiceKind::Entities = &awaiting.kind else {
                    continue;
                };
                let Ok(mut cursor) = cursors.get_mut(awaiting.cursor) else {
                    continue;
                };
                cursor.context.chosen_entities.clone_from(entities);
                cursor.context.pending_targets = Some(entities.clone());
                if let Some(&first) = entities.first() {
                    cursor.context.current_target = Some(first);
                }
                commands.entity(awaiting_entity).remove::<AwaitingChoice>();
                next_state.set(TurnState::Idle);
                return;
            }
        }
    }
}

fn cleanup_selection(
    selected: Query<Entity, Or<(With<Selected>, With<Origin>, With<MoveDestination>, With<CombatSelected>)>>,
    mut commands: Commands,
) {
    for e in &selected {
        commands.entity(e).remove::<Selected>();
        commands.entity(e).remove::<Origin>();
        commands.entity(e).remove::<MoveDestination>();
        commands.entity(e).remove::<CombatSelected>();
    }
}

/// Fires once running abilities have drained: switches the active player
/// and advances the phase to Start for the next player.
fn finalize_end_of_turn(
    cursors: Query<(), With<AbilityCursor>>,
    awaiting: Query<(), With<AwaitingChoice>>,
    turn_player: Single<Entity, With<TurnPlayer>>,
    players: Query<(Entity, &Player)>,
    mut commands: Commands,
    mut next_phase: ResMut<NextState<TurnPhase>>,
) {
    if !cursors.is_empty() || !awaiting.is_empty() {
        return;
    }

    let current = *turn_player;
    for (entity, player) in &players {
        if entity == current {
            commands.entity(entity).remove::<TurnPlayer>();
        } else {
            commands.entity(entity).insert(TurnPlayer);
            info!("Turn switched to player {}", player.number);
        }
    }

    next_phase.set(TurnPhase::Start);
}

/// Start-of-turn automation: gold income, clear attack flags, draw a card,
/// then enter the main phase.
fn start_of_turn(
    mut commands: Commands,
    turn_player: Single<(&Player, Entity), With<TurnPlayer>>,
    decks: Query<&Deck>,
    attacked: Query<(Entity, &Owner), With<HasAttacked>>,
    mut next_phase: ResMut<NextState<TurnPhase>>,
    mut next_turn: ResMut<NextState<TurnState>>,
    mut game_over_events: MessageWriter<GameOverEvent>,
) {
    let (&Player { number }, player_entity) = *turn_player;

    commands
        .entity(player_entity)
        .trigger(|e| AddGold::new(GOLD_PER_TURN, e));

    for (creature, owner) in &attacked {
        if owner.0 == player_entity {
            commands.entity(creature).remove::<HasAttacked>();
        }
    }

    if let Ok(deck) = decks.get(player_entity) {
        if deck.is_empty() {
            info!("Player {} cannot draw from an empty deck - fatigue", number);
            game_over_events.write(GameOverEvent { winner: 1 - number });
        } else {
            commands
                .entity(player_entity)
                .trigger(|e| DrawCards::new(1, e));
        }
    }

    next_phase.set(TurnPhase::Main);
    next_turn.set(TurnState::Idle);
}

/// Called once card assets are ready to kick off the first turn.
pub fn begin_game(mut next_phase: ResMut<NextState<TurnPhase>>) {
    info!("Cards loaded - starting the turn loop");
    next_phase.set(TurnPhase::Start);
}

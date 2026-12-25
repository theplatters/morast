//! Hand card rendering: card sprites, labels, selection visuals, and
//! placement highlights for the currently selected hand card.

use bevy::{
    asset::AssetServer,
    color::Color,
    ecs::{
        component::Component,
        entity::Entity,
        hierarchy::{ChildOf, Children},
        lifecycle::{Insert, Remove},
        message::MessageWriter,
        name::Name,
        observer::On,
        query::{Changed, With, Without},
        relationship::{RelatedSpawnerCommands, RelationshipTarget},
        system::{Commands, Query, Res, Single},
    },
    log::{info, warn},
    math::Vec2,
    picking::{
        Pickable,
        events::{Pointer, Release},
    },
    sprite::{Anchor, Sprite, Text2d},
    text::{TextColor, TextFont},
    transform::components::Transform,
};

use crate::{
    board::tile::{Occupant, Position, Tile},
    card::{
        Cost, CreatureCard, InHand, Selected,
        card_id::CardID,
        card_registry::CardRegistry,
        creature::{BaseAttack, BaseDefense, BaseMovementPoints},
    },
    def::card::CardKindDef,
    player::{Hand, TurnPlayer},
    renderer::layout::ScreenLayout,
    turn_controller::CardClicked,
};

/// Marker for cards that already have their hand visual spawned.
#[derive(Component)]
pub struct HandCardVisual;

/// Marker for the text labels spawned as part of a hand card's visual.
#[derive(Component)]
pub struct HandCardLabel;

/// Marker for tile overlays showing valid placement targets for a
/// selected hand card.
#[derive(Component)]
pub struct PlacementHighlight;

/// Marker for the info panel that describes the currently selected hand card.
#[derive(Component)]
pub struct SelectedCardInfo;

// ============================================================================
// Systems
// ============================================================================

pub fn spawn_hand_card_visuals(
    hand: Single<&Hand, (With<TurnPlayer>, Changed<Hand>)>,
    cards: Query<
        (
            &Name,
            &Cost,
            &CardID,
            Option<&BaseAttack>,
            Option<&BaseDefense>,
            Option<&BaseMovementPoints>,
        ),
        (With<InHand>, Without<HandCardVisual>),
    >,
    registry: Res<CardRegistry>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    layout: Res<ScreenLayout>,
) {
    let count = hand.iter().len();

    for (pos, card_entity) in hand.iter().enumerate() {
        let Ok((name, cost, card_id, attack, defense, movement)) = cards.get(card_entity) else {
            warn!("Card {} not found in query", card_entity);
            continue;
        };

        info!("Rendering card '{}' in hand at position {}", name, pos);

        let description = registry
            .get(card_id)
            .map(|def| def.description.clone())
            .unwrap_or_default();

        let stats = match (attack, defense, movement) {
            (Some(a), Some(d), Some(m)) => Some((a.0, d.0, m.0)),
            _ => None,
        };

        commands
            .entity(card_entity)
            .insert((
                Sprite {
                    image: asset_server.load("card_frame.png"),
                    custom_size: Some(layout.card_size),
                    ..Default::default()
                },
                Transform::from_translation(layout.hand_card_position(pos, count).extend(2.0)),
                Pickable::default(),
                Anchor::TOP_CENTER,
                HandCardVisual,
            ))
            .with_children(|parent| {
                spawn_card_ui(
                    parent,
                    name.as_str(),
                    cost.value,
                    stats,
                    &description,
                    &layout,
                    &asset_server,
                );
            })
            .observe(on_card_clicked)
            .observe(on_card_removed_from_hand)
            .observe(on_card_selected)
            .observe(on_card_deselected);
    }
}

pub fn position_hand_cards(
    hand: Single<&Hand, With<TurnPlayer>>,
    layout: Res<ScreenLayout>,
    selected: Query<(), With<Selected>>,
    mut sprites: Query<&mut Sprite>,
    mut transforms: Query<&mut Transform>,
) {
    let count = hand.iter().len();

    for (i, card) in hand.iter().enumerate() {
        let is_selected = selected.get(card).is_ok();

        if let Ok(mut tf) = transforms.get_mut(card) {
            let mut translation = layout.hand_card_position(i, count);
            if is_selected {
                translation.y += layout.selected_card_lift;
            }
            tf.translation = translation.extend(2.0);
        }

        if let Ok(mut sprite) = sprites.get_mut(card) {
            sprite.color = if is_selected {
                Color::srgb(1.0, 0.9, 0.4) // Golden tint while selected
            } else {
                Color::WHITE
            };
        }
    }
}

// ============================================================================
// Helper Functions
// ============================================================================

fn spawn_card_ui(
    parent: &mut RelatedSpawnerCommands<'_, ChildOf>,
    name: &str,
    cost: u16,
    stats: Option<(u16, u16, u16)>, // (attack, defense, movement)
    description: &str,
    layout: &ScreenLayout,
    asset_server: &AssetServer,
) {
    let card_height = layout.card_size.y;
    let card_width = layout.card_size.x;
    let font = asset_server.load("fonts/FiraSans-Bold.ttf");

    // Card name
    parent.spawn((
        Text2d::new(name),
        TextFont {
            font: font.clone(),
            font_size: 18.0,
            ..Default::default()
        },
        TextColor(Color::BLACK),
        Anchor::TOP_CENTER,
        Transform::from_xyz(0.0, -10.0, 0.1),
        HandCardLabel,
    ));

    // Cost badge
    parent.spawn((
        Text2d::new(format!("{cost}")),
        TextFont {
            font: font.clone(),
            font_size: 22.0,
            ..Default::default()
        },
        TextColor(Color::srgb(1.0, 0.8, 0.0)), // Gold color
        Anchor::TOP_RIGHT,
        Transform::from_xyz(card_width * 0.5 - 10.0, -12.0, 0.1),
        HandCardLabel,
    ));

    // Stats line (creatures only)
    if let Some((atk, def, mov)) = stats {
        parent.spawn((
            Text2d::new(format!("Atk {atk}   Def {def}   Mov {mov}")),
            TextFont {
                font: font.clone(),
                font_size: 14.0,
                ..Default::default()
            },
            TextColor(Color::BLACK),
            Anchor::CENTER,
            Transform::from_xyz(0.0, -card_height * 0.28, 0.1),
            HandCardLabel,
        ));
    }

    // Description
    parent.spawn((
        Text2d::new(wrap_text(description, 18)),
        TextFont {
            font,
            font_size: 11.0,
            ..Default::default()
        },
        TextColor(Color::srgb(0.15, 0.15, 0.15)),
        Anchor::BOTTOM_CENTER,
        Transform::from_xyz(0.0, -card_height + 14.0, 0.1),
        HandCardLabel,
    ));
}

/// Simple greedy word-wrap: breaks `text` into lines so no line exceeds
/// `max_chars` characters (counting full unicode chars, not bytes).
/// Words longer than `max_chars` are hard-broken across lines.
/// Panic-free: `max_chars == 0` returns the text unchanged.
fn wrap_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return text.to_string();
    }

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;

    for word in text.split_whitespace() {
        let word_len = word.chars().count();

        // Hard-break words longer than the whole line width.
        if word_len > max_chars {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut remaining = word;
            while remaining.chars().count() > max_chars {
                // `remaining` has more chars than `max_chars`, so index
                // `max_chars` is guaranteed to be a valid char boundary.
                let (idx, _) = remaining.char_indices().nth(max_chars).unwrap();
                let (head, tail) = remaining.split_at(idx);
                lines.push(head.to_string());
                remaining = tail;
            }
            current.push_str(remaining);
            current_len = remaining.chars().count();
            continue;
        }

        let space_len = usize::from(!current.is_empty());

        if current_len + space_len + word_len > max_chars {
            lines.push(std::mem::take(&mut current));
            current_len = 0;
        }

        // Recompute now that the line may have been flushed.
        let space_len = usize::from(!current.is_empty());
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
        current_len += space_len + word_len;
    }

    if !current.is_empty() {
        lines.push(current);
    }

    lines.join("\n")
}

// ============================================================================
// Event Observers
// ============================================================================

fn on_card_clicked(
    click: On<Pointer<Release>>,
    mut event_writer: MessageWriter<CardClicked>,
    hands: Query<&Hand, With<TurnPlayer>>,
) {
    let Ok(hand) = hands.single() else {
        return;
    };

    if let Some(pos) = hand
        .iter()
        .position(|card_in_hand| card_in_hand == click.entity)
    {
        info!("Card at position {} clicked", pos);
        event_writer.write(CardClicked(pos));
    }
}

fn on_card_removed_from_hand(
    trigger: On<Remove, InHand>,
    mut commands: Commands,
    children_query: Query<&Children>,
    labels: Query<(), With<HandCardLabel>>,
) {
    let entity = trigger.entity;
    info!(
        "InHand component removed from card {}, cleaning up rendering",
        entity
    );

    if let Ok(mut entity_commands) = commands.get_entity(entity) {
        // Remove the rendering components
        entity_commands
            .remove::<Selected>()
            .remove::<(Sprite, Transform, Anchor, Pickable, HandCardVisual)>();
    }

    // Despawn only the visual labels (name/cost); keep ability children alive.
    if let Ok(children) = children_query.get(entity) {
        for child in children.iter() {
            if labels.get(child).is_ok() {
                commands.entity(child).despawn();
            }
        }
    }
}

fn on_card_selected(
    event: On<Insert, Selected>,
    cards: Query<
        (
            &Name,
            &Cost,
            &CardID,
            Option<&BaseAttack>,
            Option<&BaseDefense>,
            Option<&BaseMovementPoints>,
            Option<&CreatureCard>,
        ),
        With<InHand>,
    >,
    registry: Res<CardRegistry>,
    free_tiles: Query<(Entity, &Position), (With<Tile>, Without<Occupant>)>,
    layout: Res<ScreenLayout>,
    asset_server: Res<AssetServer>,
    mut commands: Commands,
) {
    let Ok((name, cost, card_id, attack, defense, movement, creature)) = cards.get(event.entity)
    else {
        return;
    };

    let def = registry.get(card_id);
    let kind_label = match def.map(|d| &d.kind) {
        Some(CardKindDef::Creature(_)) => "Creature",
        Some(CardKindDef::Spell) => "Spell",
        Some(CardKindDef::Trap) => "Trap",
        None => "",
    };
    let description = def
        .map(|d| d.description.clone())
        .unwrap_or_default();

    // Build the info text.
    let mut info_text = format!("{} — {}", name, kind_label);
    info_text.push_str(&format!("\nCost: {}", cost.value));

    if let (Some(atk), Some(def), Some(mov)) = (attack, defense, movement) {
        info_text.push_str(&format!("\nAtk {}   Def {}   Mov {}", atk.0, def.0, mov.0));
    }

    if !description.is_empty() {
        info_text.push('\n');
        info_text.push_str(&wrap_text(&description, 40));
    }

    let info_center = layout.hand_info_center_world();
    let font = asset_server.load("fonts/FiraSans-Bold.ttf");

    commands
        .spawn((
            Sprite {
                color: Color::srgba(0.02, 0.02, 0.05, 0.8),
                custom_size: Some(Vec2::new(380.0, 110.0)),
                ..Default::default()
            },
            Transform::from_xyz(info_center.x, info_center.y, 10.0),
            Anchor::BOTTOM_CENTER,
            SelectedCardInfo,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text2d::new(info_text),
                TextFont {
                    font,
                    font_size: 14.0,
                    ..Default::default()
                },
                TextColor(Color::WHITE),
                Anchor::BOTTOM_CENTER,
                Transform::from_xyz(0.0, 10.0, 0.1),
            ));
        });

    // Overlay a placement highlight on every free tile for creature cards.
    if creature.is_some() {
        for (tile_entity, _) in &free_tiles {
            commands.spawn((
                Sprite {
                    color: Color::srgba(0.25, 0.5, 0.95, 0.3),
                    custom_size: Some(layout.tile_size * Vec2::ONE),
                    ..Default::default()
                },
                Transform::from_xyz(layout.tile_size / 2.0, -layout.tile_size / 2.0, 1.0),
                ChildOf(tile_entity),
                PlacementHighlight,
            ));
        }
    }
}

fn on_card_deselected(
    _event: On<Remove, Selected>,
    highlights: Query<Entity, With<PlacementHighlight>>,
    infos: Query<Entity, With<SelectedCardInfo>>,
    mut commands: Commands,
) {
    for entity in highlights.iter().chain(infos.iter()) {
        commands.entity(entity).despawn();
    }
}

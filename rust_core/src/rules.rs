use crate::data::{
    Alignment, ApType, AwardTileKind, Commodity, Era, Faction, GameData, Region, SpaceCategory,
    SpaceSubCategory, WarCode, WarTileBonusEffect,
};
use crate::effects::{
    count_commodity_markets, count_region_flags, event_card_effect, execute_card_effect,
};
use crate::state::{
    ActiveMinistrySlot, CardZone, GameState, Phase, RegionAwardBox, RegionAwardSlot, TurnTileSlot,
    TurnTileStatus,
};
use serde::{Deserialize, Serialize};

/// Every legal player or engine transition in Imperial Struggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Action {
    /// Executes start-of-turn setup (era deck, Global Demand, Peace Step 6b deal 3/discard to 3, 9 Investment Tiles).
    SetupTurn,
    /// Selects one Ministry card for the active player during Step 7a (Turns 1, 3, 5).
    SelectMinistry { ministry_idx: usize },
    /// Peace Step 7b (Turns 2, 4, 6): Replaces a face-down Ministry card in `slot_idx` (0 or 1)
    /// with an eligible unused Era Ministry card (placed face-down).
    ExchangeMinistry { slot_idx: usize, ministry_idx: usize },
    /// Peace Step 7b (Turns 2, 4, 6): Finishes optional face-down Ministry exchange (keeping remaining face-down cards).
    FinishMinistryPhase,
    /// Drafts one face-up Investment Tile to begin an Action Round.
    DraftInvestmentTile { tile_idx: usize },
    /// Plays an Event Card from hand (optionally paying 1 TP when using a tile match).
    PlayEventCard { card_idx: usize, pay_tp: bool },
    /// Declines playing an Event Card this Action Round and moves to spending AP.
    SkipEvent,
    /// Flags a neutral/Spanish space or unflags an enemy space using the matching AP type.
    ShiftSpace { space_idx: usize, ap_type: ApType },
    /// Builds a Fort on a Fort hex or repairs a damaged friendly Fort using Military AP.
    BuildOrRepairFort { space_idx: usize },
    /// Deploys a Squadron from the Navy Box onto a Naval space (1 Military AP).
    DeploySquadron { space_idx: usize },
    /// Constructs a new Squadron from the unbuilt pool into the Navy Box (4 Mil AP; 2 with Ministry).
    ConstructSquadron,
    /// Removes 1 Conflict marker from a space (1 Military AP).
    RemoveConflict { space_idx: usize },
    /// Buys/assigns 1 Bonus War Tile for the next War (1 Military AP or Military Upgrade).
    BuyBonusWarTile,
    /// Spends 2 AP of `ap_type` to reduce Debt by 1.
    ReduceDebt { ap_type: ApType },
    /// Takes +1 Debt (within Debt Limit) to gain +1 AP of `ap_type`.
    TakeDebtForAp { ap_type: ApType },
    /// Activates (exhausts) an owned unexhausted Advantage tile for its AR bonus.
    ActivateAdvantage { advantage_idx: usize },
    /// Finishes the current Action Round and hands control to the next player/phase.
    EndActionRound,
    /// Resolves End-of-Turn Region Awards, Global Demand, and Housekeeping.
    ResolveScoring,
    /// Resolves the scheduled War Turn across all theaters.
    ResolveWar,
}

/// Computes the exact AP cost for `faction` to shift/flag/unflag `space_idx`,
/// including Fort/Squadron protection modifiers, Conflict markers, Huguenots,
/// and active Ministry discounts.
pub fn shift_space_cost(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> u8 {
    let sdef = &data.spaces[space_idx];
    let sstate = &state.spaces[space_idx];
    let opp = faction.opponent();
    let opp_align = Alignment::from_faction(opp);

    let mut cost = sdef.control_cost.max(1);

    // Protection modifier (+1 AP): adjacent or dashed-linked undamaged enemy Fort or enemy Squadron
    let protected_by_enemy = sdef
        .adjacent
        .iter()
        .chain(sdef.dashed.iter())
        .any(|&nb| {
            let nb_def = &data.spaces[nb];
            let nb_st = &state.spaces[nb];
            let enemy_fort = nb_def.category == SpaceCategory::Fort
                && nb_st.alignment == opp_align
                && !nb_st.fort_damaged;
            let enemy_sq = nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(opp);
            enemy_fort || enemy_sq
        });
    if protected_by_enemy {
        cost = cost.saturating_add(1);
    }

    // Conflict marker adds +1 AP to shift
    if sstate.conflict_markers > 0 {
        cost = cost.saturating_add(1);
    }

    // Huguenot marker adds +1 CP cost for Britain
    if sstate.huguenot_marker && faction == Faction::Britain {
        cost = cost.saturating_add(1);
    }

    // Ministry discounts
    if faction == Faction::Britain {
        // M-6 Jonathan Swift: Scotland/Ireland cost -1 Dip AP to flag
        if state.has_active_ministry(Faction::Britain, "M-6", data)
            && sstate.alignment == Alignment::Neutral
            && (sdef.name.starts_with("Scotland") || sdef.name.starts_with("Ireland"))
        {
            cost = cost.saturating_sub(1).max(1);
        }
        // M-22 Edmund Burke: Sons of Liberty & USA spaces cost -1 Dip AP
        if state.has_active_ministry(Faction::Britain, "M-22", data)
            && (sdef.name.starts_with("Sons of Liberty") || sdef.name.starts_with("USA"))
        {
            cost = cost.saturating_sub(1).max(1);
        }
    }

    cost
}

/// Checks whether a space is currently unlocked in the active Era.
pub fn is_space_unlocked(state: &GameState, space_idx: usize, data: &GameData) -> bool {
    let sdef = &data.spaces[space_idx];
    match sdef.era_restriction.as_deref() {
        None => true,
        Some("Empire+") => state.era >= Era::Empire,
        Some("Revolution") => state.era == Era::Revolution,
        Some("USA_Flags_Only") => {
            if state.era != Era::Revolution {
                return false;
            }
            // USA Prestige spaces unlock once Sons of Liberty is flagged
            data.space_idx("Space_024")
                .map_or(false, |sol_idx| state.spaces[sol_idx].alignment != Alignment::Neutral)
        }
        Some(_) => true,
    }
}

/// Computes the Military AP cost for `faction` to construct a new Squadron.
pub fn squadron_construct_cost(state: &GameState, faction: Faction, data: &GameData) -> u8 {
    match faction {
        Faction::Britain => {
            if state.has_active_ministry(Faction::Britain, "M-10", data)
                || state.has_active_ministry(Faction::Britain, "M-15", data)
            {
                2
            } else {
                4
            }
        }
        Faction::France => {
            if state.has_active_ministry(Faction::France, "M-11", data)
                && state.count_deployed_squadrons(Faction::France, Some(Region::NorthAmerica), data) > 0
            {
                2
            } else {
                4
            }
        }
    }
}

/// Returns all legal actions available in the current `GameState`.
pub fn get_legal_actions(state: &GameState, data: &GameData) -> Vec<Action> {
    let mut actions = Vec::new();
    match state.phase {
        Phase::GameOver => return actions,
        Phase::TurnSetup => {
            actions.push(Action::SetupTurn);
            return actions;
        }
        Phase::Scoring => {
            actions.push(Action::ResolveScoring);
            return actions;
        }
        Phase::WarResolution => {
            actions.push(Action::ResolveWar);
            return actions;
        }
        Phase::MinistrySelection => {
            let p = state.active_player;
            let chosen = state.tracks(p).active_ministries;
            let has_empty_slot = chosen[0].is_none() || chosen[1].is_none();

            if has_empty_slot {
                // Step 7a (Turns 1, 3, 5): select 2 Era-eligible Ministry cards placed face-down
                for m in &data.ministry_cards {
                    if m.faction != p
                        || state.removed_ministries[m.idx]
                        || !m.available_eras.contains(&state.era)
                        || chosen.iter().flatten().any(|slot| slot.ministry_idx == m.idx)
                    {
                        continue;
                    }
                    actions.push(Action::SelectMinistry { ministry_idx: m.idx });
                }
                let fresh: Vec<Action> = actions
                    .iter()
                    .filter(|a| match a {
                        Action::SelectMinistry { ministry_idx } => {
                            !state.ministries_exhausted_prev_turn[*ministry_idx]
                        }
                        _ => true,
                    })
                    .cloned()
                    .collect();
                if !fresh.is_empty() {
                    return fresh;
                }
                return actions;
            }

            // Step 7b (Turns 2, 4, 6): both slots populated — player may optionally exchange any
            // still face-down (`!is_revealed`) Ministry card (at most once per slot) or finish.
            for slot_idx in 0..2 {
                let Some(slot) = chosen[slot_idx] else {
                    continue;
                };
                if slot.is_revealed || state.ministry_slot_exchanged[p.idx()][slot_idx] {
                    continue;
                }
                for m in &data.ministry_cards {
                    if m.faction != p
                        || state.removed_ministries[m.idx]
                        || !m.available_eras.contains(&state.era)
                        || chosen.iter().flatten().any(|s| s.ministry_idx == m.idx)
                    {
                        continue;
                    }
                    actions.push(Action::ExchangeMinistry {
                        slot_idx,
                        ministry_idx: m.idx,
                    });
                }
            }
            actions.push(Action::FinishMinistryPhase);
            return actions;
        }
        Phase::ActionRoundSelectTile => {
            for &tile_idx in &state.available_tiles {
                actions.push(Action::DraftInvestmentTile { tile_idx });
            }
            return actions;
        }
        Phase::ActionRoundPlayEvent => {
            let p = state.active_player;
            let hand = state.hand_cards(p);
            let tp = state.tracks(p).treaty_points;
            let has_condorcet = state.has_active_ministry(p, "M-25", data);
            let has_boe = state.has_active_ministry(p, "M-8", data);

            for card_idx in hand {
                let cdef = &data.event_cards[card_idx];
                let icon_matches_major = match (cdef.tile_match_icon, state.active_major_action) {
                    (None, _) => true,
                    (Some(req), Some(maj)) => req == maj,
                    _ => false,
                };
                let boe_override = has_boe && cdef.tile_match_icon == Some(ApType::Economic);
                let free_play =
                    (state.can_play_event || has_condorcet) && (icon_matches_major || boe_override);

                if free_play {
                    actions.push(Action::PlayEventCard {
                        card_idx,
                        pay_tp: false,
                    });
                } else if state.can_play_event && tp >= 1 {
                    // Spend 1 TP to play an Event Card whose icon doesn't match the tile's Major Action
                    actions.push(Action::PlayEventCard {
                        card_idx,
                        pay_tp: true,
                    });
                }
            }
            actions.push(Action::SkipEvent);
            return actions;
        }
        Phase::ActionRoundSpendAp => {
            let p = state.active_player;
            let own_align = Alignment::from_faction(p);

            // 1. Shift / Flag / Unflag playable spaces
            for &s_idx in &data.map_space_indices {
                let sdef = &data.spaces[s_idx];
                let sstate = &state.spaces[s_idx];
                if !is_space_unlocked(state, s_idx, data) {
                    continue;
                }

                match sdef.category {
                    SpaceCategory::Political => {
                        if sstate.alignment != own_align {
                            let cost = shift_space_cost(state, p, s_idx, data);
                            if state.dip_ap >= cost {
                                actions.push(Action::ShiftSpace {
                                    space_idx: s_idx,
                                    ap_type: ApType::Diplomacy,
                                });
                            }
                        }
                    }
                    SpaceCategory::Market => {
                        if sstate.alignment != own_align {
                            let cost = shift_space_cost(state, p, s_idx, data);
                            if state.econ_ap >= cost {
                                actions.push(Action::ShiftSpace {
                                    space_idx: s_idx,
                                    ap_type: ApType::Economic,
                                });
                            }
                        }
                    }
                    SpaceCategory::Fort => {
                        if sdef.sub_category == SpaceSubCategory::Territory {
                            // Territories can be shifted with Diplomacy or Military AP
                            if sstate.alignment != own_align {
                                let cost = shift_space_cost(state, p, s_idx, data);
                                if state.mil_ap >= cost {
                                    actions.push(Action::ShiftSpace {
                                        space_idx: s_idx,
                                        ap_type: ApType::Military,
                                    });
                                } else if state.dip_ap >= cost {
                                    actions.push(Action::ShiftSpace {
                                        space_idx: s_idx,
                                        ap_type: ApType::Diplomacy,
                                    });
                                }
                            }
                        } else {
                            // Fort hex: build (if unbuilt) or repair (if friendly & damaged)
                            let cost = shift_space_cost(state, p, s_idx, data);
                            if sstate.alignment == Alignment::Neutral && state.mil_ap >= cost {
                                actions.push(Action::BuildOrRepairFort { space_idx: s_idx });
                            } else if sstate.alignment == own_align
                                && sstate.fort_damaged
                                && state.mil_ap >= 2
                            {
                                actions.push(Action::BuildOrRepairFort { space_idx: s_idx });
                            } else if sstate.alignment != own_align
                                && sstate.alignment != Alignment::Neutral
                                && state.mil_ap >= cost
                            {
                                actions.push(Action::ShiftSpace {
                                    space_idx: s_idx,
                                    ap_type: ApType::Military,
                                });
                            }
                        }
                    }
                    SpaceCategory::Naval => {
                        if state.tracks(p).navy_box_squadrons > 0
                            && state.mil_ap >= 1
                            && sstate.squadron != Some(p)
                        {
                            actions.push(Action::DeploySquadron { space_idx: s_idx });
                        }
                    }
                    SpaceCategory::Track => {}
                }

                // Remove Conflict marker (1 Military AP)
                if sstate.conflict_markers > 0 && state.mil_ap >= 1 {
                    actions.push(Action::RemoveConflict { space_idx: s_idx });
                }
            }

            // 2. Construct new Squadron
            let sq_cost = squadron_construct_cost(state, p, data);
            if state.tracks(p).unbuilt_squadrons > 0 && state.mil_ap >= sq_cost {
                actions.push(Action::ConstructSquadron);
            }

            // 3. Buy Bonus War Tile (1 Military AP or Military Upgrade icon)
            if state.tracks(p).bonus_war_tiles_assigned < 12
                && (state.mil_ap >= 1 || state.can_mil_upgrade)
            {
                actions.push(Action::BuyBonusWarTile);
            }

            // 4. Reduce Debt (2 AP -> -1 Debt)
            if state.tracks(p).debt > 0 {
                if state.dip_ap >= 2 {
                    actions.push(Action::ReduceDebt {
                        ap_type: ApType::Diplomacy,
                    });
                }
                if state.mil_ap >= 2 {
                    actions.push(Action::ReduceDebt {
                        ap_type: ApType::Military,
                    });
                }
                if state.econ_ap >= 2 {
                    actions.push(Action::ReduceDebt {
                        ap_type: ApType::Economic,
                    });
                }
            }

            // 5. Take Debt for +1 AP (up to Debt Limit, max 2 per Action Round)
            if state.debt_taken_this_ar < 2 && state.tracks(p).debt < state.tracks(p).debt_limit {
                actions.push(Action::TakeDebtForAp {
                    ap_type: ApType::Diplomacy,
                });
                actions.push(Action::TakeDebtForAp {
                    ap_type: ApType::Military,
                });
                actions.push(Action::TakeDebtForAp {
                    ap_type: ApType::Economic,
                });
            }

            // 6. Activate an owned ready (not newly acquired and not exhausted) Advantage tile (once per AR)
            if !state.advantage_used_this_ar {
                for adv in &data.advantages {
                    let st = state.advantages[adv.idx];
                    if st.owner == Some(p) && !st.acquired_this_turn && !st.is_exhausted {
                        actions.push(Action::ActivateAdvantage {
                            advantage_idx: adv.idx,
                        });
                    }
                }
            }

            // 7. Always allow ending the Action Round
            actions.push(Action::EndActionRound);
            return actions;
        }
    }
}

/// Applies a legal `Action` to `state`, enforcing all rules and advancing phases.
pub fn apply_action(
    state: &mut GameState,
    data: &GameData,
    action: &Action,
) -> Result<(), String> {
    if state.phase == Phase::GameOver {
        return Err("Cannot apply action: game is already over.".into());
    }

    match action {
        Action::SetupTurn => {
            if state.phase != Phase::TurnSetup {
                return Err("SetupTurn is only valid during TurnSetup phase.".into());
            }
            apply_turn_setup(state, data);
        }
        Action::SelectMinistry { ministry_idx } => {
            if state.phase != Phase::MinistrySelection {
                return Err("SelectMinistry is only valid during MinistrySelection phase.".into());
            }
            let p = state.active_player;
            let mdef = data
                .ministry_cards
                .get(*ministry_idx)
                .ok_or("Invalid ministry_idx")?;
            if mdef.faction != p || state.removed_ministries[*ministry_idx] {
                return Err("Ministry card is not available to active faction.".into());
            }
            if !mdef.available_eras.contains(&state.era) {
                return Err("Ministry card is not available in the current Era.".into());
            }

            let slot = if state.tracks(p).active_ministries[0].is_none() {
                0
            } else if state.tracks(p).active_ministries[1].is_none() {
                1
            } else {
                return Err("Active faction already selected 2 Ministry cards.".into());
            };
            if state
                .tracks(p)
                .active_ministries[0]
                .map_or(false, |s| s.ministry_idx == *ministry_idx)
            {
                return Err("Duplicate Ministry card selection.".into());
            }

            state.tracks_mut(p).active_ministries[slot] = Some(ActiveMinistrySlot {
                ministry_idx: *ministry_idx,
                is_revealed: false,
            });

            // Immediate M-20 Papacy-Hanover Negotiations trigger: remove M-4 Jacobite Uprisings & reveal M-20
            if mdef.id == "M-20" {
                if let Some(jac) = data.ministry_cards.iter().find(|c| c.id == "M-4") {
                    state.removed_ministries[jac.idx] = true;
                }
                state.reveal_ministry(p, "M-20", data);
            }

            // Advance selection: once active player fills both slots, mark done and hand off
            if state.tracks(p).active_ministries[1].is_some() {
                state.ministry_phase_done[p.idx()] = true;
                advance_after_ministry_step(state);
            }
        }
        Action::ExchangeMinistry {
            slot_idx,
            ministry_idx,
        } => {
            if state.phase != Phase::MinistrySelection {
                return Err("ExchangeMinistry is only valid during MinistrySelection phase.".into());
            }
            let p = state.active_player;
            if *slot_idx >= 2 {
                return Err("Invalid Ministry slot_idx (must be 0 or 1).".into());
            }
            if state.ministry_slot_exchanged[p.idx()][*slot_idx] {
                return Err("That face-down Ministry slot was already exchanged this turn.".into());
            }
            let existing = state.tracks(p).active_ministries[*slot_idx]
                .ok_or("Ministry slot is empty; use SelectMinistry instead.")?;
            if existing.is_revealed {
                return Err("Cannot exchange a revealed (face-up) Ministry card during Step 7b.".into());
            }
            let mdef = data
                .ministry_cards
                .get(*ministry_idx)
                .ok_or("Invalid ministry_idx")?;
            if mdef.faction != p || state.removed_ministries[*ministry_idx] {
                return Err("Replacement Ministry card is not available to active faction.".into());
            }
            if !mdef.available_eras.contains(&state.era) {
                return Err("Replacement Ministry card is not available in the current Era.".into());
            }
            if state
                .tracks(p)
                .active_ministries
                .iter()
                .flatten()
                .any(|s| s.ministry_idx == *ministry_idx)
            {
                return Err("Replacement Ministry card is already in play.".into());
            }

            state.tracks_mut(p).active_ministries[*slot_idx] = Some(ActiveMinistrySlot {
                ministry_idx: *ministry_idx,
                is_revealed: false,
            });
            state.ministry_slot_exchanged[p.idx()][*slot_idx] = true;

            if mdef.id == "M-20" {
                if let Some(jac) = data.ministry_cards.iter().find(|c| c.id == "M-4") {
                    state.removed_ministries[jac.idx] = true;
                }
                state.reveal_ministry(p, "M-20", data);
            }

            // If no more exchangeable face-down slots remain for this player, auto-complete their Step 7b
            let has_more_exchangeable = (0..2).any(|i| {
                !state.ministry_slot_exchanged[p.idx()][i]
                    && state.tracks(p).active_ministries[i]
                        .map_or(false, |s| !s.is_revealed)
            });
            if !has_more_exchangeable {
                state.ministry_phase_done[p.idx()] = true;
                advance_after_ministry_step(state);
            }
        }
        Action::FinishMinistryPhase => {
            if state.phase != Phase::MinistrySelection {
                return Err("FinishMinistryPhase is only valid during MinistrySelection phase.".into());
            }
            let p = state.active_player;
            if state.tracks(p).active_ministries[0].is_none()
                || state.tracks(p).active_ministries[1].is_none()
            {
                return Err("Must select 2 Ministry cards before finishing Ministry phase.".into());
            }
            state.ministry_phase_done[p.idx()] = true;
            advance_after_ministry_step(state);
        }
        Action::DraftInvestmentTile { tile_idx } => {
            if state.phase != Phase::ActionRoundSelectTile {
                return Err("DraftInvestmentTile only valid in ActionRoundSelectTile.".into());
            }
            let pos = state
                .available_tiles
                .iter()
                .position(|&t| t == *tile_idx)
                .ok_or("Selected Investment Tile is not in available_tiles.")?;
            state.available_tiles.remove(pos);
            state.selected_tile = Some(*tile_idx);

            let p = state.active_player;
            let draft_order = (state
                .turn_tiles
                .iter()
                .filter(|t| t.drafted_by == Some(p))
                .count() as u8)
                + 1;
            if let Some(slot) = state.turn_tiles.iter_mut().find(|t| t.tile_idx == *tile_idx) {
                slot.status = TurnTileStatus::Active;
                slot.drafted_by = Some(p);
                slot.draft_order = Some(draft_order);
            }

            let tdef = &data.investment_tiles[*tile_idx];
            state.dip_ap = tdef.diplomacy_ap;
            state.mil_ap = tdef.military_ap;
            state.econ_ap = tdef.economic_ap;
            state.active_major_action = Some(tdef.major_action);
            state.can_play_event = tdef.major_event;
            state.can_mil_upgrade = tdef.allows_military_upgrade;
            state.event_played_this_ar = false;
            state.advantage_used_this_ar = false;
            state.debt_taken_this_ar = 0;

            // Ministry start-of-AR passive AP bonuses
            if p == Faction::France && state.has_active_ministry(Faction::France, "M-24", data) {
                let (br_fur, fr_fur) = count_commodity_markets(state, Commodity::Furs, data);
                let (br_fish, fr_fish) = count_commodity_markets(state, Commodity::Fish, data);
                if (fr_fur + fr_fish) > (br_fur + br_fish) && state.econ_ap > 0 {
                    state.econ_ap = state.econ_ap.saturating_add(1);
                    state.reveal_ministry(Faction::France, "M-24", data);
                }
            }

            state.phase = Phase::ActionRoundPlayEvent;
        }
        Action::PlayEventCard { card_idx, pay_tp } => {
            if state.phase != Phase::ActionRoundPlayEvent {
                return Err("PlayEventCard only valid in ActionRoundPlayEvent.".into());
            }
            let p = state.active_player;
            let expected_zone = match p {
                Faction::Britain => CardZone::InBritainHand,
                Faction::France => CardZone::InFranceHand,
            };
            if *card_idx >= state.card_zones.len() || state.card_zones[*card_idx] != expected_zone {
                return Err("Card is not in active player's hand.".into());
            }
            if *pay_tp {
                if state.tracks(p).treaty_points < 1 {
                    return Err("Insufficient Treaty Points to play Event Card.".into());
                }
                state.tracks_mut(p).treaty_points -= 1;
            }

            let cdef = &data.event_cards[*card_idx];
            // Reveal M-25 (Condorcet) or M-8 (Bank of England) if their passive enabled this Event play
            if !state.can_play_event && state.has_active_ministry(p, "M-25", data) {
                state.reveal_ministry(p, "M-25", data);
            }
            let icon_matches_major = match (cdef.tile_match_icon, state.active_major_action) {
                (None, _) => true,
                (Some(req), Some(maj)) => req == maj,
                _ => false,
            };
            if !*pay_tp
                && !icon_matches_major
                && cdef.tile_match_icon == Some(ApType::Economic)
                && state.has_active_ministry(p, "M-8", data)
            {
                state.reveal_ministry(p, "M-8", data);
            }

            state.card_zones[*card_idx] = if cdef.remove_after_play {
                CardZone::RemovedFromGame
            } else {
                CardZone::InDiscardPile
            };
            state.event_played_this_ar = true;

            let eff = event_card_effect(cdef.number);
            let bonus_hit = execute_card_effect(state, p, &eff, data);

            // M-26 Lavoisier: +1 AP to Major/Minor action when Event bonus triggers
            if bonus_hit && state.has_active_ministry(p, "M-26", data) {
                if let Some(maj) = state.active_major_action {
                    match maj {
                        ApType::Diplomacy => state.dip_ap = state.dip_ap.saturating_add(1),
                        ApType::Military => state.mil_ap = state.mil_ap.saturating_add(1),
                        ApType::Economic => state.econ_ap = state.econ_ap.saturating_add(1),
                    }
                    state.reveal_ministry(p, "M-26", data);
                }
            }

            if state.phase != Phase::GameOver {
                state.phase = Phase::ActionRoundSpendAp;
            }
        }
        Action::SkipEvent => {
            if state.phase != Phase::ActionRoundPlayEvent {
                return Err("SkipEvent only valid in ActionRoundPlayEvent.".into());
            }
            state.phase = Phase::ActionRoundSpendAp;
        }
        Action::ShiftSpace { space_idx, ap_type } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("ShiftSpace only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if *space_idx >= state.spaces.len() || !is_space_unlocked(state, *space_idx, data) {
                return Err("Space is invalid or locked in current Era.".into());
            }
            let cost = shift_space_cost(state, p, *space_idx, data);
            spend_ap(state, *ap_type, cost)?;

            // Reveal Ministry if a shift cost discount applied on this space
            if p == Faction::Britain {
                let sdef = &data.spaces[*space_idx];
                if state.spaces[*space_idx].alignment == Alignment::Neutral
                    && (sdef.name.starts_with("Scotland") || sdef.name.starts_with("Ireland"))
                    && state.has_active_ministry(Faction::Britain, "M-6", data)
                {
                    state.reveal_ministry(Faction::Britain, "M-6", data);
                }
                if (sdef.name.starts_with("Sons of Liberty") || sdef.name.starts_with("USA"))
                    && state.has_active_ministry(Faction::Britain, "M-22", data)
                {
                    state.reveal_ministry(Faction::Britain, "M-22", data);
                }
            }

            let own_align = Alignment::from_faction(p);
            let sstate = &mut state.spaces[*space_idx];
            if sstate.alignment == Alignment::Neutral || sstate.alignment == Alignment::Spain {
                sstate.alignment = own_align;
                sstate.fort_damaged = false;
            } else if sstate.alignment != own_align {
                // Unflag opponent's space (returns to Neutral; removes Huguenot marker if Britain captures)
                sstate.alignment = Alignment::Neutral;
                sstate.huguenot_marker = false;
            }
            state.recompute_advantage_owners(data);
        }
        Action::BuildOrRepairFort { space_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("BuildOrRepairFort only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            let own_align = Alignment::from_faction(p);
            let sstate = state.spaces[*space_idx];
            if sstate.alignment == own_align && sstate.fort_damaged {
                spend_ap(state, ApType::Military, 2)?;
                state.spaces[*space_idx].fort_damaged = false;
            } else {
                let cost = shift_space_cost(state, p, *space_idx, data);
                spend_ap(state, ApType::Military, cost)?;
            if cost < 4 {
                match p {
                    Faction::Britain => {
                        if !state.reveal_ministry(Faction::Britain, "M-10", data) {
                            state.reveal_ministry(Faction::Britain, "M-15", data);
                        }
                    }
                    Faction::France => {
                        state.reveal_ministry(Faction::France, "M-11", data);
                    }
                }
            }
                state.spaces[*space_idx].alignment = own_align;
                state.spaces[*space_idx].fort_damaged = false;
            }
        }
        Action::DeploySquadron { space_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("DeploySquadron only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.tracks(p).navy_box_squadrons == 0 {
                return Err("No Squadrons available in Navy Box.".into());
            }
            spend_ap(state, ApType::Military, 1)?;
            state.tracks_mut(p).navy_box_squadrons -= 1;

            // If enemy Squadron was there, return it to enemy's Navy Box
            if let Some(prev) = state.spaces[*space_idx].squadron {
                if prev != p {
                    state.tracks_mut(prev).navy_box_squadrons += 1;
                }
            }
            state.spaces[*space_idx].squadron = Some(p);
        }
        Action::ConstructSquadron => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("ConstructSquadron only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            let cost = squadron_construct_cost(state, p, data);
            if state.tracks(p).unbuilt_squadrons == 0 {
                return Err("No unbuilt Squadrons remaining.".into());
            }
            spend_ap(state, ApType::Military, cost)?;
            if cost < 4 {
                match p {
                    Faction::Britain => {
                        if !state.reveal_ministry(Faction::Britain, "M-10", data) {
                            state.reveal_ministry(Faction::Britain, "M-15", data);
                        }
                    }
                    Faction::France => {
                        state.reveal_ministry(Faction::France, "M-11", data);
                    }
                }
            }
            let t = state.tracks_mut(p);
            t.unbuilt_squadrons -= 1;
            t.navy_box_squadrons += 1;
        }
        Action::RemoveConflict { space_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("RemoveConflict only valid in ActionRoundSpendAp.".into());
            }
            if state.spaces[*space_idx].conflict_markers == 0 {
                return Err("No Conflict marker present on space.".into());
            }
            spend_ap(state, ApType::Military, 1)?;
            state.spaces[*space_idx].conflict_markers -= 1;
        }
        Action::BuyBonusWarTile => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("BuyBonusWarTile only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.tracks(p).bonus_war_tiles_assigned >= 12 {
                return Err("Already at maximum Bonus War Tiles for next War.".into());
            }
            if state.can_mil_upgrade {
                state.can_mil_upgrade = false;
            } else {
                spend_ap(state, ApType::Military, 1)?;
            }
            state.tracks_mut(p).bonus_war_tiles_assigned += 1;
        }
        Action::ReduceDebt { ap_type } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("ReduceDebt only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.tracks(p).debt == 0 {
                return Err("Debt is already 0.".into());
            }
            spend_ap(state, *ap_type, 2)?;
            state.reduce_debt(p, 1);
        }
        Action::TakeDebtForAp { ap_type } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("TakeDebtForAp only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.debt_taken_this_ar >= 2 || state.tracks(p).debt >= state.tracks(p).debt_limit {
                return Err("Cannot take more Debt this Action Round.".into());
            }
            state.debt_taken_this_ar += 1;
            state.add_debt(p, 1, data);
            // M-23 Turgot: first Debt taken per AR grants +1 extra AP if FR has more Available Debt
            let extra = if p == Faction::France
                && state.debt_taken_this_ar == 1
                && state.has_active_ministry(Faction::France, "M-23", data)
                && state.available_debt(Faction::France) > state.available_debt(Faction::Britain)
            {
                state.reveal_ministry(Faction::France, "M-23", data);
                2
            } else {
                1
            };
            match ap_type {
                ApType::Diplomacy => state.dip_ap = state.dip_ap.saturating_add(extra),
                ApType::Military => state.mil_ap = state.mil_ap.saturating_add(extra),
                ApType::Economic => state.econ_ap = state.econ_ap.saturating_add(extra),
            }
        }
        Action::ActivateAdvantage { advantage_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("ActivateAdvantage only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.advantage_used_this_ar {
                return Err("Already activated an Advantage this Action Round.".into());
            }
            let ast = state
                .advantages
                .get(*advantage_idx)
                .ok_or("Invalid advantage_idx")?;
            if ast.owner != Some(p) || ast.acquired_this_turn || ast.is_exhausted {
                return Err("Advantage is not owned, was acquired this turn, or is already exhausted.".into());
            }
            state.advantages[*advantage_idx].is_exhausted = true;
            state.advantage_used_this_ar = true;

            // Grant region-appropriate immediate Advantage benefit (+1 AP or +1 TP)
            let adv_def = &data.advantages[*advantage_idx];
            match adv_def.region {
                Region::Europe => {
                    state.dip_ap = state.dip_ap.saturating_add(1);
                    // M-13 Pompadour & Du Barry: +1 TP on first Europe Advantage exhausted per AR
                    if p == Faction::France && state.has_active_ministry(Faction::France, "M-13", data) {
                        state.tracks_mut(Faction::France).treaty_points += 1;
                        state.reveal_ministry(Faction::France, "M-13", data);
                    }
                }
                Region::NorthAmerica | Region::Caribbean => {
                    state.econ_ap = state.econ_ap.saturating_add(1);
                }
                Region::India => {
                    state.tracks_mut(p).treaty_points += 1;
                }
                _ => {}
            }
            // M-19 James Watt: +1 TP when opponent exhausts an Advantage
            if state.has_active_ministry(p.opponent(), "M-19", data) {
                state.tracks_mut(p.opponent()).treaty_points += 1;
                state.reveal_ministry(p.opponent(), "M-19", data);
            }
        }
        Action::EndActionRound => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("EndActionRound only valid in ActionRoundSpendAp.".into());
            }
            if let Some(tid) = state.selected_tile.take() {
                state.discarded_tiles.push(tid);
                if let Some(slot) = state.turn_tiles.iter_mut().find(|t| t.tile_idx == tid) {
                    slot.status = match slot.drafted_by.unwrap_or(state.active_player) {
                        Faction::Britain => TurnTileStatus::UsedByBritain,
                        Faction::France => TurnTileStatus::UsedByFrance,
                    };
                }
            }
            state.dip_ap = 0;
            state.mil_ap = 0;
            state.econ_ap = 0;
            state.active_major_action = None;
            state.can_play_event = false;
            state.can_mil_upgrade = false;

            // End after 8 Action Rounds (4 per player) or if Investment Tile pool is empty
            if state.action_round >= 8 || state.available_tiles.is_empty() {
                state.phase = Phase::Scoring;
            } else {
                state.action_round += 1;
                state.active_player = state.active_player.opponent();
                state.phase = Phase::ActionRoundSelectTile;
            }
        }
        Action::ResolveScoring => {
            if state.phase != Phase::Scoring {
                return Err("ResolveScoring only valid in Scoring phase.".into());
            }
            apply_end_of_turn_scoring(state, data);
        }
        Action::ResolveWar => {
            if state.phase != Phase::WarResolution {
                return Err("ResolveWar only valid in WarResolution phase.".into());
            }
            apply_war_resolution(state, data);
        }
    }
    Ok(())
}

fn spend_ap(state: &mut GameState, ap_type: ApType, cost: u8) -> Result<(), String> {
    let slot = match ap_type {
        ApType::Diplomacy => &mut state.dip_ap,
        ApType::Military => &mut state.mil_ap,
        ApType::Economic => &mut state.econ_ap,
    };
    if *slot < cost {
        return Err(format!("Insufficient {:?} AP: have {}, need {}", ap_type, *slot, cost));
    }
    *slot -= cost;
    Ok(())
}

/// Draws `count` Event Cards for `faction`, reshuffling the discard pile if needed.
pub fn draw_event_cards(state: &mut GameState, faction: Faction, count: usize) {
    let dest = match faction {
        Faction::Britain => CardZone::InBritainHand,
        Faction::France => CardZone::InFranceHand,
    };
    for _ in 0..count {
        if state.draw_deck_order.is_empty() {
            // Reshuffle InDiscardPile into InDrawDeck
            let mut reshuffle = Vec::new();
            for (idx, z) in state.card_zones.iter_mut().enumerate() {
                if *z == CardZone::InDiscardPile {
                    *z = CardZone::InDrawDeck;
                    reshuffle.push(idx);
                }
            }
            state.rng.shuffle(&mut reshuffle);
            state.draw_deck_order = reshuffle;
        }
        if let Some(card_idx) = state.draw_deck_order.pop() {
            state.card_zones[card_idx] = dest;
        } else {
            break;
        }
    }
}

fn apply_turn_setup(state: &mut GameState, data: &GameData) {
    let new_era = Era::for_turn(state.turn);
    if new_era != state.era {
        state.era = new_era;
        // Shuffle newly unlocked Era Event Cards into draw deck
        for card in &data.event_cards {
            if card.era == new_era && state.card_zones[card.idx] == CardZone::FutureEraPool {
                state.card_zones[card.idx] = CardZone::InDrawDeck;
                state.draw_deck_order.push(card.idx);
            }
        }
        state.rng.shuffle(&mut state.draw_deck_order);
        // Reset Ministry exhaustion on Era transition
        state.ministries_exhausted_prev_turn.fill(false);
    }

    // Reveal 3 random Global Demand commodities for this turn
    let mut comms = Commodity::ALL.to_vec();
    state.rng.shuffle(&mut comms);
    state.global_demand = comms.into_iter().take(3).collect();

    // Regional Award Tile Era Setup & Reveal:
    // - Turns 1, 3, 5 (start of an Era): randomly distribute all 8 Award tiles across the 4 regions
    //   as 2 per box (Top = revealed face-up, Bottom = face-down).
    // - Turns 2, 4, 6 (second turn of an Era): reveal the remaining Bottom tile in each box.
    let is_era_start_turn = state.turn % 2 == 1;
    if is_era_start_turn {
        let mut pool = AwardTileKind::ERA_POOL;
        state.rng.shuffle(&mut pool);
        for i in 0..4 {
            state.region_awards[i] = RegionAwardBox {
                top: Some(RegionAwardSlot {
                    tile: pool[i * 2],
                    is_revealed: true,
                }),
                bottom: Some(RegionAwardSlot {
                    tile: pool[i * 2 + 1],
                    is_revealed: false,
                }),
            };
        }
    } else {
        let has_any_bottom = state.region_awards.iter().any(|b| b.bottom.is_some());
        if has_any_bottom {
            for bx in &mut state.region_awards {
                bx.top = None;
                if let Some(bot) = &mut bx.bottom {
                    bot.is_revealed = true;
                }
            }
        } else {
            // Defensive fallback if jumping directly into Turn 2/4/6 without prior Turn 1/3/5 setup
            let mut pool = AwardTileKind::ERA_POOL;
            state.rng.shuffle(&mut pool);
            for i in 0..4 {
                state.region_awards[i] = RegionAwardBox {
                    top: None,
                    bottom: Some(RegionAwardSlot {
                        tile: pool[i],
                        is_revealed: true,
                    }),
                };
            }
        }
    }

    // Deal 9 Investment Tiles face-up (official Imperial Struggle Peace Turn pool: 9 tiles for 8 ARs)
    let mut tile_pool: Vec<usize> = (0..data.investment_tiles.len()).collect();
    state.rng.shuffle(&mut tile_pool);
    state.available_tiles = tile_pool.into_iter().take(9).collect();
    state.turn_tiles = state
        .available_tiles
        .iter()
        .map(|&tile_idx| TurnTileSlot {
            tile_idx,
            status: TurnTileStatus::Available,
            drafted_by: None,
            draft_order: None,
        })
        .collect();
    state.discarded_tiles.clear();
    state.selected_tile = None;

    // Peace Step 6b (2nd Printing 4.1.6): Deal 3 Event Cards to each player, then discard down to 3.
    for faction in [Faction::Britain, Faction::France] {
        draw_event_cards(state, faction, 3);
        trim_hand_to_limit(state, faction, 3, data);
    }

    // Determine Initiative: Turn 1 France; subsequent turns player further behind in VP
    if state.turn > 1 {
        state.initiative = if state.vp < 15 {
            Faction::Britain
        } else if state.vp > 15 {
            Faction::France
        } else {
            state.initiative.opponent()
        };
    }

    // Peace Step 7 (2nd Printing 4.1.7):
    // - Step 7a (Turns 1, 3, 5 — first Peace Turn of an Era): Clear prior Era Ministries and select 2 face-down.
    // - Step 7b (Turns 2, 4, 6 — second Peace Turn of an Era): Retain active Ministries; face-up cards stay locked,
    //   and players may optionally exchange any still face-down (`is_revealed == false`) Ministry card.
    state.ministry_phase_done = [false, false];
    state.ministry_slot_exchanged = [[false, false], [false, false]];

    let is_first_turn_of_era = state.turn % 2 == 1;
    if is_first_turn_of_era {
        for f in [Faction::Britain, Faction::France] {
            let t = state.tracks_mut(f);
            t.active_ministries = [None, None];
            t.ministry_used_this_turn = [false, false];
        }
        state.active_player = state.initiative;
        state.phase = Phase::MinistrySelection;
    } else {
        for f in [Faction::Britain, Faction::France] {
            let t = state.tracks_mut(f);
            t.ministry_used_this_turn = [false, false];
            let has_face_down_or_empty = t
                .active_ministries
                .iter()
                .any(|slot| slot.map_or(true, |s| !s.is_revealed));
            if !has_face_down_or_empty {
                state.ministry_phase_done[f.idx()] = true;
            }
        }
        state.phase = Phase::MinistrySelection;
        advance_after_ministry_step(state);
    }
}

fn advance_after_ministry_step(state: &mut GameState) {
    let init = state.initiative;
    let opp = init.opponent();
    if !state.ministry_phase_done[init.idx()] {
        state.active_player = init;
        state.phase = Phase::MinistrySelection;
    } else if !state.ministry_phase_done[opp.idx()] {
        state.active_player = opp;
        state.phase = Phase::MinistrySelection;
    } else {
        state.phase = Phase::ActionRoundSelectTile;
        state.action_round = 1;
        state.active_player = state.initiative;
    }
}

/// Peace Step 6b helper: if `faction` holds more than `max_hand` Event cards after drawing 3,
/// discard excess cards to `CardZone::InDiscardPile` (preferring to keep current-era and
/// faction-aligned cards).
fn trim_hand_to_limit(state: &mut GameState, faction: Faction, max_hand: usize, data: &GameData) {
    let mut hand = state.hand_cards(faction);
    if hand.len() <= max_hand {
        return;
    }
    // Sort weakest discard candidates first: older Era cards, then cards without a dedicated effect for `faction`
    hand.sort_by_key(|&c_idx| {
        let c = &data.event_cards[c_idx];
        let era_rank: u8 = if c.era < state.era { 0 } else { 1 };
        let has_own_eff: u8 = match faction {
            Faction::Britain => u8::from(c.britain_effect.is_some()),
            Faction::France => u8::from(c.france_effect.is_some()),
        };
        (era_rank, has_own_eff, c_idx)
    });
    let to_discard = hand.len() - max_hand;
    for &c_idx in hand.iter().take(to_discard) {
        state.card_zones[c_idx] = CardZone::InDiscardPile;
    }
}

/// Checks Peace Step 13 / War Step 2 sudden-death VP victory thresholds (0 = France, 30 = Britain).
/// Returns `true` if the game ended immediately.
fn check_vp_instant_victory(state: &mut GameState) -> bool {
    if state.phase == Phase::GameOver {
        return true;
    }
    if state.vp == 0 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::France);
        return true;
    }
    if state.vp >= 30 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::Britain);
        return true;
    }
    false
}

fn apply_end_of_turn_scoring(state: &mut GameState, data: &GameData) {
    // Peace Step 10 (2nd Printing 4.1.10): Reduce Treaty Points —
    // Each player forfeits all Treaty Points in excess of 4 BEFORE Scoring.
    for f in [Faction::Britain, Faction::France] {
        let t = state.tracks_mut(f);
        if t.treaty_points > 4 {
            t.treaty_points = 4;
        }
    }

    // Peace Step 12 — 1. Score all 4 Regional Award Tiles (Top tile on Turns 1/3/5, Bottom tile on Turns 2/4/6)
    let mut br_awards_won: u8 = 0;
    let mut fr_awards_won: u8 = 0;
    for region in Region::MAP_REGIONS {
        let r_idx = region.idx().unwrap_or(0);
        // Take and remove the active tile (Top first on odd turns, Bottom on even turns)
        let scored_tile = if let Some(top) = state.region_awards[r_idx].top.take() {
            top.tile
        } else if let Some(bot) = state.region_awards[r_idx].bottom.take() {
            bot.tile
        } else {
            AwardTileKind::Award1
        };

        let br = count_region_flags(state, region, Faction::Britain, data);
        let fr = count_region_flags(state, region, Faction::France, data);
        let margin = br.abs_diff(fr);
        let min_margin = scored_tile.min_margin();

        let mut base_vp: i8 = scored_tile.vp();
        let base_tp: u8 = scored_tile.tp();

        if br > fr && margin >= min_margin {
            br_awards_won += 1;
            if region == Region::Europe && state.has_active_ministry(Faction::Britain, "M-18", data) {
                base_vp += 1;
                state.reveal_ministry(Faction::Britain, "M-18", data);
            }
            if base_vp > 0 {
                state.score_vp_for(Faction::Britain, base_vp);
            }
            if base_tp > 0 {
                state.tracks_mut(Faction::Britain).treaty_points += base_tp;
            }
        } else if fr > br && margin >= min_margin {
            fr_awards_won += 1;
            if region == Region::Europe {
                if state.has_active_ministry(Faction::France, "M-3", data) {
                    base_vp += 1;
                    state.reveal_ministry(Faction::France, "M-3", data);
                }
                if state.has_active_ministry(Faction::Britain, "M-18", data) {
                    base_vp = (base_vp - 1).max(0);
                    state.reveal_ministry(Faction::Britain, "M-18", data);
                }
            }
            if base_vp > 0 {
                state.score_vp_for(Faction::France, base_vp);
            }
            if base_tp > 0 {
                state.tracks_mut(Faction::France).treaty_points += base_tp;
            }
            if region == Region::India && state.has_active_ministry(Faction::France, "M-12", data) {
                state.tracks_mut(Faction::France).treaty_points += 1;
                state.reveal_ministry(Faction::France, "M-12", data);
            }
        }
        if state.phase == Phase::GameOver {
            return;
        }
    }

    // Peace Step 12 — 2. Score all 3 Global Demand commodities
    let mut br_gd_won: u8 = 0;
    let mut fr_gd_won: u8 = 0;
    let demands = state.global_demand.clone();
    let total_gd = demands.len() as u8;
    for comm in demands {
        let (br, fr) = count_commodity_markets(state, comm, data);
        let (vp_val, tp_val, debt_red) = comm.demand_reward(state.era);
        if br > fr {
            br_gd_won += 1;
            state.score_vp_for(Faction::Britain, vp_val);
            state.tracks_mut(Faction::Britain).treaty_points += tp_val;
            state.reduce_debt(Faction::Britain, debt_red);
        } else if fr > br {
            fr_gd_won += 1;
            state.score_vp_for(Faction::France, vp_val);
            state.tracks_mut(Faction::France).treaty_points += tp_val;
            state.reduce_debt(Faction::France, debt_red);
            if matches!(comm, Commodity::Cotton | Commodity::Spice)
                && state.has_active_ministry(Faction::France, "M-12", data)
            {
                state.tracks_mut(Faction::France).treaty_points += 1;
                state.reveal_ministry(Faction::France, "M-12", data);
            }
        }
        if state.phase == Phase::GameOver {
            return;
        }
    }

    // Peace Step 12 — 3. Ministry end-of-turn scoring passives
    // M-2 John Law: France reduces Debt by 1 (or 2 if controlling Scotland)
    if state.has_active_ministry(Faction::France, "M-2", data) {
        let scot = crate::effects::count_country_flags(state, "Scotland", Faction::France, data);
        state.reduce_debt(Faction::France, if scot > 0 { 2 } else { 1 });
        state.reveal_ministry(Faction::France, "M-2", data);
    }
    // M-7 East India Company: Britain scores +1 VP per unexhausted trade Advantage (max 3)
    if state.has_active_ministry(Faction::Britain, "M-7", data) {
        let mut trade_advs = 0i8;
        for name in ["Textiles", "Silk", "Fruit", "Fur Trade", "Rum"] {
            if let Some(&a_idx) = data.advantage_by_name.get(name) {
                let st = state.advantages[a_idx];
                if st.owner == Some(Faction::Britain) && !st.is_exhausted {
                    trade_advs += 1;
                }
            }
        }
        if trade_advs > 0 {
            state.reveal_ministry(Faction::Britain, "M-7", data);
            state.score_vp_for(Faction::Britain, trade_advs.min(3));
            if state.phase == Phase::GameOver {
                return;
            }
        }
    }

    // Peace Step 13 (2nd Printing 4.1.13): Victory Check Phase —
    // Instant victory on VP threshold (0/30) OR sweeping all 4 Regional Awards AND all 3 Global Demand.
    if check_vp_instant_victory(state) {
        return;
    }
    if total_gd == 3 && br_awards_won == 4 && br_gd_won == 3 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::Britain);
        return;
    }
    if total_gd == 3 && fr_awards_won == 4 && fr_gd_won == 3 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::France);
        return;
    }

    // Peace Step 14 (Reset Phase): refresh all Advantages (clear exhausted & acquired_this_turn)
    for adv in &mut state.advantages {
        adv.is_exhausted = false;
        adv.acquired_this_turn = false;
    }
    state.ministries_exhausted_prev_turn.fill(false);
    for f in [Faction::Britain, Faction::France] {
        for slot in state.tracks(f).active_ministries.into_iter().flatten() {
            state.ministries_exhausted_prev_turn[slot.ministry_idx] = true;
        }
    }

    // Transition to War Turn if scheduled, otherwise next Peace Turn or Final Victory Check
    if let Some(war) = WarCode::after_turn(state.turn) {
        state.pending_war = Some(war);
        state.phase = Phase::WarResolution;
    } else if state.turn >= 6 {
        finalize_game_winner(state);
    } else {
        state.turn += 1;
        state.phase = Phase::TurnSetup;
    }
}

fn apply_war_resolution(state: &mut GameState, data: &GameData) {
    let war = match state.pending_war.take() {
        Some(w) => w,
        None => {
            state.phase = Phase::TurnSetup;
            return;
        }
    };

    // Gather each faction's Basic War Tile pool (16 tiles) and this War's Bonus War Tile pool (12 tiles)
    let mut br_basic: Vec<usize> = data
        .war_tiles
        .iter()
        .filter(|t| t.is_basic && t.faction == Faction::Britain)
        .map(|t| t.idx)
        .collect();
    let mut fr_basic: Vec<usize> = data
        .war_tiles
        .iter()
        .filter(|t| t.is_basic && t.faction == Faction::France)
        .map(|t| t.idx)
        .collect();
    let mut br_bonus: Vec<usize> = data
        .war_tiles
        .iter()
        .filter(|t| !t.is_basic && t.faction == Faction::Britain && t.war_code == Some(war))
        .map(|t| t.idx)
        .collect();
    let mut fr_bonus: Vec<usize> = data
        .war_tiles
        .iter()
        .filter(|t| !t.is_basic && t.faction == Faction::France && t.war_code == Some(war))
        .map(|t| t.idx)
        .collect();

    state.rng.shuffle(&mut br_basic);
    state.rng.shuffle(&mut fr_basic);
    state.rng.shuffle(&mut br_bonus);
    state.rng.shuffle(&mut fr_bonus);

    let br_bonus_cnt = state.tracks(Faction::Britain).bonus_war_tiles_assigned as usize;
    let fr_bonus_cnt = state.tracks(Faction::France).bonus_war_tiles_assigned as usize;

    let theater_tags = war.theater_tags();
    let mut total_vp_swing: i8 = 0;

    for (t_idx, tag) in theater_tags.iter().enumerate() {
        let mut br_str: i16 = 0;
        let mut fr_str: i16 = 0;

        // 1. Controlled spaces in this War Theater (undamaged Forts count +2, Alliances/spaces +1)
        if let Some(sp_list) = data.spaces_by_war_theater.get(tag) {
            for &s_idx in sp_list {
                let sd = &data.spaces[s_idx];
                let st = &state.spaces[s_idx];
                let val: i16 = if sd.category == SpaceCategory::Fort && !st.fort_damaged {
                    2
                } else {
                    1
                };
                match st.alignment {
                    Alignment::Britain => br_str += val,
                    Alignment::France => fr_str += val,
                    _ => {}
                }
            }
        }

        // 2. Basic War Tile (1 per theater per faction)
        if let Some(&bt_idx) = br_basic.get(t_idx) {
            let wt = &data.war_tiles[bt_idx];
            br_str += wt.strength as i16;
            apply_war_tile_bonus_effect(state, Faction::Britain, wt.bonus_effect, data);
        }
        if let Some(&bt_idx) = fr_basic.get(t_idx) {
            let wt = &data.war_tiles[bt_idx];
            fr_str += wt.strength as i16;
            apply_war_tile_bonus_effect(state, Faction::France, wt.bonus_effect, data);
        }

        // 3. Distribute Bonus War Tiles across theaters round-robin
        for b_i in 0..br_bonus_cnt {
            if b_i % theater_tags.len() == t_idx {
                if let Some(&wt_idx) = br_bonus.get(b_i) {
                    let wt = &data.war_tiles[wt_idx];
                    br_str += wt.strength as i16;
                    apply_war_tile_bonus_effect(state, Faction::Britain, wt.bonus_effect, data);
                }
            }
        }
        for b_i in 0..fr_bonus_cnt {
            if b_i % theater_tags.len() == t_idx {
                if let Some(&wt_idx) = fr_bonus.get(b_i) {
                    let wt = &data.war_tiles[wt_idx];
                    fr_str += wt.strength as i16;
                    apply_war_tile_bonus_effect(state, Faction::France, wt.bonus_effect, data);
                }
            }
        }

        // 4. Byng Marker (+1 to first theater if owned)
        if t_idx == 0 {
            if let Some(owner) = state.byng_marker_owner {
                match owner {
                    Faction::Britain => br_str += 1,
                    Faction::France => fr_str += 1,
                }
            }
        }

        // 5. Theater Spoils (winner gains 2 VP + 1 TP; tie = 0 VP)
        if br_str > fr_str {
            state.score_vp_for(Faction::Britain, 2);
            state.tracks_mut(Faction::Britain).treaty_points += 1;
            total_vp_swing += 2;
        } else if fr_str > br_str {
            state.score_vp_for(Faction::France, 2);
            state.tracks_mut(Faction::France).treaty_points += 1;
            total_vp_swing -= 2;
        }

        if check_vp_instant_victory(state) {
            state.last_war_vp_swing = total_vp_swing;
            return;
        }
    }

    state.last_war_vp_swing = total_vp_swing;

    // War Step 2 (2nd Printing 4.2.2): Victory Check Phase immediately after War Resolution
    if check_vp_instant_victory(state) {
        return;
    }

    // War Step 3-4: Cleanup & advance to next Peace Turn (or GameOver if Turn 6 completed)
    state.byng_marker_owner = None;
    state.tracks_mut(Faction::Britain).bonus_war_tiles_assigned = 0;
    state.tracks_mut(Faction::France).bonus_war_tiles_assigned = 0;

    // Advance to next Peace Turn (or GameOver if Turn 6 completed)
    if state.turn >= 6 {
        finalize_game_winner(state);
    } else {
        state.turn += 1;
        state.phase = Phase::TurnSetup;
    }
}

fn apply_war_tile_bonus_effect(
    state: &mut GameState,
    faction: Faction,
    effect: WarTileBonusEffect,
    data: &GameData,
) {
    let opp = faction.opponent();
    let opp_align = Alignment::from_faction(opp);
    match effect {
        WarTileBonusEffect::None => {}
        WarTileBonusEffect::OpponentDebt1 => {
            state.add_debt(opp, 1, data);
        }
        WarTileBonusEffect::DamageFortOrReturnSquadron => {
            // Prefer returning a deployed opponent Squadron to Navy Box, else damage an opponent Fort
            for &idx in &data.map_space_indices {
                if data.spaces[idx].category == SpaceCategory::Naval
                    && state.spaces[idx].squadron == Some(opp)
                {
                    state.spaces[idx].squadron = None;
                    state.tracks_mut(opp).navy_box_squadrons += 1;
                    return;
                }
            }
            for &idx in &data.map_space_indices {
                if data.spaces[idx].category == SpaceCategory::Fort
                    && state.spaces[idx].alignment == opp_align
                    && !state.spaces[idx].fort_damaged
                {
                    state.spaces[idx].fort_damaged = true;
                    return;
                }
            }
        }
        WarTileBonusEffect::OpponentUnflagSpace => {
            for &idx in &data.map_space_indices {
                let cat = data.spaces[idx].category;
                if matches!(cat, SpaceCategory::Political | SpaceCategory::Market)
                    && state.spaces[idx].alignment == opp_align
                {
                    state.spaces[idx].alignment = Alignment::Neutral;
                    state.recompute_advantage_owners(data);
                    return;
                }
            }
        }
    }
}

fn finalize_game_winner(state: &mut GameState) {
    state.phase = Phase::GameOver;
    if state.vp > 15 {
        state.winner = Some(Faction::Britain);
    } else if state.vp < 15 {
        state.winner = Some(Faction::France);
    } else {
        // Tie-breaker at 15 VP: faction with lower Debt wins (Britain wins exact tie)
        let br_d = state.tracks(Faction::Britain).debt;
        let fr_d = state.tracks(Faction::France).debt;
        state.winner = if fr_d < br_d {
            Some(Faction::France)
        } else {
            Some(Faction::Britain)
        };
    }
}

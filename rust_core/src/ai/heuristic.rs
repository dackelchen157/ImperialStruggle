use crate::data::{
    Alignment, ApType, Faction, GameData, Region, SpaceCategory, SpaceSubCategory, WarCode,
};
use crate::effects::{count_commodity_markets, count_region_flags};
use crate::rules::{shift_space_cost, Action};
use crate::state::{GameState, Phase};

/// Evaluates `state` from `faction`'s perspective, returning a calibrated win
/// probability in `[0.0, 1.0]` (`1.0` = guaranteed win, `0.0` = guaranteed loss).
pub fn evaluate_state(state: &GameState, faction: Faction, data: &GameData) -> f64 {
    if state.phase == Phase::GameOver {
        return match state.winner {
            Some(w) if w == faction => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
    }

    let score = raw_strategic_score(state, faction, data);
    // Smooth logistic map calibrated so +/- 25 strategic points ≈ 90% win probability
    1.0 / (1.0 + (-score / 11.5).exp())
}

/// Computes an unbounded, symmetric strategic score (`raw(Britain) == -raw(France)`)
/// combining VP margin & Sudden Death urgency, Region Awards, Global Demand,
/// War Theater readiness, and Economic Health.
pub fn raw_strategic_score(state: &GameState, faction: Faction, data: &GameData) -> f64 {
    let sign = match faction {
        Faction::Britain => 1.0,
        Faction::France => -1.0,
    };

    // 1. Current VP Margin & Sudden Death Proximity (0 = BR auto-win, 30 = FR auto-win)
    let vp_margin = (15.0 - state.vp as f64) * sign;
    let mut score = vp_margin * 2.8;

    // Non-linear Sudden Death urgency bonus when either side gets within 6 VP of 0/30
    if vp_margin >= 9.0 {
        let excess = vp_margin - 8.0;
        score += excess * excess * 0.65;
    } else if vp_margin <= -9.0 {
        let excess = (-vp_margin) - 8.0;
        score -= excess * excess * 0.65;
    }

    // 2. Projected Region Award Dominance (Europe, North America, Caribbean, India)
    // Uses the currently face-up Award tile's exact VP, TP, and required margin (+2 for Award_3/Award_2, +1 otherwise).
    for region in Region::MAP_REGIONS {
        let br_flags = count_region_flags(state, region, Faction::Britain, data) as i32;
        let fr_flags = count_region_flags(state, region, Faction::France, data) as i32;
        let diff = (br_flags - fr_flags) * (sign as i32);

        let active_award = state.active_revealed_award(region);
        let min_margin = active_award.map_or(1, |a| a.min_margin() as i32);
        let mut award_vp = active_award.map_or(1.5, |a| a.vp() as f64);
        let award_tp = active_award.map_or(0.0, |a| a.tp() as f64);

        // Award value (accounts for M-3 Court of the Sun King & M-18 Samuel Johnson in Europe)
        if region == Region::Europe {
            if state.has_active_ministry(Faction::Britain, "M-18", data) && faction == Faction::Britain {
                award_vp += 1.0;
            }
            if state.has_active_ministry(Faction::France, "M-3", data) && faction == Faction::France {
                award_vp += 1.0;
            }
        }

        let award_value = award_vp + award_tp * 1.15;
        let award_weight = if state.action_round >= 6 { 2.6 } else { 1.9 };

        if diff >= min_margin {
            score += award_value * award_weight;
        } else if diff <= -min_margin {
            score -= award_value * award_weight;
        } else if min_margin >= 2 {
            // When Award_3 or Award_2 (+2 margin required) is face-up, reward stepping from 0 -> +1
            // so the AI actively pushes for the +2 margin (and penalize falling to -1)
            if diff == 1 {
                score += award_value * award_weight * 0.48;
            } else if diff == -1 {
                score -= award_value * award_weight * 0.48;
            }
        }

        // Marginal value per extra flag (higher per-flag weight when chasing a +2 margin Award_3 / Award_2)
        let flag_scale = if min_margin >= 2 { 0.80 } else { 0.55 };
        score += (diff.clamp(-5, 5) as f64) * flag_scale;
    }

    // 3. Global Demand Commodity Control (3 active commodities this turn)
    let gd_weight = if state.action_round >= 5 { 2.2 } else { 1.6 };
    for &comm in &state.global_demand {
        let (br_m, fr_m) = count_commodity_markets(state, comm, data);
        let diff = (br_m as i32 - fr_m as i32) * (sign as i32);
        let (vp_val, tp_val, debt_delta) = comm.demand_reward(state.era);
        let total_reward = vp_val as f64 * 1.0 + tp_val as f64 * 0.45 - debt_delta as f64 * 0.45;
        if diff > 0 {
            score += total_reward * gd_weight;
        } else if diff < 0 {
            score -= total_reward * gd_weight;
        }
        score += (diff.clamp(-3, 3) as f64) * 0.35;
    }

    // 4. Upcoming War Theater Readiness
    // Weight significantly higher on War turns (Turns 1, 3, 4, 5) than peaceful turns (2, 6).
    let (next_war, war_urgency) = match WarCode::after_turn(state.turn) {
        Some(w) => (Some(w), 1.9),
        None => {
            // Look ahead to the next scheduled War if before Turn 6
            let upcoming = (state.turn + 1..=5).find_map(WarCode::after_turn);
            (upcoming, 0.7)
        }
    };

    if let Some(war) = next_war {
        let tags = war.theater_tags();
        let mut theater_score = 0.0;
        for (t_idx, tag) in tags.iter().enumerate() {
            let (br_t, fr_t) =
                crate::rules::compute_theater_bonus_strength(state, war, t_idx, tag, data);
            let t_diff = (br_t as i32 - fr_t as i32) * (sign as i32);
            if t_diff > 0 {
                theater_score += 1.5;
            } else if t_diff < 0 {
                theater_score -= 1.5;
            }
            theater_score += (t_diff.clamp(-4, 4) as f64) * 0.45;
        }
        // Bonus War Tiles & Byng marker
        let own_pending = state
            .pending_bonus_war_tile
            .as_ref()
            .filter(|p| p.faction == faction)
            .map_or(0.0, |p| 1.0 + p.remaining_draws_after as f64);
        let opp_pending = state
            .pending_bonus_war_tile
            .as_ref()
            .filter(|p| p.faction == faction.opponent())
            .map_or(0.0, |p| 1.0 + p.remaining_draws_after as f64);
        let own_bt = state.tracks(faction).bonus_war_tiles_assigned as f64 + own_pending;
        let opp_bt = state.tracks(faction.opponent()).bonus_war_tiles_assigned as f64 + opp_pending;
        theater_score += (own_bt - opp_bt) * 0.85;
        if let Some(owner) = state.byng_marker_owner {
            theater_score += if owner == faction { 0.8 } else { -0.8 };
        }
        score += theater_score * war_urgency;
    }

    // Naval Squadron presence (deployed + Navy Box)
    let own_dep_sq = state.count_deployed_squadrons(faction, None, data) as f64;
    let opp_dep_sq = state.count_deployed_squadrons(faction.opponent(), None, data) as f64;
    let own_box_sq = state.tracks(faction).navy_box_squadrons as f64;
    let opp_box_sq = state.tracks(faction.opponent()).navy_box_squadrons as f64;
    score += (own_dep_sq - opp_dep_sq) * 1.15 + (own_box_sq - opp_box_sq) * 0.55;

    // 5. Economic Health: Treaty Points, Debt vs Debt Limit, Advantages, Hand Size
    let own_t = state.tracks(faction);
    let opp_t = state.tracks(faction.opponent());

    score += (own_t.treaty_points as f64 - opp_t.treaty_points as f64) * 0.75;

    let own_avail_debt = state.available_debt(faction) as f64;
    let opp_avail_debt = state.available_debt(faction.opponent()) as f64;
    score += (own_avail_debt - opp_avail_debt) * 0.65;

    // Extra penalty for sitting at/above Debt Limit
    if own_t.debt >= own_t.debt_limit {
        score -= 1.5 + (own_t.debt.saturating_sub(own_t.debt_limit) as f64) * 1.8;
    }
    if opp_t.debt >= opp_t.debt_limit {
        score += 1.5 + (opp_t.debt.saturating_sub(opp_t.debt_limit) as f64) * 1.8;
    }

    // Owned Advantage tiles (ready worth most; Rule 8.2 newly acquired unlocks next AR; exhausted least)
    let mut adv_diff = 0.0;
    for ast in &state.advantages {
        if let Some(owner) = ast.owner {
            let val = if ast.is_exhausted {
                0.35
            } else if ast.acquired_this_turn {
                0.68
            } else {
                0.75
            };
            adv_diff += if owner == faction { val } else { -val };
        }
    }
    score += adv_diff;

    // Unspent AP tempo if currently this player's Action Round
    if state.phase == Phase::ActionRoundSpendAp {
        let ap_sum = (state.dip_ap + state.mil_ap + state.econ_ap) as f64;
        let tempo = ap_sum * 0.35;
        score += if state.active_player == faction { tempo } else { -tempo };
    }

    // Event card hand size advantage
    let own_hand = state.hand_cards(faction).len() as f64;
    let opp_hand = state.hand_cards(faction.opponent()).len() as f64;
    score += (own_hand - opp_hand) * 0.45;

    score
}

/// Fast move-ordering / rollout heuristic score for picking promising actions
/// during IS-MCTS expansion and heuristic-guided rollouts.
pub fn score_action_prior(
    state: &GameState,
    action: &Action,
    faction: Faction,
    data: &GameData,
) -> f64 {
    let opp_align = Alignment::from_faction(faction.opponent());
    match action {
        Action::SetupTurn
        | Action::PickBasicWarTile { .. }
        | Action::ConfirmBasicWarSetup
        | Action::PickBonusWarTile { .. }
        | Action::ResolveScoring
        | Action::ResolveWar
        | Action::ResolveNextWarTheater
        | Action::AdvanceWarTheater => 10.0,
        Action::DiscardEventCard { card_idx } => {
            // AI evaluates its hand and prefers discarding the LOWEST-value Event Card
            // (higher returned prior = higher priority to discard).
            let Some(c) = data.event_cards.get(*card_idx) else {
                return 5.0;
            };
            let mut keep_val: f64 = 0.0;
            // 1. Current Era cards are generally stronger than older carried-over cards
            if c.era == state.era {
                keep_val += 2.0;
            } else {
                keep_val -= 1.0;
            }
            // 2. Own-faction dedicated effect vs Neutral vs opponent-only
            let has_own_effect = match faction {
                Faction::Britain => c.britain_effect.is_some(),
                Faction::France => c.france_effect.is_some(),
            };
            let has_opp_effect = match faction {
                Faction::Britain => c.france_effect.is_some(),
                Faction::France => c.britain_effect.is_some(),
            };
            if has_own_effect {
                keep_val += 2.6;
            } else if !has_opp_effect {
                // Neutral card (usable by both sides)
                keep_val += 1.6;
            } else {
                keep_val -= 2.5;
            }
            // 3. Ministry keyword synergy (matches an active Ministry card for bonus effect)
            if let Some(ref bcond) = c.bonus_condition {
                let matches_ministry = state
                    .tracks(faction)
                    .active_ministries
                    .iter()
                    .flatten()
                    .filter_map(|s| data.ministry_cards.get(s.ministry_idx))
                    .any(|m| m.keywords.iter().any(|k| k.eq_ignore_ascii_case(bcond)));
                if matches_ministry {
                    keep_val += 2.4;
                }
            }
            // 4. Playability against this turn's available Event Investment Tiles
            match c.tile_match_icon {
                None => keep_val += 1.2, // Wild/any Event tile
                Some(req_ap) => {
                    let tile_match_cnt = state
                        .available_tiles
                        .iter()
                        .filter_map(|&tid| data.investment_tiles.get(tid))
                        .filter(|t| t.major_event && t.major_action == req_ap)
                        .count();
                    keep_val += (tile_match_cnt as f64).min(3.0) * 0.45;
                }
            }
            (10.0 - keep_val).max(0.5)
        }
        Action::SpendWarConquestPoint { space_idx } => {
            let (Some(sd), Some(st)) = (data.spaces.get(*space_idx), state.spaces.get(*space_idx)) else {
                return 2.0;
            };
            let mut s = if sd.sub_category == SpaceSubCategory::Territory {
                9.0
            } else if sd.sub_category == SpaceSubCategory::Fort {
                6.5
            } else if sd.category == SpaceCategory::Naval {
                5.5
            } else {
                4.5 // Market shift (1 CP)
            };
            if st.alignment == opp_align || (sd.category == SpaceCategory::Naval && st.squadron == Some(faction.opponent())) {
                s += 3.5; // Flipping an enemy Territory/Fort/Squadron is a huge swing
            } else if st.alignment == Alignment::Spain {
                s += 1.0;
            }
            if sd.connected_advantage.is_some() {
                s += 1.2;
            }
            s
        }
        Action::RespondToConquestRefusal { refuse } => {
            // Section 7.2.2 smart AI decision: evaluate whether paying 3 VP (1st use) or 5 VP (2nd use)
            // is worth retaining the targeted Territory (never hand attacker sudden-death VP!).
            let Some(awr) = &state.active_war_resolution else {
                return if *refuse { 0.1 } else { 5.0 };
            };
            let Some(req) = &awr.pending_conquest_refusal else {
                return if *refuse { 0.1 } else { 5.0 };
            };
            let vp_cost = req.refusal_vp_cost as i16;
            let projected_vp = match req.attacker {
                Faction::Britain => state.vp - vp_cost,
                Faction::France => state.vp + vp_cost,
            };
            // Never refuse if paying the VP hands the opponent an instant Sudden-Death victory!
            if projected_vp <= 0 || projected_vp >= 30 {
                return if *refuse { 0.05 } else { 10.0 };
            }

            let own_align = Alignment::from_faction(req.defender);
            let mut terr_val = 2.6_f64; // Base Territory value (1 flag + 2 CP sunk by attacker + permanent War bonus anchor)
            if let Some(sd) = data.spaces.get(req.space_idx) {
                // High value if Territory underpins an Advantage Tile
                if sd.connected_advantage.is_some() {
                    terr_val += 1.3;
                }
                // High value if Territory anchors adjacent friendly Markets (losing it risks isolating them)
                let adj_own_markets = sd
                    .adjacent
                    .iter()
                    .filter(|&&nb| {
                        data.spaces[nb].category == SpaceCategory::Market
                            && state.spaces[nb].alignment == own_align
                    })
                    .count();
                terr_val += (adj_own_markets as f64) * 0.75;
                // High value in earlier Turns (retaining a Territory yields value across remaining Turns/Wars)
                if state.turn <= 3 {
                    terr_val += 0.6;
                }
            }
            // Adjust for how close we are to losing on VP track
            let margin_to_loss = match req.defender {
                Faction::Britain => (30 - projected_vp) as f64,
                Faction::France => projected_vp as f64,
            };
            if margin_to_loss <= 4.0 {
                terr_val -= 2.5;
            }

            let should_refuse = terr_val >= (vp_cost as f64) + 0.2;
            if *refuse == should_refuse { 9.0 } else { 1.0 }
        }
        Action::ApplyAwiUsaFlag { space_idx } => {
            // Section 7.3: AI France eagerly flips British/Spanish/Neutral AWI Territories to USA Flags
            // (which also isolates adjacent British Markets!), while avoiding flipping already-French Territories.
            let Some(st) = state.spaces.get(*space_idx) else {
                return 1.0;
            };
            match st.alignment {
                Alignment::Britain => 9.5,
                Alignment::Spain | Alignment::Neutral => 5.5,
                Alignment::France => 0.4,
                Alignment::Usa => 0.1,
            }
        }
        Action::RemoveAwiFortFlag { space_idx } => {
            // Section 7.3: AI France removes British flags from Northern Colonies Forts, keeping French Forts.
            let Some(st) = state.spaces.get(*space_idx) else {
                return 1.0;
            };
            if st.alignment == Alignment::Britain {
                8.5
            } else {
                0.3
            }
        }
        Action::FinishAwiSpecialReward => 2.0,
        Action::FinishWarConquest => 0.1,
        Action::SelectWarTileCasualty { space_idx } => {
            // AI prefers retiring a Squadron over damaging a Fort (Squadrons cost 1 MP to redeploy vs 2-4 MP Fort repair),
            // and prefers retiring from a space with fewer adjacent owned Markets.
            let Some(sd) = data.spaces.get(*space_idx) else {
                return 1.0;
            };
            if sd.category == SpaceCategory::Naval {
                let own_align = Alignment::from_faction(faction);
                let adj_own_mkts = sd
                    .adjacent
                    .iter()
                    .filter(|&&nb| {
                        data.spaces[nb].category == SpaceCategory::Market
                            && state.spaces[nb].alignment == own_align
                    })
                    .count() as f64;
                5.0 - adj_own_mkts * 0.8
            } else {
                2.0
            }
        }
        Action::SelectMinistry { ministry_idx }
        | Action::ExchangeMinistry { ministry_idx, .. } => {
            let Some(m) = data.ministry_cards.get(*ministry_idx) else {
                return 1.0;
            };
            // Prefer strong economy/VP/keyword ministries
            let mut s = 2.0 + m.keywords.len() as f64 * 0.6;
            if matches!(m.id.as_str(), "M-2" | "M-3" | "M-6" | "M-7" | "M-15" | "M-18" | "M-22" | "M-26") {
                s += 1.5;
            }
            s
        }
        Action::FinishMinistryPhase => 2.6,
        Action::DraftInvestmentTile { tile_idx } => {
            let Some(t) = data.investment_tiles.get(*tile_idx) else {
                return 1.0;
            };
            let mut s = (t.diplomacy_ap + t.military_ap + t.economic_ap) as f64;
            if t.major_event && !state.hand_cards(faction).is_empty() {
                s += 2.2;
            }
            if t.allows_military_upgrade && WarCode::after_turn(state.turn).is_some() {
                s += 1.4;
            }
            s
        }
        Action::PlayEventCard { pay_tp, .. } => {
            if *pay_tp { 3.0 } else { 5.0 }
        }
        Action::SkipEvent => 0.8,
        Action::ShiftSpace { space_idx, ap_type } => {
            let (Some(sd), Some(st)) = (data.spaces.get(*space_idx), state.spaces.get(*space_idx)) else {
                return 0.5;
            };
            let cost = shift_space_cost(state, faction, *space_idx, data) as f64;
            let mut value = 3.0;
            // Flipping an enemy flag is high tempo (swings region count by 1 + denies opponent)
            if st.alignment == opp_align {
                value += 2.2;
            }
            // Global Demand Markets are top priority
            if let Some(cm) = sd.commodity {
                if state.global_demand.contains(&cm) {
                    value += 3.5;
                }
            }
            // Territories cost 1 AP and grant huge region/protection leverage
            if sd.sub_category == SpaceSubCategory::Territory {
                value += 2.6;
            }
            // Prestige spaces and War Theater spaces
            if sd.is_prestige {
                value += 1.4;
            }
            if let Some(war) = WarCode::after_turn(state.turn) {
                let code = war.code_str();
                if sd.war_theaters.iter().any(|w| w.starts_with(code)) {
                    value += 2.4;
                }
            }
            // O(1) Regional Award priority (strongly favor regions with face-up +2-margin Award_3 / Award_2)
            if let Some(award) = state.active_revealed_award(sd.region) {
                value += match award {
                    crate::data::AwardTileKind::Award3 => 2.2,
                    crate::data::AwardTileKind::Award2 => 1.4,
                    crate::data::AwardTileKind::Award1Trp => 0.7,
                    crate::data::AwardTileKind::Award1 | crate::data::AwardTileKind::Award0Trp => 0.35,
                };
            }
            // Connected Advantage bonus
            if sd.connected_advantage.is_some() {
                value += 1.0;
            }
            let mut score = value / cost.max(1.0);
            // Rule 5.3.2 Minor AP efficiency: when spending from an unsplit Minor pool (>= 2 AP),
            // prefer full utilization over spending 1 AP and discarding the remainder.
            if state.minor_ap_type == Some(*ap_type)
                && !state.minor_ap_used
                && state.minor_ap_remaining >= 2
                && state.major_ap_type != Some(*ap_type)
            {
                let bon = match ap_type {
                    ApType::Diplomacy => state.bonus_diplomacy,
                    ApType::Military => state.bonus_military,
                    ApType::Economic => state.bonus_economic,
                };
                if bon == 0 {
                    let c_u8 = cost as u8;
                    if c_u8 >= state.minor_ap_remaining {
                        score += 1.1;
                    } else if c_u8 < state.minor_ap_remaining {
                        score -= 0.85;
                    }
                }
            }
            score
        }
        Action::BuildOrRepairFort { space_idx } => {
            let Some(sd) = data.spaces.get(*space_idx) else {
                return 1.0;
            };
            let bonus = if WarCode::after_turn(state.turn).is_some() { 4.2 } else { 2.0 };
            let mr_pen = if state.multi_region_surcharge(ApType::Military, sd.region) > 0 { 0.85 } else { 0.0 };
            bonus + if sd.war_theaters.is_empty() { 0.0 } else { 1.5 } - mr_pen
        }
        Action::DeploySquadron {
            space_idx,
            from_space_idx,
        } => {
            let cost = crate::rules::deploy_squadron_total_cost(
                state,
                faction,
                *space_idx,
                *from_space_idx,
                data,
            )
            .max(1) as f64;
            let displaced = state
                .spaces
                .get(*space_idx)
                .and_then(|s| s.squadron)
                .map_or(false, |sq| sq != faction);
            let active_war_code = WarCode::after_turn(state.turn).map(|w| w.code_str());
            let upcoming_war_code = state
                .upcoming_war
                .as_ref()
                .map(|uw| uw.war_code.code_str())
                .or(active_war_code);
            let dst_in_upcoming_war = data.spaces.get(*space_idx).map_or(false, |sd| {
                upcoming_war_code.map_or(false, |code| {
                    sd.war_theaters.iter().any(|w| w.starts_with(code))
                })
            });
            let dst_war_bonus = data
                .spaces
                .get(*space_idx)
                .map_or(0.0, |sd| {
                    if let Some(code) = active_war_code {
                        if sd.war_theaters.iter().any(|w| w.starts_with(code)) {
                            1.8
                        } else {
                            0.4
                        }
                    } else if dst_in_upcoming_war {
                        1.1
                    } else if !sd.war_theaters.is_empty() {
                        0.5
                    } else {
                        0.0
                    }
                });

            match from_space_idx {
                None => {
                    // Deploying from Navy Box adds net map presence (+1 Squadron on the board)
                    let value = if displaced { 5.4 } else { 3.2 } + dst_war_bonus;
                    value / cost
                }
                Some(src) => {
                    let moved_this_ar = state
                        .ar_start_squadrons
                        .as_ref()
                        .map_or(false, |v| v.get(*src).copied() != Some(Some(faction)));
                    let src_in_upcoming_war = data.spaces.get(*src).map_or(false, |sd| {
                        upcoming_war_code.map_or(false, |code| {
                            sd.war_theaters.iter().any(|w| w.starts_with(code))
                        })
                    });

                    if displaced {
                        // Relocating an existing on-map Squadron to displace an enemy Squadron saves
                        // 1 MP (2 MP vs 3 MP from Navy Box), so value it when `src` wasn't just moved
                        // this AR and isn't abandoning an upcoming War theater.
                        let mut value = 5.4 + dst_war_bonus - 1.1;
                        if src_in_upcoming_war {
                            value -= 2.2;
                        }
                        if moved_this_ar {
                            // Two-hop (Navy Box -> empty -> displace = 1 + 2 = 3 MP) wastes flexibility
                            value -= 4.0;
                        }
                        value / cost
                    } else {
                        // Relocating an on-map Squadron into an EMPTY Naval space adds ZERO net
                        // board presence while spending 1+ MP — strongly penalize pointless shuffles,
                        // especially two-hop moves of a Squadron already deployed this AR, vacating
                        // an upcoming War Naval space, or relocating while Squadrons sit in Navy Box.
                        let mut value = -2.2 + if dst_in_upcoming_war && !src_in_upcoming_war { 1.4 } else { 0.0 };
                        if moved_this_ar {
                            value -= 6.5;
                        }
                        if src_in_upcoming_war {
                            value -= 3.8;
                        }
                        if state.tracks(faction).navy_box_squadrons > 0 {
                            value -= 4.0;
                        }
                        value / cost
                    }
                }
            }
        }
        Action::ConstructSquadron => 2.2,
        Action::RemoveConflict { space_idx, .. } => {
            let mr_pen = data
                .spaces
                .get(*space_idx)
                .map_or(0.0, |sd| if state.multi_region_surcharge(ApType::Military, sd.region) > 0 { 0.75 } else { 0.0 });
            1.8 - mr_pen
        }
        Action::BuyBonusWarTile => {
            if state.can_mil_upgrade {
                4.8
            } else if WarCode::after_turn(state.turn).is_some() {
                // Rule 5.6.1: costs 2 MP without the free Military Upgrade icon
                2.5
            } else {
                1.0
            }
        }
        Action::PlaceBonusWarTile {
            theater_idx,
            bump_tile_idx,
            relocate_theater_idx,
        } => {
            // Strategic theater margin evaluation using `compute_theater_bonus_strength`
            let Some(uw) = &state.upcoming_war else {
                return 1.0;
            };
            let Some(pending) = &state.pending_bonus_war_tile else {
                return 1.0;
            };
            if !pending.is_picked {
                return 1.0;
            }
            let Some(drawn_wt) = data.war_tiles.get(pending.tile_idx) else {
                return 1.0;
            };
            let drawn_val = drawn_wt.strength as f64
                + if matches!(drawn_wt.bonus_effect, crate::data::WarTileBonusEffect::None) {
                    0.0
                } else {
                    0.8
                };

            let tags = uw.war_code.theater_tags();
            let sign: f64 = if faction == Faction::Britain { 1.0 } else { -1.0 };

            let theater_margin = |t_i: usize| -> f64 {
                let Some(th) = uw.theaters.get(t_i) else {
                    return 0.0;
                };
                let tag = tags.get(t_i).map(String::as_str).unwrap_or("");
                let (br_b, fr_b) =
                    crate::rules::compute_theater_bonus_strength(state, uw.war_code, t_i, tag, data);
                let board_diff = (br_b as f64 - fr_b as f64) * sign;
                let (own_tiles, opp_cnt) = match faction {
                    Faction::Britain => (&th.britain_tiles, th.france_tile_count as f64),
                    Faction::France => (&th.france_tiles, th.britain_tile_count as f64),
                };
                let own_tile_str: f64 = own_tiles
                    .iter()
                    .filter_map(|&tid| data.war_tiles.get(tid))
                    .map(|wt| wt.strength as f64)
                    .sum();
                // Expected opponent tile strength (~1.5 per tile) without peeking at opponent tiles
                board_diff + own_tile_str - opp_cnt * 1.5
            };

            // Reward placing strength where it flips a close/contested theater or secures a +3 margin
            let marginal_gain = |before_m: f64, delta: f64| -> f64 {
                let after_m = before_m + delta;
                let win_score = |m: f64| -> f64 {
                    if m >= 3.0 {
                        3.4 + (m - 3.0).min(2.0) * 0.12
                    } else if m > 0.0 {
                        2.1 + m * 0.35
                    } else if m == 0.0 {
                        0.9
                    } else {
                        (m * 0.25).max(-1.5)
                    }
                };
                win_score(after_m) - win_score(before_m)
            };

            let src_before = theater_margin(*theater_idx);
            let mut score = if let (Some(inc_tid), Some(dest_i)) = (bump_tile_idx, relocate_theater_idx) {
                let inc_str = data
                    .war_tiles
                    .get(*inc_tid)
                    .map_or(1.0, |wt| wt.strength as f64);
                let dest_before = theater_margin(*dest_i);
                let src_gain = marginal_gain(src_before, drawn_val - inc_str);
                let dest_gain = marginal_gain(dest_before, inc_str);
                // Slight preference to upgrade weak incumbent with stronger drawn tile
                let upgrade_bonus = if drawn_val > inc_str { 0.45 } else { -0.25 };
                2.0 + src_gain + dest_gain + upgrade_bonus
            } else {
                2.2 + marginal_gain(src_before, drawn_val)
            };

            // Slight bonus for Position 1/2 major theaters (higher spoils / Conquest weight)
            if *theater_idx <= 1 {
                score += 0.25;
            }
            if score.is_finite() { score.max(0.2) } else { 1.0 }
        }
        Action::SelectOpponentBonusWarTileToRemove { theater_idx, .. } => {
            let opp = faction.opponent();
            let stacked = state.theater_bonus_tiles(opp, *theater_idx, data).len() as f64;
            let major_bonus = if *theater_idx <= 1 { 0.8 } else { 0.0 };
            3.5 + stacked * 1.1 + major_bonus
        }
        Action::ActivateAdvantage { advantage_idx } => {
            let Some(adv_def) = data.advantages.get(*advantage_idx) else {
                return -5.0;
            };
            match adv_def.name.as_str() {
                // Regional Market Unflag Discount Advantages (-1 EP, min 1 EP):
                // NEVER waste them unless the AI has BOTH (a) a connected opponent Market in that
                // region whose cost is >= 2 EP (so -1 EP actually saves AP) AND (b) enough Econ AP
                // to unflag that Market this Action Round!
                "Silk" | "Textiles" | "Fruit" | "Rum" | "Wheat" => {
                    let target_region = match adv_def.name.as_str() {
                        "Silk" | "Textiles" => Region::India,
                        "Fruit" | "Rum" => Region::Caribbean,
                        _ => Region::NorthAmerica,
                    };
                    if state.econ_ap == 0 {
                        return -5.0;
                    }
                    let mut best_bonus: Option<f64> = None;
                    for &s_idx in &data.map_space_indices {
                        let sd = &data.spaces[s_idx];
                        if sd.region != target_region
                            || sd.category != SpaceCategory::Market
                            || !crate::rules::is_non_friendly_flag(state.spaces[s_idx].alignment, faction)
                            || !crate::rules::is_space_unlocked(state, s_idx, data)
                            || !crate::rules::has_valid_market_connection(state, faction, s_idx, data)
                        {
                            continue;
                        }
                        let cost_before = shift_space_cost(state, faction, s_idx, data);
                        // Discount only saves AP if current cost is >= 2 (min 1 EP)
                        if cost_before < 2 {
                            continue;
                        }
                        let cost_after = cost_before.saturating_sub(1).max(1);
                        if state.econ_ap >= cost_after {
                            let mut val = 4.4;
                            // Extra value when the discount makes an unaffordable target affordable or hits Global Demand
                            if state.econ_ap < cost_before {
                                val += 0.8;
                            }
                            if sd.commodity.map_or(false, |c| state.global_demand.contains(&c)) {
                                val += 0.6;
                            }
                            best_bonus = Some(best_bonus.map_or(val, |b| b.max(val)));
                        }
                    }
                    best_bonus.unwrap_or(-5.0)
                }
                // Baltic Trade: reduce Debt by 2 — never waste at 0 Debt!
                "Baltic Trade" => {
                    let debt = state.tracks(faction).debt;
                    if debt == 0 {
                        -5.0
                    } else if debt >= 2 {
                        4.8
                    } else {
                        2.2
                    }
                }
                // Paid immediate-action Advantages: require both AP and valid target (otherwise negative)
                "Fur Trade" => {
                    if state.econ_ap >= 1
                        && data.map_space_indices.iter().any(|&idx| {
                            data.spaces[idx].region == Region::NorthAmerica
                                && data.spaces[idx].category == SpaceCategory::Market
                                && crate::rules::is_non_friendly_flag(state.spaces[idx].alignment, faction)
                        })
                    {
                        4.2
                    } else {
                        -5.0
                    }
                }
                "German Diplomacy" | "Silesia Negotiations" | "Silesian Negotiations" | "Italy Influence" => {
                    if state.dip_ap >= 1 { 4.2 } else { -5.0 }
                }
                "Naval Bastion" => {
                    if state.mil_ap >= 1 { 4.0 } else { -5.0 }
                }
                "Slaving Contracts" => {
                    if state.mil_ap >= 2 && state.tracks(faction).unbuilt_squadrons > 0 {
                        4.3
                    } else {
                        -5.0
                    }
                }
                // Conflict-placing Advantages (free, 0 AP)
                _ => 4.0,
            }
        }
        Action::ActivateMinistry { slot_idx } => {
            let mid = state
                .tracks(faction)
                .active_ministries
                .get(*slot_idx)
                .and_then(|s| *s)
                .and_then(|s| data.ministry_cards.get(s.ministry_idx))
                .map_or("", |m| m.id.as_str());
            match mid {
                "M-1" | "M-11" | "M-15" | "M-20" | "M-22" => 5.2,
                "M-4" => 5.5,
                "M-8" => {
                    let t = state.tracks(faction);
                    if t.debt + 2 >= t.debt_limit { 4.8 } else { 3.4 }
                }
                "M-16" => {
                    // Only activate Charles Hanbury Williams if Britain has Dip AP to unflag FR in Prussia/German States/Russia
                    let has_target = state.dip_ap >= 1
                        && data.map_space_indices.iter().any(|&idx| {
                            let sd = &data.spaces[idx];
                            state.spaces[idx].alignment == Alignment::France
                                && (sd.name.starts_with("Prussia")
                                    || sd.name.starts_with("German States")
                                    || sd.name.starts_with("Russia"))
                        });
                    if has_target { 3.8 } else { -4.0 }
                }
                "M-9" | "M-21" => 3.8,
                "M-5" => 2.6,
                "M-10" => {
                    if state.tracks(faction).treaty_points <= 2 { 2.8 } else { 1.0 }
                }
                _ => 3.0,
            }
        }
        Action::ReduceDebt { .. } => {
            let t = state.tracks(faction);
            if t.debt >= t.debt_limit {
                4.5
            } else if t.debt >= 4 {
                2.0
            } else {
                0.7
            }
        }
        Action::TakeDebtForAp { ap_type } => {
            // Only take debt when low on AP and well below Debt Limit
            let rem = match ap_type {
                ApType::Diplomacy => state.dip_ap,
                ApType::Military => state.mil_ap,
                ApType::Economic => state.econ_ap,
            };
            if rem <= 1 && state.available_debt(faction) >= 3 {
                1.1
            } else {
                0.2
            }
        }
        Action::SpendTreatyPointForAp { ap_type } => {
            // Rule 9.1: Spend excess TP (> 4 would be forfeited at Step 10) or when low on AP in a key bucket
            let tp = state.tracks(faction).treaty_points;
            let rem = match ap_type {
                ApType::Diplomacy => state.dip_ap,
                ApType::Military => state.mil_ap,
                ApType::Economic => state.econ_ap,
            };
            if tp > 4 {
                3.6
            } else if rem <= 1 && tp >= 2 {
                2.1
            } else if rem == 0 && tp >= 1 {
                1.5
            } else {
                0.5
            }
        }
        Action::EndActionRound => {
            // Discourage ending early with lots of unspent AP!
            let unspent = state.dip_ap + state.mil_ap + state.econ_ap;
            if unspent == 0 { 5.0 } else { 0.15 }
        }
    }
}

use crate::data::{AwardTileKind, Era, Faction, GameData};
use crate::state::{
    ActiveMinistrySlot, CardZone, FastRng, GameState, RegionAwardBox, RegionAwardSlot,
};
use serde::{Deserialize, Serialize};

/// Card, Deck, & Ministry Tracker for Information Set MCTS.
///
/// Inspects ONLY publicly visible game state (discard pile, removed cards,
/// future-era locked cards, opponent hand count, draw deck count, current Era,
/// and opponent's *revealed* Ministry Cards) plus the AI faction's own hand and
/// own Ministries. Never distinguishes which unseen Event cards are in the
/// opponent's hand vs. draw deck, and never inspects unrevealed (`is_revealed == false`)
/// opponent Ministry Cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTracker {
    pub ai_faction: Faction,
    pub current_era: Era,
    /// Exact card indices in `ai_faction`'s hand (visible to AI).
    pub own_hand: Vec<usize>,
    /// Exact card indices in the public discard pile.
    pub discard_pile: Vec<usize>,
    /// Exact card indices permanently removed from the game.
    pub removed_cards: Vec<usize>,
    /// Cards belonging to locked future Eras.
    pub future_era_cards: Vec<usize>,
    /// Sorted union of (opponent hand ∪ draw deck): completely indistinguishable to AI.
    pub unseen_pool: Vec<usize>,
    /// Publicly known count of cards currently held by the opponent.
    pub opponent_hand_size: usize,
    /// Publicly known count of cards remaining face-down in the draw deck.
    pub draw_deck_size: usize,
    /// `ai_faction`'s own active Ministry slots (visible to AI).
    pub own_ministries: [Option<ActiveMinistrySlot>; 2],
    /// Opponent's publicly revealed Ministry card indices (`Some(idx)` only if `is_revealed == true`).
    pub opponent_revealed_ministries: [Option<usize>; 2],
    /// Count of opponent active Ministry slots that are currently face-down (`is_revealed == false`).
    pub opponent_hidden_ministry_count: usize,
    /// Sorted pool of plausible Era-available opponent Ministry indices for hidden slots.
    pub opponent_possible_ministries: Vec<usize>,
    /// Publicly visible Regional Award slots (`Some` ONLY when `is_revealed == true`).
    pub revealed_region_awards: [RegionAwardBox; 4],
    /// Region indices (`0..4`) that currently hold an unrevealed (`is_revealed == false`) Bottom Award tile.
    pub hidden_bottom_award_regions: Vec<usize>,
    /// Sorted multiset of the remaining unrevealed tiles from the 8-tile Era Award pool
    /// (deduced strictly by subtracting publicly revealed tiles from `AwardTileKind::ERA_POOL`).
    pub remaining_award_pool: Vec<AwardTileKind>,
    /// `ai_faction`'s own War Tiles per theater (`0..4`) in the upcoming War (visible to AI).
    pub own_war_theaters: [Vec<usize>; 4],
    /// Publicly visible opponent War Tile counts (`0..=3`) per theater (`0..4`) — never reads opponent tile IDs!
    pub opponent_war_tile_counts: [usize; 4],
    /// Sorted pool of all Basic War Tile indices belonging to opponent (for zero-leakage War Tile sampling).
    pub opponent_basic_war_pool: Vec<usize>,
    /// Sorted pool of all Bonus War Tile indices belonging to opponent for the upcoming War.
    pub opponent_bonus_war_pool: Vec<usize>,
}

impl CardTracker {
    /// Builds a strict information-set view of the 5 Event Card zones and active Ministry
    /// visibility from `ai_faction`'s perspective.
    pub fn from_state(state: &GameState, ai_faction: Faction, data: &GameData) -> Self {
        let own_zone = match ai_faction {
            Faction::Britain => CardZone::InBritainHand,
            Faction::France => CardZone::InFranceHand,
        };
        let opp_zone = match ai_faction {
            Faction::Britain => CardZone::InFranceHand,
            Faction::France => CardZone::InBritainHand,
        };

        let mut own_hand = Vec::new();
        let mut discard_pile = Vec::new();
        let mut removed_cards = Vec::new();
        let mut future_era_cards = Vec::new();
        let mut unseen_pool = Vec::new();
        let mut opponent_hand_size = 0usize;
        let mut draw_deck_size = 0usize;

        for (idx, &zone) in state.card_zones.iter().enumerate() {
            match zone {
                z if z == own_zone => own_hand.push(idx),
                CardZone::InDiscardPile => discard_pile.push(idx),
                CardZone::RemovedFromGame => removed_cards.push(idx),
                CardZone::FutureEraPool => future_era_cards.push(idx),
                z if z == opp_zone => {
                    opponent_hand_size += 1;
                    unseen_pool.push(idx);
                }
                CardZone::InDrawDeck => {
                    draw_deck_size += 1;
                    unseen_pool.push(idx);
                }
                _ => {}
            }
        }

        // Strict zero-leakage Ministry visibility: only read `ministry_idx` when `is_revealed == true`
        let opp = ai_faction.opponent();
        let own_ministries = state.tracks(ai_faction).active_ministries;
        let mut opponent_revealed_ministries = [None, None];
        let mut opponent_hidden_ministry_count = 0usize;

        for (slot_i, slot_opt) in state.tracks(opp).active_ministries.iter().enumerate() {
            if let Some(slot) = slot_opt {
                if slot.is_revealed {
                    opponent_revealed_ministries[slot_i] = Some(slot.ministry_idx);
                } else {
                    opponent_hidden_ministry_count += 1;
                }
            }
        }

        // Build plausible Era-available opponent Ministry pool purely from public state
        let all_era_opp: Vec<usize> = data
            .ministry_cards
            .iter()
            .filter(|m| {
                m.faction == opp
                    && !state.removed_ministries[m.idx]
                    && m.available_eras.contains(&state.era)
                    && !opponent_revealed_ministries.contains(&Some(m.idx))
            })
            .map(|m| m.idx)
            .collect();
        let fresh_era_opp: Vec<usize> = all_era_opp
            .iter()
            .copied()
            .filter(|&idx| !state.ministries_exhausted_prev_turn[idx])
            .collect();
        let opponent_possible_ministries = if fresh_era_opp.len() >= opponent_hidden_ministry_count {
            fresh_era_opp
        } else {
            all_era_opp
        };

        // Strict zero-leakage Regional Award visibility:
        // Only copy slots with `is_revealed == true`; deduce remaining pool strictly from
        // `AwardTileKind::ERA_POOL` minus publicly revealed tiles (never reads hidden Bottom tiles!).
        let mut revealed_region_awards = [RegionAwardBox::default(); 4];
        let mut hidden_bottom_award_regions = Vec::new();
        let mut remaining_award_pool = AwardTileKind::ERA_POOL.to_vec();

        for r_idx in 0..4 {
            let bx = state.region_awards[r_idx];
            if let Some(top) = bx.top {
                if top.is_revealed {
                    revealed_region_awards[r_idx].top = Some(top);
                    if let Some(pos) = remaining_award_pool.iter().position(|&k| k == top.tile) {
                        remaining_award_pool.swap_remove(pos);
                    }
                }
            }
            if let Some(bot) = bx.bottom {
                if bot.is_revealed {
                    revealed_region_awards[r_idx].bottom = Some(bot);
                    if let Some(pos) = remaining_award_pool.iter().position(|&k| k == bot.tile) {
                        remaining_award_pool.swap_remove(pos);
                    }
                } else {
                    hidden_bottom_award_regions.push(r_idx);
                }
            }
        }
        remaining_award_pool.sort();

        // Strict zero-leakage War Tile visibility:
        // AI sees its own allocated War Tiles + opponent's PUBLIC tile counts per theater ONLY
        // (never reads opponent's tile identities or remaining shuffled deck order!).
        let mut own_war_theaters: [Vec<usize>; 4] = Default::default();
        let mut opponent_war_tile_counts: [usize; 4] = [0; 4];
        let mut opponent_basic_war_pool = Vec::new();
        let mut opponent_bonus_war_pool = Vec::new();

        if let Some(uw) = state
            .upcoming_war
            .as_ref()
            .or_else(|| state.active_war_resolution.as_ref().map(|a| &a.war_snapshot))
        {
            for i in 0..4 {
                let th = &uw.theaters[i];
                if th.is_used {
                    match ai_faction {
                        Faction::Britain => {
                            own_war_theaters[i] = th.britain_tiles.clone();
                            opponent_war_tile_counts[i] = th.france_tile_count as usize;
                        }
                        Faction::France => {
                            own_war_theaters[i] = th.france_tiles.clone();
                            opponent_war_tile_counts[i] = th.britain_tile_count as usize;
                        }
                    }
                }
            }
            opponent_basic_war_pool = data
                .war_tiles
                .iter()
                .filter(|t| t.is_basic && t.faction == opp)
                .map(|t| t.idx)
                .collect();
            opponent_bonus_war_pool = data
                .war_tiles
                .iter()
                .filter(|t| !t.is_basic && t.faction == opp && t.war_code == Some(uw.war_code))
                .map(|t| t.idx)
                .collect();
        }

        // `unseen_pool`, `opponent_possible_ministries`, `remaining_award_pool`, and opponent War pools are sorted (zero leakage)
        Self {
            ai_faction,
            current_era: state.era,
            own_hand,
            discard_pile,
            removed_cards,
            future_era_cards,
            unseen_pool,
            opponent_hand_size,
            draw_deck_size,
            own_ministries,
            opponent_revealed_ministries,
            opponent_hidden_ministry_count,
            opponent_possible_ministries,
            revealed_region_awards,
            hidden_bottom_award_regions,
            remaining_award_pool,
            own_war_theaters,
            opponent_war_tile_counts,
            opponent_basic_war_pool,
            opponent_bonus_war_pool,
        }
    }

    /// Computes the exact probability that each card in `unseen_pool` is currently
    /// in the draw deck (as opposed to the opponent's hand).
    pub fn remaining_deck_probabilities(&self) -> Vec<(usize, f64)> {
        let n = self.unseen_pool.len();
        if n == 0 {
            return Vec::new();
        }
        let p_in_deck = self.draw_deck_size as f64 / n as f64;
        self.unseen_pool.iter().map(|&idx| (idx, p_in_deck)).collect()
    }

    /// Computes the exact probability that each card in `unseen_pool` is currently
    /// held in the opponent's hand.
    pub fn opponent_hand_probabilities(&self) -> Vec<(usize, f64)> {
        let n = self.unseen_pool.len();
        if n == 0 {
            return Vec::new();
        }
        let p_in_opp = self.opponent_hand_size as f64 / n as f64;
        self.unseen_pool.iter().map(|&idx| (idx, p_in_opp)).collect()
    }

    /// Computes the probability of drawing a specific `card_idx` on the very next single draw.
    pub fn next_draw_probability(&self, card_idx: usize) -> f64 {
        if self.draw_deck_size > 0 {
            if self.unseen_pool.binary_search(&card_idx).is_ok() {
                // P(card is in deck) * (1 / draw_deck_size) = 1 / unseen_pool.len()
                1.0 / (self.unseen_pool.len() as f64)
            } else {
                0.0
            }
        } else if !self.discard_pile.is_empty() {
            // Deck is empty -> discard pile will reshuffle on next draw
            if self.discard_pile.binary_search(&card_idx).is_ok() {
                1.0 / (self.discard_pile.len() as f64)
            } else {
                0.0
            }
        } else {
            0.0
        }
    }

    /// Samples a valid complete-information `GameState` consistent with everything
    /// visible to `ai_faction`, randomly partitioning `unseen_pool` into a valid
    /// opponent hand and shuffled draw deck order, sampling plausible Era-available
    /// opponent Ministries for any unrevealed (`is_revealed == false`) opponent slots,
    /// and re-seeding the state's RNG so future random draws cannot peek at the real game.
    pub fn determinize(&self, state: &GameState, rng: &mut FastRng) -> GameState {
        let mut det = state.clone();
        let opp = self.ai_faction.opponent();
        let opp_zone = match self.ai_faction {
            Faction::Britain => CardZone::InFranceHand,
            Faction::France => CardZone::InBritainHand,
        };

        // 1. Determinize unseen Event Cards (opponent hand vs draw deck)
        let mut pool = self.unseen_pool.clone();
        rng.shuffle(&mut pool);

        let split = self.opponent_hand_size.min(pool.len());
        let (opp_cards, deck_cards) = pool.split_at(split);

        for &idx in opp_cards {
            det.card_zones[idx] = opp_zone;
        }
        det.draw_deck_order.clear();
        det.draw_deck_order.reserve(deck_cards.len());
        for &idx in deck_cards {
            det.card_zones[idx] = CardZone::InDrawDeck;
            det.draw_deck_order.push(idx);
        }

        // 2. Determinize unrevealed opponent Ministry Cards from plausible Era-available pool
        if self.opponent_hidden_ministry_count > 0 {
            let mut min_pool = self.opponent_possible_ministries.clone();
            rng.shuffle(&mut min_pool);
            let mut cursor = 0usize;
            let opp_slots = &mut det.tracks_mut(opp).active_ministries;
            for slot_i in 0..2 {
                if let Some(revealed_idx) = self.opponent_revealed_ministries[slot_i] {
                    opp_slots[slot_i] = Some(ActiveMinistrySlot {
                        ministry_idx: revealed_idx,
                        is_revealed: true,
                    });
                } else if opp_slots[slot_i].is_some() && cursor < min_pool.len() {
                    opp_slots[slot_i] = Some(ActiveMinistrySlot {
                        ministry_idx: min_pool[cursor],
                        is_revealed: false,
                    });
                    cursor += 1;
                }
            }
        }

        // 3. Determinize unrevealed (`is_revealed == false`) Bottom Regional Award tiles from remaining Era pool
        if !self.hidden_bottom_award_regions.is_empty() {
            let mut award_pool = self.remaining_award_pool.clone();
            rng.shuffle(&mut award_pool);
            for (k, &r_idx) in self.hidden_bottom_award_regions.iter().enumerate() {
                if let Some(&sampled_tile) = award_pool.get(k) {
                    det.region_awards[r_idx].bottom = Some(RegionAwardSlot {
                        tile: sampled_tile,
                        is_revealed: false,
                    });
                }
            }
        }

        // 4. Determinize opponent's hidden War Tiles per theater (matching public counts ONLY, zero leakage)
        if let Some(uw) = &mut det.upcoming_war {
            let mut opp_basic = self.opponent_basic_war_pool.clone();
            let mut opp_bonus = self.opponent_bonus_war_pool.clone();
            rng.shuffle(&mut opp_basic);
            rng.shuffle(&mut opp_bonus);

            for i in 0..4 {
                if !uw.theaters[i].is_used {
                    continue;
                }
                let cnt = self.opponent_war_tile_counts[i];
                let mut sampled = Vec::with_capacity(cnt);
                if cnt >= 1 {
                    if let Some(b_tid) = opp_basic.pop() {
                        sampled.push(b_tid);
                    }
                }
                for _ in 1..cnt {
                    if let Some(bn_tid) = opp_bonus.pop() {
                        sampled.push(bn_tid);
                    }
                }
                match opp {
                    Faction::Britain => {
                        uw.theaters[i].britain_tiles = sampled;
                        uw.theaters[i].britain_tile_count = uw.theaters[i].britain_tiles.len() as u8;
                    }
                    Faction::France => {
                        uw.theaters[i].france_tiles = sampled;
                        uw.theaters[i].france_tile_count = uw.theaters[i].france_tiles.len() as u8;
                    }
                }
            }
            uw.remaining_basic_pool[opp.idx()] = opp_basic;
            uw.remaining_bonus_pool[opp.idx()] = opp_bonus;

            // Mask opponent's pending Basic War Tile setup if any (zero leakage)
            if let Some(ref mut pb) = det.pending_basic_war_setup {
                if pb.faction == opp {
                    let placed_n = pb.placed_tiles.len();
                    let mut all_opp_basic = self.opponent_basic_war_pool.clone();
                    rng.shuffle(&mut all_opp_basic);
                    pb.placed_tiles.clear();
                    for i in 0..placed_n {
                        if let Some(tid) = all_opp_basic.pop() {
                            pb.placed_tiles.push(tid);
                            if i < 4 && uw.theaters[i].is_used {
                                let dst = match opp {
                                    Faction::Britain => &mut uw.theaters[i].britain_tiles,
                                    Faction::France => &mut uw.theaters[i].france_tiles,
                                };
                                if let Some(first) = dst.first_mut() {
                                    *first = tid;
                                }
                            }
                        }
                    }
                    pb.face_down_pool = all_opp_basic;
                    uw.remaining_basic_pool[opp.idx()].clear();
                }
            }

            // Mask opponent's pending drawn Bonus War Tile if any (zero leakage)
            if let Some(ref mut pending) = det.pending_bonus_war_tile {
                if pending.faction == opp {
                    if pending.is_picked {
                        if let Some(sampled_tid) = uw.remaining_bonus_pool[opp.idx()].pop() {
                            pending.tile_idx = sampled_tid;
                        }
                    } else {
                        pending.face_down_pool = std::mem::take(&mut uw.remaining_bonus_pool[opp.idx()]);
                    }
                }
            }
        } else if let Some(awr) = &mut det.active_war_resolution {
            // Mid-War zero-leakage: keep already-resolved theaters intact, sample unresolved theaters
            let mut opp_basic = self.opponent_basic_war_pool.clone();
            let mut opp_bonus = self.opponent_bonus_war_pool.clone();
            // Remove opponent tiles already publicly revealed in resolved theaters
            for th in &awr.theaters {
                if th.is_resolved {
                    let revealed = match opp {
                        Faction::Britain => &th.britain_tiles,
                        Faction::France => &th.france_tiles,
                    };
                    for &tid in revealed {
                        if let Some(pos) = opp_basic.iter().position(|&x| x == tid) {
                            opp_basic.swap_remove(pos);
                        }
                        if let Some(pos) = opp_bonus.iter().position(|&x| x == tid) {
                            opp_bonus.swap_remove(pos);
                        }
                    }
                }
            }
            rng.shuffle(&mut opp_basic);
            rng.shuffle(&mut opp_bonus);
            for i in 0..4 {
                if !awr.war_snapshot.theaters[i].is_used
                    || awr.theaters.get(i).map_or(false, |t| t.is_resolved)
                {
                    continue;
                }
                let cnt = self.opponent_war_tile_counts[i];
                let mut sampled = Vec::with_capacity(cnt);
                if cnt >= 1 {
                    if let Some(b_tid) = opp_basic.pop() {
                        sampled.push(b_tid);
                    }
                }
                for _ in 1..cnt {
                    if let Some(bn_tid) = opp_bonus.pop() {
                        sampled.push(bn_tid);
                    }
                }
                match opp {
                    Faction::Britain => {
                        awr.war_snapshot.theaters[i].britain_tiles = sampled;
                        awr.war_snapshot.theaters[i].britain_tile_count =
                            awr.war_snapshot.theaters[i].britain_tiles.len() as u8;
                    }
                    Faction::France => {
                        awr.war_snapshot.theaters[i].france_tiles = sampled;
                        awr.war_snapshot.theaters[i].france_tile_count =
                            awr.war_snapshot.theaters[i].france_tiles.len() as u8;
                    }
                }
            }
        }

        // 5. Re-seed determinized world's RNG so simulations never peek at true future shuffles
        det.rng = FastRng::new(rng.next_u64());
        det
    }
}

/// Convenience top-level function matching the Milestone 3 API specification.
pub fn determinize(
    state: &GameState,
    ai_faction: Faction,
    data: &GameData,
    rng: &mut FastRng,
) -> GameState {
    CardTracker::from_state(state, ai_faction, data).determinize(state, rng)
}

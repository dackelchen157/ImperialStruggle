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

        // `unseen_pool`, `opponent_possible_ministries`, and `remaining_award_pool` are sorted (zero leakage)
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

        // 4. Re-seed determinized world's RNG so simulations never peek at true future shuffles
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

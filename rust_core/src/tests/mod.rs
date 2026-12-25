use crate::data::{Alignment, Era, Faction, GameData, WarCode};
use crate::effects::{event_card_effect, execute_card_effect, ministry_card_effect, CardEffect};
use crate::rules::{
    apply_action, get_legal_actions, is_space_unlocked, shift_space_cost, Action,
};
use crate::state::{ActiveMinistrySlot, CardZone, FastRng, GameState, Phase, TurnTileStatus};
use std::collections::HashSet;
use std::path::PathBuf;

fn load_repo_data() -> GameData {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    GameData::load_from_dir(&dir).expect("Failed to load Milestone 1 JSON files from ../data")
}

fn assert_state_invariants(state: &GameState, data: &GameData) {
    // VP may legally overflow past 30 or below 0 (stacked flags at track ends)
    assert!(state.vp >= -30 && state.vp <= 60, "VP out of reasonable range: {}", state.vp);
    assert!(state.turn >= 1 && state.turn <= 6, "Turn out of range: {}", state.turn);
    assert_eq!(state.spaces.len(), data.spaces.len());
    assert_eq!(state.advantages.len(), data.advantages.len());
    assert_eq!(state.card_zones.len(), data.event_cards.len());

    // Strict 5-zone card tracker bijection: draw_deck_order == all cards in CardZone::InDrawDeck
    let deck_set: HashSet<usize> = state.draw_deck_order.iter().copied().collect();
    assert_eq!(
        deck_set.len(),
        state.draw_deck_order.len(),
        "Duplicate cards found in draw_deck_order!"
    );
    let zone_deck_set: HashSet<usize> = state
        .card_zones
        .iter()
        .enumerate()
        .filter_map(|(i, &z)| if z == CardZone::InDrawDeck { Some(i) } else { None })
        .collect();
    assert_eq!(
        deck_set, zone_deck_set,
        "draw_deck_order diverged from CardZone::InDrawDeck!"
    );

    // Squadron conservation check (Britain max 6, France max 7)
    let br_total = state.tracks(Faction::Britain).unbuilt_squadrons
        + state.tracks(Faction::Britain).navy_box_squadrons
        + state.count_deployed_squadrons(Faction::Britain, None, data);
    let fr_total = state.tracks(Faction::France).unbuilt_squadrons
        + state.tracks(Faction::France).navy_box_squadrons
        + state.count_deployed_squadrons(Faction::France, None, data);
    assert!(br_total <= 6, "British squadrons exceeded pool: {}", br_total);
    assert!(fr_total <= 7, "French squadrons exceeded pool: {}", fr_total);
}

#[test]
fn test_load_all_milestone1_json_data() {
    let data = load_repo_data();
    assert_eq!(data.spaces.len(), 172);
    assert_eq!(data.map_space_indices.len(), 112);
    assert_eq!(data.advantages.len(), 22);
    assert_eq!(data.investment_tiles.len(), 24);
    assert_eq!(data.war_tiles.len(), 128);
    assert_eq!(data.event_cards.len(), 41);
    assert_eq!(data.ministry_cards.len(), 26);

    // Adjacency symmetry check
    for sp in &data.spaces {
        for &nb in &sp.adjacent {
            assert!(
                data.spaces[nb].adjacent.contains(&sp.idx),
                "Asymmetric adjacency: {} -> {}",
                sp.id,
                data.spaces[nb].id
            );
        }
    }
}

#[test]
fn test_initial_state_and_clone_independence() {
    let data = load_repo_data();
    let state = GameState::new(&data, 42);
    assert_eq!(state.vp, 15);
    assert_eq!(state.turn, 1);
    assert_eq!(state.era, Era::Succession);
    assert_eq!(state.phase, Phase::TurnSetup);
    assert_eq!(state.tracks(Faction::Britain).debt_limit, 6);
    assert_eq!(state.tracks(Faction::Britain).navy_box_squadrons, 2);
    assert_eq!(state.tracks(Faction::France).navy_box_squadrons, 1);
    assert_eq!(state.draw_deck_order.len(), 15);
    assert_state_invariants(&state, &data);

    let mut cloned = state.clone();
    cloned.adjust_vp(5);
    assert_eq!(cloned.vp, 20);
    assert_eq!(state.vp, 15);
}

#[test]
fn test_all_41_event_and_26_ministry_cards_mapped_and_executable() {
    let data = load_repo_data();
    for card in &data.event_cards {
        let eff = event_card_effect(card.number);
        assert_ne!(eff, CardEffect::NoOp, "Event card {} unmapped!", card.id);
        for faction in [Faction::Britain, Faction::France] {
            let mut st = GameState::new(&data, card.number as u64);
            apply_action(&mut st, &data, &Action::SetupTurn).unwrap();
            let _ = execute_card_effect(&mut st, faction, &eff, &data);
            assert_state_invariants(&st, &data);
        }
    }
    for m in &data.ministry_cards {
        let eff = ministry_card_effect(&m.id);
        assert_ne!(eff, CardEffect::NoOp, "Ministry card {} unmapped!", m.id);
    }
}

#[test]
fn test_protection_conflict_and_ministry_cost_modifiers() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 7);

    // Gulf of St. Lawrence (Space_005, Market, base cost 3) adjacent to Louisbourg (Space_011, Fort) & Cabot Strait (Space_009, Naval)
    let st_lawrence = data.space_idx("Space_005").unwrap();
    let louisbourg = data.space_idx("Space_011").unwrap();
    let cabot = data.space_idx("Space_009").unwrap();
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 3);

    // Neutral Gulf of St. Lawrence (unflagged) is NOT Protected by French Louisbourg (Section 3.5/3.6/5.4.2)!
    state.spaces[louisbourg].alignment = Alignment::France;
    state.spaces[louisbourg].fort_damaged = false;
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 3);

    // Once Gulf of St. Lawrence IS French-flagged, undamaged French Fort Louisbourg -> +1 Protection modifier (3 -> 4)
    state.spaces[st_lawrence].alignment = Alignment::France;
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 4);

    // Damaged French Fort does NOT protect (back to 3); enemy Squadron DOES protect (+1 -> 4)
    state.spaces[louisbourg].fort_damaged = true;
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 3);
    state.spaces[cabot].squadron = Some(Faction::France);
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 4);

    // Conflict marker on target Market reduces base cost to 1 AP, AND Protection still adds +1 -> 2 AP!
    state.spaces[st_lawrence].conflict_markers = 1;
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 2);
    // Without Protection, Conflicted Market costs 1 AP
    state.spaces[cabot].squadron = None;
    assert_eq!(shift_space_cost(&state, Faction::Britain, st_lawrence, &data), 1);

    // Jonathan Swift (M-6) discounts Scotland/Ireland flagging by 1 Diplomacy AP for Britain
    let scot = data.space_idx("Space_032").unwrap(); // Scotland Alliance cost 2
    assert_eq!(shift_space_cost(&state, Faction::Britain, scot, &data), 2);
    let swift_idx = data.ministry_cards.iter().find(|c| c.id == "M-6").unwrap().idx;
    state.tracks_mut(Faction::Britain).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: swift_idx,
        is_revealed: false,
    });
    assert_eq!(shift_space_cost(&state, Faction::Britain, scot, &data), 1);
}

#[test]
fn test_era_restrictions_and_vp_sudden_death() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 11);

    let prussia_emp = data.space_idx("Space_041").unwrap();
    let sol = data.space_idx("Space_024").unwrap();
    assert!(!is_space_unlocked(&state, prussia_emp, &data));
    assert!(!is_space_unlocked(&state, sol, &data));

    state.era = Era::Empire;
    assert!(is_space_unlocked(&state, prussia_emp, &data));
    assert!(!is_space_unlocked(&state, sol, &data));

    state.era = Era::Revolution;
    assert!(is_space_unlocked(&state, sol, &data));

    // Sudden death at <= 0 -> Britain Auto Win (VP overflows below 0 without clamping!)
    let mut br_win = state.clone();
    br_win.adjust_vp(-20);
    assert_eq!(br_win.vp, -5);
    assert_eq!(br_win.phase, Phase::GameOver);
    assert_eq!(br_win.winner, Some(Faction::Britain));

    // Sudden death at >= 30 -> France Auto Win (VP overflows past 30 without clamping!)
    let mut fr_win = state.clone();
    fr_win.adjust_vp(20);
    assert_eq!(fr_win.vp, 35);
    assert_eq!(fr_win.phase, Phase::GameOver);
    assert_eq!(fr_win.winner, Some(Faction::France));
}

#[test]
fn test_debt_limit_penalty_and_james_watt() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 19);
    state.tracks_mut(Faction::Britain).debt = 6; // at limit
    let (added, ovf_vp) = state.add_debt(Faction::Britain, 2, &data);
    assert_eq!(added, 0);
    assert_eq!(ovf_vp, 2);
    // Rule 6.3 Hard Cap: Debt clamps at debt_limit (6), never exceeding it!
    assert_eq!(state.tracks(Faction::Britain).debt, 6);
    // Excess 2 Debt awards 2 VP to France (15 -> 17 toward France's 30 Auto Win)
    assert_eq!(state.vp, 17);

    // With James Watt (M-19), no VP penalty for overflowing Debt Limit (still clamped at 6)
    let watt_idx = data.ministry_cards.iter().find(|c| c.id == "M-19").unwrap().idx;
    state.tracks_mut(Faction::Britain).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: watt_idx,
        is_revealed: false,
    });
    let (_, watt_vp) = state.add_debt(Faction::Britain, 2, &data);
    assert_eq!(watt_vp, 0);
    assert_eq!(state.tracks(Faction::Britain).debt, 6);
    assert_eq!(state.vp, 17);
    assert!(
        state.tracks(Faction::Britain).active_ministries[0]
            .unwrap()
            .is_revealed,
        "M-19 James Watt should flip is_revealed = true when preventing excess Debt VP penalty"
    );
}

#[test]
fn test_full_turn_and_war_resolution_flow() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 12345);

    // 1. Turn Setup
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    assert_eq!(state.phase, Phase::MinistrySelection);
    assert_eq!(state.global_demand.len(), 3);
    assert_eq!(state.available_tiles.len(), 9);
    // Peace Step 6b (2nd Printing): deal 3 Event cards (hand size 3)
    assert_eq!(state.hand_cards(Faction::Britain).len(), 3);
    assert_eq!(state.hand_cards(Faction::France).len(), 3);

    // 2. Select 2 Ministries per player (4 selections)
    for _ in 0..4 {
        let legal = get_legal_actions(&state, &data);
        apply_action(&mut state, &data, &legal[0]).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSelectTile);
    assert_eq!(state.action_round, 1);

    // 3. Play through all 8 Action Rounds
    while state.phase != Phase::Scoring && state.phase != Phase::GameOver {
        let legal = get_legal_actions(&state, &data);
        let pick = legal
            .iter()
            .find(|a| matches!(a, Action::EndActionRound | Action::SkipEvent))
            .unwrap_or(&legal[0])
            .clone();
        apply_action(&mut state, &data, &pick).unwrap();
    }

    if state.phase == Phase::Scoring {
        apply_action(&mut state, &data, &Action::ResolveScoring).unwrap();
    }
    // Turn 1 is followed by War of the Spanish Succession
    if state.phase != Phase::GameOver {
        assert_eq!(state.phase, Phase::WarResolution);
        assert_eq!(state.pending_war, Some(WarCode::Wss));
        apply_action(&mut state, &data, &Action::ResolveWar).unwrap();
        if state.phase != Phase::GameOver {
            assert_eq!(state.turn, 2);
            assert_eq!(state.phase, Phase::TurnSetup);
        }
    }
    assert_state_invariants(&state, &data);
}

#[test]
fn test_1000_random_vs_random_games_simulation() {
    let data = load_repo_data();
    let mut br_wins = 0usize;
    let mut fr_wins = 0usize;
    let mut sudden_deaths = 0usize;
    let mut total_actions = 0usize;

    for game_seed in 1u64..=1000 {
        let mut state = GameState::new(&data, game_seed);
        let mut sim_rng = FastRng::new(game_seed.wrapping_mul(0x517C_C1B7_2722_0A95));
        let mut steps = 0usize;

        while state.phase != Phase::GameOver {
            let legal = get_legal_actions(&state, &data);
            assert!(
                !legal.is_empty(),
                "Deadlock in game {} at turn {} phase {:?}",
                game_seed,
                state.turn,
                state.phase
            );

            let choice = &legal[sim_rng.gen_range(legal.len())];
            apply_action(&mut state, &data, choice).unwrap_or_else(|e| {
                panic!(
                    "Illegal action {:?} returned by get_legal_actions in game {}: {}",
                    choice, game_seed, e
                )
            });

            steps += 1;
            assert!(
                steps < 2500,
                "Game {} exceeded step limit at turn {} phase {:?}",
                game_seed,
                state.turn,
                state.phase
            );

            // Spot-check invariants frequently (every step on first 50 games, every 10th step thereafter)
            if game_seed <= 50 || steps % 10 == 0 {
                assert_state_invariants(&state, &data);
            }
        }

        assert_state_invariants(&state, &data);
        total_actions += steps;
        if state.vp == 0 || state.vp == 30 {
            sudden_deaths += 1;
        }
        match state.winner {
            Some(Faction::Britain) => br_wins += 1,
            Some(Faction::France) => fr_wins += 1,
            None => panic!("Game {} finished with no winner!", game_seed),
        }
    }

    assert_eq!(br_wins + fr_wins, 1000);
    println!(
        "1000-Game Random Simulation PASSED: Britain={} ({:.1}%), France={} ({:.1}%), SuddenDeaths={}, AvgActions/Game={:.1}",
        br_wins,
        br_wins as f64 / 10.0,
        fr_wins,
        fr_wins as f64 / 10.0,
        sudden_deaths,
        total_actions as f64 / 1000.0
    );
}

#[test]
fn test_c_abi_ffi_roundtrip_json() {
    use crate::{apply_action_json, free_game, free_string, get_ui_state_json, init_game};
    use std::ffi::{CStr, CString};

    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();
    let action_c = CString::new(r#"{"type":"SetupTurn"}"#).unwrap();

    unsafe {
        let handle = init_game(c_dir.as_ptr(), 99);
        assert!(!handle.is_null());

        let initial_ptr = get_ui_state_json(handle);
        assert!(!initial_ptr.is_null());
        let initial_json = CStr::from_ptr(initial_ptr).to_str().unwrap().to_string();
        free_string(initial_ptr);
        assert!(initial_json.contains("\"SetupTurn\""));

        let after_ptr = apply_action_json(handle, action_c.as_ptr());
        assert!(!after_ptr.is_null());
        let after_json = CStr::from_ptr(after_ptr).to_str().unwrap().to_string();
        free_string(after_ptr);
        assert!(after_json.contains("\"MinistrySelection\""));

        free_game(handle);
    }
}

#[test]
fn test_card_tracker_zero_hidden_leak_and_valid_determinization() {
    use crate::ai::tracker::CardTracker;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 777);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    let tracker_br = CardTracker::from_state(&state, Faction::Britain, &data);
    // Peace Step 6b (2nd Printing): 15 Succession cards -> 3 Britain + 3 France + 9 Draw Deck (12 unseen)
    assert_eq!(tracker_br.own_hand.len(), 3);
    assert_eq!(tracker_br.opponent_hand_size, 3);
    assert_eq!(tracker_br.draw_deck_size, 9);
    assert_eq!(tracker_br.unseen_pool.len(), 12);

    // Check exact deck + opponent hand probabilities sum to 1.0 for every unseen card
    let deck_probs = tracker_br.remaining_deck_probabilities();
    let opp_probs = tracker_br.opponent_hand_probabilities();
    assert_eq!(deck_probs.len(), 12);
    for ((id1, pd), (id2, po)) in deck_probs.iter().zip(opp_probs.iter()) {
        assert_eq!(id1, id2);
        assert!((pd - 9.0 / 12.0).abs() < 1e-9);
        assert!((po - 3.0 / 12.0).abs() < 1e-9);
        assert!((pd + po - 1.0).abs() < 1e-9);
    }
    // Own hand cards must have 0.0 probability of being drawn next
    for &c_idx in &tracker_br.own_hand {
        assert_eq!(tracker_br.next_draw_probability(c_idx), 0.0);
    }

    // Zero-leak proof: swap France's 3 hidden hand cards with 3 cards from the draw deck
    let mut swapped = state.clone();
    let fr_hand = swapped.hand_cards(Faction::France);
    let n_swap = fr_hand.len();
    let deck_top: Vec<usize> = swapped.draw_deck_order[0..n_swap].to_vec();
    for i in 0..n_swap {
        swapped.card_zones[fr_hand[i]] = CardZone::InDrawDeck;
        swapped.card_zones[deck_top[i]] = CardZone::InFranceHand;
        swapped.draw_deck_order[i] = fr_hand[i];
    }
    assert_state_invariants(&swapped, &data);

    let tracker_swapped = CardTracker::from_state(&swapped, Faction::Britain, &data);
    assert_eq!(
        tracker_br, tracker_swapped,
        "CardTracker leaked hidden opponent hand vs draw deck!"
    );

    // Same RNG seed must produce identical determinization on both states
    let mut r1 = FastRng::new(9999);
    let mut r2 = FastRng::new(9999);
    let det1 = tracker_br.determinize(&state, &mut r1);
    let det2 = tracker_swapped.determinize(&swapped, &mut r2);
    assert_eq!(det1.hand_cards(Faction::France), det2.hand_cards(Faction::France));
    assert_eq!(det1.draw_deck_order, det2.draw_deck_order);
    assert_eq!(det1.hand_cards(Faction::Britain), state.hand_cards(Faction::Britain));

    // Sample 50 determinizations and verify invariants + variation
    let mut seen_hands = HashSet::new();
    for s in 0u64..50 {
        let mut r = FastRng::new(1000 + s);
        let det = tracker_br.determinize(&state, &mut r);
        assert_state_invariants(&det, &data);
        assert_eq!(det.hand_cards(Faction::Britain), state.hand_cards(Faction::Britain));
        seen_hands.insert(det.hand_cards(Faction::France));
    }
    assert!(seen_hands.len() > 10, "Determinizations did not vary opponent hands!");
}

#[test]
fn test_ministry_face_down_reveal_and_ai_zero_leakage() {
    use crate::ai::tracker::CardTracker;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 2027);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // France (Initiative) selects 2 Ministries, then Britain selects M-6 (Jonathan Swift) and M-7 (East India Co)
    for _ in 0..2 {
        let legal = get_legal_actions(&state, &data);
        apply_action(&mut state, &data, &legal[0]).unwrap();
    }
    let swift_idx = data.ministry_cards.iter().find(|c| c.id == "M-6").unwrap().idx;
    let eic_idx = data.ministry_cards.iter().find(|c| c.id == "M-7").unwrap().idx;
    apply_action(&mut state, &data, &Action::SelectMinistry { ministry_idx: swift_idx }).unwrap();
    apply_action(&mut state, &data, &Action::SelectMinistry { ministry_idx: eic_idx }).unwrap();

    // Both British Ministries must default to face-down (is_revealed == false)
    let br_slots = state.tracks(Faction::Britain).active_ministries;
    assert_eq!(
        br_slots[0],
        Some(ActiveMinistrySlot {
            ministry_idx: swift_idx,
            is_revealed: false,
        })
    );
    assert_eq!(
        br_slots[1],
        Some(ActiveMinistrySlot {
            ministry_idx: eic_idx,
            is_revealed: false,
        })
    );

    // Zero-leakage proof: swap Britain's 2 unrevealed Ministries to 2 other Succession-era Britain Ministries
    let alt_br: Vec<usize> = data
        .ministry_cards
        .iter()
        .filter(|m| {
            m.faction == Faction::Britain
                && m.available_eras.contains(&Era::Succession)
                && m.idx != swift_idx
                && m.idx != eic_idx
        })
        .map(|m| m.idx)
        .collect();
    assert!(alt_br.len() >= 2);

    let mut swapped = state.clone();
    swapped.tracks_mut(Faction::Britain).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: alt_br[0],
        is_revealed: false,
    });
    swapped.tracks_mut(Faction::Britain).active_ministries[1] = Some(ActiveMinistrySlot {
        ministry_idx: alt_br[1],
        is_revealed: false,
    });

    let tracker_fr_1 = CardTracker::from_state(&state, Faction::France, &data);
    let tracker_fr_2 = CardTracker::from_state(&swapped, Faction::France, &data);
    assert_eq!(tracker_fr_1.opponent_revealed_ministries, [None, None]);
    assert_eq!(tracker_fr_1.opponent_hidden_ministry_count, 2);
    assert_eq!(
        tracker_fr_1, tracker_fr_2,
        "CardTracker leaked Britain's unrevealed Ministry cards to France AI!"
    );

    // Identical RNG seed must yield identical determinized Britain Ministries
    let mut r1 = FastRng::new(4242);
    let mut r2 = FastRng::new(4242);
    let det1 = tracker_fr_1.determinize(&state, &mut r1);
    let det2 = tracker_fr_2.determinize(&swapped, &mut r2);
    assert_eq!(
        det1.tracks(Faction::Britain).active_ministries,
        det2.tracks(Faction::Britain).active_ministries
    );

    // Sampling 50 determinizations must explore multiple Era-available Britain Ministries
    let mut sampled_pairs = HashSet::new();
    for s in 0u64..50 {
        let mut r = FastRng::new(5000 + s);
        let det = tracker_fr_1.determinize(&state, &mut r);
        let slots = det.tracks(Faction::Britain).active_ministries;
        let m0 = slots[0].unwrap().ministry_idx;
        let m1 = slots[1].unwrap().ministry_idx;
        assert_ne!(m0, m1, "Determinized opponent Ministries must be distinct");
        assert!(data.ministry_cards[m0].available_eras.contains(&Era::Succession));
        assert!(data.ministry_cards[m1].available_eras.contains(&Era::Succession));
        sampled_pairs.insert((m0, m1));
    }
    assert!(sampled_pairs.len() > 3, "Determinizations did not vary hidden opponent Ministries!");

    // Trigger M-6 (Jonathan Swift) by having Britain shift Scotland (Space_032)
    let scot = data.space_idx("Space_032").unwrap();
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSpendAp;
    state.dip_ap = 2;
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: scot,
            ap_type: crate::data::ApType::Diplomacy,
        },
    )
    .unwrap();
    assert!(
        state.tracks(Faction::Britain).active_ministries[0].unwrap().is_revealed,
        "M-6 Jonathan Swift must flip is_revealed = true when discounting Scotland!"
    );
    assert!(
        !state.tracks(Faction::Britain).active_ministries[1].unwrap().is_revealed,
        "Unused M-7 East India Company must remain face-down!"
    );

    // Now France AI's CardTracker sees revealed slot 0 while continuing to sample hidden slot 1
    let tracker_after = CardTracker::from_state(&state, Faction::France, &data);
    assert_eq!(tracker_after.opponent_revealed_ministries, [Some(swift_idx), None]);
    assert_eq!(tracker_after.opponent_hidden_ministry_count, 1);
    for s in 0u64..25 {
        let mut r = FastRng::new(8000 + s);
        let det = tracker_after.determinize(&state, &mut r);
        let slots = det.tracks(Faction::Britain).active_ministries;
        assert_eq!(
            slots[0],
            Some(ActiveMinistrySlot {
                ministry_idx: swift_idx,
                is_revealed: true,
            })
        );
        assert_ne!(slots[1].unwrap().ministry_idx, swift_idx);
        assert!(!slots[1].unwrap().is_revealed);
    }

    // Verify JSON serialization exposes `is_revealed`
    let json = serde_json::to_string(&state).unwrap();
    assert!(json.contains("\"is_revealed\":true"));
    assert!(json.contains("\"is_revealed\":false"));
}

#[test]
fn test_turn_tiles_fixed_order_and_per_faction_draft_sequence() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 3030);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // All 9 dealt tiles start Available in fixed slot order
    assert_eq!(state.turn_tiles.len(), 9);
    let initial_order: Vec<usize> = state.turn_tiles.iter().map(|t| t.tile_idx).collect();
    assert_eq!(initial_order, state.available_tiles);
    assert!(state.turn_tiles.iter().all(|t| t.status == TurnTileStatus::Available && t.draft_order.is_none()));

    // Complete Ministry Selection (4 picks)
    for _ in 0..4 {
        let legal = get_legal_actions(&state, &data);
        apply_action(&mut state, &data, &legal[0]).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSelectTile);
    assert_eq!(state.active_player, Faction::France);

    // AR 1 (France) drafts slot 0 -> Active (France #1), then End AR -> UsedByFrance (#1)
    let t0 = initial_order[0];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: t0 }).unwrap();
    assert_eq!(state.turn_tiles[0].status, TurnTileStatus::Active);
    assert_eq!(state.turn_tiles[0].drafted_by, Some(Faction::France));
    assert_eq!(state.turn_tiles[0].draft_order, Some(1));
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.turn_tiles[0].status, TurnTileStatus::UsedByFrance);
    assert_eq!(state.turn_tiles[0].draft_order, Some(1));

    // AR 2 (Britain) drafts slot 3 -> Active (Britain #1), then End AR -> UsedByBritain (#1)
    let t3 = initial_order[3];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: t3 }).unwrap();
    assert_eq!(state.turn_tiles[3].status, TurnTileStatus::Active);
    assert_eq!(state.turn_tiles[3].drafted_by, Some(Faction::Britain));
    assert_eq!(state.turn_tiles[3].draft_order, Some(1));
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.turn_tiles[3].status, TurnTileStatus::UsedByBritain);
    assert_eq!(state.turn_tiles[3].draft_order, Some(1));

    // AR 3 (France) drafts slot 6 -> Active (France #2), then End AR -> UsedByFrance (#2)
    let t6 = initial_order[6];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: t6 }).unwrap();
    assert_eq!(state.turn_tiles[6].status, TurnTileStatus::Active);
    assert_eq!(state.turn_tiles[6].drafted_by, Some(Faction::France));
    assert_eq!(state.turn_tiles[6].draft_order, Some(2));
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.turn_tiles[6].status, TurnTileStatus::UsedByFrance);
    assert_eq!(state.turn_tiles[6].draft_order, Some(2));

    // AR 4 (Britain) drafts slot 1 -> Active (Britain #2)
    let t1 = initial_order[1];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: t1 }).unwrap();
    assert_eq!(state.turn_tiles[1].status, TurnTileStatus::Active);
    assert_eq!(state.turn_tiles[1].drafted_by, Some(Faction::Britain));
    assert_eq!(state.turn_tiles[1].draft_order, Some(2));

    // Fixed 9-slot grid order must never shift during the turn
    let current_order: Vec<usize> = state.turn_tiles.iter().map(|t| t.tile_idx).collect();
    assert_eq!(current_order, initial_order);

    let json = serde_json::to_string(&state).unwrap();
    assert!(json.contains("\"turn_tiles\""));
    assert!(json.contains("\"UsedByFrance\""));
    assert!(json.contains("\"UsedByBritain\""));
    assert!(json.contains("\"Active\""));
}

#[test]
fn test_advantage_setup_states_and_mid_turn_persistence() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 4040);

    let wheat_idx = *data.advantage_by_name.get("Wheat").expect("Wheat advantage");
    let algonquin_idx = *data
        .advantage_by_name
        .get("Algonquin Raids")
        .expect("Algonquin Raids advantage");
    let fur_idx = *data
        .advantage_by_name
        .get("Fur Trade")
        .expect("Fur Trade advantage");

    // 1. Initial Setup: Britain starts with Wheat, France starts with Algonquin Raids (both face-up & ready)
    let wheat = state.advantages[wheat_idx];
    assert_eq!(wheat.owner, Some(Faction::Britain));
    assert!(wheat.is_face_up);
    assert!(!wheat.acquired_this_turn);
    assert!(!wheat.is_exhausted);

    let alg = state.advantages[algonquin_idx];
    assert_eq!(alg.owner, Some(Faction::France));
    assert!(alg.is_face_up);
    assert!(!alg.acquired_this_turn);
    assert!(!alg.is_exhausted);

    // All other 20 Advantages start unowned & face-down on board pentagons
    for (idx, adv) in state.advantages.iter().enumerate() {
        if idx != wheat_idx && idx != algonquin_idx {
            assert_eq!(adv.owner, None);
            assert!(!adv.is_face_up);
            assert!(!adv.acquired_this_turn);
            assert!(!adv.is_exhausted);
        }
    }

    // 2. Britain activates starting Wheat on Turn 1 -> becomes is_exhausted = true
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    state.advantage_used_this_ar = false;
    assert!(get_legal_actions(&state, &data).contains(&Action::ActivateAdvantage {
        advantage_idx: wheat_idx
    }));
    apply_action(
        &mut state,
        &data,
        &Action::ActivateAdvantage {
            advantage_idx: wheat_idx,
        },
    )
    .unwrap();
    assert!(state.advantages[wheat_idx].is_exhausted);

    // 3. Britain flags Hudson Bay (Space_001) mid-turn -> earns Fur Trade with acquired_this_turn = true
    let hudson_idx = data.space_idx("Space_001").unwrap();
    state.spaces[hudson_idx].alignment = Alignment::Britain;
    state.recompute_advantage_owners(&data);
    let fur = state.advantages[fur_idx];
    assert_eq!(fur.owner, Some(Faction::Britain));
    assert!(fur.is_face_up);
    assert!(fur.acquired_this_turn);
    assert!(!fur.is_exhausted);

    // Newly acquired Fur Trade cannot be activated until next turn's Reset Phase
    state.advantage_used_this_ar = false;
    assert!(!get_legal_actions(&state, &data).contains(&Action::ActivateAdvantage {
        advantage_idx: fur_idx
    }));
    assert!(apply_action(
        &mut state,
        &data,
        &Action::ActivateAdvantage {
            advantage_idx: fur_idx,
        }
    )
    .is_err());

    // 4. Exhausted Wheat is lost mid-turn (Chesapeake unflagged) -> returns to board pentagon keeping is_exhausted = true!
    let chesapeake_idx = data.space_idx("Space_029").unwrap();
    state.spaces[chesapeake_idx].alignment = Alignment::Neutral;
    state.recompute_advantage_owners(&data);
    let wheat_returned = state.advantages[wheat_idx];
    assert_eq!(wheat_returned.owner, None);
    assert!(!wheat_returned.is_face_up);
    assert!(!wheat_returned.acquired_this_turn);
    assert!(
        wheat_returned.is_exhausted,
        "Exhausted Advantage lost mid-turn must keep is_exhausted = true on its board pentagon until Reset Phase!"
    );

    // 5. Reset Phase (End-of-Turn Scoring) resets is_exhausted AND acquired_this_turn on all Advantages
    state.phase = Phase::Scoring;
    apply_action(&mut state, &data, &Action::ResolveScoring).unwrap();
    assert!(!state.advantages[wheat_idx].is_exhausted);
    assert!(!state.advantages[fur_idx].acquired_this_turn);
    assert!(state.advantages[fur_idx].is_face_up);

    // 6. Verify JSON serialization exposes all 3 Advantage flags
    let json = serde_json::to_string(&state).unwrap();
    assert!(json.contains("\"is_face_up\":"));
    assert!(json.contains("\"acquired_this_turn\":"));
    assert!(json.contains("\"is_exhausted\":"));
}

#[test]
fn test_strategic_evaluator_monotonicity_and_war_urgency() {
    use crate::ai::heuristic::{evaluate_state, raw_strategic_score};

    let data = load_repo_data();
    let mut base = GameState::new(&data, 33);
    apply_action(&mut base, &data, &Action::SetupTurn).unwrap();

    // Zero-sum symmetry
    let eb = evaluate_state(&base, Faction::Britain, &data);
    let ef = evaluate_state(&base, Faction::France, &data);
    assert!((eb + ef - 1.0).abs() < 1e-9);

    // Lower VP (toward 0 = Britain Auto Win) strictly increases Britain's score
    let mut br_better_vp = base.clone();
    br_better_vp.vp = 9;
    assert!(evaluate_state(&br_better_vp, Faction::Britain, &data) > eb);

    // Lower Debt strictly improves economic evaluation
    let mut more_debt = base.clone();
    more_debt.tracks_mut(Faction::Britain).debt = 5;
    assert!(
        raw_strategic_score(&more_debt, Faction::Britain, &data)
            < raw_strategic_score(&base, Faction::Britain, &data)
    );

    // Bonus War Tiles weighted higher on War Turn (Turn 1 -> WSS) than non-War Turn (Turn 2)
    let mut t1_wt = base.clone();
    t1_wt.turn = 1;
    t1_wt.tracks_mut(Faction::Britain).bonus_war_tiles_assigned = 3;
    let t1_delta = raw_strategic_score(&t1_wt, Faction::Britain, &data)
        - raw_strategic_score(&base, Faction::Britain, &data);

    let mut t2_base = base.clone();
    t2_base.turn = 2;
    let mut t2_wt = t2_base.clone();
    t2_wt.tracks_mut(Faction::Britain).bonus_war_tiles_assigned = 3;
    let t2_delta = raw_strategic_score(&t2_wt, Faction::Britain, &data)
        - raw_strategic_score(&t2_base, Faction::Britain, &data);

    assert!(
        t1_delta > t2_delta,
        "War readiness should be weighted higher before a War turn ({:.2} vs {:.2})",
        t1_delta,
        t2_delta
    );
}

#[test]
fn test_c_abi_compute_ai_move_json() {
    use crate::{
        apply_action_json, compute_ai_move_json, compute_ai_move_ms_json, free_game, free_string,
        init_game,
    };
    use std::ffi::{CStr, CString};

    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();

    unsafe {
        let handle = init_game(c_dir.as_ptr(), 2026);
        assert!(!handle.is_null());

        // Advance through SetupTurn + 4 Ministry picks using compute_ai_move_ms_json
        for _ in 0..6 {
            let act_ptr = compute_ai_move_ms_json(handle, 15);
            assert!(!act_ptr.is_null());
            let act_json = CStr::from_ptr(act_ptr).to_str().unwrap().to_string();
            let parsed: Action = serde_json::from_str(&act_json).expect("Valid Action JSON");
            assert!(
                get_legal_actions(&(*handle).state, &(*handle).data).contains(&parsed),
                "AI returned illegal action via FFI: {:?}",
                parsed
            );
            let res_ptr = apply_action_json(handle, act_ptr);
            assert!(!res_ptr.is_null());
            free_string(res_ptr);
            free_string(act_ptr);
        }

        // Also test difficulty preset API (0 = Easy ~150ms)
        let easy_ptr = compute_ai_move_json(handle, 0);
        assert!(!easy_ptr.is_null());
        let easy_json = CStr::from_ptr(easy_ptr).to_str().unwrap().to_string();
        let easy_act: Action = serde_json::from_str(&easy_json).expect("Valid Easy Action JSON");
        assert!(get_legal_actions(&(*handle).state, &(*handle).data).contains(&easy_act));
        free_string(easy_ptr);

        free_game(handle);
    }
}

#[test]
fn test_ai_hard_preset_coherence_and_throughput() {
    use crate::ai::mcts::{run_ismcts_search, Difficulty};

    let data = load_repo_data();
    let mut state = GameState::new(&data, 555);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    for _ in 0..4 {
        let legal = get_legal_actions(&state, &data);
        apply_action(&mut state, &data, &legal[0]).unwrap();
    }
    // Draft first tile and skip event so we are in ActionRoundSpendAp with 4+2 AP
    let tile_act = get_legal_actions(&state, &data)[0].clone();
    apply_action(&mut state, &data, &tile_act).unwrap();
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }

    // Run Hard-preset search (capped to 400ms in debug, full 2000ms in release!)
    let budget = if cfg!(debug_assertions) {
        250
    } else {
        Difficulty::Hard.time_budget_ms()
    };
    let stats = run_ismcts_search(
        &state,
        state.active_player,
        budget,
        Difficulty::Hard.rollout_plies(),
        0.0,
        42,
        &data,
    );
    let chosen = stats.best_action.expect("Hard AI must choose an action");
    assert_ne!(
        chosen,
        Action::EndActionRound,
        "Hard AI should not end an Action Round with 6 unspent AP!"
    );
    println!(
        "Hard IS-MCTS ({}ms budget): {} iterations, {} tree nodes, est_win={:.3}, chosen={:?}",
        budget, stats.iterations, stats.tree_nodes, stats.estimated_win_prob, chosen
    );
}

#[test]
fn test_ai_tournament_hard_vs_random_and_hard_vs_easy() {
    use crate::ai::mcts::run_ismcts_search;

    let data = load_repo_data();

    // Scale per-move budgets cleanly so debug tests stay brisk while --release runs deep search
    let (games_per_matchup, hard_ms, easy_ms) = if cfg!(debug_assertions) {
        (4usize, 12u64, 2u64)
    } else {
        (16usize, 30u64, 3u64)
    };

    // --- Tournament A: Hard IS-MCTS vs Random (alternating Britain & France) ---
    let mut hard_vs_rand_wins = 0usize;
    let mut hard_vp_margin_sum: i64 = 0;

    for g in 0..games_per_matchup {
        let ai_faction = if g % 2 == 0 {
            Faction::Britain
        } else {
            Faction::France
        };
        let mut state = GameState::new(&data, 10_000 + g as u64);
        let mut rand_rng = FastRng::new(20_000 + g as u64);

        while state.phase != Phase::GameOver {
            let legal = get_legal_actions(&state, &data);
            let act = if legal.len() == 1 {
                legal[0].clone()
            } else if state.active_player == ai_faction {
                run_ismcts_search(&state, ai_faction, hard_ms, 14, 0.0, 0, &data)
                    .best_action
                    .unwrap()
            } else {
                legal[rand_rng.gen_range(legal.len())].clone()
            };
            apply_action(&mut state, &data, &act).unwrap();
        }
        assert_state_invariants(&state, &data);
        if state.winner == Some(ai_faction) {
            hard_vs_rand_wins += 1;
        }
        let signed_margin = match ai_faction {
            Faction::Britain => 15 - state.vp as i64,
            Faction::France => state.vp as i64 - 15,
        };
        hard_vp_margin_sum += signed_margin;
    }

    let rand_win_rate = hard_vs_rand_wins as f64 / games_per_matchup as f64;
    println!(
        "Tournament A [Hard IS-MCTS ({}ms) vs Random]: {}/{} wins ({:.1}%), avg VP margin={:+.2}",
        hard_ms,
        hard_vs_rand_wins,
        games_per_matchup,
        rand_win_rate * 100.0,
        hard_vp_margin_sum as f64 / games_per_matchup as f64
    );
    assert!(
        rand_win_rate >= 0.75,
        "Hard IS-MCTS should decisively beat Random (got {:.1}%)",
        rand_win_rate * 100.0
    );

    // --- Tournament B: Hard IS-MCTS vs Easy IS-MCTS (alternating sides) ---
    let mut hard_vs_easy_wins = 0usize;
    let mut he_vp_margin_sum: i64 = 0;

    for g in 0..games_per_matchup {
        let hard_faction = if g % 2 == 0 {
            Faction::Britain
        } else {
            Faction::France
        };
        let mut state = GameState::new(&data, 30_000 + g as u64);

        while state.phase != Phase::GameOver {
            let legal = get_legal_actions(&state, &data);
            let act = if legal.len() == 1 {
                legal[0].clone()
            } else if state.active_player == hard_faction {
                run_ismcts_search(&state, hard_faction, hard_ms, 10, 0.0, 0, &data)
                    .best_action
                    .unwrap()
            } else {
                run_ismcts_search(
                    &state,
                    state.active_player,
                    easy_ms,
                    2,
                    0.45,
                    0,
                    &data,
                )
                .best_action
                .unwrap()
            };
            apply_action(&mut state, &data, &act).unwrap();
        }
        assert_state_invariants(&state, &data);
        if state.winner == Some(hard_faction) {
            hard_vs_easy_wins += 1;
        }
        let signed_margin = match hard_faction {
            Faction::Britain => 15 - state.vp as i64,
            Faction::France => state.vp as i64 - 15,
        };
        he_vp_margin_sum += signed_margin;
    }

    let easy_win_rate = hard_vs_easy_wins as f64 / games_per_matchup as f64;
    println!(
        "Tournament B [Hard IS-MCTS ({}ms) vs Easy IS-MCTS ({}ms + noise)]: {}/{} wins ({:.1}%), avg VP margin={:+.2}",
        hard_ms,
        easy_ms,
        hard_vs_easy_wins,
        games_per_matchup,
        easy_win_rate * 100.0,
        he_vp_margin_sum as f64 / games_per_matchup as f64
    );
    assert!(
        easy_win_rate >= 0.625,
        "Hard IS-MCTS should outperform Easy IS-MCTS (got {:.1}%)",
        easy_win_rate * 100.0
    );
}

#[test]
fn test_2nd_printing_sequence_of_play_rules() {
    let data = load_repo_data();

    // --- 1. Peace Step 6b: Deal 3 Event cards and discard down to 3 ---
    let mut state = GameState::new(&data, 2026);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    assert_eq!(state.hand_cards(Faction::Britain).len(), 3, "Turn 1 Step 6b should deal 3 cards to Britain");
    assert_eq!(state.hand_cards(Faction::France).len(), 3, "Turn 1 Step 6b should deal 3 cards to France");

    // Pick 2 Ministries for France (specifically M-1 Fleury + M-4 Jacobite Uprisings so slot 1 won't auto-reveal during Scoring)
    let fr_m0 = data.ministry_cards.iter().find(|c| c.id == "M-1").unwrap().idx;
    let fr_m1 = data.ministry_cards.iter().find(|c| c.id == "M-4").unwrap().idx;
    apply_action(&mut state, &data, &Action::SelectMinistry { ministry_idx: fr_m0 }).unwrap();
    apply_action(&mut state, &data, &Action::SelectMinistry { ministry_idx: fr_m1 }).unwrap();

    let br_m0 = match get_legal_actions(&state, &data)[0] {
        Action::SelectMinistry { ministry_idx } => ministry_idx,
        _ => panic!("Expected SelectMinistry"),
    };
    apply_action(&mut state, &data, &Action::SelectMinistry { ministry_idx: br_m0 }).unwrap();
    let br_m1 = match get_legal_actions(&state, &data)[0] {
        Action::SelectMinistry { ministry_idx } => ministry_idx,
        _ => panic!("Expected SelectMinistry"),
    };
    apply_action(&mut state, &data, &Action::SelectMinistry { ministry_idx: br_m1 }).unwrap();

    // Reveal France slot 0 and keep France slot 1 face-down; reveal BOTH of Britain's Ministries
    state.tracks_mut(Faction::France).active_ministries[0].as_mut().unwrap().is_revealed = true;
    state.tracks_mut(Faction::Britain).active_ministries[0].as_mut().unwrap().is_revealed = true;
    state.tracks_mut(Faction::Britain).active_ministries[1].as_mut().unwrap().is_revealed = true;

    // --- 2. Peace Step 10: Forfeit TP > 4 BEFORE Scoring (while keeping TP earned during Scoring) ---
    state.tracks_mut(Faction::Britain).treaty_points = 7;
    state.tracks_mut(Faction::France).treaty_points = 6;
    // Neutralize markets so Global Demand awards 0 TP to verify exact cap at 4
    for s in &mut state.spaces {
        s.alignment = Alignment::Neutral;
    }
    state.phase = Phase::Scoring;
    apply_action(&mut state, &data, &Action::ResolveScoring).unwrap();
    assert_eq!(state.tracks(Faction::Britain).treaty_points, 4, "Step 10 must forfeit Britain TP > 4 before Scoring");
    assert_eq!(state.tracks(Faction::France).treaty_points, 4, "Step 10 must forfeit France TP > 4 before Scoring");

    // Advance past WSS War to Turn 2 TurnSetup
    assert_eq!(state.phase, Phase::WarResolution);
    apply_action(&mut state, &data, &Action::ResolveWar).unwrap();
    assert_eq!(state.turn, 2);
    assert_eq!(state.phase, Phase::TurnSetup);

    // Carry 3 cards in hand into Turn 2 -> Step 6b deals 3 (6 total each) and pauses in Phase::EventHandDiscard
    // until both players interactively discard down to 3 (6 excess cards total into discard pile)!
    let discard_before = state
        .card_zones
        .iter()
        .filter(|&&z| z == CardZone::InDiscardPile)
        .count();
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    assert_eq!(state.phase, Phase::EventHandDiscard, "Turn 2 Step 6b with > 3 cards must pause in EventHandDiscard");
    while state.phase == Phase::EventHandDiscard {
        let legal = get_legal_actions(&state, &data);
        assert!(!legal.is_empty());
        assert!(matches!(legal[0], Action::DiscardEventCard { .. }));
        apply_action(&mut state, &data, &legal[0]).unwrap();
    }
    assert_eq!(state.hand_cards(Faction::Britain).len(), 3, "Turn 2 Step 6b must discard down to 3 for Britain");
    assert_eq!(state.hand_cards(Faction::France).len(), 3, "Turn 2 Step 6b must discard down to 3 for France");
    let discard_after = state
        .card_zones
        .iter()
        .filter(|&&z| z == CardZone::InDiscardPile)
        .count();
    assert!(discard_after >= discard_before + 6, "Turn 2 Step 6b should move 6 excess cards (3 per player) to discard");
    assert_state_invariants(&state, &data);

    // --- 3. Peace Step 7b (Turn 2): Retained Ministries + optional exchange of face-down only ---
    // Britain had BOTH Ministries revealed, so Britain's Step 7b auto-completed; only France (with face-down slot 1) acts!
    assert_eq!(state.phase, Phase::MinistrySelection);
    assert_eq!(state.active_player, Faction::France);
    assert_eq!(state.tracks(Faction::France).active_ministries[0].unwrap().ministry_idx, fr_m0);
    assert!(state.tracks(Faction::France).active_ministries[0].unwrap().is_revealed);
    assert_eq!(state.tracks(Faction::France).active_ministries[1].unwrap().ministry_idx, fr_m1);
    assert!(!state.tracks(Faction::France).active_ministries[1].unwrap().is_revealed);

    let legal_7b = get_legal_actions(&state, &data);
    assert!(legal_7b.contains(&Action::FinishMinistryPhase), "Step 7b must allow keeping face-down Ministries");
    assert!(
        !legal_7b.iter().any(|a| matches!(a, Action::ExchangeMinistry { slot_idx: 0, .. })),
        "Revealed Ministry slot 0 must NOT be exchangeable in Step 7b"
    );
    let swap_act = legal_7b
        .iter()
        .find(|a| matches!(a, Action::ExchangeMinistry { slot_idx: 1, .. }))
        .expect("Face-down Ministry slot 1 must be exchangeable in Step 7b")
        .clone();
    apply_action(&mut state, &data, &swap_act).unwrap();
    // After exchanging its only face-down slot, France completes Step 7b and Turn 2 enters AR 1 directly!
    assert_eq!(state.phase, Phase::ActionRoundSelectTile);
    assert_eq!(state.action_round, 1);

    // --- 4. Peace Step 13: Instant victory on sweeping all 4 Regional Awards + all 3 Global Demand ---
    let mut sweep = GameState::new(&data, 777);
    apply_action(&mut sweep, &data, &Action::SetupTurn).unwrap();
    sweep.vp = 15; // Midpoint VP — not near 30 — to verify sweep victory independent of VP=30!
    // Give Britain 2 flags in each of the 4 regions (satisfying even +2 margin Award_3/Award_2)
    // + 1 market of each active Global Demand commodity (and 0 for France)
    for s in &mut sweep.spaces {
        s.alignment = Alignment::Neutral;
    }
    for region in crate::data::Region::MAP_REGIONS {
        for &idx in data
            .map_space_indices
            .iter()
            .filter(|&&i| {
                data.spaces[i].region == region
                    && matches!(
                        data.spaces[i].category,
                        crate::data::SpaceCategory::Political | crate::data::SpaceCategory::Market
                    )
            })
            .take(2)
        {
            sweep.spaces[idx].alignment = Alignment::Britain;
        }
    }
    for comm in sweep.global_demand.clone() {
        if let Some(&idx) = data.map_space_indices.iter().find(|&&i| {
            data.spaces[i].category == crate::data::SpaceCategory::Market
                && data.spaces[i].commodity == Some(comm)
        }) {
            sweep.spaces[idx].alignment = Alignment::Britain;
        }
    }
    sweep.phase = Phase::Scoring;
    apply_action(&mut sweep, &data, &Action::ResolveScoring).unwrap();
    assert_eq!(sweep.phase, Phase::GameOver, "Peace Step 13 must trigger instant victory when sweeping 4 Awards + 3 Global Demand");
    assert_eq!(sweep.winner, Some(Faction::Britain));

    // --- 5. War Step 2: Instant victory check on VP threshold after War Resolution ---
    let mut war_win = GameState::new(&data, 888);
    war_win.vp = 1;
    war_win.pending_war = Some(WarCode::Wss);
    war_win.phase = Phase::WarResolution;
    // Give Britain overwhelming theater control in WSS so Britain gains >= 2 VP -> hits <= 0 (Britain Auto Win!)
    for tag in WarCode::Wss.theater_tags() {
        if let Some(sp_list) = data.spaces_by_war_theater.get(&tag) {
            for &idx in sp_list {
                war_win.spaces[idx].alignment = Alignment::Britain;
            }
        }
    }
    apply_action(&mut war_win, &data, &Action::ResolveWar).unwrap();
    assert_eq!(war_win.phase, Phase::GameOver, "War Step 2 must trigger instant victory at <= 0 VP");
    assert_eq!(war_win.winner, Some(Faction::Britain));
    assert!(war_win.vp <= 0, "Expected VP <= 0 (Britain Auto Win), got {}", war_win.vp);
}

#[test]
fn test_regional_award_era_lifecycle_scoring_and_zero_leakage() {
    use crate::ai::heuristic::raw_strategic_score;
    use crate::ai::tracker::CardTracker;
    use crate::data::{AwardTileKind, Region};
    use crate::state::{RegionAwardBox, RegionAwardSlot};

    let data = load_repo_data();
    assert_eq!(data.award_tiles.len(), 5, "Expected 5 Regional Award designs in tiles.json");
    let total_copies: u8 = data.award_tiles.iter().map(|a| a.copies).sum();
    assert_eq!(total_copies, 8, "Regional Award Era pool must sum to 8 tiles");

    // 1. Era start (Turn 1) distributes all 8 tiles across 4 regions: Top revealed, Bottom hidden
    let mut state = GameState::new(&data, 9090);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    let mut dealt: Vec<AwardTileKind> = Vec::new();
    for bx in &state.region_awards {
        let top = bx.top.expect("Top Award tile must exist on Turn 1");
        let bot = bx.bottom.expect("Bottom Award tile must exist on Turn 1");
        assert!(top.is_revealed, "Top Award tile must be revealed on Turn 1");
        assert!(!bot.is_revealed, "Bottom Award tile must be face-down on Turn 1");
        dealt.push(top.tile);
        dealt.push(bot.tile);
    }
    dealt.sort();
    let mut expected = AwardTileKind::ERA_POOL.to_vec();
    expected.sort();
    assert_eq!(dealt, expected, "Turn 1 must deal exact 8-tile Era Award multiset");

    // 2. Zero-leakage proof: permuting hidden Bottom Award tiles must NOT alter CardTracker or determinizations
    let tracker_orig = CardTracker::from_state(&state, Faction::Britain, &data);
    assert_eq!(tracker_orig.hidden_bottom_award_regions, vec![0, 1, 2, 3]);
    assert_eq!(tracker_orig.remaining_award_pool.len(), 4);

    let mut rotated = state.clone();
    let orig_bots = [
        rotated.region_awards[0].bottom,
        rotated.region_awards[1].bottom,
        rotated.region_awards[2].bottom,
        rotated.region_awards[3].bottom,
    ];
    for i in 0..4 {
        rotated.region_awards[i].bottom = orig_bots[(i + 1) % 4];
    }
    let tracker_rot = CardTracker::from_state(&rotated, Faction::Britain, &data);
    assert_eq!(
        tracker_orig, tracker_rot,
        "CardTracker leaked hidden Bottom Regional Award tiles!"
    );

    let mut rng1 = FastRng::new(12345);
    let mut rng2 = FastRng::new(12345);
    let det1 = tracker_orig.determinize(&state, &mut rng1);
    let det2 = tracker_rot.determinize(&rotated, &mut rng2);
    assert_eq!(det1.region_awards, det2.region_awards);

    // Determinized Bottom tiles must always be a valid permutation of the 4 remaining tiles (never leaked)
    let mut seen_assignments = HashSet::new();
    for s in 0u64..30 {
        let mut r = FastRng::new(5000 + s);
        let det = tracker_orig.determinize(&state, &mut r);
        let mut bots: Vec<AwardTileKind> = det
            .region_awards
            .iter()
            .map(|b| b.bottom.unwrap().tile)
            .collect();
        seen_assignments.insert(bots.clone());
        bots.sort();
        assert_eq!(bots, tracker_orig.remaining_award_pool);
    }
    assert!(seen_assignments.len() > 2, "Determinized Bottom Award tiles should sample across permutations");

    // 3. Exact margin & reward scoring verification (+2 required for Award3/Award2, +1 for others)
    let mut sc = GameState::new(&data, 9091);
    apply_action(&mut sc, &data, &Action::SetupTurn).unwrap();
    sc.vp = 15;
    sc.tracks_mut(Faction::Britain).treaty_points = 0;
    sc.tracks_mut(Faction::France).treaty_points = 0;
    for sp in &mut sc.spaces {
        sp.alignment = Alignment::Neutral;
    }
    // Clear Global Demand so only Regional Awards contribute VP/TP
    sc.global_demand.clear();
    sc.region_awards = [
        // North America: Award3 (+3 VP, needs +2) -> give Britain ONLY +1 flag (must NOT score!)
        RegionAwardBox {
            top: Some(RegionAwardSlot { tile: AwardTileKind::Award3, is_revealed: true }),
            bottom: Some(RegionAwardSlot { tile: AwardTileKind::Award1, is_revealed: false }),
        },
        // Europe: Award2 (+2 VP, needs +2) -> give Britain +2 flags (MUST score +2 VP!)
        RegionAwardBox {
            top: Some(RegionAwardSlot { tile: AwardTileKind::Award2, is_revealed: true }),
            bottom: Some(RegionAwardSlot { tile: AwardTileKind::Award1, is_revealed: false }),
        },
        // Caribbean: Award1Trp (+1 VP +1 TP, needs +1) -> give Britain +1 flag (MUST score +1 VP +1 TP!)
        RegionAwardBox {
            top: Some(RegionAwardSlot { tile: AwardTileKind::Award1Trp, is_revealed: true }),
            bottom: Some(RegionAwardSlot { tile: AwardTileKind::Award0Trp, is_revealed: false }),
        },
        // India: Award0Trp (0 VP +1 TP, needs +1) -> give France +1 flag (MUST score 0 VP +1 TP!)
        RegionAwardBox {
            top: Some(RegionAwardSlot { tile: AwardTileKind::Award0Trp, is_revealed: true }),
            bottom: Some(RegionAwardSlot { tile: AwardTileKind::Award1Trp, is_revealed: false }),
        },
    ];

    let set_region_flags = |st: &mut GameState, reg: Region, fac: Alignment, count: usize| {
        for &idx in data
            .map_space_indices
            .iter()
            .filter(|&&i| {
                data.spaces[i].region == reg
                    && matches!(
                        data.spaces[i].category,
                        crate::data::SpaceCategory::Political | crate::data::SpaceCategory::Market
                    )
            })
            .take(count)
        {
            st.spaces[idx].alignment = fac;
        }
    };
    set_region_flags(&mut sc, Region::NorthAmerica, Alignment::Britain, 1); // +1 < +2 -> NO score
    set_region_flags(&mut sc, Region::Europe, Alignment::Britain, 2);       // +2 >= +2 -> +2 VP
    set_region_flags(&mut sc, Region::Caribbean, Alignment::Britain, 1);    // +1 >= +1 -> +1 VP, +1 TP
    set_region_flags(&mut sc, Region::India, Alignment::France, 1);         // +1 >= +1 -> 0 VP, +1 TP

    sc.phase = Phase::Scoring;
    apply_action(&mut sc, &data, &Action::ResolveScoring).unwrap();
    assert_eq!(sc.vp, 12, "Expected 15 - 0 (NA Award3 missed) - 2 (EU Award2 BR) - 1 (Carib Award1Trp BR) = 12 VP");
    assert_eq!(sc.tracks(Faction::Britain).treaty_points, 1, "Britain should earn +1 TP from Award1Trp");
    assert_eq!(sc.tracks(Faction::France).treaty_points, 1, "France should earn +1 TP from Award0Trp");

    // Top tiles must now be removed; Bottom tiles still present and hidden until Turn 2 setup
    for bx in &sc.region_awards {
        assert!(bx.top.is_none(), "Top Award tile must be removed after Turn 1 Scoring");
        let bot = bx.bottom.expect("Bottom Award tile must remain for Turn 2");
        assert!(!bot.is_revealed);
    }

    // Advance past WSS War into Turn 2 -> Bottom tiles reveal, Top stays empty, AI sees all 4 exact tiles
    apply_action(&mut sc, &data, &Action::ResolveWar).unwrap();
    assert_eq!(sc.turn, 2);
    apply_action(&mut sc, &data, &Action::SetupTurn).unwrap();
    for bx in &sc.region_awards {
        assert!(bx.top.is_none(), "Top Award slot must remain empty on Turn 2");
        let bot = bx.bottom.expect("Bottom Award tile must be present on Turn 2");
        assert!(bot.is_revealed, "Bottom Award tile must flip face-up on Turn 2");
    }
    let tracker_t2 = CardTracker::from_state(&sc, Faction::Britain, &data);
    assert!(tracker_t2.hidden_bottom_award_regions.is_empty(), "No hidden Awards remain on Turn 2");

    // 4. Heuristic prioritization: chasing +2 margin on face-up Award3 yields higher marginal value than Award1
    let mut h_base = GameState::new(&data, 9092);
    apply_action(&mut h_base, &data, &Action::SetupTurn).unwrap();
    for sp in &mut h_base.spaces {
        sp.alignment = Alignment::Neutral;
    }
    h_base.global_demand.clear();
    h_base.region_awards[0] = RegionAwardBox {
        top: Some(RegionAwardSlot { tile: AwardTileKind::Award3, is_revealed: true }),
        bottom: None,
    };
    let mut h_a3_1 = h_base.clone();
    set_region_flags(&mut h_a3_1, Region::NorthAmerica, Alignment::Britain, 1);
    let mut h_a3_2 = h_base.clone();
    set_region_flags(&mut h_a3_2, Region::NorthAmerica, Alignment::Britain, 2);
    let jump_award3 = raw_strategic_score(&h_a3_2, Faction::Britain, &data)
        - raw_strategic_score(&h_a3_1, Faction::Britain, &data);

    let mut h_a1_1 = h_a3_1.clone();
    let mut h_a1_2 = h_a3_2.clone();
    h_a1_1.region_awards[0].top = Some(RegionAwardSlot { tile: AwardTileKind::Award1, is_revealed: true });
    h_a1_2.region_awards[0].top = Some(RegionAwardSlot { tile: AwardTileKind::Award1, is_revealed: true });
    let jump_award1 = raw_strategic_score(&h_a1_2, Faction::Britain, &data)
        - raw_strategic_score(&h_a1_1, Faction::Britain, &data);

    assert!(
        jump_award3 > jump_award1 * 2.0,
        "Heuristic must strongly prioritize achieving +2 margin for Award3 ({:.2} vs {:.2})",
        jump_award3,
        jump_award1
    );
}

#[test]
fn test_war_theater_setup_living_playbook_and_zero_leakage() {
    use crate::ai::tracker::CardTracker;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 2026);

    // 1. Turn 1 initial setup: WSS with exact 4 conflict names + France Bonus tile in Position 1
    let wss = state.upcoming_war.as_ref().expect("WSS upcoming_war must be initialized at Turn 1");
    assert_eq!(wss.war_code, WarCode::Wss);
    assert_eq!(wss.abbreviation, "WSS");
    assert_eq!(wss.full_name, "War of the Spanish Succession");
    assert_eq!(
        wss.theaters.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        vec!["Central Europe", "Spain", "Queen Anne's War", "Jacobite Rebellion"]
    );
    assert!(wss.theaters.iter().all(|t| t.is_used));
    // Living Playbook: Britain has 1 Basic tile in each of 4 theaters; France has 2 in Pos 1 (1 Basic + 1 Bonus) and 1 in Pos 2..4
    assert_eq!(wss.theaters[0].britain_tile_count, 1);
    assert_eq!(wss.theaters[0].france_tile_count, 2);
    assert!(data.war_tiles[wss.theaters[0].france_tiles[0]].is_basic);
    assert!(!data.war_tiles[wss.theaters[0].france_tiles[1]].is_basic);
    assert_eq!(data.war_tiles[wss.theaters[0].france_tiles[1]].war_code, Some(WarCode::Wss));
    for i in 1..4 {
        assert_eq!(wss.theaters[i].britain_tile_count, 1);
        assert_eq!(wss.theaters[i].france_tile_count, 1);
    }

    // 2. Max 3 tiles per player per theater enforced on Bonus War Tile assignment
    assert!(state.assign_bonus_war_tile(Faction::Britain, Some(0)));
    assert!(state.assign_bonus_war_tile(Faction::Britain, Some(0)));
    assert_eq!(state.upcoming_war.as_ref().unwrap().theaters[0].britain_tile_count, 3);
    // Slot 0 is now full (3 tiles), so requesting slot 0 spills to slot 1
    assert!(state.assign_bonus_war_tile(Faction::Britain, Some(0)));
    assert_eq!(state.upcoming_war.as_ref().unwrap().theaters[0].britain_tile_count, 3);
    assert_eq!(state.upcoming_war.as_ref().unwrap().theaters[1].britain_tile_count, 2);

    // 3. Zero-leakage proof: France AI must NEVER see Britain's hidden War Tile identities!
    let tracker_orig = CardTracker::from_state(&state, Faction::France, &data);
    assert_eq!(tracker_orig.opponent_war_tile_counts, [3, 2, 1, 1]);

    // Mutate Britain's hidden tiles in Position 0 (swap with different Basic/Bonus British tiles)
    let mut swapped = state.clone();
    let other_br_basic = swapped.upcoming_war.as_ref().unwrap().remaining_basic_pool[0][0];
    let other_br_bonus = swapped.upcoming_war.as_ref().unwrap().remaining_bonus_pool[0][0];
    {
        let uw = swapped.upcoming_war.as_mut().unwrap();
        uw.theaters[0].britain_tiles[0] = other_br_basic;
        uw.theaters[0].britain_tiles[1] = other_br_bonus;
    }
    let tracker_swapped = CardTracker::from_state(&swapped, Faction::France, &data);
    assert_eq!(
        tracker_orig, tracker_swapped,
        "CardTracker leaked human player's hidden War Tile identities!"
    );

    let mut r1 = FastRng::new(7777);
    let mut r2 = FastRng::new(7777);
    let det1 = tracker_orig.determinize(&state, &mut r1);
    let det2 = tracker_swapped.determinize(&swapped, &mut r2);
    assert_eq!(
        det1.upcoming_war.as_ref().unwrap().theaters[0].britain_tiles,
        det2.upcoming_war.as_ref().unwrap().theaters[0].britain_tiles
    );

    // Determinized opponent War Tiles must vary across seeds while preserving exact public counts
    let mut seen_t0 = HashSet::new();
    for s in 0u64..25 {
        let mut r = FastRng::new(9000 + s);
        let det = tracker_orig.determinize(&state, &mut r);
        let uw = det.upcoming_war.as_ref().unwrap();
        assert_eq!(uw.theaters[0].britain_tiles.len(), 3);
        assert_eq!(uw.theaters[1].britain_tiles.len(), 2);
        assert_eq!(uw.theaters[2].britain_tiles.len(), 1);
        assert_eq!(uw.theaters[3].britain_tiles.len(), 1);
        seen_t0.insert(uw.theaters[0].britain_tiles.clone());
    }
    assert!(seen_t0.len() > 3, "Determinized opponent War Tiles should vary across seeds");

    // 4. Verify WAS, SYW, and AWI (Position 4 = Not Used) theater setups
    state.setup_upcoming_war(WarCode::Was, &data);
    let was = state.upcoming_war.as_ref().unwrap();
    assert_eq!(was.abbreviation, "WAS");
    assert_eq!(
        was.theaters.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        vec!["Central Europe", "King George's War", "First Carnatic War", "Jacobite Rebellion"]
    );
    assert!(was.theaters.iter().all(|t| t.is_used && t.britain_tile_count == 1 && t.france_tile_count == 1));

    state.setup_upcoming_war(WarCode::SevenYears, &data);
    let syw = state.upcoming_war.as_ref().unwrap();
    assert_eq!(syw.abbreviation, "SYW");
    assert_eq!(
        syw.theaters.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        vec!["Atlantic Dominance", "Third Carnatic War", "French & Indian War", "Prussia's Wars"]
    );
    assert!(syw.theaters.iter().all(|t| t.is_used && t.britain_tile_count == 1 && t.france_tile_count == 1));

    state.setup_upcoming_war(WarCode::Awi, &data);
    let awi = state.upcoming_war.as_ref().unwrap();
    assert_eq!(awi.abbreviation, "AWI");
    assert_eq!(
        awi.theaters.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        vec!["American Revolution", "Mysore War", "Antilles War", "Not Used"]
    );
    for i in 0..3 {
        assert!(awi.theaters[i].is_used && awi.theaters[i].britain_tile_count == 1 && awi.theaters[i].france_tile_count == 1);
    }
    assert!(!awi.theaters[3].is_used);
    assert_eq!(awi.theaters[3].britain_tile_count, 0);
    assert_eq!(awi.theaters[3].france_tile_count, 0);
}

#[test]
fn test_public_action_log_zero_leakage() {
    use crate::rules::collect_public_action_logs;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 2026);
    let mut public_log: Vec<String> = Vec::new();

    let step = |st: &mut GameState, log: &mut Vec<String>, act: &Action| {
        let before = st.clone();
        apply_action(st, &data, act).unwrap();
        let mut logs = collect_public_action_logs(&before, st, act, &data);
        log.append(&mut logs);
    };

    // 1. Turn 1 Setup (Event card draws)
    step(&mut state, &mut public_log, &Action::SetupTurn);
    assert!(public_log.iter().any(|l| l == "Britain draws 3 Event cards"));
    assert!(public_log.iter().any(|l| l == "France draws 3 Event cards"));

    // 2. Ministry Selection for both factions (France picks M-1 & M-2; Britain picks M-6 & M-7)
    let fr_m0 = data.ministry_cards.iter().find(|c| c.id == "M-1").unwrap().idx;
    let fr_m1 = data.ministry_cards.iter().find(|c| c.id == "M-2").unwrap().idx;
    let br_m0 = data.ministry_cards.iter().find(|c| c.id == "M-6").unwrap().idx;
    let br_m1 = data.ministry_cards.iter().find(|c| c.id == "M-7").unwrap().idx;

    step(&mut state, &mut public_log, &Action::SelectMinistry { ministry_idx: fr_m0 });
    step(&mut state, &mut public_log, &Action::SelectMinistry { ministry_idx: fr_m1 });
    step(&mut state, &mut public_log, &Action::SelectMinistry { ministry_idx: br_m0 });
    step(&mut state, &mut public_log, &Action::SelectMinistry { ministry_idx: br_m1 });

    assert!(public_log.iter().any(|l| l == "France selects 2 hidden Ministry cards"));
    assert!(public_log.iter().any(|l| l == "Britain selects 2 hidden Ministry cards"));

    // 3. France places a hidden Bonus War Tile during AR 1
    let tile_act = get_legal_actions(&state, &data)[0].clone();
    step(&mut state, &mut public_log, &tile_act);
    if state.phase == Phase::ActionRoundPlayEvent {
        step(&mut state, &mut public_log, &Action::SkipEvent);
    }
    state.mil_ap = state.mil_ap.max(2);
    step(&mut state, &mut public_log, &Action::BuyBonusWarTile);
    assert!(state.pending_bonus_war_tile.is_some());
    let pick_act = get_legal_actions(&state, &data)
        .into_iter()
        .find(|a| matches!(a, Action::PickBonusWarTile { .. }))
        .expect("Expected legal PickBonusWarTile after buying Bonus War Tile");
    step(&mut state, &mut public_log, &pick_act);
    let place_act = get_legal_actions(&state, &data)
        .into_iter()
        .find(|a| matches!(a, Action::PlaceBonusWarTile { .. }))
        .expect("Expected legal PlaceBonusWarTile after picking Bonus War Tile");
    step(&mut state, &mut public_log, &place_act);

    assert!(
        public_log
            .iter()
            .any(|l| l.starts_with("France assigns 1 Bonus War Tile to Theater ")),
        "Expected sanitized War Tile placement entry in public_log: {:?}",
        public_log
    );

    // 4. ZERO-LEAKAGE CHECK before reveal:
    //    - NO unrevealed Ministry title appears anywhere in public_log
    //    - NO Event card title currently held in either hand appears anywhere in public_log
    //    - NO War Tile name allocated in upcoming_war appears anywhere in public_log
    let joined_before = public_log.join("\n");
    for m_idx in [fr_m0, fr_m1, br_m0, br_m1] {
        let title = &data.ministry_cards[m_idx].title;
        assert!(
            !joined_before.contains(title),
            "Public log leaked unrevealed Ministry '{}':\n{}",
            title,
            joined_before
        );
    }
    for faction in [Faction::Britain, Faction::France] {
        for c_idx in state.hand_cards(faction) {
            let title = &data.event_cards[c_idx].title;
            assert!(
                !joined_before.contains(title),
                "Public log leaked private Event card '{}' in {:?} hand:\n{}",
                title,
                faction,
                joined_before
            );
        }
    }
    if let Some(uw) = &state.upcoming_war {
        for th in &uw.theaters {
            for &wt_idx in th.britain_tiles.iter().chain(th.france_tiles.iter()) {
                let wt = &data.war_tiles[wt_idx];
                // Only check Bonus tile unique names (Basic names like "+1" could appear in generic AP text)
                if !wt.is_basic {
                    assert!(
                        !joined_before.contains(&wt.name),
                        "Public log leaked unrevealed Bonus War Tile '{}':\n{}",
                        wt.name,
                        joined_before
                    );
                }
            }
        }
    }

    // 5. Reveal check: triggering M-6 (Jonathan Swift) on Scotland MUST log the newly revealed Ministry!
    let scot = data.space_idx("Space_032").unwrap();
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSpendAp;
    state.dip_ap = 2;
    step(
        &mut state,
        &mut public_log,
        &Action::ShiftSpace {
            space_idx: scot,
            ap_type: crate::data::ApType::Diplomacy,
        },
    );
    let swift_title = &data.ministry_cards[br_m0].title;
    assert!(
        public_log
            .iter()
            .any(|l| l == &format!("Britain reveals Ministry [{}]", swift_title)),
        "Expected revealed Ministry announcement for '{}', got: {:?}",
        swift_title,
        public_log
    );

    // 6. War Resolution reveal check: ResolveWar MUST reveal War Tile names in public_log!
    let expected_bonus_name = {
        let uw = state.upcoming_war.as_ref().unwrap();
        let fr_bonus_idx = uw.theaters[0].france_tiles[1];
        data.war_tiles[fr_bonus_idx].name.clone()
    };
    state.pending_war = Some(WarCode::Wss);
    state.phase = Phase::WarResolution;
    step(&mut state, &mut public_log, &Action::ResolveWar);
    assert!(
        public_log.iter().any(|l| l.contains(&expected_bonus_name)),
        "Expected War Resolution to reveal WSS Bonus War Tile '{}', got: {:?}",
        expected_bonus_name,
        public_log
    );
}

#[test]
fn test_2nd_printing_war_bonus_strength_spoils_and_scoped_effects() {
    use crate::rules::compute_theater_bonus_strength;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 5050);

    // Clear all board spaces to test exact Bonus Strength sources cleanly
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }

    // 1. Undamaged Fort = +1, Damaged Fort = 0, Deployed Naval Squadron = +1, Conflict Marker = +1 to opponent
    let halifax = data.space_idx("Space_010").unwrap();      // NA Fort (WSS3)
    let louisbourg = data.space_idx("Space_011").unwrap();   // NA Fort (WSS3)
    let cabot = data.space_idx("Space_009").unwrap();        // NA Naval (WSS3, 7YW1)
    let biscay = data.space_idx("Space_044").unwrap();       // Europe Naval (WSS2, 7YW1)
    let bahamas = data.space_idx("Space_070").unwrap();      // Caribbean Naval (7YW1)
    let acadia = data.space_idx("Space_017").unwrap();       // NA Territory (CP target, NOT Bonus Strength!)

    state.spaces[halifax].alignment = Alignment::Britain;
    state.spaces[louisbourg].alignment = Alignment::Britain;
    state.spaces[louisbourg].fort_damaged = true;            // Damaged Fort MUST count 0!
    state.spaces[acadia].alignment = Alignment::Britain;     // Territory MUST count 0 Bonus Strength!
    state.spaces[cabot].squadron = Some(Faction::Britain);
    state.spaces[halifax].conflict_markers = 1;              // Conflict on British space -> +1 to France!

    let (br_wss3, fr_wss3) = compute_theater_bonus_strength(&state, WarCode::Wss, 2, "WSS3", &data);
    assert_eq!(br_wss3, 2, "WSS3 Britain should get +1 undamaged Fort +1 Squadron = 2 (damaged Fort & Territory = 0)");
    assert_eq!(fr_wss3, 1, "WSS3 France should get +1 from Conflict marker on British NA space");

    // 2. 7YW1 Atlantic Dominance counts Squadrons across Europe + North America + Caribbean
    state.spaces[biscay].squadron = Some(Faction::Britain);
    state.spaces[bahamas].squadron = Some(Faction::France);
    let (br_7yw1, fr_7yw1) = compute_theater_bonus_strength(&state, WarCode::SevenYears, 0, "7YW1", &data);
    assert_eq!(br_7yw1, 2, "7YW1 Britain has 1 NA + 1 Europe Squadron = 2");
    assert_eq!(fr_7yw1, 1, "7YW1 France has 1 Caribbean Squadron = 1");

    // 3. WSS2 Governance Ministry keyword adds +1 Bonus Strength
    let walpole_idx = data.ministry_cards.iter().find(|c| c.id == "M-5").unwrap().idx; // Governance
    state.tracks_mut(Faction::Britain).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: walpole_idx,
        is_revealed: false,
    });
    let (br_wss2, fr_wss2) = compute_theater_bonus_strength(&state, WarCode::Wss, 1, "WSS2", &data);
    assert_eq!(br_wss2, 2, "WSS2 Britain gets +1 Biscay Squadron +1 Governance Ministry = 2");
    assert_eq!(fr_wss2, 0);

    // 4. Exact WSS1 Spoils (Margin 3-4 -> Winner +2 VP +1 CP conquering Territory, Loser +2 TRP)
    //    & WSS4 France 3+ -> +2 VP, Loser +1 TRP, +1 Jacobite Victory marker
    let mut wss_st = GameState::new(&data, 5051);
    for sp in &mut wss_st.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    wss_st.vp = 15;
    wss_st.tracks_mut(Faction::Britain).treaty_points = 0;
    wss_st.tracks_mut(Faction::France).treaty_points = 0;

    // Pin deterministic neutral (+1) basic tiles in all 4 WSS theaters so board strength controls exact margins
    let br_plus1 = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::Britain && t.strength == 1).unwrap().idx;
    let fr_plus1 = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::France && t.strength == 1).unwrap().idx;
    if let Some(uw) = &mut wss_st.upcoming_war {
        for i in 0..4 {
            uw.theaters[i].britain_tiles = vec![br_plus1];
            uw.theaters[i].britain_tile_count = 1;
            uw.theaters[i].france_tiles = vec![fr_plus1];
            uw.theaters[i].france_tile_count = 1;
        }
    }
    // WSS1: give Britain 3 Alliances -> margin +3 -> BR +2 VP + 1 CP (conquers Gibraltar/Minorca/etc.), FR +2 TRP
    for sid in ["Space_031", "Space_039", "Space_046"] {
        wss_st.spaces[data.space_idx(sid).unwrap()].alignment = Alignment::Britain;
    }
    let gibraltar = data.space_idx("Space_056").unwrap();
    wss_st.spaces[gibraltar].alignment = Alignment::Spain; // Rule 7.2.1: 1 CP flags unflagged/Spanish Gibraltar!
    // WSS4: Dutch Republic (Space_039) gives BR +1 in WSS4 too; give FR Scotland (Space_032, +1) + extra +3 tile -> FR 5 vs BR 2 -> margin 3!
    wss_st.spaces[data.space_idx("Space_032").unwrap()].alignment = Alignment::France;
    let fr_plus3 = data.war_tiles.iter().find(|t| !t.is_basic && t.faction == Faction::France && t.war_code == Some(WarCode::Wss) && t.strength == 3).unwrap().idx;
    wss_st.upcoming_war.as_mut().unwrap().theaters[3].france_tiles = vec![fr_plus1, fr_plus3];
    wss_st.upcoming_war.as_mut().unwrap().theaters[3].france_tile_count = 2;

    wss_st.pending_war = Some(WarCode::Wss);
    wss_st.phase = Phase::WarResolution;
    apply_action(&mut wss_st, &data, &Action::ResolveWar).unwrap();

    // WSS1 (+2 BR VP, +2 FR TRP, Gibraltar conquered by BR) + WSS4 (-2 FR VP, +1 BR TRP, +1 Jacobite marker) -> Net VP = 15
    assert_eq!(wss_st.vp, 15, "WSS1 (+2 BR) + WSS4 (-2 FR) should net 15 VP");
    assert_eq!(wss_st.spaces[gibraltar].alignment, Alignment::Britain, "WSS1 +1 CP must flag Spanish Gibraltar");
    assert_eq!(wss_st.tracks(Faction::France).treaty_points, 2, "WSS1 Loser (France) must receive +2 TRP");
    assert_eq!(wss_st.tracks(Faction::Britain).treaty_points, 1, "WSS4 Loser (Britain) must receive +1 TRP");
    assert_eq!(wss_st.jacobite_victory_markers, 1, "WSS4 FR win by 3+ must award 1 Jacobite Victory marker");

    // 5. Theater-scoped War Tile bonus effect: India Fort/Squadron tile must NOT touch Europe Fort!
    let mut scope_st = GameState::new(&data, 5052);
    for sp in &mut scope_st.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
    }
    scope_st.turn = 3;
    scope_st.setup_upcoming_war(WarCode::Was, &data);
    let na_fort = data.space_idx("Space_008").unwrap(); // Champlain Valley (North America Fort)
    scope_st.spaces[na_fort].alignment = Alignment::France;
    let br_ff = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::Britain && t.bonus_effect == crate::data::WarTileBonusEffect::DamageFortOrReturnSquadron).unwrap().idx;
    if let Some(uw) = &mut scope_st.upcoming_war {
        for i in 0..4 {
            uw.theaters[i].britain_tiles = vec![br_plus1];
            uw.theaters[i].france_tiles = vec![fr_plus1];
        }
        // Put Fort/Fleet tile ONLY in WAS3 (First Carnatic War — India!)
        uw.theaters[2].britain_tiles = vec![br_ff];
    }
    scope_st.pending_war = Some(WarCode::Was);
    scope_st.phase = Phase::WarResolution;
    apply_action(&mut scope_st, &data, &Action::ResolveWar).unwrap();
    assert!(
        !scope_st.spaces[na_fort].fort_damaged,
        "India-theater Fort/Fleet War Tile must NOT damage a North America Fort!"
    );
}

#[test]
fn test_graph_connectivity_antichain_isolation_protection_conflict_and_conquest_chaining() {
    use crate::rules::{
        apply_conquest_points, can_conquer_space_via_cp, capture_ar_start_snapshot,
        compute_shift_cost_breakdown, deploy_squadron_cost, fort_action_cost,
        has_valid_market_connection, is_market_isolated, record_ap_audit_action, ApAuditRound,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 7070);
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }

    let hudson = data.space_idx("Space_001").unwrap();       // Territory, adj=[York Factory]
    let york = data.space_idx("Space_003").unwrap();         // Market (cost 2), adj=[Hudson Bay, Cataraqui, Niagara]
    let quebec = data.space_idx("Space_004").unwrap();       // Territory, dashed=[Champlain Valley, Halifax]
    let st_lawrence = data.space_idx("Space_005").unwrap();  // Market (cost 3), adj=[Quebec, Cabot Strait, Louisbourg]
    let cataraqui = data.space_idx("Space_007").unwrap();    // Market (cost 2), adj=[York, Quebec, Ile-aux-Noix, Niagara]
    let champlain = data.space_idx("Space_008").unwrap();    // Fort (cost 4), dashed=[Quebec, Northern Colonies]
    let cabot = data.space_idx("Space_009").unwrap();        // Naval, adj=[Gulf of St. Lawrence, Louisbourg]
    let louisbourg = data.space_idx("Space_011").unwrap();   // Fort (cost 3), adj=[Gulf of St. Lawrence, Cabot Strait, ...]
    let n_colonies = data.space_idx("Space_028").unwrap();   // Territory, dashed=[Champlain Valley, Halifax, Ohio Forks]

    // --- 1. Market 1-Hop Adjacency + Start-of-AR Anti-Chaining + Conflict Blocking ---
    state.spaces[hudson].alignment = Alignment::Britain;
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSpendAp;
    state.action_round = 1;
    state.econ_ap = 6;
    state.mil_ap = 6;
    state.tracks_mut(Faction::Britain).navy_box_squadrons = 2;
    capture_ar_start_snapshot(&mut state, &data);

    // York Factory IS 1-hop adjacent to British Hudson Bay; Cataraqui is NOT yet adjacent to any British anchor!
    assert!(has_valid_market_connection(&state, Faction::Britain, york, &data));
    assert!(!has_valid_market_connection(&state, Faction::Britain, cataraqui, &data));

    // Conflict marker on anchor Hudson Bay blocks York Factory connection!
    state.spaces[hudson].conflict_markers = 1;
    assert!(!has_valid_market_connection(&state, Faction::Britain, york, &data));
    assert!(apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace { space_idx: york, ap_type: crate::data::ApType::Economic }
    )
    .is_err());

    // Clear Conflict on Hudson Bay, then flag York Factory
    state.spaces[hudson].conflict_markers = 0;
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace { space_idx: york, ap_type: crate::data::ApType::Economic },
    )
    .unwrap();
    assert_eq!(state.spaces[york].alignment, Alignment::Britain);

    // ANTI-CHAINING: York Factory was NOT British at Start of AR -> CANNOT chain to Cataraqui this round!
    assert!(
        !has_valid_market_connection(&state, Faction::Britain, cataraqui, &data),
        "Newly flagged Market must NOT allow daisy-chaining to adjacent Market within the same AR!"
    );
    assert!(apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace { space_idx: cataraqui, ap_type: crate::data::ApType::Economic }
    )
    .is_err());

    // Newly deployed Naval Squadron DOES immediately unlock adjacent Market in the SAME Action Round!
    assert!(!has_valid_market_connection(&state, Faction::Britain, st_lawrence, &data));
    assert_eq!(deploy_squadron_cost(&state, Faction::Britain, cabot), 1);
    apply_action(
        &mut state,
        &data,
        &Action::DeploySquadron {
            space_idx: cabot,
            from_space_idx: None,
        },
    )
    .unwrap();
    assert!(
        has_valid_market_connection(&state, Faction::Britain, st_lawrence, &data),
        "Newly deployed Naval Squadron must immediately provide Market connectivity in the same AR!"
    );

    // Section 5.6.6: Displacing enemy Squadron from Navy Box costs 3 MP base + 1 MP Rule 5.3.4 Multi-Region surcharge
    // (Cabot Strait = North America -> Bay of Biscay = Europe in the same AR = 4 MP total)
    let biscay = data.space_idx("Space_044").unwrap();
    state.spaces[biscay].squadron = Some(Faction::France);
    assert_eq!(deploy_squadron_cost(&state, Faction::Britain, biscay), 3);
    state.mil_ap = 6;
    let mil_before = state.mil_ap;
    apply_action(
        &mut state,
        &data,
        &Action::DeploySquadron {
            space_idx: biscay,
            from_space_idx: None,
        },
    )
    .unwrap();
    assert_eq!(mil_before - state.mil_ap, 4);
    assert_eq!(state.spaces[biscay].squadron, Some(Faction::Britain));

    // --- 2. Start-of-AR Isolation BFS + Protection (+1 AP even when Isolated or Conflicted) ---
    let mut iso_st = GameState::new(&data, 7071);
    for sp in &mut iso_st.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    // France controls Cataraqui (base 2) + York Factory (base 2), connected to French Quebec via Cataraqui -> NOT isolated!
    iso_st.spaces[quebec].alignment = Alignment::France;
    iso_st.spaces[cataraqui].alignment = Alignment::France;
    iso_st.spaces[york].alignment = Alignment::France;
    iso_st.spaces[hudson].alignment = Alignment::Britain; // Britain's anchor to shift York Factory
    assert!(!is_market_isolated(&iso_st, york, &data));
    assert_eq!(shift_space_cost(&iso_st, Faction::Britain, york, &data), 2);

    // Place a Conflict Marker on Cataraqui -> severs York Factory's BFS supply chain to Quebec -> York Factory is ISOLATED (1 AP)!
    iso_st.spaces[cataraqui].conflict_markers = 1;
    assert!(is_market_isolated(&iso_st, york, &data));
    let bd_iso = compute_shift_cost_breakdown(&iso_st, Faction::Britain, york, &data);
    assert!(bd_iso.is_isolated_discount);
    assert_eq!(bd_iso.total_cost, 1);

    // Test Isolated + Protected (+1 AP -> 2 AP total) on Gulf of St. Lawrence (base 3)
    iso_st.spaces[st_lawrence].alignment = Alignment::France;
    iso_st.spaces[quebec].alignment = Alignment::Neutral; // no French Territory/Fort/Squadron supply
    iso_st.spaces[cabot].squadron = Some(Faction::Britain); // Britain anchor
    assert!(is_market_isolated(&iso_st, st_lawrence, &data));
    assert_eq!(shift_space_cost(&iso_st, Faction::Britain, st_lawrence, &data), 1);

    // Add undamaged French Fort at Louisbourg -> NOT isolated anymore (connected to Fort!) AND Protected (+1 -> 4 AP!)
    iso_st.spaces[louisbourg].alignment = Alignment::France;
    iso_st.spaces[louisbourg].fort_damaged = false;
    assert!(!is_market_isolated(&iso_st, st_lawrence, &data));
    assert_eq!(shift_space_cost(&iso_st, Faction::Britain, st_lawrence, &data), 4);

    // Now test Start-of-AR Isolation snapshot + Conflicted + Protected:
    // Mark Gulf of St. Lawrence conflicted while Louisbourg (undamaged French Fort) protects it -> Base 3 -> Conflicted (1) + Protected (+1) = 2 AP!
    iso_st.spaces[st_lawrence].conflict_markers = 1;
    let bd_conf_prot = compute_shift_cost_breakdown(&iso_st, Faction::Britain, st_lawrence, &data);
    assert!(bd_conf_prot.is_conflicted_discount && bd_conf_prot.is_protected);
    assert_eq!(bd_conf_prot.total_cost, 2);

    // --- 3. Fort 1-Hop Adjacency & Seizing Opponent's Damaged Fort (1 MP repair + build cost) ---
    iso_st.spaces[louisbourg].fort_damaged = true;
    iso_st.spaces[cabot].squadron = Some(Faction::Britain);
    capture_ar_start_snapshot(&mut iso_st, &data); // Britain holds Cabot Strait at Start of AR
    assert_eq!(
        fort_action_cost(&iso_st, Faction::Britain, louisbourg, &data),
        Some(1 + 3),
        "Seizing opponent's damaged Louisbourg (build 3) requires 1 MP repair + 3 MP build = 4 MP"
    );

    // --- 4. War Turn Conquest Line Connectivity & Multi-Hop Chaining ---
    let mut conq_st = GameState::new(&data, 7072);
    for sp in &mut conq_st.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    conq_st.spaces[n_colonies].alignment = Alignment::Britain;
    conq_st.spaces[champlain].alignment = Alignment::France;
    conq_st.spaces[quebec].alignment = Alignment::France;

    // Before CP: Champlain Valley IS reachable from Northern Colonies via dashed line; Quebec is NOT!
    assert!(can_conquer_space_via_cp(&conq_st, Faction::Britain, champlain, &data));
    assert!(!can_conquer_space_via_cp(&conq_st, Faction::Britain, quebec, &data));

    // Conflict marker on Northern Colonies blocks dashed Conquest Line out of it!
    conq_st.spaces[n_colonies].conflict_markers = 1;
    assert!(!can_conquer_space_via_cp(&conq_st, Faction::Britain, champlain, &data));
    conq_st.spaces[n_colonies].conflict_markers = 0;

    // Spending 4 CP in 7YW3 flips French Champlain Valley (2 CP) AND chains into French Quebec (2 CP) per Rule 7.2.1!
    apply_conquest_points(&mut conq_st, Faction::Britain, 4, "7YW3", &data);
    assert_eq!(conq_st.spaces[champlain].alignment, Alignment::Britain);
    assert_eq!(
        conq_st.spaces[quebec].alignment,
        Alignment::Britain,
        "2nd conquest (2 CP) must chain across newly conquered Champlain Valley into Quebec & Montreal!"
    );

    // --- 5. Authoritative AP Audit Ledger Verification ---
    let mut ledger: Vec<ApAuditRound> = Vec::new();
    let mut aud_st = GameState::new(&data, 7073);
    apply_action(&mut aud_st, &data, &Action::SetupTurn).unwrap();
    // Pick 2 Ministries for each player
    for _ in 0..4 {
        let act = get_legal_actions(&aud_st, &data)[0].clone();
        apply_action(&mut aud_st, &data, &act).unwrap();
    }
    let draft_act = get_legal_actions(&aud_st, &data)[0].clone();
    let before_draft = aud_st.clone();
    apply_action(&mut aud_st, &data, &draft_act).unwrap();
    record_ap_audit_action(&mut ledger, &before_draft, &aud_st, &draft_act, &data);
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0].start_dip, aud_st.dip_ap);
    assert_eq!(ledger[0].start_mil, aud_st.mil_ap);
    assert_eq!(ledger[0].start_econ, aud_st.econ_ap);

    // --- 6. Real Vassal ConflictSource Tracking (Algonquin Raids -> Markers_Conflict_Algonquin.png) ---
    let mut cf_st = GameState::new(&data, 7074);
    let algonquin_adv = *data.advantage_by_name.get("Algonquin Raids").unwrap();
    cf_st.active_player = Faction::France;
    cf_st.phase = Phase::ActionRoundSpendAp;
    cf_st.econ_ap = 2;
    assert_eq!(cf_st.advantages[algonquin_adv].owner, Some(Faction::France));
    apply_action(
        &mut cf_st,
        &data,
        &Action::ActivateAdvantage { advantage_idx: algonquin_adv },
    )
    .unwrap();
    let conflicted_fur = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&idx| cf_st.spaces[idx].conflict_markers > 0)
        .expect("Algonquin Raids must place a Conflict Marker on an eligible Fur Market!");
    assert_eq!(data.spaces[conflicted_fur].commodity, Some(crate::data::Commodity::Furs));
    assert_eq!(
        cf_st.spaces[conflicted_fur].conflict_source,
        Some(crate::state::ConflictSource::Algonquin)
    );
    let json = serde_json::to_string(&cf_st.spaces[conflicted_fur]).unwrap();
    assert!(
        json.contains("Markers_Conflict_Algonquin.png"),
        "Serialized SpaceState must contain exact Vassal filename, got: {}",
        json
    );
    // Algonquin Raids places a STANDARD Conflict marker (NOT +1 MP): 2 MP unprotected / 1 MP protected!
    assert!(
        !cf_st.spaces[conflicted_fur].conflict_source.unwrap().is_plus_one_markup(),
        "Algonquin Raids must place a Standard Conflict marker (not +1 MP)"
    );
    let alg_cost = crate::rules::remove_conflict_cost(&cf_st, Faction::France, conflicted_fur, &data);
    assert!(alg_cost == 1 || alg_cost == 2, "Standard Conflict marker removal cost must be 1 or 2 MP, got {}", alg_cost);
    cf_st.mil_ap = alg_cost;
    apply_action(
        &mut cf_st,
        &data,
        &Action::RemoveConflict {
            space_idx: conflicted_fur,
            ap_type: Some(crate::data::ApType::Military),
        },
    )
    .unwrap();
    assert_eq!(cf_st.mil_ap, 0);
    assert_eq!(cf_st.spaces[conflicted_fur].conflict_markers, 0);
    assert_eq!(cf_st.spaces[conflicted_fur].conflict_source, None);
}

#[test]
fn test_rule_5_6_1_bonus_war_tile_cost_and_event_cards_audit() {
    use crate::effects::{execute_card_effect_with_target, get_event_card_valid_targets};
    use crate::rules::squadron_construct_cost;

    let data = load_repo_data();

    // --- 1. Rule 5.6.1: Buying a Bonus War Tile costs 2 MP (1 MP is insufficient; free with Mil Upgrade icon) ---
    let mut state = GameState::new(&data, 8080);
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSpendAp;
    state.can_mil_upgrade = false;
    state.mil_ap = 1;
    assert!(
        !get_legal_actions(&state, &data).contains(&Action::BuyBonusWarTile),
        "Rule 5.6.1: 1 MP must NOT be enough to buy a Bonus War Tile!"
    );
    assert!(
        apply_action(&mut state, &data, &Action::BuyBonusWarTile).is_err(),
        "Rule 5.6.1: apply_action(BuyBonusWarTile) with 1 MP must fail!"
    );

    state.mil_ap = 2;
    assert!(get_legal_actions(&state, &data).contains(&Action::BuyBonusWarTile));
    let before_tiles = state.tracks(Faction::Britain).bonus_war_tiles_assigned;
    apply_action(&mut state, &data, &Action::BuyBonusWarTile).unwrap();
    assert_eq!(state.mil_ap, 0, "Buying Bonus War Tile must deduct exactly 2 MP");
    assert!(state.pending_bonus_war_tile.is_some());
    apply_action(&mut state, &data, &Action::PickBonusWarTile { pool_slot_idx: 0 }).unwrap();
    apply_action(
        &mut state,
        &data,
        &Action::PlaceBonusWarTile {
            theater_idx: 0,
            bump_tile_idx: None,
            relocate_theater_idx: None,
        },
    )
    .unwrap();
    assert_eq!(
        state.tracks(Faction::Britain).bonus_war_tiles_assigned,
        before_tiles + 1
    );

    // Free Military Upgrade icon allows 0 MP purchase
    state.mil_ap = 0;
    state.can_mil_upgrade = true;
    assert!(get_legal_actions(&state, &data).contains(&Action::BuyBonusWarTile));
    apply_action(&mut state, &data, &Action::BuyBonusWarTile).unwrap();
    assert!(!state.can_mil_upgrade);
    apply_action(&mut state, &data, &Action::PickBonusWarTile { pool_slot_idx: 0 }).unwrap();
    apply_action(
        &mut state,
        &data,
        &Action::PlaceBonusWarTile {
            theater_idx: 1,
            bump_tile_idx: None,
            relocate_theater_idx: None,
        },
    )
    .unwrap();

    // --- 2. EV_06 Native American Alliances (Britain: Shift NA Local Alliance; France: +2 EP + Bonus Unflag NA Local Alliance) ---
    let mut ev6 = GameState::new(&data, 8081);
    let algonquin = data.space_idx("Space_002").unwrap(); // France at start
    let iroquois = data.space_idx("Space_030").unwrap();  // Neutral at start
    let sons_of_lib = data.space_idx("Space_024").unwrap(); // Revolution-only Local Alliance
    ev6.spaces[iroquois].alignment = Alignment::Neutral;
    ev6.spaces[algonquin].alignment = Alignment::France;

    // Valid targets for Britain EV_06 in Succession Era must be strictly unlocked NA Local Alliances (Algonquin & Iroquois, NOT locked Sons of Liberty)
    let br_targets = get_event_card_valid_targets(&ev6, Faction::Britain, 6, &data);
    assert!(br_targets.contains(&iroquois) && br_targets.contains(&algonquin) && !br_targets.contains(&sons_of_lib));
    assert!(br_targets.iter().all(|&i| data.spaces[i].sub_category == crate::data::SpaceSubCategory::LocalAlliance));

    // Britain explicitly targets Iroquois -> shifts Neutral -> Britain!
    execute_card_effect_with_target(&mut ev6, Faction::Britain, &event_card_effect(6), Some(iroquois), &data);
    assert_eq!(ev6.spaces[iroquois].alignment, Alignment::Britain, "EV_06 Britain must shift targeted Neutral Iroquois -> Britain");

    // Britain targets French Algonquin -> true 1-step shift (France -> Neutral, NOT jumping straight to Britain!)
    execute_card_effect_with_target(&mut ev6, Faction::Britain, &event_card_effect(6), Some(algonquin), &data);
    assert_eq!(ev6.spaces[algonquin].alignment, Alignment::Neutral, "EV_06 Shift on enemy Local Alliance must shift 1 step (France -> Neutral)");

    // France playing EV_06 receives +2 Economic AP (and with Mercantilism unflags British Iroquois)
    ev6.econ_ap = 0;
    let fr_merc = data.ministry_cards.iter().find(|m| m.faction == Faction::France && m.keywords.iter().any(|k| k == "Mercantilism")).unwrap().idx;
    ev6.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot { ministry_idx: fr_merc, is_revealed: false });
    execute_card_effect_with_target(&mut ev6, Faction::France, &event_card_effect(6), Some(iroquois), &data);
    assert_eq!(ev6.econ_ap, 2, "EV_06 France must gain +2 Economic AP");
    assert_eq!(ev6.spaces[iroquois].alignment, Alignment::Neutral, "EV_06 France Mercantilism bonus must unflag British Iroquois");

    // --- 3. EV_04 South Sea Speculation Bonus: -2 MP Squadron construction (down to 0 MP with M-10) ---
    let mut ev4 = GameState::new(&data, 8082);
    let m10 = data.ministry_cards.iter().find(|m| m.id == "M-10").unwrap().idx; // 2 MP Squadron
    let br_fin = data.ministry_cards.iter().find(|m| m.faction == Faction::Britain && m.keywords.iter().any(|k| k == "Finance")).unwrap().idx;
    ev4.tracks_mut(Faction::Britain).active_ministries = [
        Some(ActiveMinistrySlot { ministry_idx: m10, is_revealed: true }),
        Some(ActiveMinistrySlot { ministry_idx: br_fin, is_revealed: false }),
    ];
    assert_eq!(squadron_construct_cost(&ev4, Faction::Britain, &data), 2);
    execute_card_effect(&mut ev4, Faction::Britain, &event_card_effect(4), &data);
    assert_eq!(squadron_construct_cost(&ev4, Faction::Britain, &data), 0, "EV_04 Finance bonus must allow 0 MP Squadron construction!");

    // --- 4. EV_07 Austro-Spanish Rivalry (Britain): Conflict specifically in Spain ---
    let mut ev7 = GameState::new(&data, 8083);
    execute_card_effect(&mut ev7, Faction::Britain, &event_card_effect(7), &data);
    let spain_conf = data.map_space_indices.iter().copied().find(|&i| ev7.spaces[i].conflict_markers > 0).unwrap();
    assert!(data.spaces[spain_conf].name.starts_with("Spain"), "EV_07 Britain must place Conflict in Spain, got {}", data.spaces[spain_conf].name);

    // --- 5. EV_09 Great Northern War (France): If Russia already FR-flagged, score +2 VP instead ---
    let mut ev9 = GameState::new(&data, 8084);
    let russia = data.spaces.iter().find(|s| s.name.starts_with("Russia")).unwrap().idx;
    ev9.spaces[russia].alignment = Alignment::France;
    ev9.vp = 15;
    execute_card_effect(&mut ev9, Faction::France, &event_card_effect(9), &data);
    assert_eq!(ev9.vp, 17, "EV_09 France must score 2 VP (15 -> 17 toward France's 30) when Russia is already FR-flagged");

    // --- 6. EV_32 Haitian Revolution: Clearing HaitianRev (+1 Markup) Conflict requires Military AP per Rule 5.6.2 (3 MP unprotected / 2 MP protected) ---
    let mut ev32 = GameState::new(&data, 8085);
    ev32.active_player = Faction::Britain;
    ev32.phase = Phase::ActionRoundSpendAp;
    execute_card_effect(&mut ev32, Faction::France, &event_card_effect(32), &data);
    let sugar_cf = data.map_space_indices.iter().copied().find(|&i| ev32.spaces[i].conflict_source == Some(crate::state::ConflictSource::HaitianRev)).unwrap();
    let expected_mp = crate::rules::remove_conflict_cost(&ev32, Faction::Britain, sugar_cf, &data);
    assert!(expected_mp == 2 || expected_mp == 3, "HaitianRev +1 markup cost must be 3 MP (or 2 MP if protected), got {}", expected_mp);
    ev32.mil_ap = expected_mp - 1;
    assert!(apply_action(&mut ev32, &data, &Action::RemoveConflict { space_idx: sugar_cf, ap_type: Some(crate::data::ApType::Military) }).is_err());
    ev32.mil_ap = expected_mp;
    apply_action(&mut ev32, &data, &Action::RemoveConflict { space_idx: sugar_cf, ap_type: Some(crate::data::ApType::Military) }).unwrap();
    assert_eq!(ev32.mil_ap, 0);
    assert_eq!(ev32.spaces[sugar_cf].conflict_markers, 0);

    // --- 7. EV_37 Debt Crisis: +3 EP ONLY when having more Available Debt than opponent ---
    let mut ev37 = GameState::new(&data, 8086);
    ev37.econ_ap = 0;
    // Equal available debt (6 vs 6) -> must NOT grant 3 EP!
    execute_card_effect(&mut ev37, Faction::Britain, &event_card_effect(37), &data);
    assert_eq!(ev37.econ_ap, 0, "EV_37 must NOT grant 3 EP when Available Debt is tied!");
    // Opponent takes 1 Debt -> Britain now has more Available Debt (6 vs 5) -> grants 3 EP!
    ev37.tracks_mut(Faction::France).debt = 1;
    execute_card_effect(&mut ev37, Faction::Britain, &event_card_effect(37), &data);
    assert_eq!(ev37.econ_ap, 3, "EV_37 must grant 3 EP when having strictly more Available Debt!");

    // --- 8. EV_40 Falklands Crisis (Britain): flat +1 VP (not per flag) ---
    let mut ev40 = GameState::new(&data, 8087);
    ev40.vp = 15;
    for &i in &data.map_space_indices {
        if data.spaces[i].name.starts_with("Spain") {
            ev40.spaces[i].alignment = Alignment::Britain;
        }
    }
    execute_card_effect(&mut ev40, Faction::Britain, &event_card_effect(40), &data);
    assert_eq!(ev40.vp, 14, "EV_40 Britain must score flat +1 VP (15 -> 14 toward Britain's 0), not +1 per Spain space");
}

#[test]
fn test_rule_8_1_advantage_all_required_spaces_and_conflict_revocation() {
    let data = load_repo_data();
    assert_eq!(data.advantages.len(), 22, "All 22 Advantage Tiles must be loaded");
    for adv in &data.advantages {
        assert!(
            !adv.linked_spaces.is_empty(),
            "Advantage '{}' must have >= 1 required_spaces",
            adv.name
        );
    }

    let baltic_idx = *data.advantage_by_name.get("Baltic Trade").unwrap();
    let denmark = data.space_idx("Space_031").unwrap(); // Denmark • Norway
    let prussia = data.space_idx("Space_037").unwrap(); // Prussia (Alliance)
    assert_eq!(data.advantages[baltic_idx].linked_spaces.len(), 2);
    assert!(data.advantages[baltic_idx].linked_spaces.contains(&denmark));
    assert!(data.advantages[baltic_idx].linked_spaces.contains(&prussia));

    let mut state = GameState::new(&data, 9090);
    state.spaces[denmark].alignment = Alignment::Neutral;
    state.spaces[prussia].alignment = Alignment::Neutral;
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSpendAp;
    state.dip_ap = 6;

    // 1. Flagging ONLY Prussia (Space_037) while Denmark • Norway (Space_031) is unflagged must NOT grant Baltic Trade!
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: prussia,
            ap_type: crate::data::ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.spaces[prussia].alignment, Alignment::Britain);
    assert_eq!(
        state.advantages[baltic_idx].owner, None,
        "Rule 8.1: Controlling only Prussia must NOT grant Baltic Trade while Denmark•Norway is unflagged!"
    );
    assert!(!state.advantages[baltic_idx].is_face_up);

    // 2. Flagging Denmark • Norway (Space_031) as well -> Britain now controls BOTH required spaces -> earns Baltic Trade!
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: denmark,
            ap_type: crate::data::ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.spaces[denmark].alignment, Alignment::Britain);
    assert_eq!(
        state.advantages[baltic_idx].owner,
        Some(Faction::Britain),
        "Rule 8.1: Controlling BOTH Prussia and Denmark•Norway must grant Baltic Trade!"
    );
    assert!(state.advantages[baltic_idx].is_face_up);
    assert!(state.advantages[baltic_idx].acquired_this_turn);

    // 3. Rule 8.1: Placing a Conflict Marker on EITHER required space (Prussia) SUSPENDS Baltic Trade
    //    WITHOUT removing it from Britain's player mat!
    state.advantages[baltic_idx].acquired_this_turn = false;
    state.tracks_mut(Faction::Britain).debt = 2;
    state.spaces[prussia].conflict_markers = 1;
    state.spaces[prussia].conflict_source = Some(crate::state::ConflictSource::Generic);
    state.recompute_advantage_owners(&data);
    assert_eq!(
        state.advantages[baltic_idx].owner,
        Some(Faction::Britain),
        "Rule 8.1: Conflict Marker on Prussia must keep Baltic Trade with Britain (suspended, NOT returned to map)!"
    );
    assert!(state.advantages[baltic_idx].is_face_up);
    assert!(state.is_advantage_suspended(baltic_idx, &data));
    assert!(
        !get_legal_actions(&state, &data).contains(&Action::ActivateAdvantage { advantage_idx: baltic_idx }),
        "Rule 8.1: Suspended Baltic Trade must NOT be activatable while Prussia is Conflicted!"
    );

    // 4. Clearing the Conflict Marker via Military AP (Rule 5.6.2: 2 MP unprotected) re-enables Baltic Trade!
    state.mil_ap = 2;
    apply_action(
        &mut state,
        &data,
        &Action::RemoveConflict {
            space_idx: prussia,
            ap_type: Some(crate::data::ApType::Military),
        },
    )
    .unwrap();
    assert_eq!(state.advantages[baltic_idx].owner, Some(Faction::Britain));
    assert!(!state.is_advantage_suspended(baltic_idx, &data));
    assert!(
        get_legal_actions(&state, &data).contains(&Action::ActivateAdvantage { advantage_idx: baltic_idx }),
        "Rule 8.1: Clearing Conflict Marker on Prussia must immediately re-enable Baltic Trade!"
    );

    // 5. Unflagging either linked space (Denmark•Norway) DOES revoke Baltic Trade back to the map!
    state.spaces[denmark].alignment = Alignment::Neutral;
    state.recompute_advantage_owners(&data);
    assert_eq!(
        state.advantages[baltic_idx].owner, None,
        "Rule 8.1: Losing the flag on Denmark•Norway must revoke Baltic Trade back to neutral!"
    );
    assert!(!state.advantages[baltic_idx].is_face_up);
}

#[test]
fn test_c_abi_save_and_load_roundtrip_exact_state_and_snapshot() {
    use crate::{
        apply_action_json, export_save_json, free_game, free_string, get_ui_state_json,
        import_save_json, init_game,
    };
    use std::ffi::{CStr, CString};
    use std::path::Path;

    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();

    unsafe {
        let h1 = init_game(c_dir.as_ptr(), 424242);
        assert!(!h1.is_null(), "init_game h1 failed");

        // Advance mid-turn: SetupTurn -> 4 Ministry selections -> Draft tile -> SkipEvent -> Spend AP (ShiftSpace / ActivateAdvantage)
        let apply_c = |h: *mut crate::EngineHandle, act: &Action| {
            let s = CString::new(serde_json::to_string(act).unwrap()).unwrap();
            let ptr = apply_action_json(h, s.as_ptr());
            assert!(!ptr.is_null(), "apply_action_json failed for {:?}", act);
            free_string(ptr);
        };

        apply_c(h1, &Action::SetupTurn);
        for _ in 0..4 {
            let acts = get_legal_actions(&(*h1).state, &(*h1).data);
            apply_c(h1, &acts[0]);
        }
        // Draft a tile & enter ActionRoundSpendAp
        let draft = get_legal_actions(&(*h1).state, &(*h1).data)[0].clone();
        apply_c(h1, &draft);
        if (*h1).state.phase == Phase::ActionRoundPlayEvent {
            apply_c(h1, &Action::SkipEvent);
        }
        // Perform 1 board-changing action mid-turn (e.g. ActivateAdvantage or ShiftSpace)
        let mid_acts = get_legal_actions(&(*h1).state, &(*h1).data);
        if let Some(board_act) = mid_acts
            .iter()
            .find(|a| matches!(a, Action::ActivateAdvantage { .. } | Action::ShiftSpace { .. }))
        {
            apply_c(h1, board_act);
        }

        // Capture exact UI snapshot & save JSON mid-turn
        let ui_ptr1 = get_ui_state_json(h1);
        assert!(!ui_ptr1.is_null());
        let ui_before = CStr::from_ptr(ui_ptr1).to_str().unwrap().to_string();
        free_string(ui_ptr1);

        let save_ptr1 = export_save_json(h1);
        assert!(!save_ptr1.is_null());
        let save_json = CStr::from_ptr(save_ptr1).to_str().unwrap().to_string();
        free_string(save_ptr1);

        // Load into a completely fresh EngineHandle initialized with a different seed
        let h2 = init_game(c_dir.as_ptr(), 999999);
        assert!(!h2.is_null(), "init_game h2 failed");

        // Corrupt JSON must be cleanly rejected with negative status code
        let bad = CString::new("{not valid json").unwrap();
        assert!(import_save_json(h2, bad.as_ptr()) < 0);

        // Valid save JSON must import cleanly (rc == 0)
        let c_save = CString::new(save_json.as_str()).unwrap();
        assert_eq!(import_save_json(h2, c_save.as_ptr()), 0);

        // Verify byte-identical UiStateSnapshot AND re-exported save payload (GameState + logs + AP audit + RNG)!
        let ui_ptr2 = get_ui_state_json(h2);
        assert!(!ui_ptr2.is_null());
        let ui_after = CStr::from_ptr(ui_ptr2).to_str().unwrap().to_string();
        free_string(ui_ptr2);
        assert_eq!(ui_before, ui_after, "Loaded UiStateSnapshot must be 100% identical to saved snapshot!");

        let save_ptr2 = export_save_json(h2);
        assert!(!save_ptr2.is_null());
        let save_json2 = CStr::from_ptr(save_ptr2).to_str().unwrap().to_string();
        free_string(save_ptr2);
        assert_eq!(save_json, save_json2, "Re-exported save JSON must be 100% identical!");

        free_game(h1);
        free_game(h2);
    }
}

#[test]
fn test_rule_6_1_debt_ap_choice_major_minor_and_event_ap() {
    use crate::data::ApType;
    use crate::rules::{eligible_debt_ap_types, record_ap_audit_action, ApAuditRound};

    let data = load_repo_data();
    let mut state = GameState::new(&data, 6101);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // Complete Ministry Selection for both factions
    for _ in 0..4 {
        let act = get_legal_actions(&state, &data)
            .into_iter()
            .find(|a| matches!(a, Action::SelectMinistry { .. }))
            .unwrap();
        apply_action(&mut state, &data, &act).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSelectTile);

    // Force active player to Britain and place a Major=Diplomacy / Minor=Military (+Event) tile in pool
    state.active_player = Faction::Britain;
    let dp_mil_event_tile = data
        .investment_tiles
        .iter()
        .find(|t| {
            t.major_action == ApType::Diplomacy
                && t.minor_action == ApType::Military
                && t.major_event
        })
        .expect("Expected a Diplomacy Major / Military Minor + Event tile");
    if !state.available_tiles.contains(&dp_mil_event_tile.idx) {
        state.available_tiles.push(dp_mil_event_tile.idx);
    }

    // 1. Draft DP/MP tile and skip event -> eligible Debt AP types must be strictly [Diplomacy, Military]
    let mut audit_rounds: Vec<ApAuditRound> = Vec::new();
    let draft_act = Action::DraftInvestmentTile {
        tile_idx: dp_mil_event_tile.idx,
    };
    let snap_before_draft = state.clone();
    apply_action(&mut state, &data, &draft_act).unwrap();
    record_ap_audit_action(&mut audit_rounds, &snap_before_draft, &state, &draft_act, &data);
    assert_eq!(
        eligible_debt_ap_types(&state, &data),
        vec![ApType::Diplomacy, ApType::Military]
    );
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSpendAp);

    let legal = get_legal_actions(&state, &data);
    assert!(
        legal.contains(&Action::TakeDebtForAp {
            ap_type: ApType::Diplomacy
        }),
        "Major AP type (Diplomacy) must be legal for TakeDebtForAp"
    );
    assert!(
        legal.contains(&Action::TakeDebtForAp {
            ap_type: ApType::Military
        }),
        "Minor AP type (Military) must be legal for TakeDebtForAp"
    );
    assert!(
        !legal.contains(&Action::TakeDebtForAp {
            ap_type: ApType::Economic
        }),
        "Economic AP must NOT be legal for TakeDebtForAp without an Event granting EP"
    );

    // Direct attempt to take Debt into ineligible Economic AP must fail
    assert!(
        apply_action(
            &mut state,
            &data,
            &Action::TakeDebtForAp {
                ap_type: ApType::Economic
            }
        )
        .is_err(),
        "Rule 6.1 must reject TakeDebtForAp(Economic) when neither tile nor Event granted EP"
    );

    // Taking 1 Debt into Minor AP (Military) must succeed and record +1 MP in AP Audit Ledger
    let mil_before = state.mil_ap;
    let debt_before = state.tracks(Faction::Britain).debt;
    let snap_before_mil = state.clone();
    let act_mil = Action::TakeDebtForAp {
        ap_type: ApType::Military,
    };
    apply_action(&mut state, &data, &act_mil).unwrap();
    record_ap_audit_action(&mut audit_rounds, &snap_before_mil, &state, &act_mil, &data);
    assert_eq!(state.mil_ap, mil_before + 1);
    assert_eq!(state.tracks(Faction::Britain).debt, debt_before + 1);
    assert!(
        audit_rounds
            .last()
            .unwrap()
            .steps
            .last()
            .unwrap()
            .action_label
            .contains("+1 MP"),
        "AP Audit Ledger must record +1 MP for Military Debt"
    );

    // Taking 2nd Debt into Major AP (Diplomacy) must also succeed
    let dip_before = state.dip_ap;
    apply_action(
        &mut state,
        &data,
        &Action::TakeDebtForAp {
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.dip_ap, dip_before + 1);
    assert_eq!(state.debt_taken_this_ar, 2);

    // End Action Round and test Event granting Economic AP (EV_11 Calico Acts: Britain gains +2 EP)
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert!(
        state.ar_event_ap_types.is_empty(),
        "ar_event_ap_types must reset at EndActionRound"
    );

    state.active_player = Faction::Britain;
    if !state.available_tiles.contains(&dp_mil_event_tile.idx) {
        state.available_tiles.push(dp_mil_event_tile.idx);
    }
    let calico_idx = data
        .event_cards
        .iter()
        .find(|c| c.number == 11)
        .expect("EV_11 Calico Acts must exist")
        .idx;
    state.card_zones[calico_idx] = CardZone::InBritainHand;
    state.tracks_mut(Faction::Britain).treaty_points = 2;

    apply_action(
        &mut state,
        &data,
        &Action::DraftInvestmentTile {
            tile_idx: dp_mil_event_tile.idx,
        },
    )
    .unwrap();
    apply_action(
        &mut state,
        &data,
        &Action::PlayEventCard {
            card_idx: calico_idx,
            pay_tp: true,
            target_space_idx: None,
        },
    )
    .unwrap();

    assert!(
        state.ar_event_ap_types.contains(&ApType::Economic),
        "Playing EV_11 Calico Acts (+2 EP) must record Economic in ar_event_ap_types"
    );
    assert_eq!(
        eligible_debt_ap_types(&state, &data),
        vec![ApType::Diplomacy, ApType::Military, ApType::Economic]
    );
    let legal_with_event = get_legal_actions(&state, &data);
    assert!(
        legal_with_event.contains(&Action::TakeDebtForAp {
            ap_type: ApType::Economic
        }),
        "Economic AP must now be eligible for TakeDebtForAp after Event granted EP"
    );

    let econ_before = state.econ_ap;
    apply_action(
        &mut state,
        &data,
        &Action::TakeDebtForAp {
            ap_type: ApType::Economic,
        },
    )
    .unwrap();
    assert_eq!(state.econ_ap, econ_before + 1);

    // At Debt Limit, no TakeDebtForAp actions may be legal
    let limit = state.tracks(Faction::Britain).debt_limit;
    state.tracks_mut(Faction::Britain).debt = limit;
    let legal_at_limit = get_legal_actions(&state, &data);
    assert!(
        !legal_at_limit
            .iter()
            .any(|a| matches!(a, Action::TakeDebtForAp { .. })),
        "No TakeDebtForAp action may be legal when at Debt Limit"
    );
    assert!(
        apply_action(
            &mut state,
            &data,
            &Action::TakeDebtForAp {
                ap_type: ApType::Diplomacy
            }
        )
        .is_err()
    );
}

#[test]
fn test_load_pre_update_save_draft_4ep_2dp_and_shift_political_and_market() {
    use crate::data::{ApType, SpaceCategory};
    use crate::{
        apply_action_json, export_save_json, free_game, free_string, import_save_json, init_game,
    };
    use std::ffi::{CStr, CString};

    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();

    unsafe {
        let h1 = init_game(c_dir.as_ptr(), 7777);
        assert!(!h1.is_null());

        let apply_c = |h: *mut crate::EngineHandle, act: &Action| {
            let s = CString::new(serde_json::to_string(act).unwrap()).unwrap();
            let ptr = apply_action_json(h, s.as_ptr());
            assert!(!ptr.is_null(), "apply_action_json failed for {:?}", act);
            free_string(ptr);
        };

        // Reach Turn 1 AR 2 (Britain's turn in ActionRoundSelectTile)
        apply_c(h1, &Action::SetupTurn);
        for _ in 0..4 {
            let act = get_legal_actions(&(*h1).state, &(*h1).data)[0].clone();
            apply_c(h1, &act);
        }
        // Complete France AR 1
        let fr_tile = get_legal_actions(&(*h1).state, &(*h1).data)[0].clone();
        apply_c(h1, &fr_tile);
        if (*h1).state.phase == Phase::ActionRoundPlayEvent {
            apply_c(h1, &Action::SkipEvent);
        }
        apply_c(h1, &Action::EndActionRound);

        assert_eq!((*h1).state.action_round, 2);
        assert_eq!((*h1).state.active_player, Faction::Britain);
        assert_eq!((*h1).state.phase, Phase::ActionRoundSelectTile);

        // Ensure an Economic 4 / Diplomacy 2 (non-Event) tile is in the pool
        let econ4_dip2_idx = (*h1)
            .data
            .investment_tiles
            .iter()
            .find(|t| t.economic_ap == 4 && t.diplomacy_ap == 2 && !t.major_event)
            .expect("Economic 4 / Diplomacy 2 tile must exist")
            .idx;
        if !(*h1).state.available_tiles.contains(&econ4_dip2_idx) {
            (*h1).state.available_tiles.push(econ4_dip2_idx);
        }

        // Export save JSON and strip `ar_event_ap_types` to simulate a pre-Rule-6.1 save file!
        let save_ptr = export_save_json(h1);
        assert!(!save_ptr.is_null());
        let raw_save = CStr::from_ptr(save_ptr).to_str().unwrap().to_string();
        free_string(save_ptr);

        let mut val: serde_json::Value = serde_json::from_str(&raw_save).unwrap();
        val["state"]
            .as_object_mut()
            .unwrap()
            .remove("ar_event_ap_types");
        let legacy_save_json = serde_json::to_string(&val).unwrap();

        // Load legacy save into a fresh handle
        let h2 = init_game(c_dir.as_ptr(), 12345);
        assert!(!h2.is_null());
        let c_legacy = CString::new(legacy_save_json).unwrap();
        assert_eq!(
            import_save_json(h2, c_legacy.as_ptr()),
            0,
            "Pre-update save JSON without ar_event_ap_types must load cleanly"
        );

        // Draft 4 EP / 2 DP (non-Event tile) -> must enter ActionRoundSpendAp immediately!
        apply_c(
            h2,
            &Action::DraftInvestmentTile {
                tile_idx: econ4_dip2_idx,
            },
        );
        assert_eq!(
            (*h2).state.phase,
            Phase::ActionRoundSpendAp,
            "Drafting a non-Event tile (4 EP / 2 DP) must immediately enter ActionRoundSpendAp"
        );
        assert_eq!((*h2).state.econ_ap, 4);
        assert_eq!((*h2).state.dip_ap, 2);

        // Verify Denmark-Norway (Space_031) and at least one empty connected Market are legal ShiftSpace targets
        let denmark_idx = *(*h2)
            .data
            .space_by_id
            .get("Space_031")
            .expect("Space_031 Denmark-Norway must exist");
        let legal = get_legal_actions(&(*h2).state, &(*h2).data);
        let shift_denmark = Action::ShiftSpace {
            space_idx: denmark_idx,
            ap_type: ApType::Diplomacy,
        };
        assert!(
            legal.contains(&shift_denmark),
            "Denmark-Norway (Space_031) must be a legal ShiftSpace target with 2 DP"
        );

        let shift_market = legal
            .iter()
            .find(|a| match a {
                Action::ShiftSpace {
                    space_idx,
                    ap_type: ApType::Economic,
                } => {
                    let eng = &*h2;
                    eng.data.spaces[*space_idx].category == SpaceCategory::Market
                        && eng.state.spaces[*space_idx].alignment == Alignment::Neutral
                }
                _ => false,
            })
            .cloned()
            .expect("At least one empty connected Market must be a legal ShiftSpace target with 4 EP");

        // Flag Denmark-Norway -> alignment becomes Britain and DP deducts from 2 to 0
        apply_c(h2, &shift_denmark);
        assert_eq!((&*h2).state.spaces[denmark_idx].alignment, Alignment::Britain);
        assert_eq!((&*h2).state.dip_ap, 0);

        // Flag the empty connected Market -> alignment becomes Britain and EP deducts
        let m_idx = match shift_market {
            Action::ShiftSpace { space_idx, .. } => space_idx,
            _ => unreachable!(),
        };
        let ep_before = (&*h2).state.econ_ap;
        apply_c(h2, &shift_market);
        assert_eq!((&*h2).state.spaces[m_idx].alignment, Alignment::Britain);
        assert!(
            (&*h2).state.econ_ap < ep_before,
            "Flagging a Market must deduct Economic AP"
        );

        free_game(h1);
        free_game(h2);
    }
}

#[test]
fn test_ev04_south_sea_speculation_finance_discount_and_action_log() {
    use crate::data::{Region, SpaceCategory};
    use crate::rules::{
        collect_public_action_logs, deploy_squadron_cost, squadron_construct_cost,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 4040);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // Put Britain in ActionRoundPlayEvent with an Economic+Event tile and M-8 Bank of England (Finance)
    let boe_idx = data
        .ministry_cards
        .iter()
        .find(|m| m.id == "M-8")
        .expect("M-8 Bank of England must exist")
        .idx;
    state.tracks_mut(Faction::Britain).active_ministries = [
        Some(ActiveMinistrySlot {
            ministry_idx: boe_idx,
            is_revealed: false,
        }),
        None,
    ];
    let ev04_idx = data
        .event_cards
        .iter()
        .find(|c| c.number == 4)
        .expect("EV_04 South Sea Speculation must exist")
        .idx;
    state.card_zones[ev04_idx] = CardZone::InBritainHand;

    let econ_event_tile = data
        .investment_tiles
        .iter()
        .find(|t| t.major_event && t.economic_ap >= 2)
        .expect("Expected an Economic + Event tile")
        .idx;
    state.phase = Phase::ActionRoundSelectTile;
    state.active_player = Faction::Britain;
    state.action_round = 2;
    if !state.available_tiles.contains(&econ_event_tile) {
        state.available_tiles.push(econ_event_tile);
    }
    apply_action(
        &mut state,
        &data,
        &Action::DraftInvestmentTile {
            tile_idx: econ_event_tile,
        },
    )
    .unwrap();
    assert_eq!(state.phase, Phase::ActionRoundPlayEvent);

    // Pick a French-flagged Caribbean Market to unflag via EV_04
    let carib_mkt = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&idx| {
            let sd = &data.spaces[idx];
            sd.region == Region::Caribbean
                && sd.category == SpaceCategory::Market
                && state.spaces[idx].alignment == Alignment::France
        })
        .expect("Expected a French-flagged Caribbean Market at Turn 1 start");
    let carib_mkt_name = data.spaces[carib_mkt].name.clone();

    let before_ev = state.clone();
    let play_ev04 = Action::PlayEventCard {
        card_idx: ev04_idx,
        pay_tp: false,
        target_space_idx: Some(carib_mkt),
    };
    apply_action(&mut state, &data, &play_ev04).unwrap();
    let logs = collect_public_action_logs(&before_ev, &state, &play_ev04, &data);

    // 1. Verify Caribbean Market unflagged, M-8 revealed, discount == 2, and Action Log names the space!
    assert_eq!(state.spaces[carib_mkt].alignment, Alignment::Neutral);
    assert!(
        state.tracks(Faction::Britain).active_ministries[0]
            .unwrap()
            .is_revealed,
        "Bank of England (Finance) must flip revealed when triggering EV_04 bonus"
    );
    assert_eq!(state.ar_squadron_cost_discount, 2);
    assert!(
        logs.iter().any(|l| {
            l.contains("Britain plays South Sea Speculation")
                && l.contains(&format!("unflagged {}", carib_mkt_name))
                && l.contains("-2 MP Squadron discount")
        }),
        "Action log must record EV_04 title, unflagged Market name '{}', and discount; got: {:?}",
        carib_mkt_name,
        logs
    );

    // 2. Verify DeploySquadron discount: Navy Box vs enemy Naval space (base 3 MP -> 1 MP) & empty (1 MP -> 0 MP)
    let naval_spaces: Vec<usize> = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&i| data.spaces[i].category == SpaceCategory::Naval)
        .collect();
    let enemy_naval = naval_spaces[0];
    let empty_naval = naval_spaces[1];

    let mut deploy_state = state.clone();
    deploy_state.spaces[enemy_naval].squadron = Some(Faction::France);
    deploy_state.spaces[empty_naval].squadron = None;
    deploy_state.tracks_mut(Faction::Britain).navy_box_squadrons = 2;
    deploy_state.add_bonus_ap(crate::data::ApType::Military, 1); // 1 MP left — enough for enemy Naval (3 MP - 2 MP = 1 MP) and empty (1 MP - 2 MP = 0 MP)!

    assert_eq!(
        deploy_squadron_cost(&deploy_state, Faction::Britain, enemy_naval),
        1,
        "Displacing enemy Squadron from Navy Box (Rule 5.6.6: 3 MP) must drop to 1 MP with EV_04 -2 MP discount"
    );
    assert_eq!(
        deploy_squadron_cost(&deploy_state, Faction::Britain, empty_naval),
        0,
        "Deploying to empty Naval Space (1 MP) must drop to 0 MP with EV_04 discount"
    );
    let legal_deploy = get_legal_actions(&deploy_state, &data);
    assert!(
        legal_deploy.contains(&Action::DeploySquadron {
            space_idx: enemy_naval,
            from_space_idx: None,
        }),
        "DeploySquadron onto enemy Naval space must be legal at 1 MP with EV_04 discount"
    );
    apply_action(
        &mut deploy_state,
        &data,
        &Action::DeploySquadron {
            space_idx: enemy_naval,
            from_space_idx: None,
        },
    )
    .unwrap();
    assert_eq!(deploy_state.mil_ap, 0);
    assert_eq!(deploy_state.spaces[enemy_naval].squadron, Some(Faction::Britain));
    assert_eq!(
        deploy_state.ar_squadron_cost_discount, 0,
        "EV_04 discount must be consumed after the first Squadron action"
    );
    // Subsequent empty Naval deployment now costs full 1 MP again
    assert_eq!(
        deploy_squadron_cost(&deploy_state, Faction::Britain, empty_naval),
        1
    );

    // 3. Verify ConstructSquadron discount: 2 MP (with M-10 Halley) -> 0 MP, and 4 MP base -> 2 MP
    let mut construct_base = state.clone();
    construct_base.add_bonus_ap(crate::data::ApType::Military, 2);
    assert_eq!(
        squadron_construct_cost(&construct_base, Faction::Britain, &data),
        2,
        "Base 4 MP Squadron construction with EV_04 discount must cost 2 MP"
    );
    assert!(get_legal_actions(&construct_base, &data).contains(&Action::ConstructSquadron));
    apply_action(&mut construct_base, &data, &Action::ConstructSquadron).unwrap();
    assert_eq!(construct_base.mil_ap, 0);
    assert_eq!(construct_base.ar_squadron_cost_discount, 0);
    assert_eq!(
        squadron_construct_cost(&construct_base, Faction::Britain, &data),
        4,
        "After consuming EV_04 discount, base Squadron construction returns to 4 MP"
    );

    let m10_idx = data
        .ministry_cards
        .iter()
        .find(|m| m.id == "M-10")
        .unwrap()
        .idx;
    let mut construct_halley = state.clone();
    construct_halley.tracks_mut(Faction::Britain).active_ministries[1] = Some(ActiveMinistrySlot {
        ministry_idx: m10_idx,
        is_revealed: false,
    });
    construct_halley.mil_ap = 0;
    assert_eq!(
        squadron_construct_cost(&construct_halley, Faction::Britain, &data),
        0,
        "M-10 (2 MP) + EV_04 (-2 MP) must cost 0 MP"
    );
    assert!(get_legal_actions(&construct_halley, &data).contains(&Action::ConstructSquadron));
    apply_action(&mut construct_halley, &data, &Action::ConstructSquadron).unwrap();
    assert_eq!(construct_halley.mil_ap, 0);
    assert_eq!(construct_halley.ar_squadron_cost_discount, 0);
    assert_eq!(
        squadron_construct_cost(&construct_halley, Faction::Britain, &data),
        2
    );

    // 4. Unused EV_04 discount resets at EndActionRound
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.ar_squadron_cost_discount, 0);
}

#[test]
fn test_rule_8_2_advantage_unlocks_next_action_round() {
    use crate::data::ApType;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 8201);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // Complete Ministry Selection
    for _ in 0..4 {
        let act = get_legal_actions(&state, &data)[0].clone();
        apply_action(&mut state, &data, &act).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSelectTile);

    // Put Britain in AR 1 (ActionRoundSpendAp) with 4 DP and 3 Debt so Baltic Trade (-2 Debt) can be tested
    state.active_player = Faction::Britain;
    state.action_round = 1;
    let tile_idx = state.available_tiles[0];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx }).unwrap();
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSpendAp);
    state.dip_ap = 6;
    state.tracks_mut(Faction::Britain).debt = 3;

    let denmark_idx = *data.space_by_id.get("Space_031").unwrap();
    let prussia_idx = *data.space_by_id.get("Space_037").unwrap();
    let baltic_idx = *data.advantage_by_name.get("Baltic Trade").unwrap();
    state.spaces[denmark_idx].alignment = Alignment::Neutral;
    state.spaces[prussia_idx].alignment = Alignment::Neutral;
    state.recompute_advantage_owners(&data);
    assert_eq!(state.advantages[baltic_idx].owner, None);

    // Britain flags Denmark-Norway and Prussia during AR 1 -> acquires Baltic Trade
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: denmark_idx,
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: prussia_idx,
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();

    assert_eq!(state.advantages[baltic_idx].owner, Some(Faction::Britain));
    assert!(state.advantages[baltic_idx].is_face_up);
    assert!(
        state.advantages[baltic_idx].acquired_this_turn,
        "Rule 8.2: Baltic Trade must be locked during the AR in which it was acquired"
    );

    // Blocked during AR 1
    let legal_ar1 = get_legal_actions(&state, &data);
    assert!(
        !legal_ar1.contains(&Action::ActivateAdvantage {
            advantage_idx: baltic_idx
        }),
        "ActivateAdvantage(Baltic Trade) must NOT be legal during AR 1 when acquired"
    );
    assert!(
        apply_action(
            &mut state,
            &data,
            &Action::ActivateAdvantage {
                advantage_idx: baltic_idx
            }
        )
        .is_err(),
        "Rule 8.2 must reject activating Baltic Trade in the same AR it was acquired"
    );

    // End AR 1 -> Rule 8.2 unlocks acquired Advantage Tiles immediately!
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert!(
        !state.advantages[baltic_idx].acquired_this_turn,
        "Rule 8.2: EndActionRound must clear acquired_this_turn so Baltic Trade unlocks for AR 2"
    );

    // Advance to Britain's AR 2 Spend AP -> Baltic Trade MUST now be legal and executable!
    state.active_player = Faction::Britain;
    let tile_idx2 = state.available_tiles[0];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: tile_idx2 }).unwrap();
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSpendAp);

    let legal_ar2 = get_legal_actions(&state, &data);
    assert!(
        legal_ar2.contains(&Action::ActivateAdvantage {
            advantage_idx: baltic_idx
        }),
        "Rule 8.2: ActivateAdvantage(Baltic Trade) must be legal immediately in AR 2"
    );
    apply_action(
        &mut state,
        &data,
        &Action::ActivateAdvantage {
            advantage_idx: baltic_idx,
        },
    )
    .unwrap();
    assert_eq!(
        state.tracks(Faction::Britain).debt,
        1,
        "Baltic Trade must reduce Britain's Debt by 2 (3 -> 1)"
    );
    assert!(state.advantages[baltic_idx].is_exhausted);
}

#[test]
fn test_rule_5_6_1_bonus_war_tile_draw_inspect_place_and_bump() {
    use crate::ai::tracker::CardTracker;
    use crate::{apply_action_json, free_game, free_string, get_ui_state_json, init_game};
    use std::ffi::{CStr, CString};

    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();

    unsafe {
        let h = init_game(c_dir.as_ptr(), 5610);
        assert!(!h.is_null());
        let eng = &mut *h;
        apply_action(&mut eng.state, &eng.data, &Action::SetupTurn).unwrap();
        eng.state.phase = Phase::ActionRoundSpendAp;
        eng.state.active_player = Faction::Britain;
        eng.state.action_round = 2;
        eng.state.mil_ap = 6;
        eng.state.can_mil_upgrade = false;

        // 1. Buy 1st Bonus War Tile -> opens face-down pool (is_picked == false), then PickBonusWarTile reveals it privately!
        let buy_json = CString::new(r#"{"type":"BuyBonusWarTile"}"#).unwrap();
        let ui_ptr = apply_action_json(h, buy_json.as_ptr());
        assert!(!ui_ptr.is_null());
        let ui_str = CStr::from_ptr(ui_ptr).to_str().unwrap().to_string();
        free_string(ui_ptr);

        let ui_val: serde_json::Value = serde_json::from_str(&ui_str).unwrap();
        let pending_unpicked = &ui_val["pending_bonus_war_tile"];
        assert!(!pending_unpicked.is_null(), "UiStateSnapshot must expose face-down Bonus War Tile draw");
        assert_eq!(pending_unpicked["faction"], "Britain");
        assert_eq!(pending_unpicked["is_picked"], false);
        assert_eq!(pending_unpicked["face_down_count"], 12);
        assert_eq!(pending_unpicked["name"], "", "Face-down Bonus pool must not leak tile names before pick");

        // While face-down pick is pending, PlaceBonusWarTile and EndActionRound must be rejected!
        assert!(apply_action(&mut eng.state, &eng.data, &Action::EndActionRound).is_err());

        // Pick face-down slot 0 -> flips tile face-up privately in UiStateSnapshot!
        let pick_json = CString::new(r#"{"type":"PickBonusWarTile","pool_slot_idx":0}"#).unwrap();
        let ui_ptr_p = apply_action_json(h, pick_json.as_ptr());
        assert!(!ui_ptr_p.is_null());
        let ui_str_p = CStr::from_ptr(ui_ptr_p).to_str().unwrap().to_string();
        free_string(ui_ptr_p);

        let ui_val_p: serde_json::Value = serde_json::from_str(&ui_str_p).unwrap();
        let pending_view = &ui_val_p["pending_bonus_war_tile"];
        assert!(!pending_view.is_null(), "UiStateSnapshot must expose picked pending_bonus_war_tile to drawer");
        assert_eq!(pending_view["faction"], "Britain");
        assert_eq!(pending_view["is_picked"], true);
        assert!(!pending_view["tile_id"].as_str().unwrap().is_empty());
        assert!(!pending_view["name"].as_str().unwrap().is_empty());
        assert!(!pending_view["image_path"].as_str().unwrap().is_empty());

        let first_drawn_tid = eng.state.pending_bonus_war_tile.as_ref().unwrap().tile_idx;

        // While pending placement, non-PlaceBonusWarTile actions must be rejected!
        assert!(apply_action(&mut eng.state, &eng.data, &Action::EndActionRound).is_err());
        assert!(apply_action(&mut eng.state, &eng.data, &Action::PickBonusWarTile { pool_slot_idx: 0 }).is_err());

        // Zero-leakage check: France AI's determinize must NOT keep Britain's true pending tile_idx deterministically!
        let tracker_fr = CardTracker::from_state(&eng.state, Faction::France, &eng.data);
        let mut saw_different_sample = false;
        for seed in 1..40u64 {
            let mut rng = FastRng::new(seed * 97);
            let det = tracker_fr.determinize(&eng.state, &mut rng);
            if let Some(p) = &det.pending_bonus_war_tile {
                if p.tile_idx != first_drawn_tid {
                    saw_different_sample = true;
                    break;
                }
            }
        }
        assert!(
            saw_different_sample,
            "CardTracker::determinize must sample opponent's pending Bonus War Tile without peeking"
        );

        // Place 1st Bonus War Tile into Theater 0 (Central Europe: 0/2 -> 1/2 Bonus)
        apply_action(
            &mut eng.state,
            &eng.data,
            &Action::PlaceBonusWarTile {
                theater_idx: 0,
                bump_tile_idx: None,
                relocate_theater_idx: None,
            },
        )
        .unwrap();
        assert!(eng.state.pending_bonus_war_tile.is_none());
        assert_eq!(eng.state.theater_bonus_tile_count(Faction::Britain, 0, &eng.data), 1);

        // 2. Draw 2nd Bonus War Tile, pick slot 0, and place into Theater 0 (1/2 -> 2/2 Full!)
        apply_action(&mut eng.state, &eng.data, &Action::BuyBonusWarTile).unwrap();
        apply_action(&mut eng.state, &eng.data, &Action::PickBonusWarTile { pool_slot_idx: 0 }).unwrap();
        let second_drawn_tid = eng.state.pending_bonus_war_tile.as_ref().unwrap().tile_idx;
        apply_action(
            &mut eng.state,
            &eng.data,
            &Action::PlaceBonusWarTile {
                theater_idx: 0,
                bump_tile_idx: None,
                relocate_theater_idx: None,
            },
        )
        .unwrap();
        assert_eq!(eng.state.theater_bonus_tile_count(Faction::Britain, 0, &eng.data), 2);
        assert_eq!(eng.state.upcoming_war.as_ref().unwrap().theaters[0].britain_tile_count, 3);

        // 3. Draw 3rd Bonus War Tile, pick slot 0 -> direct placement into 2/2 Theater 0 MUST fail!
        apply_action(&mut eng.state, &eng.data, &Action::BuyBonusWarTile).unwrap();
        apply_action(&mut eng.state, &eng.data, &Action::PickBonusWarTile { pool_slot_idx: 0 }).unwrap();
        let third_drawn_tid = eng.state.pending_bonus_war_tile.as_ref().unwrap().tile_idx;
        assert!(
            apply_action(
                &mut eng.state,
                &eng.data,
                &Action::PlaceBonusWarTile {
                    theater_idx: 0,
                    bump_tile_idx: None,
                    relocate_theater_idx: None,
                },
            )
            .is_err(),
            "Rule 5.6.1: Placing directly into a 2/2 full theater without bumping must fail"
        );

        // Legal actions must include bump+relocate options from Theater 0 -> Theater 2
        let bump_act = Action::PlaceBonusWarTile {
            theater_idx: 0,
            bump_tile_idx: Some(first_drawn_tid),
            relocate_theater_idx: Some(2),
        };
        let legal_bump = get_legal_actions(&eng.state, &eng.data);
        assert!(
            legal_bump.contains(&bump_act),
            "Legal actions must offer bumping an incumbent Bonus tile from 2/2 Theater 0 to open Theater 2"
        );

        // Execute bump+relocate -> Theater 0 holds [second, third] (2/2), Theater 2 receives [first] (1/2)!
        apply_action(&mut eng.state, &eng.data, &bump_act).unwrap();
        let th0_bonus = eng.state.theater_bonus_tiles(Faction::Britain, 0, &eng.data);
        let th2_bonus = eng.state.theater_bonus_tiles(Faction::Britain, 2, &eng.data);
        assert_eq!(th0_bonus.len(), 2);
        assert!(th0_bonus.contains(&second_drawn_tid));
        assert!(th0_bonus.contains(&third_drawn_tid));
        assert!(!th0_bonus.contains(&first_drawn_tid));
        assert_eq!(th2_bonus, vec![first_drawn_tid]);

        // Ensure get_ui_state_json now clears pending_bonus_war_tile
        let ui_ptr2 = get_ui_state_json(h);
        let ui_str2 = CStr::from_ptr(ui_ptr2).to_str().unwrap().to_string();
        free_string(ui_ptr2);
        let ui_val2: serde_json::Value = serde_json::from_str(&ui_str2).unwrap();
        assert!(ui_val2["pending_bonus_war_tile"].is_null());

        free_game(h);
    }
}

#[test]
fn test_silk_and_22_advantages_plus_rule_9_1_tp_conversion() {
    use crate::data::{ApType, Region, SpaceCategory};
    use crate::rules::{
        collect_public_action_logs, eligible_tp_ap_types, record_ap_audit_action, ApAuditRound,
    };
    use crate::state::ConflictSource;

    let data = load_repo_data();
    assert_eq!(data.advantages.len(), 22, "All 22 Advantage Tiles must be loaded");

    // --- 1. Silk Advantage: -1 EP to unflag India Markets (min 1 AP), NEVER +1 TP ---
    let mut state = GameState::new(&data, 9101);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    state.action_round = 2;
    state.econ_ap = 4;
    state.tracks_mut(Faction::Britain).treaty_points = 1;

    let silk_idx = *data.advantage_by_name.get("Silk").expect("Silk advantage");
    state.advantages[silk_idx].owner = Some(Faction::Britain);
    state.advantages[silk_idx].is_face_up = true;
    state.advantages[silk_idx].acquired_this_turn = false;
    state.advantages[silk_idx].is_exhausted = false;

    // Pick an India Market with base cost >= 2 and set it France-controlled (unprotected, unconflicted, not isolated)
    let india_mkt = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&idx| {
            let sd = &data.spaces[idx];
            sd.region == Region::India && sd.category == SpaceCategory::Market && sd.control_cost >= 2
        })
        .expect("Expected a cost >= 2 India Market");
    state.spaces[india_mkt].alignment = Alignment::France;
    state.spaces[india_mkt].conflict_markers = 0;
    // Mark not isolated in AR start snapshot so base cost stays >= 2
    state.ar_start_isolated = Some(vec![false; state.spaces.len()]);
    let cost_before = shift_space_cost(&state, Faction::Britain, india_mkt, &data);
    assert!(cost_before >= 2, "Expected base cost >= 2 on India Market before Silk, got {}", cost_before);

    let tp_before = state.tracks(Faction::Britain).treaty_points;
    let before_silk = state.clone();
    let act_silk = Action::ActivateAdvantage {
        advantage_idx: silk_idx,
    };
    let mut audit_rounds: Vec<ApAuditRound> = Vec::new();
    // Seed an audit round so record_ap_audit_action records the step
    audit_rounds.push(ApAuditRound {
        turn: state.turn,
        action_round: state.action_round,
        faction: Faction::Britain,
        tile_summary: "Test Tile".into(),
        accrued_summary: "Start".into(),
        start_dip: state.dip_ap,
        start_mil: state.mil_ap,
        start_econ: state.econ_ap,
        steps: Vec::new(),
    });
    apply_action(&mut state, &data, &act_silk).unwrap();
    record_ap_audit_action(&mut audit_rounds, &before_silk, &state, &act_silk, &data);
    let silk_logs = collect_public_action_logs(&before_silk, &state, &act_silk, &data);

    assert_eq!(
        state.tracks(Faction::Britain).treaty_points,
        tp_before,
        "Silk must NOT grant +1 TP!"
    );
    assert_eq!(state.ar_india_unflag_discount, 1);
    let cost_after = shift_space_cost(&state, Faction::Britain, india_mkt, &data);
    assert_eq!(
        cost_after,
        (cost_before - 1).max(1),
        "Silk must reduce India Market unflag cost by -1 EP (min 1 AP)"
    );
    assert!(
        audit_rounds[0].steps[0].cost_breakdown.contains("India")
            && !audit_rounds[0].steps[0].cost_breakdown.contains("+1 TP"),
        "AP Audit Ledger for Silk must log India unflag discount, not +1 TP: {:?}",
        audit_rounds[0].steps[0].cost_breakdown
    );
    assert!(
        silk_logs.iter().any(|l| l.contains("-1 EP to unflag in India")),
        "Public log for Silk must mention India unflag discount: {:?}",
        silk_logs
    );

    // --- 2. Raids & Incursions (exact name match): places Mysore Conflict in India Market, NOT +1 TP ---
    let raids_idx = *data
        .advantage_by_name
        .get("Raids & Incursions")
        .expect("Raids & Incursions advantage");
    state.advantage_used_this_ar = false;
    state.advantages[raids_idx].owner = Some(Faction::Britain);
    state.advantages[raids_idx].is_face_up = true;
    state.advantages[raids_idx].acquired_this_turn = false;
    state.advantages[raids_idx].is_exhausted = false;
    let tp_before_raids = state.tracks(Faction::Britain).treaty_points;
    apply_action(
        &mut state,
        &data,
        &Action::ActivateAdvantage {
            advantage_idx: raids_idx,
        },
    )
    .unwrap();
    assert_eq!(state.tracks(Faction::Britain).treaty_points, tp_before_raids);
    assert!(
        data.map_space_indices.iter().any(|&i| {
            data.spaces[i].region == Region::India
                && state.spaces[i].conflict_source == Some(ConflictSource::Mysore)
        }),
        "Raids & Incursions must place a Mysore Conflict Marker on an India Market"
    );

    // EndActionRound clears Silk's AR discount
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.ar_india_unflag_discount, 0);

    // --- 3. Rule 9.1 Treaty Point (TP) Wild-Card AP Conversion (Major & Minor only, 0 Debt added) ---
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSelectTile;
    let dp_mp_tile = data
        .investment_tiles
        .iter()
        .find(|t| t.major_action == ApType::Diplomacy && t.minor_action == ApType::Military && !t.major_event)
        .expect("DP/MP non-Event tile")
        .idx;
    if !state.available_tiles.contains(&dp_mp_tile) {
        state.available_tiles.push(dp_mp_tile);
    }
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: dp_mp_tile }).unwrap();
    assert_eq!(state.phase, Phase::ActionRoundSpendAp);
    assert_eq!(
        eligible_tp_ap_types(&state, &data),
        vec![ApType::Diplomacy, ApType::Military]
    );

    state.tracks_mut(Faction::Britain).treaty_points = 2;
    state.tracks_mut(Faction::Britain).debt = 0;
    let dip0 = state.dip_ap;
    let mil0 = state.mil_ap;

    let legal_tp = get_legal_actions(&state, &data);
    assert!(legal_tp.contains(&Action::SpendTreatyPointForAp {
        ap_type: ApType::Diplomacy
    }));
    assert!(legal_tp.contains(&Action::SpendTreatyPointForAp {
        ap_type: ApType::Military
    }));
    assert!(
        !legal_tp.contains(&Action::SpendTreatyPointForAp {
            ap_type: ApType::Economic
        }),
        "Rule 9.1: Economic AP is NOT on drafted DP/MP tile and must not be eligible for TP conversion"
    );

    // Reject Economic TP conversion even if Event granted EP
    state.ar_event_ap_types.push(ApType::Economic);
    assert!(
        apply_action(
            &mut state,
            &data,
            &Action::SpendTreatyPointForAp {
                ap_type: ApType::Economic
            }
        )
        .is_err()
    );

    // Spend 1 TP -> +1 DP (Major), 0 Debt added
    apply_action(
        &mut state,
        &data,
        &Action::SpendTreatyPointForAp {
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.dip_ap, dip0 + 1);
    assert_eq!(state.tracks(Faction::Britain).treaty_points, 1);
    assert_eq!(state.tracks(Faction::Britain).debt, 0);

    // Spend 2nd TP -> +1 MP (Minor), 0 Debt added
    apply_action(
        &mut state,
        &data,
        &Action::SpendTreatyPointForAp {
            ap_type: ApType::Military,
        },
    )
    .unwrap();
    assert_eq!(state.mil_ap, mil0 + 1);
    assert_eq!(state.tracks(Faction::Britain).treaty_points, 0);
    assert_eq!(state.tracks(Faction::Britain).debt, 0);

    // With 0 TP left, SpendTreatyPointForAp is no longer legal
    assert!(
        !get_legal_actions(&state, &data)
            .iter()
            .any(|a| matches!(a, Action::SpendTreatyPointForAp { .. }))
    );
}

#[test]
fn test_compute_ai_move_never_returns_null_across_full_ai_turns() {
    use crate::ai::mcts::run_ismcts_search;
    use crate::state::PendingWarTileDraw;
    use crate::{
        apply_action_json, compute_ai_move_json, compute_ai_move_ms_json, free_game, free_string,
        get_last_engine_error, init_game,
    };
    use std::ffi::{CStr, CString};

    let data = load_repo_data();
    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();

    // 1. Explicitly exercise AI BuyBonusWarTile -> PlaceBonusWarTile (including 2/2 bumping!),
    //    ActivateAdvantage (Algonquin Raids), and SpendTreatyPointForAp via C FFI compute_ai_move_json(difficulty=1)
    unsafe {
        let h = init_game(c_dir.as_ptr(), 9911);
        assert!(!h.is_null());
        {
            let eng = &mut *h;
            apply_action(&mut eng.state, &eng.data, &Action::SetupTurn).unwrap();
            // Draft a tile with Military Major/Minor so BuyBonusWarTile + SpendTreatyPointForAp are both legal
            let mil_tile = eng
                .state
                .available_tiles
                .iter()
                .copied()
                .find(|&tid| eng.data.investment_tiles[tid].military_ap > 0)
                .unwrap_or(eng.state.available_tiles[0]);
            eng.state.phase = Phase::ActionRoundSelectTile;
            eng.state.active_player = Faction::France;
            eng.state.action_round = 1;
            apply_action(
                &mut eng.state,
                &eng.data,
                &Action::DraftInvestmentTile { tile_idx: mil_tile },
            )
            .unwrap();
            if eng.state.phase == Phase::ActionRoundPlayEvent {
                apply_action(&mut eng.state, &eng.data, &Action::SkipEvent).unwrap();
            }
            eng.state.mil_ap = 4;
            eng.state.dip_ap = 2;
            eng.state.econ_ap = 2;
            eng.state.tracks_mut(Faction::France).treaty_points = 5;

            // Verify ActivateAdvantage + SpendTreatyPointForAp + BuyBonusWarTile are all legal in this AI state
            let legal_before = get_legal_actions(&eng.state, &eng.data);
            assert!(legal_before.iter().any(|a| matches!(a, Action::BuyBonusWarTile)));
            assert!(legal_before.iter().any(|a| matches!(a, Action::ActivateAdvantage { .. })));
            assert!(legal_before.iter().any(|a| matches!(a, Action::SpendTreatyPointForAp { .. })));

            // Fill France's Theater 0 to 2/2 Bonus tiles (1 Basic + 2 Bonus) so bumping options are generated!
            let _ = eng.state.assign_bonus_war_tile(Faction::France, Some(0));
            assert_eq!(eng.state.theater_bonus_tile_count(Faction::France, 0, &eng.data), 2);

            // Trigger BuyBonusWarTile -> enters face-down pending_bonus_war_tile state for France AI
            apply_action(&mut eng.state, &eng.data, &Action::BuyBonusWarTile).unwrap();
            assert!(eng.state.pending_bonus_war_tile.is_some());
            assert!(!eng.state.pending_bonus_war_tile.as_ref().unwrap().is_picked);
        }

        // Step 1: AI must return PickBonusWarTile in O(1)
        let ptr_pick = compute_ai_move_json(h, 1);
        assert!(
            !ptr_pick.is_null(),
            "compute_ai_move_json(1) returned NULL on face-down pending_bonus_war_tile!"
        );
        let pick_json = CStr::from_ptr(ptr_pick).to_str().unwrap().to_string();
        assert!(
            pick_json.contains("PickBonusWarTile"),
            "Expected PickBonusWarTile, got {}",
            pick_json
        );
        let after_pick_ptr = apply_action_json(h, ptr_pick);
        free_string(ptr_pick);
        assert!(!after_pick_ptr.is_null());
        free_string(after_pick_ptr);

        {
            let eng = &*h;
            assert!(
                get_legal_actions(&eng.state, &eng.data)
                    .iter()
                    .any(|a| matches!(a, Action::PlaceBonusWarTile { bump_tile_idx: Some(_), .. })),
                "2/2 theater must expose bumping PlaceBonusWarTile candidates to AI"
            );
        }

        // Step 2: Must return a valid PlaceBonusWarTile JSON (non-null) at Normal difficulty (1)
        let ptr_place = compute_ai_move_json(h, 1);
        assert!(
            !ptr_place.is_null(),
            "compute_ai_move_json(1) returned NULL on pending_bonus_war_tile!"
        );
        let place_json = CStr::from_ptr(ptr_place).to_str().unwrap().to_string();
        assert!(
            place_json.contains("PlaceBonusWarTile"),
            "Expected PlaceBonusWarTile, got {}",
            place_json
        );
        let next_ptr = apply_action_json(h, ptr_place);
        free_string(ptr_place);
        assert!(!next_ptr.is_null());
        free_string(next_ptr);
        assert!((&*h).state.pending_bonus_war_tile.is_none());

        // 1b. Defensive edge case: force pending_bonus_war_tile when ALL 4 active theaters are ALREADY 2/2 full!
        //     Verify compute_ai_move_json(1) still returns non-null and cleanly releases the pending tile.
        {
            let eng = &mut *h;
            for t_i in 0..4 {
                while eng.state.theater_bonus_tile_count(Faction::France, t_i, &eng.data) < 2 {
                    assert!(eng.state.assign_bonus_war_tile(Faction::France, Some(t_i)));
                }
            }
            assert!(
                !eng.state.can_assign_bonus_war_tile_checked(Faction::France, &eng.data),
                "All 4 theaters at 2/2 must report can_assign_bonus_war_tile_checked == false"
            );
            let stray_tid = eng
                .state
                .upcoming_war
                .as_mut()
                .unwrap()
                .remaining_bonus_pool[Faction::France.idx()]
                .pop()
                .unwrap();
            eng.state.pending_bonus_war_tile = Some(PendingWarTileDraw {
                faction: Faction::France,
                is_picked: true,
                tile_idx: stray_tid,
                face_down_pool: Vec::new(),
                forced_theater_idx: None,
                remaining_draws_after: 0,
                return_phase: Phase::ActionRoundSpendAp,
            });
        }
        let ptr_overflow = compute_ai_move_json(h, 1);
        assert!(
            !ptr_overflow.is_null(),
            "compute_ai_move_json(1) must NOT return NULL even if pending_bonus_war_tile overflows all 2/2 theaters!"
        );
        let next_ov = apply_action_json(h, ptr_overflow);
        free_string(ptr_overflow);
        assert!(!next_ov.is_null(), "apply_action_json must cleanly release overflowing pending_bonus_war_tile");
        free_string(next_ov);
        assert!((&*h).state.pending_bonus_war_tile.is_none());

        // 1c. Verify get_last_engine_error returns empty/clean after successful calls and runs 40 more AI steps
        let err_ptr = get_last_engine_error();
        assert!(!err_ptr.is_null());
        let err_str = CStr::from_ptr(err_ptr).to_str().unwrap().to_string();
        free_string(err_ptr);
        assert!(err_str.is_empty(), "Expected clean last error, got: {}", err_str);

        for step_i in 0..40 {
            if (&*h).state.phase == Phase::GameOver {
                break;
            }
            let ptr = if step_i < 3 {
                compute_ai_move_json(h, 1)
            } else {
                compute_ai_move_ms_json(h, 10)
            };
            assert!(
                !ptr.is_null(),
                "compute_ai_move returned NULL during AI turn at step {}!",
                step_i
            );
            let next_ptr = apply_action_json(h, ptr);
            free_string(ptr);
            assert!(!next_ptr.is_null());
            free_string(next_ptr);
        }
        free_game(h);
    }

    // 2. Stress test 10 full AI-vs-AI games across all phases (T1..T6, Wars, Ministries, BWT, TP, Advantages)
    for seed in 1..=10u64 {
        let mut st = GameState::new(&data, seed * 31337);
        for step_i in 0..600 {
            if st.phase == Phase::GameOver {
                break;
            }
            let actor = st
                .pending_bonus_war_tile
                .as_ref()
                .map_or(st.active_player, |p| p.faction);
            let stats = run_ismcts_search(&st, actor, 5, 6, 0.0, seed + step_i, &data);
            let act = stats.best_action.unwrap_or_else(|| {
                panic!(
                    "IS-MCTS returned None! seed={} step={} phase={:?} active={:?} turn={} ar={} pending_bwt={:?}",
                    seed, step_i, st.phase, st.active_player, st.turn, st.action_round, st.pending_bonus_war_tile
                )
            });
            apply_action(&mut st, &data, &act).unwrap_or_else(|e| {
                panic!("apply_action failed on AI move {:?}: {}", act, e);
            });
        }
    }
}

#[test]
fn test_active_ministry_abilities_bank_of_england_once_per_turn_and_reset() {
    use crate::rules::{
        can_activate_ministry_slot, collect_public_action_logs, record_ap_audit_action,
        ApAuditRound,
    };
    use crate::state::ActiveMinistrySlot;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 202608);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    let m8_idx = data
        .ministry_cards
        .iter()
        .find(|m| m.id == "M-8")
        .expect("M-8 Bank of England must exist")
        .idx;
    let m5_idx = data
        .ministry_cards
        .iter()
        .find(|m| m.id == "M-5")
        .expect("M-5 Robert Walpole must exist")
        .idx;

    // Assign Bank of England (M-8, face-down) in Slot 0 and Robert Walpole (M-5, face-down) in Slot 1
    state.tracks_mut(Faction::Britain).active_ministries = [
        Some(ActiveMinistrySlot {
            ministry_idx: m8_idx,
            is_revealed: false,
        }),
        Some(ActiveMinistrySlot {
            ministry_idx: m5_idx,
            is_revealed: false,
        }),
    ];
    state.tracks_mut(Faction::Britain).ministry_used_this_turn = [false, false];
    state.tracks_mut(Faction::Britain).debt = 3;
    state.tracks_mut(Faction::Britain).debt_limit = 6;
    state.phase = Phase::ActionRoundSelectTile;
    state.active_player = Faction::Britain;
    state.action_round = 1;

    // Draft a tile -> enter ActionRoundSpendAp
    let tile_idx = state.available_tiles[0];
    let mut audit_rounds: Vec<ApAuditRound> = Vec::new();
    let before_draft = state.clone();
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx }).unwrap();
    record_ap_audit_action(
        &mut audit_rounds,
        &before_draft,
        &state,
        &Action::DraftInvestmentTile { tile_idx },
        &data,
    );
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSpendAp);

    // 1. Bank of England (slot 0) and Robert Walpole (slot 1) must both expose ActivateMinistry
    assert!(can_activate_ministry_slot(&state, Faction::Britain, 0, &data));
    assert!(can_activate_ministry_slot(&state, Faction::Britain, 1, &data));
    let legal = get_legal_actions(&state, &data);
    assert!(
        legal.contains(&Action::ActivateMinistry { slot_idx: 0 }),
        "Bank of England (M-8) must expose ActivateMinistry in ActionRoundSpendAp"
    );
    assert!(
        legal.contains(&Action::ActivateMinistry { slot_idx: 1 }),
        "Robert Walpole (M-5) must expose ActivateMinistry in ActionRoundSpendAp"
    );

    // 2. Activate Bank of England (M-8): flips face-up, increases Debt Limit 6 -> 7, marks used this turn
    let before_m8 = state.clone();
    apply_action(&mut state, &data, &Action::ActivateMinistry { slot_idx: 0 }).unwrap();
    assert_eq!(
        state.tracks(Faction::Britain).debt_limit,
        7,
        "Bank of England (M-8) printed ability must increase Debt Limit from 6 -> 7"
    );
    assert!(
        state.tracks(Faction::Britain).active_ministries[0]
            .unwrap()
            .is_revealed,
        "Activating Bank of England must reveal it face-up"
    );
    assert!(state.tracks(Faction::Britain).ministry_used_this_turn[0]);

    // Verify Action & Combat Log and AI AP Audit Ledger record the activation cleanly
    let logs = collect_public_action_logs(
        &before_m8,
        &state,
        &Action::ActivateMinistry { slot_idx: 0 },
        &data,
    );
    assert!(
        logs.iter()
            .any(|l| l.contains("Bank of England") && l.contains("Debt Limit +1")),
        "Public log must mention Bank of England Debt Limit +1, got: {:?}",
        logs
    );
    record_ap_audit_action(
        &mut audit_rounds,
        &before_m8,
        &state,
        &Action::ActivateMinistry { slot_idx: 0 },
        &data,
    );
    assert!(
        audit_rounds
            .last()
            .unwrap()
            .steps
            .iter()
            .any(|s| s.action_label.contains("Bank of England") && s.cost_breakdown.contains("6 -> 7")),
        "AI AP Audit Ledger must record Bank of England activation"
    );

    // 3. Cannot activate Bank of England a second time in the same AR or a later AR of the same Turn
    assert!(!can_activate_ministry_slot(&state, Faction::Britain, 0, &data));
    assert!(
        apply_action(&mut state, &data, &Action::ActivateMinistry { slot_idx: 0 }).is_err(),
        "Bank of England must not be usable twice in the same Turn"
    );

    // Also test Robert Walpole (M-5): draws 1 and discards 1 (hand size preserved)
    let hand_before = state.hand_cards(Faction::Britain).len();
    apply_action(&mut state, &data, &Action::ActivateMinistry { slot_idx: 1 }).unwrap();
    assert_eq!(state.hand_cards(Faction::Britain).len(), hand_before);
    assert!(state.tracks(Faction::Britain).ministry_used_this_turn[1]);

    // Advance to AR 3 (same Turn 1): Bank of England must STILL be marked used this turn
    state.action_round = 3;
    assert!(!can_activate_ministry_slot(&state, Faction::Britain, 0, &data));

    // 4. Resolve End-of-Turn Scoring / Reset Phase -> refreshes ministry_used_this_turn[0] for next Turn!
    state.phase = Phase::Scoring;
    apply_action(&mut state, &data, &Action::ResolveScoring).unwrap();
    assert!(
        !state.tracks(Faction::Britain).ministry_used_this_turn[0],
        "Reset Phase (Step 14) must refresh Bank of England once-per-turn usage flag"
    );
    assert!(!state.tracks(Faction::Britain).ministry_used_this_turn[1]);

    // Turn 2 ActionRoundSpendAp: Bank of England is usable again (7 -> 8)!
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    assert!(can_activate_ministry_slot(&state, Faction::Britain, 0, &data));
    apply_action(&mut state, &data, &Action::ActivateMinistry { slot_idx: 0 }).unwrap();
    assert_eq!(state.tracks(Faction::Britain).debt_limit, 8);

    // 5. Verify M-16 Charles Hanbury Williams (-1 DP to unflag FR Prussia/German States/Russia this AR)
    //    and M-17 Merchant Banks (ignores first 2 Debt taken as Economic AP even at Debt Limit)
    let m16_idx = data.ministry_cards.iter().find(|m| m.id == "M-16").unwrap().idx;
    let m17_idx = data.ministry_cards.iter().find(|m| m.id == "M-17").unwrap().idx;
    state.tracks_mut(Faction::Britain).active_ministries = [
        Some(ActiveMinistrySlot {
            ministry_idx: m16_idx,
            is_revealed: false,
        }),
        Some(ActiveMinistrySlot {
            ministry_idx: m17_idx,
            is_revealed: false,
        }),
    ];
    state.tracks_mut(Faction::Britain).ministry_used_this_turn = [false, false];
    let prussia_idx = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&idx| data.spaces[idx].name.starts_with("Prussia") && data.spaces[idx].control_cost >= 2)
        .unwrap();
    state.spaces[prussia_idx].alignment = Alignment::France;
    state.spaces[prussia_idx].conflict_markers = 0;
    let cost_before_m16 = crate::rules::shift_space_cost(&state, Faction::Britain, prussia_idx, &data);
    apply_action(&mut state, &data, &Action::ActivateMinistry { slot_idx: 0 }).unwrap();
    assert!(state.ar_ch_williams_discount);
    let cost_after_m16 = crate::rules::shift_space_cost(&state, Faction::Britain, prussia_idx, &data);
    assert_eq!(
        cost_after_m16,
        cost_before_m16.saturating_sub(1).max(1),
        "M-16 Charles Hanbury Williams must reduce Dip AP cost to unflag FR Prussia space by 1"
    );

    // M-17 Merchant Banks: allow taking Economic AP via TakeDebtForAp even at Debt Limit with 0 Debt added
    let econ_tile = data
        .investment_tiles
        .iter()
        .find(|t| t.economic_ap > 0)
        .unwrap()
        .idx;
    state.selected_tile = Some(econ_tile);
    state.debt_taken_this_ar = 0;
    state.turn_m17_ignored_debt = 0;
    state.tracks_mut(Faction::Britain).debt = 8;
    state.tracks_mut(Faction::Britain).debt_limit = 8;
    let ep_before = state.econ_ap;
    assert!(get_legal_actions(&state, &data).contains(&Action::TakeDebtForAp {
        ap_type: crate::data::ApType::Economic
    }));
    apply_action(
        &mut state,
        &data,
        &Action::TakeDebtForAp {
            ap_type: crate::data::ApType::Economic,
        },
    )
    .unwrap();
    assert_eq!(state.econ_ap, ep_before + 1);
    assert_eq!(
        state.tracks(Faction::Britain).debt,
        8,
        "M-17 Merchant Banks must ignore first 2 Debt taken as Economic AP per Peace turn"
    );
    assert!(state.tracks(Faction::Britain).active_ministries[1].unwrap().is_revealed);
}

#[test]
fn test_rule_5_3_2_separate_major_minor_ap_pools_and_discard() {
    use crate::data::{ApType, SpaceCategory};
    use crate::rules::{
        collect_public_action_logs, record_ap_audit_action, shift_space_cost, ApAuditRound,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 53200);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // Find three unlocked neutral Political spaces (base cost 2) for Britain:
    // mark pol_1a and pol_1b as Conflicted so each costs 1 DP to shift, and leave pol_2 unconflicted (2 DP).
    let mut base2_pol: Vec<usize> = Vec::new();
    for &idx in &data.map_space_indices {
        let sd = &data.spaces[idx];
        if sd.category != SpaceCategory::Political || sd.era_restriction.is_some() {
            continue;
        }
        state.spaces[idx].alignment = Alignment::Neutral;
        if data.spaces[idx].region != crate::data::Region::Europe {
            continue;
        }
        state.spaces[idx].conflict_markers = 0;
        if shift_space_cost(&state, Faction::Britain, idx, &data) == 2 {
            base2_pol.push(idx);
            if base2_pol.len() == 3 {
                break;
            }
        }
    }
    assert_eq!(base2_pol.len(), 3, "Need three unlocked 2-DP Political spaces");
    let pol_1a = base2_pol[0];
    let pol_1b = base2_pol[1];
    let pol_2 = base2_pol[2];
    state.spaces[pol_1a].conflict_markers = 1;
    state.spaces[pol_1b].conflict_markers = 1;
    assert_eq!(shift_space_cost(&state, Faction::Britain, pol_1a, &data), 1);
    assert_eq!(shift_space_cost(&state, Faction::Britain, pol_1b, &data), 1);
    assert_eq!(shift_space_cost(&state, Faction::Britain, pol_2, &data), 2);

    // --- 1. Minor AP (2 DP) CANNOT split across two 1-DP Political spaces ---
    let tile_econ4_dip2 = data
        .investment_tiles
        .iter()
        .find(|t| t.major_action == ApType::Economic && t.minor_action == ApType::Diplomacy && t.diplomacy_ap == 2)
        .expect("Must have Economic / Diplomacy 2 tile")
        .idx;
    state.phase = Phase::ActionRoundSelectTile;
    state.active_player = Faction::Britain;
    state.action_round = 1;
    state.available_tiles = vec![tile_econ4_dip2];

    let mut audit_rounds: Vec<ApAuditRound> = Vec::new();
    let before_draft = state.clone();
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: tile_econ4_dip2 }).unwrap();
    record_ap_audit_action(
        &mut audit_rounds,
        &before_draft,
        &state,
        &Action::DraftInvestmentTile { tile_idx: tile_econ4_dip2 },
        &data,
    );
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    assert_eq!(state.major_ap_type, Some(ApType::Economic));
    assert_eq!(state.major_ap_remaining, 4);
    assert_eq!(state.minor_ap_type, Some(ApType::Diplomacy));
    assert_eq!(state.minor_ap_remaining, 2);
    assert!(!state.minor_ap_used);

    // Spend 1 DP from the 2 DP Minor pool on pol_1a -> remaining 1 DP MUST be immediately discarded!
    let before_minor = state.clone();
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: pol_1a,
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.spaces[pol_1a].alignment, Alignment::Britain);
    assert!(state.minor_ap_used, "Minor pool must be marked used after single expenditure");
    assert_eq!(state.minor_ap_remaining, 0, "Unspent Minor remainder must be discarded");
    assert_eq!(state.dip_ap, 0, "Total Diplomacy AP must be 0 after discarding Minor remainder");
    assert_eq!(state.last_discarded_minor_ap, 1);
    assert_eq!(state.last_discarded_minor_ap_type, Some(ApType::Diplomacy));
    // Major 4 EP pool must remain completely untouched
    assert_eq!(state.major_ap_remaining, 4);
    assert_eq!(state.econ_ap, 4);

    // Verify Action Log and AI AP Audit Ledger both report the Rule 5.3.2 remainder discard
    let logs = collect_public_action_logs(
        &before_minor,
        &state,
        &Action::ShiftSpace { space_idx: pol_1a, ap_type: ApType::Diplomacy },
        &data,
    );
    assert!(
        logs.iter().any(|l| l.contains("Rule 5.3.2") && l.contains("1 unspent Minor DP")),
        "Action Log must record Rule 5.3.2 Minor DP discard, got: {:?}",
        logs
    );
    record_ap_audit_action(
        &mut audit_rounds,
        &before_minor,
        &state,
        &Action::ShiftSpace { space_idx: pol_1a, ap_type: ApType::Diplomacy },
        &data,
    );
    assert!(
        audit_rounds
            .last()
            .unwrap()
            .steps
            .last()
            .unwrap()
            .cost_breakdown
            .contains("Rule 5.3.2: -1 unspent Minor DP discarded"),
        "AI AP Audit Ledger must note discarded Minor remainder"
    );

    // Attempting to shift a 2nd 1-DP space (pol_1b) MUST fail!
    assert!(
        apply_action(
            &mut state,
            &data,
            &Action::ShiftSpace {
                space_idx: pol_1b,
                ap_type: ApType::Diplomacy,
            },
        )
        .is_err(),
        "Cannot split a 2 DP Minor pool across two 1 DP spaces!"
    );

    // --- 2. Major AP (3 DP) splits freely across 2 DP + 1 DP ---
    state.spaces[pol_1a].alignment = Alignment::Neutral;
    state.spaces[pol_1a].conflict_markers = 1;
    state.spaces[pol_2].alignment = Alignment::Neutral;
    state.spaces[pol_2].conflict_markers = 0;
    let tile_dip3_mil2 = data
        .investment_tiles
        .iter()
        .find(|t| t.major_action == ApType::Diplomacy && t.diplomacy_ap == 3)
        .expect("Must have Diplomacy 3 Major tile")
        .idx;
    state.phase = Phase::ActionRoundSelectTile;
    state.available_tiles = vec![tile_dip3_mil2];
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: tile_dip3_mil2 }).unwrap();
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    assert_eq!(state.major_ap_type, Some(ApType::Diplomacy));
    assert_eq!(state.major_ap_remaining, 3);

    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: pol_2,
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.major_ap_remaining, 1);
    assert_eq!(state.dip_ap, 1);

    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: pol_1a,
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    assert_eq!(state.major_ap_remaining, 0);
    assert_eq!(state.dip_ap, 0);
    assert_eq!(state.spaces[pol_2].alignment, Alignment::Britain);
    assert_eq!(state.spaces[pol_1a].alignment, Alignment::Britain);

    // --- 3. Same-type Major + Minor (3 MP + 1 MP) combine for a single 4 MP Squadron build ---
    state.tracks_mut(Faction::Britain).active_ministries = [None, None]; // ensure base 4 MP build cost
    state.tracks_mut(Faction::Britain).unbuilt_squadrons = 3;
    state.tracks_mut(Faction::Britain).navy_box_squadrons = 1;
    state.ar_squadron_cost_discount = 0;
    state.clear_ap_pools();
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 3;
    state.minor_ap_type = Some(ApType::Military);
    state.minor_ap_remaining = 1;
    state.minor_ap_used = false;
    state.sync_ap_totals();
    assert_eq!(state.mil_ap, 4);

    apply_action(&mut state, &data, &Action::ConstructSquadron).unwrap();
    assert_eq!(state.tracks(Faction::Britain).navy_box_squadrons, 2);
    assert_eq!(state.major_ap_remaining, 0);
    assert_eq!(state.minor_ap_remaining, 0);
    assert!(state.minor_ap_used);
    assert_eq!(state.last_discarded_minor_ap, 0);

    // Same-type Major (3 MP) + Minor (2 MP) building 4 MP Squadron discards leftover 1 MP Minor remainder!
    state.clear_ap_pools();
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 3;
    state.minor_ap_type = Some(ApType::Military);
    state.minor_ap_remaining = 2;
    state.minor_ap_used = false;
    state.sync_ap_totals();
    apply_action(&mut state, &data, &Action::ConstructSquadron).unwrap();
    assert_eq!(state.tracks(Faction::Britain).navy_box_squadrons, 3);
    assert_eq!(state.major_ap_remaining, 0);
    assert_eq!(state.minor_ap_remaining, 0);
    assert!(state.minor_ap_used);
    assert_eq!(state.last_discarded_minor_ap, 1);

    // Same-type Major + Minor: Rule 6.1 Debt & Rule 9.1 TP credit Major by default (splittable)
    state.clear_ap_pools();
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 2;
    state.minor_ap_type = Some(ApType::Military);
    state.minor_ap_remaining = 2;
    state.minor_ap_used = false;
    state.sync_ap_totals();
    state.debt_taken_this_ar = 0;
    state.tracks_mut(Faction::Britain).debt = 0;
    state.tracks_mut(Faction::Britain).debt_limit = 6;
    state.tracks_mut(Faction::Britain).treaty_points = 2;

    apply_action(&mut state, &data, &Action::TakeDebtForAp { ap_type: ApType::Military }).unwrap();
    assert_eq!(state.major_ap_remaining, 3, "Debt into same-type Major+Minor must credit Major");
    assert_eq!(state.minor_ap_remaining, 2);

    apply_action(&mut state, &data, &Action::SpendTreatyPointForAp { ap_type: ApType::Military }).unwrap();
    assert_eq!(state.major_ap_remaining, 4, "TP into same-type Major+Minor must credit Major");
    assert_eq!(state.minor_ap_remaining, 2);
}

#[test]
fn test_silk_ai_no_waste_and_advantage_discount_logging() {
    use crate::ai::heuristic::score_action_prior;
    use crate::data::{ApType, Region, SpaceCategory};
    use crate::rules::{
        capture_ar_start_snapshot, collect_public_action_logs, has_valid_market_connection,
        record_ap_audit_action, shift_space_cost, ApAuditRound,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 884422);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    let silk_idx = *data.advantage_by_name.get("Silk").expect("Silk Advantage must exist");
    state.advantages[silk_idx].owner = Some(Faction::France);
    state.advantages[silk_idx].is_face_up = true;
    state.advantages[silk_idx].acquired_this_turn = false;
    state.advantages[silk_idx].is_exhausted = false;

    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::France;
    state.action_round = 1;
    state.clear_ap_pools();

    // 1. With 0 Econ AP, heuristic MUST score activating Silk strongly negative (below EndActionRound)
    let silk_act = Action::ActivateAdvantage { advantage_idx: silk_idx };
    let score_no_ap = score_action_prior(&state, &silk_act, Faction::France, &data);
    let end_score = score_action_prior(&state, &Action::EndActionRound, Faction::France, &data);
    assert!(
        score_no_ap < 0.0 && score_no_ap < end_score,
        "Activating Silk with 0 EP must score strongly negative (got {}, end={})",
        score_no_ap,
        end_score
    );

    // 2. With 2 EP, but NO British Markets in India, heuristic MUST STILL score Silk negative!
    for &idx in &data.map_space_indices {
        if data.spaces[idx].region == Region::India && data.spaces[idx].category == SpaceCategory::Market {
            state.spaces[idx].alignment = Alignment::Neutral;
        }
    }
    state.major_ap_type = Some(ApType::Economic);
    state.major_ap_remaining = 2;
    state.sync_ap_totals();
    capture_ar_start_snapshot(&mut state, &data);
    let score_no_target = score_action_prior(&state, &silk_act, Faction::France, &data);
    assert!(
        score_no_target < 0.0,
        "Activating Silk with no British Market in India must score negative, got {}",
        score_no_target
    );

    // 3. Place an un-isolated British Market in India (cost >= 2 EP) connected to a French anchor,
    //    with 1 EP remaining -> Silk reduces cost 2 -> 1 EP so France can unflag it now!
    let is_supply_cat = |c: SpaceCategory| {
        matches!(c, SpaceCategory::Territory | SpaceCategory::Fort | SpaceCategory::Naval)
    };
    let target_india_market = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&idx| {
            let sd = &data.spaces[idx];
            sd.region == Region::India
                && sd.category == SpaceCategory::Market
                && sd.control_cost >= 2
                && sd.era_restriction.is_none()
                && sd.adjacent.iter().filter(|&&nb| is_supply_cat(data.spaces[nb].category)).count() >= 2
        })
        .expect("Need a >=2-cost India Market with at least 2 Territory/Fort/Naval supply neighbors");
    let anchor_fr = data.spaces[target_india_market]
        .adjacent
        .iter()
        .copied()
        .find(|&nb| is_supply_cat(data.spaces[nb].category))
        .expect("Need Territory/Fort/Naval adjacent supply anchor for France");
    let supply_br = data.spaces[target_india_market]
        .adjacent
        .iter()
        .copied()
        .find(|&nb| nb != anchor_fr && is_supply_cat(data.spaces[nb].category));

    // Ensure British Market is NOT isolated (give Britain a Territory/Fort or Naval anchor if available, or protect it)
    state.spaces[target_india_market].alignment = Alignment::Britain;
    state.spaces[target_india_market].conflict_markers = 0;
    if data.spaces[anchor_fr].category == SpaceCategory::Naval {
        state.spaces[anchor_fr].squadron = Some(Faction::France);
    } else {
        state.spaces[anchor_fr].alignment = Alignment::France;
        state.spaces[anchor_fr].fort_damaged = false;
        state.spaces[anchor_fr].conflict_markers = 0;
    }
    if let Some(br_nb) = supply_br {
        if data.spaces[br_nb].category == SpaceCategory::Naval {
            state.spaces[br_nb].squadron = Some(Faction::Britain);
        } else {
            state.spaces[br_nb].alignment = Alignment::Britain;
            state.spaces[br_nb].fort_damaged = false;
            state.spaces[br_nb].conflict_markers = 0;
        }
    }
    capture_ar_start_snapshot(&mut state, &data);
    assert!(has_valid_market_connection(&state, Faction::France, target_india_market, &data));
    let cost_before = shift_space_cost(&state, Faction::France, target_india_market, &data);
    assert!(cost_before >= 2, "Expected India Market cost >= 2 before Silk, got {}", cost_before);

    state.major_ap_remaining = cost_before - 1;
    state.sync_ap_totals();

    // Now Silk makes the Indian Market affordable -> heuristic MUST score Silk strongly positive!
    let score_usable = score_action_prior(&state, &silk_act, Faction::France, &data);
    assert!(
        score_usable > 4.0,
        "Activating Silk with a valid India target and matching EP must score strongly positive, got {}",
        score_usable
    );

    // 4. Activate Silk and unflag the Indian Market -> verify BOTH Action Log & AI AP Audit Ledger!
    let mut audit_rounds: Vec<ApAuditRound> = vec![ApAuditRound {
        turn: state.turn,
        action_round: state.action_round,
        faction: Faction::France,
        tile_summary: "Economic".into(),
        accrued_summary: "Major: EP".into(),
        start_dip: 0,
        start_mil: 0,
        start_econ: state.econ_ap,
        steps: Vec::new(),
    }];

    let before_silk = state.clone();
    apply_action(&mut state, &data, &silk_act).unwrap();
    let silk_logs = collect_public_action_logs(&before_silk, &state, &silk_act, &data);
    assert!(
        silk_logs
            .iter()
            .any(|l| l.contains("France activates Silk") && l.contains("-1 EP to unflag in India")),
        "Expected Silk activation log, got: {:?}",
        silk_logs
    );
    record_ap_audit_action(&mut audit_rounds, &before_silk, &state, &silk_act, &data);

    let shift_act = Action::ShiftSpace {
        space_idx: target_india_market,
        ap_type: ApType::Economic,
    };
    let before_shift = state.clone();
    let target_name = data.spaces[target_india_market].name.clone();
    apply_action(&mut state, &data, &shift_act).unwrap();
    assert_eq!(state.spaces[target_india_market].alignment, Alignment::Neutral);

    let shift_logs = collect_public_action_logs(&before_shift, &state, &shift_act, &data);
    assert!(
        shift_logs
            .iter()
            .any(|l| l.contains("France unflags") && l.contains(&target_name) && l.contains("via Silk")),
        "Expected unflag log naming '{}' and 'via Silk', got: {:?}",
        target_name,
        shift_logs
    );

    record_ap_audit_action(&mut audit_rounds, &before_shift, &state, &shift_act, &data);
    let last_step = audit_rounds[0].steps.last().unwrap();
    assert!(
        last_step.action_label.contains(&target_name) && last_step.cost_breakdown.contains("via Silk"),
        "Expected AI AP Audit Ledger step naming '{}' and 'via Silk', got label='{}', breakdown='{}'",
        target_name,
        last_step.action_label,
        last_step.cost_breakdown
    );
}

#[test]
fn test_interactive_war_resolution_rule_7_2_1_hudson_bay_and_exact_vp_swing() {
    use crate::rules::{collect_public_action_logs, conquest_cp_cost, eligible_conquest_targets};
    use crate::state::WarResolutionStep;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 9091);
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
        sp.conflict_source = None;
    }

    state.turn = 1;
    state.vp = 15;
    state.pending_war = Some(WarCode::Wss);
    state.phase = Phase::WarResolution;

    let br_plus1 = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::Britain && t.strength == 1).unwrap().idx;
    let fr_plus1 = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::France && t.strength == 1).unwrap().idx;
    let fr_plus3 = data.war_tiles.iter().find(|t| !t.is_basic && t.faction == Faction::France && t.war_code == Some(WarCode::Wss) && t.strength == 3).unwrap().idx;
    let fr_plus2 = data.war_tiles.iter().find(|t| !t.is_basic && t.faction == Faction::France && t.war_code == Some(WarCode::Wss) && t.strength == 2).unwrap().idx;

    if let Some(uw) = &mut state.upcoming_war {
        for i in 0..4 {
            uw.theaters[i].britain_tiles = vec![br_plus1];
            uw.theaters[i].britain_tile_count = 1;
            uw.theaters[i].france_tiles = vec![fr_plus1];
            uw.theaters[i].france_tile_count = 1;
        }
        // WSS2 (Spain): France wins by 3 -> -1 VP (toward France) + 1 CP
        uw.theaters[1].france_tiles = vec![fr_plus1, fr_plus3];
        uw.theaters[1].france_tile_count = 2;
        // WSS3 (Queen Anne's War): France wins by 2 -> -1 VP (toward France)
        uw.theaters[2].france_tiles = vec![fr_plus1, fr_plus2];
        uw.theaters[2].france_tile_count = 2;
        // WSS4 (Jacobite Rebellion): France wins by 5 (+1 basic +3 +2 = 6 vs BR 1 -> margin 5!) -> -4 VP
        // Wait: Dutch Republic (Space_039) gives BR +1 in WSS4 too -> BR=2, FR=1+3+2=6 -> margin 4 -> -2 VP!
        // Let's also give France Ireland (Space_033, +1) & Scotland (Space_032, +1) -> FR=8 vs BR=2 -> margin 6 -> -4 VP!
        uw.theaters[3].france_tiles = vec![fr_plus1, fr_plus3, fr_plus2];
        uw.theaters[3].france_tile_count = 3;
    }

    // WSS1 (Central Europe): Britain controls 3 Alliances -> BR +4 vs FR +1 -> margin +3 -> BR +2 VP, +1 CP!
    for sid in ["Space_031", "Space_039", "Space_046"] {
        state.spaces[data.space_idx(sid).unwrap()].alignment = Alignment::Britain;
    }
    // WSS4 bonus spaces for France so FR wins WSS4 by 6 -> -4 VP
    for sid in ["Space_032", "Space_033"] {
        state.spaces[data.space_idx(sid).unwrap()].alignment = Alignment::France;
    }

    // Set up Hudson Bay (Space_001, no dashed Conquest Lines, unflagged -> 1 CP)
    // and Gibraltar (Space_056, enemy-flagged France -> 2 CP!)
    let hudson = data.space_idx("Space_001").unwrap();
    let gibraltar = data.space_idx("Space_056").unwrap();
    state.spaces[hudson].alignment = Alignment::Neutral;
    state.spaces[gibraltar].alignment = Alignment::France;

    // Verify Rule 7.2.1 CP costs before resolving
    assert_eq!(
        conquest_cp_cost(&state, Faction::Britain, hudson, &data),
        Some(1),
        "Unflagged Hudson Bay (no Conquest Lines) must cost 1 CP"
    );
    assert_eq!(
        conquest_cp_cost(&state, Faction::Britain, gibraltar, &data),
        Some(2),
        "Enemy-flagged French Gibraltar must cost 2 CP per Rule 7.2.1"
    );

    let mut all_logs: Vec<String> = Vec::new();
    let step_and_log = |st: &mut GameState, act: &Action, logs: &mut Vec<String>| {
        let before = st.clone();
        apply_action(st, &data, act).unwrap();
        logs.extend(collect_public_action_logs(&before, st, act, &data));
    };

    // 1. Begin interactive War Resolution -> resolves WSS1 ONLY and pauses in SpendingConquestPoints!
    assert_eq!(get_legal_actions(&state, &data), vec![Action::ResolveNextWarTheater]);
    step_and_log(&mut state, &Action::ResolveNextWarTheater, &mut all_logs);

    let awr = state.active_war_resolution.as_ref().expect("ActiveWarResolution should be active");
    assert_eq!(awr.current_theater_idx, 0);
    assert_eq!(awr.phase_step, WarResolutionStep::SpendingConquestPoints);
    assert_eq!(awr.conquest_winner, Some(Faction::Britain));
    assert_eq!(awr.conquest_cp_remaining, 1);
    assert!(!awr.theaters[1].is_resolved, "WSS2 (Spain) must NOT resolve before WSS1 CP spending completes!");
    assert_eq!(state.vp, 13, "After WSS1 (+2 BR), VP should move 15 -> 13 toward Britain's 0");

    // Verify Hudson Bay IS eligible for 1 CP while enemy Gibraltar (2 CP) is NOT affordable with 1 CP!
    let targets = eligible_conquest_targets(&state, Faction::Britain, 1, "WSS1", &data);
    assert!(
        targets.contains(&(hudson, 1)),
        "Hudson Bay (Space_001) must be eligible for 1 CP immediately after WSS1: {:?}",
        targets
    );
    assert!(
        !targets.iter().any(|&(idx, _)| idx == gibraltar),
        "Enemy-flagged Gibraltar (2 CP) must NOT be affordable with only 1 CP!"
    );
    let legal_cp = get_legal_actions(&state, &data);
    assert!(legal_cp.contains(&Action::SpendWarConquestPoint { space_idx: hudson }));

    // 2. Britain spends 1 CP on Hudson Bay IMMEDIATELY before WSS2 resolves!
    step_and_log(&mut state, &Action::SpendWarConquestPoint { space_idx: hudson }, &mut all_logs);
    assert_eq!(state.spaces[hudson].alignment, Alignment::Britain, "Hudson Bay must be flagged by Britain");
    let awr_after_cp = state.active_war_resolution.as_ref().unwrap();
    assert_eq!(awr_after_cp.phase_step, WarResolutionStep::ShowingTheaterResult);
    assert!(!awr_after_cp.theaters[1].is_resolved, "WSS2 still waits for AdvanceWarTheater");

    // 3. Advance through WSS2 -> WSS3 -> WSS4 -> Finish War
    // WSS2: France wins (-1 VP -> VP 16) + 1 CP -> finish France CP -> advance
    step_and_log(&mut state, &Action::AdvanceWarTheater, &mut all_logs);
    if state.active_war_resolution.as_ref().map(|a| a.phase_step) == Some(WarResolutionStep::SpendingConquestPoints) {
        step_and_log(&mut state, &Action::FinishWarConquest, &mut all_logs);
    }
    // WSS3: France wins (-1 VP -> VP 15)
    step_and_log(&mut state, &Action::AdvanceWarTheater, &mut all_logs);
    if state.active_war_resolution.as_ref().map(|a| a.phase_step) == Some(WarResolutionStep::SpendingConquestPoints) {
        step_and_log(&mut state, &Action::FinishWarConquest, &mut all_logs);
    }
    // WSS4: France wins (-4 VP -> VP 11)
    step_and_log(&mut state, &Action::AdvanceWarTheater, &mut all_logs);
    assert_eq!(
        state.active_war_resolution.as_ref().map(|a| a.phase_step),
        Some(WarResolutionStep::WarSummary)
    );
    // Final AdvanceWarTheater closes WSS and advances to Turn 2 Setup!
    step_and_log(&mut state, &Action::AdvanceWarTheater, &mut all_logs);

    assert_eq!(state.phase, Phase::TurnSetup);
    assert_eq!(state.turn, 2);
    // Net VP: 15 - 2 (WSS1 BR) + 1 (WSS2 FR) + 1 (WSS3 FR) + 4 (WSS4 FR) = 19 -> exact net swing = +4 (toward France)!
    assert_eq!(state.vp, 19);
    assert_eq!(state.last_war_vp_swing, 4, "last_war_vp_swing must equal exact signed net change (19 - 15 = +4)");

    // Verify per-Theater log lines, Hudson Bay conquest log, and exact signed VP swing summary
    assert!(
        all_logs.iter().any(|l| l.contains("Theater 1 [Central Europe]") && l.contains("Britain wins by 3")),
        "Missing Theater 1 breakdown log: {:?}",
        all_logs
    );
    assert!(
        all_logs.iter().any(|l| l.contains("Britain spends 1 CP in Central Europe: flags Hudson Bay")),
        "Missing Hudson Bay conquest log: {:?}",
        all_logs
    );
    assert!(
        all_logs.iter().any(|l| l.contains("WSS complete — VP: 15 → 19 (+4)")),
        "Missing exact signed VP swing summary log: {:?}",
        all_logs
    );
}

#[test]
fn test_territories_typed_as_territory_and_blocked_from_peace_ap() {
    use crate::data::{ApType, SpaceSubCategory, SpaceType};

    let data = load_repo_data();

    // 1. Verify the 6 key Territories (plus all 18 Territories) are typed SpaceType::Territory (NOT Fort)
    let named_territories = [
        ("Space_001", "Hudson Bay"),
        ("Space_017", "Acadia"),
        ("Space_056", "Gibraltar"),
        ("Space_059", "Minorca"),
        ("Space_063", "Asiento"),
        ("Space_065", "San Agustin"),
    ];
    for (sid, label) in named_territories {
        let idx = data.space_idx(sid).expect(label);
        let sd = &data.spaces[idx];
        assert_eq!(
            sd.category,
            SpaceType::Territory,
            "{} ({}) must be SpaceType::Territory, got {:?}",
            label,
            sid,
            sd.category
        );
        assert_eq!(sd.sub_category, SpaceSubCategory::Territory);
    }

    let territory_count = data
        .spaces
        .iter()
        .filter(|s| s.category == SpaceType::Territory)
        .count();
    let fort_count = data
        .spaces
        .iter()
        .filter(|s| s.category == SpaceType::Fort)
        .count();
    assert_eq!(territory_count, 18, "Expected 18 Territory spaces in data/spaces.json");
    assert_eq!(fort_count, 6, "Expected 6 actual Fort spaces in data/spaces.json");

    // 2. Verify true Forts remain SpaceType::Fort
    for sid in ["Space_008", "Space_010", "Space_011", "Space_023", "Space_104", "Space_108"] {
        let idx = data.space_idx(sid).unwrap();
        assert_eq!(data.spaces[idx].category, SpaceType::Fort);
        assert_eq!(data.spaces[idx].sub_category, SpaceSubCategory::Fort);
    }

    // 3. Verify Territories CANNOT be flagged or built with Peace Turn AP (even with abundant DP/EP/MP)
    let mut state = GameState::new(&data, 9192);
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    state.action_round = 1;
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 6;
    state.bonus_diplomacy = 6;
    state.bonus_economic = 6;
    state.bonus_military = 6;
    state.sync_ap_totals();

    let legal = get_legal_actions(&state, &data);
    for (sid, label) in named_territories {
        let idx = data.space_idx(sid).unwrap();
        state.spaces[idx].alignment = Alignment::Neutral;

        assert!(
            !legal.iter().any(|a| matches!(
                a,
                Action::ShiftSpace { space_idx, .. } | Action::BuildOrRepairFort { space_idx }
                if *space_idx == idx
            )),
            "Territory {} ({}) must never expose Peace Turn ShiftSpace or BuildOrRepairFort legal action",
            label,
            sid
        );

        for ap_type in [ApType::Diplomacy, ApType::Economic, ApType::Military] {
            assert!(
                apply_action(&mut state, &data, &Action::ShiftSpace { space_idx: idx, ap_type }).is_err(),
                "ShiftSpace({:?}) on Territory {} must be rejected",
                ap_type,
                label
            );
        }
        assert!(
            apply_action(&mut state, &data, &Action::BuildOrRepairFort { space_idx: idx }).is_err(),
            "BuildOrRepairFort on Territory {} must be rejected",
            label
        );
    }
}

#[test]
fn test_wss1_san_agustin_additional_territory_and_wss2_squadron_casualty_choice() {
    use crate::data::WarTileBonusEffect;
    use crate::rules::{
        collect_public_action_logs, eligible_conquest_targets, is_additional_territory_for_theater,
    };
    use crate::state::WarResolutionStep;

    let data = load_repo_data();

    // 1. Verify zero UTF-8 mojibake artifacts in War Tile names & Space names
    for wt in &data.war_tiles {
        assert!(
            !wt.name.contains('\u{00C2}') && !wt.name.contains('\u{00C3}'),
            "War Tile '{}' contains mojibake encoding artifact!",
            wt.name
        );
    }
    for sp in &data.spaces {
        assert!(
            !sp.name.contains('\u{00C2}') && !sp.name.contains('\u{00C3}'),
            "Space '{}' contains mojibake encoding artifact!",
            sp.name
        );
    }

    // 2. Verify all 7 official 2nd Printing Additional Territories theater blocks
    assert!(is_additional_territory_for_theater("WSS1", "Space_065")); // San Agustín
    assert!(is_additional_territory_for_theater("WSS1", "Space_063")); // Asiento
    assert!(is_additional_territory_for_theater("WSS1", "Space_001")); // Hudson Bay
    assert!(is_additional_territory_for_theater("WSS1", "Space_017")); // Acadia
    assert!(is_additional_territory_for_theater("WSS2", "Space_065"));
    assert!(is_additional_territory_for_theater("WSS2", "Space_063"));
    assert!(is_additional_territory_for_theater("WAS1", "Space_065"));
    assert!(is_additional_territory_for_theater("WAS2", "Space_065"));
    assert!(is_additional_territory_for_theater("7YW3", "Space_056")); // Gibraltar
    assert!(is_additional_territory_for_theater("7YW3", "Space_059")); // Minorca
    assert!(is_additional_territory_for_theater("AWI1", "Space_065"));
    assert!(is_additional_territory_for_theater("AWI3", "Space_001"));
    assert!(is_additional_territory_for_theater("AWI3", "Space_017"));

    // 3. Build WSS state:
    //    - WSS1: Britain wins by +3 (+2 VP, +1 CP) while San Agustín (Space_065) is Spanish and St. Domingue is French
    //    - WSS2 (Spain): France plays a DamageFortOrReturnSquadron War Tile while Britain has Squadrons in BOTH Biscay & Balearic!
    let mut state = GameState::new(&data, 9393);
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
        sp.conflict_source = None;
    }
    state.turn = 1;
    state.vp = 15;
    state.pending_war = Some(WarCode::Wss);
    state.phase = Phase::WarResolution;

    let carolinas = data.space_idx("Space_062").unwrap();
    let san_agustin = data.space_idx("Space_065").unwrap();
    let st_domingue = data.space_idx("Space_079").unwrap();
    let biscay = data.space_idx("Space_044").unwrap();
    let balearic = data.space_idx("Space_045").unwrap();

    // Per Turn 1 setup & Rule 7.2.1.2: Britain controls Carolinas (connected to San Agustín via Conquest Line)
    state.spaces[carolinas].alignment = Alignment::Britain;
    state.spaces[san_agustin].alignment = Alignment::Spain;
    state.spaces[st_domingue].alignment = Alignment::France;
    state.spaces[biscay].squadron = Some(Faction::Britain);
    state.spaces[balearic].squadron = Some(Faction::Britain);
    let navy_before = state.tracks(Faction::Britain).navy_box_squadrons;

    // Give Britain 3 Alliances in WSS1 so Britain wins WSS1 by +3 (+1 CP)
    for sid in ["Space_031", "Space_039", "Space_046"] {
        state.spaces[data.space_idx(sid).unwrap()].alignment = Alignment::Britain;
    }

    let br_plus1 = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::Britain && t.strength == 1).unwrap().idx;
    let fr_plus1 = data.war_tiles.iter().find(|t| t.is_basic && t.faction == Faction::France && t.strength == 1).unwrap().idx;
    let fr_ff = data
        .war_tiles
        .iter()
        .find(|t| t.faction == Faction::France && t.bonus_effect == WarTileBonusEffect::DamageFortOrReturnSquadron)
        .unwrap()
        .idx;

    if let Some(uw) = &mut state.upcoming_war {
        for i in 0..4 {
            uw.theaters[i].britain_tiles = vec![br_plus1];
            uw.theaters[i].britain_tile_count = 1;
            uw.theaters[i].france_tiles = vec![fr_plus1];
            uw.theaters[i].france_tile_count = 1;
        }
        // WSS2 (Spain): France has DamageFortOrReturnSquadron War Tile!
        uw.theaters[1].france_tiles = vec![fr_ff];
        uw.theaters[1].france_tile_count = 1;
    }

    // Step 1: Resolve WSS1 -> verify San Agustín (Space_065) IS eligible for 1 CP despite dashed=[St. Domingue]
    apply_action(&mut state, &data, &Action::ResolveNextWarTheater).unwrap();
    let targets = eligible_conquest_targets(&state, Faction::Britain, 1, "WSS1", &data);
    assert!(
        targets.contains(&(san_agustin, 1)),
        "San Agustín (Space_065) must be eligible for 1 CP in WSS1 as an Additional Territory: {:?}",
        targets
    );
    let legal_wss1 = get_legal_actions(&state, &data);
    assert!(legal_wss1.contains(&Action::SpendWarConquestPoint { space_idx: san_agustin }));

    // Flag San Agustín for 1 CP
    apply_action(&mut state, &data, &Action::SpendWarConquestPoint { space_idx: san_agustin }).unwrap();
    assert_eq!(state.spaces[san_agustin].alignment, Alignment::Britain);

    // Step 2: Advance to WSS2 (Spain) -> MUST pause in SelectingWarTileCasualty for Britain to choose Biscay vs Balearic!
    apply_action(&mut state, &data, &Action::AdvanceWarTheater).unwrap();
    let awr = state.active_war_resolution.as_ref().unwrap();
    assert_eq!(awr.current_theater_idx, 1);
    assert_eq!(
        awr.phase_step,
        WarResolutionStep::SelectingWarTileCasualty,
        "WSS2 must pause for Britain to choose which Squadron to retire when both Biscay and Balearic are deployed!"
    );
    assert_eq!(state.active_player, Faction::Britain);
    // Neither Squadron may be auto-retired yet!
    assert_eq!(state.spaces[biscay].squadron, Some(Faction::Britain));
    assert_eq!(state.spaces[balearic].squadron, Some(Faction::Britain));

    let legal_cas = get_legal_actions(&state, &data);
    assert!(legal_cas.contains(&Action::SelectWarTileCasualty { space_idx: biscay }));
    assert!(legal_cas.contains(&Action::SelectWarTileCasualty { space_idx: balearic }));

    // Britain chooses to retire Balearic (keeping Biscay!)
    let before_cas = state.clone();
    let choose_balearic = Action::SelectWarTileCasualty { space_idx: balearic };
    apply_action(&mut state, &data, &choose_balearic).unwrap();
    let cas_logs = collect_public_action_logs(&before_cas, &state, &choose_balearic, &data);

    assert_eq!(state.spaces[balearic].squadron, None, "Chosen Balearic Squadron must retire");
    assert_eq!(state.spaces[biscay].squadron, Some(Faction::Britain), "Unchosen Biscay Squadron must remain deployed");
    assert_eq!(state.tracks(Faction::Britain).navy_box_squadrons, navy_before + 1);
    assert!(
        cas_logs.iter().any(|l| l.contains("Britain retires Squadron from Balearic")),
        "Expected casualty choice log naming Balearic, got: {:?}",
        cas_logs
    );
    // After casualty choice completes, WSS2 seamlessly transitions to CP spending (Britain won Spain with 2 Squadrons!) or ShowingTheaterResult
    let next_step = state.active_war_resolution.as_ref().unwrap().phase_step;
    assert!(
        matches!(
            next_step,
            WarResolutionStep::SpendingConquestPoints | WarResolutionStep::ShowingTheaterResult
        ),
        "Expected transition to CP spending or ShowingTheaterResult, got {:?}",
        next_step
    );
}

#[test]
fn test_rule_7_2_1_2_conquest_lines_and_rule_7_1_3_bonus_strength_all_five_mechanics() {
    use crate::rules::{
        can_conquer_space_via_cp_in_theater, compute_theater_bonus_strength_detailed,
        eligible_conquest_targets,
    };
    use crate::state::ActiveMinistrySlot;

    let data = load_repo_data();
    let mut state = GameState::new(&data, 9494);
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
        sp.conflict_source = None;
    }

    // --- PART A: Rule 7.2.1.2 Strict Conquest Line Connectivity on San Agustín (Space_065) ---
    let carolinas = data.space_idx("Space_062").unwrap();
    let san_agustin = data.space_idx("Space_065").unwrap();
    let st_domingue = data.space_idx("Space_079").unwrap();
    let hudson = data.space_idx("Space_001").unwrap();
    let asiento = data.space_idx("Space_063").unwrap();

    assert!(
        data.spaces[san_agustin].dashed.contains(&carolinas)
            && data.spaces[san_agustin].dashed.contains(&st_domingue),
        "San Agustín (Space_065) must have Conquest Lines to BOTH Carolinas (Space_062) and St. Domingue (Space_079)"
    );
    assert!(
        data.spaces[carolinas].dashed.contains(&san_agustin),
        "Carolinas (Space_062) must have reciprocal Conquest Line to San Agustín (Space_065)"
    );

    state.spaces[san_agustin].alignment = Alignment::Spain;
    state.spaces[carolinas].alignment = Alignment::Neutral;
    state.spaces[st_domingue].alignment = Alignment::France;

    // 1. Owning ZERO connected spaces -> San Agustín is BLOCKED under Rule 7.2.1.2!
    assert!(
        !can_conquer_space_via_cp_in_theater(&state, Faction::Britain, san_agustin, "WSS1", &data),
        "Britain owning neither Carolinas nor St. Domingue must be BLOCKED from conquering San Agustín"
    );
    assert!(
        !eligible_conquest_targets(&state, Faction::Britain, 2, "WSS1", &data)
            .iter()
            .any(|&(idx, _)| idx == san_agustin)
    );
    // Isolated Territories with zero Conquest Lines (Hudson Bay, Asiento) ARE directly eligible!
    assert!(can_conquer_space_via_cp_in_theater(&state, Faction::Britain, hudson, "WSS1", &data));
    assert!(can_conquer_space_via_cp_in_theater(&state, Faction::Britain, asiento, "WSS1", &data));

    // 2. Owning un-conflicted Carolinas -> enables San Agustín (1 CP for Spanish, 2 CP for French)!
    state.spaces[carolinas].alignment = Alignment::Britain;
    assert!(can_conquer_space_via_cp_in_theater(&state, Faction::Britain, san_agustin, "WSS1", &data));
    assert!(eligible_conquest_targets(&state, Faction::Britain, 1, "WSS1", &data).contains(&(san_agustin, 1)));

    // 3. Conflict marker on Carolinas blocks the Conquest Line!
    state.spaces[carolinas].conflict_markers = 1;
    assert!(
        !can_conquer_space_via_cp_in_theater(&state, Faction::Britain, san_agustin, "WSS1", &data),
        "Conflicted Carolinas must NOT satisfy Rule 7.2.1.2 Conquest Line connectivity"
    );
    state.spaces[carolinas].conflict_markers = 0;

    // 4. St. Domingue also connects to San Agustín (France owning St. Domingue can conquer San Agustín)
    assert!(can_conquer_space_via_cp_in_theater(&state, Faction::France, san_agustin, "WSS1", &data));

    // --- PART B: All 5 Rule 7.1.3 Bonus Strength Mechanics ---

    // 1. Alliances (+1 per listed Alliance space; 0 for Prestige-only spaces)
    let austria_ally = data.space_idx("Space_049").unwrap(); // Austria (Alliance 2)
    let austria_prest = data.space_idx("Space_050").unwrap(); // Austria (Prestige Top)
    let savoy = data.space_idx("Space_055").unwrap(); // Savoy (Alliance)
    state.spaces[austria_ally].alignment = Alignment::Britain;
    state.spaces[austria_prest].alignment = Alignment::Britain; // Must NOT count!
    state.spaces[savoy].alignment = Alignment::France;
    let bd_wss1 = compute_theater_bonus_strength_detailed(&state, WarCode::Wss, 0, "WSS1", &data);
    assert_eq!(bd_wss1.britain_alliances, 1, "Only Austria Alliance counts (+1), NOT Austria Prestige");
    assert_eq!(bd_wss1.france_alliances, 1, "Savoy Alliance counts (+1)");
    assert!(bd_wss1.britain_lines.iter().any(|l| l.contains("Alliances +1")));

    // 2. Ministry Card Keywords (+1 per matching Ministry, revealing ALL matching face-down cards)
    let gov_mins: Vec<usize> = data
        .ministry_cards
        .iter()
        .filter(|m| {
            m.faction == Faction::Britain
                && m.keywords.iter().any(|k| k.eq_ignore_ascii_case("Governance"))
        })
        .map(|m| m.idx)
        .collect();
    assert!(gov_mins.len() >= 2, "Britain should have >= 2 Governance Ministries");
    state.tracks_mut(Faction::Britain).active_ministries = [
        Some(ActiveMinistrySlot { ministry_idx: gov_mins[0], is_revealed: false }),
        Some(ActiveMinistrySlot { ministry_idx: gov_mins[1], is_revealed: false }),
    ];
    let bd_wss2 = compute_theater_bonus_strength_detailed(&state, WarCode::Wss, 1, "WSS2", &data);
    assert_eq!(bd_wss2.britain_keywords, 2, "Both Governance Ministries must grant +1 each (+2 total)");
    assert!(bd_wss2.britain_lines.iter().any(|l| l.contains("Ministry Governance +2")));
    // Verify reveal_keyword_ministry flips BOTH face-down Governance cards face-up!
    assert!(state.reveal_keyword_ministry(Faction::Britain, "Governance", &data));
    assert!(state.tracks(Faction::Britain).active_ministries[0].unwrap().is_revealed);
    assert!(state.tracks(Faction::Britain).active_ministries[1].unwrap().is_revealed);

    // 3. Conflict Markers (+1 to the OPPONENT of the flagged space's controller in Theater Region(s))
    let ireland_p = data.space_idx("Space_036").unwrap(); // Europe space
    let scotland_p = data.space_idx("Space_033").unwrap(); // Europe space
    let prussia_p = data.space_idx("Space_038").unwrap(); // Neutral Europe space
    state.spaces[ireland_p].alignment = Alignment::France;
    state.spaces[ireland_p].conflict_markers = 1; // +1 to Britain!
    state.spaces[scotland_p].alignment = Alignment::Britain;
    state.spaces[scotland_p].conflict_markers = 2; // +2 to France!
    state.spaces[prussia_p].alignment = Alignment::Neutral;
    state.spaces[prussia_p].conflict_markers = 1; // Unflagged -> +0!
    let bd_wss4 = compute_theater_bonus_strength_detailed(&state, WarCode::Wss, 3, "WSS4", &data);
    assert_eq!(bd_wss4.britain_conflicts, 1, "Conflict on French Europe space grants +1 to Britain");
    assert_eq!(bd_wss4.france_conflicts, 2, "2 Conflicts on British Europe space grant +2 to France");
    assert!(bd_wss4.britain_lines.iter().any(|l| l.contains("Conflict Markers +1")));
    assert!(bd_wss4.france_lines.iter().any(|l| l.contains("Conflict Markers +2")));

    // 4. Multi-Region Squadrons (7YW1 Atlantic Dominance = Caribbean + Europe + North America, NOT India!)
    let cabot = data.space_idx("Space_009").unwrap();     // North America Naval
    let biscay = data.space_idx("Space_044").unwrap();    // Europe Naval
    let bahamas = data.space_idx("Space_070").unwrap();   // Caribbean Naval
    let hooghly = data.space_idx("Space_095").unwrap();   // India Naval (NOT in 7YW1!)
    state.spaces[cabot].squadron = Some(Faction::Britain);
    state.spaces[biscay].squadron = Some(Faction::Britain);
    state.spaces[bahamas].squadron = Some(Faction::Britain);
    state.spaces[hooghly].squadron = Some(Faction::Britain);
    let bd_7yw1 = compute_theater_bonus_strength_detailed(&state, WarCode::SevenYears, 0, "7YW1", &data);
    assert_eq!(bd_7yw1.britain_squadrons, 3, "7YW1 must count Squadrons in NA + Europe + Caribbean (3), excluding India");
    assert!(bd_7yw1.britain_lines.iter().any(|l| l.contains("Squadrons +3")));

    // 5. Undamaged Forts (+1 undamaged, 0 damaged)
    let louisbourg = data.space_idx("Space_011").unwrap();
    let halifax = data.space_idx("Space_010").unwrap();
    state.spaces[louisbourg].alignment = Alignment::Britain;
    state.spaces[louisbourg].fort_damaged = false;
    state.spaces[halifax].alignment = Alignment::Britain;
    state.spaces[halifax].fort_damaged = true; // Damaged -> 0!
    let bd_wss3 = compute_theater_bonus_strength_detailed(&state, WarCode::Wss, 2, "WSS3", &data);
    assert_eq!(bd_wss3.britain_forts, 1, "Undamaged Louisbourg (+1) only; damaged Halifax must count 0");
    assert_eq!(bd_wss3.britain_squadrons, 1, "NA Squadron at Cabot Strait counts +1 in WSS3");
    assert!(bd_wss3.britain_lines.iter().any(|l| l.contains("Undamaged Forts +1")));
}

#[test]
fn test_section_4_1_12_scoring_sequence_section_3_8_conflict_exclusion_global_demand_table_and_vp_overflow() {
    use crate::data::{AwardTileKind, Commodity, Era, Region};
    use crate::effects::{count_commodity_markets, count_prestige_spaces, count_region_flags};
    use crate::rules::preview_end_of_turn_scoring;
    use crate::state::RegionAwardSlot;

    let data = load_repo_data();

    // 1. Verify ALL 18 Era/Commodity cells of the official Global Demand Display Table
    assert_eq!(Commodity::Furs.demand_reward(Era::Succession), (2, 1, 0));
    assert_eq!(Commodity::Furs.demand_reward(Era::Empire), (2, 1, 0));
    assert_eq!(Commodity::Furs.demand_reward(Era::Revolution), (1, 0, 0));

    assert_eq!(Commodity::Spice.demand_reward(Era::Succession), (1, 0, -1));
    assert_eq!(Commodity::Spice.demand_reward(Era::Empire), (2, 0, -1));
    assert_eq!(Commodity::Spice.demand_reward(Era::Revolution), (3, 0, -1));

    assert_eq!(Commodity::Fish.demand_reward(Era::Succession), (2, 0, 1));
    assert_eq!(Commodity::Fish.demand_reward(Era::Empire), (2, 0, 0));
    assert_eq!(Commodity::Fish.demand_reward(Era::Revolution), (2, 0, 0));

    assert_eq!(Commodity::Tobacco.demand_reward(Era::Succession), (3, 0, 1));
    assert_eq!(Commodity::Tobacco.demand_reward(Era::Empire), (2, 0, 1));
    assert_eq!(Commodity::Tobacco.demand_reward(Era::Revolution), (1, 0, 1));

    assert_eq!(Commodity::Sugar.demand_reward(Era::Succession), (2, 0, 0));
    assert_eq!(Commodity::Sugar.demand_reward(Era::Empire), (3, 1, 0));
    assert_eq!(Commodity::Sugar.demand_reward(Era::Revolution), (3, 0, 0));

    assert_eq!(Commodity::Cotton.demand_reward(Era::Succession), (2, 1, 0));
    assert_eq!(Commodity::Cotton.demand_reward(Era::Empire), (2, 1, 0));
    assert_eq!(Commodity::Cotton.demand_reward(Era::Revolution), (3, 0, 0));

    // 2. Verify Turn 1 AR 8 -> Phase::Scoring -> Phase::WarResolution (WSS) sequence
    let mut state = GameState::new(&data, 9696);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
        sp.conflict_source = None;
    }
    state.turn = 1;
    state.era = Era::Succession;
    state.vp = 15;
    state.action_round = 8;
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;

    // Ending AR 8 MUST transition into Phase::Scoring FIRST (NOT directly to WarResolution!)
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.phase, Phase::Scoring, "Turn 1 AR 8 must transition to Phase::Scoring first");
    assert_eq!(get_legal_actions(&state, &data), vec![Action::ResolveScoring]);

    // 3. Verify Section 3.8 Conflict exclusion across all 3 scoring steps + Naval Squadron regional counting + Red margin (+2)
    // Set Europe Award = Award3 (requires +2 margin), NA = Award1, Carib = Award1, India = Award1
    state.region_awards[Region::Europe.idx().unwrap()].top = Some(RegionAwardSlot {
        tile: AwardTileKind::Award3,
        is_revealed: true,
    });
    state.region_awards[Region::NorthAmerica.idx().unwrap()].top = Some(RegionAwardSlot {
        tile: AwardTileKind::Award1,
        is_revealed: true,
    });
    state.region_awards[Region::Caribbean.idx().unwrap()].top = Some(RegionAwardSlot {
        tile: AwardTileKind::Award1,
        is_revealed: true,
    });
    state.region_awards[Region::India.idx().unwrap()].top = Some(RegionAwardSlot {
        tile: AwardTileKind::Award1,
        is_revealed: true,
    });

    // Europe: Britain holds 2 flags (Austria Alliance + Austria Prestige) + 1 Biscay Squadron = 3,
    // BUT Austria Alliance has a Conflict marker -> Section 3.8 excludes it -> BR has 2 vs FR 1 (Savoy)!
    // Margin = +1 on Award3 (requires +2!) -> NO Europe Award given!
    // Prestige in Europe: BR has 1 un-conflicted Prestige (Austria Prestige) vs FR 0 -> BR wins Prestige (+2 VP)!
    let austria_ally = data.space_idx("Space_049").unwrap();
    let austria_prest = data.space_idx("Space_050").unwrap();
    let scotland_prest = data.space_idx("Space_033").unwrap();
    let savoy = data.space_idx("Space_055").unwrap();
    let biscay = data.space_idx("Space_044").unwrap();

    state.spaces[austria_ally].alignment = Alignment::Britain;
    state.spaces[austria_ally].conflict_markers = 1; // EXCLUDED by Section 3.8!
    state.spaces[austria_prest].alignment = Alignment::Britain; // Un-conflicted Prestige (+1 EU flag, +1 Prestige)
    state.spaces[biscay].squadron = Some(Faction::Britain); // Un-conflicted Naval Squadron (+1 EU count!)
    state.spaces[savoy].alignment = Alignment::France; // Un-conflicted (+1 EU)
    state.spaces[scotland_prest].alignment = Alignment::France;
    state.spaces[scotland_prest].conflict_markers = 1; // EXCLUDED from BOTH Regional & Prestige by Section 3.8!

    assert_eq!(count_region_flags(&state, Region::Europe, Faction::Britain, &data), 2);
    assert_eq!(count_region_flags(&state, Region::Europe, Faction::France, &data), 1);
    assert_eq!(count_prestige_spaces(&state, Faction::Britain, false, &data), 1);
    assert_eq!(count_prestige_spaces(&state, Faction::France, false, &data), 0);

    // Step 3 Global Demand (Slot 1: Tobacco +3 VP/+1 Debt, Slot 2: Fish +2 VP/+1 Debt, Slot 3: Spice +1 VP/-1 Debt)
    state.global_demand = vec![Commodity::Tobacco, Commodity::Fish, Commodity::Spice];
    let tob_mkt = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&i| data.spaces[i].commodity == Some(Commodity::Tobacco))
        .unwrap();
    let fish_mkts: Vec<usize> = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&i| data.spaces[i].commodity == Some(Commodity::Fish))
        .collect();
    let spice_mkt = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&i| data.spaces[i].commodity == Some(Commodity::Spice))
        .unwrap();

    // Britain holds 1 Tobacco Market (un-conflicted) -> wins Tobacco (+3 VP, +1 Debt)
    state.spaces[tob_mkt].alignment = Alignment::Britain;
    // France holds 1 Fish Market (un-conflicted) and Britain's Fish Market is CONFLICTED -> Section 3.8 excludes BR's -> France wins Fish (-2 VP, +1 Debt)!
    state.spaces[fish_mkts[0]].alignment = Alignment::France;
    state.spaces[fish_mkts[1]].alignment = Alignment::Britain;
    state.spaces[fish_mkts[1]].conflict_markers = 1; // Excluded!
    assert_eq!(count_commodity_markets(&state, Commodity::Fish, &data), (0, 1));
    // France holds 1 Spice Market -> wins Spice (-1 VP, -1 Debt)!
    state.spaces[spice_mkt].alignment = Alignment::France;

    // Put Britain AT its Debt Limit (6/6) before Scoring so Tobacco (+1 Debt -> 7 > 6) triggers Post-Scoring Debt Limit penalty (-1 VP, reset Debt to 6)!
    state.tracks_mut(Faction::Britain).debt = 6;
    state.tracks_mut(Faction::Britain).debt_limit = 6;
    state.tracks_mut(Faction::France).debt = 2;
    state.tracks_mut(Faction::France).debt_limit = 6;

    let preview = preview_end_of_turn_scoring(&state, &data);
    assert_eq!(preview.regional_awards[0].winner, None, "Europe Award3 margin +1 (< +2) must award nothing");
    assert_eq!(preview.prestige.winner, Some(Faction::Britain), "Britain must win Europe Prestige (+2 VP)");
    assert_eq!(preview.global_demand[0].slot_number, 1);
    assert_eq!(preview.global_demand[0].winner, Some(Faction::Britain)); // Tobacco: +3 VP, +1 Debt
    assert_eq!(preview.global_demand[1].slot_number, 2);
    assert_eq!(preview.global_demand[1].winner, Some(Faction::France)); // Fish: -2 VP, +1 Debt
    assert_eq!(preview.global_demand[2].slot_number, 3);
    assert_eq!(preview.global_demand[2].winner, Some(Faction::France)); // Spice: -1 VP, -1 Debt
    assert_eq!(preview.britain_debt_after, 6, "Britain excess Debt must clamp at Debt Limit 6 under Rule 6.3");
    assert_eq!(preview.france_debt_after, 2, "France Debt 2 + 1 (Fish) - 1 (Spice) = 2");
    assert!(
        preview.global_demand[0]
            .notes
            .iter()
            .any(|n| n.contains("Rule 6.3 Debt Limit Overflow: Britain clamped at 6")),
        "Global Demand Tobacco +1 Debt at limit 6/6 must immediately clamp and log Rule 6.3 overflow: {:?}",
        preview.global_demand[0].notes
    );

    // Commit ResolveScoring -> MUST match preview 100% AND transition cleanly into Phase::WarResolution (WSS)!
    apply_action(&mut state, &data, &Action::ResolveScoring).unwrap();
    assert_eq!(state.vp, preview.vp_after);
    assert_eq!(state.tracks(Faction::Britain).debt, 6);
    assert_eq!(state.tracks(Faction::France).debt, 2);
    assert_eq!(state.phase, Phase::WarResolution, "Turn 1 Scoring must transition into WarResolution (WSS)");
    assert_eq!(state.pending_war, Some(WarCode::Wss));

    // 4. Verify Turn 6 Post-AWI USA Prestige Inclusion + VP Overflow > 30 and < 0
    let mut t6 = GameState::new(&data, 9697);
    for sp in &mut t6.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    t6.turn = 6;
    t6.era = Era::Revolution;
    t6.vp = 1;
    t6.phase = Phase::Scoring;
    t6.global_demand = vec![];
    let usa_p1 = data.space_idx("Space_025").unwrap(); // USA (Prestige 2)
    t6.spaces[usa_p1].alignment = Alignment::Britain; // 1 USA Prestige space -> Britain wins Prestige (1 - 2 = -1 < 0!)
    apply_action(&mut t6, &data, &Action::ResolveScoring).unwrap();
    assert!(t6.vp <= -1, "VP must overflow below 0 for Britain Auto Win (expected <= -1, got {})", t6.vp);
    assert_eq!(t6.phase, Phase::GameOver);
    assert_eq!(t6.winner, Some(Faction::Britain));

    let mut t6_fr = GameState::new(&data, 9698);
    for sp in &mut t6_fr.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    t6_fr.turn = 6;
    t6_fr.era = Era::Revolution;
    t6_fr.vp = 29;
    t6_fr.phase = Phase::Scoring;
    t6_fr.global_demand = vec![];
    t6_fr.spaces[usa_p1].alignment = Alignment::France; // France wins Prestige (29 + 2 = 31 > 30!)
    apply_action(&mut t6_fr, &data, &Action::ResolveScoring).unwrap();
    assert!(t6_fr.vp >= 31, "VP must overflow past 30 for France Auto Win (expected >= 31, got {})", t6_fr.vp);
    assert_eq!(t6_fr.phase, Phase::GameOver);
    assert_eq!(t6_fr.winner, Some(Faction::France));
}

#[test]
fn test_scoring_audit_tally_and_section_3_8_5_6_2_8_1_conflict_markers() {
    use crate::data::{ApType, Commodity, Region, SpaceCategory, WarCode};
    use crate::rules::{
        compute_theater_bonus_strength_detailed, preview_end_of_turn_scoring, remove_conflict_cost,
    };
    use crate::state::ConflictSource;

    let data = load_repo_data();

    // --- 1. Itemized Scoring Audit Tally (space-by-space + squadron names, excluding Conflicted spaces) ---
    let mut state = GameState::new(&data, 9801);
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
        sp.conflict_source = None;
    }
    state.turn = 1;
    state.era = Era::Succession;
    state.phase = Phase::Scoring;
    state.global_demand = vec![Commodity::Tobacco, Commodity::Fish, Commodity::Spice];

    let prussia = data.space_idx("Space_037").unwrap();
    let austria_p = data.spaces.iter().find(|s| s.region == Region::Europe && s.is_prestige).unwrap().idx;
    let biscay = data.spaces.iter().find(|s| s.region == Region::Europe && s.category == SpaceCategory::Naval).unwrap().idx;
    let tobacco_mkt = data.spaces.iter().find(|s| s.commodity == Some(Commodity::Tobacco)).unwrap().idx;
    let conflicted_eu = data.spaces.iter().find(|s| s.region == Region::Europe && s.category == SpaceCategory::Political && s.idx != prussia && s.idx != austria_p).unwrap().idx;

    state.spaces[prussia].alignment = Alignment::Britain;
    state.spaces[austria_p].alignment = Alignment::Britain;
    state.spaces[biscay].squadron = Some(Faction::Britain);
    state.spaces[tobacco_mkt].alignment = Alignment::Britain;
    state.spaces[conflicted_eu].alignment = Alignment::France;
    state.spaces[conflicted_eu].conflict_markers = 1;
    state.spaces[conflicted_eu].conflict_source = Some(ConflictSource::Generic);

    let preview = preview_end_of_turn_scoring(&state, &data);
    let eu_line = &preview.regional_awards[0];
    assert_eq!(eu_line.britain_count, 3, "Europe must count Prussia + Prestige + Biscay Squadron = 3");
    assert_eq!(eu_line.france_count, 0, "Conflicted French Europe space must be excluded from tally");
    assert!(eu_line.britain_counted_names.iter().any(|n| n == &data.spaces[prussia].name));
    assert!(eu_line.britain_counted_names.iter().any(|n| n.contains("(Squadron)")));
    assert!(eu_line.france_counted_names.is_empty());
    assert!(preview.prestige.britain_counted_names.iter().any(|n| n == &data.spaces[austria_p].name));
    assert!(preview.global_demand[0].britain_counted_names.iter().any(|n| n == &data.spaces[tobacco_mkt].name));

    // --- 2. Rule 5.6.2 Conflict Marker Removal Costs (Standard 2/1 MP vs +1 Markup 3/2 MP, Military AP only) ---
    let mut cf = GameState::new(&data, 9802);
    cf.active_player = Faction::Britain;
    cf.phase = Phase::ActionRoundSpendAp;
    // Find a Market that has an adjacent Naval space or Fort so we can toggle protection cleanly
    let (target_mkt, prot_space) = data
        .map_space_indices
        .iter()
        .copied()
        .find_map(|m| {
            if data.spaces[m].category != SpaceCategory::Market {
                return None;
            }
            data.spaces[m].adjacent.iter().copied().find(|&adj| {
                matches!(data.spaces[adj].category, SpaceCategory::Naval | SpaceCategory::Fort)
            }).map(|adj| (m, adj))
        })
        .expect("Must find a Market adjacent to a Fort or Naval space");

    // Clear any existing protectors around target_mkt
    for &adj in &data.spaces[target_mkt].adjacent {
        cf.spaces[adj].alignment = Alignment::Neutral;
        cf.spaces[adj].squadron = None;
        cf.spaces[adj].fort_damaged = false;
    }

    // 2a. Standard Conflict marker (Markers_Conflict.png): 2 MP unprotected, 1 MP protected
    cf.spaces[target_mkt].conflict_markers = 1;
    cf.spaces[target_mkt].conflict_source = Some(ConflictSource::Generic);
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 2);
    cf.econ_ap = 5;
    cf.dip_ap = 5;
    cf.mil_ap = 1;
    assert!(
        apply_action(&mut cf, &data, &Action::RemoveConflict { space_idx: target_mkt, ap_type: Some(ApType::Economic) }).is_err(),
        "Rule 5.6.2: Non-Military AP must NOT remove a Conflict Marker!"
    );
    assert!(
        apply_action(&mut cf, &data, &Action::RemoveConflict { space_idx: target_mkt, ap_type: Some(ApType::Military) }).is_err(),
        "Rule 5.6.2: 1 MP must be insufficient for an unprotected Standard Conflict Marker (needs 2 MP)!"
    );

    // Protect the Market with a friendly Squadron/Fort -> Standard cost drops from 2 MP to 1 MP!
    if data.spaces[prot_space].category == SpaceCategory::Naval {
        cf.spaces[prot_space].squadron = Some(Faction::Britain);
    } else {
        cf.spaces[prot_space].alignment = Alignment::Britain;
        cf.spaces[prot_space].fort_damaged = false;
    }
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 1);

    // 2b. Advantage Tiles (e.g., Algonquin Raids) also place a STANDARD Conflict marker (2 MP unprotected / 1 MP protected — NOT +1 MP!)
    cf.spaces[target_mkt].conflict_source = Some(ConflictSource::Algonquin);
    assert!(
        !ConflictSource::Algonquin.is_plus_one_markup(),
        "Algonquin Raids must place a Standard Conflict marker, NOT +1 MP!"
    );
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 1, "Protected Algonquin Standard Conflict must cost 1 MP");
    cf.spaces[prot_space].squadron = None;
    cf.spaces[prot_space].alignment = Alignment::Neutral;
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 2, "Unprotected Algonquin Standard Conflict must cost 2 MP");

    // 2c. +1 MP markup Conflict markers (Markers_Conflictb.png / EV_32 Haitian Revolution ONLY): 3 MP unprotected, 2 MP protected
    if data.spaces[prot_space].category == SpaceCategory::Naval {
        cf.spaces[prot_space].squadron = Some(Faction::Britain);
    } else {
        cf.spaces[prot_space].alignment = Alignment::Britain;
        cf.spaces[prot_space].fort_damaged = false;
    }
    cf.spaces[target_mkt].conflict_source = Some(ConflictSource::PlusOne);
    assert!(ConflictSource::PlusOne.is_plus_one_markup());
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 2);
    cf.spaces[target_mkt].conflict_source = Some(ConflictSource::HaitianRev);
    assert!(ConflictSource::HaitianRev.is_plus_one_markup());
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 2);
    cf.spaces[prot_space].squadron = None;
    cf.spaces[prot_space].alignment = Alignment::Neutral;
    assert_eq!(remove_conflict_cost(&cf, Faction::Britain, target_mkt, &data), 3);
    cf.mil_ap = 3;
    apply_action(&mut cf, &data, &Action::RemoveConflict { space_idx: target_mkt, ap_type: Some(ApType::Military) }).unwrap();
    assert_eq!(cf.mil_ap, 0);
    assert_eq!(cf.spaces[target_mkt].conflict_markers, 0);

    // --- 3. Rule 3.8.2 Automatic Removal on Control Change AND Selective War Cleanup + 3.8(f) Alliance Exclusion ---
    // 3a. Control change (shifting a conflicted Political space at base cost 1 DP) automatically clears its Conflict marker!
    let mut ctrl = GameState::new(&data, 9803);
    ctrl.active_player = Faction::Britain;
    ctrl.phase = Phase::ActionRoundSpendAp;
    ctrl.spaces[prussia].alignment = Alignment::Neutral;
    ctrl.spaces[prussia].conflict_markers = 1;
    ctrl.spaces[prussia].conflict_source = Some(ConflictSource::PlusOne);
    ctrl.dip_ap = 1;
    apply_action(&mut ctrl, &data, &Action::ShiftSpace { space_idx: prussia, ap_type: ApType::Diplomacy }).unwrap();
    assert_eq!(ctrl.spaces[prussia].alignment, Alignment::Britain);
    assert_eq!(ctrl.spaces[prussia].conflict_markers, 0, "Rule 3.8.2: Changing control status must remove Conflict marker!");
    assert_eq!(ctrl.spaces[prussia].conflict_source, None);

    // 3b. Section 3.8(f): Conflicted Alliance space contributes 0 Alliance strength in War Bonus Strength
    let mut war_st = GameState::new(&data, 9804);
    let austria_ally = data.space_idx("Space_049").unwrap(); // Austria (Alliance 2) -> WSS1 Bonus Strength Alliance
    war_st.spaces[austria_ally].alignment = Alignment::Britain;
    war_st.spaces[austria_ally].conflict_markers = 0;
    let br_clean = compute_theater_bonus_strength_detailed(&war_st, WarCode::Wss, 0, "WSS1", &data);
    war_st.spaces[austria_ally].conflict_markers = 1;
    let br_conf = compute_theater_bonus_strength_detailed(&war_st, WarCode::Wss, 0, "WSS1", &data);
    assert_eq!(
        br_clean.britain_alliances - br_conf.britain_alliances,
        1,
        "Section 3.8(f): Conflicted Alliance space must lose its +1 Alliance strength in War Bonus Strength!"
    );

    // 3c. Rule 3.8.2 War Cleanup: During 7YW (Seven Years' War), Conflict markers contribute in India (Theater 1)
    //     and North America (Theater 2), NOT in Europe (Theater 3 Prussia's Wars).
    //     Therefore after 7YW resolves, NA & India Conflict markers are cleared while Europe Conflict markers SURVIVE!
    let mut syw = GameState::new(&data, 9805);
    syw.turn = 4;
    syw.era = Era::Empire;
    syw.pending_war = Some(WarCode::SevenYears);
    syw.phase = Phase::WarResolution;
    syw.setup_upcoming_war(WarCode::SevenYears, &data);
    let na_mkt = data.spaces.iter().find(|s| s.region == Region::NorthAmerica && s.category == SpaceCategory::Market).unwrap().idx;
    let in_mkt = data.spaces.iter().find(|s| s.region == Region::India && s.category == SpaceCategory::Market).unwrap().idx;
    syw.spaces[na_mkt].conflict_markers = 1;
    syw.spaces[na_mkt].conflict_source = Some(ConflictSource::Generic);
    syw.spaces[in_mkt].conflict_markers = 1;
    syw.spaces[in_mkt].conflict_source = Some(ConflictSource::Generic);
    syw.spaces[prussia].conflict_markers = 1;
    syw.spaces[prussia].conflict_source = Some(ConflictSource::Generic);

    // Step through interactive 7YW resolution cleanly until WarResolution finishes
    for _ in 0..32 {
        if syw.phase != Phase::WarResolution {
            break;
        }
        let legal = get_legal_actions(&syw, &data);
        let chosen = legal
            .iter()
            .find(|a| matches!(a, Action::FinishWarConquest | Action::AdvanceWarTheater | Action::ResolveNextWarTheater))
            .unwrap_or(&legal[0])
            .clone();
        apply_action(&mut syw, &data, &chosen).unwrap();
    }
    assert_ne!(syw.phase, Phase::WarResolution, "7YW interactive resolution must finish cleanly");
    assert_eq!(syw.spaces[na_mkt].conflict_markers, 0, "Rule 3.8.2: NA Conflict markers must be removed after 7YW (contributed to French & Indian War)");
    assert_eq!(syw.spaces[in_mkt].conflict_markers, 0, "Rule 3.8.2: India Conflict markers must be removed after 7YW (contributed to Third Carnatic War)");
    assert_eq!(syw.spaces[prussia].conflict_markers, 1, "Rule 3.8.2: Europe Conflict markers must SURVIVE 7YW (did NOT contribute strength in 7YW)!");

    // --- 4. Rule 8.1 Unowned Advantage CANNOT be claimed while a linked space is Conflicted ---
    let baltic_idx = *data.advantage_by_name.get("Baltic Trade").unwrap();
    let denmark = data.space_idx("Space_031").unwrap();
    let mut adv_st = GameState::new(&data, 9806);
    adv_st.spaces[denmark].alignment = Alignment::Britain;
    adv_st.spaces[prussia].alignment = Alignment::Britain;
    adv_st.spaces[prussia].conflict_markers = 1;
    adv_st.advantages[baltic_idx].owner = None;
    adv_st.advantages[baltic_idx].is_face_up = false;
    adv_st.recompute_advantage_owners(&data);
    assert_eq!(
        adv_st.advantages[baltic_idx].owner, None,
        "Section 3.8(b) / Rule 8.1: Unowned Advantage must NOT be claimed while a linked space has a Conflict Marker!"
    );
}

#[test]
fn test_jacobite_victory_defeat_markers_and_m4_uprisings_rules() {
    use crate::data::WarCode;
    use crate::rules::count_m4_jacobite_vp;

    let data = load_repo_data();
    let m4_idx = data.ministry_cards.iter().find(|m| m.id == "M-4").unwrap().idx;
    let m20_idx = data.ministry_cards.iter().find(|m| m.id == "M-20").unwrap().idx;

    let find_basic_tile = |faction: Faction, str_val: i8| -> usize {
        data.war_tiles
            .iter()
            .find(|t| t.faction == faction && t.is_basic && t.strength == str_val)
            .unwrap()
            .idx
    };
    let br_basic_0 = find_basic_tile(Faction::Britain, 0);
    let br_basic_1 = find_basic_tile(Faction::Britain, 1);
    let br_basic_2 = find_basic_tile(Faction::Britain, 2);
    let fr_basic_0 = find_basic_tile(Faction::France, 0);
    let fr_basic_1 = find_basic_tile(Faction::France, 1);
    let fr_basic_2 = find_basic_tile(Faction::France, 2);

    // Helper: step interactive war resolution through all 4 theaters
    let resolve_all_theaters = |st: &mut GameState| {
        for _ in 0..32 {
            if st.phase != Phase::WarResolution {
                break;
            }
            let legal = get_legal_actions(st, &data);
            let chosen = legal
                .iter()
                .find(|a| {
                    matches!(
                        a,
                        Action::FinishWarConquest
                            | Action::AdvanceWarTheater
                            | Action::ResolveNextWarTheater
                    )
                })
                .unwrap_or(&legal[0])
                .clone();
            apply_action(st, &data, &chosen).unwrap();
        }
    };

    // --- 1. WSS4: France margin +2 -> NO Jacobite Victory marker; margin +3 -> 1st Jacobite Victory marker! ---
    let mut wss_m2 = GameState::new(&data, 9901);
    for sp in &mut wss_m2.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    wss_m2.phase = Phase::WarResolution;
    wss_m2.pending_war = Some(WarCode::Wss);
    wss_m2.setup_upcoming_war(WarCode::Wss, &data);
    if let Some(uw) = &mut wss_m2.upcoming_war {
        for th in &mut uw.theaters {
            th.britain_tiles = vec![br_basic_0];
            th.france_tiles = vec![fr_basic_0];
            th.britain_tile_count = 1;
            th.france_tile_count = 1;
        }
        uw.theaters[3].britain_tiles = vec![br_basic_0];
        uw.theaters[3].france_tiles = vec![fr_basic_2]; // Margin +2 (< 3)
    }
    resolve_all_theaters(&mut wss_m2);
    assert_eq!(wss_m2.jacobite_victory_markers, 0, "WSS4 FR margin +2 must NOT grant a Jacobite Victory marker");
    assert!(!wss_m2.jacobite_defeated);

    let mut wss_m3 = GameState::new(&data, 9902);
    for sp in &mut wss_m3.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    wss_m3.phase = Phase::WarResolution;
    wss_m3.pending_war = Some(WarCode::Wss);
    wss_m3.setup_upcoming_war(WarCode::Wss, &data);
    if let Some(uw) = &mut wss_m3.upcoming_war {
        for th in &mut uw.theaters {
            th.britain_tiles = vec![br_basic_0];
            th.france_tiles = vec![fr_basic_0];
            th.britain_tile_count = 1;
            th.france_tile_count = 1;
        }
        uw.theaters[3].britain_tiles = vec![br_basic_0];
        uw.theaters[3].france_tiles = vec![fr_basic_2, fr_basic_1]; // Margin +3 -> 1st Jacobite Victory marker!
        uw.theaters[3].france_tile_count = 2;
    }
    resolve_all_theaters(&mut wss_m3);
    assert_eq!(wss_m3.jacobite_victory_markers, 1, "WSS4 FR margin 3+ must award 1st Jacobite Victory marker");
    assert!(!wss_m3.jacobite_defeated);

    // --- 2. M-4 Jacobite Uprisings Peace Turn Ability (3 Mil AP -> 1 VP/marker + 1 VP/un-conflicted Scotland/Ireland) ---
    let scotland = data.spaces.iter().find(|s| s.name.starts_with("Scotland")).unwrap().idx;
    let ireland = data.spaces.iter().find(|s| s.name.starts_with("Ireland")).unwrap().idx;
    let mut m4_st = wss_m3.clone();
    m4_st.phase = Phase::ActionRoundSpendAp;
    m4_st.active_player = Faction::France;
    m4_st.vp = 15;
    m4_st.mil_ap = 3;
    m4_st.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m4_idx,
        is_revealed: false,
    });
    m4_st.tracks_mut(Faction::France).ministry_used_this_turn = [false, false];
    m4_st.spaces[scotland].alignment = Alignment::France;
    m4_st.spaces[scotland].conflict_markers = 0;
    m4_st.spaces[ireland].alignment = Alignment::France;
    m4_st.spaces[ireland].conflict_markers = 1; // Conflicted -> excluded per Section 3.8!

    assert_eq!(
        count_m4_jacobite_vp(&m4_st, &data),
        2,
        "M-4 must score 1 (Jacobite Victory marker) + 1 (un-conflicted Scotland) = 2 VP (excluding conflicted Ireland)"
    );
    apply_action(&mut m4_st, &data, &Action::ActivateMinistry { slot_idx: 0 }).unwrap();
    assert_eq!(m4_st.mil_ap, 0, "M-4 must spend 3 Military AP");
    assert_eq!(m4_st.vp, 17, "M-4 must score 2 VP for France (15 -> 17 toward France's 30)");
    assert!(m4_st.tracks(Faction::France).active_ministries[0].unwrap().is_revealed);
    assert!(m4_st.tracks(Faction::France).ministry_used_this_turn[0]);
    // Cannot activate a second time in the same Peace Turn
    m4_st.mil_ap = 3;
    assert!(apply_action(&mut m4_st, &data, &Action::ActivateMinistry { slot_idx: 0 }).is_err());

    // --- 3. WAS4: FR 3+ wins 2nd Jacobite Victory marker; BR 1 does NOT trigger Defeat; BR 2+ triggers Defeat & removes active M-4! ---
    let mut was_fr = wss_m3.clone();
    was_fr.turn = 3;
    was_fr.era = Era::Empire;
    was_fr.phase = Phase::WarResolution;
    was_fr.pending_war = Some(WarCode::Was);
    was_fr.setup_upcoming_war(WarCode::Was, &data);
    if let Some(uw) = &mut was_fr.upcoming_war {
        for th in &mut uw.theaters {
            th.britain_tiles = vec![br_basic_0];
            th.france_tiles = vec![fr_basic_0];
            th.britain_tile_count = 1;
            th.france_tile_count = 1;
        }
        uw.theaters[3].britain_tiles = vec![br_basic_0];
        uw.theaters[3].france_tiles = vec![fr_basic_2, fr_basic_1]; // FR margin +3 -> 2nd Jacobite Victory marker!
        uw.theaters[3].france_tile_count = 2;
    }
    resolve_all_theaters(&mut was_fr);
    assert_eq!(was_fr.jacobite_victory_markers, 2, "WAS4 FR victory must award 2nd Jacobite Victory marker");
    assert!(!was_fr.jacobite_defeated);

    // WAS4 BR margin +1 -> NO Jacobite Defeat
    let mut was_br1 = wss_m3.clone();
    was_br1.turn = 3;
    was_br1.era = Era::Empire;
    was_br1.phase = Phase::WarResolution;
    was_br1.pending_war = Some(WarCode::Was);
    was_br1.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m4_idx,
        is_revealed: true,
    });
    was_br1.setup_upcoming_war(WarCode::Was, &data);
    if let Some(uw) = &mut was_br1.upcoming_war {
        for th in &mut uw.theaters {
            th.britain_tiles = vec![br_basic_0];
            th.france_tiles = vec![fr_basic_0];
            th.britain_tile_count = 1;
            th.france_tile_count = 1;
        }
        uw.theaters[3].britain_tiles = vec![br_basic_1]; // BR margin +1 -> no Defeat
        uw.theaters[3].france_tiles = vec![fr_basic_0];
    }
    resolve_all_theaters(&mut was_br1);
    assert!(!was_br1.jacobite_defeated, "WAS4 BR margin +1 must NOT trigger Jacobite Defeat");
    assert!(!was_br1.removed_ministries[m4_idx]);
    assert_eq!(was_br1.tracks(Faction::France).active_ministries[0].map(|s| s.ministry_idx), Some(m4_idx));

    // WAS4 BR margin +2 -> Jacobite Defeat IMMEDIATELY removes active M-4 AND permanently removes from pool!
    let mut was_br2 = wss_m3.clone();
    was_br2.turn = 3;
    was_br2.era = Era::Empire;
    was_br2.phase = Phase::WarResolution;
    was_br2.pending_war = Some(WarCode::Was);
    was_br2.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m4_idx,
        is_revealed: true,
    });
    was_br2.setup_upcoming_war(WarCode::Was, &data);
    if let Some(uw) = &mut was_br2.upcoming_war {
        for th in &mut uw.theaters {
            th.britain_tiles = vec![br_basic_0];
            th.france_tiles = vec![fr_basic_0];
            th.britain_tile_count = 1;
            th.france_tile_count = 1;
        }
        uw.theaters[3].britain_tiles = vec![br_basic_2]; // BR margin +2 -> Jacobite Defeat!
        uw.theaters[3].france_tiles = vec![fr_basic_0];
    }
    resolve_all_theaters(&mut was_br2);
    assert!(was_br2.jacobite_defeated, "WAS4 BR margin 2+ must set jacobite_defeated = true");
    assert!(was_br2.removed_ministries[m4_idx], "Jacobite Defeat must permanently remove M-4 from pool");
    assert_eq!(
        was_br2.tracks(Faction::France).active_ministries[0], None,
        "Jacobite Defeat must IMMEDIATELY remove M-4 from France's active Ministry slot!"
    );

    // --- 4. M-20 Papacy-Hanover Negotiations (Revolution Era) also sets jacobite_defeated & strips active M-4! ---
    let mut rev = GameState::new(&data, 9903);
    rev.turn = 5;
    rev.era = Era::Revolution;
    rev.phase = Phase::MinistrySelection;
    rev.active_player = Faction::Britain;
    rev.tracks_mut(Faction::Britain).active_ministries = [None, None];
    rev.tracks_mut(Faction::France).active_ministries = [
        Some(ActiveMinistrySlot { ministry_idx: m4_idx, is_revealed: false }),
        None,
    ];
    apply_action(&mut rev, &data, &Action::SelectMinistry { ministry_idx: m20_idx }).unwrap();
    assert!(rev.jacobite_defeated, "M-20 Papacy-Hanover Negotiations must set jacobite_defeated = true");
    assert!(rev.removed_ministries[m4_idx], "M-20 must permanently remove M-4 from Ministry pool");
    assert_eq!(
        rev.tracks(Faction::France).active_ministries[0], None,
        "M-20 must IMMEDIATELY strip M-4 from France's active Ministry slot!"
    );
}

#[test]
fn test_section_5_4_1_territory_market_supply_georges_bank_and_5_4_2_cost_order() {
    use crate::data::ApType;
    use crate::rules::{
        capture_ar_start_snapshot, compute_shift_cost_breakdown, has_valid_market_connection,
        is_market_isolated,
    };

    let data = load_repo_data();
    let northern_colonies = data.space_idx("Space_028").unwrap(); // Territory (Britain)
    let mass_bay = data.space_idx("Space_014").unwrap();          // Fish Market (3, Britain)
    let georges_bank = data.space_idx("Space_020").unwrap();      // Fish Market (2, Neutral)
    let ne_channel = data.space_idx("Space_016").unwrap();        // Fish Market (3, Neutral)
    let louisbourg = data.space_idx("Space_011").unwrap();        // Fort (3)
    let st_lawrence = data.space_idx("Space_005").unwrap();       // Fish Market (3)

    // --- 1. Reproduce Turn 2 Georges Bank scenario: Northern Colonies (Territory) -> Mass. Bay -> empty Georges Bank ---
    // Even with French undamaged Fort Louisbourg adjacent to Georges Bank, an UNFLAGGED Market is NEVER Protected!
    let mut state = GameState::new(&data, 9950);
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    state.spaces[northern_colonies].alignment = Alignment::Britain;
    state.spaces[mass_bay].alignment = Alignment::Britain;
    state.spaces[louisbourg].alignment = Alignment::France;
    state.spaces[louisbourg].fort_damaged = false;
    state.active_player = Faction::Britain;
    state.phase = Phase::ActionRoundSpendAp;
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 3;
    state.minor_ap_type = Some(ApType::Economic);
    state.minor_ap_remaining = 2;
    state.minor_ap_used = false;
    state.mil_ap = 3;
    state.econ_ap = 2;
    capture_ar_start_snapshot(&mut state, &data);

    assert!(
        !is_market_isolated(&state, mass_bay, &data),
        "Mass. Bay connected to British Territory Northern Colonies must NOT be Isolated!"
    );
    assert!(
        has_valid_market_connection(&state, Faction::Britain, georges_bank, &data),
        "Georges Bank must be eligible via non-isolated Start-of-AR Mass. Bay!"
    );
    let gb_bd = compute_shift_cost_breakdown(&state, Faction::Britain, georges_bank, &data);
    assert!(
        !gb_bd.is_protected,
        "Section 3.5/3.6/5.4.2: Unflagged (Neutral) Georges Bank must NOT be Protected by French Louisbourg!"
    );
    assert_eq!(gb_bd.total_cost, 2, "Flagging empty Georges Bank must cost 2 EP (not 3 EP)!");

    // Spend 2 EP Minor Action to flag empty Georges Bank
    assert!(get_legal_actions(&state, &data).contains(&Action::ShiftSpace {
        space_idx: georges_bank,
        ap_type: ApType::Economic,
    }));
    apply_action(
        &mut state,
        &data,
        &Action::ShiftSpace {
            space_idx: georges_bank,
            ap_type: ApType::Economic,
        },
    )
    .unwrap();
    assert_eq!(state.spaces[georges_bank].alignment, Alignment::Britain);
    assert_eq!(state.econ_ap, 0);

    // Anti-chaining: Britain CANNOT daisy-chain from newly-flagged Georges Bank to Northeast Channel in the same AR!
    assert!(
        !has_valid_market_connection(&state, Faction::Britain, ne_channel, &data),
        "Section 5.4.1: Newly flagged Georges Bank must NOT supply Northeast Channel in the same AR!"
    );

    // --- 2. Section 5.4.1: Damaged friendly Fort DOES supply Markets; Isolated Start-of-AR Market does NOT ---
    let mut sup = GameState::new(&data, 9951);
    for sp in &mut sup.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    // Damaged British Fort at Louisbourg -> supplies St. Lawrence (NOT isolated AND valid Market connection!)
    sup.spaces[louisbourg].alignment = Alignment::Britain;
    sup.spaces[louisbourg].fort_damaged = true;
    sup.spaces[st_lawrence].alignment = Alignment::Britain;
    capture_ar_start_snapshot(&mut sup, &data);
    assert!(
        !is_market_isolated(&sup, st_lawrence, &data),
        "Section 5.4.1: Damaged friendly Fort must still supply adjacent Market!"
    );
    assert!(
        has_valid_market_connection(&sup, Faction::Britain, georges_bank, &data),
        "Section 5.4.1: Damaged friendly Fort at Louisbourg must supply adjacent Market Georges Bank!"
    );

    // Isolated Start-of-AR Market (Mass. Bay WITHOUT Northern Colonies) CANNOT supply Georges Bank!
    let mut iso_anchor = GameState::new(&data, 9952);
    for sp in &mut iso_anchor.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    iso_anchor.spaces[mass_bay].alignment = Alignment::Britain; // Isolated! No Northern Colonies, Fort, or Squadron
    capture_ar_start_snapshot(&mut iso_anchor, &data);
    assert!(is_market_isolated(&iso_anchor, mass_bay, &data));
    assert!(
        !has_valid_market_connection(&iso_anchor, Faction::Britain, georges_bank, &data),
        "Section 5.4.1: An Isolated Start-of-AR Market must NOT supply an adjacent Market!"
    );

    // --- 3. Section 5.4.2 exact cost order: Isolated/Conflicted -> Advantage reduction (min 1) -> +1 Protected ---
    let mut cost_st = GameState::new(&data, 9953);
    for sp in &mut cost_st.spaces {
        sp.alignment = Alignment::Neutral;
        sp.fort_damaged = false;
        sp.squadron = None;
        sp.conflict_markers = 0;
    }
    // French-flagged Georges Bank (base 2) + French undamaged Louisbourg (Protected!) + Conflicted (base -> 1) + Wheat (-1 NA unflag)
    // Order: base -> 1 (Conflicted) -> Wheat -1 (floor 1) -> +1 Protected = 2 EP! (NOT 1 EP!)
    cost_st.spaces[georges_bank].alignment = Alignment::France;
    cost_st.spaces[georges_bank].conflict_markers = 1;
    cost_st.spaces[louisbourg].alignment = Alignment::France;
    cost_st.spaces[louisbourg].fort_damaged = false;
    cost_st.ar_na_unflag_discount = 1; // Wheat activated
    let bd_order = compute_shift_cost_breakdown(&cost_st, Faction::Britain, georges_bank, &data);
    assert!(bd_order.is_conflicted_discount);
    assert!(bd_order.is_protected);
    assert_eq!(
        bd_order.total_cost, 2,
        "Section 5.4.2: Conflicted (1) -> Advantage discount (floor 1) -> +1 Protected must equal 2 EP!"
    );
}

#[test]
fn test_vp_sign_direction_britain_0_france_30_and_interest_payments() {
    use crate::ai::heuristic::raw_strategic_score;
    use crate::effects::{event_card_effect, execute_card_effect};

    let data = load_repo_data();

    // 1. Britain plays EV_15 Interest Payments while France is at Debt Limit -> Britain scores +1 VP: 15 -> 14!
    let mut br_ip = GameState::new(&data, 9960);
    br_ip.vp = 15;
    br_ip.tracks_mut(Faction::France).debt = 6;
    br_ip.tracks_mut(Faction::France).debt_limit = 6;
    execute_card_effect(&mut br_ip, Faction::Britain, &event_card_effect(15), &data);
    assert_eq!(br_ip.tracks(Faction::France).debt_limit, 5);
    assert_eq!(br_ip.tracks(Faction::France).debt, 5);
    assert_eq!(
        br_ip.vp, 14,
        "Britain playing Interest Payments (+1 VP) MUST decrease VP 15 -> 14 (toward Britain's 0 Auto Win)!"
    );

    // 2. France plays EV_15 Interest Payments while Britain is at Debt Limit -> France scores +1 VP: 15 -> 16!
    let mut fr_ip = GameState::new(&data, 9961);
    fr_ip.vp = 15;
    fr_ip.tracks_mut(Faction::Britain).debt = 6;
    fr_ip.tracks_mut(Faction::Britain).debt_limit = 6;
    execute_card_effect(&mut fr_ip, Faction::France, &event_card_effect(15), &data);
    assert_eq!(fr_ip.tracks(Faction::Britain).debt_limit, 5);
    assert_eq!(fr_ip.tracks(Faction::Britain).debt, 5);
    assert_eq!(
        fr_ip.vp, 16,
        "France playing Interest Payments (+1 VP) MUST increase VP 15 -> 16 (toward France's 30 Auto Win)!"
    );

    // 3. Initiative on Turn 2+: player BEHIND in VP receives Initiative!
    // vp = 12 (Britain leads toward 0) -> France is behind -> France gets Initiative
    let mut init_br_leads = GameState::new(&data, 9962);
    init_br_leads.turn = 2;
    init_br_leads.vp = 12;
    init_br_leads.phase = Phase::TurnSetup;
    apply_action(&mut init_br_leads, &data, &Action::SetupTurn).unwrap();
    assert_eq!(init_br_leads.initiative, Faction::France, "When VP < 15 (Britain leads), France must receive Initiative");

    // vp = 18 (France leads toward 30) -> Britain is behind -> Britain gets Initiative
    let mut init_fr_leads = GameState::new(&data, 9963);
    init_fr_leads.turn = 2;
    init_fr_leads.vp = 18;
    init_fr_leads.phase = Phase::TurnSetup;
    apply_action(&mut init_fr_leads, &data, &Action::SetupTurn).unwrap();
    assert_eq!(init_fr_leads.initiative, Faction::Britain, "When VP > 15 (France leads), Britain must receive Initiative");

    // 4. AI heuristic sign: lower VP (10) strictly favors Britain; higher VP (20) strictly favors France!
    let mut low_vp = GameState::new(&data, 9964);
    low_vp.vp = 10;
    let mut high_vp = low_vp.clone();
    high_vp.vp = 20;
    assert!(
        raw_strategic_score(&low_vp, Faction::Britain, &data)
            > raw_strategic_score(&high_vp, Faction::Britain, &data),
        "Lower VP (toward 0) must strictly increase Britain's heuristic score!"
    );
    assert!(
        raw_strategic_score(&high_vp, Faction::France, &data)
            > raw_strategic_score(&low_vp, Faction::France, &data),
        "Higher VP (toward 30) must strictly increase France's heuristic score!"
    );
}

#[test]
fn test_ai_ap_audit_ledger_logs_resolved_targets_for_events_advantages_and_ministries() {
    use crate::rules::{record_ap_audit_action, ApAuditRound};

    let data = load_repo_data();
    let ev16_idx = data
        .event_cards
        .iter()
        .find(|c| c.id == "EV_16")
        .expect("EV_16 Caribbean Slave Unrest must exist")
        .idx;
    let martinique = data.space_idx("Space_087").unwrap(); // Martinique (Caribbean Sugar Market)
    let algonquin_adv = *data.advantage_by_name.get("Algonquin Raids").unwrap();
    let m9_idx = data.ministry_cards.iter().find(|m| m.id == "M-9").unwrap().idx;
    let acadia = data.space_idx("Space_017").unwrap(); // NA Territory (France)

    let mut state = GameState::new(&data, 9970);
    state.turn = 3;
    state.era = Era::Empire;
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    state.active_player = Faction::France;
    state.action_round = 1;
    state.phase = Phase::ActionRoundSelectTile;

    // Put EV_16 in France's hand and give France M-9 (New World Huguenots) + Algonquin Raids
    state.card_zones[ev16_idx] = CardZone::InFranceHand;
    state.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m9_idx,
        is_revealed: false,
    });
    state.tracks_mut(Faction::France).ministry_used_this_turn = [false, false];
    state.spaces[acadia].alignment = Alignment::France;
    state.spaces[acadia].huguenot_marker = false;
    state.spaces[martinique].conflict_markers = 0;

    // Ensure France drafts a tile that allows Event play (major_event == true)
    let event_tile_idx = state
        .available_tiles
        .iter()
        .copied()
        .find(|&tid| data.investment_tiles[tid].major_event)
        .unwrap_or(state.available_tiles[0]);

    let mut ledger: Vec<ApAuditRound> = Vec::new();
    let mut step = |st: &mut GameState, act: &Action| {
        let before = st.clone();
        apply_action(st, &data, act).unwrap();
        record_ap_audit_action(&mut ledger, &before, st, act, &data);
    };

    // 1. Draft Investment Tile
    step(&mut state, &Action::DraftInvestmentTile { tile_idx: event_tile_idx });
    assert_eq!(state.phase, Phase::ActionRoundPlayEvent);

    // 2. France plays Caribbean Slave Unrest (EV_16) selecting Martinique
    step(
        &mut state,
        &Action::PlayEventCard {
            card_idx: ev16_idx,
            pay_tp: false,
            target_space_idx: Some(martinique),
        },
    );
    assert_eq!(state.spaces[martinique].conflict_markers, 1);

    // 3. France activates Algonquin Raids Advantage (places Conflict on a Fur Market)
    state.advantages[algonquin_adv].owner = Some(Faction::France);
    state.advantages[algonquin_adv].is_face_up = true;
    state.advantages[algonquin_adv].acquired_this_turn = false;
    state.advantages[algonquin_adv].is_exhausted = false;
    step(&mut state, &Action::ActivateAdvantage { advantage_idx: algonquin_adv });

    // 4. France activates M-9 New World Huguenots (places Huguenots on a French NA/Caribbean Territory)
    step(&mut state, &Action::ActivateMinistry { slot_idx: 0 });

    assert_eq!(ledger.len(), 1);
    let steps = &ledger[0].steps;

    // Assert Event step explicitly logs BOTH "Caribbean Slave Unrest" AND "Martinique" (and "Placed Conflict Marker at Martinique")
    let ev_step = steps
        .iter()
        .find(|s| s.action_label.contains("Caribbean Slave Unrest"))
        .expect("AP Audit Ledger must contain Caribbean Slave Unrest step");
    assert!(
        ev_step.action_label.contains("Placed Conflict Marker at Martinique"),
        "Event AP Audit action_label must record resolved target Martinique, got: '{}'",
        ev_step.action_label
    );
    assert!(
        ev_step.cost_breakdown.contains("Martinique"),
        "Event AP Audit cost_breakdown must also mention Martinique, got: '{}'",
        ev_step.cost_breakdown
    );

    // Assert Advantage step explicitly logs "Algonquin Raids" + resolved Conflict target
    let adv_step = steps
        .iter()
        .find(|s| s.action_label.contains("Algonquin Raids"))
        .expect("AP Audit Ledger must contain Algonquin Raids step");
    assert!(
        adv_step.action_label.contains("Placed Conflict Marker at "),
        "Advantage AP Audit action_label must record resolved Conflict target, got: '{}'",
        adv_step.action_label
    );

    // Assert Ministry step explicitly logs "New World Huguenots" + resolved Huguenots target Territory
    let min_step = steps
        .iter()
        .find(|s| s.action_label.contains("New World Huguenots"))
        .expect("AP Audit Ledger must contain New World Huguenots step");
    assert!(
        min_step.action_label.contains("Placed Huguenots at "),
        "Ministry AP Audit action_label must record resolved Huguenots target, got: '{}'",
        min_step.action_label
    );
}

#[test]
fn test_section_4_1_2_interactive_event_hand_discard_turn_4_and_ai_smart_discard() {
    use crate::ai::heuristic::score_action_prior;
    use crate::rules::collect_public_action_logs;

    let data = load_repo_data();

    // --- 1. Turn 4 (after WAS): Britain carries over 1 Event Card, both players' Ministries already revealed ---
    let mut state = GameState::new(&data, 9980);
    state.turn = 4;
    state.era = Era::Empire;
    state.phase = Phase::TurnSetup;
    state.vp = 15;
    state.initiative = Faction::France;

    // Reveal both Ministries for both players so Step 7b auto-completes directly into Investment Tile Selection!
    let br_mins: Vec<usize> = data.ministry_cards.iter().filter(|m| m.faction == Faction::Britain && m.available_eras.contains(&Era::Empire)).map(|m| m.idx).take(2).collect();
    let fr_mins: Vec<usize> = data.ministry_cards.iter().filter(|m| m.faction == Faction::France && m.available_eras.contains(&Era::Empire)).map(|m| m.idx).take(2).collect();
    state.tracks_mut(Faction::Britain).active_ministries = [
        Some(ActiveMinistrySlot { ministry_idx: br_mins[0], is_revealed: true }),
        Some(ActiveMinistrySlot { ministry_idx: br_mins[1], is_revealed: true }),
    ];
    state.tracks_mut(Faction::France).active_ministries = [
        Some(ActiveMinistrySlot { ministry_idx: fr_mins[0], is_revealed: true }),
        Some(ActiveMinistrySlot { ministry_idx: fr_mins[1], is_revealed: true }),
    ];

    // Give Britain 1 carried-over Succession Event Card (and France 0 carried-over cards)
    let carried_card = state.draw_deck_order.pop().expect("Need a carried-over card");
    state.card_zones[carried_card] = CardZone::InBritainHand;
    assert_eq!(state.hand_cards(Faction::Britain).len(), 1);
    assert_eq!(state.hand_cards(Faction::France).len(), 0);

    // Execute Turn 4 Setup -> deals 3 cards each (Britain = 4, France = 3) -> MUST pause in Phase::EventHandDiscard for Britain!
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    assert_eq!(state.phase, Phase::EventHandDiscard, "Turn 4 with 4 cards for Britain MUST pause in Phase::EventHandDiscard!");
    assert_eq!(state.active_player, Faction::Britain);
    let br_hand_before = state.hand_cards(Faction::Britain);
    assert_eq!(br_hand_before.len(), 4, "Britain must hold all 4 Event cards (1 carried + 3 dealt)");
    assert_eq!(state.hand_cards(Faction::France).len(), 3);

    // Legal actions must offer DiscardEventCard for ALL 4 cards in Britain's hand
    let legal = get_legal_actions(&state, &data);
    assert_eq!(legal.len(), 4, "Must offer exactly 4 DiscardEventCard choices");
    for &c_idx in &br_hand_before {
        assert!(legal.contains(&Action::DiscardEventCard { card_idx: c_idx }));
    }

    // Britain chooses a specific card to discard -> retains the other 3, logs exact title, advances to ActionRoundSelectTile!
    let discard_choice = br_hand_before[2];
    let discard_title = data.event_cards[discard_choice].title.clone();
    let expected_kept: Vec<usize> = br_hand_before.iter().copied().filter(|&c| c != discard_choice).collect();
    let before_disc = state.clone();
    let disc_action = Action::DiscardEventCard { card_idx: discard_choice };
    apply_action(&mut state, &data, &disc_action).unwrap();
    let logs = collect_public_action_logs(&before_disc, &state, &disc_action, &data);

    assert_eq!(state.card_zones[discard_choice], CardZone::InDiscardPile);
    assert_eq!(state.hand_cards(Faction::Britain), expected_kept, "Britain must retain the exact 3 un-discarded cards");
    assert_eq!(state.phase, Phase::ActionRoundSelectTile, "After discarding down to 3 on Turn 4 (all Ministries revealed), must advance to Investment Tile Selection!");
    assert!(
        logs.iter().any(|l| l == &format!("Britain discards {} down to 3 cards", discard_title)),
        "Expected exact discard log message, got: {:?}",
        logs
    );

    // --- 2. AI Smart Discard: prefers discarding an older carried-over Neutral card over a current-era French card ---
    let mut ai_st = state.clone();
    ai_st.phase = Phase::EventHandDiscard;
    ai_st.active_player = Faction::France;
    let weak_old_card = data
        .event_cards
        .iter()
        .find(|c| c.era == Era::Succession && c.france_effect.is_none())
        .expect("Need a Succession Neutral card")
        .idx;
    let strong_own_card = data
        .event_cards
        .iter()
        .find(|c| c.era == Era::Empire && c.france_effect.is_some())
        .expect("Need a France Empire card")
        .idx;
    let weak_prior = score_action_prior(&ai_st, &Action::DiscardEventCard { card_idx: weak_old_card }, Faction::France, &data);
    let strong_prior = score_action_prior(&ai_st, &Action::DiscardEventCard { card_idx: strong_own_card }, Faction::France, &data);
    assert!(
        weak_prior > strong_prior,
        "AI must prioritize discarding older Neutral card ({:.2}) over current-era own-faction card ({:.2})",
        weak_prior,
        strong_prior
    );
}

#[test]
fn test_fruit_advantage_unflag_spanish_santiago_and_min_1_floor() {
    use crate::data::{ApType, SpaceCategory};
    use crate::rules::{
        capture_ar_start_snapshot, collect_public_action_logs, compute_shift_cost_breakdown,
        record_ap_audit_action, ApAuditRound,
    };

    let data = load_repo_data();
    let fruit_adv = *data.advantage_by_name.get("Fruit").unwrap();
    let santiago = data.space_idx("Space_081").unwrap(); // Santiago (Caribbean Market, cost 2, starting Spain)
    let havana = data.space_idx("Space_075").unwrap();   // Havana (Caribbean Market, cost 2, starting Spain)
    let santiago_anchor = data.spaces[santiago]
        .adjacent
        .iter()
        .copied()
        .find(|&nb| matches!(data.spaces[nb].category, SpaceCategory::Naval | SpaceCategory::Territory | SpaceCategory::Fort))
        .unwrap_or(data.spaces[santiago].adjacent[0]);

    let mut state = GameState::new(&data, 9990);
    state.turn = 4;
    state.era = Era::Empire;
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    state.active_player = Faction::Britain;
    state.action_round = 1;
    state.phase = Phase::ActionRoundSelectTile;

    // Ensure Santiago and Havana are Spanish-flagged and Britain has a valid Market connection to Santiago
    state.spaces[santiago].alignment = Alignment::Spain;
    state.spaces[santiago].conflict_markers = 0;
    state.spaces[havana].alignment = Alignment::Spain;
    state.spaces[havana].conflict_markers = 0;
    if data.spaces[santiago_anchor].category == SpaceCategory::Naval {
        state.spaces[santiago_anchor].squadron = Some(Faction::Britain);
    } else {
        state.spaces[santiago_anchor].alignment = Alignment::Britain;
        state.spaces[santiago_anchor].conflict_markers = 0;
    }

    // Give Britain Fruit Advantage ready to activate
    state.advantages[fruit_adv].owner = Some(Faction::Britain);
    state.advantages[fruit_adv].is_face_up = true;
    state.advantages[fruit_adv].acquired_this_turn = false;
    state.advantages[fruit_adv].is_exhausted = false;

    let mut ledger: Vec<ApAuditRound> = Vec::new();
    let tile_idx = state.available_tiles[0];
    let before_draft = state.clone();
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx }).unwrap();
    record_ap_audit_action(&mut ledger, &before_draft, &state, &Action::DraftInvestmentTile { tile_idx }, &data);
    if state.phase == Phase::ActionRoundPlayEvent {
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
    }
    state.major_ap_type = Some(ApType::Economic);
    state.major_ap_remaining = 3;
    state.minor_ap_type = Some(ApType::Diplomacy);
    state.minor_ap_remaining = 0;
    state.bonus_economic = 0;
    state.sync_ap_totals();
    capture_ar_start_snapshot(&mut state, &data);

    // 1. Before activating Fruit: unflagging Spanish Santiago costs its printed 2 EP
    let bd_before = compute_shift_cost_breakdown(&state, Faction::Britain, santiago, &data);
    assert_eq!(bd_before.total_cost, 2);
    assert_eq!(bd_before.advantage_discount, 0);

    // 2. Activate Fruit (-1 EP to unflag in Caribbean) -> Spanish Santiago drops from 2 EP -> 1 EP!
    let before_fruit = state.clone();
    apply_action(&mut state, &data, &Action::ActivateAdvantage { advantage_idx: fruit_adv }).unwrap();
    record_ap_audit_action(&mut ledger, &before_fruit, &state, &Action::ActivateAdvantage { advantage_idx: fruit_adv }, &data);

    let bd_after = compute_shift_cost_breakdown(&state, Faction::Britain, santiago, &data);
    assert_eq!(bd_after.advantage_discount, 1, "Fruit MUST grant -1 EP discount on Spanish-flagged Santiago!");
    assert_eq!(bd_after.total_cost, 1, "Unflagging Spanish Santiago with Fruit MUST cost 1 EP (not 2 EP)!");

    // 3. Unflag Spanish Santiago -> spends exactly 1 EP (3 -> 2), turns Neutral, logs Fruit discount in Log & AP Audit!
    let before_shift = state.clone();
    let shift_act = Action::ShiftSpace { space_idx: santiago, ap_type: ApType::Economic };
    apply_action(&mut state, &data, &shift_act).unwrap();
    let logs = collect_public_action_logs(&before_shift, &state, &shift_act, &data);
    record_ap_audit_action(&mut ledger, &before_shift, &state, &shift_act, &data);

    assert_eq!(state.econ_ap, 2, "Unflagging Spanish Santiago with Fruit must deduct exactly 1 EP (3 -> 2)");
    assert_eq!(state.spaces[santiago].alignment, Alignment::Neutral, "Rule 12.1: Unflagging Spanish Santiago removes the Spanish flag (Spain -> Neutral)");
    assert!(
        logs.iter().any(|l| l.contains("Britain unflags Santiago") && l.contains("1 EP") && l.contains("Fruit")),
        "Public log must show unflagging Santiago with Fruit discount, got: {:?}",
        logs
    );
    let shift_step = ledger[0]
        .steps
        .iter()
        .find(|s| s.action_label == "Unflag Santiago")
        .expect("AP Audit Ledger must log 'Unflag Santiago'");
    assert!(
        shift_step.cost_breakdown.contains("Fruit") && shift_step.delta_econ == -1,
        "AP Audit breakdown must show Fruit -1 EP discount and delta_econ == -1, got: '{}' (delta={})",
        shift_step.cost_breakdown,
        shift_step.delta_econ
    );

    // 4. Section 5.4.2 minimum 1 EP floor: on a 1 EP Spanish Caribbean space (Conflicted Havana -> base 1 EP),
    //    Fruit STILL enforces a minimum cost of 1 EP (never 0 EP)!
    state.spaces[havana].conflict_markers = 1;
    let bd_floor = compute_shift_cost_breakdown(&state, Faction::Britain, havana, &data);
    assert_eq!(
        bd_floor.total_cost, 1,
        "Section 5.4.2: Fruit discount on a 1 EP Spanish space must enforce the 1 EP minimum floor!"
    );
}

#[test]
fn test_rule_7_6_blind_basic_and_rule_5_6_1_face_down_bonus_war_tiles_fog_of_war() {
    use crate::data::WarCode;
    use crate::{apply_action_json, free_game, free_string, get_ui_state_json, init_game, set_human_faction};
    use std::ffi::{CStr, CString};

    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let c_dir = CString::new(data_dir.to_str().unwrap()).unwrap();
    unsafe {
        let h = init_game(c_dir.as_ptr(), 76561);
        assert!(!h.is_null());

        // Enable interactive Rule 7.6 blind Basic War Tile setup for Britain (0)
        assert_eq!(set_human_faction(h, 0), 1);

        // France (AI) must ALREADY have all 4 Basic War Tiles placed (+ 1 Living Playbook Bonus tile in WSS1 = 2 tiles in Central Europe)
        {
            let eng = &*h;
            let uw = eng.state.upcoming_war.as_ref().unwrap();
            assert_eq!(uw.theaters[0].france_tile_count, 2, "AI France starts WSS1 with Basic + Living Playbook Bonus tile");
            assert_eq!(uw.theaters[1].france_tile_count, 1);
            assert_eq!(uw.theaters[2].france_tile_count, 1);
            assert_eq!(uw.theaters[3].france_tile_count, 1);
            assert_eq!(uw.theaters[0].britain_tile_count, 0, "Human Britain must start WSS with 0 Basic tiles placed until blind setup");
            assert!(eng.state.pending_basic_war_setup.is_some());
        }

        // Run SetupTurn first -> deals Turn 1 cards/tiles and pauses on pending_basic_war_setup before MinistrySelection!
        let setup_json = CString::new(r#"{"type":"SetupTurn"}"#).unwrap();
        let ptr0 = apply_action_json(h, setup_json.as_ptr());
        assert!(!ptr0.is_null());
        let snap0: serde_json::Value = serde_json::from_str(CStr::from_ptr(ptr0).to_str().unwrap()).unwrap();
        free_string(ptr0);

        let pb0 = &snap0["pending_basic_war_setup"];
        assert!(!pb0.is_null(), "Rule 7.6: Turn 1 WSS must expose pending_basic_war_setup after SetupTurn");
        assert_eq!(pb0["faction"], "Britain");
        assert_eq!(pb0["required_count"], 4);
        assert_eq!(pb0["face_down_count"], 16);
        assert_eq!(pb0["placed_count"], 0);
        assert_eq!(pb0["is_complete"], false);
        assert_eq!(pb0["revealed_placed_tiles"].as_array().unwrap().len(), 0, "Basic tiles must remain unrevealed before all 4 are placed");

        // Blindly click 4 face-down Basic War Tiles into Theater 1 -> 2 -> 3 -> 4
        let mut basic_picked_ids: Vec<usize> = Vec::new();
        for pick_i in 0..4usize {
            let pick_act = CString::new(format!(r#"{{"type":"PickBasicWarTile","pool_slot_idx":{}}}"#, pick_i)).unwrap();
            let ptr = apply_action_json(h, pick_act.as_ptr());
            assert!(!ptr.is_null());
            let snap: serde_json::Value = serde_json::from_str(CStr::from_ptr(ptr).to_str().unwrap()).unwrap();
            free_string(ptr);

            let pb = &snap["pending_basic_war_setup"];
            assert_eq!(pb["placed_count"], pick_i + 1);
            assert_eq!(pb["face_down_count"], 16 - (pick_i + 1));
            if pick_i < 3 {
                assert_eq!(pb["is_complete"], false);
                assert_eq!(
                    pb["revealed_placed_tiles"].as_array().unwrap().len(),
                    0,
                    "Rule 7.6: Placed Basic tiles must NOT be revealed until all 4 are placed (pick {})",
                    pick_i + 1
                );
            } else {
                // After 4th pick: all 4 placed Basic War Tiles are revealed privately to Britain!
                assert_eq!(pb["is_complete"], true);
                let revealed = pb["revealed_placed_tiles"].as_array().unwrap();
                assert_eq!(revealed.len(), 4, "All 4 placed Basic War Tiles must now be revealed privately");
                for item in revealed {
                    basic_picked_ids.push(item["tile_idx"].as_u64().unwrap() as usize);
                }
            }
        }

        // Confirm Basic War Tile setup -> closes modal and leaves 12 Basic tiles in remaining_basic_pool
        let confirm_json = CString::new(r#"{"type":"ConfirmBasicWarSetup"}"#).unwrap();
        let ptr_conf = apply_action_json(h, confirm_json.as_ptr());
        assert!(!ptr_conf.is_null());
        let snap_conf: serde_json::Value = serde_json::from_str(CStr::from_ptr(ptr_conf).to_str().unwrap()).unwrap();
        free_string(ptr_conf);
        assert!(snap_conf["pending_basic_war_setup"].is_null());

        {
            let eng = &*h;
            let uw = eng.state.upcoming_war.as_ref().unwrap();
            for i in 0..4 {
                assert_eq!(uw.theaters[i].britain_tile_count, 1);
                assert_eq!(uw.theaters[i].britain_tiles[0], basic_picked_ids[i]);
            }
            assert_eq!(uw.remaining_basic_pool[0].len(), 12);
        }

        // Now test Rule 5.6.1 Bonus War Tile face-down draw -> reveal -> theater assignment -> 2-tile overflow
        {
            let eng = &mut *h;
            eng.state.phase = Phase::ActionRoundSpendAp;
            eng.state.active_player = Faction::Britain;
            eng.state.action_round = 1;
            eng.state.major_ap_type = Some(crate::data::ApType::Military);
            eng.state.major_ap_remaining = 6;
            eng.state.mil_ap = 6;
            // Record a starting AP audit round for AR 1
            let tile_idx = 0;
            eng.ap_audit_rounds.push(crate::rules::ApAuditRound {
                turn: 1,
                action_round: 1,
                faction: Faction::Britain,
                tile_summary: format!("Tile {}", tile_idx),
                accrued_summary: "Major: 6 MP".into(),
                start_dip: 0,
                start_mil: 6,
                start_econ: 0,
                steps: Vec::new(),
            });
        }

        let mut bonus_picked_ids: Vec<usize> = Vec::new();
        for draw_i in 0..3usize {
            let buy_c = CString::new(r#"{"type":"BuyBonusWarTile"}"#).unwrap();
            let p_buy = apply_action_json(h, buy_c.as_ptr());
            assert!(!p_buy.is_null());
            let v_buy: serde_json::Value = serde_json::from_str(CStr::from_ptr(p_buy).to_str().unwrap()).unwrap();
            free_string(p_buy);
            assert_eq!(v_buy["pending_bonus_war_tile"]["is_picked"], false);
            assert_eq!(v_buy["pending_bonus_war_tile"]["face_down_count"], 12 - draw_i);
            assert_eq!(v_buy["pending_bonus_war_tile"]["name"], "");

            let pick_c = CString::new(r#"{"type":"PickBonusWarTile","pool_slot_idx":1}"#).unwrap();
            let p_pick = apply_action_json(h, pick_c.as_ptr());
            assert!(!p_pick.is_null());
            let v_pick: serde_json::Value = serde_json::from_str(CStr::from_ptr(p_pick).to_str().unwrap()).unwrap();
            free_string(p_pick);
            assert_eq!(v_pick["pending_bonus_war_tile"]["is_picked"], true);
            let tid = v_pick["pending_bonus_war_tile"]["tile_idx"].as_u64().unwrap() as usize;
            bonus_picked_ids.push(tid);

            let place_json = if draw_i < 2 {
                r#"{"type":"PlaceBonusWarTile","theater_idx":0}"#.to_string()
            } else {
                // 3rd draw into 2/2 Theater 0 bumps the 1st Bonus tile to Theater 2!
                format!(
                    r#"{{"type":"PlaceBonusWarTile","theater_idx":0,"bump_tile_idx":{},"relocate_theater_idx":2}}"#,
                    bonus_picked_ids[0]
                )
            };
            let place_c = CString::new(place_json).unwrap();
            let p_place = apply_action_json(h, place_c.as_ptr());
            assert!(!p_place.is_null());
            free_string(p_place);
        }

        // STRICT FOG OF WAR AUDIT: Zero drawn Basic or Bonus War Tile names (or strength prefixes like "(+2)")
        // may appear anywhere in public_log OR ap_audit_rounds!
        {
            let eng = &*h;
            let all_logs = eng.public_log.join("\n");
            let all_audit = serde_json::to_string(&eng.ap_audit_rounds).unwrap();
            assert!(all_logs.contains("Britain draws a Basic War Tile into Theater 1"));
            assert!(all_logs.contains("Britain draws a Basic War Tile into Theater 4"));
            assert!(all_logs.contains("Britain assigns 1 Bonus War Tile to Theater 1"));
            assert!(all_logs.contains("relocating 1 Bonus War Tile to Theater 3"));

            for &tid in basic_picked_ids.iter().chain(bonus_picked_ids.iter()) {
                let wt = &eng.data.war_tiles[tid];
                assert!(
                    !all_logs.contains(&wt.name),
                    "FOG OF WAR VIOLATION: War Tile name '{}' leaked into public_log:\n{}",
                    wt.name,
                    all_logs
                );
                assert!(
                    !all_audit.contains(&wt.name),
                    "FOG OF WAR VIOLATION: War Tile name '{}' leaked into ap_audit_rounds:\n{}",
                    wt.name,
                    all_audit
                );
            }
        }

        // Also verify AWI (3 theaters) requires exactly 3 blind Basic War Tile picks!
        {
            let eng = &mut *h;
            eng.state.turn = 5;
            eng.state.phase = Phase::MinistrySelection;
            eng.state.setup_upcoming_war(WarCode::Awi, &eng.data);
        }
        let ui_awi_ptr = get_ui_state_json(h);
        let ui_awi: serde_json::Value = serde_json::from_str(CStr::from_ptr(ui_awi_ptr).to_str().unwrap()).unwrap();
        free_string(ui_awi_ptr);
        assert_eq!(ui_awi["pending_basic_war_setup"]["required_count"], 3);
        assert_eq!(ui_awi["pending_basic_war_setup"]["theater_names"].as_array().unwrap().len(), 3);

        for _ in 0..3 {
            let pick_c = CString::new(r#"{"type":"PickBasicWarTile","pool_slot_idx":0}"#).unwrap();
            let p = apply_action_json(h, pick_c.as_ptr());
            assert!(!p.is_null());
            free_string(p);
        }
        let ui_awi2_ptr = get_ui_state_json(h);
        let ui_awi2: serde_json::Value = serde_json::from_str(CStr::from_ptr(ui_awi2_ptr).to_str().unwrap()).unwrap();
        free_string(ui_awi2_ptr);
        assert_eq!(ui_awi2["pending_basic_war_setup"]["is_complete"], true);
        assert_eq!(ui_awi2["pending_basic_war_setup"]["revealed_placed_tiles"].as_array().unwrap().len(), 3);

        free_game(h);
    }
}

#[test]
fn test_rule_5_3_4_multi_region_surcharge_per_ap_type_subregions_and_non_regional() {
    use crate::data::{Alignment, ApType, Region, SpaceCategory};
    use crate::rules::{
        capture_ar_start_snapshot, collect_public_action_logs, compute_shift_cost_breakdown,
        format_space_action_hint, record_ap_audit_action, ApAuditRound,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 5340);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    state.action_round = 1;
    state.major_ap_type = Some(ApType::Economic);
    state.major_ap_remaining = 12;
    state.minor_ap_type = Some(ApType::Diplomacy);
    state.minor_ap_remaining = 4;
    state.minor_ap_used = false;
    state.bonus_military = 6;
    state.sync_ap_totals();
    state.tracks_mut(Faction::Britain).debt = 2;

    // Pick concrete Markets across North America, Caribbean (2 markets), and India (2 sub-region markets),
    // plus a European Political space, all connected via British Naval/Territory supply anchors!
    let find_market = |region: Region, skip: usize| -> usize {
        data.map_space_indices
            .iter()
            .copied()
            .filter(|&i| {
                data.spaces[i].category == SpaceCategory::Market
                    && data.spaces[i].region == region
                    && data.spaces[i].era_restriction.is_none()
            })
            .nth(skip)
            .expect("Expected Market in region")
    };
    let na_mkt = find_market(Region::NorthAmerica, 0);
    let car_mkt_1 = find_market(Region::Caribbean, 0);
    let car_mkt_2 = find_market(Region::Caribbean, 1);
    let ind_mkt_1 = find_market(Region::India, 0);
    let ind_mkt_2 = find_market(Region::India, 4);
    let eur_pol = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&i| {
            data.spaces[i].category == SpaceCategory::Political
                && data.spaces[i].region == Region::Europe
                && data.spaces[i].era_restriction.is_none()
                && state.spaces[i].alignment == Alignment::Neutral
        })
        .expect("Expected neutral European Political space");

    // Ensure every test Market is neutral, un-conflicted, and has a valid Start-of-AR British anchor
    for m_idx in [na_mkt, car_mkt_1, car_mkt_2, ind_mkt_1, ind_mkt_2] {
        state.spaces[m_idx].alignment = Alignment::Neutral;
        state.spaces[m_idx].conflict_markers = 0;
        let anchor = data.spaces[m_idx].adjacent.iter().copied().find(|&nb| {
            matches!(
                data.spaces[nb].category,
                SpaceCategory::Territory | SpaceCategory::Fort | SpaceCategory::Naval | SpaceCategory::Market
            )
        }).expect("Market must have adjacent supply space");
        match data.spaces[anchor].category {
            SpaceCategory::Naval => state.spaces[anchor].squadron = Some(Faction::Britain),
            _ => {
                state.spaces[anchor].alignment = Alignment::Britain;
                state.spaces[anchor].conflict_markers = 0;
            }
        }
        // Make sure anchor is not isolated if it is a Market
        if data.spaces[anchor].category == SpaceCategory::Market {
            if let Some(&nav) = data.spaces[anchor].adjacent.iter().find(|&&n| {
                matches!(data.spaces[n].category, SpaceCategory::Territory | SpaceCategory::Fort | SpaceCategory::Naval)
            }) {
                if data.spaces[nav].category == SpaceCategory::Naval {
                    state.spaces[nav].squadron = Some(Faction::Britain);
                } else {
                    state.spaces[nav].alignment = Alignment::Britain;
                }
            }
        }
    }
    capture_ar_start_snapshot(&mut state, &data);

    let mut ledger = vec![ApAuditRound {
        turn: 1,
        action_round: 1,
        faction: Faction::Britain,
        tile_summary: "Rule 5.3.4 Test Tile".into(),
        accrued_summary: "Major: 12 EP | Minor: 4 DP".into(),
        start_dip: state.dip_ap,
        start_mil: state.mil_ap,
        start_econ: state.econ_ap,
        steps: Vec::new(),
    }];

    // (a) 1st Region for EP (North America) -> +0 surcharge!
    let bd_na = compute_shift_cost_breakdown(&state, Faction::Britain, na_mkt, &data);
    assert_eq!(bd_na.multi_region_surcharge, 0, "1st Region for EP must incur +0 surcharge");
    let ep_before = state.econ_ap;
    apply_action(&mut state, &data, &Action::ShiftSpace { space_idx: na_mkt, ap_type: ApType::Economic }).unwrap();
    assert_eq!(state.econ_ap, ep_before - bd_na.base_cost);
    assert_eq!(state.ar_visited_regions_by_ap[ApType::Economic.idx()], Region::NorthAmerica.bit());
    assert_eq!(state.ar_visited_regions_by_ap[ApType::Diplomacy.idx()], 0);
    assert_eq!(state.ar_visited_regions_by_ap[ApType::Military.idx()], 0);

    // (c) Switching Region with a DIFFERENT AP type (Minor DP in Europe after Major EP in NA) -> +0 surcharge!
    let bd_eur_dp = compute_shift_cost_breakdown(&state, Faction::Britain, eur_pol, &data);
    assert_eq!(
        bd_eur_dp.multi_region_surcharge, 0,
        "Rule 5.3.4 is tracked per AP type: 1st Region for DP (Europe) must incur +0 surcharge after EP in North America"
    );
    let dp_before = state.dip_ap;
    apply_action(&mut state, &data, &Action::ShiftSpace { space_idx: eur_pol, ap_type: ApType::Diplomacy }).unwrap();
    assert_eq!(state.ar_visited_regions_by_ap[ApType::Diplomacy.idx()], Region::Europe.bit());
    // Note: Minor DP is single-expenditure (Rule 5.3.2), verify DP did not get blocked by a false surcharge
    assert!(dp_before >= bd_eur_dp.base_cost);

    // (e) Non-regional purchases (ReduceDebt 2 EP, BuyBonusWarTile 2 MP) must NOT incur surcharge or alter visited regions!
    let visited_before_nonreg = state.ar_visited_regions_by_ap;
    let ep_pre_debt = state.econ_ap;
    apply_action(&mut state, &data, &Action::ReduceDebt { ap_type: ApType::Economic }).unwrap();
    assert_eq!(state.econ_ap, ep_pre_debt - 2, "ReduceDebt (2 EP) must NOT incur multi-region surcharge");
    assert_eq!(state.ar_visited_regions_by_ap, visited_before_nonreg, "ReduceDebt must NOT alter region tracker");

    let mp_pre_bwt = state.mil_ap;
    apply_action(&mut state, &data, &Action::BuyBonusWarTile).unwrap();
    apply_action(&mut state, &data, &Action::PickBonusWarTile { pool_slot_idx: 0 }).unwrap();
    apply_action(&mut state, &data, &Action::PlaceBonusWarTile { theater_idx: 0, bump_tile_idx: None, relocate_theater_idx: None }).unwrap();
    assert_eq!(state.mil_ap, mp_pre_bwt - 2, "BuyBonusWarTile (2 MP) must NOT incur multi-region surcharge");
    assert_eq!(state.ar_visited_regions_by_ap, visited_before_nonreg, "BuyBonusWarTile must NOT alter region tracker");

    // (b) 2nd Region for EP (Caribbean) -> +1 surcharge on entry, +0 on 2nd action inside Caribbean!
    let bd_car1 = compute_shift_cost_breakdown(&state, Faction::Britain, car_mkt_1, &data);
    assert_eq!(bd_car1.multi_region_surcharge, 1, "Entering 2nd Region (Caribbean) with EP must charge +1 EP");
    assert_eq!(bd_car1.total_cost, bd_car1.base_cost + 1);
    let hint_car1 = format_space_action_hint(
        &state,
        Faction::Britain,
        &Action::ShiftSpace { space_idx: car_mkt_1, ap_type: ApType::Economic },
        &data,
    )
    .expect("Expected space action hint");
    assert!(hint_car1.contains("Rule 5.3.4"), "Hover tooltip hint must show Rule 5.3.4 surcharge, got: {}", hint_car1);

    let before_car1 = state.clone();
    let act_car1 = Action::ShiftSpace { space_idx: car_mkt_1, ap_type: ApType::Economic };
    apply_action(&mut state, &data, &act_car1).unwrap();
    let car1_logs = collect_public_action_logs(&before_car1, &state, &act_car1, &data);
    record_ap_audit_action(&mut ledger, &before_car1, &state, &act_car1, &data);
    assert!(
        car1_logs.iter().any(|l| l.contains("Multi-Region")),
        "Public log must note +1 Multi-Region surcharge: {:?}",
        car1_logs
    );
    assert!(
        ledger[0].steps.last().unwrap().cost_breakdown.contains("Rule 5.3.4"),
        "AP Audit Ledger must show Rule 5.3.4 breakdown: {}",
        ledger[0].steps.last().unwrap().cost_breakdown
    );

    // 2nd EP action inside the ALREADY-ENTERED 2nd Region (Caribbean) -> +0 surcharge!
    let bd_car2 = compute_shift_cost_breakdown(&state, Faction::Britain, car_mkt_2, &data);
    assert_eq!(bd_car2.multi_region_surcharge, 0, "Additional EP action inside already-entered Caribbean must incur +0 surcharge");
    apply_action(&mut state, &data, &Action::ShiftSpace { space_idx: car_mkt_2, ap_type: ApType::Economic }).unwrap();

    // (d) 3rd Region (India) -> +1 on entry, then sub-region move inside India (ind_mkt_1 -> ind_mkt_2) -> +0 surcharge!
    state.major_ap_remaining = 8;
    state.sync_ap_totals();
    let bd_ind1 = compute_shift_cost_breakdown(&state, Faction::Britain, ind_mkt_1, &data);
    assert_eq!(bd_ind1.multi_region_surcharge, 1, "Entering 3rd Region (India) with EP must charge +1 EP");
    apply_action(&mut state, &data, &Action::ShiftSpace { space_idx: ind_mkt_1, ap_type: ApType::Economic }).unwrap();

    let bd_ind2 = compute_shift_cost_breakdown(&state, Faction::Britain, ind_mkt_2, &data);
    assert_eq!(bd_ind2.multi_region_surcharge, 0, "Sub-region move inside top-level India must incur +0 surcharge");
    apply_action(&mut state, &data, &Action::ShiftSpace { space_idx: ind_mkt_2, ap_type: ApType::Economic }).unwrap();

    // (f) EndActionRound resets per-AP-type Region tracker completely
    apply_action(&mut state, &data, &Action::EndActionRound).unwrap();
    assert_eq!(state.ar_visited_regions_by_ap, [0, 0, 0], "EndActionRound must clear Rule 5.3.4 region tracker");
}

#[test]
fn test_section_5_6_3_and_5_6_4_fort_build_start_of_ar_and_repair_costs() {
    use crate::data::{Alignment, ApType};
    use crate::rules::{
        capture_ar_start_snapshot, collect_public_action_logs, fort_action_cost,
        format_space_action_hint, record_ap_audit_action, ApAuditRound,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 5634);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    state.action_round = 1;

    let louisbourg = data.space_idx("Space_011").unwrap(); // North America Fort, printed cost 3
    let halifax = data.space_idx("Space_010").unwrap(); // North America Fort adjacent to Louisbourg
    let champlain = data.space_idx("Space_008").unwrap(); // North America Fort, printed cost 4
    let arcot = data.space_idx("Space_104").unwrap(); // India Fort, printed cost 2
    let adj_market = data.spaces[louisbourg]
        .adjacent
        .iter()
        .copied()
        .find(|&i| data.spaces[i].category == crate::data::SpaceCategory::Market)
        .expect("Louisbourg must have an adjacent Market");
    let adj_naval = data.spaces[louisbourg]
        .adjacent
        .iter()
        .copied()
        .find(|&i| data.spaces[i].category == crate::data::SpaceCategory::Naval)
        .expect("Louisbourg must have an adjacent Naval space");
    let adj_territory = data.spaces[louisbourg]
        .adjacent
        .iter()
        .copied()
        .find(|&i| data.spaces[i].category == crate::data::SpaceCategory::Territory)
        .unwrap_or_else(|| {
            data.spaces[champlain]
                .adjacent
                .iter()
                .copied()
                .find(|&i| data.spaces[i].category == crate::data::SpaceCategory::Territory)
                .expect("Fort must have an adjacent Territory")
        });

    // Clear all adjacent spaces to Louisbourg & Champlain Valley
    for &sp in &[louisbourg, halifax, champlain, arcot, adj_market, adj_naval, adj_territory] {
        state.spaces[sp].alignment = Alignment::Neutral;
        state.spaces[sp].fort_damaged = false;
        state.spaces[sp].squadron = None;
        state.spaces[sp].conflict_markers = 0;
    }
    for &nb in &data.spaces[louisbourg].adjacent {
        state.spaces[nb].alignment = Alignment::Neutral;
        state.spaces[nb].squadron = None;
        state.spaces[nb].conflict_markers = 0;
    }

    // Start-of-AR snapshot: Britain controls NO space adjacent to Louisbourg (except test adjacent Fort Halifax)!
    state.spaces[halifax].alignment = Alignment::Britain;
    capture_ar_start_snapshot(&mut state, &data);
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 10;
    state.sync_ap_totals();

    // (a0) Another adjacent Fort (Halifax) controlled even at Start of AR must NEVER unlock building Louisbourg!
    assert_eq!(
        fort_action_cost(&state, Faction::Britain, louisbourg, &data),
        None,
        "Section 5.6.3: Another adjacent Fort (Halifax) must NOT unlock building Louisbourg!"
    );
    state.spaces[halifax].alignment = Alignment::Neutral;
    capture_ar_start_snapshot(&mut state, &data);

    // (a1) Grabbing a connecting Market DURING the current AR must NOT allow building Louisbourg in this AR!
    state.spaces[adj_market].alignment = Alignment::Britain;
    assert_eq!(
        fort_action_cost(&state, Faction::Britain, louisbourg, &data),
        None,
        "Section 5.6.3: Market flagged during the current AR must NOT unlock building an adjacent Fort!"
    );
    assert!(
        apply_action(&mut state, &data, &Action::BuildOrRepairFort { space_idx: louisbourg }).is_err()
    );

    // (a2) Deploying a Squadron or taking a Territory DURING the current AR also must NOT unlock Fort building this AR!
    state.spaces[adj_market].alignment = Alignment::Neutral;
    state.spaces[adj_naval].squadron = Some(Faction::Britain);
    state.spaces[adj_territory].alignment = Alignment::Britain;
    assert_eq!(
        fort_action_cost(&state, Faction::Britain, louisbourg, &data),
        None,
        "Section 5.6.3: Naval Squadron or Territory acquired during the current AR must NOT unlock building a Fort!"
    );

    // (a3) Undamaged opposing Fort can NEVER be taken during a Peace Turn!
    state.spaces[louisbourg].alignment = Alignment::France;
    state.spaces[louisbourg].fort_damaged = false;
    capture_ar_start_snapshot(&mut state, &data);
    assert_eq!(
        fort_action_cost(&state, Faction::Britain, louisbourg, &data),
        None,
        "Section 5.6.3: Undamaged opposing Fort must never be takeable in a Peace Turn"
    );

    // (b) Next Action Round: connected Market/Naval/Territory controlled at Start of AR DOES allow building Louisbourg (3 MP)!
    state.spaces[louisbourg].alignment = Alignment::Neutral;
    state.spaces[adj_naval].squadron = None;
    state.spaces[adj_territory].alignment = Alignment::Neutral;
    state.spaces[adj_market].alignment = Alignment::Britain;
    capture_ar_start_snapshot(&mut state, &data);

    // Conflict marker on the Start-of-AR Market blocks Fort building (Section 3.8)!
    state.spaces[adj_market].conflict_markers = 1;
    assert_eq!(fort_action_cost(&state, Faction::Britain, louisbourg, &data), None);
    state.spaces[adj_market].conflict_markers = 0;

    assert_eq!(fort_action_cost(&state, Faction::Britain, louisbourg, &data), Some(3));
    let mp_pre_build = state.mil_ap;
    apply_action(&mut state, &data, &Action::BuildOrRepairFort { space_idx: louisbourg }).unwrap();
    assert_eq!(state.mil_ap, mp_pre_build - 3);
    assert_eq!(state.spaces[louisbourg].alignment, Alignment::Britain);
    assert!(!state.spaces[louisbourg].fort_damaged);

    // (c) Section 5.6.4 — Friendly Damaged Fort Repair costs printed_cost - 1 (min 1 MP)!
    // Clear Region tracker for clean isolated cost assertions on Louisbourg (3 -> 2), Champlain (4 -> 3), Arcot (2 -> 1)
    state.ar_visited_regions_by_ap = [0; 3];
    state.spaces[louisbourg].alignment = Alignment::Britain;
    state.spaces[louisbourg].fort_damaged = true;
    state.spaces[champlain].alignment = Alignment::Britain;
    state.spaces[champlain].fort_damaged = true;
    state.spaces[arcot].alignment = Alignment::Britain;
    state.spaces[arcot].fort_damaged = true;

    assert_eq!(fort_action_cost(&state, Faction::Britain, louisbourg, &data), Some(2), "Friendly repair Louisbourg (3) = 2 MP");
    assert_eq!(fort_action_cost(&state, Faction::Britain, champlain, &data), Some(3), "Friendly repair Champlain (4) = 3 MP");
    assert_eq!(fort_action_cost(&state, Faction::Britain, arcot, &data), Some(1), "Friendly repair Arcot (2) = 1 MP");

    let mut ledger = vec![ApAuditRound {
        turn: 1,
        action_round: 1,
        faction: Faction::Britain,
        tile_summary: "Fort Rules Test".into(),
        accrued_summary: "Major: 10 MP".into(),
        start_dip: 0,
        start_mil: 10,
        start_econ: 0,
        steps: Vec::new(),
    }];
    let hint_rep = format_space_action_hint(&state, Faction::Britain, &Action::BuildOrRepairFort { space_idx: louisbourg }, &data)
        .expect("Expected friendly repair tooltip hint");
    assert!(hint_rep.contains("Printed 3 - 1 = 2"), "Tooltip must show Printed 3 - 1 = 2, got: {}", hint_rep);

    let before_rep = state.clone();
    apply_action(&mut state, &data, &Action::BuildOrRepairFort { space_idx: louisbourg }).unwrap();
    assert!(!state.spaces[louisbourg].fort_damaged);
    assert_eq!(before_rep.mil_ap - state.mil_ap, 2);
    let rep_logs = collect_public_action_logs(&before_rep, &state, &Action::BuildOrRepairFort { space_idx: louisbourg }, &data);
    record_ap_audit_action(&mut ledger, &before_rep, &state, &Action::BuildOrRepairFort { space_idx: louisbourg }, &data);
    assert!(rep_logs.iter().any(|l| l.contains("Printed - 1")));
    assert!(ledger[0].steps.last().unwrap().cost_breakdown.contains("Printed 3 - 1 = 2"));

    // (d) Section 5.6.4 — Opposing Damaged Fort requires connected un-conflicted Squadron or Market,
    //     costs printed_cost + 1 (Louisbourg = 3 + 1 = 4 MP), removes damage, and transfers control!
    state.ar_visited_regions_by_ap = [0; 3];
    state.spaces[louisbourg].alignment = Alignment::France;
    state.spaces[louisbourg].fort_damaged = true;
    state.spaces[adj_market].alignment = Alignment::Neutral;
    state.spaces[adj_naval].squadron = None;
    state.spaces[adj_territory].alignment = Alignment::Britain; // Territory alone does NOT qualify for opposing damaged Fort capture!
    assert_eq!(
        fort_action_cost(&state, Faction::Britain, louisbourg, &data),
        None,
        "Section 5.6.4: Opposing damaged Fort requires connected Squadron or Market (not Territory alone)"
    );

    // Connected un-conflicted Squadron enables capture-repair for 3 + 1 = 4 MP!
    state.spaces[adj_naval].squadron = Some(Faction::Britain);
    assert_eq!(fort_action_cost(&state, Faction::Britain, louisbourg, &data), Some(4));
    let hint_cap = format_space_action_hint(&state, Faction::Britain, &Action::BuildOrRepairFort { space_idx: louisbourg }, &data)
        .expect("Expected enemy capture-repair tooltip hint");
    assert!(hint_cap.contains("Printed 3 + 1 = 4"), "Tooltip must show Printed 3 + 1 = 4, got: {}", hint_cap);

    let before_cap = state.clone();
    apply_action(&mut state, &data, &Action::BuildOrRepairFort { space_idx: louisbourg }).unwrap();
    assert_eq!(before_cap.mil_ap - state.mil_ap, 4);
    assert_eq!(state.spaces[louisbourg].alignment, Alignment::Britain, "Opposing damaged Fort must flip control to repairing player");
    assert!(!state.spaces[louisbourg].fort_damaged, "Opposing damaged Fort must have Damaged marker removed");
    let cap_logs = collect_public_action_logs(&before_cap, &state, &Action::BuildOrRepairFort { space_idx: louisbourg }, &data);
    record_ap_audit_action(&mut ledger, &before_cap, &state, &Action::BuildOrRepairFort { space_idx: louisbourg }, &data);
    assert!(cap_logs.iter().any(|l| l.contains("Printed + 1")));
    assert!(ledger[0].steps.last().unwrap().cost_breakdown.contains("Printed 3 + 1 = 4"));
}

#[test]
fn test_ev21_co_hong_system_random_os_entropy_global_demand_replacement() {
    use crate::data::{ApType, Commodity};
    use crate::rules::{collect_public_action_logs, record_ap_audit_action, ApAuditRound};
    use crate::state::CardZone;
    use std::collections::HashSet;

    let data = load_repo_data();
    let ev21_idx = data
        .event_cards
        .iter()
        .find(|c| c.number == 21)
        .expect("EV_21 Co-Hong System must exist")
        .idx;

    let mut base = GameState::new(&data, 2121);
    apply_action(&mut base, &data, &Action::SetupTurn).unwrap();
    base.turn = 3;
    base.era = crate::data::Era::Empire;
    base.phase = Phase::ActionRoundPlayEvent;
    base.active_player = Faction::Britain;
    base.action_round = 1;
    base.can_play_event = true;
    base.major_ap_type = Some(ApType::Diplomacy);
    base.major_ap_remaining = 3;
    base.sync_ap_totals();
    base.card_zones[ev21_idx] = CardZone::InBritainHand;

    // Fix the 3 active Global Demand tiles -> remaining un-drawn pool is strictly {Spice, Sugar, Cotton}
    let initial_gd = vec![Commodity::Furs, Commodity::Tobacco, Commodity::Fish];
    let expected_remaining: HashSet<Commodity> = [Commodity::Spice, Commodity::Sugar, Commodity::Cotton]
        .into_iter()
        .collect();
    base.global_demand = initial_gd.clone();

    let mut seen_replacements: HashSet<Commodity> = HashSet::new();
    let mut verified_logs = false;

    for _ in 0..48 {
        let mut st = base.clone();
        let before = st.clone();
        let play_act = Action::PlayEventCard {
            card_idx: ev21_idx,
            pay_tp: false,
            target_space_idx: None,
        };
        apply_action(&mut st, &data, &play_act).unwrap();

        assert_eq!(st.global_demand.len(), 3, "Global Demand display must remain 3 tiles");
        let unique_gd: HashSet<Commodity> = st.global_demand.iter().copied().collect();
        assert_eq!(
            unique_gd.len(),
            3,
            "EV_21 Co-Hong System must NEVER duplicate an active Global Demand commodity: {:?}",
            st.global_demand
        );

        let diffs: Vec<(usize, Commodity, Commodity)> = before
            .global_demand
            .iter()
            .zip(st.global_demand.iter())
            .enumerate()
            .filter(|(_, (o, n))| o != n)
            .map(|(i, (&o, &n))| (i, o, n))
            .collect();
        assert_eq!(diffs.len(), 1, "EV_21 must replace exactly 1 active Global Demand tile");
        let (_, _old_c, new_c) = diffs[0];
        assert!(
            expected_remaining.contains(&new_c),
            "Replacement Global Demand tile {:?} must come strictly from remaining un-drawn pool {:?}",
            new_c,
            expected_remaining
        );
        seen_replacements.insert(new_c);

        if !verified_logs {
            let logs = collect_public_action_logs(&before, &st, &play_act, &data);
            assert!(
                logs.iter().any(|l| l.contains("Co-Hong System") && l.contains("replaced Global Demand Slot")),
                "Public log must record Co-Hong System Global Demand replacement: {:?}",
                logs
            );
            let mut ledger = vec![ApAuditRound {
                turn: 3,
                action_round: 1,
                faction: Faction::Britain,
                tile_summary: "Diplomacy 3".into(),
                accrued_summary: "Major: 3 DP".into(),
                start_dip: 3,
                start_mil: 0,
                start_econ: 0,
                steps: Vec::new(),
            }];
            record_ap_audit_action(&mut ledger, &before, &st, &play_act, &data);
            assert!(
                ledger[0]
                    .steps
                    .last()
                    .unwrap()
                    .action_label
                    .contains("Replaced Global Demand Slot"),
                "AP Audit Ledger must log Co-Hong System Global Demand replacement: {}",
                ledger[0].steps.last().unwrap().action_label
            );
            verified_logs = true;
        }
    }

    assert!(
        seen_replacements.len() >= 2,
        "OS-entropy mixing in EV_21 must produce varied draws across identical cloned states (saw only {:?})",
        seen_replacements
    );
}

#[test]
fn test_section_5_6_5_and_5_6_6_squadron_construct_and_deploy_3mp_vs_2mp_audit() {
    use crate::data::{ApType, Region, SpaceCategory};
    use crate::rules::{
        collect_public_action_logs, deploy_squadron_cost_from, deploy_squadron_total_cost,
        format_space_action_hint, record_ap_audit_action, squadron_construct_cost, ApAuditRound,
    };

    let data = load_repo_data();
    let mut state = GameState::new(&data, 5656);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::France;
    state.action_round = 1;
    state.tracks_mut(Faction::France).active_ministries = [None, None];
    state.tracks_mut(Faction::France).navy_box_squadrons = 2;
    state.tracks_mut(Faction::France).unbuilt_squadrons = 1;
    state.tracks_mut(Faction::Britain).navy_box_squadrons = 1;

    // Pick 3 Naval spaces inside the SAME Region (Caribbean) so Rule 5.3.4 surcharge is 0
    let car_navals: Vec<usize> = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&i| {
            data.spaces[i].category == SpaceCategory::Naval && data.spaces[i].region == Region::Caribbean
        })
        .collect();
    assert!(car_navals.len() >= 3, "Caribbean must have at least 3 Naval spaces");
    let nav_empty = car_navals[0];
    let nav_enemy_1 = car_navals[1];
    let nav_enemy_2 = car_navals[2];
    for &n in &car_navals {
        state.spaces[n].squadron = None;
    }
    state.spaces[nav_enemy_1].squadron = Some(Faction::Britain);
    state.spaces[nav_enemy_2].squadron = Some(Faction::Britain);

    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 12;
    state.sync_ap_totals();

    let mut ledger = vec![ApAuditRound {
        turn: 1,
        action_round: 1,
        faction: Faction::France,
        tile_summary: "Military 12 Test".into(),
        accrued_summary: "Major: 12 MP".into(),
        start_dip: 0,
        start_mil: 12,
        start_econ: 0,
        steps: Vec::new(),
    }];

    // 1. Section 5.6.5: Construct Squadron costs 4 MP base, moves 1 unbuilt -> Navy Box, and enforces pool limit!
    assert_eq!(squadron_construct_cost(&state, Faction::France, &data), 4);
    apply_action(&mut state, &data, &Action::ConstructSquadron).unwrap();
    assert_eq!(state.mil_ap, 8, "Section 5.6.5: Constructing a Squadron must cost 4 MP base");
    assert_eq!(state.tracks(Faction::France).navy_box_squadrons, 3);
    assert_eq!(state.tracks(Faction::France).unbuilt_squadrons, 0);
    assert!(
        apply_action(&mut state, &data, &Action::ConstructSquadron).is_err(),
        "Section 5.6.5: Must enforce faction Squadron counter pool limit (0 unbuilt remaining)"
    );

    // 2. Section 5.6.6: Deploying from Navy Box into Empty Naval space costs 1 MP!
    assert_eq!(deploy_squadron_cost_from(&state, Faction::France, nav_empty, None), 1);
    let act_empty = Action::DeploySquadron {
        space_idx: nav_empty,
        from_space_idx: None,
    };
    let before_empty = state.clone();
    apply_action(&mut state, &data, &act_empty).unwrap();
    assert_eq!(before_empty.mil_ap - state.mil_ap, 1);
    assert_eq!(state.spaces[nav_empty].squadron, Some(Faction::France));
    assert_eq!(state.tracks(Faction::France).navy_box_squadrons, 2);

    // 3. Section 5.6.6: Deploying from Navy Box into Opposing Squadron MUST cost 3 MP (NOT 2 MP!),
    //    return displaced enemy Squadron cleanly to Britain's Navy Box, and log 3 MP in AI AP Audit Ledger!
    assert_eq!(deploy_squadron_cost_from(&state, Faction::France, nav_enemy_1, None), 3);
    assert_eq!(deploy_squadron_total_cost(&state, Faction::France, nav_enemy_1, None, &data), 3);
    let act_box_disp = Action::DeploySquadron {
        space_idx: nav_enemy_1,
        from_space_idx: None,
    };
    let hint_box = format_space_action_hint(&state, Faction::France, &act_box_disp, &data)
        .expect("Expected Navy Box displacement tooltip hint");
    assert!(
        hint_box.contains("3 MP (From Navy Box vs Enemy Squadron)"),
        "Tooltip hint must specify 3 MP (From Navy Box vs Enemy Squadron), got: {}",
        hint_box
    );

    // Verify 2 MP is NOT enough to displace an enemy Squadron from Navy Box!
    let mut only_2mp = state.clone();
    only_2mp.major_ap_remaining = 2;
    only_2mp.sync_ap_totals();
    assert!(
        apply_action(&mut only_2mp, &data, &act_box_disp).is_err(),
        "Rule 5.6.6: 2 MP must be INSUFFICIENT to displace an opposing Squadron from the Navy Box!"
    );

    let before_box = state.clone();
    let br_box_before = state.tracks(Faction::Britain).navy_box_squadrons;
    apply_action(&mut state, &data, &act_box_disp).unwrap();
    assert_eq!(
        before_box.mil_ap - state.mil_ap,
        3,
        "Rule 5.6.6: Displacing opposing Squadron from Navy Box must deduct exactly 3 MP!"
    );
    assert_eq!(state.spaces[nav_enemy_1].squadron, Some(Faction::France));
    assert_eq!(
        state.tracks(Faction::Britain).navy_box_squadrons,
        br_box_before + 1,
        "Displaced British Squadron must return cleanly to Britain's Navy Box!"
    );
    let box_logs = collect_public_action_logs(&before_box, &state, &act_box_disp, &data);
    record_ap_audit_action(&mut ledger, &before_box, &state, &act_box_disp, &data);
    assert!(
        box_logs.iter().any(|l| l.contains("3 MP") && l.contains("From Navy Box vs Enemy Squadron")),
        "Public Action Log must record 3 MP Navy Box displacement: {:?}",
        box_logs
    );
    let box_step = ledger[0].steps.last().unwrap();
    assert_eq!(box_step.delta_mil, -3, "AI AP Audit Ledger must deduct -3 MP for Navy Box displacement");
    assert!(
        box_step.cost_breakdown.contains("3 MP (From Navy Box vs Enemy Squadron)"),
        "AI AP Audit Ledger breakdown must show 3 MP (From Navy Box vs Enemy Squadron), got: {}",
        box_step.cost_breakdown
    );

    // 4. Section 5.6.6: Relocating an On-Map Squadron (`nav_empty` -> `nav_enemy_2`) into Opposing Squadron
    //    costs 2 MP (vacating `nav_empty`, returning displaced enemy Squadron to Britain's Navy Box, and logging 2 MP)!
    assert_eq!(
        deploy_squadron_cost_from(&state, Faction::France, nav_enemy_2, Some(nav_empty)),
        2
    );
    let act_map_disp = Action::DeploySquadron {
        space_idx: nav_enemy_2,
        from_space_idx: Some(nav_empty),
    };
    let hint_map = format_space_action_hint(&state, Faction::France, &act_map_disp, &data)
        .expect("Expected on-map relocation tooltip hint");
    assert!(
        hint_map.contains("2 MP (Relocate On-Map vs Enemy Squadron)"),
        "Tooltip hint must specify 2 MP (Relocate On-Map vs Enemy Squadron), got: {}",
        hint_map
    );

    let before_map = state.clone();
    let fr_box_before = state.tracks(Faction::France).navy_box_squadrons;
    let br_box_before2 = state.tracks(Faction::Britain).navy_box_squadrons;
    apply_action(&mut state, &data, &act_map_disp).unwrap();
    assert_eq!(
        before_map.mil_ap - state.mil_ap,
        2,
        "Rule 5.6.6: Relocating on-map Squadron into opposing Squadron must cost exactly 2 MP!"
    );
    assert_eq!(state.spaces[nav_empty].squadron, None, "Relocated source Naval space must be vacated");
    assert_eq!(state.spaces[nav_enemy_2].squadron, Some(Faction::France));
    assert_eq!(state.tracks(Faction::France).navy_box_squadrons, fr_box_before, "On-map relocation must NOT consume Navy Box Squadron");
    assert_eq!(state.tracks(Faction::Britain).navy_box_squadrons, br_box_before2 + 1);

    let map_logs = collect_public_action_logs(&before_map, &state, &act_map_disp, &data);
    record_ap_audit_action(&mut ledger, &before_map, &state, &act_map_disp, &data);
    assert!(
        map_logs.iter().any(|l| l.contains("2 MP") && l.contains("Relocate On-Map vs Enemy Squadron")),
        "Public Action Log must record 2 MP on-map relocation: {:?}",
        map_logs
    );
    let map_step = ledger[0].steps.last().unwrap();
    assert_eq!(map_step.delta_mil, -2);
    assert!(
        map_step.cost_breakdown.contains("2 MP (Relocate On-Map vs Enemy Squadron)"),
        "AI AP Audit Ledger breakdown must show 2 MP (Relocate On-Map vs Enemy Squadron), got: {}",
        map_step.cost_breakdown
    );
}

#[test]
fn test_rule_6_3_debt_limit_hard_cap_overflow_and_pushdown() {
    use crate::data::ApType;
    use crate::rules::{collect_public_action_logs, record_ap_audit_action, ApAuditRound};

    let data = load_repo_data();
    let mut state = GameState::new(&data, 6301);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // (a) Voluntary Debt (TakeDebtForAp) strictly blocked at debt_limit
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::Britain;
    state.action_round = 1;
    state.selected_tile = Some(0);
    state.major_ap_type = Some(ApType::Economic);
    state.major_ap_remaining = 3;
    state.econ_ap = 3;
    state.tracks_mut(Faction::Britain).debt_limit = 6;
    state.tracks_mut(Faction::Britain).debt = 6;
    state.debt_taken_this_ar = 0;

    let legal = get_legal_actions(&state, &data);
    assert!(
        !legal.iter().any(|a| matches!(a, Action::TakeDebtForAp { .. })),
        "Rule 6.3: TakeDebtForAp must be illegal when current_debt == debt_limit"
    );
    assert!(
        apply_action(
            &mut state,
            &data,
            &Action::TakeDebtForAp {
                ap_type: ApType::Economic
            }
        )
        .is_err(),
        "Rule 6.3: apply_action must reject voluntary TakeDebtForAp at debt_limit"
    );

    // (b) Forced Debt overflow clamps at debt_limit and immediately awards 1 VP per overflow point to opponent
    state.vp = 15;
    state.tracks_mut(Faction::France).debt_limit = 6;
    state.tracks_mut(Faction::France).debt = 5;
    let (added_fr, ovf_fr) = state.add_debt(Faction::France, 3, &data);
    assert_eq!(added_fr, 1, "Only 1 Debt fits between 5 and limit 6");
    assert_eq!(ovf_fr, 2, "2 overflow points must become VP for Britain");
    assert_eq!(
        state.tracks(Faction::France).debt,
        6,
        "Rule 6.3: France current_debt must clamp at debt_limit (6)"
    );
    assert_eq!(
        state.vp, 13,
        "Britain gaining +2 VP from France overflow must move VP 15 -> 13 toward Britain (0)"
    );

    // (c) Reducing debt_limit below current_debt pushes current_debt down and awards 1 VP per point pushed down
    state.last_debt_notes.clear();
    state.vp = 15;
    state.tracks_mut(Faction::Britain).debt_limit = 6;
    state.tracks_mut(Faction::Britain).debt = 5;
    let (lim_red, push_vp) = state.reduce_debt_limit(Faction::Britain, 3, &data);
    assert_eq!(lim_red, 3);
    assert_eq!(push_vp, 2, "Limit 6->3 pushes Debt 5->3 (2 points pushed down -> +2 VP to France)");
    assert_eq!(state.tracks(Faction::Britain).debt_limit, 3);
    assert_eq!(
        state.tracks(Faction::Britain).debt,
        3,
        "Rule 6.3: current_debt must be pushed down to equal new debt_limit (3)"
    );
    assert_eq!(
        state.vp, 17,
        "France gaining +2 VP from Britain Debt Limit push-down must move VP 15 -> 17 toward France (30)"
    );
    assert!(
        state
            .last_debt_notes
            .iter()
            .any(|n| n.contains("Debt Limit Push-Down") && n.contains("5 → 3") && n.contains("+2 VP")),
        "Push-down must emit clear Rule 6.3 audit note: {:?}",
        state.last_debt_notes
    );

    // Verify Event Card ReduceOpponentDebtLimit (EV_13 Interest Payments or any card with ReduceOpponentDebtLimit)
    // logs push-down cleanly into BOTH Action Log and AI AP Audit Ledger!
    if let Some(ev_idx) = data.event_cards.iter().position(|c| {
        matches!(
            crate::effects::event_card_effect(c.number),
            crate::effects::CardEffect::ReduceOpponentDebtLimit { .. }
        )
    }) {
        let mut ev_state = GameState::new(&data, 6302);
        apply_action(&mut ev_state, &data, &Action::SetupTurn).unwrap();
        ev_state.phase = Phase::ActionRoundPlayEvent;
        ev_state.active_player = Faction::Britain;
        ev_state.action_round = 1;
        ev_state.selected_tile = Some(0);
        ev_state.card_zones[ev_idx] = CardZone::InBritainHand;
        ev_state.tracks_mut(Faction::France).debt_limit = 6;
        ev_state.tracks_mut(Faction::France).debt = 6;
        ev_state.vp = 15;

        let mut ledger: Vec<ApAuditRound> = vec![ApAuditRound {
            turn: ev_state.turn,
            action_round: ev_state.action_round,
            faction: Faction::Britain,
            tile_summary: "Test Tile".into(),
            accrued_summary: "Test".into(),
            start_dip: 0,
            start_mil: 0,
            start_econ: 3,
            steps: Vec::new(),
        }];
        let before_ev = ev_state.clone();
        let play_act = Action::PlayEventCard {
            card_idx: ev_idx,
            pay_tp: false,
            target_space_idx: None,
        };
        apply_action(&mut ev_state, &data, &play_act).unwrap();
        assert!(
            ev_state.tracks(Faction::France).debt <= ev_state.tracks(Faction::France).debt_limit,
            "Event ReduceOpponentDebtLimit must never leave debt > debt_limit"
        );
        assert!(ev_state.vp < 15, "Britain must gain VP from pushing down France's Debt at limit");

        let pub_logs = collect_public_action_logs(&before_ev, &ev_state, &play_act, &data);
        record_ap_audit_action(&mut ledger, &before_ev, &ev_state, &play_act, &data);
        assert!(
            pub_logs.iter().any(|l| l.contains("Rule 6.3 Debt Limit Push-Down")),
            "Public Action Log must record Rule 6.3 Debt Limit push-down: {:?}",
            pub_logs
        );
        assert!(
            ledger[0]
                .steps
                .last()
                .map_or(false, |s| s.cost_breakdown.contains("Rule 6.3 Debt Limit Push-Down")),
            "AI AP Audit Ledger must record Rule 6.3 Debt Limit push-down: {:?}",
            ledger[0].steps
        );
    }
}

#[test]
fn test_section_7_2_1_cp_targets_and_7_2_2_refusing_territory_conquest() {
    use crate::ai::heuristic::score_action_prior;
    use crate::rules::{collect_public_action_logs, eligible_conquest_targets};
    use crate::state::{ActiveWarResolutionState, ResolvedTheaterSummary, WarResolutionStep};

    let data = load_repo_data();
    let mut state = GameState::new(&data, 7220);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    let gibraltar = data.space_idx("Space_056").unwrap();
    let minorca = data.space_idx("Space_059").unwrap();
    let hudson = data.space_idx("Space_001").unwrap();
    let acadia = data.space_idx("Space_017").unwrap();
    let biscay = data.space_idx("Space_044").unwrap(); // Naval space in WSS2

    // Set up WSS1 & WSS2 interactive War Resolution with Britain holding 6 CP in WSS1
    state.spaces[gibraltar].alignment = Alignment::France;
    state.spaces[minorca].alignment = Alignment::France;
    state.spaces[hudson].alignment = Alignment::France;
    state.spaces[acadia].alignment = Alignment::France;
    state.vp = 15;
    state.phase = Phase::WarResolution;
    state.active_player = Faction::Britain;

    let war_snap = state.upcoming_war.clone().unwrap();
    let make_th = |idx: usize, pos: u8, tag: &str, name: &str| ResolvedTheaterSummary {
        theater_idx: idx,
        position: pos,
        tag: tag.into(),
        name: name.into(),
        is_used: true,
        is_resolved: idx == 0,
        ..Default::default()
    };
    state.active_war_resolution = Some(ActiveWarResolutionState {
        war_code: WarCode::Wss,
        abbreviation: "WSS".into(),
        full_name: "War of the Spanish Succession".into(),
        war_start_vp: 15,
        current_theater_idx: 0,
        phase_step: WarResolutionStep::SpendingConquestPoints,
        theaters: vec![
            make_th(0, 1, "WSS1", "Central Europe"),
            make_th(1, 2, "WSS2", "Spain"),
            make_th(2, 3, "WSS3", "Queen Anne's War"),
            make_th(3, 4, "WSS4", "Jacobite Rebellion"),
        ],
        conquest_winner: Some(Faction::Britain),
        conquest_cp_remaining: 6,
        conquest_theater_tag: "WSS1".into(),
        pending_casualties: Vec::new(),
        pending_awi_reward: None,
        refuse_conquest_used_this_war: [0, 0],
        refused_territories_this_war: Vec::new(),
        cp_naval_taken_this_war: Vec::new(),
        pending_conquest_refusal: None,
        atlantic_dominance_winner: None,
        was_carryover_bonus: [0, 0],
        war_snapshot: war_snap,
    });

    // 1. First refusal (3 VP): Britain spends 2 CP targeting French Gibraltar
    let act_gib = Action::SpendWarConquestPoint {
        space_idx: gibraltar,
    };
    apply_action(&mut state, &data, &act_gib).unwrap();
    {
        let awr = state.active_war_resolution.as_ref().unwrap();
        assert_eq!(awr.phase_step, WarResolutionStep::RespondingToConquestRefusal);
        assert_eq!(state.active_player, Faction::France);
        assert_eq!(awr.conquest_cp_remaining, 4, "Attacker's 2 CP must be spent immediately");
        let req = awr.pending_conquest_refusal.as_ref().unwrap();
        assert_eq!(req.refusal_vp_cost, 3, "1st refusal in a War costs 3 VP");
    }
    assert_eq!(
        state.spaces[gibraltar].alignment,
        Alignment::France,
        "Territory must not flip while awaiting defender's Section 7.2.2 decision"
    );

    // Legal actions for France are strictly Cede (false) and Refuse (true)
    let legal_def = get_legal_actions(&state, &data);
    assert_eq!(legal_def.len(), 2);
    assert!(legal_def.contains(&Action::RespondToConquestRefusal { refuse: false }));
    assert!(legal_def.contains(&Action::RespondToConquestRefusal { refuse: true }));

    // France REFUSES Gibraltar -> pays 3 VP to Britain (15 -> 12), retains Gibraltar, Gibraltar blocked for rest of War!
    let before_ref1 = state.clone();
    apply_action(&mut state, &data, &Action::RespondToConquestRefusal { refuse: true }).unwrap();
    let ref1_logs = collect_public_action_logs(
        &before_ref1,
        &state,
        &Action::RespondToConquestRefusal { refuse: true },
        &data,
    );
    assert!(
        ref1_logs.iter().any(|l| l.contains("REFUSES") && l.contains("3 VP")),
        "Action log must record Section 7.2.2 refusal and 3 VP payment: {:?}",
        ref1_logs
    );
    assert_eq!(state.vp, 12, "Britain gains +3 VP (15 -> 12 toward 0)");
    assert_eq!(state.spaces[gibraltar].alignment, Alignment::France, "Gibraltar remains French");
    assert_eq!(state.active_player, Faction::Britain);
    {
        let awr = state.active_war_resolution.as_ref().unwrap();
        assert_eq!(awr.phase_step, WarResolutionStep::SpendingConquestPoints);
        assert_eq!(awr.conquest_cp_remaining, 4, "Britain's 2 CP stays spent");
        assert_eq!(awr.refuse_conquest_used_this_war[Faction::France.idx()], 1);
        assert!(awr.refused_territories_this_war.contains(&gibraltar));
    }
    assert!(
        !eligible_conquest_targets(&state, Faction::Britain, 4, "WSS1", &data)
            .iter()
            .any(|&(idx, _)| idx == gibraltar),
        "Section 7.2.2: Refused Territory (Gibraltar) must be blocked from CP conquest for the rest of this War!"
    );

    // 2. Second refusal (5 VP): Britain spends 2 CP targeting French Minorca -> France refuses for 5 VP (12 -> 7)
    apply_action(
        &mut state,
        &data,
        &Action::SpendWarConquestPoint { space_idx: minorca },
    )
    .unwrap();
    assert_eq!(
        state
            .active_war_resolution
            .as_ref()
            .unwrap()
            .pending_conquest_refusal
            .as_ref()
            .unwrap()
            .refusal_vp_cost,
        5,
        "2nd refusal in a War must cost 5 VP"
    );

    // Verify AI heuristic refuses safely when comfortable, and NEVER refuses if paying 5 VP would cause Sudden-Death defeat!
    state.vp = 5; // Paying 5 VP to Britain would drop VP to 0 -> instant British win!
    let refuse_score_sd = score_action_prior(
        &state,
        &Action::RespondToConquestRefusal { refuse: true },
        Faction::France,
        &data,
    );
    let cede_score_sd = score_action_prior(
        &state,
        &Action::RespondToConquestRefusal { refuse: false },
        Faction::France,
        &data,
    );
    assert!(
        cede_score_sd > refuse_score_sd,
        "AI must NEVER refuse conquest if paying VP hands attacker Sudden-Death victory (cede={} vs refuse={})",
        cede_score_sd,
        refuse_score_sd
    );
    state.vp = 12;

    apply_action(&mut state, &data, &Action::RespondToConquestRefusal { refuse: true }).unwrap();
    assert_eq!(state.vp, 7, "2nd refusal pays 5 VP to Britain (12 -> 7)");
    assert_eq!(state.spaces[minorca].alignment, Alignment::France);
    assert_eq!(
        state.active_war_resolution.as_ref().unwrap().refuse_conquest_used_this_war
            [Faction::France.idx()],
        2
    );
    assert!(
        !eligible_conquest_targets(&state, Faction::Britain, 2, "WSS1", &data)
            .iter()
            .any(|&(idx, _)| idx == minorca),
        "Minorca must also be blocked from CP conquest for the rest of this War"
    );

    // 3. Third enemy Territory in the same War (already 2/2 refusals used) -> flips immediately with NO refusal prompt!
    apply_action(
        &mut state,
        &data,
        &Action::SpendWarConquestPoint { space_idx: hudson },
    )
    .unwrap();
    assert_eq!(
        state.spaces[hudson].alignment,
        Alignment::Britain,
        "After 2/2 refusals used this War, 3rd enemy Territory must flip immediately"
    );
    assert_eq!(
        state.active_war_resolution.as_ref().unwrap().phase_step,
        WarResolutionStep::ShowingTheaterResult
    );

    // 4. Section 7.2.1.1: Verify Naval space takes 1 CP and can be taken at most once per War
    state.tracks_mut(Faction::Britain).navy_box_squadrons = 1;
    state.spaces[biscay].squadron = Some(Faction::France);
    {
        let awr = state.active_war_resolution.as_mut().unwrap();
        awr.current_theater_idx = 1;
        awr.conquest_theater_tag = "WSS2".into();
        awr.conquest_winner = Some(Faction::Britain);
        awr.conquest_cp_remaining = 2;
        awr.phase_step = WarResolutionStep::SpendingConquestPoints;
    }
    state.active_player = Faction::Britain;
    let wss2_targets = eligible_conquest_targets(&state, Faction::Britain, 2, "WSS2", &data);
    assert!(
        wss2_targets.contains(&(biscay, 1)),
        "Section 7.2.1.1: Bay of Biscay Naval space in WSS2 must be eligible for 1 CP"
    );
    apply_action(
        &mut state,
        &data,
        &Action::SpendWarConquestPoint { space_idx: biscay },
    )
    .unwrap();
    assert_eq!(state.spaces[biscay].squadron, Some(Faction::Britain));
    assert!(
        state
            .active_war_resolution
            .as_ref()
            .unwrap()
            .cp_naval_taken_this_war
            .contains(&biscay),
        "Biscay must be recorded as taken via CP this War"
    );
    // Even if Biscay were vacated later in the same War, it cannot be taken via CP a second time in the same War!
    state.spaces[biscay].squadron = None;
    state.tracks_mut(Faction::Britain).navy_box_squadrons = 1;
    assert!(
        !eligible_conquest_targets(&state, Faction::Britain, 1, "WSS2", &data)
            .iter()
            .any(|&(idx, _)| idx == biscay),
        "Section 7.2.1.1: Naval space taken via CP cannot be taken again in the same War"
    );
    let _ = acadia;
}

#[test]
fn test_section_7_3_awi_usa_canada_rewards_isolated_market_removal_and_usa_immunity() {
    use crate::data::{Region, SpaceCategory};
    use crate::effects::has_any_usa_flag_on_map;
    use crate::rules::{can_conquer_space_via_cp, compute_market_isolated};
    use crate::state::{ActiveMinistrySlot, WarResolutionStep};
    let data = load_repo_data();
    let mut state = GameState::new(&data, 7301);

    let nc = data.space_idx("Space_028").expect("Northern Colonies");
    let carolinas = data.space_idx("Space_062").expect("Carolinas");
    let san_agustin = data.space_idx("Space_065").expect("San Agustín");
    let quebec = data.space_idx("Space_004").expect("Québec & Montreal");
    let champlain = data.space_idx("Space_008").expect("Champlain Valley");
    let ohio_forks = data.space_idx("Space_023").expect("Ohio Forks");

    // Clear all map alignments & squadrons for deterministic isolation & bonus strength test
    for sp in &mut state.spaces {
        sp.alignment = Alignment::Neutral;
        sp.squadron = None;
        sp.conflict_markers = 0;
        sp.conflict_source = None;
        sp.fort_damaged = false;
    }

    // Set up British Territories & Forts in North America, plus a British Market anchored ONLY by Northern Colonies
    state.spaces[nc].alignment = Alignment::Britain;
    state.spaces[carolinas].alignment = Alignment::Britain;
    state.spaces[san_agustin].alignment = Alignment::Britain;
    state.spaces[quebec].alignment = Alignment::Britain;
    state.spaces[champlain].alignment = Alignment::Britain;
    state.spaces[ohio_forks].alignment = Alignment::Britain;

    // Pick a North America Market directly adjacent to Northern Colonies (and make sure no other supply anchor touches it)
    let isolated_mkt = data.spaces[nc]
        .adjacent
        .iter()
        .copied()
        .find(|&nb| data.spaces[nb].category == SpaceCategory::Market)
        .expect("Northern Colonies must have at least one adjacent Market");
    state.spaces[isolated_mkt].alignment = Alignment::Britain;
    assert!(
        !compute_market_isolated(&state, isolated_mkt, &data),
        "Before USA Flag placement, Market adjacent to British Northern Colonies is NOT isolated"
    );

    // Also place a supplied British Market anchored by a British Naval Squadron so we verify it is NOT removed
    let supplied_mkt = data
        .map_space_indices
        .iter()
        .copied()
        .find(|&idx| {
            idx != isolated_mkt
                && data.spaces[idx].category == SpaceCategory::Market
                && data.spaces[idx].region == Region::NorthAmerica
                && data.spaces[idx]
                    .adjacent
                    .iter()
                    .any(|&nb| data.spaces[nb].category == SpaceCategory::Naval)
        })
        .expect("North America must have a coastal Market adjacent to a Naval space");
    let anchor_naval = data.spaces[supplied_mkt]
        .adjacent
        .iter()
        .copied()
        .find(|&nb| data.spaces[nb].category == SpaceCategory::Naval)
        .unwrap();
    state.spaces[supplied_mkt].alignment = Alignment::Britain;
    state.spaces[anchor_naval].squadron = Some(Faction::Britain);

    // Configure AWI War Turn where France wins AWI1 by margin 5+ (triggering BOTH USA + Canada rewards!)
    state.turn = 6;
    state.era = Era::Revolution;
    state.vp = 15;
    state.pending_war = Some(WarCode::Awi);
    state.setup_upcoming_war(WarCode::Awi, &data);
    // Give France overwhelming tile strength in AWI1 (index 0) so France wins by >= 5
    let mut strong_fr_tiles: Vec<(usize, i8)> = data
        .war_tiles
        .iter()
        .enumerate()
        .filter(|(_, wt)| wt.war_code == Some(WarCode::Awi) && wt.faction == Faction::France)
        .map(|(i, wt)| (i, wt.strength))
        .collect();
    strong_fr_tiles.sort_by(|a, b| b.1.cmp(&a.1));
    let strong_fr_tiles: Vec<usize> = strong_fr_tiles.into_iter().take(4).map(|(i, _)| i).collect();
    let weak_br_tile = data
        .war_tiles
        .iter()
        .enumerate()
        .filter(|(_, wt)| wt.war_code == Some(WarCode::Awi) && wt.faction == Faction::Britain)
        .min_by_key(|(_, wt)| wt.strength)
        .map(|(i, _)| i)
        .unwrap();
    if let Some(ref mut uw) = state.upcoming_war {
        uw.theaters[0].france_tiles = strong_fr_tiles.clone();
        uw.theaters[0].france_tile_count = strong_fr_tiles.len() as u8;
        uw.theaters[0].britain_tiles = vec![weak_br_tile];
        uw.theaters[0].britain_tile_count = 1;
    }
    state.phase = Phase::WarResolution;
    state.active_player = Faction::Britain;

    // Start interactive War Resolution -> Theater 1 (AWI1) resolves -> enters SelectingAwiSpecialReward for France!
    apply_action(&mut state, &data, &Action::ResolveNextWarTheater).unwrap();
    {
        let awr = state.active_war_resolution.as_ref().unwrap();
        assert_eq!(awr.theaters[0].winner, Some(Faction::France));
        assert!(
            awr.theaters[0].margin >= 5,
            "France must win AWI1 by 5+ to unlock both USA and Canada rewards (got {})",
            awr.theaters[0].margin
        );
        assert_eq!(
            awr.phase_step,
            WarResolutionStep::SelectingAwiSpecialReward,
            "AWI1 French win must pause in SelectingAwiSpecialReward (never Section 7.2.2 refusal!)"
        );
        assert_eq!(state.active_player, Faction::France);
        let awi = awr.pending_awi_reward.as_ref().unwrap();
        assert!(awi.include_usa_reward);
        assert!(awi.include_canada_reward);
        assert!(awi.remaining_usa_territories.contains(&nc));
        assert!(awi.remaining_usa_territories.contains(&carolinas));
        assert!(awi.remaining_usa_territories.contains(&san_agustin));
        assert!(awi.remaining_usa_territories.contains(&quebec));
        assert!(awi.remaining_nc_forts.contains(&champlain));
        assert!(awi.remaining_nc_forts.contains(&ohio_forks));
    }

    // Place USA Flag on Northern Colonies -> NO Section 7.2.2 refusal prompt, Alignment::Usa set,
    // and `isolated_mkt` loses its British flag IMMEDIATELY while `supplied_mkt` stays British!
    apply_action(&mut state, &data, &Action::ApplyAwiUsaFlag { space_idx: nc }).unwrap();
    assert_eq!(state.spaces[nc].alignment, Alignment::Usa);
    assert!(has_any_usa_flag_on_map(&state, &data));
    assert_eq!(
        state.spaces[isolated_mkt].alignment,
        Alignment::Neutral,
        "Section 7.3: Market isolated by USA Flag placement must have its flag removed immediately"
    );
    assert_eq!(
        state.spaces[supplied_mkt].alignment,
        Alignment::Britain,
        "Market still anchored by British Naval Squadron must retain its flag"
    );
    assert_eq!(
        state.active_war_resolution.as_ref().unwrap().phase_step,
        WarResolutionStep::SelectingAwiSpecialReward,
        "Placing USA Flag must never trigger Section 7.2.2 refusal"
    );

    // Place USA Flag on Québec & Montreal (Canada 5+ reward) and remove British flag from Champlain Valley
    apply_action(&mut state, &data, &Action::ApplyAwiUsaFlag { space_idx: quebec }).unwrap();
    assert_eq!(state.spaces[quebec].alignment, Alignment::Usa);
    apply_action(&mut state, &data, &Action::RemoveAwiFortFlag { space_idx: champlain }).unwrap();
    assert_eq!(state.spaces[champlain].alignment, Alignment::Neutral);

    // Finish AWI Special Reward -> advances cleanly to ShowingTheaterResult
    apply_action(&mut state, &data, &Action::FinishAwiSpecialReward).unwrap();
    assert_eq!(
        state.active_war_resolution.as_ref().unwrap().phase_step,
        WarResolutionStep::ShowingTheaterResult
    );

    // Section 7.3 USA Flag Immunity: Neither Britain nor France may take a USA-flagged Territory via CP!
    assert!(
        !can_conquer_space_via_cp(&state, Faction::Britain, nc, &data),
        "Section 7.3: Britain cannot conquer a USA-flagged Territory with Conquest Points"
    );
    assert!(
        !can_conquer_space_via_cp(&state, Faction::France, nc, &data),
        "Section 7.3: France cannot conquer a USA-flagged Territory with Conquest Points"
    );
    assert!(
        !can_conquer_space_via_cp(&state, Faction::Britain, quebec, &data),
        "Section 7.3: Québec & Montreal with USA Flag is immune to Conquest Points"
    );

    // Also verify Section 7.3 Jacobite Defeat permanently removes M-4 Jacobite Uprisings
    let m4_idx = data
        .ministry_cards
        .iter()
        .position(|m| m.id == "M-4")
        .expect("M-4 Jacobite Uprisings");
    state.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m4_idx,
        is_revealed: false,
    });
    state.removed_ministries[m4_idx] = false;
    state.jacobite_defeated = false;
    // Simulate WAS4 British win by 2+ via M-20 / apply_jacobite_defeat path (select M-20 in Turn 5)
    let mut jb_state = GameState::new(&data, 7302);
    jb_state.era = Era::Revolution;
    jb_state.turn = 5;
    jb_state.phase = Phase::MinistrySelection;
    jb_state.active_player = Faction::Britain;
    jb_state.tracks_mut(Faction::France).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m4_idx,
        is_revealed: false,
    });
    let m20_idx = data
        .ministry_cards
        .iter()
        .position(|m| m.id == "M-20")
        .expect("M-20 Papacy-Hanover Negotiations");
    apply_action(&mut jb_state, &data, &Action::SelectMinistry { ministry_idx: m20_idx }).unwrap();
    assert!(jb_state.jacobite_defeated);
    assert!(jb_state.removed_ministries[m4_idx]);
    assert!(
        jb_state.tracks(Faction::France).active_ministries[0].is_none(),
        "Jacobite Defeat must immediately remove M-4 from France's active Ministry slots"
    );
}

#[test]
fn test_section_7_4_war_victory_check_maximum_spoils_sweep() {
    use crate::rules::{
        check_war_max_spoils_sweep, collect_public_action_logs, theater_max_spoils_margin,
    };
    use crate::state::{ActiveWarResolutionState, ResolvedTheaterSummary, WarResolutionStep};
    let data = load_repo_data();
    let mut state = GameState::new(&data, 7401);
    state.turn = 1;
    state.vp = 15;
    state.pending_war = Some(WarCode::Wss);
    state.setup_upcoming_war(WarCode::Wss, &data);
    let war_snap = state.upcoming_war.clone().unwrap();

    // Helper to build a resolved WSS ActiveWarResolutionState with given British margins
    let build_wss_awr = |margins: [u8; 4]| {
        let tags = ["WSS1", "WSS2", "WSS3", "WSS4"];
        let names = ["Central Europe", "Spain", "Queen Anne's War", "Jacobite Rebellion"];
        let theaters: Vec<ResolvedTheaterSummary> = (0..4)
            .map(|i| ResolvedTheaterSummary {
                theater_idx: i,
                position: (i + 1) as u8,
                tag: tags[i].into(),
                name: names[i].into(),
                is_used: true,
                is_resolved: true,
                winner: Some(Faction::Britain),
                margin: margins[i],
                ..Default::default()
            })
            .collect();
        ActiveWarResolutionState {
            war_code: WarCode::Wss,
            abbreviation: "WSS".into(),
            full_name: "War of the Spanish Succession".into(),
            war_start_vp: 15,
            current_theater_idx: 3,
            phase_step: WarResolutionStep::WarSummary,
            theaters,
            conquest_winner: None,
            conquest_cp_remaining: 0,
            conquest_theater_tag: String::new(),
            pending_casualties: Vec::new(),
            pending_awi_reward: None,
            refuse_conquest_used_this_war: [0, 0],
            refused_territories_this_war: Vec::new(),
            cp_naval_taken_this_war: Vec::new(),
            pending_conquest_refusal: None,
            atlantic_dominance_winner: None,
            was_carryover_bonus: [0, 0],
            war_snapshot: war_snap.clone(),
        }
    };

    // 1. Falling 1 short of max bracket in even ONE theater (WSS4 = 4 instead of 5) -> NO immediate victory!
    let near_sweep = build_wss_awr([5, 4, 4, 4]);
    assert_eq!(check_war_max_spoils_sweep(&near_sweep), None);
    let mut s_no_sweep = state.clone();
    s_no_sweep.phase = Phase::WarResolution;
    s_no_sweep.active_war_resolution = Some(near_sweep);
    apply_action(&mut s_no_sweep, &data, &Action::AdvanceWarTheater).unwrap();
    assert_eq!(s_no_sweep.phase, Phase::TurnSetup, "Non-sweep must advance normally to Turn 2");
    assert_eq!(s_no_sweep.turn, 2);
    assert_eq!(s_no_sweep.winner, None);

    // 2. Sweeping EVERY theater of WSS at max spoils (5, 4, 4, 5) -> IMMEDIATE VICTORY even with VP = 15!
    let full_sweep = build_wss_awr([5, 4, 4, 5]);
    assert_eq!(check_war_max_spoils_sweep(&full_sweep), Some(Faction::Britain));
    let mut s_sweep = state.clone();
    s_sweep.vp = 15; // Mid-track VP, NOT sudden death!
    s_sweep.phase = Phase::WarResolution;
    s_sweep.active_war_resolution = Some(full_sweep);
    let before_finish = s_sweep.clone();
    apply_action(&mut s_sweep, &data, &Action::AdvanceWarTheater).unwrap();
    let logs = collect_public_action_logs(&before_finish, &s_sweep, &Action::AdvanceWarTheater, &data);
    assert_eq!(s_sweep.phase, Phase::GameOver, "Section 7.4 max-spoils sweep must end game immediately");
    assert_eq!(s_sweep.winner, Some(Faction::Britain));
    assert!(
        logs.iter().any(|l| l.contains("Section 7.4") && l.contains("IMMEDIATE VICTORY")),
        "Action log must announce Section 7.4 Immediate Victory: {:?}",
        logs
    );

    // 3. Verify asymmetric AWI1 max margin thresholds (France needs 5+, Britain needs 4+)
    assert_eq!(theater_max_spoils_margin(WarCode::Awi, 0, Faction::France), 5);
    assert_eq!(theater_max_spoils_margin(WarCode::Awi, 0, Faction::Britain), 4);
    assert_eq!(theater_max_spoils_margin(WarCode::Was, 3, Faction::France), 4);
    assert_eq!(theater_max_spoils_margin(WarCode::Was, 3, Faction::Britain), 3);
}

#[test]
fn test_ai_animated_step_emission_and_fog_of_war_safety() {
    use crate::data::ApType;
    use crate::rules::build_animated_step;
    let data = load_repo_data();
    let mut state = GameState::new(&data, 8801);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // 1. Secret MinistrySelection MUST produce None (zero fog-of-war leakage!)
    let m_act = get_legal_actions(&state, &data)
        .into_iter()
        .find(|a| matches!(a, Action::SelectMinistry { .. }))
        .expect("Legal SelectMinistry");
    let before_m = state.clone();
    apply_action(&mut state, &data, &m_act).unwrap();
    assert!(
        build_animated_step(&before_m, &state, &m_act, &data).is_none(),
        "Hidden Ministry selection must NOT emit a visual animated step"
    );

    // Finish Ministry selection for both factions to reach ActionRoundSelectTile
    while state.phase == Phase::MinistrySelection {
        let a = get_legal_actions(&state, &data).into_iter().next().unwrap();
        apply_action(&mut state, &data, &a).unwrap();
    }

    // 2. DraftInvestmentTile emits Beat 1 tile asset + title + narration
    let tile_idx = state.available_tiles[0];
    let draft_act = Action::DraftInvestmentTile { tile_idx };
    let before_draft = state.clone();
    apply_action(&mut state, &data, &draft_act).unwrap();
    let draft_step = build_animated_step(&before_draft, &state, &draft_act, &data)
        .expect("DraftInvestmentTile must emit an AiAnimatedStep");
    assert!(draft_step.is_visual_step);
    assert!(draft_step.card_or_tile_asset.as_deref().unwrap_or("").starts_with("Assets/Tiles/"));
    assert!(draft_step.narration_text.contains("drafts Investment Tile"));
    assert!(draft_step.target_space_ids.is_empty());

    // 3. ShiftSpace emits Beat 2 target_space_ids + exact space name & AP cost
    if state.phase == Phase::ActionRoundPlayEvent {
        let before_skip = state.clone();
        apply_action(&mut state, &data, &Action::SkipEvent).unwrap();
        assert!(build_animated_step(&before_skip, &state, &Action::SkipEvent, &data).is_none());
    }
    state.dip_ap = 4;
    state.major_ap_type = Some(ApType::Diplomacy);
    state.major_ap_remaining = 4;
    let denmark = data.space_idx("Space_031").expect("Denmark");
    state.spaces[denmark].alignment = Alignment::Neutral;
    let shift_act = Action::ShiftSpace {
        space_idx: denmark,
        ap_type: ApType::Diplomacy,
    };
    let before_shift = state.clone();
    apply_action(&mut state, &data, &shift_act).unwrap();
    let shift_step = build_animated_step(&before_shift, &state, &shift_act, &data)
        .expect("ShiftSpace must emit an AiAnimatedStep");
    assert!(shift_step.is_visual_step);
    assert_eq!(shift_step.target_space_ids, vec!["Space_031".to_string()]);
    assert!(shift_step.narration_text.contains("flags"));
    assert!(shift_step.card_or_tile_asset.is_none());

    // 4. BuyBonusWarTile emits narration with NO hidden tile asset leaked
    state.mil_ap = 3;
    state.bonus_military = 3;
    let before_bwt = state.clone();
    apply_action(&mut state, &data, &Action::BuyBonusWarTile).unwrap();
    let bwt_step = build_animated_step(&before_bwt, &state, &Action::BuyBonusWarTile, &data)
        .expect("BuyBonusWarTile must emit a narration step");
    assert!(bwt_step.card_or_tile_asset.is_none(), "Hidden Bonus War Tile must never leak artwork");
    assert!(bwt_step.narration_text.contains("hidden Bonus War Tile"));
}

#[test]
fn test_ai_prefers_direct_squadron_deployment_over_two_hop_empty_relocation() {
    use crate::ai::heuristic::score_action_prior;
    use crate::data::{ApType, SpaceCategory};
    use crate::rules::capture_ar_start_snapshot;
    let data = load_repo_data();
    let mut state = GameState::new(&data, 8802);
    state.turn = 1;
    state.era = Era::Succession;
    state.phase = Phase::ActionRoundSpendAp;
    state.active_player = Faction::France;
    state.mil_ap = 3;
    state.major_ap_type = Some(ApType::Military);
    state.major_ap_remaining = 3;
    state.tracks_mut(Faction::France).navy_box_squadrons = 2;

    // Locate two empty Caribbean Naval spaces (e.g., Cuba Passage & Antilles Channel)
    let carib_navals: Vec<usize> = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&i| {
            data.spaces[i].category == SpaceCategory::Naval
                && data.spaces[i].region == crate::data::Region::Caribbean
        })
        .collect();
    assert!(carib_navals.len() >= 2, "Caribbean must have at least 2 Naval spaces");
    let naval_a = carib_navals[0];
    let naval_b = carib_navals[1];
    state.spaces[naval_a].squadron = None;
    state.spaces[naval_b].squadron = None;

    // Capture start-of-AR snapshot (neither space holds a French Squadron at start of AR)
    capture_ar_start_snapshot(&mut state, &data);

    // 1. Direct Navy Box deployment to target empty Naval space scores strongly positive
    let direct_b = Action::DeploySquadron {
        space_idx: naval_b,
        from_space_idx: None,
    };
    let direct_score = score_action_prior(&state, &direct_b, Faction::France, &data);
    assert!(
        direct_score > 2.5,
        "Direct Navy Box deployment to empty Naval space should score strongly positive (got {})",
        direct_score
    );

    // 2. After deploying from Navy Box to naval_a in THIS Action Round, relocating that same
    //    newly-deployed Squadron from naval_a -> empty naval_b (two-hop!) must score strongly negative
    //    and strictly below direct deployment & EndActionRound!
    apply_action(
        &mut state,
        &data,
        &Action::DeploySquadron {
            space_idx: naval_a,
            from_space_idx: None,
        },
    )
    .unwrap();
    let two_hop = Action::DeploySquadron {
        space_idx: naval_b,
        from_space_idx: Some(naval_a),
    };
    let two_hop_score = score_action_prior(&state, &two_hop, Faction::France, &data);
    let end_ar_score = score_action_prior(&state, &Action::EndActionRound, Faction::France, &data);
    assert!(
        two_hop_score < -5.0 && two_hop_score < end_ar_score && direct_score > two_hop_score,
        "Two-hop relocation of a Squadron deployed this AR into an empty sea must be strongly penalized (two_hop={}, end_ar={}, direct={})",
        two_hop_score,
        end_ar_score,
        direct_score
    );

    // 3. Relocating a pre-AR non-War Squadron to DISPLACE an enemy Squadron (2 MP vs 3 MP from Navy Box)
    //    must STILL be valued positively and beat the 3 MP Navy Box displacement!
    state.spaces[naval_a].squadron = Some(Faction::France);
    state.spaces[naval_b].squadron = Some(Faction::Britain);
    capture_ar_start_snapshot(&mut state, &data);
    // Ensure naval_a is not part of WSS (WSS has no Caribbean Naval theater)
    let reloc_displace = Action::DeploySquadron {
        space_idx: naval_b,
        from_space_idx: Some(naval_a),
    };
    let box_displace = Action::DeploySquadron {
        space_idx: naval_b,
        from_space_idx: None,
    };
    let reloc_displace_score = score_action_prior(&state, &reloc_displace, Faction::France, &data);
    let box_displace_score = score_action_prior(&state, &box_displace, Faction::France, &data);
    assert!(
        reloc_displace_score > 1.5 && reloc_displace_score > box_displace_score,
        "On-map relocation to displace an enemy Squadron (2 MP) should still beat 3 MP Navy Box deploy (reloc={}, box={})",
        reloc_displace_score,
        box_displace_score
    );
}

#[test]
fn test_rule_5_2_strict_pre_action_event_window_and_ap_pooling() {
    use crate::data::ApType;
    use crate::rules::has_playable_event_card;
    let data = load_repo_data();
    let mut state = GameState::new(&data, 5201);
    apply_action(&mut state, &data, &Action::SetupTurn).unwrap();

    // Advance cleanly past MinistrySelection to Turn 1 AR 1
    while state.phase == Phase::MinistrySelection {
        let act = get_legal_actions(&state, &data).into_iter().next().unwrap();
        apply_action(&mut state, &data, &act).unwrap();
    }
    assert_eq!(state.phase, Phase::ActionRoundSelectTile);

    // Put an Event-matching Investment Tile (Major = Diplomacy + Event icon) into available_tiles
    let event_tile_idx = data
        .investment_tiles
        .iter()
        .position(|t| t.major_event && t.major_action == ApType::Diplomacy)
        .expect("Must have Diplomacy + Event Investment Tile");
    state.available_tiles = vec![event_tile_idx];

    // Give active player EV_02 (Acts of Union: France Standard = +2 Diplomacy AP, neutral tile icon)
    let p = state.active_player;
    let hand_zone = match p {
        Faction::Britain => CardZone::InBritainHand,
        Faction::France => CardZone::InFranceHand,
    };
    let ev02_idx = data
        .event_cards
        .iter()
        .position(|c| c.number == 2)
        .expect("EV_02 Acts of Union");
    for z in &mut state.card_zones {
        if *z == hand_zone {
            *z = CardZone::InDrawDeck;
        }
    }
    state.card_zones[ev02_idx] = hand_zone;

    // 1. Draft the Event Investment Tile -> event_window_closed resets to false & enters ActionRoundPlayEvent
    apply_action(&mut state, &data, &Action::DraftInvestmentTile { tile_idx: event_tile_idx }).unwrap();
    assert_eq!(state.phase, Phase::ActionRoundPlayEvent);
    assert!(!state.event_window_closed, "Event window must be open right after drafting an Event tile");
    assert!(has_playable_event_card(&state, &data));

    // Branch A: Playing EV_02 BEFORE spending any AP succeeds, resolves Standard->Bonus, pools +2 DP with Tile AP, and closes Event window!
    let mut state_play_first = state.clone();
    let base_dip = state_play_first.dip_ap;
    apply_action(
        &mut state_play_first,
        &data,
        &Action::PlayEventCard {
            card_idx: ev02_idx,
            pay_tp: false,
            target_space_idx: None,
        },
    )
    .unwrap();
    assert!(state_play_first.event_window_closed, "Event window must close after playing an Event Card");
    assert_eq!(state_play_first.phase, Phase::ActionRoundSpendAp);
    assert!(
        state_play_first.dip_ap > base_dip,
        "Event-granted AP must pool into the AR AP pool for the Tile Action phase (before={}, after={})",
        base_dip,
        state_play_first.dip_ap
    );

    // Branch B: Skipping to Spend AP and flagging Savoy closes the Event window permanently —
    // even if phase were tampered back to ActionRoundPlayEvent, PlayEventCard is strictly rejected!
    let mut state_spend_first = state.clone();
    apply_action(&mut state_spend_first, &data, &Action::SkipEvent).unwrap();
    assert!(state_spend_first.event_window_closed);
    // Simulate a state where event_window_closed was still false before a non-Event action executes
    state_spend_first.event_window_closed = false;
    let savoy = data
        .spaces
        .iter()
        .position(|s| s.name.starts_with("Savoy"))
        .expect("Savoy space");
    state_spend_first.spaces[savoy].alignment = Alignment::Neutral;
    state_spend_first.dip_ap = 4;
    state_spend_first.major_ap_remaining = 4;
    apply_action(
        &mut state_spend_first,
        &data,
        &Action::ShiftSpace {
            space_idx: savoy,
            ap_type: ApType::Diplomacy,
        },
    )
    .unwrap();
    assert!(
        state_spend_first.event_window_closed,
        "Rule 5.2: Flagging Savoy must immediately close event_window_closed"
    );
    assert!(!has_playable_event_card(&state_spend_first, &data));

    // Even if forced back into ActionRoundPlayEvent, get_legal_actions never offers PlayEventCard and apply_action rejects it!
    state_spend_first.phase = Phase::ActionRoundPlayEvent;
    let legal = get_legal_actions(&state_spend_first, &data);
    assert!(
        !legal.iter().any(|a| matches!(a, Action::PlayEventCard { .. })),
        "Rule 5.2: PlayEventCard must never be offered once event_window_closed is true"
    );
    let err = apply_action(
        &mut state_spend_first,
        &data,
        &Action::PlayEventCard {
            card_idx: ev02_idx,
            pay_tp: false,
            target_space_idx: None,
        },
    );
    assert!(
        err.is_err(),
        "Rule 5.2: apply_action must reject PlayEventCard once event_window_closed is true"
    );
}

#[test]
fn test_ev07_austro_spanish_rivalry_remove_opponent_bonus_war_tile_human_choice_and_pool_return() {
    use crate::rules::collect_public_action_logs;
    use crate::state::ActiveMinistrySlot;
    let data = load_repo_data();
    let mut state = GameState::new(&data, 7071);

    // Human is Britain (enables interactive choice when 2+ French Bonus War Tiles exist!)
    state.interactive_basic_war_faction = Some(Faction::Britain);
    state.pending_basic_war_setup = None;
    state.turn = 1;
    state.era = Era::Succession;
    state.phase = Phase::ActionRoundPlayEvent;
    state.active_player = Faction::Britain;
    state.can_play_event = true;
    state.event_played_this_ar = false;
    state.event_window_closed = false;

    // Give Britain Robert Walpole (M-5, Governance keyword) and EV_07 Austro-Spanish Rivalry in hand
    let m5_idx = data
        .ministry_cards
        .iter()
        .position(|m| m.id == "M-5")
        .expect("M-5 Robert Walpole");
    state.tracks_mut(Faction::Britain).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m5_idx,
        is_revealed: false,
    });
    let ev07_idx = data
        .event_cards
        .iter()
        .position(|c| c.number == 7)
        .expect("EV_07 Austro-Spanish Rivalry");
    state.card_zones[ev07_idx] = CardZone::InBritainHand;

    // Ensure France has 2 Bonus War Tiles in WSS: Theater 0 (Central Europe, already has 1 from setup)
    // AND Theater 1 (Spain, assign 2nd French Bonus War Tile).
    assert!(
        state.assign_bonus_war_tile(Faction::France, Some(1)),
        "Should assign a 2nd French Bonus War Tile into Spain (Theater 1)"
    );
    let placed_before = state.list_placed_bonus_war_tiles(Faction::France, &data);
    assert_eq!(
        placed_before.len(),
        2,
        "France must have 2 Bonus War Tiles placed across WSS theaters (got {:?})",
        placed_before
    );
    let pool_len_before = state.upcoming_war.as_ref().unwrap().remaining_bonus_pool[Faction::France.idx()].len();
    let spain_target = data
        .spaces
        .iter()
        .position(|s| s.name.starts_with("Spain"))
        .expect("Spain political space");
    state.spaces[spain_target].conflict_markers = 0;

    // 1. Britain plays EV_07 targeting Spain -> places Conflict marker, reveals Robert Walpole (Governance),
    //    and pauses in pending_opponent_war_tile_removal offering BOTH French Bonus War Tiles!
    apply_action(
        &mut state,
        &data,
        &Action::PlayEventCard {
            card_idx: ev07_idx,
            pay_tp: false,
            target_space_idx: Some(spain_target),
        },
    )
    .unwrap();
    assert_eq!(state.spaces[spain_target].conflict_markers, 1, "Standard effect places Conflict in Spain");
    assert!(
        state.tracks(Faction::Britain).active_ministries[0].unwrap().is_revealed,
        "Robert Walpole (Governance) must be revealed when Bonus triggers"
    );
    let rem = state
        .pending_opponent_war_tile_removal
        .as_ref()
        .expect("Human Britain with 2 French Bonus War Tiles must pause for choice");
    assert_eq!(rem.choosing_faction, Faction::Britain);
    assert_eq!(rem.opponent_faction, Faction::France);
    assert!(rem.source_name.contains("Austro-Spanish Rivalry"));

    let legal = get_legal_actions(&state, &data);
    assert_eq!(legal.len(), 2, "Must offer exactly both placed French Bonus War Tiles: {:?}", legal);
    let spain_choice = legal
        .iter()
        .find(|a| matches!(a, Action::SelectOpponentBonusWarTileToRemove { theater_idx: 1, .. }))
        .cloned()
        .expect("Spain (theater 1) French Bonus War Tile must be offered");
    let ce_tile_id = placed_before
        .iter()
        .find(|&&(t, _, _)| t == 0)
        .map(|&(_, _, tid)| tid)
        .unwrap();
    let spain_tile_id = placed_before
        .iter()
        .find(|&&(t, _, _)| t == 1)
        .map(|&(_, _, tid)| tid)
        .unwrap();

    // 2. Human chooses to remove the French Bonus War Tile from Spain (Theater 1)
    let before_rem = state.clone();
    apply_action(&mut state, &data, &spain_choice).unwrap();
    let logs = collect_public_action_logs(&before_rem, &state, &spain_choice, &data);
    assert!(
        state.pending_opponent_war_tile_removal.is_none(),
        "Pending removal must clear after selection"
    );
    assert_eq!(state.phase, Phase::ActionRoundSpendAp);
    let placed_after = state.list_placed_bonus_war_tiles(Faction::France, &data);
    assert_eq!(placed_after.len(), 1, "Exactly 1 French Bonus War Tile must remain placed");
    assert_eq!(placed_after[0].0, 0, "Central Europe (theater 0) Bonus War Tile must remain intact");
    assert_eq!(placed_after[0].2, ce_tile_id, "Central Europe tile ID must be untouched");
    let uw = state.upcoming_war.as_ref().unwrap();
    assert_eq!(
        uw.remaining_bonus_pool[Faction::France.idx()].len(),
        pool_len_before + 1,
        "Removed French Bonus War Tile must return to France's remaining_bonus_pool"
    );
    assert!(
        uw.remaining_bonus_pool[Faction::France.idx()].contains(&spain_tile_id),
        "The exact removed Spain Bonus War Tile must be back in France's pool"
    );
    assert_eq!(state.tracks(Faction::France).bonus_war_tiles_assigned, 1);
    assert!(
        logs.iter().any(|l| l.contains("Spain") && l.contains("Bonus War Tile") && l.contains("returned to pool")),
        "Action Log must record the removed hidden French Bonus War Tile and theater: {:?}",
        logs
    );

    // 3. Verify AI / single-tile path auto-removes cleanly without pausing
    let mut ai_state = GameState::new(&data, 7072);
    ai_state.interactive_basic_war_faction = None; // AI or non-interactive Britain
    ai_state.pending_basic_war_setup = None;
    ai_state.phase = Phase::ActionRoundPlayEvent;
    ai_state.active_player = Faction::Britain;
    ai_state.can_play_event = true;
    ai_state.tracks_mut(Faction::Britain).active_ministries[0] = Some(ActiveMinistrySlot {
        ministry_idx: m5_idx,
        is_revealed: true,
    });
    ai_state.card_zones[ev07_idx] = CardZone::InBritainHand;
    assert_eq!(ai_state.list_placed_bonus_war_tiles(Faction::France, &data).len(), 1);
    let before_ai = ai_state.clone();
    let ai_act = Action::PlayEventCard {
        card_idx: ev07_idx,
        pay_tp: false,
        target_space_idx: Some(spain_target),
    };
    apply_action(&mut ai_state, &data, &ai_act).unwrap();
    let ai_logs = collect_public_action_logs(&before_ai, &ai_state, &ai_act, &data);
    assert!(ai_state.pending_opponent_war_tile_removal.is_none());
    assert_eq!(ai_state.list_placed_bonus_war_tiles(Faction::France, &data).len(), 0);
    assert!(
        ai_logs.iter().any(|l| l.contains("Central Europe") && l.contains("returned to pool")),
        "Auto-removal must also log the removed Bonus War Tile and theater: {:?}",
        ai_logs
    );
}

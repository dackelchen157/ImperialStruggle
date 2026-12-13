use crate::data::{Alignment, Era, Faction, GameData, WarCode};
use crate::effects::{event_card_effect, execute_card_effect, ministry_card_effect, CardEffect};
use crate::rules::{
    apply_action, get_legal_actions, is_space_unlocked, shift_space_cost, Action,
};
use crate::state::{CardZone, FastRng, GameState, Phase};
use std::collections::HashSet;
use std::path::PathBuf;

fn load_repo_data() -> GameData {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    GameData::load_from_dir(&dir).expect("Failed to load Milestone 1 JSON files from ../data")
}

fn assert_state_invariants(state: &GameState, data: &GameData) {
    assert!(state.vp <= 30, "VP out of range: {}", state.vp);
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

    // York Factory (Space_003, Market, base cost 2) adjacent to Hudson Bay (Space_001, Territory/Fort)
    let york = data.space_idx("Space_003").unwrap();
    let hudson = data.space_idx("Space_001").unwrap();
    assert_eq!(shift_space_cost(&state, Faction::Britain, york, &data), 2);

    // French controls adjacent Hudson Bay -> +1 protection modifier
    state.spaces[hudson].alignment = Alignment::France;
    assert_eq!(shift_space_cost(&state, Faction::Britain, york, &data), 3);

    // Add Conflict marker on York Factory -> +1 more
    state.spaces[york].conflict_markers = 1;
    assert_eq!(shift_space_cost(&state, Faction::Britain, york, &data), 4);

    // Jonathan Swift (M-6) discounts Scotland/Ireland flagging by 1 Diplomacy AP for Britain
    let scot = data.space_idx("Space_032").unwrap(); // Scotland Alliance cost 2
    assert_eq!(shift_space_cost(&state, Faction::Britain, scot, &data), 2);
    let swift_idx = data.ministry_cards.iter().find(|c| c.id == "M-6").unwrap().idx;
    state.tracks_mut(Faction::Britain).active_ministries[0] = Some(swift_idx);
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

    // Sudden death at 30 -> Britain wins
    let mut br_win = state.clone();
    br_win.adjust_vp(20);
    assert_eq!(br_win.vp, 30);
    assert_eq!(br_win.phase, Phase::GameOver);
    assert_eq!(br_win.winner, Some(Faction::Britain));

    // Sudden death at 0 -> France wins
    let mut fr_win = state.clone();
    fr_win.adjust_vp(-20);
    assert_eq!(fr_win.vp, 0);
    assert_eq!(fr_win.phase, Phase::GameOver);
    assert_eq!(fr_win.winner, Some(Faction::France));
}

#[test]
fn test_debt_limit_penalty_and_james_watt() {
    let data = load_repo_data();
    let mut state = GameState::new(&data, 19);
    state.tracks_mut(Faction::Britain).debt = 6; // at limit
    state.add_debt(Faction::Britain, 2, &data);
    assert_eq!(state.tracks(Faction::Britain).debt, 8);
    // Excess 2 Debt awards 2 VP to France (15 -> 13)
    assert_eq!(state.vp, 13);

    // With James Watt (M-19), no VP penalty for exceeding Debt Limit
    let watt_idx = data.ministry_cards.iter().find(|c| c.id == "M-19").unwrap().idx;
    state.tracks_mut(Faction::Britain).active_ministries[0] = Some(watt_idx);
    state.add_debt(Faction::Britain, 2, &data);
    assert_eq!(state.vp, 13);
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
    assert_eq!(state.hand_cards(Faction::Britain).len(), 4);
    assert_eq!(state.hand_cards(Faction::France).len(), 4);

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

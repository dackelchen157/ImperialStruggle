use crate::ai::heuristic::{evaluate_state, score_action_prior};
use crate::ai::tracker::CardTracker;
use crate::data::{Faction, GameData};
use crate::rules::{apply_action, get_legal_actions, Action};
use crate::state::{FastRng, GameState, Phase};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    /// ~150 ms budget with light selection noise for approachable play.
    Easy,
    /// ~600 ms budget, balanced tactical search.
    Normal,
    /// ~2000 ms budget, deep IS-MCTS search with full rollout lookahead.
    Hard,
}

impl Difficulty {
    pub fn from_level(level: u32) -> Self {
        match level {
            0 => Difficulty::Easy,
            1 => Difficulty::Normal,
            _ => Difficulty::Hard,
        }
    }

    pub fn time_budget_ms(self) -> u64 {
        match self {
            Difficulty::Easy => 150,
            Difficulty::Normal => 600,
            Difficulty::Hard => 2000,
        }
    }

    pub fn rollout_plies(self) -> usize {
        match self {
            Difficulty::Easy => 2,
            Difficulty::Normal => 6,
            Difficulty::Hard => 10,
        }
    }

    pub fn noise_rate(self) -> f64 {
        match self {
            Difficulty::Easy => 0.45,
            Difficulty::Normal => 0.0,
            Difficulty::Hard => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchStats {
    pub iterations: u32,
    pub tree_nodes: usize,
    pub best_action: Option<Action>,
    pub estimated_win_prob: f64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone)]
struct Node {
    parent: Option<usize>,
    action: Option<Action>,
    /// The player whose turn it is to decide AT this node.
    player_to_act: Faction,
    visits: u32,
    /// SO-ISMCTS availability counter: how many times this child's action was legal
    /// when its parent node was selected.
    avail_visits: u32,
    /// Cumulative win probability from the perspective of `parent`'s `player_to_act`.
    value_sum: f64,
    children: Vec<usize>,
}

impl Node {
    fn new(parent: Option<usize>, action: Option<Action>, player_to_act: Faction) -> Self {
        Self {
            parent,
            action,
            player_to_act,
            visits: 0,
            avail_visits: 1,
            value_sum: 0.0,
            children: Vec::new(),
        }
    }
}

/// Primary IS-MCTS entry point using a configurable millisecond time budget.
pub fn choose_best_action(
    state: &GameState,
    faction: Faction,
    time_budget_ms: u64,
    data: &GameData,
) -> Option<Action> {
    let rollout_plies = if time_budget_ms >= 1000 {
        14
    } else if time_budget_ms >= 200 {
        10
    } else {
        8
    };
    run_ismcts_search(state, faction, time_budget_ms, rollout_plies, 0.0, 0, data).best_action
}

/// Difficulty-preset IS-MCTS entry point (`Easy`, `Normal`, `Hard`).
pub fn choose_action_with_difficulty(
    state: &GameState,
    faction: Faction,
    difficulty: Difficulty,
    data: &GameData,
) -> Option<Action> {
    run_ismcts_search(
        state,
        faction,
        difficulty.time_budget_ms(),
        difficulty.rollout_plies(),
        difficulty.noise_rate(),
        0,
        data,
    )
    .best_action
}

/// Executes Single-Observer Information Set MCTS (SO-ISMCTS) with heuristic-guided
/// expansion & leaf evaluation, returning full diagnostics alongside the chosen action.
pub fn run_ismcts_search(
    state: &GameState,
    faction: Faction,
    time_budget_ms: u64,
    rollout_plies: usize,
    noise_rate: f64,
    seed_override: u64,
    data: &GameData,
) -> SearchStats {
    let start = Instant::now();
    let root_legal = get_legal_actions(state, data);
    if root_legal.is_empty() {
        return SearchStats {
            iterations: 0,
            tree_nodes: 0,
            best_action: None,
            estimated_win_prob: evaluate_state(state, faction, data),
            elapsed_ms: 0,
        };
    }
    if root_legal.len() == 1 {
        return SearchStats {
            iterations: 1,
            tree_nodes: 1,
            best_action: Some(root_legal[0].clone()),
            estimated_win_prob: evaluate_state(state, faction, data),
            elapsed_ms: 0,
        };
    }
    // Face-down War Tile blind picks are uniformly shuffled with OS entropy; pick slot 0 in O(1).
    if matches!(
        root_legal[0],
        Action::PickBonusWarTile { .. } | Action::PickBasicWarTile { .. }
    ) {
        return SearchStats {
            iterations: 1,
            tree_nodes: 1,
            best_action: Some(root_legal[0].clone()),
            estimated_win_prob: evaluate_state(state, faction, data),
            elapsed_ms: 0,
        };
    }

    // Build zero-leak CardTracker once at root; every iteration samples a fresh hidden world
    let tracker = CardTracker::from_state(state, faction, data);
    let seed = if seed_override != 0 {
        seed_override
    } else {
        (state.turn as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ ((state.action_round as u64) << 16)
            ^ ((state.vp as u64) << 8)
            ^ (root_legal.len() as u64)
            ^ 0xD1B5_4A32_D192_ED03
    };
    let mut rng = FastRng::new(seed);

    const MAX_TREE_NODES: usize = 32_768;
    let mut nodes: Vec<Node> = Vec::with_capacity(4096);
    nodes.push(Node::new(None, None, state.active_player));

    // Smart time scaling for tiny 2-option decisions or Turn-1 Ministry Selection / Event Discard
    let effective_ms = if root_legal.len() <= 2 {
        (time_budget_ms / 3).max(5)
    } else if matches!(state.phase, Phase::MinistrySelection | Phase::EventHandDiscard) {
        time_budget_ms.min(350).max(5)
    } else {
        time_budget_ms.max(1)
    };
    let deadline = start + Duration::from_millis(effective_ms);
    let min_iters: u32 = if effective_ms >= 50 { 32 } else { 8 };
    let ucb_c: f64 = if noise_rate > 0.0 { 1.35 } else { 0.70 };
    // Crisp low-variance rollouts for Normal/Hard; looser casual rollouts for Easy
    let rollout_greedy_pct: usize = if noise_rate > 0.0 { 50 } else { 95 };
    let expand_greedy_pct: usize = if noise_rate > 0.0 { 45 } else { 85 };

    let mut iterations: u32 = 0;

    while iterations < min_iters || (iterations & 7 != 0) || Instant::now() < deadline {
        // 1. Determinize hidden information (opponent hand + draw deck order + RNG)
        let mut sim = tracker.determinize(state, &mut rng);
        let mut curr_idx: usize = 0;

        // 2. Selection & Expansion inside the shared Information-Set tree
        loop {
            if sim.phase == Phase::GameOver {
                break;
            }
            let legal = get_legal_actions(&sim, data);
            if legal.is_empty() {
                break;
            }

            // Partition legal actions into already-expanded children vs. untried actions
            let mut compat_children: Vec<usize> = Vec::new();
            let mut untried: Vec<Action> = Vec::new();

            for act in legal {
                if let Some(&ch_idx) = nodes[curr_idx]
                    .children
                    .iter()
                    .find(|&&c| nodes[c].action.as_ref() == Some(&act))
                {
                    compat_children.push(ch_idx);
                } else {
                    untried.push(act);
                }
            }

            if !untried.is_empty() && nodes.len() < MAX_TREE_NODES {
                // Progressive heuristic-prior expansion: bias toward strong candidates while keeping exploration
                let chosen_act = if rng.gen_range(100) < expand_greedy_pct {
                    let mut best_i = 0usize;
                    let mut best_p = f64::NEG_INFINITY;
                    for (i, a) in untried.iter().enumerate() {
                        let p = score_action_prior(&sim, a, sim.active_player, data);
                        if p.is_finite() && p > best_p {
                            best_p = p;
                            best_i = i;
                        }
                    }
                    untried.swap_remove(best_i)
                } else {
                    let pick = rng.gen_range(untried.len());
                    untried.swap_remove(pick)
                };

                let _ = apply_action(&mut sim, data, &chosen_act);
                let child_idx = nodes.len();
                nodes.push(Node::new(Some(curr_idx), Some(chosen_act), sim.active_player));
                nodes[curr_idx].children.push(child_idx);
                curr_idx = child_idx;
                break;
            }

            if compat_children.is_empty() {
                break;
            }

            // SO-ISMCTS UCB1 selection among legal children
            let mut best_child = compat_children[0];
            let mut best_ucb = f64::NEG_INFINITY;
            for &ch_idx in &compat_children {
                nodes[ch_idx].avail_visits = nodes[ch_idx].avail_visits.saturating_add(1);
                let ch = &nodes[ch_idx];
                let ucb = if ch.visits == 0 {
                    f64::INFINITY
                } else {
                    let q = ch.value_sum / (ch.visits as f64);
                    let explore = ucb_c * ((ch.avail_visits as f64).ln() / (ch.visits as f64)).sqrt();
                    q + explore
                };
                if ucb > best_ucb {
                    best_ucb = ucb;
                    best_child = ch_idx;
                }
            }

            if let Some(act) = nodes[best_child].action.clone() {
                let _ = apply_action(&mut sim, data, &act);
            }
            curr_idx = best_child;
        }

        // 3. Heuristic-guided tactical rollout from leaf + strategic evaluation
        for _ in 0..rollout_plies {
            if sim.phase == Phase::GameOver {
                break;
            }
            let legal = get_legal_actions(&sim, data);
            if legal.is_empty() {
                break;
            }
            let chosen = if legal.len() == 1 {
                &legal[0]
            } else if rng.gen_range(100) < rollout_greedy_pct {
                // Crisp greedy-prior rollout step (with tiny tie-break jitter)
                let mut best_i = 0usize;
                let mut best_s = f64::NEG_INFINITY;
                for (i, a) in legal.iter().enumerate() {
                    let jitter = (rng.next_u64() & 0xFF) as f64 * 0.001;
                    let s = score_action_prior(&sim, a, sim.active_player, data) + jitter;
                    if s.is_finite() && s > best_s {
                        best_s = s;
                        best_i = i;
                    }
                }
                &legal[best_i]
            } else {
                &legal[rng.gen_range(legal.len())]
            };
            if apply_action(&mut sim, data, chosen).is_err() {
                break;
            }
        }

        let val_britain = evaluate_state(&sim, Faction::Britain, data);
        let val_france = 1.0 - val_britain;

        // 4. Backpropagation (each child stores value from its PARENT's deciding faction!)
        let mut cursor = Some(curr_idx);
        while let Some(idx) = cursor {
            nodes[idx].visits = nodes[idx].visits.saturating_add(1);
            if let Some(p_idx) = nodes[idx].parent {
                let parent_faction = nodes[p_idx].player_to_act;
                let v = match parent_faction {
                    Faction::Britain => val_britain,
                    Faction::France => val_france,
                };
                nodes[idx].value_sum += v;
                cursor = Some(p_idx);
            } else {
                // Root node stores value from `faction`'s perspective
                let v = match faction {
                    Faction::Britain => val_britain,
                    Faction::France => val_france,
                };
                nodes[idx].value_sum += v;
                cursor = None;
            }
        }

        iterations = iterations.saturating_add(1);
        if iterations >= min_iters && Instant::now() >= deadline {
            break;
        }
    }

    // Select final move at root
    let mut ranked: Vec<(usize, u32, f64)> = nodes[0]
        .children
        .iter()
        .filter_map(|&ch_idx| {
            let ch = &nodes[ch_idx];
            if ch.visits > 0 && ch.action.as_ref().map_or(false, |a| root_legal.contains(a)) {
                Some((ch_idx, ch.visits, ch.value_sum / ch.visits as f64))
            } else {
                None
            }
        })
        .collect();

    // Sort by visit count descending, breaking ties by mean Q-value
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.total_cmp(&a.2)));

    let chosen_entry = if ranked.is_empty() {
        None
    } else if noise_rate > 0.0 && ranked.len() > 1 && (rng.gen_range(1000) as f64 / 1000.0) < noise_rate {
        // Easy difficulty casual noise: pick among top-6 explored candidates
        let k = ranked.len().min(6);
        Some(ranked[rng.gen_range(k)])
    } else {
        Some(ranked[0])
    };

    let (best_action, est_prob) = match chosen_entry {
        Some((ch_idx, _, q)) => (
            nodes
                .get(ch_idx)
                .and_then(|n| n.action.clone())
                .or_else(|| root_legal.first().cloned()),
            q,
        ),
        None => (root_legal.first().cloned(), evaluate_state(state, faction, data)),
    };

    SearchStats {
        iterations,
        tree_nodes: nodes.len(),
        best_action,
        estimated_win_prob: est_prob,
        elapsed_ms: start.elapsed().as_millis() as u64,
    }
}

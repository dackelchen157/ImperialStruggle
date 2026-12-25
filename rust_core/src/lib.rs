pub mod ai;
pub mod data;
pub mod effects;
pub mod rules;
pub mod state;

#[cfg(test)]
mod tests;

use ai::{choose_action_with_difficulty, choose_best_action, Difficulty};
use data::{ApType, GameData};
use effects::get_event_card_valid_targets;
use rules::{
    apply_action, build_animated_step, collect_public_action_logs, eligible_conquest_targets,
    eligible_debt_ap_types, eligible_tp_ap_types, eligible_war_tile_casualty_targets,
    format_theater_outcome, get_legal_actions, preview_end_of_turn_scoring, record_ap_audit_action,
    Action, AiAnimatedStep, ApAuditRound, PeaceScoringSummary,
};
use serde::{Deserialize, Serialize};
use state::GameState;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

static LAST_ENGINE_ERROR: OnceLock<Mutex<String>> = OnceLock::new();

fn set_last_engine_error(msg: impl Into<String>) {
    let s = msg.into();
    eprintln!("[imperial_struggle_core] {}", s);
    if let Ok(mut guard) = LAST_ENGINE_ERROR.get_or_init(|| Mutex::new(String::new())).lock() {
        *guard = s;
    }
}

fn clear_last_engine_error() {
    if let Ok(mut guard) = LAST_ENGINE_ERROR.get_or_init(|| Mutex::new(String::new())).lock() {
        guard.clear();
    }
}

fn panic_payload_to_string(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unknown panic payload".to_string()
    }
}

/// Returns the last Rust FFI error or captured panic message as a UTF-8 C string (free with `free_string`).
#[no_mangle]
pub unsafe extern "C" fn get_last_engine_error() -> *mut c_char {
    let msg = LAST_ENGINE_ERROR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    CString::new(msg).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Container held across the C-ABI boundary for C# / WPF P/Invoke interop.
pub struct EngineHandle {
    pub data: GameData,
    pub state: GameState,
    /// Strictly sanitized public action log (never leaks hidden Ministry, Event hand, or War Tile identities).
    pub public_log: Vec<String>,
    /// Authoritative itemized Action Point accounting ledger per Action Round (used by AI AP Audit window).
    pub ap_audit_rounds: Vec<ApAuditRound>,
}

fn default_save_version() -> u32 {
    1
}

/// Complete serializable session payload for Save Game, Load Game, and Rolling Autosave.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSavePayload {
    #[serde(default = "default_save_version")]
    pub format_version: u32,
    pub state: GameState,
    #[serde(default)]
    pub public_log: Vec<String>,
    #[serde(default)]
    pub ap_audit_rounds: Vec<ApAuditRound>,
}

/// Exports the full engine session (`GameState`, sanitized `public_log`, and `ap_audit_rounds`) as JSON.
pub fn export_engine_save_json(engine: &EngineHandle) -> Result<String, String> {
    let payload = EngineSavePayload {
        format_version: 1,
        state: engine.state.clone(),
        public_log: engine.public_log.clone(),
        ap_audit_rounds: engine.ap_audit_rounds.clone(),
    };
    serde_json::to_string(&payload).map_err(|e| format!("Failed to serialize save JSON: {}", e))
}

/// Imports a previously exported `EngineSavePayload` JSON into `engine` after validating dimensions.
pub fn import_engine_save_json(engine: &mut EngineHandle, json_str: &str) -> Result<(), String> {
    let mut payload: EngineSavePayload =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid save JSON: {}", e))?;

    if payload.state.spaces.len() != engine.data.spaces.len()
        || payload.state.advantages.len() != engine.data.advantages.len()
        || payload.state.card_zones.len() != engine.data.event_cards.len()
        || payload.state.removed_ministries.len() != engine.data.ministry_cards.len()
        || payload.state.ministries_exhausted_prev_turn.len() != engine.data.ministry_cards.len()
    {
        return Err("Save JSON dimensions do not match loaded game data catalog.".into());
    }

    if payload.state.phase == state::Phase::ActionRoundSpendAp
        && payload.state.ar_start_alignments.is_none()
    {
        rules::capture_ar_start_snapshot(&mut payload.state, &engine.data);
    }
    payload.state.restore_legacy_ap_pools(&engine.data);

    engine.state = payload.state;
    engine.public_log = payload.public_log;
    engine.ap_audit_rounds = payload.ap_audit_rounds;
    Ok(())
}

#[derive(Serialize)]
struct PendingBasicWarSetupView {
    war_code: data::WarCode,
    abbreviation: String,
    full_name: String,
    faction: data::Faction,
    face_down_count: usize,
    placed_count: usize,
    required_count: u8,
    is_complete: bool,
    theater_names: Vec<String>,
    /// Populated ONLY once `is_complete == true` (all 4, or 3 for AWI, Basic War Tiles placed)
    /// so the owning player sees all placed Basic War Tiles privately before closing.
    revealed_placed_tiles: Vec<RevealedWarTileView>,
}

#[derive(Serialize)]
struct PendingWarTileView {
    faction: data::Faction,
    war_code: data::WarCode,
    war_abbreviation: String,
    war_full_name: String,
    is_picked: bool,
    face_down_count: usize,
    tile_idx: usize,
    tile_id: String,
    name: String,
    strength: i8,
    effect: String,
    image_path: String,
    remaining_draws_after: u8,
    forced_theater_idx: Option<usize>,
}

#[derive(Serialize)]
struct OpponentBonusWarTileChoiceView {
    theater_idx: usize,
    position: u8,
    theater_name: String,
    tile_slot_idx: usize,
    opponent_total_tiles_in_theater: u8,
    opponent_bonus_tiles_in_theater: u8,
    bonus_tile_ordinal: u8,
    label: String,
    back_image_path: String,
}

#[derive(Serialize)]
struct PendingOpponentWarTileRemovalView {
    choosing_faction: data::Faction,
    opponent_faction: data::Faction,
    war_code: data::WarCode,
    war_abbreviation: String,
    war_full_name: String,
    source_name: String,
    remaining_removals: u8,
    prompt: String,
    options: Vec<OpponentBonusWarTileChoiceView>,
}

#[derive(Serialize)]
struct RevealedWarTileView {
    tile_idx: usize,
    tile_id: String,
    name: String,
    strength: i8,
    is_basic: bool,
    effect: String,
    image_path: String,
}

#[derive(Serialize)]
struct WarTheaterResolutionView {
    theater_idx: usize,
    position: u8,
    tag: String,
    name: String,
    is_used: bool,
    is_resolved: bool,
    is_current: bool,
    britain_tiles: Vec<RevealedWarTileView>,
    france_tiles: Vec<RevealedWarTileView>,
    britain_tile_count: u8,
    france_tile_count: u8,
    britain_board_bonus: i16,
    france_board_bonus: i16,
    britain_tile_strength: i16,
    france_tile_strength: i16,
    britain_total: i16,
    france_total: i16,
    winner: Option<data::Faction>,
    margin: u8,
    vp_awarded: i8,
    cp_awarded: u8,
    loser_trp_awarded: u8,
    outcome_summary: String,
    britain_bonus_breakdown: Vec<String>,
    france_bonus_breakdown: Vec<String>,
    cp_spent_log: Vec<String>,
    special_notes: Vec<String>,
}

#[derive(Serialize)]
struct WarConquestTargetView {
    space_idx: usize,
    space_id: String,
    name: String,
    sub_category: String,
    current_alignment: String,
    cp_cost: u8,
    action_label: String,
}

#[derive(Serialize)]
struct WarTileCasualtyOptionView {
    space_idx: usize,
    space_id: String,
    name: String,
    is_squadron: bool,
    action_label: String,
}

#[derive(Serialize)]
struct WarTileCasualtyView {
    affected_faction: data::Faction,
    source_faction: data::Faction,
    source_tile_name: String,
    theater_name: String,
    prompt: String,
    options: Vec<WarTileCasualtyOptionView>,
}

#[derive(Serialize)]
struct WarAwiOptionView {
    space_idx: usize,
    space_id: String,
    name: String,
    current_alignment: String,
    is_fort_removal: bool,
    action_label: String,
}

#[derive(Serialize)]
struct WarAwiSpecialRewardView {
    include_usa_reward: bool,
    include_canada_reward: bool,
    theater_name: String,
    prompt: String,
    territory_options: Vec<WarAwiOptionView>,
    fort_options: Vec<WarAwiOptionView>,
}

#[derive(Serialize)]
struct WarConquestRefusalView {
    attacker: data::Faction,
    defender: data::Faction,
    space_idx: usize,
    space_name: String,
    theater_name: String,
    cp_spent: u8,
    refusal_vp_cost: i8,
    uses_so_far: u8,
    prompt: String,
}

#[derive(Serialize)]
struct WarResolutionView {
    war_code: data::WarCode,
    abbreviation: String,
    full_name: String,
    war_start_vp: i16,
    current_vp: i16,
    net_vp_swing: i16,
    current_theater_idx: usize,
    phase_step: state::WarResolutionStep,
    conquest_winner: Option<data::Faction>,
    conquest_cp_remaining: u8,
    conquest_theater_name: String,
    is_final_theater: bool,
    theaters: Vec<WarTheaterResolutionView>,
    eligible_conquest_targets: Vec<WarConquestTargetView>,
    pending_casualty: Option<WarTileCasualtyView>,
    pending_conquest_refusal: Option<WarConquestRefusalView>,
    pending_awi_reward: Option<WarAwiSpecialRewardView>,
}

#[derive(Serialize)]
struct UiStateSnapshot<'a> {
    state: &'a GameState,
    legal_actions: Vec<Action>,
    public_log: &'a [String],
    ap_audit_rounds: &'a [ApAuditRound],
    /// Maps each playable Event Card's `card_idx` -> list of valid selectable board `space_idx` targets.
    event_card_targets: BTreeMap<usize, Vec<usize>>,
    /// Maps each legal map-space `space_idx` -> authoritative cost breakdown label (including Rule 5.3.4 Multi-Region surcharge).
    space_action_hints: BTreeMap<usize, String>,
    /// Rule 6.1: Eligible AP types the active player may assign Taken Debt to during this Action Round.
    eligible_debt_ap_types: Vec<ApType>,
    /// Rule 9.1: Eligible AP types the active player may convert Treaty Points (1 TP -> +1 AP) into this AR.
    eligible_tp_ap_types: Vec<ApType>,
    /// Rule 7.6: Interactive blind sequential Basic War Tile setup view.
    pending_basic_war_setup: Option<PendingBasicWarSetupView>,
    /// Rule 5.6.1: Drawn Bonus War Tile details exposed to the drawing player for face-down pick & theater placement.
    pending_bonus_war_tile: Option<PendingWarTileView>,
    /// Event Bonus (e.g., EV_07 Austro-Spanish Rivalry): candidate opponent Bonus War Tiles to remove back to pool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_opponent_war_tile_removal: Option<PendingOpponentWarTileRemovalView>,
    /// Interactive theater-by-theater War Resolution view (populated during `Phase::WarResolution`).
    war_resolution: Option<WarResolutionView>,
    /// Interactive Peace Turn Scoring (Rule 4.1.12) breakdown (populated while `Phase::Scoring`).
    scoring_summary: Option<PeaceScoringSummary>,
    /// Structured animation/narration payload for the most recently applied action (AI move playback).
    #[serde(skip_serializing_if = "Option::is_none")]
    last_animated_step: Option<&'a AiAnimatedStep>,
}

/// Configures which faction (`0 = Britain`, `1 = France`) uses interactive Rule 7.6
/// blind Basic War Tile setup. Returns `1` on success, `0` on invalid handle/faction.
#[no_mangle]
pub unsafe extern "C" fn set_human_faction(handle: *mut EngineHandle, faction_idx: u32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            return 0;
        }
        let faction = match faction_idx {
            0 => data::Faction::Britain,
            1 => data::Faction::France,
            _ => return 0,
        };
        let engine = &mut *handle;
        engine.state.enable_interactive_basic_war_setup(faction, &engine.data);
        1
    }))
    .unwrap_or(0)
}

/// Initializes a new Imperial Struggle game engine from the JSON `data/` directory.
/// Returns a heap-allocated opaque pointer (free with `free_game`), or null on error.
#[no_mangle]
pub unsafe extern "C" fn init_game(data_dir_path: *const c_char, seed: u64) -> *mut EngineHandle {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if data_dir_path.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(dir_str) = CStr::from_ptr(data_dir_path).to_str() else {
            return std::ptr::null_mut();
        };
        let Ok(data) = GameData::load_from_dir(Path::new(dir_str)) else {
            return std::ptr::null_mut();
        };
        let state = GameState::new(&data, seed);
        Box::into_raw(Box::new(EngineHandle {
            data,
            state,
            public_log: Vec::new(),
            ap_audit_rounds: Vec::new(),
        }))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Internal safe helper that serializes `EngineHandle` to a heap-allocated UTF-8 CString.
/// `animated_step` is populated exclusively by `apply_action_json` (never by read-only `get_ui_state_json`)
/// so save/load snapshot round-trips stay 100% deterministic and stale steps never replay.
fn build_ui_state_json_inner(
    engine: &EngineHandle,
    animated_step: Option<&AiAnimatedStep>,
) -> *mut c_char {
    let legal_actions = get_legal_actions(&engine.state, &engine.data);
    let mut event_card_targets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut space_action_hints: BTreeMap<usize, String> = BTreeMap::new();
    for act in &legal_actions {
        if let Action::PlayEventCard { card_idx, .. } = act {
            if let Some(cdef) = engine.data.event_cards.get(*card_idx) {
                let targets = get_event_card_valid_targets(
                    &engine.state,
                    engine.state.active_player,
                    cdef.number,
                    &engine.data,
                );
                if !targets.is_empty() {
                    event_card_targets.insert(*card_idx, targets);
                }
            }
        }
        if let Some(hint) =
            rules::format_space_action_hint(&engine.state, engine.state.active_player, act, &engine.data)
        {
            let sp_idx = match act {
                Action::ShiftSpace { space_idx, .. }
                | Action::BuildOrRepairFort { space_idx }
                | Action::DeploySquadron { space_idx, .. }
                | Action::RemoveConflict { space_idx, .. } => Some(*space_idx),
                _ => None,
            };
            if let Some(si) = sp_idx {
                if let Action::DeploySquadron { .. } = act {
                    // Keep Naval space hover tooltips concise when multiple on-map/Navy Box sources exist
                    let deploy_count = legal_actions
                        .iter()
                        .filter(|a| matches!(a, Action::DeploySquadron { space_idx, .. } if *space_idx == si))
                        .count();
                    if deploy_count > 1 {
                        let has_box = legal_actions.iter().any(|a| {
                            matches!(a, Action::DeploySquadron { space_idx, from_space_idx: None } if *space_idx == si)
                        });
                        let has_map = legal_actions.iter().any(|a| {
                            matches!(a, Action::DeploySquadron { space_idx, from_space_idx: Some(_) } if *space_idx == si)
                        });
                        let displaced = engine.state.spaces[si]
                            .squadron
                            .map_or(false, |sq| sq != engine.state.active_player);
                        let surcharge = engine
                            .state
                            .multi_region_surcharge(data::ApType::Military, engine.data.spaces[si].region);
                        let mr = if surcharge > 0 { " • +1 MP Multi-Region (Rule 5.3.4)" } else { "" };
                        let summary = match (has_box, has_map, displaced) {
                            (true, true, true) => {
                                let box_c = rules::deploy_squadron_total_cost(&engine.state, engine.state.active_player, si, None, &engine.data);
                                let map_c = 2 + surcharge;
                                format!("Deploy Squadron: {} MP (From Navy Box vs Enemy Squadron) or {} MP (Relocate On-Map vs Enemy Squadron){} — click to choose source", box_c, map_c, mr)
                            }
                            (true, true, false) => {
                                let box_c = rules::deploy_squadron_total_cost(&engine.state, engine.state.active_player, si, None, &engine.data);
                                let map_c = 1 + surcharge;
                                format!("Deploy Squadron: {} MP (From Navy Box) or {} MP (Relocate On-Map){} — click to choose source", box_c, map_c, mr)
                            }
                            (false, true, true) => {
                                let map_c = 2 + surcharge;
                                format!("Relocate Squadron: {} MP (Relocate On-Map vs Enemy Squadron){} — click to choose source", map_c, mr)
                            }
                            _ => {
                                let map_c = 1 + surcharge;
                                format!("Relocate Squadron: {} MP (Relocate On-Map -> Empty Naval){} — click to choose source", map_c, mr)
                            }
                        };
                        space_action_hints.entry(si).or_insert(summary);
                        continue;
                    }
                }
                space_action_hints
                    .entry(si)
                    .and_modify(|existing| {
                        existing.push_str("  |  ");
                        existing.push_str(&hint);
                    })
                    .or_insert(hint);
            }
        }
    }
    let eligible_debt_ap_types = eligible_debt_ap_types(&engine.state, &engine.data);
    let eligible_tp_ap_types = eligible_tp_ap_types(&engine.state, &engine.data);
    let pending_basic_war_setup = engine.state.pending_basic_war_setup.as_ref().map(|pb| {
        let is_complete =
            (pb.placed_tiles.len() as u8) >= pb.required_count || pb.face_down_pool.is_empty();
        let theater_names: Vec<String> = pb
            .war_code
            .theater_names()
            .into_iter()
            .take(pb.required_count as usize)
            .map(|s| s.to_string())
            .collect();
        let revealed_placed_tiles = if is_complete {
            pb.placed_tiles
                .iter()
                .filter_map(|&tid| {
                    let wt = engine.data.war_tiles.get(tid)?;
                    Some(RevealedWarTileView {
                        tile_idx: tid,
                        tile_id: wt.id.clone(),
                        name: wt.name.clone(),
                        strength: wt.strength,
                        is_basic: wt.is_basic,
                        effect: if wt.bonus_effects_text.is_empty() {
                            String::new()
                        } else {
                            wt.bonus_effects_text.join(" • ")
                        },
                        image_path: wt.image_file.clone(),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        PendingBasicWarSetupView {
            war_code: pb.war_code,
            abbreviation: pb.war_code.display_abbr().to_string(),
            full_name: pb.war_code.full_name().to_string(),
            faction: pb.faction,
            face_down_count: pb.face_down_pool.len(),
            placed_count: pb.placed_tiles.len(),
            required_count: pb.required_count,
            is_complete,
            theater_names,
            revealed_placed_tiles,
        }
    });
    let pending_bonus_war_tile = engine.state.pending_bonus_war_tile.as_ref().and_then(|p| {
        let war_code = engine
            .state
            .upcoming_war
            .as_ref()
            .map_or(data::WarCode::Wss, |uw| uw.war_code);
        let war_abbreviation = war_code.display_abbr().to_string();
        let war_full_name = war_code.full_name().to_string();
        if !p.is_picked {
            return Some(PendingWarTileView {
                faction: p.faction,
                war_code,
                war_abbreviation,
                war_full_name,
                is_picked: false,
                face_down_count: p.face_down_pool.len(),
                tile_idx: 0,
                tile_id: String::new(),
                name: String::new(),
                strength: 0,
                effect: String::new(),
                image_path: String::new(),
                remaining_draws_after: p.remaining_draws_after,
                forced_theater_idx: p.forced_theater_idx,
            });
        }
        let wt = engine.data.war_tiles.get(p.tile_idx)?;
        let eff_text = if wt.bonus_effects_text.is_empty() {
            String::new()
        } else {
            wt.bonus_effects_text.join(" • ")
        };
        Some(PendingWarTileView {
            faction: p.faction,
            war_code,
            war_abbreviation,
            war_full_name,
            is_picked: true,
            face_down_count: 0,
            tile_idx: p.tile_idx,
            tile_id: wt.id.clone(),
            name: wt.name.clone(),
            strength: wt.strength,
            effect: eff_text,
            image_path: wt.image_file.clone(),
            remaining_draws_after: p.remaining_draws_after,
            forced_theater_idx: p.forced_theater_idx,
        })
    });
    let pending_opponent_war_tile_removal =
        engine.state.pending_opponent_war_tile_removal.as_ref().and_then(|rem| {
            let uw = engine.state.upcoming_war.as_ref()?;
            let opp_abbr = match rem.opponent_faction {
                data::Faction::Britain => "BR",
                data::Faction::France => "FR",
            };
            let war_tag = match uw.war_code {
                data::WarCode::Wss => "WSS",
                data::WarCode::Was => "WAS",
                data::WarCode::SevenYears => "7YW",
                data::WarCode::Awi => "AWI",
            };
            let back_path = format!("Assets/Counters/WarTile_{}_{}-Bonus-Back.png", war_tag, opp_abbr);

            let mut per_theater_ord = [0u8; 4];
            let mut options = Vec::new();
            for (t_idx, slot_idx, _tid) in engine
                .state
                .list_placed_bonus_war_tiles(rem.opponent_faction, &engine.data)
            {
                let th = uw.theaters.get(t_idx)?;
                per_theater_ord[t_idx] += 1;
                let ord = per_theater_ord[t_idx];
                let total_in_th = match rem.opponent_faction {
                    data::Faction::Britain => th.britain_tile_count,
                    data::Faction::France => th.france_tile_count,
                };
                let bonus_in_th = engine
                    .state
                    .theater_bonus_tiles(rem.opponent_faction, t_idx, &engine.data)
                    .len() as u8;
                let label = if bonus_in_th > 1 {
                    format!(
                        "Theater {} — {} ({} Bonus Tile #{})",
                        th.position, th.name, opp_abbr, ord
                    )
                } else {
                    format!(
                        "Theater {} — {} (Hidden {} Bonus Tile)",
                        th.position, th.name, opp_abbr
                    )
                };
                options.push(OpponentBonusWarTileChoiceView {
                    theater_idx: t_idx,
                    position: th.position,
                    theater_name: th.name.clone(),
                    tile_slot_idx: slot_idx,
                    opponent_total_tiles_in_theater: total_in_th,
                    opponent_bonus_tiles_in_theater: bonus_in_th,
                    bonus_tile_ordinal: ord,
                    label,
                    back_image_path: back_path.clone(),
                });
            }

            let prompt = format!(
                "{}: Choose which hidden {:?} Bonus War Tile to remove from {} and return face-down to their pool:",
                rem.source_name, rem.opponent_faction, uw.full_name
            );
            Some(PendingOpponentWarTileRemovalView {
                choosing_faction: rem.choosing_faction,
                opponent_faction: rem.opponent_faction,
                war_code: uw.war_code,
                war_abbreviation: uw.abbreviation.clone(),
                war_full_name: uw.full_name.clone(),
                source_name: rem.source_name.clone(),
                remaining_removals: rem.remaining_removals,
                prompt,
                options,
            })
        });
    let war_resolution = engine.state.active_war_resolution.as_ref().map(|awr| {
        let map_tile = |tid: usize| -> Option<RevealedWarTileView> {
            let wt = engine.data.war_tiles.get(tid)?;
            Some(RevealedWarTileView {
                tile_idx: tid,
                tile_id: wt.id.clone(),
                name: wt.name.clone(),
                strength: wt.strength,
                is_basic: wt.is_basic,
                effect: if wt.bonus_effects_text.is_empty() {
                    String::new()
                } else {
                    wt.bonus_effects_text.join(" • ")
                },
                image_path: wt.image_file.clone(),
            })
        };

        let theaters: Vec<WarTheaterResolutionView> = awr
            .theaters
            .iter()
            .enumerate()
            .map(|(i, th)| {
                let snap_slot = &awr.war_snapshot.theaters[i];
                let br_tiles = if th.is_resolved {
                    th.britain_tiles.iter().filter_map(|&tid| map_tile(tid)).collect()
                } else {
                    Vec::new()
                };
                let fr_tiles = if th.is_resolved {
                    th.france_tiles.iter().filter_map(|&tid| map_tile(tid)).collect()
                } else {
                    Vec::new()
                };
                WarTheaterResolutionView {
                    theater_idx: th.theater_idx,
                    position: th.position,
                    tag: th.tag.clone(),
                    name: th.name.clone(),
                    is_used: th.is_used,
                    is_resolved: th.is_resolved,
                    is_current: i == awr.current_theater_idx,
                    britain_tiles: br_tiles,
                    france_tiles: fr_tiles,
                    britain_tile_count: snap_slot.britain_tile_count,
                    france_tile_count: snap_slot.france_tile_count,
                    britain_board_bonus: th.britain_board_bonus,
                    france_board_bonus: th.france_board_bonus,
                    britain_tile_strength: th.britain_tile_strength,
                    france_tile_strength: th.france_tile_strength,
                    britain_total: th.britain_total,
                    france_total: th.france_total,
                    winner: th.winner,
                    margin: th.margin,
                    vp_awarded: th.vp_awarded,
                    cp_awarded: th.cp_awarded,
                    loser_trp_awarded: th.loser_trp_awarded,
                    outcome_summary: format_theater_outcome(th),
                    britain_bonus_breakdown: th.britain_bonus_breakdown.clone(),
                    france_bonus_breakdown: th.france_bonus_breakdown.clone(),
                    cp_spent_log: th.cp_spent_log.clone(),
                    special_notes: th.special_notes.clone(),
                }
            })
            .collect();

        let eligible_targets: Vec<WarConquestTargetView> =
            if awr.phase_step == state::WarResolutionStep::SpendingConquestPoints {
                if let Some(winner) = awr.conquest_winner {
                    eligible_conquest_targets(
                        &engine.state,
                        winner,
                        awr.conquest_cp_remaining,
                        &awr.conquest_theater_tag,
                        &engine.data,
                    )
                    .into_iter()
                    .filter_map(|(s_idx, cost)| {
                        let sd = engine.data.spaces.get(s_idx)?;
                        let st = engine.state.spaces.get(s_idx)?;
                        let verb = if sd.category == data::SpaceCategory::Naval {
                            "Deploy Squadron:"
                        } else if sd.category == data::SpaceCategory::Market {
                            if st.alignment == data::Alignment::Neutral { "Flag Market:" } else { "Unflag Market:" }
                        } else if sd.sub_category == data::SpaceSubCategory::Fort {
                            if st.alignment == data::Alignment::from_faction(winner) && st.fort_damaged {
                                "Repair Fort:"
                            } else if st.alignment == data::Alignment::Neutral {
                                "Build Fort:"
                            } else {
                                "Seize Fort:"
                            }
                        } else if cost >= 2 {
                            "Flip"
                        } else {
                            "Flag"
                        };
                        Some(WarConquestTargetView {
                            space_idx: s_idx,
                            space_id: sd.id.clone(),
                            name: sd.name.clone(),
                            sub_category: format!("{:?}", sd.sub_category),
                            current_alignment: format!("{:?}", st.alignment),
                            cp_cost: cost,
                            action_label: format!("{} {} ({} CP)", verb, sd.name, cost),
                        })
                    })
                    .collect()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

        let conquest_theater_name = awr
            .theaters
            .get(awr.current_theater_idx)
            .map(|t| t.name.clone())
            .unwrap_or_default();

        let pending_casualty =
            if awr.phase_step == state::WarResolutionStep::SelectingWarTileCasualty {
                awr.pending_casualties.first().map(|cas| {
                    let th_name = awr
                        .theaters
                        .get(cas.theater_idx)
                        .map(|t| t.name.clone())
                        .unwrap_or_default();
                    let opts: Vec<WarTileCasualtyOptionView> =
                        eligible_war_tile_casualty_targets(
                            &engine.state,
                            cas.affected_faction,
                            awr.war_code,
                            cas.theater_idx,
                            &engine.data,
                        )
                        .into_iter()
                        .filter_map(|(s_idx, is_sq)| {
                            let sd = engine.data.spaces.get(s_idx)?;
                            let label = if is_sq {
                                format!("Retire Squadron: {}", sd.name)
                            } else {
                                format!("Damage Fort: {}", sd.name)
                            };
                            Some(WarTileCasualtyOptionView {
                                space_idx: s_idx,
                                space_id: sd.id.clone(),
                                name: sd.name.clone(),
                                is_squadron: is_sq,
                                action_label: label,
                            })
                        })
                        .collect();
                    let prompt = format!(
                        "{:?}'s War Tile [{}] in {} forces {:?} to retire 1 Squadron or damage 1 Fort — choose which casualty to take:",
                        cas.source_faction, cas.source_tile_name, th_name, cas.affected_faction
                    );
                    WarTileCasualtyView {
                        affected_faction: cas.affected_faction,
                        source_faction: cas.source_faction,
                        source_tile_name: cas.source_tile_name.clone(),
                        theater_name: th_name,
                        prompt,
                        options: opts,
                    }
                })
            } else {
                None
            };

        let pending_conquest_refusal =
            if awr.phase_step == state::WarResolutionStep::RespondingToConquestRefusal {
                awr.pending_conquest_refusal.as_ref().map(|req| {
                    let sp_name = engine
                        .data
                        .spaces
                        .get(req.space_idx)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| format!("Space {}", req.space_idx));
                    let th_name = awr
                        .theaters
                        .get(req.theater_idx)
                        .map(|t| t.name.clone())
                        .unwrap_or_default();
                    let uses_so_far = awr.refuse_conquest_used_this_war[req.defender.idx()];
                    let prompt = format!(
                        "{:?} spent {} CP in {} to seize your Territory [{}]. You may Cede it, or Refuse Territory Conquest ({} use this War: pay {} VP to {:?}; their CP stays spent and {} cannot be retaken with CP for the rest of {}).",
                        req.attacker,
                        req.cp_spent,
                        th_name,
                        sp_name,
                        if uses_so_far == 0 { "1st" } else { "2nd/final" },
                        req.refusal_vp_cost,
                        req.attacker,
                        sp_name,
                        awr.abbreviation
                    );
                    WarConquestRefusalView {
                        attacker: req.attacker,
                        defender: req.defender,
                        space_idx: req.space_idx,
                        space_name: sp_name,
                        theater_name: th_name,
                        cp_spent: req.cp_spent,
                        refusal_vp_cost: req.refusal_vp_cost,
                        uses_so_far,
                        prompt,
                    }
                })
            } else {
                None
            };

        let pending_awi_reward =
            if awr.phase_step == state::WarResolutionStep::SelectingAwiSpecialReward {
                awr.pending_awi_reward.as_ref().map(|req| {
                    let th_name = awr
                        .theaters
                        .get(req.theater_idx)
                        .map(|t| t.name.clone())
                        .unwrap_or_else(|| "American Revolution".into());
                    let territory_options = req
                        .remaining_usa_territories
                        .iter()
                        .filter_map(|&s_idx| {
                            let sd = engine.data.spaces.get(s_idx)?;
                            let st = engine.state.spaces.get(s_idx)?;
                            Some(WarAwiOptionView {
                                space_idx: s_idx,
                                space_id: sd.id.clone(),
                                name: sd.name.clone(),
                                current_alignment: format!("{:?}", st.alignment),
                                is_fort_removal: false,
                                action_label: format!("Place USA Flag: {} ({:?})", sd.name, st.alignment),
                            })
                        })
                        .collect();
                    let fort_options = req
                        .remaining_nc_forts
                        .iter()
                        .filter_map(|&s_idx| {
                            let sd = engine.data.spaces.get(s_idx)?;
                            let st = engine.state.spaces.get(s_idx)?;
                            Some(WarAwiOptionView {
                                space_idx: s_idx,
                                space_id: sd.id.clone(),
                                name: sd.name.clone(),
                                current_alignment: format!("{:?}", st.alignment),
                                is_fort_removal: true,
                                action_label: format!("Remove Fort Flag: {} ({:?})", sd.name, st.alignment),
                            })
                        })
                        .collect();
                    let prompt = if req.include_canada_reward {
                        "Section 7.3 — AWI USA & Canada Special Rewards: France may place USA Flags in any or all of Northern Colonies, Carolinas, San Agustín, and Québec & Montreal, and remove flags from Northern Colonies Forts. Newly Isolated Markets in North America & Caribbean are immediately unflagged (USA Flags cannot be refused or conquered with CP)."
                    } else {
                        "Section 7.3 — AWI USA Special Reward: France may place USA Flags in any or all of Northern Colonies, Carolinas, and San Agustín, and remove flags from Northern Colonies Forts. Newly Isolated Markets in North America & Caribbean are immediately unflagged (USA Flags cannot be refused or conquered with CP)."
                    };
                    WarAwiSpecialRewardView {
                        include_usa_reward: req.include_usa_reward,
                        include_canada_reward: req.include_canada_reward,
                        theater_name: th_name,
                        prompt: prompt.into(),
                        territory_options,
                        fort_options,
                    }
                })
            } else {
                None
            };

        WarResolutionView {
            war_code: awr.war_code,
            abbreviation: awr.abbreviation.clone(),
            full_name: awr.full_name.clone(),
            war_start_vp: awr.war_start_vp,
            current_vp: engine.state.vp,
            net_vp_swing: engine.state.vp as i16 - awr.war_start_vp as i16,
            current_theater_idx: awr.current_theater_idx,
            phase_step: awr.phase_step,
            conquest_winner: awr.conquest_winner,
            conquest_cp_remaining: awr.conquest_cp_remaining,
            conquest_theater_name,
            is_final_theater: (awr.current_theater_idx + 1) >= awr.war_code.theater_count(),
            theaters,
            eligible_conquest_targets: eligible_targets,
            pending_casualty,
            pending_conquest_refusal,
            pending_awi_reward,
        }
    });

    let scoring_summary = if engine.state.phase == state::Phase::Scoring {
        Some(preview_end_of_turn_scoring(&engine.state, &engine.data))
    } else if engine.state.phase != state::Phase::GameOver {
        // Live Peace Time Scoring status preview for the Right Pane: mask unrevealed Ministries
        // on a read-only clone so hidden AI Ministry bonuses never leak prior to reveal.
        let mut public_sim = engine.state.clone();
        for f in [data::Faction::Britain, data::Faction::France] {
            for slot in &mut public_sim.tracks_mut(f).active_ministries {
                if let Some(m) = slot {
                    if !m.is_revealed {
                        *slot = None;
                    }
                }
            }
        }
        Some(preview_end_of_turn_scoring(&public_sim, &engine.data))
    } else {
        None
    };

    let snapshot = UiStateSnapshot {
        state: &engine.state,
        legal_actions,
        public_log: &engine.public_log,
        ap_audit_rounds: &engine.ap_audit_rounds,
        event_card_targets,
        space_action_hints,
        eligible_debt_ap_types,
        eligible_tp_ap_types,
        pending_basic_war_setup,
        pending_bonus_war_tile,
        pending_opponent_war_tile_removal,
        war_resolution,
        scoring_summary,
        last_animated_step: animated_step,
    };
    match serde_json::to_string(&snapshot) {
        Ok(json) => CString::new(json).map_or_else(
            |e| {
                set_last_engine_error(format!("CString error in get_ui_state_json: {}", e));
                std::ptr::null_mut()
            },
            CString::into_raw,
        ),
        Err(e) => {
            set_last_engine_error(format!("JSON serialize error in get_ui_state_json: {}", e));
            std::ptr::null_mut()
        }
    }
}

/// Serializes the current `GameState` and `legal_actions` as a UTF-8 JSON string.
/// Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn get_ui_state_json(handle: *const EngineHandle) -> *mut c_char {
    clear_last_engine_error();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            set_last_engine_error("get_ui_state_json received null EngineHandle");
            return std::ptr::null_mut();
        }
        let engine = &*handle;
        build_ui_state_json_inner(engine, None)
    })) {
        Ok(ptr) => ptr,
        Err(payload) => {
            set_last_engine_error(format!(
                "PANIC in get_ui_state_json: {}",
                panic_payload_to_string(payload)
            ));
            std::ptr::null_mut()
        }
    }
}

/// Parses a JSON-encoded `Action`, applies it to the engine, and returns the updated UI JSON snapshot.
#[no_mangle]
pub unsafe extern "C" fn apply_action_json(
    handle: *mut EngineHandle,
    action_json: *const c_char,
) -> *mut c_char {
    clear_last_engine_error();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() || action_json.is_null() {
            set_last_engine_error("apply_action_json received null handle or action_json");
            return std::ptr::null_mut();
        }
        let engine = &mut *handle;
        let Ok(json_str) = CStr::from_ptr(action_json).to_str() else {
            set_last_engine_error("apply_action_json received invalid UTF-8");
            return std::ptr::null_mut();
        };
        let Ok(action) = serde_json::from_str::<Action>(json_str) else {
            set_last_engine_error(format!("apply_action_json failed to parse Action JSON: {}", json_str));
            return std::ptr::null_mut();
        };
        let before = engine.state.clone();
        if let Err(err) = apply_action(&mut engine.state, &engine.data, &action) {
            set_last_engine_error(format!("apply_action rejected {:?}: {}", action, err));
            return std::ptr::null_mut();
        }
        let mut new_logs = collect_public_action_logs(&before, &engine.state, &action, &engine.data);
        engine.public_log.append(&mut new_logs);
        record_ap_audit_action(
            &mut engine.ap_audit_rounds,
            &before,
            &engine.state,
            &action,
            &engine.data,
        );
        let animated_step = build_animated_step(&before, &engine.state, &action, &engine.data);
        build_ui_state_json_inner(engine, animated_step.as_ref())
    })) {
        Ok(ptr) => ptr,
        Err(payload) => {
            set_last_engine_error(format!(
                "PANIC in apply_action_json: {}",
                panic_payload_to_string(payload)
            ));
            std::ptr::null_mut()
        }
    }
}

/// Computes the AI's recommended move as a JSON-encoded `Action` string using
/// a difficulty preset (`0 = Easy ~150ms`, `1 = Normal ~600ms`, `2 = Hard ~2000ms`).
/// Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn compute_ai_move_json(
    handle: *const EngineHandle,
    difficulty_level: u32,
) -> *mut c_char {
    clear_last_engine_error();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            set_last_engine_error("compute_ai_move_json received null EngineHandle");
            return std::ptr::null_mut();
        }
        let engine = &*handle;
        let difficulty = Difficulty::from_level(difficulty_level);
        let faction = engine
            .state
            .pending_bonus_war_tile
            .as_ref()
            .map(|p| p.faction)
            .or_else(|| {
                engine
                    .state
                    .pending_opponent_war_tile_removal
                    .as_ref()
                    .map(|r| r.choosing_faction)
            })
            .or_else(|| engine.state.pending_basic_war_setup.as_ref().map(|pb| pb.faction))
            .or_else(|| {
                engine.state.active_war_resolution.as_ref().and_then(|a| {
                    if a.phase_step == state::WarResolutionStep::SelectingWarTileCasualty {
                        a.pending_casualties.first().map(|c| c.affected_faction)
                    } else {
                        a.conquest_winner
                    }
                })
            })
            .unwrap_or(engine.state.active_player);
        let action = choose_action_with_difficulty(&engine.state, faction, difficulty, &engine.data)
            .or_else(|| get_legal_actions(&engine.state, &engine.data).into_iter().next());
        let Some(action) = action else {
            set_last_engine_error(format!(
                "compute_ai_move_json(difficulty={}): no legal actions (phase={:?}, active={:?}, turn={}, ar={}, pending_bwt={:?})",
                difficulty_level,
                engine.state.phase,
                engine.state.active_player,
                engine.state.turn,
                engine.state.action_round,
                engine.state.pending_bonus_war_tile
            ));
            return std::ptr::null_mut();
        };
        match serde_json::to_string(&action) {
            Ok(json) => CString::new(json).map_or_else(
                |e| {
                    set_last_engine_error(format!("CString error in compute_ai_move_json: {}", e));
                    std::ptr::null_mut()
                },
                CString::into_raw,
            ),
            Err(e) => {
                set_last_engine_error(format!("JSON serialize error in compute_ai_move_json: {}", e));
                std::ptr::null_mut()
            }
        }
    })) {
        Ok(ptr) => ptr,
        Err(payload) => {
            set_last_engine_error(format!(
                "PANIC in compute_ai_move_json(difficulty={}): {}",
                difficulty_level,
                panic_payload_to_string(payload)
            ));
            std::ptr::null_mut()
        }
    }
}

/// Computes the AI's recommended move as a JSON-encoded `Action` string using
/// an explicit millisecond time budget.
/// Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn compute_ai_move_ms_json(
    handle: *const EngineHandle,
    time_budget_ms: u64,
) -> *mut c_char {
    clear_last_engine_error();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            set_last_engine_error("compute_ai_move_ms_json received null EngineHandle");
            return std::ptr::null_mut();
        }
        let engine = &*handle;
        let faction = engine
            .state
            .pending_bonus_war_tile
            .as_ref()
            .map(|p| p.faction)
            .or_else(|| {
                engine
                    .state
                    .pending_opponent_war_tile_removal
                    .as_ref()
                    .map(|r| r.choosing_faction)
            })
            .or_else(|| engine.state.pending_basic_war_setup.as_ref().map(|pb| pb.faction))
            .or_else(|| {
                engine.state.active_war_resolution.as_ref().and_then(|a| {
                    if a.phase_step == state::WarResolutionStep::SelectingWarTileCasualty {
                        a.pending_casualties.first().map(|c| c.affected_faction)
                    } else {
                        a.conquest_winner
                    }
                })
            })
            .unwrap_or(engine.state.active_player);
        let action = choose_best_action(&engine.state, faction, time_budget_ms, &engine.data)
            .or_else(|| get_legal_actions(&engine.state, &engine.data).into_iter().next());
        let Some(action) = action else {
            set_last_engine_error(format!(
                "compute_ai_move_ms_json(ms={}): no legal actions (phase={:?}, active={:?}, turn={}, ar={}, pending_bwt={:?})",
                time_budget_ms,
                engine.state.phase,
                engine.state.active_player,
                engine.state.turn,
                engine.state.action_round,
                engine.state.pending_bonus_war_tile
            ));
            return std::ptr::null_mut();
        };
        match serde_json::to_string(&action) {
            Ok(json) => CString::new(json).map_or_else(
                |e| {
                    set_last_engine_error(format!("CString error in compute_ai_move_ms_json: {}", e));
                    std::ptr::null_mut()
                },
                CString::into_raw,
            ),
            Err(e) => {
                set_last_engine_error(format!("JSON serialize error in compute_ai_move_ms_json: {}", e));
                std::ptr::null_mut()
            }
        }
    })) {
        Ok(ptr) => ptr,
        Err(payload) => {
            set_last_engine_error(format!(
                "PANIC in compute_ai_move_ms_json(ms={}): {}",
                time_budget_ms,
                panic_payload_to_string(payload)
            ));
            std::ptr::null_mut()
        }
    }
}

/// Exports the complete engine session (`GameState`, sanitized `public_log`, and `ap_audit_rounds`)
/// as a UTF-8 JSON string. Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn export_save_json(handle: *const EngineHandle) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            return std::ptr::null_mut();
        }
        let engine = &*handle;
        match export_engine_save_json(engine) {
            Ok(json) => CString::new(json).map_or(std::ptr::null_mut(), CString::into_raw),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Imports a UTF-8 JSON save payload into an existing `EngineHandle`, replacing its live
/// `GameState`, sanitized `public_log`, and `ap_audit_rounds`.
/// Returns `0` on success, or a negative error code on failure.
#[no_mangle]
pub unsafe extern "C" fn import_save_json(
    handle: *mut EngineHandle,
    json_ptr: *const c_char,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() || json_ptr.is_null() {
            return -1;
        }
        let engine = &mut *handle;
        let Ok(json_str) = CStr::from_ptr(json_ptr).to_str() else {
            return -2;
        };
        match import_engine_save_json(engine, json_str) {
            Ok(()) => 0,
            Err(msg) if msg.starts_with("Save JSON dimensions") => -4,
            Err(_) => -3,
        }
    }))
    .unwrap_or(-99)
}

#[no_mangle]
pub unsafe extern "C" fn free_game(handle: *mut EngineHandle) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !handle.is_null() {
            drop(Box::from_raw(handle));
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn free_string(ptr: *mut c_char) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !ptr.is_null() {
            drop(CString::from_raw(ptr));
        }
    }));
}

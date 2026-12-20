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
    apply_action, collect_public_action_logs, eligible_debt_ap_types, eligible_tp_ap_types,
    get_legal_actions, record_ap_audit_action, Action, ApAuditRound,
};
use serde::{Deserialize, Serialize};
use state::GameState;
use std::collections::HashMap;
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
struct PendingWarTileView {
    faction: data::Faction,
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
struct UiStateSnapshot<'a> {
    state: &'a GameState,
    legal_actions: Vec<Action>,
    public_log: &'a [String],
    ap_audit_rounds: &'a [ApAuditRound],
    /// Maps each playable Event Card's `card_idx` -> list of valid selectable board `space_idx` targets.
    event_card_targets: HashMap<usize, Vec<usize>>,
    /// Rule 6.1: Eligible AP types the active player may assign Taken Debt to during this Action Round.
    eligible_debt_ap_types: Vec<ApType>,
    /// Rule 9.1: Eligible AP types the active player may convert Treaty Points (1 TP -> +1 AP) into this AR.
    eligible_tp_ap_types: Vec<ApType>,
    /// Rule 5.6.1: Drawn Bonus War Tile details exposed to the drawing player for theater placement.
    pending_bonus_war_tile: Option<PendingWarTileView>,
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
fn build_ui_state_json_inner(engine: &EngineHandle) -> *mut c_char {
    let legal_actions = get_legal_actions(&engine.state, &engine.data);
    let mut event_card_targets: HashMap<usize, Vec<usize>> = HashMap::new();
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
    }
    let eligible_debt_ap_types = eligible_debt_ap_types(&engine.state, &engine.data);
    let eligible_tp_ap_types = eligible_tp_ap_types(&engine.state, &engine.data);
    let pending_bonus_war_tile = engine.state.pending_bonus_war_tile.as_ref().and_then(|p| {
        let wt = engine.data.war_tiles.get(p.tile_idx)?;
        let eff_text = if wt.bonus_effects_text.is_empty() {
            String::new()
        } else {
            wt.bonus_effects_text.join(" • ")
        };
        Some(PendingWarTileView {
            faction: p.faction,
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
    let snapshot = UiStateSnapshot {
        state: &engine.state,
        legal_actions,
        public_log: &engine.public_log,
        ap_audit_rounds: &engine.ap_audit_rounds,
        event_card_targets,
        eligible_debt_ap_types,
        eligible_tp_ap_types,
        pending_bonus_war_tile,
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
        build_ui_state_json_inner(engine)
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
        build_ui_state_json_inner(engine)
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
            .map_or(engine.state.active_player, |p| p.faction);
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
            .map_or(engine.state.active_player, |p| p.faction);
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

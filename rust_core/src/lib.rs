pub mod ai;
pub mod data;
pub mod effects;
pub mod rules;
pub mod state;

#[cfg(test)]
mod tests;

use ai::{choose_action_with_difficulty, choose_best_action, Difficulty};
use data::GameData;
use effects::get_event_card_valid_targets;
use rules::{
    apply_action, collect_public_action_logs, get_legal_actions, record_ap_audit_action, Action,
    ApAuditRound,
};
use serde::Serialize;
use state::GameState;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;

/// Container held across the C-ABI boundary for C# / WPF P/Invoke interop.
pub struct EngineHandle {
    pub data: GameData,
    pub state: GameState,
    /// Strictly sanitized public action log (never leaks hidden Ministry, Event hand, or War Tile identities).
    pub public_log: Vec<String>,
    /// Authoritative itemized Action Point accounting ledger per Action Round (used by AI AP Audit window).
    pub ap_audit_rounds: Vec<ApAuditRound>,
}

#[derive(Serialize)]
struct UiStateSnapshot<'a> {
    state: &'a GameState,
    legal_actions: Vec<Action>,
    public_log: &'a [String],
    ap_audit_rounds: &'a [ApAuditRound],
    /// Maps each playable Event Card's `card_idx` -> list of valid selectable board `space_idx` targets.
    event_card_targets: HashMap<usize, Vec<usize>>,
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

/// Serializes the current `GameState` and `legal_actions` as a UTF-8 JSON string.
/// Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn get_ui_state_json(handle: *const EngineHandle) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            return std::ptr::null_mut();
        }
        let engine = &*handle;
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
        let snapshot = UiStateSnapshot {
            state: &engine.state,
            legal_actions,
            public_log: &engine.public_log,
            ap_audit_rounds: &engine.ap_audit_rounds,
            event_card_targets,
        };
        match serde_json::to_string(&snapshot) {
            Ok(json) => CString::new(json).map_or(std::ptr::null_mut(), CString::into_raw),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Parses a JSON-encoded `Action`, applies it to the engine, and returns the updated UI JSON snapshot.
#[no_mangle]
pub unsafe extern "C" fn apply_action_json(
    handle: *mut EngineHandle,
    action_json: *const c_char,
) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() || action_json.is_null() {
            return std::ptr::null_mut();
        }
        let engine = &mut *handle;
        let Ok(json_str) = CStr::from_ptr(action_json).to_str() else {
            return std::ptr::null_mut();
        };
        let Ok(action) = serde_json::from_str::<Action>(json_str) else {
            return std::ptr::null_mut();
        };
        let before = engine.state.clone();
        if apply_action(&mut engine.state, &engine.data, &action).is_err() {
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
        get_ui_state_json(handle)
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Computes the AI's recommended move as a JSON-encoded `Action` string using
/// a difficulty preset (`0 = Easy ~150ms`, `1 = Normal ~600ms`, `2 = Hard ~2000ms`).
/// Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn compute_ai_move_json(
    handle: *const EngineHandle,
    difficulty_level: u32,
) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            return std::ptr::null_mut();
        }
        let engine = &*handle;
        let difficulty = Difficulty::from_level(difficulty_level);
        let faction = engine.state.active_player;
        let Some(action) =
            choose_action_with_difficulty(&engine.state, faction, difficulty, &engine.data)
        else {
            return std::ptr::null_mut();
        };
        match serde_json::to_string(&action) {
            Ok(json) => CString::new(json).map_or(std::ptr::null_mut(), CString::into_raw),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Computes the AI's recommended move as a JSON-encoded `Action` string using
/// an explicit millisecond time budget.
/// Caller must free the returned string with `free_string`.
#[no_mangle]
pub unsafe extern "C" fn compute_ai_move_ms_json(
    handle: *const EngineHandle,
    time_budget_ms: u64,
) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle.is_null() {
            return std::ptr::null_mut();
        }
        let engine = &*handle;
        let faction = engine.state.active_player;
        let Some(action) = choose_best_action(&engine.state, faction, time_budget_ms, &engine.data)
        else {
            return std::ptr::null_mut();
        };
        match serde_json::to_string(&action) {
            Ok(json) => CString::new(json).map_or(std::ptr::null_mut(), CString::into_raw),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn free_game(handle: *mut EngineHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

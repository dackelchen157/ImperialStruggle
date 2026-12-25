use crate::data::{
    Alignment, ApType, AwardTileKind, Commodity, Era, Faction, GameData, Region, SpaceCategory,
    SpaceSubCategory, WarCode, WarTileBonusEffect,
};
use crate::effects::{
    count_commodity_markets, count_prestige_spaces, count_region_flags, event_card_effect,
    execute_card_effect_with_target, has_any_usa_flag_on_map, list_commodity_market_names,
    list_prestige_space_names, list_region_flag_names,
};
use crate::state::{
    ActiveMinistrySlot, ActiveWarResolutionState, CardZone, ConflictSource, GameState,
    PendingAwiSpecialReward, PendingConquestRefusal, PendingWarTileCasualty, Phase,
    RegionAwardBox, RegionAwardSlot, ResolvedTheaterSummary, TurnTileSlot, TurnTileStatus,
    WarCasualtyKind, WarResolutionStep,
};
use serde::{Deserialize, Serialize};

/// Every legal player or engine transition in Imperial Struggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Action {
    /// Executes start-of-turn setup (era deck, Global Demand, Peace Step 6b deal 3 Event cards, 9 Investment Tiles).
    SetupTurn,
    /// Section 4.1.2 / 4.1.6: Discards 1 excess Event Card from the active player's hand down to 3 cards.
    DiscardEventCard { card_idx: usize },
    /// Selects one Ministry card for the active player during Step 7a (Turns 1, 3, 5).
    SelectMinistry { ministry_idx: usize },
    /// Peace Step 7b (Turns 2, 4, 6): Replaces a face-down Ministry card in `slot_idx` (0 or 1)
    /// with an eligible unused Era Ministry card (placed face-down).
    ExchangeMinistry { slot_idx: usize, ministry_idx: usize },
    /// Peace Step 7b (Turns 2, 4, 6): Finishes optional face-down Ministry exchange (keeping remaining face-down cards).
    FinishMinistryPhase,
    /// Drafts one face-up Investment Tile to begin an Action Round.
    DraftInvestmentTile { tile_idx: usize },
    /// Plays an Event Card from hand (optionally paying 1 TP when using a tile match,
    /// and optionally specifying a human-chosen `target_space_idx`).
    PlayEventCard {
        card_idx: usize,
        pay_tp: bool,
        #[serde(default)]
        target_space_idx: Option<usize>,
    },
    /// Declines playing an Event Card this Action Round and moves to spending AP.
    SkipEvent,
    /// Flags a neutral/Spanish space or unflags an enemy space using the matching AP type.
    ShiftSpace { space_idx: usize, ap_type: ApType },
    /// Builds a Fort on a Fort hex or repairs a damaged friendly Fort using Military AP.
    BuildOrRepairFort { space_idx: usize },
    /// Rule 5.6.6: Deploys a Squadron onto a Naval space (`from_space_idx == None` from Navy Box:
    /// 1 MP empty / 3 MP displace enemy; `from_space_idx == Some(src)` relocate on-map Squadron:
    /// 1 MP empty / 2 MP displace enemy; plus Rule 5.3.4 multi-region surcharge if applicable).
    DeploySquadron {
        space_idx: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_space_idx: Option<usize>,
    },
    /// Constructs a new Squadron from the unbuilt pool into the Navy Box (4 Mil AP; 2 with Ministry).
    ConstructSquadron,
    /// Removes 1 Conflict marker from a space (1 matching AP, or 1 Military AP).
    RemoveConflict {
        space_idx: usize,
        #[serde(default)]
        ap_type: Option<ApType>,
    },
    /// Rule 7.6: Blindly draws the face-down Basic War Tile at `pool_slot_idx` and assigns it
    /// to the next Theater in sequence (Theater 1 -> 2 -> 3 -> 4, or 1 -> 2 -> 3 in AWI)
    /// without revealing its front face until all Basic tiles for the War are placed.
    PickBasicWarTile { pool_slot_idx: usize },
    /// Rule 7.6: Acknowledges the private reveal of all placed Basic War Tiles and closes setup.
    ConfirmBasicWarSetup,
    /// Buys/draws 1 Bonus War Tile for the next War (Rule 5.6.1: 2 Military AP, or free with Military Upgrade icon).
    BuyBonusWarTile,
    /// Rule 5.6.1 Step 1: Picks 1 face-down Bonus War Tile at `pool_slot_idx` from the shuffled
    /// remaining Bonus War Tile pool and flips it face-up privately (final pick).
    PickBonusWarTile { pool_slot_idx: usize },
    /// Rule 5.6.1: Places the drawn `pending_bonus_war_tile` into `theater_idx`.
    /// If `theater_idx` already holds 2 Bonus War Tiles for this faction, `bump_tile_idx`
    /// (an incumbent Bonus War Tile in `theater_idx`) and `relocate_theater_idx`
    /// (another active theater with < 2 Bonus War Tiles) must both be provided.
    PlaceBonusWarTile {
        theater_idx: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bump_tile_idx: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        relocate_theater_idx: Option<usize>,
    },
    /// Event Bonus (e.g., EV_07 Austro-Spanish Rivalry): chooses which opponent Bonus War Tile
    /// (`theater_idx`, `tile_slot_idx`) to remove from the upcoming War and return face-down to their pool.
    SelectOpponentBonusWarTileToRemove {
        theater_idx: usize,
        tile_slot_idx: usize,
    },
    /// Spends 2 AP of `ap_type` to reduce Debt by 1.
    ReduceDebt { ap_type: ApType },
    /// Takes +1 Debt (within Debt Limit) to gain +1 AP of `ap_type`.
    TakeDebtForAp { ap_type: ApType },
    /// Rule 9.1: Spends 1 Treaty Point (TP) as a wild-card +1 AP of the drafted Investment Tile's
    /// Major or Minor AP type (no Debt added).
    SpendTreatyPointForAp { ap_type: ApType },
    /// Activates (exhausts) an owned unexhausted Advantage tile for its AR bonus.
    ActivateAdvantage { advantage_idx: usize },
    /// Activates a once-per-turn active Ministry card ability in `slot_idx` (0 or 1), revealing it if face-down.
    ActivateMinistry { slot_idx: usize },
    /// Finishes the current Action Round and hands control to the next player/phase.
    EndActionRound,
    /// Resolves End-of-Turn Region Awards, Global Demand, and Housekeeping.
    ResolveScoring,
    /// Resolves the scheduled War Turn atomically across all theaters (legacy / batch API).
    ResolveWar,
    /// Interactive War Resolution: begins the War and resolves the first active theater.
    ResolveNextWarTheater,
    /// Interactive War Resolution (Rule 7.2.1): spends CP to conquer `space_idx` (Territory, Fort,
    /// Market, or Naval space) in the active theater immediately after that theater resolves.
    SpendWarConquestPoint { space_idx: usize },
    /// Section 7.2.2: Defender responds to an attacker spending CP on their enemy-controlled Territory
    /// (`refuse = true` pays 3 VP on 1st use / 5 VP on 2nd use, keeps Territory, and blocks repeat CP;
    /// `refuse = false` cedes the Territory to the attacker).
    RespondToConquestRefusal { refuse: bool },
    /// Interactive War Resolution: declines spending any remaining Conquest Points in the active theater.
    FinishWarConquest,
    /// Interactive War Resolution: affected player chooses which eligible Squadron to retire
    /// or Fort to damage from a revealed War Tile effect when >= 2 targets exist in the Theater.
    SelectWarTileCasualty { space_idx: usize },
    /// Section 7.3 (AWI USA / Canada Special Reward): France places a USA Flag (`Alignment::Usa`)
    /// on an eligible Territory (`Northern Colonies`, `Carolinas`, `San Agustín`, or `Québec & Montreal`),
    /// immediately removing flags from any Markets in North America (and Caribbean for USA reward) that become Isolated.
    ApplyAwiUsaFlag { space_idx: usize },
    /// Section 7.3 (AWI USA Special Reward): France removes the flag from a flagged Northern Colonies
    /// sub-Region Fort (`Champlain Valley` or `Ohio Forks`), immediately removing flags from newly Isolated Markets.
    RemoveAwiFortFlag { space_idx: usize },
    /// Section 7.3 (AWI USA / Canada Special Reward): France finishes selecting USA Flags and Fort removals.
    FinishAwiSpecialReward,
    /// Interactive War Resolution: advances to the next active theater (or finishes the War after the last theater).
    AdvanceWarTheater,
}

/// Itemized AP cost breakdown for shifting a space, shared by rules enforcement
/// and the AI Action Point Accounting Ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftCostBreakdown {
    pub base_cost: u8,
    pub is_conflicted_discount: bool,
    pub is_isolated_discount: bool,
    pub is_protected: bool,
    pub huguenot_penalty: bool,
    pub ministry_discount: bool,
    pub advantage_discount: u8,
    #[serde(default)]
    pub multi_region_surcharge: u8,
    pub total_cost: u8,
}

impl ShiftCostBreakdown {
    pub fn format_explanation(&self, ap_label: &str) -> String {
        self.format_explanation_with_source(ap_label, None)
    }

    pub fn format_explanation_with_source(&self, ap_label: &str, adv_source: Option<&str>) -> String {
        let mut parts = Vec::new();
        parts.push(format!("Base {}", self.base_cost));
        if self.is_conflicted_discount && self.is_isolated_discount {
            parts.push("Conflicted & Isolated (->1)".into());
        } else if self.is_conflicted_discount {
            parts.push("Conflicted (->1)".into());
        } else if self.is_isolated_discount {
            parts.push("Isolated (->1)".into());
        }
        if self.is_protected {
            parts.push("Protected (+1)".into());
        }
        if self.huguenot_penalty {
            parts.push("Huguenot (+1)".into());
        }
        if self.ministry_discount {
            parts.push("Ministry (-1)".into());
        }
        if self.advantage_discount > 0 {
            if let Some(src) = adv_source {
                parts.push(format!("-{} {} via {}", self.advantage_discount, ap_label, src));
            } else {
                parts.push(format!("Advantage (-{} {})", self.advantage_discount, ap_label));
            }
        }
        if self.multi_region_surcharge > 0 {
            parts.push(format!(
                "Multi-Region (+{} {}, Rule 5.3.4)",
                self.multi_region_surcharge, ap_label
            ));
        }
        format!("{} = {} {}", parts.join(" • "), self.total_cost, ap_label)
    }
}

/// Returns the active Advantage Tile name granting an AR unflag discount in `region` (if any).
pub fn active_advantage_discount_source(state: &GameState, region: Region) -> Option<&str> {
    match region {
        Region::India if state.ar_india_unflag_discount > 0 => {
            Some(state.ar_india_unflag_source.as_deref().unwrap_or("Silk/Textiles"))
        }
        Region::Caribbean if state.ar_caribbean_unflag_discount > 0 => {
            Some(state.ar_caribbean_unflag_source.as_deref().unwrap_or("Fruit/Rum"))
        }
        Region::NorthAmerica if state.ar_na_unflag_discount > 0 => {
            Some(state.ar_na_unflag_source.as_deref().unwrap_or("Wheat"))
        }
        _ => None,
    }
}

/// Returns the alignment of `space_idx` at the start of the current Action Round
/// (falling back to current alignment if no AR snapshot is active).
#[inline]
fn ar_start_alignment(state: &GameState, space_idx: usize) -> Alignment {
    state
        .ar_start_alignments
        .as_ref()
        .and_then(|v| v.get(space_idx).copied())
        .unwrap_or_else(|| state.spaces[space_idx].alignment)
}

/// Returns the Squadron owner on `space_idx` at the start of the current Action Round
/// (falling back to current Squadron if no AR snapshot is active).
#[inline]
fn ar_start_squadron(state: &GameState, space_idx: usize) -> Option<Faction> {
    state
        .ar_start_squadrons
        .as_ref()
        .and_then(|v| v.get(space_idx).copied())
        .unwrap_or_else(|| state.spaces[space_idx].squadron)
}

/// Evaluates Isolation BFS on `state` for a single Market space:
/// Runs BFS across un-conflicted same-owner Markets along `solid_black_line` (`adjacent`) edges;
/// if it cannot reach an un-conflicted Territory, undamaged Fort, or Naval Squadron controlled
/// by that owner, the Market is Isolated (`true`).
pub fn compute_market_isolated(state: &GameState, space_idx: usize, data: &GameData) -> bool {
    let sdef = &data.spaces[space_idx];
    if sdef.category != SpaceCategory::Market {
        return false;
    }
    let Some(owner) = state.spaces[space_idx].alignment.to_faction() else {
        return false;
    };
    let owner_align = Alignment::from_faction(owner);

    // If the Market itself is conflicted, it cannot traverse through itself; check if any
    // directly adjacent un-conflicted supply anchor exists, else treat as isolated as well.
    let mut visited = vec![false; state.spaces.len()];
    let mut queue = std::collections::VecDeque::new();
    visited[space_idx] = true;
    queue.push_back(space_idx);

    while let Some(u) = queue.pop_front() {
        for &nb in &data.spaces[u].adjacent {
            let nb_st = &state.spaces[nb];
            // Conflict markers block supply lines and anchors
            if nb_st.conflict_markers > 0 {
                continue;
            }
            let nb_def = &data.spaces[nb];
            // Section 5.4.1: Controlled Territories, Forts (including damaged Forts), and Naval spaces
            // all act as supply anchors preventing Market Isolation.
            let is_supply_anchor = ((nb_def.category == SpaceCategory::Territory
                || nb_def.sub_category == SpaceSubCategory::Territory)
                && nb_st.alignment == owner_align)
                || ((nb_def.category == SpaceCategory::Fort
                    || nb_def.sub_category == SpaceSubCategory::Fort)
                    && nb_st.alignment == owner_align)
                || (nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(owner));
            if is_supply_anchor {
                return false;
            }
            if nb_def.category == SpaceCategory::Market
                && nb_st.alignment == owner_align
                && !visited[nb]
            {
                visited[nb] = true;
                queue.push_back(nb);
            }
        }
    }

    true
}

/// Returns whether `space_idx` (a Market) is Isolated as evaluated at the Start of the Action Round
/// (falling back to live BFS when called outside an active Action Round, e.g., in direct unit tests).
pub fn is_market_isolated(state: &GameState, space_idx: usize, data: &GameData) -> bool {
    if data.spaces[space_idx].category != SpaceCategory::Market {
        return false;
    }
    if state.spaces[space_idx].alignment.to_faction().is_none() {
        return false;
    }
    if let Some(ref snap) = state.ar_start_isolated {
        if let Some(&iso) = snap.get(space_idx) {
            return iso;
        }
    }
    compute_market_isolated(state, space_idx, data)
}

/// Captures the Start-of-Action-Round snapshot of alignments, squadrons, and Market Isolation BFS.
pub fn capture_ar_start_snapshot(state: &mut GameState, data: &GameData) {
    let alignments: Vec<Alignment> = state.spaces.iter().map(|s| s.alignment).collect();
    let squadrons: Vec<Option<Faction>> = state.spaces.iter().map(|s| s.squadron).collect();
    let isolated: Vec<bool> = (0..state.spaces.len())
        .map(|idx| compute_market_isolated(state, idx, data))
        .collect();
    state.ar_start_alignments = Some(alignments);
    state.ar_start_squadrons = Some(squadrons);
    state.ar_start_isolated = Some(isolated);
}

/// Section 5.4.1: Checks 1-hop `solid_black_line` Market connectivity with Start-of-AR anti-chaining:
/// A Market is eligible to shift if directly connected to:
/// - A controlled Territory, Fort (including damaged Forts), or Naval space (even acquired this AR), OR
/// - Another controlled Market that has no Conflict marker, was NOT Isolated at the start of the AR,
///   and did NOT change control during the current AR (preventing Market-to-Market daisy-chaining).
/// Political spaces never provide Market connections.
pub fn has_valid_market_connection(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> bool {
    let own_align = Alignment::from_faction(faction);
    data.spaces[space_idx].adjacent.iter().any(|&nb| {
        let nb_st = &state.spaces[nb];
        if nb_st.conflict_markers > 0 {
            return false;
        }
        let nb_def = &data.spaces[nb];
        match nb_def.category {
            SpaceCategory::Political | SpaceCategory::Track => false,
            SpaceCategory::Naval => nb_st.squadron == Some(faction),
            SpaceCategory::Territory => nb_st.alignment == own_align,
            SpaceCategory::Fort => nb_st.alignment == own_align,
            SpaceCategory::Market => {
                nb_st.alignment == own_align
                    && ar_start_alignment(state, nb) == own_align
                    && !is_market_isolated(state, nb, data)
            }
        }
    })
}

/// Section 5.6.3 — Build a Fort:
/// Requires a directly adjacent (`solid_black_line`) un-conflicted friendly **Market, Naval space,
/// or Territory** (NEVER another Fort or Political space) whose control **already existed at the
/// start of the current Action Round** (`ar_start_alignment` / `ar_start_squadron`).
pub fn has_valid_fort_build_connection(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> bool {
    let own_align = Alignment::from_faction(faction);
    data.spaces[space_idx].adjacent.iter().any(|&nb| {
        let nb_st = &state.spaces[nb];
        if nb_st.conflict_markers > 0 {
            return false;
        }
        let nb_def = &data.spaces[nb];
        match nb_def.category {
            SpaceCategory::Market => {
                nb_st.alignment == own_align && ar_start_alignment(state, nb) == own_align
            }
            SpaceCategory::Naval => {
                nb_st.squadron == Some(faction) && ar_start_squadron(state, nb) == Some(faction)
            }
            SpaceCategory::Territory => {
                nb_st.alignment == own_align && ar_start_alignment(state, nb) == own_align
            }
            _ => false,
        }
    })
}

/// Section 5.6.4 — Repair an Opposing Damaged Fort:
/// Requires controlling a directly adjacent (`solid_black_line`) un-conflicted **Naval Space (Squadron)
/// or Market**.
pub fn has_valid_damaged_fort_seize_connection(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> bool {
    let own_align = Alignment::from_faction(faction);
    data.spaces[space_idx].adjacent.iter().any(|&nb| {
        let nb_st = &state.spaces[nb];
        if nb_st.conflict_markers > 0 {
            return false;
        }
        let nb_def = &data.spaces[nb];
        (nb_def.category == SpaceCategory::Market && nb_st.alignment == own_align)
            || (nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(faction))
    })
}

/// Returns the Military AP cost for `faction` to build (Rule 5.6.3) or repair/capture-repair (Rule 5.6.4)
/// a Fort at `space_idx` (including any Rule 5.3.4 Multi-Region surcharge), or `None` if illegal:
/// - Neutral Fort (5.6.3): `printed_cost` (+ Rule 5.3.4); requires Start-of-AR un-conflicted Market/Naval/Territory.
/// - Friendly Damaged Fort (5.6.4): `(printed_cost - 1).max(1)` (+ Rule 5.3.4).
/// - Opposing Damaged Fort (5.6.4): `printed_cost + 1` (+ Rule 5.3.4); requires connected un-conflicted Squadron or Market.
/// - Undamaged Opposing Fort: `None` (never takeable in a Peace Turn).
pub fn fort_action_cost(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> Option<u8> {
    let sdef = &data.spaces[space_idx];
    if sdef.category != SpaceCategory::Fort || sdef.sub_category != SpaceSubCategory::Fort {
        return None;
    }
    let sstate = &state.spaces[space_idx];
    let own_align = Alignment::from_faction(faction);
    let opp_align = Alignment::from_faction(faction.opponent());
    let build_cost = sdef.control_cost.max(1);
    let region_surcharge = state.multi_region_surcharge(ApType::Military, sdef.region);

    if sstate.alignment == Alignment::Neutral {
        if has_valid_fort_build_connection(state, faction, space_idx, data) {
            Some(build_cost.saturating_add(region_surcharge))
        } else {
            None
        }
    } else if sstate.alignment == own_align && sstate.fort_damaged {
        let repair_base = build_cost.saturating_sub(1).max(1);
        Some(repair_base.saturating_add(region_surcharge))
    } else if sstate.alignment == opp_align && sstate.fort_damaged {
        if has_valid_damaged_fort_seize_connection(state, faction, space_idx, data) {
            Some(build_cost.saturating_add(1).saturating_add(region_surcharge))
        } else {
            None
        }
    } else {
        None
    }
}

/// Section 5.6.6: Returns the base Military AP cost to deploy a Squadron to `space_idx`
/// from `from_space_idx` (`None` = Navy Box, `Some(src)` = relocate an on-map Naval Squadron):
/// - Empty Naval Space: **1 MP** (from Navy Box or on-map).
/// - Opposing Squadron: **3 MP** from Navy Box, or **2 MP** relocating from another on-map Naval space.
/// - EV_04 South Sea Speculation AR discount reduces Navy Box deployments down to 0 MP.
#[inline]
pub fn deploy_squadron_cost_from(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    from_space_idx: Option<usize>,
) -> u8 {
    let is_enemy = matches!(state.spaces[space_idx].squadron, Some(owner) if owner != faction);
    let base: u8 = match (is_enemy, from_space_idx) {
        (false, _) => 1,
        (true, None) => 3,
        (true, Some(_)) => 2,
    };
    if from_space_idx.is_none() {
        base.saturating_sub(state.ar_squadron_cost_discount)
    } else {
        base
    }
}

/// Convenience wrapper for Section 5.6.6 Navy Box Squadron deployment cost (1 MP empty, 3 MP opposing,
/// minus any EV_04 AR discount).
#[inline]
pub fn deploy_squadron_cost(state: &GameState, faction: Faction, space_idx: usize) -> u8 {
    deploy_squadron_cost_from(state, faction, space_idx, None)
}

/// Returns the total Military AP cost to deploy a Squadron to `space_idx` from `from_space_idx`,
/// including any Rule 5.3.4 multi-region surcharge for entering a new Region with MP.
#[inline]
pub fn deploy_squadron_total_cost(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    from_space_idx: Option<usize>,
    data: &GameData,
) -> u8 {
    let base = deploy_squadron_cost_from(state, faction, space_idx, from_space_idx);
    let surcharge = state.multi_region_surcharge(ApType::Military, data.spaces[space_idx].region);
    base.saturating_add(surcharge)
}

/// Returns `true` if `space_idx` is Protected by `faction` (directly adjacent via `solid_black_line`
/// to an un-conflicted undamaged Fort controlled by `faction` OR an un-conflicted Naval Space with
/// `faction`'s Squadron). Used by Rule 5.6.2 Conflict Marker removal discounts.
pub fn is_protected_by_player(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> bool {
    let own_align = Alignment::from_faction(faction);
    data.spaces[space_idx].adjacent.iter().any(|&nb| {
        let nb_def = &data.spaces[nb];
        let nb_st = &state.spaces[nb];
        if nb_st.conflict_markers > 0 {
            return false;
        }
        let friendly_fort = nb_def.category == SpaceCategory::Fort
            && nb_def.sub_category == SpaceSubCategory::Fort
            && nb_st.alignment == own_align
            && !nb_st.fort_damaged;
        let friendly_sq =
            nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(faction);
        friendly_fort || friendly_sq
    })
}

/// Rule 5.6.2: Exact Military AP (MP) cost for `remover` to remove a Conflict Marker on `space_idx`:
/// - Standard Conflict marker (`Markers_Conflict.png`, including Advantage Tiles like Algonquin Raids): **2 MP** (or **1 MP** if Protected by `remover`).
/// - `+1 MP` markup Conflict marker (`Markers_Conflictb.png`, strictly for Events explicitly specifying `+1 MP` such as Haitian Revolution): **3 MP** (or **2 MP** if Protected by `remover`).
pub fn remove_conflict_cost(
    state: &GameState,
    remover: Faction,
    space_idx: usize,
    data: &GameData,
) -> u8 {
    let is_plus_one = state
        .spaces
        .get(space_idx)
        .and_then(|s| s.conflict_source)
        .map_or(false, |src| src.is_plus_one_markup());
    let base: u8 = if is_plus_one { 3 } else { 2 };
    let after_prot = if is_protected_by_player(state, remover, space_idx, data) {
        base.saturating_sub(1)
    } else {
        base
    };
    let region_surcharge = data
        .spaces
        .get(space_idx)
        .map_or(0, |s| state.multi_region_surcharge(ApType::Military, s.region));
    after_prot.saturating_add(region_surcharge)
}

/// Returns the matching AP type for clearing a Conflict Marker on `space_idx` (Rule 5.6.2: Military AP).
#[inline]
pub fn matching_ap_for_space(sdef: &crate::data::SpaceDef) -> ApType {
    match sdef.category {
        SpaceCategory::Political => ApType::Diplomacy,
        SpaceCategory::Market => ApType::Economic,
        SpaceCategory::Territory | SpaceCategory::Fort | SpaceCategory::Naval | SpaceCategory::Track => ApType::Military,
    }
}

/// Returns `true` if `alignment` is flagged by ANY non-friendly faction
/// (opponent Britain/France, Spain, or future USA flag) — i.e., shifting it is an unflag action.
#[inline]
pub fn is_non_friendly_flag(alignment: Alignment, actor: Faction) -> bool {
    alignment != Alignment::Neutral && alignment != Alignment::from_faction(actor)
}

/// Computes the full AP cost breakdown for `faction` to shift/flag/unflag `space_idx`,
/// enforcing Conflicted (base 1 AP), Start-of-AR Isolation BFS (base 1 AP),
/// 1-hop `solid_black_line` Fort/Squadron Protection (+1 AP even if Conflicted or Isolated),
/// Huguenots, and active Ministry discounts.
pub fn compute_shift_cost_breakdown(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> ShiftCostBreakdown {
    let sdef = &data.spaces[space_idx];
    let sstate = &state.spaces[space_idx];
    let opp = faction.opponent();
    let opp_align = Alignment::from_faction(opp);

    let base_cost = sdef.control_cost.max(1);
    let mut cost = base_cost;

    // Section 5.4.2 exact order of operations:
    // 1. Set base to 1 if Conflicted or Isolated (opponent-flagged Market)
    let is_conflicted_discount = sstate.conflict_markers > 0;
    if is_conflicted_discount {
        cost = 1;
    }

    let is_isolated_discount = sdef.category == SpaceCategory::Market
        && sstate.alignment == opp_align
        && is_market_isolated(state, space_idx, data);
    if is_isolated_discount {
        cost = 1;
    }

    // 2. Apply Advantage Tile & Ministry/Event reductions BEFORE Protection (min 1)
    let mut ministry_discount = false;
    if faction == Faction::Britain {
        // M-6 Jonathan Swift: Scotland/Ireland cost -1 Dip AP to flag
        if state.has_active_ministry(Faction::Britain, "M-6", data)
            && sstate.alignment == Alignment::Neutral
            && (sdef.name.starts_with("Scotland") || sdef.name.starts_with("Ireland"))
        {
            cost = cost.saturating_sub(1).max(1);
            ministry_discount = true;
        }
        // M-22 Edmund Burke: Sons of Liberty & USA spaces cost -1 Dip AP
        if state.has_active_ministry(Faction::Britain, "M-22", data)
            && (sdef.name.starts_with("Sons of Liberty") || sdef.name.starts_with("USA"))
        {
            cost = cost.saturating_sub(1).max(1);
            ministry_discount = true;
        }
        // EV_17 Pacte de Famille (Britain): FR-flagged Spain/Austria spaces cost -1 Dip AP to unflag this AR
        if state.ar_spain_austria_unflag_discount
            && sstate.alignment == Alignment::France
            && (sdef.name.starts_with("Spain") || sdef.name.starts_with("Austria"))
        {
            cost = cost.saturating_sub(1).max(1);
            ministry_discount = true;
        }
        // M-16 Charles Hanbury Williams: FR-flagged Prussia, German States, Russia cost -1 Dip AP to unflag this AR
        if state.ar_ch_williams_discount
            && sstate.alignment == Alignment::France
            && (sdef.name.starts_with("Prussia")
                || sdef.name.starts_with("German States")
                || sdef.name.starts_with("Russia"))
        {
            cost = cost.saturating_sub(1).max(1);
            ministry_discount = true;
        }
        // M-21 Townshend Acts: Markets of the marked Global Demand commodity cost -1 Econ AP to unflag this turn
        if let Some(marked_comm) = state.turn_townshend_commodity {
            if sdef.category == SpaceCategory::Market
                && is_non_friendly_flag(sstate.alignment, faction)
                && sdef.commodity == Some(marked_comm)
            {
                cost = cost.saturating_sub(1).max(1);
                ministry_discount = true;
            }
        }
    }

    // Regional Market unflag discounts from Advantage Tiles (Silk/Textiles, Fruit/Rum, Wheat) — min 1 AP.
    // Triggers on ANY non-friendly flag (France, Britain, Spain, or USA), NOT only `faction.opponent()`!
    let mut advantage_discount: u8 = 0;
    if sdef.category == SpaceCategory::Market && is_non_friendly_flag(sstate.alignment, faction) {
        let adv_disc = match sdef.region {
            Region::India => state.ar_india_unflag_discount,
            Region::Caribbean => state.ar_caribbean_unflag_discount,
            Region::NorthAmerica => state.ar_na_unflag_discount,
            _ => 0,
        };
        if adv_disc > 0 {
            let discounted = cost.saturating_sub(adv_disc).max(1);
            advantage_discount = cost.saturating_sub(discounted);
            cost = discounted;
        }
    }

    // 3. Apply +1 Protection AFTER reductions:
    //    Per Section 3.5 / 3.6 / 5.4.2, a Protected space is a FLAGGED opponent Market (`sstate.alignment == opp_align`)
    //    directly adjacent (`solid_black_line`) to an undamaged opponent Fort or opponent Squadron.
    //    Unflagged (Neutral) Markets are NEVER Protected!
    let is_protected = sdef.category == SpaceCategory::Market
        && sstate.alignment == opp_align
        && sdef.adjacent.iter().any(|&nb| {
            let nb_def = &data.spaces[nb];
            let nb_st = &state.spaces[nb];
            let enemy_fort = (nb_def.category == SpaceCategory::Fort
                || nb_def.sub_category == SpaceSubCategory::Fort)
                && nb_st.alignment == opp_align
                && !nb_st.fort_damaged;
            let enemy_sq = nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(opp);
            enemy_fort || enemy_sq
        });
    if is_protected {
        cost = cost.saturating_add(1);
    }

    // 4. Huguenot marker adds +1 AP cost for Britain
    let huguenot_penalty = sstate.huguenot_marker && faction == Faction::Britain;
    if huguenot_penalty {
        cost = cost.saturating_add(1);
    }

    // 5. Final minimum floor of 1 AP for the space shift itself, THEN add Rule 5.3.4 Multi-Region Surcharge
    cost = cost.max(1);
    let ap_type = matching_ap_for_space(sdef);
    let multi_region_surcharge = state.multi_region_surcharge(ap_type, sdef.region);
    cost = cost.saturating_add(multi_region_surcharge);

    ShiftCostBreakdown {
        base_cost,
        is_conflicted_discount,
        is_isolated_discount,
        is_protected,
        huguenot_penalty,
        ministry_discount,
        advantage_discount,
        multi_region_surcharge,
        total_cost: cost,
    }
}

/// Formats a concise, authoritative hover-tooltip cost breakdown for a legal map-space action
/// (including any Rule 5.3.4 `+1 Multi-Region` surcharge) for WPF `BoardSpaceViewModel`.
pub fn format_space_action_hint(
    state: &GameState,
    faction: Faction,
    action: &Action,
    data: &GameData,
) -> Option<String> {
    match action {
        Action::ShiftSpace { space_idx, ap_type } => {
            let sdef = data.spaces.get(*space_idx)?;
            let was_non_friendly = state
                .spaces
                .get(*space_idx)
                .map_or(false, |s| is_non_friendly_flag(s.alignment, faction));
            let verb = if was_non_friendly { "Unflag" } else { "Flag" };
            let bd = compute_shift_cost_breakdown(state, faction, *space_idx, data);
            let adv_src = if bd.advantage_discount > 0 {
                active_advantage_discount_source(state, sdef.region)
            } else {
                None
            };
            let short = ap_short(*ap_type);
            Some(format!(
                "{} ({})",
                verb,
                bd.format_explanation_with_source(short, adv_src)
            ))
        }
        Action::BuildOrRepairFort { space_idx } => {
            let sdef = data.spaces.get(*space_idx)?;
            let st = state.spaces.get(*space_idx)?;
            let cost = fort_action_cost(state, faction, *space_idx, data)?;
            let surcharge = state.multi_region_surcharge(ApType::Military, sdef.region);
            let own_align = Alignment::from_faction(faction);
            let printed = sdef.control_cost.max(1);
            let (verb, base_desc) = if st.alignment == Alignment::Neutral {
                ("Build Fort", format!("Base {} (Rule 5.6.3)", printed))
            } else if st.alignment == own_align {
                (
                    "Repair Friendly Fort",
                    format!("Printed {} - 1 = {} (Rule 5.6.4)", printed, printed.saturating_sub(1).max(1)),
                )
            } else {
                (
                    "Capture & Repair Enemy Fort",
                    format!("Printed {} + 1 = {} (Rule 5.6.4)", printed, printed.saturating_add(1)),
                )
            };
            if surcharge > 0 {
                Some(format!(
                    "{} ({} • Multi-Region (+1 MP, Rule 5.3.4) = {} MP)",
                    verb, base_desc, cost
                ))
            } else {
                Some(format!("{} ({} = {} MP)", verb, base_desc, cost))
            }
        }
        Action::DeploySquadron {
            space_idx,
            from_space_idx,
        } => {
            let sdef = data.spaces.get(*space_idx)?;
            let st = state.spaces.get(*space_idx)?;
            let cost = deploy_squadron_total_cost(state, faction, *space_idx, *from_space_idx, data);
            let surcharge = state.multi_region_surcharge(ApType::Military, sdef.region);
            let displaced = st.squadron.map_or(false, |sq| sq != faction);
            let (verb, base_desc) = match (from_space_idx, displaced) {
                (None, true) => (
                    "Deploy Squadron".to_string(),
                    "3 MP (From Navy Box vs Enemy Squadron)".to_string(),
                ),
                (None, false) => (
                    "Deploy Squadron".to_string(),
                    "1 MP (From Navy Box -> Empty Naval)".to_string(),
                ),
                (Some(src), true) => {
                    let src_name = data.spaces.get(*src).map_or("On-Map", |s| s.name.as_str());
                    (
                        format!("Relocate from {}", src_name),
                        "2 MP (Relocate On-Map vs Enemy Squadron)".to_string(),
                    )
                }
                (Some(src), false) => {
                    let src_name = data.spaces.get(*src).map_or("On-Map", |s| s.name.as_str());
                    (
                        format!("Relocate from {}", src_name),
                        "1 MP (Relocate On-Map -> Empty Naval)".to_string(),
                    )
                }
            };
            let mut parts = vec![base_desc];
            if from_space_idx.is_none() && state.ar_squadron_cost_discount > 0 {
                parts.push(format!("-{} MP Discount", state.ar_squadron_cost_discount));
            }
            if surcharge > 0 {
                parts.push("Multi-Region (+1 MP, Rule 5.3.4)".to_string());
            }
            Some(format!("{} ({} = {} MP)", verb, parts.join(" • "), cost))
        }
        Action::RemoveConflict { space_idx, .. } => {
            let sdef = data.spaces.get(*space_idx)?;
            let cost = remove_conflict_cost(state, faction, *space_idx, data);
            let surcharge = state.multi_region_surcharge(ApType::Military, sdef.region);
            let plus_one = state.spaces[*space_idx]
                .conflict_source
                .map_or(false, |src| src.is_plus_one_markup());
            let protected = is_protected_by_player(state, faction, *space_idx, data);
            let mut parts = vec![if plus_one {
                "+1 Markup 3".to_string()
            } else {
                "Standard 2".to_string()
            }];
            if protected {
                parts.push("Protected (-1)".to_string());
            }
            if surcharge > 0 {
                parts.push("Multi-Region (+1 MP, Rule 5.3.4)".to_string());
            }
            Some(format!(
                "Remove Conflict ({} = {} MP)",
                parts.join(" • "),
                cost
            ))
        }
        _ => None,
    }
}

/// Computes the exact AP cost for `faction` to shift/flag/unflag `space_idx`.
pub fn shift_space_cost(
    state: &GameState,
    faction: Faction,
    space_idx: usize,
    data: &GameData,
) -> u8 {
    compute_shift_cost_breakdown(state, faction, space_idx, data).total_cost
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

/// Computes the base Military AP cost for `faction` to construct a new Squadron
/// (4 MP base; 2 MP with M-10 Edmond Halley / M-15 Admiral Anson / M-11 with NA Squadron),
/// prior to any EV_04 South Sea Speculation AR discount.
pub fn squadron_construct_base_cost(state: &GameState, faction: Faction, data: &GameData) -> u8 {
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

/// Computes the Military AP cost for `faction` to construct a new Squadron
/// (including Ministry discounts and EV_04 South Sea Speculation AR discount, which can reach 0 MP).
pub fn squadron_construct_cost(state: &GameState, faction: Faction, data: &GameData) -> u8 {
    squadron_construct_base_cost(state, faction, data).saturating_sub(state.ar_squadron_cost_discount)
}

/// Returns all legal actions available in the current `GameState`.
/// Returns whether the active player currently has at least one legally playable Event Card
/// in hand for the current Action Round (considering the drafted Investment Tile's Event icon,
/// Treaty Points, and M-8 Bank of England / M-25 Condorcet Ministries).
pub fn has_playable_event_card(state: &GameState, data: &GameData) -> bool {
    if state.event_window_closed || state.event_played_this_ar {
        return false;
    }
    let p = state.active_player;
    let hand = state.hand_cards(p);
    if hand.is_empty() {
        return false;
    }
    let tp = state.tracks(p).treaty_points;
    let has_condorcet =
        !state.turn_m25_event_used && state.has_active_ministry(p, "M-25", data);
    let has_boe = !state.turn_m8_econ_event_used && state.has_active_ministry(p, "M-8", data);

    for card_idx in hand {
        let cdef = &data.event_cards[card_idx];
        let icon_matches_major = match (cdef.tile_match_icon, state.active_major_action) {
            (None, _) => true,
            (Some(req), Some(maj)) => req == maj,
            _ => false,
        };
        let boe_override =
            state.can_play_event && has_boe && cdef.tile_match_icon == Some(ApType::Economic);
        let free_play =
            ((state.can_play_event || has_condorcet) && icon_matches_major) || boe_override;
        if free_play || (state.can_play_event && tp >= 1) {
            return true;
        }
    }
    false
}

/// Rule 6.1: Returns the eligible AP types that the active player may assign Taken Debt to
/// during the current Action Round — the deduplicated union of:
/// (a) the drafted Investment Tile's Major AP type,
/// (b) the drafted Investment Tile's Minor AP type, and
/// (c) any AP type granted by an Event card played during this Action Round.
pub fn eligible_debt_ap_types(state: &GameState, data: &GameData) -> Vec<ApType> {
    let mut out = Vec::with_capacity(3);
    if let Some(maj) = state.major_ap_type {
        out.push(maj);
    } else if let Some(tid) = state.selected_tile {
        if let Some(tdef) = data.investment_tiles.get(tid) {
            out.push(tdef.major_action);
        }
    }
    if let Some(min) = state.minor_ap_type {
        if !state.minor_ap_used && !out.contains(&min) {
            out.push(min);
        }
    } else if let Some(tid) = state.selected_tile {
        if let Some(tdef) = data.investment_tiles.get(tid) {
            if !state.minor_ap_used && !out.contains(&tdef.minor_action) {
                out.push(tdef.minor_action);
            }
        }
    }
    for &ap in &state.ar_event_ap_types {
        if !out.contains(&ap) {
            out.push(ap);
        }
    }
    out
}

/// Rule 9.1: Returns the eligible AP types that the active player may convert Treaty Points (1 TP -> +1 AP)
/// into during the current Action Round — strictly the drafted Investment Tile's Major and Minor AP types
/// (excluding an already-spent Minor pool per Rule 5.3.2).
pub fn eligible_tp_ap_types(state: &GameState, data: &GameData) -> Vec<ApType> {
    let mut out = Vec::with_capacity(2);
    if let Some(maj) = state.major_ap_type {
        out.push(maj);
    } else if let Some(tid) = state.selected_tile {
        if let Some(tdef) = data.investment_tiles.get(tid) {
            out.push(tdef.major_action);
        }
    }
    if let Some(min) = state.minor_ap_type {
        if !state.minor_ap_used && !out.contains(&min) {
            out.push(min);
        }
    } else if let Some(tid) = state.selected_tile {
        if let Some(tdef) = data.investment_tiles.get(tid) {
            if !state.minor_ap_used && !out.contains(&tdef.minor_action) {
                out.push(tdef.minor_action);
            }
        }
    }
    out
}

/// Returns whether `p` can legally activate Advantage `adv_idx` right now
/// (owned, not acquired this AR, not exhausted, and satisfies any explicit AP cost & target prerequisites).
pub fn can_activate_advantage(
    state: &GameState,
    p: Faction,
    adv_idx: usize,
    data: &GameData,
) -> bool {
    let Some(st) = state.advantages.get(adv_idx) else {
        return false;
    };
    if st.owner != Some(p)
        || st.acquired_this_turn
        || st.is_exhausted
        || state.is_advantage_suspended(adv_idx, data)
    {
        return false;
    }
    let Some(adv_def) = data.advantages.get(adv_idx) else {
        return false;
    };
    let opp = p.opponent();
    let has_enemy_matching = |pred: &dyn Fn(&crate::data::SpaceDef) -> bool| -> bool {
        data.map_space_indices.iter().any(|&idx| {
            let sd = &data.spaces[idx];
            is_space_unlocked(state, idx, data)
                && is_non_friendly_flag(state.spaces[idx].alignment, p)
                && pred(sd)
        })
    };

    match adv_def.name.as_str() {
        "Fur Trade" => {
            state.econ_ap >= 1
                && has_enemy_matching(&|sd| {
                    sd.region == Region::NorthAmerica && sd.category == SpaceCategory::Market
                })
        }
        "German Diplomacy" => {
            state.dip_ap >= 1
                && has_enemy_matching(&|sd| {
                    sd.region == Region::Europe
                        && (sd.name.starts_with("Russia")
                            || sd.name.starts_with("Sweden")
                            || sd.name.starts_with("Bavaria"))
                })
        }
        "Silesia Negotiations" | "Silesian Negotiations" => {
            state.dip_ap >= 1
                && has_enemy_matching(&|sd| {
                    sd.region == Region::Europe
                        && (sd.name.starts_with("Prussia")
                            || sd.name.starts_with("German States")
                            || sd.name.starts_with("Hanover")
                            || sd.name.starts_with("Saxony")
                            || sd.name.starts_with("Bavaria"))
                })
        }
        "Italy Influence" => {
            state.dip_ap >= 1
                && has_enemy_matching(&|sd| {
                    sd.region == Region::Europe
                        && (sd.name.starts_with("Spain") || sd.name.starts_with("Austria"))
                })
        }
        "Naval Bastion" => {
            state.mil_ap >= 1
                && data
                    .map_space_indices
                    .iter()
                    .any(|&idx| data.spaces[idx].category == SpaceCategory::Naval && state.spaces[idx].squadron == Some(opp))
        }
        "Slaving Contracts" => state.mil_ap >= 2 && state.tracks(p).unbuilt_squadrons > 0,
        _ => true,
    }
}

/// Counts France-controlled Savoy, Sardinia, and Spain/Austria Prestige spaces (max 3) for M-1 The Cardinal Ministers.
fn count_m1_cardinal_ministers_bonus(state: &GameState, data: &GameData) -> u8 {
    let mut cnt: u8 = 0;
    for &idx in &data.map_space_indices {
        if state.spaces[idx].alignment != Alignment::France {
            continue;
        }
        let sd = &data.spaces[idx];
        let qualifies = sd.name.starts_with("Savoy")
            || sd.name.starts_with("Sardinia")
            || (sd.is_prestige && (sd.name.starts_with("Spain") || sd.name.starts_with("Austria")));
        if qualifies {
            cnt = cnt.saturating_add(1);
        }
    }
    cnt.min(3)
}

/// Counts France's un-conflicted Scotland/Ireland spaces (+1 per Jacobite Victory marker, max 4) for M-4 Jacobite Uprisings.
pub fn count_m4_jacobite_vp(state: &GameState, data: &GameData) -> u8 {
    let mut cnt: u8 = 0;
    for &idx in &data.map_space_indices {
        if state.spaces[idx].alignment != Alignment::France || state.spaces[idx].conflict_markers > 0 {
            continue;
        }
        let sd = &data.spaces[idx];
        if sd.name.starts_with("Scotland") || sd.name.starts_with("Ireland") {
            cnt = cnt.saturating_add(1);
        }
    }
    cnt = cnt.saturating_add(state.jacobite_victory_markers);
    cnt.min(4)
}

/// Permanently defeats the Jacobite cause (WAS4 BR 2+ victory OR BR M-20 Papacy-Hanover Negotiations):
/// sets `jacobite_defeated = true`, permanently removes M-4 (`Jacobite Uprisings`) from the available
/// Ministry pool, and immediately strips M-4 from France's active Ministry slots if currently held.
pub fn apply_jacobite_defeat(state: &mut GameState, data: &GameData) {
    state.jacobite_defeated = true;
    if let Some(jac) = data.ministry_cards.iter().find(|c| c.id == "M-4") {
        state.removed_ministries[jac.idx] = true;
        let fr = state.tracks_mut(Faction::France);
        for slot_idx in 0..2 {
            if fr.active_ministries[slot_idx].map_or(false, |s| s.ministry_idx == jac.idx) {
                fr.active_ministries[slot_idx] = None;
                fr.ministry_used_this_turn[slot_idx] = false;
            }
        }
    }
}

/// Returns true if the active Ministry card in `slot_idx` (0 or 1) has an active once-per-turn
/// triggerable ability whose conditions are currently met during `ActionRoundSpendAp`.
pub fn can_activate_ministry_slot(
    state: &GameState,
    p: Faction,
    slot_idx: usize,
    data: &GameData,
) -> bool {
    if slot_idx >= 2 || state.phase != Phase::ActionRoundSpendAp || state.active_player != p {
        return false;
    }
    let tracks = state.tracks(p);
    if tracks.ministry_used_this_turn[slot_idx] {
        return false;
    }
    let Some(slot) = tracks.active_ministries[slot_idx] else {
        return false;
    };
    let Some(mdef) = data.ministry_cards.get(slot.ministry_idx) else {
        return false;
    };
    let tile_def = state
        .selected_tile
        .and_then(|tid| data.investment_tiles.get(tid));

    match mdef.id.as_str() {
        // M-1 The Cardinal Ministers (FR): Once/turn when tile has any Dip AP -> +1..3 Dip AP
        "M-1" => {
            tile_def.map_or(false, |t| t.diplomacy_ap > 0)
                && count_m1_cardinal_ministers_bonus(state, data) > 0
        }
        // M-4 Jacobite Uprisings (FR): Once/turn spend 3 Mil AP -> score 1..4 VP for FR Scotland/Ireland + Jacobite Victory
        "M-4" => state.mil_ap >= 3 && count_m4_jacobite_vp(state, data) > 0,
        // M-5 Robert Walpole (BR): Once/turn draw 1 Event card, then discard 1 Event card
        "M-5" => {
            !state.draw_deck_order.is_empty()
                || state.card_zones.iter().any(|&z| z == CardZone::InDiscardPile)
        }
        // M-8 Bank of England (BR): Once/turn increase Debt Limit by 1 (printed 2nd Printing text)
        "M-8" => tracks.debt_limit < 30,
        // M-9 New World Huguenots (FR): Once/turn place 1 Huguenots marker on a FR Territory in NA/Caribbean without one
        "M-9" => data.map_space_indices.iter().any(|&idx| {
            let sd = &data.spaces[idx];
            sd.sub_category == SpaceSubCategory::Territory
                && matches!(sd.region, Region::NorthAmerica | Region::Caribbean)
                && state.spaces[idx].alignment == Alignment::France
                && !state.spaces[idx].huguenot_marker
        }),
        // M-10 Edmond Halley (BR): Once/turn if BR has Squadron in Europe, discard 1 Event card -> +1 TP
        "M-10" => {
            let has_eu_sq = data.map_space_indices.iter().any(|&idx| {
                data.spaces[idx].category == SpaceCategory::Naval
                    && data.spaces[idx].region == Region::Europe
                    && state.spaces[idx].squadron == Some(Faction::Britain)
            });
            has_eu_sq && !state.hand_cards(p).is_empty()
        }
        // M-11 Choiseul (FR): Once/turn when taking a Military action -> +1 Mil AP
        "M-11" => tile_def.map_or(false, |t| t.military_ap > 0),
        // M-15 Pitt the Elder (BR): Once/turn when taking a Diplomatic action -> +1 Dip AP
        "M-15" => tile_def.map_or(false, |t| t.diplomacy_ap > 0),
        // M-16 Charles Hanbury Williams (BR): Once/turn FR spaces in Prussia/German States/Russia cost -1 Dip AP to unflag this AR
        "M-16" => !state.ar_ch_williams_discount,
        // M-20 Papacy-Hanover Negotiations (BR): Once/turn when taking a Diplomatic action -> +2 Dip AP for Scotland/Ireland
        "M-20" => {
            tile_def.map_or(false, |t| t.diplomacy_ap > 0)
                && data.map_space_indices.iter().any(|&idx| {
                    let sd = &data.spaces[idx];
                    (sd.name.starts_with("Scotland") || sd.name.starts_with("Ireland"))
                        && state.spaces[idx].alignment != Alignment::Britain
                })
        }
        // M-21 Townshend Acts (BR): Once/turn mark a Global Demand commodity (-1 EP to unflag its Markets this turn)
        "M-21" => state.turn_townshend_commodity.is_none() && !state.global_demand.is_empty(),
        // M-22 Edmund Burke (BR): Once/turn when Major Action is Diplomacy -> +1..2 Dip AP (1 per BR Ireland space)
        "M-22" => {
            state.active_major_action == Some(ApType::Diplomacy)
                && crate::effects::count_country_flags(state, "Ireland", Faction::Britain, data) > 0
        }
        _ => false,
    }
}

pub fn get_legal_actions(state: &GameState, data: &GameData) -> Vec<Action> {
    let mut actions = Vec::new();
    if state.phase == Phase::GameOver {
        return actions;
    }

    // Rule 5.6.1: If a Bonus War Tile draw is pending, ONLY PickBonusWarTile (step 1) or
    // PlaceBonusWarTile (step 2) is legal.
    if let Some(pending) = &state.pending_bonus_war_tile {
        if !pending.is_picked {
            if pending.face_down_pool.is_empty() {
                // Defensive release if pool is unexpectedly empty
                actions.push(Action::PickBonusWarTile { pool_slot_idx: 0 });
            } else {
                for slot in 0..pending.face_down_pool.len() {
                    actions.push(Action::PickBonusWarTile { pool_slot_idx: slot });
                }
            }
            return actions;
        }
        if let Some(uw) = &state.upcoming_war {
            let p = pending.faction;
            let mut open_theaters = Vec::new();
            let mut full_theaters = Vec::new();
            for i in 0..4 {
                if !uw.theaters[i].is_used {
                    continue;
                }
                if state.theater_bonus_tile_count(p, i, data) < 2 {
                    open_theaters.push(i);
                } else {
                    full_theaters.push(i);
                }
            }

            let forced_valid = pending
                .forced_theater_idx
                .filter(|&ft| ft < 4 && uw.theaters[ft].is_used);

            if let Some(ft) = forced_valid {
                if open_theaters.contains(&ft) {
                    actions.push(Action::PlaceBonusWarTile {
                        theater_idx: ft,
                        bump_tile_idx: None,
                        relocate_theater_idx: None,
                    });
                    return actions;
                } else if !open_theaters.is_empty() {
                    for inc_tid in state.theater_bonus_tiles(p, ft, data) {
                        for &dest in &open_theaters {
                            actions.push(Action::PlaceBonusWarTile {
                                theater_idx: ft,
                                bump_tile_idx: Some(inc_tid),
                                relocate_theater_idx: Some(dest),
                            });
                        }
                    }
                    return actions;
                }
            }

            for &t_idx in &open_theaters {
                actions.push(Action::PlaceBonusWarTile {
                    theater_idx: t_idx,
                    bump_tile_idx: None,
                    relocate_theater_idx: None,
                });
            }
            if !open_theaters.is_empty() {
                for &t_idx in &full_theaters {
                    for inc_tid in state.theater_bonus_tiles(p, t_idx, data) {
                        for &dest in &open_theaters {
                            actions.push(Action::PlaceBonusWarTile {
                                theater_idx: t_idx,
                                bump_tile_idx: Some(inc_tid),
                                relocate_theater_idx: Some(dest),
                            });
                        }
                    }
                }
            }
        }
        // Defensive fallback: if all active theaters are already 2/2 full (or no upcoming war),
        // expose a release PlaceBonusWarTile so the engine & AI can never deadlock with 0 legal actions.
        if actions.is_empty() {
            actions.push(Action::PlaceBonusWarTile {
                theater_idx: 0,
                bump_tile_idx: None,
                relocate_theater_idx: None,
            });
        }
        return actions;
    }

    // Pending opponent Bonus War Tile removal (e.g. EV_07 Austro-Spanish Rivalry Governance Bonus)
    if let Some(ref rem) = state.pending_opponent_war_tile_removal {
        let candidates = state.list_placed_bonus_war_tiles(rem.opponent_faction, data);
        for (theater_idx, tile_slot_idx, _) in candidates {
            actions.push(Action::SelectOpponentBonusWarTileToRemove {
                theater_idx,
                tile_slot_idx,
            });
        }
        if actions.is_empty() {
            actions.push(Action::SelectOpponentBonusWarTileToRemove {
                theater_idx: 0,
                tile_slot_idx: 0,
            });
        }
        return actions;
    }

    // Rule 7.6: After TurnSetup deals the turn's board/cards, pause for blind sequential Basic War Tile setup.
    if state.phase != Phase::TurnSetup {
        if let Some(pb) = &state.pending_basic_war_setup {
            if (pb.placed_tiles.len() as u8) < pb.required_count && !pb.face_down_pool.is_empty() {
                for slot in 0..pb.face_down_pool.len() {
                    actions.push(Action::PickBasicWarTile { pool_slot_idx: slot });
                }
            } else {
                actions.push(Action::ConfirmBasicWarSetup);
            }
            return actions;
        }
    }

    match state.phase {
        Phase::GameOver => return actions,
        Phase::TurnSetup => {
            actions.push(Action::SetupTurn);
            return actions;
        }
        Phase::EventHandDiscard => {
            let p = state.active_player;
            let hand = state.hand_cards(p);
            for card_idx in hand {
                actions.push(Action::DiscardEventCard { card_idx });
            }
            return actions;
        }
        Phase::Scoring => {
            actions.push(Action::ResolveScoring);
            return actions;
        }
        Phase::WarResolution => {
            if let Some(awr) = &state.active_war_resolution {
                match awr.phase_step {
                    WarResolutionStep::SelectingWarTileCasualty => {
                        if let Some(cas) = awr.pending_casualties.first() {
                            let targets = eligible_war_tile_casualty_targets(
                                state,
                                cas.affected_faction,
                                awr.war_code,
                                cas.theater_idx,
                                data,
                            );
                            for (space_idx, _) in targets {
                                actions.push(Action::SelectWarTileCasualty { space_idx });
                            }
                        }
                        if actions.is_empty() {
                            actions.push(Action::AdvanceWarTheater);
                        }
                    }
                    WarResolutionStep::SelectingAwiSpecialReward => {
                        if let Some(ref awi) = awr.pending_awi_reward {
                            for &space_idx in &awi.remaining_usa_territories {
                                actions.push(Action::ApplyAwiUsaFlag { space_idx });
                            }
                            for &space_idx in &awi.remaining_nc_forts {
                                actions.push(Action::RemoveAwiFortFlag { space_idx });
                            }
                        }
                        actions.push(Action::FinishAwiSpecialReward);
                    }
                    WarResolutionStep::SpendingConquestPoints => {
                        if let Some(winner) = awr.conquest_winner {
                            let targets = eligible_conquest_targets(
                                state,
                                winner,
                                awr.conquest_cp_remaining,
                                &awr.conquest_theater_tag,
                                data,
                            );
                            for (space_idx, _cost) in targets {
                                actions.push(Action::SpendWarConquestPoint { space_idx });
                            }
                        }
                        actions.push(Action::FinishWarConquest);
                    }
                    WarResolutionStep::RespondingToConquestRefusal => {
                        if awr.pending_conquest_refusal.is_some() {
                            actions.push(Action::RespondToConquestRefusal { refuse: false });
                            actions.push(Action::RespondToConquestRefusal { refuse: true });
                        } else {
                            actions.push(Action::AdvanceWarTheater);
                        }
                    }
                    WarResolutionStep::ShowingTheaterResult | WarResolutionStep::WarSummary => {
                        actions.push(Action::AdvanceWarTheater);
                    }
                }
            } else {
                actions.push(Action::ResolveNextWarTheater);
            }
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
                if actions.is_empty() {
                    actions.push(Action::FinishMinistryPhase);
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
            if actions.is_empty() {
                actions.push(Action::ResolveScoring);
            }
            return actions;
        }
        Phase::ActionRoundPlayEvent => {
            if state.event_window_closed || state.event_played_this_ar {
                actions.push(Action::SkipEvent);
                return actions;
            }
            let p = state.active_player;
            let hand = state.hand_cards(p);
            let tp = state.tracks(p).treaty_points;
            let has_condorcet =
                !state.turn_m25_event_used && state.has_active_ministry(p, "M-25", data);
            let has_boe =
                !state.turn_m8_econ_event_used && state.has_active_ministry(p, "M-8", data);

            for card_idx in hand {
                let cdef = &data.event_cards[card_idx];
                let icon_matches_major = match (cdef.tile_match_icon, state.active_major_action) {
                    (None, _) => true,
                    (Some(req), Some(maj)) => req == maj,
                    _ => false,
                };
                let boe_override = state.can_play_event
                    && has_boe
                    && cdef.tile_match_icon == Some(ApType::Economic);
                let free_play = ((state.can_play_event || has_condorcet) && icon_matches_major)
                    || boe_override;

                if free_play {
                    actions.push(Action::PlayEventCard {
                        card_idx,
                        pay_tp: false,
                        target_space_idx: None,
                    });
                } else if state.can_play_event && tp >= 1 {
                    // Spend 1 TP to play an Event Card whose icon doesn't match the tile's Major Action
                    actions.push(Action::PlayEventCard {
                        card_idx,
                        pay_tp: true,
                        target_space_idx: None,
                    });
                }
            }
            actions.push(Action::SkipEvent);
            return actions;
        }
        Phase::ActionRoundSpendAp => {
            let p = state.active_player;
            let own_align = Alignment::from_faction(p);
            let friendly_naval_sources: Vec<usize> = data
                .map_space_indices
                .iter()
                .copied()
                .filter(|&i| {
                    data.spaces[i].category == SpaceCategory::Naval
                        && state.spaces[i].squadron == Some(p)
                })
                .collect();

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
                        if sstate.alignment != own_align
                            && has_valid_market_connection(state, p, s_idx, data)
                        {
                            let cost = shift_space_cost(state, p, s_idx, data);
                            if state.econ_ap >= cost {
                                actions.push(Action::ShiftSpace {
                                    space_idx: s_idx,
                                    ap_type: ApType::Economic,
                                });
                            }
                        }
                    }
                    SpaceCategory::Territory => {
                        // Territories cannot be built or flagged with Peace Turn AP;
                        // they are conquered via War Conquest Points (CP) or specific Events.
                    }
                    SpaceCategory::Fort => {
                        if sdef.sub_category == SpaceSubCategory::Fort {
                            // Fort hex: build (if neutral), repair (if friendly & damaged),
                            // or seize (if opponent's damaged Fort with Start-of-AR Naval/Market anchor)
                            if let Some(cost) = fort_action_cost(state, p, s_idx, data) {
                                if state.mil_ap >= cost {
                                    actions.push(Action::BuildOrRepairFort { space_idx: s_idx });
                                }
                            }
                        }
                        // Territories are conquered via Conquest Points during War Turns (or Events), not Peace AP.
                    }
                    SpaceCategory::Naval => {
                        if sstate.squadron != Some(p) {
                            // Section 5.6.6: Deploy from Navy Box (1 MP empty / 3 MP displace enemy + Rule 5.3.4)
                            if state.tracks(p).navy_box_squadrons > 0 {
                                let box_cost =
                                    deploy_squadron_total_cost(state, p, s_idx, None, data);
                                if state.mil_ap >= box_cost {
                                    actions.push(Action::DeploySquadron {
                                        space_idx: s_idx,
                                        from_space_idx: None,
                                    });
                                }
                            }
                            // Section 5.6.6: Relocate on-map friendly Squadron (1 MP empty / 2 MP displace enemy + Rule 5.3.4)
                            for &src_idx in &friendly_naval_sources {
                                if src_idx == s_idx {
                                    continue;
                                }
                                let move_cost = deploy_squadron_total_cost(
                                    state,
                                    p,
                                    s_idx,
                                    Some(src_idx),
                                    data,
                                );
                                if state.mil_ap >= move_cost {
                                    actions.push(Action::DeploySquadron {
                                        space_idx: s_idx,
                                        from_space_idx: Some(src_idx),
                                    });
                                }
                            }
                        }
                    }
                    SpaceCategory::Track => {}
                }

                // Rule 5.6.2: Remove Conflict marker using Military AP
                // Standard (Markers_Conflict.png): 2 MP (1 MP if protected); +1 markup (Markers_Conflictb.png / Advantage): 3 MP (2 MP if protected)
                if sstate.conflict_markers > 0 {
                    let req_mp = remove_conflict_cost(state, p, s_idx, data);
                    if state.mil_ap >= req_mp {
                        actions.push(Action::RemoveConflict {
                            space_idx: s_idx,
                            ap_type: Some(ApType::Military),
                        });
                    }
                }
            }

            // 2. Construct new Squadron
            let sq_cost = squadron_construct_cost(state, p, data);
            if state.tracks(p).unbuilt_squadrons > 0 && state.mil_ap >= sq_cost {
                actions.push(Action::ConstructSquadron);
            }

            // 3. Buy Bonus War Tile (Rule 5.6.1: 2 Military AP, or free with Military Upgrade icon; max 2 Bonus tiles per active theater)
            if state.can_assign_bonus_war_tile_checked(p, data) && (state.mil_ap >= 2 || state.can_mil_upgrade) {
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

            // 5. Rule 6.1: Take Debt for +1 AP into any eligible AP type
            //    (drafted Investment Tile's Major AP, Minor AP, or any AP granted by an Event this AR),
            //    up to Debt Limit, max 2 per Action Round (M-17 Merchant Banks allows first 2 Econ Debt even at limit).
            if state.debt_taken_this_ar < 2 {
                let under_limit = state.tracks(p).debt < state.tracks(p).debt_limit;
                let has_m17_free_econ = p == Faction::Britain
                    && state.turn_m17_ignored_debt < 2
                    && state.has_active_ministry(Faction::Britain, "M-17", data);
                for ap_type in eligible_debt_ap_types(state, data) {
                    if under_limit || (has_m17_free_econ && ap_type == ApType::Economic) {
                        actions.push(Action::TakeDebtForAp { ap_type });
                    }
                }
            }

            // 5b. Rule 9.1: Spend 1 Treaty Point (TP) for +1 wild-card AP matching the drafted tile's Major or Minor AP type
            if state.tracks(p).treaty_points >= 1 {
                for ap_type in eligible_tp_ap_types(state, data) {
                    actions.push(Action::SpendTreatyPointForAp { ap_type });
                }
            }

            // 6. Activate an owned ready (not newly acquired and not exhausted) Advantage tile (once per AR)
            if !state.advantage_used_this_ar {
                for adv in &data.advantages {
                    if can_activate_advantage(state, p, adv.idx, data) {
                        actions.push(Action::ActivateAdvantage {
                            advantage_idx: adv.idx,
                        });
                    }
                }
            }

            // 6b. Activate an active once-per-turn Ministry card ability (M-1, M-4, M-5, M-8, M-9, M-10, M-11, M-15, M-16, M-20, M-21, M-22)
            for slot_idx in 0..2 {
                if can_activate_ministry_slot(state, p, slot_idx, data) {
                    actions.push(Action::ActivateMinistry { slot_idx });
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
    state.last_discarded_minor_ap = 0;
    state.last_discarded_minor_ap_type = None;
    state.last_debt_notes.clear();
    if state.phase == Phase::GameOver {
        return Err("Cannot apply action: game is already over.".into());
    }
    if let Some(ref pending) = state.pending_bonus_war_tile {
        if !pending.is_picked && !matches!(action, Action::PickBonusWarTile { .. }) {
            return Err("Must pick a face-down Bonus War Tile before taking other actions.".into());
        }
        if pending.is_picked && !matches!(action, Action::PlaceBonusWarTile { .. }) {
            return Err("Must place pending Bonus War Tile before taking other actions.".into());
        }
    }
    if state.pending_opponent_war_tile_removal.is_some()
        && !matches!(action, Action::SelectOpponentBonusWarTileToRemove { .. })
    {
        return Err("Must select an opponent Bonus War Tile to remove before taking other actions.".into());
    }
    if state.phase != Phase::TurnSetup
        && state.pending_basic_war_setup.is_some()
        && !matches!(
            action,
            Action::PickBasicWarTile { .. } | Action::ConfirmBasicWarSetup
        )
    {
        return Err("Must complete Basic War Tile setup before taking other actions.".into());
    }

    match action {
        Action::SetupTurn => {
            if state.phase != Phase::TurnSetup {
                return Err("SetupTurn is only valid during TurnSetup phase.".into());
            }
            apply_turn_setup(state, data);
        }
        Action::DiscardEventCard { card_idx } => {
            if state.phase != Phase::EventHandDiscard {
                return Err("DiscardEventCard is only valid during EventHandDiscard phase.".into());
            }
            let p = state.active_player;
            let hand_zone = match p {
                Faction::Britain => CardZone::InBritainHand,
                Faction::France => CardZone::InFranceHand,
            };
            if *card_idx >= state.card_zones.len() || state.card_zones[*card_idx] != hand_zone {
                return Err("Selected Event card is not in active player's hand.".into());
            }
            state.card_zones[*card_idx] = CardZone::InDiscardPile;
            advance_after_event_discard(state);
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

            // Immediate M-20 Papacy-Hanover Negotiations trigger: Jacobite Defeat —
            // permanently remove M-4 Jacobite Uprisings (including from FR's active slots) & reveal M-20
            if mdef.id == "M-20" {
                apply_jacobite_defeat(state, data);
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
                apply_jacobite_defeat(state, data);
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
            let has_empty = state.tracks(p).active_ministries[0].is_none()
                || state.tracks(p).active_ministries[1].is_none();
            if has_empty {
                let chosen = state.tracks(p).active_ministries;
                let any_selectable = data.ministry_cards.iter().any(|m| {
                    m.faction == p
                        && !state.removed_ministries[m.idx]
                        && m.available_eras.contains(&state.era)
                        && !chosen.iter().flatten().any(|slot| slot.ministry_idx == m.idx)
                });
                if any_selectable {
                    return Err("Must select 2 Ministry cards before finishing Ministry phase.".into());
                }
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
            state.clear_ap_pools();
            state.major_ap_type = Some(tdef.major_action);
            state.major_ap_remaining = tdef.ap_for(tdef.major_action);
            state.minor_ap_type = Some(tdef.minor_action);
            state.minor_ap_remaining = if tdef.minor_action == tdef.major_action {
                0
            } else {
                tdef.ap_for(tdef.minor_action)
            };
            state.minor_ap_used = state.minor_ap_remaining == 0;
            state.sync_ap_totals();
            state.can_play_event = tdef.major_event;
            state.can_mil_upgrade = tdef.allows_military_upgrade;
            state.event_played_this_ar = false;
            state.event_window_closed = false;
            state.advantage_used_this_ar = false;
            state.debt_taken_this_ar = 0;
            state.ar_event_ap_types.clear();
            state.ar_visited_regions_by_ap = [0; 3];
            state.ar_squadron_cost_discount = 0;
            state.ar_spain_austria_unflag_discount = false;
            state.ar_india_unflag_discount = 0;
            state.ar_india_unflag_source = None;
            state.ar_caribbean_unflag_discount = 0;
            state.ar_caribbean_unflag_source = None;
            state.ar_na_unflag_discount = 0;
            state.ar_na_unflag_source = None;
            state.ar_ch_williams_discount = false;

            // Snapshot Start-of-AR alignments, squadrons, and Market Isolation BFS
            capture_ar_start_snapshot(state, data);

            // Ministry start-of-AR passive AP bonuses
            if p == Faction::France && state.has_active_ministry(Faction::France, "M-24", data) {
                let (br_fur, fr_fur) = count_commodity_markets(state, Commodity::Furs, data);
                let (br_fish, fr_fish) = count_commodity_markets(state, Commodity::Fish, data);
                if (fr_fur + fr_fish) > (br_fur + br_fish) && state.econ_ap > 0 {
                    state.add_ap_to_pool(ApType::Economic, 1);
                    state.reveal_ministry(Faction::France, "M-24", data);
                }
            }

            // Only enter ActionRoundPlayEvent if the active player actually has a legally playable
            // Event Card this Action Round (non-Event tiles like 4 EP / 2 DP proceed directly to Spend AP).
            if has_playable_event_card(state, data) {
                state.phase = Phase::ActionRoundPlayEvent;
            } else {
                state.event_window_closed = true;
                state.phase = Phase::ActionRoundSpendAp;
            }
        }
        Action::PlayEventCard {
            card_idx,
            pay_tp,
            target_space_idx,
        } => {
            if state.event_window_closed || state.event_played_this_ar || state.phase != Phase::ActionRoundPlayEvent {
                return Err("Rule 5.2: Event Cards may only be played at the very start of the Action Round before taking any other actions.".into());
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
            // Reveal M-25 (Condorcet) or M-8 (Bank of England) if their once-per-turn passive enabled this Event play
            if !state.can_play_event
                && !state.turn_m25_event_used
                && state.has_active_ministry(p, "M-25", data)
            {
                state.turn_m25_event_used = true;
                state.reveal_ministry(p, "M-25", data);
            }
            let icon_matches_major = match (cdef.tile_match_icon, state.active_major_action) {
                (None, _) => true,
                (Some(req), Some(maj)) => req == maj,
                _ => false,
            };
            if !*pay_tp
                && state.can_play_event
                && !icon_matches_major
                && cdef.tile_match_icon == Some(ApType::Economic)
                && !state.turn_m8_econ_event_used
                && state.has_active_ministry(p, "M-8", data)
            {
                state.turn_m8_econ_event_used = true;
                state.reveal_ministry(p, "M-8", data);
            }

            state.card_zones[*card_idx] = if cdef.remove_after_play {
                CardZone::RemovedFromGame
            } else {
                CardZone::InDiscardPile
            };
            state.event_played_this_ar = true;
            state.event_window_closed = true;

            let (pre_dip, pre_mil, pre_econ) = (state.dip_ap, state.mil_ap, state.econ_ap);
            let eff = event_card_effect(cdef.number);
            let bonus_hit = execute_card_effect_with_target(state, p, &eff, *target_space_idx, data);
            if let Some(ref mut rem) = state.pending_opponent_war_tile_removal {
                rem.source_name = format!("{} — {}", cdef.id, cdef.title);
            }
            if state.dip_ap > pre_dip && !state.ar_event_ap_types.contains(&ApType::Diplomacy) {
                state.ar_event_ap_types.push(ApType::Diplomacy);
            }
            if state.mil_ap > pre_mil && !state.ar_event_ap_types.contains(&ApType::Military) {
                state.ar_event_ap_types.push(ApType::Military);
            }
            if state.econ_ap > pre_econ && !state.ar_event_ap_types.contains(&ApType::Economic) {
                state.ar_event_ap_types.push(ApType::Economic);
            }

            // M-26 Lavoisier: +1 AP to Major/Minor action when Event bonus triggers
            if bonus_hit && state.has_active_ministry(p, "M-26", data) {
                if let Some(maj) = state.major_ap_type.or(state.active_major_action) {
                    state.add_ap_to_pool(maj, 1);
                    if let Some(min) = state.minor_ap_type {
                        if min != maj && !state.minor_ap_used {
                            state.minor_ap_remaining = state.minor_ap_remaining.saturating_add(1);
                            state.sync_ap_totals();
                        }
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
            state.event_window_closed = true;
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
            let sdef = &data.spaces[*space_idx];
            match sdef.category {
                SpaceCategory::Political => {
                    if *ap_type != ApType::Diplomacy {
                        return Err("Political spaces require Diplomacy AP.".into());
                    }
                }
                SpaceCategory::Market => {
                    if *ap_type != ApType::Economic {
                        return Err("Market spaces require Economic AP.".into());
                    }
                    if !has_valid_market_connection(state, p, *space_idx, data) {
                        return Err(
                            "Market requires an adjacent un-conflicted Territory, undamaged Fort, Squadron, or Start-of-AR Market."
                                .into(),
                        );
                    }
                }
                SpaceCategory::Territory => {
                    return Err(
                        "Territory spaces cannot be built or flagged with Peace Turn AP (conquer via War Conquest Points or specific Events)."
                            .into(),
                    );
                }
                SpaceCategory::Fort => {
                    return Err(
                        "Fort spaces cannot be shifted via ShiftSpace (use BuildOrRepairFort with Military AP)."
                            .into(),
                    );
                }
                SpaceCategory::Naval | SpaceCategory::Track => {
                    return Err("Naval and Track spaces cannot be shifted via ShiftSpace.".into());
                }
            }
            let cost = shift_space_cost(state, p, *space_idx, data);
            spend_ap(state, *ap_type, cost)?;
            state.record_ap_region_visit(*ap_type, data.spaces[*space_idx].region);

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
            if sstate.alignment == Alignment::Neutral {
                sstate.alignment = own_align;
                sstate.fort_damaged = false;
                // Rule 3.8.2: Any change in control status removes the Conflict marker
                sstate.conflict_markers = 0;
                sstate.conflict_source = None;
            } else if sstate.alignment != own_align {
                // Unflag any non-friendly flag (opponent Britain/France, Spain, or USA -> Neutral;
                // removes Huguenot & Conflict markers per Rule 3.8.2 and Rule 12.1 Spanish flags)
                sstate.alignment = Alignment::Neutral;
                sstate.huguenot_marker = false;
                sstate.conflict_markers = 0;
                sstate.conflict_source = None;
            }
            state.recompute_advantage_owners(data);
        }
        Action::BuildOrRepairFort { space_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("BuildOrRepairFort only valid in ActionRoundSpendAp.".into());
            }
            if *space_idx >= state.spaces.len() || !is_space_unlocked(state, *space_idx, data) {
                return Err("Fort space is invalid or locked in current Era.".into());
            }
            let p = state.active_player;
            let own_align = Alignment::from_faction(p);
            let cost = fort_action_cost(state, p, *space_idx, data).ok_or_else(|| {
                let sstate = &state.spaces[*space_idx];
                if sstate.alignment == Alignment::Neutral {
                    "Requires connected Market, Naval space, or Territory controlled at start of Action Round (Rule 5.6.3)."
                        .to_string()
                } else if sstate.alignment == Alignment::from_faction(p.opponent()) && !sstate.fort_damaged {
                    "An undamaged opposing Fort cannot be taken during a Peace Turn (Rule 5.6.3)."
                        .to_string()
                } else if sstate.alignment == Alignment::from_faction(p.opponent()) && sstate.fort_damaged {
                    "Capturing & repairing an opposing damaged Fort requires a connected un-conflicted Squadron or Market (Rule 5.6.4)."
                        .to_string()
                } else {
                    "Fort cannot be built or repaired here."
                        .to_string()
                }
            })?;
            spend_ap(state, ApType::Military, cost)?;
            state.record_ap_region_visit(ApType::Military, data.spaces[*space_idx].region);
            state.spaces[*space_idx].alignment = own_align;
            state.spaces[*space_idx].fort_damaged = false;
            state.recompute_advantage_owners(data);
        }
        Action::DeploySquadron {
            space_idx,
            from_space_idx,
        } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("DeploySquadron only valid in ActionRoundSpendAp.".into());
            }
            if *space_idx >= state.spaces.len()
                || data.spaces[*space_idx].category != SpaceCategory::Naval
            {
                return Err("DeploySquadron target must be a Naval space.".into());
            }
            let p = state.active_player;
            if state.spaces[*space_idx].squadron == Some(p) {
                return Err("Naval space already holds a friendly Squadron.".into());
            }
            match from_space_idx {
                None => {
                    if state.tracks(p).navy_box_squadrons == 0 {
                        return Err("No Squadrons available in Navy Box.".into());
                    }
                }
                Some(src) => {
                    if *src >= state.spaces.len()
                        || *src == *space_idx
                        || data.spaces[*src].category != SpaceCategory::Naval
                        || state.spaces[*src].squadron != Some(p)
                    {
                        return Err(
                            "Relocation source must be a different Naval space holding a friendly Squadron."
                                .into(),
                        );
                    }
                }
            }
            let cost = deploy_squadron_total_cost(state, p, *space_idx, *from_space_idx, data);
            spend_ap(state, ApType::Military, cost)?;
            if cost > 0 {
                state.record_ap_region_visit(ApType::Military, data.spaces[*space_idx].region);
            }
            match from_space_idx {
                None => {
                    if state.ar_squadron_cost_discount > 0 {
                        state.ar_squadron_cost_discount = 0;
                    }
                    state.tracks_mut(p).navy_box_squadrons -= 1;
                }
                Some(src) => {
                    state.spaces[*src].squadron = None;
                }
            }

            // If enemy Squadron was there, return it cleanly to enemy's Navy Box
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
            let base_cost = squadron_construct_base_cost(state, p, data);
            let cost = base_cost.saturating_sub(state.ar_squadron_cost_discount);
            if state.tracks(p).unbuilt_squadrons == 0 {
                return Err("No unbuilt Squadrons remaining.".into());
            }
            spend_ap(state, ApType::Military, cost)?;
            if state.ar_squadron_cost_discount > 0 {
                state.ar_squadron_cost_discount = 0;
            }
            if base_cost < 4 {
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
        Action::RemoveConflict { space_idx, ap_type } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("RemoveConflict only valid in ActionRoundSpendAp.".into());
            }
            if *space_idx >= state.spaces.len() || state.spaces[*space_idx].conflict_markers == 0 {
                return Err("No Conflict marker present on space.".into());
            }
            let spend_kind = ap_type.unwrap_or(ApType::Military);
            if spend_kind != ApType::Military {
                return Err("Rule 5.6.2: Removing a Conflict Marker requires Military AP (MP).".into());
            }
            let p = state.active_player;
            let req_mp = remove_conflict_cost(state, p, *space_idx, data);
            spend_ap(state, ApType::Military, req_mp)?;
            state.record_ap_region_visit(ApType::Military, data.spaces[*space_idx].region);
            state.spaces[*space_idx].conflict_markers = 0;
            state.spaces[*space_idx].conflict_source = None;
            state.recompute_advantage_owners(data);
        }
        Action::PickBasicWarTile { pool_slot_idx } => {
            let pb = state
                .pending_basic_war_setup
                .as_mut()
                .ok_or("No Basic War Tile setup is currently active.")?;
            if (pb.placed_tiles.len() as u8) >= pb.required_count {
                return Err("All Basic War Tiles for this War have already been placed.".into());
            }
            if *pool_slot_idx >= pb.face_down_pool.len() {
                return Err("Invalid Basic War Tile face-down slot index.".into());
            }
            let tile_idx = pb.face_down_pool.remove(*pool_slot_idx);
            let theater_idx = pb.placed_tiles.len();
            let faction = pb.faction;
            pb.placed_tiles.push(tile_idx);
            if let Some(uw) = &mut state.upcoming_war {
                if theater_idx < 4 && uw.theaters[theater_idx].is_used {
                    match faction {
                        Faction::Britain => {
                            uw.theaters[theater_idx].britain_tiles.insert(0, tile_idx);
                            uw.theaters[theater_idx].britain_tile_count =
                                uw.theaters[theater_idx].britain_tiles.len() as u8;
                        }
                        Faction::France => {
                            uw.theaters[theater_idx].france_tiles.insert(0, tile_idx);
                            uw.theaters[theater_idx].france_tile_count =
                                uw.theaters[theater_idx].france_tiles.len() as u8;
                        }
                    }
                }
            }
        }
        Action::ConfirmBasicWarSetup => {
            let pb = state
                .pending_basic_war_setup
                .take()
                .ok_or("No Basic War Tile setup is currently active.")?;
            if (pb.placed_tiles.len() as u8) < pb.required_count && !pb.face_down_pool.is_empty() {
                state.pending_basic_war_setup = Some(pb);
                return Err("Must place all Basic War Tiles before confirming setup.".into());
            }
            if let Some(uw) = &mut state.upcoming_war {
                uw.remaining_basic_pool[pb.faction.idx()] = pb.face_down_pool;
            }
        }
        Action::BuyBonusWarTile => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("BuyBonusWarTile only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if !state.can_assign_bonus_war_tile_checked(p, data) {
                return Err("No eligible War Theater slot (< 2 Bonus tiles) or Bonus War Tiles remaining.".into());
            }
            if state.can_mil_upgrade {
                state.can_mil_upgrade = false;
            } else {
                spend_ap(state, ApType::Military, 2)?;
            }
            if !state.draw_pending_bonus_war_tile(p, None, 0, Phase::ActionRoundSpendAp, data) {
                return Err("Failed to draw Bonus War Tile from pool.".into());
            }
        }
        Action::PickBonusWarTile { pool_slot_idx } => {
            let mut pending = state
                .pending_bonus_war_tile
                .take()
                .ok_or("No pending Bonus War Tile draw awaiting selection.")?;
            if pending.is_picked {
                state.pending_bonus_war_tile = Some(pending);
                return Err("Bonus War Tile has already been picked and cannot be put back.".into());
            }
            if pending.face_down_pool.is_empty() {
                if state.phase != Phase::GameOver {
                    state.phase = pending.return_phase;
                }
                return Ok(());
            }
            if *pool_slot_idx >= pending.face_down_pool.len() {
                state.pending_bonus_war_tile = Some(pending);
                return Err("Invalid Bonus War Tile face-down slot index.".into());
            }
            let chosen_tid = pending.face_down_pool.remove(*pool_slot_idx);
            let remaining = std::mem::take(&mut pending.face_down_pool);
            if let Some(uw) = &mut state.upcoming_war {
                uw.remaining_bonus_pool[pending.faction.idx()] = remaining;
            }
            pending.is_picked = true;
            pending.tile_idx = chosen_tid;
            state.pending_bonus_war_tile = Some(pending);
        }
        Action::PlaceBonusWarTile {
            theater_idx,
            bump_tile_idx,
            relocate_theater_idx,
        } => {
            let pending = state
                .pending_bonus_war_tile
                .clone()
                .ok_or("No pending Bonus War Tile awaiting placement.")?;
            if !pending.is_picked {
                return Err("Must pick a face-down Bonus War Tile before placing it.".into());
            }
            let p = pending.faction;

            // Defensive release if no upcoming War exists or every active theater is already at 2/2 Bonus tiles
            let has_open_slot = state.upcoming_war.as_ref().map_or(false, |uw| {
                (0..4).any(|i| uw.theaters[i].is_used && state.theater_bonus_tile_count(p, i, data) < 2)
            });
            if !has_open_slot {
                if let Some(uw) = &mut state.upcoming_war {
                    uw.remaining_bonus_pool[p.idx()].push(pending.tile_idx);
                }
                state.pending_bonus_war_tile = None;
                if state.phase != Phase::GameOver {
                    state.phase = pending.return_phase;
                }
                return Ok(());
            }

            if *theater_idx >= 4 {
                return Err("Invalid War Theater index.".into());
            }
            {
                let uw = state
                    .upcoming_war
                    .as_ref()
                    .ok_or("No upcoming War active for Bonus War Tile placement.")?;
                if !uw.theaters[*theater_idx].is_used {
                    return Err("Selected War Theater is not used in this War.".into());
                }
            }

            let incumbent_bonus = state.theater_bonus_tiles(p, *theater_idx, data);
            if incumbent_bonus.len() < 2 {
                if bump_tile_idx.is_some() || relocate_theater_idx.is_some() {
                    return Err(
                        "Target theater has fewer than 2 Bonus War Tiles; bump/relocate is not needed."
                            .into(),
                    );
                }
                let uw = state
                    .upcoming_war
                    .as_mut()
                    .ok_or("No upcoming War active for Bonus War Tile placement.")?;
                match p {
                    Faction::Britain => {
                        uw.theaters[*theater_idx].britain_tiles.push(pending.tile_idx);
                        uw.theaters[*theater_idx].britain_tile_count =
                            uw.theaters[*theater_idx].britain_tiles.len() as u8;
                    }
                    Faction::France => {
                        uw.theaters[*theater_idx].france_tiles.push(pending.tile_idx);
                        uw.theaters[*theater_idx].france_tile_count =
                            uw.theaters[*theater_idx].france_tiles.len() as u8;
                    }
                }
            } else {
                // Rule 5.6.1: Theater already at 2/2 Bonus War Tiles -> must bump 1 incumbent Bonus tile into an open (< 2) theater
                let inc_tid = bump_tile_idx.ok_or(
                    "Target theater already has 2 Bonus War Tiles; must specify bump_tile_idx.",
                )?;
                let dest_idx = relocate_theater_idx.ok_or(
                    "Target theater already has 2 Bonus War Tiles; must specify relocate_theater_idx.",
                )?;
                if !incumbent_bonus.contains(&inc_tid) {
                    return Err("bump_tile_idx is not an incumbent Bonus War Tile in the chosen theater.".into());
                }
                if dest_idx >= 4 || dest_idx == *theater_idx {
                    return Err("relocate_theater_idx must be a different active War Theater.".into());
                }
                {
                    let uw = state
                        .upcoming_war
                        .as_ref()
                        .ok_or("No upcoming War active for Bonus War Tile placement.")?;
                    if !uw.theaters[dest_idx].is_used {
                        return Err("Destination relocation theater is not used in this War.".into());
                    }
                }
                if state.theater_bonus_tile_count(p, dest_idx, data) >= 2 {
                    return Err("Destination relocation theater already has 2 Bonus War Tiles.".into());
                }

                let uw = state
                    .upcoming_war
                    .as_mut()
                    .ok_or("No upcoming War active for Bonus War Tile placement.")?;
                match p {
                    Faction::Britain => {
                        let src = &mut uw.theaters[*theater_idx].britain_tiles;
                        if let Some(pos) = src.iter().position(|&t| t == inc_tid) {
                            src.remove(pos);
                        }
                        src.push(pending.tile_idx);
                        uw.theaters[*theater_idx].britain_tile_count =
                            uw.theaters[*theater_idx].britain_tiles.len() as u8;

                        uw.theaters[dest_idx].britain_tiles.push(inc_tid);
                        uw.theaters[dest_idx].britain_tile_count =
                            uw.theaters[dest_idx].britain_tiles.len() as u8;
                    }
                    Faction::France => {
                        let src = &mut uw.theaters[*theater_idx].france_tiles;
                        if let Some(pos) = src.iter().position(|&t| t == inc_tid) {
                            src.remove(pos);
                        }
                        src.push(pending.tile_idx);
                        uw.theaters[*theater_idx].france_tile_count =
                            uw.theaters[*theater_idx].france_tiles.len() as u8;

                        uw.theaters[dest_idx].france_tiles.push(inc_tid);
                        uw.theaters[dest_idx].france_tile_count =
                            uw.theaters[dest_idx].france_tiles.len() as u8;
                    }
                }
            }

            state.tracks_mut(p).bonus_war_tiles_assigned =
                state.tracks(p).bonus_war_tiles_assigned.saturating_add(1);
            state.pending_bonus_war_tile = None;

            if pending.remaining_draws_after > 0 && state.can_assign_bonus_war_tile_checked(p, data) {
                state.draw_pending_bonus_war_tile(
                    p,
                    pending.forced_theater_idx,
                    pending.remaining_draws_after - 1,
                    pending.return_phase,
                    data,
                );
            } else if state.phase != Phase::GameOver {
                state.phase = pending.return_phase;
            }
        }
        Action::SelectOpponentBonusWarTileToRemove {
            theater_idx,
            tile_slot_idx,
        } => {
            let Some(mut rem) = state.pending_opponent_war_tile_removal.take() else {
                return Err("No pending opponent Bonus War Tile removal.".into());
            };
            let candidates = state.list_placed_bonus_war_tiles(rem.opponent_faction, data);
            if candidates.is_empty() {
                if state.phase != Phase::GameOver {
                    state.phase = rem.return_phase;
                }
            } else {
                if let Err(e) = state.remove_placed_bonus_war_tile(
                    rem.opponent_faction,
                    *theater_idx,
                    *tile_slot_idx,
                    data,
                ) {
                    state.pending_opponent_war_tile_removal = Some(rem);
                    return Err(e);
                }
                rem.remaining_removals = rem.remaining_removals.saturating_sub(1);
                let more_exist = !state
                    .list_placed_bonus_war_tiles(rem.opponent_faction, data)
                    .is_empty();
                if rem.remaining_removals > 0 && more_exist {
                    state.pending_opponent_war_tile_removal = Some(rem);
                } else if state.phase != Phase::GameOver {
                    state.phase = rem.return_phase;
                }
            }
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
            let m17_ignores = p == Faction::Britain
                && *ap_type == ApType::Economic
                && state.turn_m17_ignored_debt < 2
                && state.has_active_ministry(Faction::Britain, "M-17", data);
            if state.debt_taken_this_ar >= 2
                || (!m17_ignores && state.tracks(p).debt >= state.tracks(p).debt_limit)
            {
                return Err("Cannot take more Debt this Action Round.".into());
            }
            if !eligible_debt_ap_types(state, data).contains(ap_type) {
                return Err(format!(
                    "Rule 6.1: {:?} AP is not eligible for Taking Debt this Action Round.",
                    ap_type
                ));
            }
            state.debt_taken_this_ar += 1;
            if m17_ignores {
                state.turn_m17_ignored_debt = state.turn_m17_ignored_debt.saturating_add(1);
                state.reveal_ministry(Faction::Britain, "M-17", data);
            } else {
                let _ = state.add_debt(p, 1, data);
            }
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
            state.add_ap_to_pool(*ap_type, extra);
        }
        Action::SpendTreatyPointForAp { ap_type } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("SpendTreatyPointForAp only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.tracks(p).treaty_points < 1 {
                return Err("Insufficient Treaty Points to convert into AP.".into());
            }
            if !eligible_tp_ap_types(state, data).contains(ap_type) {
                return Err(format!(
                    "Rule 9.1: {:?} AP is not printed as an active Major or Minor action on the drafted Investment Tile.",
                    ap_type
                ));
            }
            state.tracks_mut(p).treaty_points -= 1;
            state.add_ap_to_pool(*ap_type, 1);
        }
        Action::ActivateAdvantage { advantage_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("ActivateAdvantage only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if state.advantage_used_this_ar {
                return Err("Already activated an Advantage this Action Round.".into());
            }
            if *advantage_idx >= state.advantages.len() {
                return Err("Invalid advantage_idx".into());
            }
            if !can_activate_advantage(state, p, *advantage_idx, data) {
                return Err(
                    "Advantage cannot be activated (not owned, acquired this AR per Rule 8.2, exhausted, or missing required AP/target)."
                        .into(),
                );
            }
            state.advantages[*advantage_idx].is_exhausted = true;
            state.advantage_used_this_ar = true;
            execute_advantage_effect_inner(state, p, *advantage_idx, false, data);
        }
        Action::ActivateMinistry { slot_idx } => {
            if state.phase != Phase::ActionRoundSpendAp {
                return Err("ActivateMinistry only valid in ActionRoundSpendAp.".into());
            }
            let p = state.active_player;
            if !can_activate_ministry_slot(state, p, *slot_idx, data) {
                return Err(
                    "Ministry ability cannot be activated (already used this turn, passive-only, or condition not met)."
                        .into(),
                );
            }
            let m_idx = state.tracks(p).active_ministries[*slot_idx]
                .ok_or("Empty Ministry slot.")?
                .ministry_idx;
            let mid = data
                .ministry_cards
                .get(m_idx)
                .ok_or("Invalid ministry_idx.")?
                .id
                .clone();

            // Reveal the Ministry card (if still face-down) and mark its once-per-turn ability used
            if let Some(ref mut slot) = state.tracks_mut(p).active_ministries[*slot_idx] {
                slot.is_revealed = true;
            }
            state.tracks_mut(p).ministry_used_this_turn[*slot_idx] = true;

            match mid.as_str() {
                "M-1" => {
                    let bonus = count_m1_cardinal_ministers_bonus(state, data);
                    state.add_ap_to_pool(ApType::Diplomacy, bonus);
                }
                "M-4" => {
                    spend_ap(state, ApType::Military, 3)?;
                    let vp = count_m4_jacobite_vp(state, data) as i8;
                    if vp > 0 {
                        state.score_vp_for(Faction::France, vp);
                        check_vp_instant_victory(state);
                    }
                }
                "M-5" => {
                    let prev_len = state.hand_cards(p).len();
                    draw_event_cards(state, p, 1);
                    trim_hand_to_limit(state, p, prev_len, data);
                }
                "M-8" => {
                    let t = state.tracks_mut(p);
                    t.debt_limit = t.debt_limit.saturating_add(1).min(30);
                }
                "M-9" => {
                    let best_terr = data
                        .map_space_indices
                        .iter()
                        .copied()
                        .filter(|&idx| {
                            let sd = &data.spaces[idx];
                            sd.sub_category == SpaceSubCategory::Territory
                                && matches!(sd.region, Region::NorthAmerica | Region::Caribbean)
                                && state.spaces[idx].alignment == Alignment::France
                                && !state.spaces[idx].huguenot_marker
                        })
                        .max_by_key(|&idx| (data.spaces[idx].control_cost, usize::MAX - idx));
                    if let Some(t_idx) = best_terr {
                        state.spaces[t_idx].huguenot_marker = true;
                    }
                }
                "M-10" => {
                    let cur_len = state.hand_cards(p).len();
                    if cur_len > 0 {
                        trim_hand_to_limit(state, p, cur_len - 1, data);
                        state.tracks_mut(p).treaty_points =
                            state.tracks(p).treaty_points.saturating_add(1);
                    }
                }
                "M-11" => {
                    state.add_ap_to_pool(ApType::Military, 1);
                }
                "M-15" => {
                    state.add_ap_to_pool(ApType::Diplomacy, 1);
                }
                "M-16" => {
                    state.ar_ch_williams_discount = true;
                }
                "M-20" => {
                    state.add_ap_to_pool(ApType::Diplomacy, 2);
                }
                "M-21" => {
                    // Pick the Global Demand commodity with the most opponent-controlled Markets
                    let best_comm = state
                        .global_demand
                        .iter()
                        .copied()
                        .max_by_key(|&c| count_commodity_markets(state, c, data).1);
                    state.turn_townshend_commodity = best_comm;
                }
                "M-22" => {
                    let ire = crate::effects::count_country_flags(state, "Ireland", Faction::Britain, data)
                        .min(2) as u8;
                    state.add_ap_to_pool(ApType::Diplomacy, ire);
                }
                _ => {}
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
            state.clear_ap_pools();
            state.can_play_event = false;
            state.can_mil_upgrade = false;
            state.ar_event_ap_types.clear();
            state.ar_visited_regions_by_ap = [0; 3];
            state.ar_squadron_cost_discount = 0;
            state.ar_spain_austria_unflag_discount = false;
            state.ar_india_unflag_discount = 0;
            state.ar_india_unflag_source = None;
            state.ar_caribbean_unflag_discount = 0;
            state.ar_caribbean_unflag_source = None;
            state.ar_na_unflag_discount = 0;
            state.ar_na_unflag_source = None;
            state.ar_ch_williams_discount = false;
            state.ar_start_alignments = None;
            state.ar_start_squadrons = None;
            state.ar_start_isolated = None;

            // Rule 8.2: Advantage Tiles acquired during this Action Round become usable next Action Round
            for adv in &mut state.advantages {
                adv.acquired_this_turn = false;
            }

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
            if state.phase != Phase::Scoring
                && !(state.phase == Phase::ActionRoundSelectTile && state.available_tiles.is_empty())
            {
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
        Action::ResolveNextWarTheater => {
            if state.phase != Phase::WarResolution {
                return Err("ResolveNextWarTheater only valid in WarResolution phase.".into());
            }
            if state.active_war_resolution.is_some() {
                return Err("War Resolution already started; use AdvanceWarTheater.".into());
            }
            start_interactive_war_resolution(state, data);
        }
        Action::SpendWarConquestPoint { space_idx } => {
            if state.phase != Phase::WarResolution {
                return Err("SpendWarConquestPoint only valid in WarResolution phase.".into());
            }
            apply_interactive_conquest_point(state, *space_idx, data)?;
        }
        Action::RespondToConquestRefusal { refuse } => {
            if state.phase != Phase::WarResolution {
                return Err("RespondToConquestRefusal only valid in WarResolution phase.".into());
            }
            apply_interactive_conquest_refusal(state, *refuse, data)?;
        }
        Action::FinishWarConquest => {
            if state.phase != Phase::WarResolution {
                return Err("FinishWarConquest only valid in WarResolution phase.".into());
            }
            finish_interactive_conquest_step(state)?;
        }
        Action::SelectWarTileCasualty { space_idx } => {
            if state.phase != Phase::WarResolution {
                return Err("SelectWarTileCasualty only valid in WarResolution phase.".into());
            }
            apply_interactive_war_tile_casualty(state, *space_idx, data)?;
        }
        Action::ApplyAwiUsaFlag { space_idx } => {
            if state.phase != Phase::WarResolution {
                return Err("ApplyAwiUsaFlag only valid in WarResolution phase.".into());
            }
            apply_interactive_awi_usa_flag(state, *space_idx, data)?;
        }
        Action::RemoveAwiFortFlag { space_idx } => {
            if state.phase != Phase::WarResolution {
                return Err("RemoveAwiFortFlag only valid in WarResolution phase.".into());
            }
            apply_interactive_awi_fort_removal(state, *space_idx, data)?;
        }
        Action::FinishAwiSpecialReward => {
            if state.phase != Phase::WarResolution {
                return Err("FinishAwiSpecialReward only valid in WarResolution phase.".into());
            }
            finish_interactive_awi_reward(state, data)?;
        }
        Action::AdvanceWarTheater => {
            if state.phase != Phase::WarResolution {
                return Err("AdvanceWarTheater only valid in WarResolution phase.".into());
            }
            advance_interactive_war_theater(state, data)?;
        }
    }

    // Rule 5.2: Executing ANY Action Round action (spending/converting AP, shifting spaces, building/repairing
    // Forts, deploying/constructing Squadrons, removing Conflict, buying a War tile, reducing/taking Debt,
    // spending TP, or activating a Ministry/Advantage) permanently closes the Event Card window for this AR.
    if matches!(
        action,
        Action::PlayEventCard { .. }
            | Action::SkipEvent
            | Action::ShiftSpace { .. }
            | Action::BuildOrRepairFort { .. }
            | Action::DeploySquadron { .. }
            | Action::ConstructSquadron
            | Action::RemoveConflict { .. }
            | Action::BuyBonusWarTile
            | Action::ReduceDebt { .. }
            | Action::TakeDebtForAp { .. }
            | Action::SpendTreatyPointForAp { .. }
            | Action::ActivateAdvantage { .. }
            | Action::ActivateMinistry { .. }
            | Action::EndActionRound
    ) {
        state.event_window_closed = true;
    }

    Ok(())
}

fn spend_ap(state: &mut GameState, ap_type: ApType, cost: u8) -> Result<(), String> {
    if cost == 0 {
        return Ok(());
    }
    let maj = if state.major_ap_type == Some(ap_type) {
        state.major_ap_remaining
    } else {
        0
    };
    let min = if state.minor_ap_type == Some(ap_type) && !state.minor_ap_used {
        state.minor_ap_remaining
    } else {
        0
    };
    let bon = match ap_type {
        ApType::Diplomacy => state.bonus_diplomacy,
        ApType::Military => state.bonus_military,
        ApType::Economic => state.bonus_economic,
    };
    let pool_total = maj.saturating_add(min).saturating_add(bon);
    let raw_total = match ap_type {
        ApType::Diplomacy => state.dip_ap,
        ApType::Military => state.mil_ap,
        ApType::Economic => state.econ_ap,
    };

    // Backwards-compatible fallback for standalone unit tests that directly set `dip_ap`/`mil_ap`/`econ_ap`
    // without drafting an Investment Tile or populating separate Major/Minor/Bonus pools.
    if state.major_ap_type.is_none() && state.minor_ap_type.is_none() && pool_total != raw_total {
        let slot = match ap_type {
            ApType::Diplomacy => &mut state.dip_ap,
            ApType::Military => &mut state.mil_ap,
            ApType::Economic => &mut state.econ_ap,
        };
        if *slot < cost {
            return Err(format!("Insufficient {:?} AP: have {}, need {}", ap_type, *slot, cost));
        }
        *slot -= cost;
        return Ok(());
    }

    if pool_total < cost {
        return Err(format!(
            "Insufficient {:?} AP: have {} (Major {}, Minor {}, Bonus {}), need {}",
            ap_type, pool_total, maj, min, bon, cost
        ));
    }

    // Rule 5.3.2 Expenditure Logic:
    // 1. If splittable pools (Major + Bonus) can cover the entire cost, pay from Major first then Bonus,
    //    keeping any Minor pool intact for its own single expenditure.
    // 2. If the expenditure requires touching the Minor pool (either Minor-only or combining same-type
    //    Major + Minor for a single larger cost), drain Major + Bonus first, spend the rest from Minor,
    //    and IMMEDIATELY discard any unspent Minor remainder (`minor_ap_used = true`, `minor_ap_remaining = 0`).
    let splittable = maj.saturating_add(bon);
    if cost <= splittable {
        let from_maj = cost.min(maj);
        if from_maj > 0 {
            state.major_ap_remaining = state.major_ap_remaining.saturating_sub(from_maj);
        }
        let from_bon = cost - from_maj;
        if from_bon > 0 {
            match ap_type {
                ApType::Diplomacy => state.bonus_diplomacy = state.bonus_diplomacy.saturating_sub(from_bon),
                ApType::Military => state.bonus_military = state.bonus_military.saturating_sub(from_bon),
                ApType::Economic => state.bonus_economic = state.bonus_economic.saturating_sub(from_bon),
            }
        }
    } else {
        if maj > 0 {
            state.major_ap_remaining = 0;
        }
        if bon > 0 {
            match ap_type {
                ApType::Diplomacy => state.bonus_diplomacy = 0,
                ApType::Military => state.bonus_military = 0,
                ApType::Economic => state.bonus_economic = 0,
            }
        }
        let from_min = cost - splittable;
        let leftover_minor = state.minor_ap_remaining.saturating_sub(from_min);
        state.minor_ap_remaining = 0;
        state.minor_ap_used = true;
        if leftover_minor > 0 {
            state.last_discarded_minor_ap = leftover_minor;
            state.last_discarded_minor_ap_type = Some(ap_type);
        }
    }

    state.sync_ap_totals();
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

/// Executes the immediate effect of activating Advantage `advantage_idx` for `p`
/// (called free of AP cost by Event Cards EV_06 / EV_33; paid Advantages spend AP when triggered normally).
pub fn execute_advantage_effect(
    state: &mut GameState,
    p: Faction,
    advantage_idx: usize,
    data: &GameData,
) {
    execute_advantage_effect_inner(state, p, advantage_idx, true, data);
}

fn execute_advantage_effect_inner(
    state: &mut GameState,
    p: Faction,
    advantage_idx: usize,
    ignore_ap_cost: bool,
    data: &GameData,
) {
    let adv_def = &data.advantages[advantage_idx];
    let opp = p.opponent();
    let opp_align = Alignment::from_faction(opp);
    let is_unprotected_carib_market = |state: &GameState, idx: usize| -> bool {
        let sd = &data.spaces[idx];
        if sd.region != Region::Caribbean || sd.category != SpaceCategory::Market {
            return false;
        }
        !sd.adjacent.iter().any(|&nb| {
            let nb_def = &data.spaces[nb];
            let nb_st = &state.spaces[nb];
            (nb_def.sub_category == SpaceSubCategory::Fort
                && nb_st.alignment == opp_align
                && !nb_st.fort_damaged)
                || (nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(opp))
        })
    };

    match adv_def.name.as_str() {
        // --- 10 Conflict-Placing Advantages ---
        "Algonquin Raids" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::Algonquin,
                |_, sd| sd.category == SpaceCategory::Market && sd.commodity == Some(Commodity::Furs),
                data,
            );
        }
        "Iroquois Raids" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::Iroquois,
                |_, sd| sd.category == SpaceCategory::Market && sd.commodity == Some(Commodity::Furs),
                data,
            );
        }
        "Patriot Agitation" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::SonsOfLiberty,
                |_, sd| {
                    sd.region == Region::NorthAmerica
                        && matches!(sd.category, SpaceCategory::Market | SpaceCategory::Political)
                },
                data,
            );
        }
        "Letters of Marque" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::Privateers,
                |st, sd| is_unprotected_carib_market(st, sd.idx),
                data,
            );
        }
        "Pirate Havens" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::Buccaneers,
                |st, sd| is_unprotected_carib_market(st, sd.idx),
                data,
            );
        }
        "Mediterranean Intrigue" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::MedIntrigue,
                |_, sd| {
                    sd.region == Region::Europe
                        && (sd.name.starts_with("Spain")
                            || sd.name.starts_with("Sardinia")
                            || sd.name.starts_with("Austria"))
                },
                data,
            );
        }
        "Central Europe Conflict" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::GermanStates,
                |_, sd| {
                    sd.region == Region::Europe
                        && matches!(
                            sd.sub_category,
                            SpaceSubCategory::Alliance | SpaceSubCategory::AlliancePrestige
                        )
                },
                data,
            );
        }
        "Separatist Wars" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::Maratha,
                |_, sd| sd.category == SpaceCategory::Market && sd.commodity == Some(Commodity::Cotton),
                data,
            );
        }
        "Raids & Incursions" | "Raids and Incursions" => {
            place_advantage_conflict(
                state,
                p,
                ConflictSource::Mysore,
                |_, sd| sd.region == Region::India && sd.category == SpaceCategory::Market,
                data,
            );
        }
        "Power Struggle" => {
            let placed = place_advantage_conflict(
                state,
                p,
                ConflictSource::Nizam,
                |_, sd| {
                    matches!(
                        sd.id.as_str(),
                        "Space_098" | "Space_103" | "Space_105" | "Space_111" | "Space_112"
                    )
                },
                data,
            );
            if placed.is_none() {
                place_advantage_conflict(
                    state,
                    p,
                    ConflictSource::Nizam,
                    |_, sd| sd.region == Region::India && sd.category == SpaceCategory::Market,
                    data,
                );
            }
        }

        // --- 5 Regional Market Unflag Cost Discount Advantages (-1 EP, min 1 AP, rest of AR) ---
        "Silk" | "Textiles" => {
            state.ar_india_unflag_discount = state.ar_india_unflag_discount.saturating_add(1);
            state.ar_india_unflag_source = Some(adv_def.name.clone());
        }
        "Fruit" | "Rum" => {
            state.ar_caribbean_unflag_discount = state.ar_caribbean_unflag_discount.saturating_add(1);
            state.ar_caribbean_unflag_source = Some(adv_def.name.clone());
        }
        "Wheat" => {
            state.ar_na_unflag_discount = state.ar_na_unflag_discount.saturating_add(1);
            state.ar_na_unflag_source = Some(adv_def.name.clone());
        }

        // --- 1 Debt Reduction Advantage ---
        "Baltic Trade" => {
            state.reduce_debt(p, 2);
        }

        // --- 6 Paid Immediate-Action Advantages (1 DP / 1 EP / 1 MP / 2 MP) ---
        "Fur Trade" => {
            if ignore_ap_cost || state.econ_ap >= 1 {
                if unflag_best_enemy_space(
                    state,
                    p,
                    |sd| sd.region == Region::NorthAmerica && sd.category == SpaceCategory::Market,
                    data,
                )
                .is_some()
                    && !ignore_ap_cost
                {
                    let _ = spend_ap(state, ApType::Economic, 1);
                }
            }
        }
        "German Diplomacy" => {
            if ignore_ap_cost || state.dip_ap >= 1 {
                if unflag_best_enemy_space(
                    state,
                    p,
                    |sd| {
                        sd.region == Region::Europe
                            && (sd.name.starts_with("Russia")
                                || sd.name.starts_with("Sweden")
                                || sd.name.starts_with("Bavaria"))
                    },
                    data,
                )
                .is_some()
                    && !ignore_ap_cost
                {
                    let _ = spend_ap(state, ApType::Diplomacy, 1);
                }
            }
        }
        "Silesia Negotiations" | "Silesian Negotiations" => {
            if ignore_ap_cost || state.dip_ap >= 1 {
                if unflag_best_enemy_space(
                    state,
                    p,
                    |sd| {
                        sd.region == Region::Europe
                            && (sd.name.starts_with("Prussia")
                                || sd.name.starts_with("German States")
                                || sd.name.starts_with("Hanover")
                                || sd.name.starts_with("Saxony")
                                || sd.name.starts_with("Bavaria"))
                    },
                    data,
                )
                .is_some()
                    && !ignore_ap_cost
                {
                    let _ = spend_ap(state, ApType::Diplomacy, 1);
                }
            }
        }
        "Italy Influence" => {
            if ignore_ap_cost || state.dip_ap >= 1 {
                if unflag_best_enemy_space(
                    state,
                    p,
                    |sd| {
                        sd.region == Region::Europe
                            && (sd.name.starts_with("Spain") || sd.name.starts_with("Austria"))
                    },
                    data,
                )
                .is_some()
                    && !ignore_ap_cost
                {
                    let _ = spend_ap(state, ApType::Diplomacy, 1);
                }
            }
        }
        "Naval Bastion" => {
            if ignore_ap_cost || state.mil_ap >= 1 {
                let target_naval = data.map_space_indices.iter().copied().find(|&idx| {
                    data.spaces[idx].category == SpaceCategory::Naval
                        && state.spaces[idx].squadron == Some(opp)
                });
                if let Some(n_idx) = target_naval {
                    state.spaces[n_idx].squadron = None;
                    state.tracks_mut(opp).navy_box_squadrons =
                        state.tracks(opp).navy_box_squadrons.saturating_add(1);
                    if !ignore_ap_cost {
                        let _ = spend_ap(state, ApType::Military, 1);
                    }
                }
            }
        }
        "Slaving Contracts" => {
            if (ignore_ap_cost || state.mil_ap >= 2) && state.tracks(p).unbuilt_squadrons > 0 {
                if !ignore_ap_cost {
                    let _ = spend_ap(state, ApType::Military, 2);
                }
                let t = state.tracks_mut(p);
                t.unbuilt_squadrons -= 1;
                t.navy_box_squadrons += 1;
            }
        }
        _ => {}
    }

    // M-13 Pompadour & Du Barry: +1 TP on first Europe Advantage exhausted per AR
    if adv_def.region == Region::Europe
        && p == Faction::France
        && state.has_active_ministry(Faction::France, "M-13", data)
    {
        state.tracks_mut(Faction::France).treaty_points += 1;
        state.reveal_ministry(Faction::France, "M-13", data);
    }
    // M-19 James Watt: +1 TP when opponent exhausts an Advantage
    if state.has_active_ministry(p.opponent(), "M-19", data) {
        state.tracks_mut(p.opponent()).treaty_points += 1;
        state.reveal_ministry(p.opponent(), "M-19", data);
    }
}

/// Unflags the highest-priority opponent-controlled unlocked space matching `predicate`
/// (preferring Global Demand / Prestige / higher control cost) and recomputes Advantage control.
fn unflag_best_enemy_space<F>(
    state: &mut GameState,
    actor: Faction,
    predicate: F,
    data: &GameData,
) -> Option<usize>
where
    F: Fn(&crate::data::SpaceDef) -> bool,
{
    let best = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&idx| {
            let sd = &data.spaces[idx];
            is_space_unlocked(state, idx, data)
                && is_non_friendly_flag(state.spaces[idx].alignment, actor)
                && predicate(sd)
        })
        .max_by_key(|&idx| {
            let sd = &data.spaces[idx];
            let gd_hit: u8 = sd
                .commodity
                .map_or(0, |c| u8::from(state.global_demand.contains(&c)));
            let prestige_hit: u8 = u8::from(sd.is_prestige);
            (gd_hit, prestige_hit, sd.control_cost, usize::MAX - idx)
        });

    if let Some(target_idx) = best {
        state.spaces[target_idx].alignment = Alignment::Neutral;
        state.spaces[target_idx].conflict_markers = 0;
        state.spaces[target_idx].conflict_source = None;
        state.recompute_advantage_owners(data);
    }
    best
}

/// Places 1 Conflict Marker with the exact Advantage-specific `ConflictSource` counter
/// on the highest-priority unlocked, un-conflicted space matching `predicate`
/// (preferring opponent-controlled Global Demand / Prestige / higher-cost spaces, then neutral).
fn place_advantage_conflict<F>(
    state: &mut GameState,
    actor: Faction,
    source: ConflictSource,
    predicate: F,
    data: &GameData,
) -> Option<usize>
where
    F: Fn(&GameState, &crate::data::SpaceDef) -> bool,
{
    let own_align = Alignment::from_faction(actor);

    let best = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&idx| {
            let sd = &data.spaces[idx];
            is_space_unlocked(state, idx, data)
                && matches!(sd.category, SpaceCategory::Political | SpaceCategory::Market)
                && state.spaces[idx].conflict_markers == 0
                && state.spaces[idx].alignment != own_align
                && predicate(state, sd)
        })
        .max_by_key(|&idx| {
            let sd = &data.spaces[idx];
            let st = state.spaces[idx];
            let is_enemy: u8 = u8::from(is_non_friendly_flag(st.alignment, actor));
            let gd_hit: u8 = sd
                .commodity
                .map_or(0, |c| u8::from(state.global_demand.contains(&c)));
            let prestige_hit: u8 = u8::from(sd.is_prestige);
            (is_enemy, gd_hit, prestige_hit, sd.control_cost, usize::MAX - idx)
        });

    if let Some(target_idx) = best {
        state.spaces[target_idx].conflict_markers = 1;
        state.spaces[target_idx].conflict_source = Some(source);
        state.recompute_advantage_owners(data);
    }
    best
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

    // Peace Step 6b (Section 4.1.2 / 4.1.6): Deal 3 Event Cards to each player.
    // Excess cards (> 3) are discarded interactively in Phase::EventHandDiscard rather than silently trimmed!
    for faction in [Faction::Britain, Faction::France] {
        draw_event_cards(state, faction, 3);
    }

    // Determine Initiative: Turn 1 France; subsequent turns player further behind in VP
    // (0 = Britain Auto Win, 30 = France Auto Win: vp < 15 => Britain leads => France gets Initiative)
    if state.turn > 1 {
        state.initiative = if state.vp < 15 {
            Faction::France
        } else if state.vp > 15 {
            Faction::Britain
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
    state.ar_ch_williams_discount = false;
    state.turn_townshend_commodity = None;
    state.turn_m17_ignored_debt = 0;
    state.turn_m8_econ_event_used = false;
    state.turn_m25_event_used = false;

    let is_first_turn_of_era = state.turn % 2 == 1;
    if is_first_turn_of_era {
        for f in [Faction::Britain, Faction::France] {
            let t = state.tracks_mut(f);
            t.active_ministries = [None, None];
            t.ministry_used_this_turn = [false, false];
        }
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
    }

    // Pause in Phase::EventHandDiscard if either player exceeds 3 Event cards; otherwise proceed to Ministry / Tile Selection.
    advance_after_event_discard(state);
}

fn advance_after_event_discard(state: &mut GameState) {
    let init = state.initiative;
    let opp = init.opponent();
    if state.hand_cards(init).len() > 3 {
        state.active_player = init;
        state.phase = Phase::EventHandDiscard;
    } else if state.hand_cards(opp).len() > 3 {
        state.active_player = opp;
        state.phase = Phase::EventHandDiscard;
    } else {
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

/// Checks Peace Step 13 / War Step 2 sudden-death VP victory thresholds (`<= 0` = Britain, `>= 30` = France).
/// Returns `true` if the game ended immediately.
fn check_vp_instant_victory(state: &mut GameState) -> bool {
    if state.phase == Phase::GameOver {
        state.pending_bonus_war_tile = None;
        return true;
    }
    if state.vp <= 0 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::Britain);
        state.pending_bonus_war_tile = None;
        return true;
    }
    if state.vp >= 30 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::France);
        state.pending_bonus_war_tile = None;
        return true;
    }
    false
}

/// Itemized Step 1 Regional Award scoring result for one of the 4 Map Regions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionalAwardScoreLine {
    pub region_name: String,
    pub award_name: String,
    pub award_image_path: String,
    pub min_margin: u8,
    pub britain_count: u8,
    pub france_count: u8,
    pub margin: u8,
    pub winner: Option<Faction>,
    pub vp_awarded: i8,
    pub trp_awarded: u8,
    pub outcome_text: String,
    pub notes: Vec<String>,
    pub britain_counted_names: Vec<String>,
    pub france_counted_names: Vec<String>,
}

/// Itemized Step 2 Prestige scoring result (Europe + post-AWI Turn 6 USA check).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrestigeScoreSummary {
    pub britain_count: u8,
    pub france_count: u8,
    pub usa_included: bool,
    pub winner: Option<Faction>,
    pub vp_awarded: i8,
    pub outcome_text: String,
    pub britain_counted_names: Vec<String>,
    pub france_counted_names: Vec<String>,
}

/// Itemized Step 3 Global Demand scoring result for Slots 1..=3 (top-to-bottom).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalDemandScoreLine {
    pub slot_number: u8,
    pub commodity_name: String,
    pub image_path: String,
    pub reward_text: String,
    pub britain_markets: u8,
    pub france_markets: u8,
    pub winner: Option<Faction>,
    pub vp_awarded: i8,
    pub trp_awarded: u8,
    pub debt_delta: i8,
    pub outcome_text: String,
    pub notes: Vec<String>,
    pub britain_counted_names: Vec<String>,
    pub france_counted_names: Vec<String>,
}

/// Complete structured Section 4.1.12 Peace Turn Scoring breakdown exposed to the WPF
/// Scoring Summary Modal and Action Log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeaceScoringSummary {
    pub turn: u8,
    pub era: Era,
    pub vp_before: i16,
    pub vp_after: i16,
    pub net_vp_delta: i16,
    pub britain_tp_before: u8,
    pub britain_tp_after: u8,
    pub france_tp_before: u8,
    pub france_tp_after: u8,
    pub britain_debt_before: u8,
    pub britain_debt_after: u8,
    pub france_debt_before: u8,
    pub france_debt_after: u8,
    pub next_war_abbr: Option<String>,
    pub next_war_full_name: Option<String>,
    pub triggers_game_over: bool,
    pub game_over_winner: Option<Faction>,
    pub continue_button_label: String,
    pub regional_awards: Vec<RegionalAwardScoreLine>,
    pub prestige: PrestigeScoreSummary,
    pub global_demand: Vec<GlobalDemandScoreLine>,
    pub post_scoring_notes: Vec<String>,
}

/// Computes a non-mutating, 100% authoritative preview of End-of-Turn Scoring for UI display
/// (and logging) by executing `apply_end_of_turn_scoring_with_summary` on a clone of `state`.
pub fn preview_end_of_turn_scoring(state: &GameState, data: &GameData) -> PeaceScoringSummary {
    let mut sim = state.clone();
    apply_end_of_turn_scoring_with_summary(&mut sim, data)
}

fn apply_end_of_turn_scoring(state: &mut GameState, data: &GameData) {
    let _ = apply_end_of_turn_scoring_with_summary(state, data);
}

fn apply_end_of_turn_scoring_with_summary(
    state: &mut GameState,
    data: &GameData,
) -> PeaceScoringSummary {
    let turn = state.turn;
    let era = state.era;
    let vp_before = state.vp;
    let britain_tp_before = state.tracks(Faction::Britain).treaty_points;
    let france_tp_before = state.tracks(Faction::France).treaty_points;
    let britain_debt_before = state.tracks(Faction::Britain).debt;
    let france_debt_before = state.tracks(Faction::France).debt;
    let mut post_scoring_notes: Vec<String> = Vec::new();

    // Peace Step 10 (2nd Printing 4.1.10): Reduce Treaty Points —
    // Each player forfeits all Treaty Points in excess of 4 BEFORE Scoring.
    for f in [Faction::Britain, Faction::France] {
        let t = state.tracks_mut(f);
        if t.treaty_points > 4 {
            let forfeited = t.treaty_points - 4;
            t.treaty_points = 4;
            post_scoring_notes.push(format!(
                "Step 10 (TP Cap): {:?} forfeits {} excess TRP ({} → 4)",
                f,
                forfeited,
                4 + forfeited
            ));
        }
    }

    // Peace Step 12 — STEP 1: Regional Scoring (Europe, North America, Caribbean, India)
    // Counts un-conflicted (Section 3.8) Markets, Forts, Political spaces, Territories, and Naval spaces with Squadrons.
    let mut br_awards_won: u8 = 0;
    let mut fr_awards_won: u8 = 0;
    let mut regional_awards: Vec<RegionalAwardScoreLine> = Vec::with_capacity(4);
    let ordered_regions = [
        (Region::Europe, "Europe"),
        (Region::NorthAmerica, "North America"),
        (Region::Caribbean, "Caribbean"),
        (Region::India, "India"),
    ];

    for (region, reg_label) in ordered_regions {
        let r_idx = region.idx().unwrap_or(0);
        // Take and remove the active tile (Top on Turns 1/3/5, Bottom on Turns 2/4/6) — set aside even on tie/unmet margin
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
        let mut winner_opt: Option<Faction> = None;
        let mut awarded_vp: i8 = 0;
        let mut awarded_tp: u8 = 0;
        let mut notes: Vec<String> = Vec::new();

        if br > fr && margin >= min_margin {
            br_awards_won += 1;
            winner_opt = Some(Faction::Britain);
            if region == Region::Europe && state.has_active_ministry(Faction::Britain, "M-18", data) {
                base_vp += 1;
                state.reveal_ministry(Faction::Britain, "M-18", data);
                notes.push("M-18 William Pitt (+1 VP Europe Award)".into());
            }
            if base_vp > 0 {
                state.score_vp_for_deferred(Faction::Britain, base_vp);
                awarded_vp = base_vp;
            }
            if base_tp > 0 {
                state.tracks_mut(Faction::Britain).treaty_points =
                    state.tracks(Faction::Britain).treaty_points.saturating_add(base_tp);
                awarded_tp = base_tp;
            }
        } else if fr > br && margin >= min_margin {
            fr_awards_won += 1;
            winner_opt = Some(Faction::France);
            if region == Region::Europe {
                if state.has_active_ministry(Faction::France, "M-3", data) {
                    base_vp += 1;
                    state.reveal_ministry(Faction::France, "M-3", data);
                    notes.push("M-3 Cardinal Fleury (+1 VP Europe Award)".into());
                }
                if state.has_active_ministry(Faction::Britain, "M-18", data) {
                    base_vp = (base_vp - 1).max(0);
                    state.reveal_ministry(Faction::Britain, "M-18", data);
                    notes.push("M-18 William Pitt (-1 VP to France Europe Award)".into());
                }
            }
            if base_vp > 0 {
                state.score_vp_for_deferred(Faction::France, base_vp);
                awarded_vp = base_vp;
            }
            if base_tp > 0 {
                state.tracks_mut(Faction::France).treaty_points =
                    state.tracks(Faction::France).treaty_points.saturating_add(base_tp);
                awarded_tp = base_tp;
            }
            if region == Region::India && state.has_active_ministry(Faction::France, "M-12", data) {
                state.tracks_mut(Faction::France).treaty_points =
                    state.tracks(Faction::France).treaty_points.saturating_add(1);
                state.reveal_ministry(Faction::France, "M-12", data);
                awarded_tp = awarded_tp.saturating_add(1);
                notes.push("M-12 Compagnie des Indes (+1 TRP)".into());
            }
        }

        // M-14 Voltaire: When the Europe Award is given, France gains +1 TP per multi-space country with an un-conflicted FR Prestige space (max 3)
        if region == Region::Europe
            && winner_opt.is_some()
            && state.has_active_ministry(Faction::France, "M-14", data)
        {
            let prefixes = ["Spain", "Austria", "Prussia", "German States", "Scotland", "Ireland", "Russia"];
            let mut m14_tp: u8 = 0;
            for pref in prefixes {
                let has_fr_prestige = data.map_space_indices.iter().any(|&idx| {
                    let sd = &data.spaces[idx];
                    sd.region == Region::Europe
                        && sd.is_prestige
                        && sd.name.starts_with(pref)
                        && state.spaces[idx].conflict_markers == 0
                        && state.spaces[idx].alignment == Alignment::France
                });
                if has_fr_prestige {
                    m14_tp = m14_tp.saturating_add(1);
                }
            }
            if m14_tp > 0 {
                let gain = m14_tp.min(3);
                state.tracks_mut(Faction::France).treaty_points =
                    state.tracks(Faction::France).treaty_points.saturating_add(gain);
                state.reveal_ministry(Faction::France, "M-14", data);
                notes.push(format!("M-14 Voltaire (France +{} TRP)", gain));
            }
        }

        let outcome_text = if let Some(w) = winner_opt {
            let mut rw = Vec::new();
            if awarded_vp > 0 {
                rw.push(format!("+{} VP", awarded_vp));
            }
            if awarded_tp > 0 {
                rw.push(format!("+{} TRP", awarded_tp));
            }
            if rw.is_empty() {
                format!("{:?} wins (+{} margin)", w, margin)
            } else {
                format!("{:?} wins by +{} ({})", w, margin, rw.join(", "))
            }
        } else if br == fr {
            "Tie — Award set aside (no reward)".to_string()
        } else {
            format!(
                "Margin +{} (< +{} required) — Award set aside",
                margin, min_margin
            )
        };

        let br_names = list_region_flag_names(state, region, Faction::Britain, data);
        let fr_names = list_region_flag_names(state, region, Faction::France, data);
        regional_awards.push(RegionalAwardScoreLine {
            region_name: reg_label.to_string(),
            award_name: scored_tile.display_name().to_string(),
            award_image_path: scored_tile.image_file().to_string(),
            min_margin,
            britain_count: br,
            france_count: fr,
            margin,
            winner: winner_opt,
            vp_awarded: awarded_vp,
            trp_awarded: awarded_tp,
            outcome_text,
            notes,
            britain_counted_names: br_names,
            france_counted_names: fr_names,
        });
    }

    // Peace Step 12 — STEP 2: Prestige Scoring (Europe + Turn 6 post-AWI USA check; Section 3.8 excludes Conflicted spaces)
    let usa_included = state.turn == 6 && has_any_usa_flag_on_map(state, data);
    let br_prestige = count_prestige_spaces(state, Faction::Britain, usa_included, data);
    let fr_prestige = count_prestige_spaces(state, Faction::France, usa_included, data);
    let (prestige_winner, prestige_vp, prestige_outcome) = if br_prestige > fr_prestige {
        state.score_vp_for_deferred(Faction::Britain, 2);
        (
            Some(Faction::Britain),
            2i8,
            format!("Britain wins Prestige ({} vs {}) → +2 VP", br_prestige, fr_prestige),
        )
    } else if fr_prestige > br_prestige {
        state.score_vp_for_deferred(Faction::France, 2);
        (
            Some(Faction::France),
            2i8,
            format!("France wins Prestige ({} vs {}) → +2 VP", fr_prestige, br_prestige),
        )
    } else {
        (
            None,
            0i8,
            format!("Tie ({} vs {}) — No VP awarded", br_prestige, fr_prestige),
        )
    };
    let prestige = PrestigeScoreSummary {
        britain_count: br_prestige,
        france_count: fr_prestige,
        usa_included,
        winner: prestige_winner,
        vp_awarded: prestige_vp,
        outcome_text: prestige_outcome,
        britain_counted_names: list_prestige_space_names(state, Faction::Britain, usa_included, data),
        france_counted_names: list_prestige_space_names(state, Faction::France, usa_included, data),
    };

    // Peace Step 12 — STEP 3: Global Demand Scoring (Top-to-Bottom Slot 1 → Slot 2 → Slot 3)
    // Section 3.8 excludes Conflicted Markets; exact Era payout table from board_map.png.
    let mut br_gd_won: u8 = 0;
    let mut fr_gd_won: u8 = 0;
    let demands = state.global_demand.clone();
    let total_gd = demands.len() as u8;
    let mut global_demand_lines: Vec<GlobalDemandScoreLine> = Vec::with_capacity(demands.len());

    for (idx, comm) in demands.into_iter().enumerate() {
        let (br, fr) = count_commodity_markets(state, comm, data);
        let (vp_val, tp_val, debt_delta) = comm.demand_reward(state.era);
        let reward_text = comm.format_demand_reward(state.era);
        let mut winner_opt = None;
        let mut awarded_vp = 0i8;
        let mut awarded_tp = 0u8;
        let mut applied_debt = 0i8;
        let mut notes = Vec::new();

        if br > fr {
            br_gd_won += 1;
            winner_opt = Some(Faction::Britain);
            awarded_vp = vp_val;
            awarded_tp = tp_val;
            applied_debt = debt_delta;
            state.score_vp_for_deferred(Faction::Britain, vp_val);
            state.tracks_mut(Faction::Britain).treaty_points =
                state.tracks(Faction::Britain).treaty_points.saturating_add(tp_val);
            if debt_delta < 0 {
                state.reduce_debt(Faction::Britain, (-debt_delta) as u8);
            } else if debt_delta > 0 {
                let (_, ovf) = state.add_debt_deferred(Faction::Britain, debt_delta as u8, data);
                if ovf > 0 {
                    notes.push(format!(
                        "Rule 6.3 Debt Limit Overflow: Britain clamped at {} → France +{} VP",
                        state.tracks(Faction::Britain).debt_limit,
                        ovf
                    ));
                }
            }
        } else if fr > br {
            fr_gd_won += 1;
            winner_opt = Some(Faction::France);
            awarded_vp = vp_val;
            awarded_tp = tp_val;
            applied_debt = debt_delta;
            state.score_vp_for_deferred(Faction::France, vp_val);
            state.tracks_mut(Faction::France).treaty_points =
                state.tracks(Faction::France).treaty_points.saturating_add(tp_val);
            if debt_delta < 0 {
                state.reduce_debt(Faction::France, (-debt_delta) as u8);
            } else if debt_delta > 0 {
                let (_, ovf) = state.add_debt_deferred(Faction::France, debt_delta as u8, data);
                if ovf > 0 {
                    notes.push(format!(
                        "Rule 6.3 Debt Limit Overflow: France clamped at {} → Britain +{} VP",
                        state.tracks(Faction::France).debt_limit,
                        ovf
                    ));
                }
            }
            if matches!(comm, Commodity::Cotton | Commodity::Spice)
                && state.has_active_ministry(Faction::France, "M-12", data)
            {
                state.tracks_mut(Faction::France).treaty_points =
                    state.tracks(Faction::France).treaty_points.saturating_add(1);
                state.reveal_ministry(Faction::France, "M-12", data);
                awarded_tp = awarded_tp.saturating_add(1);
                notes.push("M-12 Compagnie des Indes (+1 TRP)".into());
            }
        }

        let outcome_text = if let Some(w) = winner_opt {
            format!("{:?} wins ({} vs {}) → {}", w, if w == Faction::Britain { br } else { fr }, if w == Faction::Britain { fr } else { br }, reward_text)
        } else {
            format!("Tie ({} vs {}) — No reward", br, fr)
        };

        let img_path = comm.image_file().to_string();

        global_demand_lines.push(GlobalDemandScoreLine {
            slot_number: (idx + 1) as u8,
            commodity_name: format!("{:?}", comm),
            image_path: img_path,
            reward_text,
            britain_markets: br,
            france_markets: fr,
            winner: winner_opt,
            vp_awarded: awarded_vp,
            trp_awarded: awarded_tp,
            debt_delta: applied_debt,
            outcome_text,
            notes,
            britain_counted_names: list_commodity_market_names(state, comm, Faction::Britain, data),
            france_counted_names: list_commodity_market_names(state, comm, Faction::France, data),
        });
    }

    // Post-Scoring 1: End-of-Peace-Turn Ministry Triggers
    // M-2 John Law: France reduces Debt by 1 (or 2 if controlling un-conflicted Scotland)
    if state.has_active_ministry(Faction::France, "M-2", data) {
        let scot = data.map_space_indices.iter().any(|&i| {
            data.spaces[i].name.starts_with("Scotland")
                && state.spaces[i].conflict_markers == 0
                && state.spaces[i].alignment == Alignment::France
        });
        let req = if scot { 2 } else { 1 };
        let reduced = state.reduce_debt(Faction::France, req);
        state.reveal_ministry(Faction::France, "M-2", data);
        post_scoring_notes.push(format!(
            "Ministry [John Law]: France reduces Debt by {} (now {})",
            reduced,
            state.tracks(Faction::France).debt
        ));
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
            let gain = trade_advs.min(3);
            state.reveal_ministry(Faction::Britain, "M-7", data);
            state.score_vp_for_deferred(Faction::Britain, gain);
            post_scoring_notes.push(format!(
                "Ministry [East India Company]: Britain scores +{} VP",
                gain
            ));
        }
    }

    // Post-Scoring 2: Debt Limit Adjustment — 1 VP lost per Debt over Debt Limit, resetting Debt to Debt Limit
    for f in [Faction::Britain, Faction::France] {
        let debt = state.tracks(f).debt;
        let limit = state.tracks(f).debt_limit;
        if debt > limit {
            let excess = debt - limit;
            if state.has_active_ministry(f, "M-19", data) {
                state.reveal_ministry(f, "M-19", data);
                state.tracks_mut(f).debt = limit;
                post_scoring_notes.push(format!(
                    "Debt Limit: {:?} Debt {} > Limit {} — M-19 James Watt prevents VP loss (Debt reset to {})",
                    f, debt, limit, limit
                ));
            } else {
                state.score_vp_for_deferred(f.opponent(), excess as i8);
                state.tracks_mut(f).debt = limit;
                post_scoring_notes.push(format!(
                    "Debt Limit: {:?} Debt {} > Limit {} → {:?} gains +{} VP (Debt reset to {})",
                    f,
                    debt,
                    limit,
                    f.opponent(),
                    excess,
                    limit
                ));
            }
        }
    }

    // Peace Step 13 (2nd Printing 4.1.13): Victory Check Phase —
    // Sudden-Death VP threshold (`<= 0` Britain, `>= 30` France) OR sweeping all 4 Regional Awards AND all 3 Global Demand.
    let mut triggers_game_over = false;
    let mut game_over_winner: Option<Faction> = None;

    if check_vp_instant_victory(state) {
        triggers_game_over = true;
        game_over_winner = state.winner;
        post_scoring_notes.push(format!(
            "Sudden-Death Victory! {:?} wins at VP {}",
            game_over_winner.unwrap_or(Faction::Britain),
            state.vp
        ));
    } else if total_gd == 3 && br_awards_won == 4 && br_gd_won == 3 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::Britain);
        triggers_game_over = true;
        game_over_winner = Some(Faction::Britain);
        post_scoring_notes.push("Instant Victory! Britain swept all 4 Regional Awards and all 3 Global Demands!".into());
    } else if total_gd == 3 && fr_awards_won == 4 && fr_gd_won == 3 {
        state.phase = Phase::GameOver;
        state.winner = Some(Faction::France);
        triggers_game_over = true;
        game_over_winner = Some(Faction::France);
        post_scoring_notes.push("Instant Victory! France swept all 4 Regional Awards and all 3 Global Demands!".into());
    }

    let next_war = if triggers_game_over {
        None
    } else {
        WarCode::after_turn(state.turn)
    };

    if !triggers_game_over {
        // Peace Step 14 (Reset Phase): refresh all Advantages, Ministry per-turn abilities, and Turn Track Squadrons
        for adv in &mut state.advantages {
            adv.is_exhausted = false;
            adv.acquired_this_turn = false;
        }
        state.ar_ch_williams_discount = false;
        state.turn_townshend_commodity = None;
        state.turn_m17_ignored_debt = 0;
        state.turn_m8_econ_event_used = false;
        state.turn_m25_event_used = false;
        for f in [Faction::Britain, Faction::France] {
            state.tracks_mut(f).ministry_used_this_turn = [false, false];
            let returning = state.turn_track_squadrons[f.idx()];
            if returning > 0 {
                state.tracks_mut(f).navy_box_squadrons =
                    state.tracks(f).navy_box_squadrons.saturating_add(returning);
                state.turn_track_squadrons[f.idx()] = 0;
            }
        }
        state.ministries_exhausted_prev_turn.fill(false);
        for f in [Faction::Britain, Faction::France] {
            for slot in state.tracks(f).active_ministries.into_iter().flatten() {
                state.ministries_exhausted_prev_turn[slot.ministry_idx] = true;
            }
        }

        // Transition to War Turn if scheduled (Turns 1/3/4/5), otherwise next Peace Turn (Turn 2) or Final Victory Check (Turn 6)
        if let Some(war) = next_war {
            state.pending_war = Some(war);
            state.phase = Phase::WarResolution;
        } else if state.turn >= 6 {
            finalize_game_winner(state);
            triggers_game_over = true;
            game_over_winner = state.winner;
            post_scoring_notes.push(format!(
                "End of Game (Turn 6 Final Scoring): {:?} wins (Final VP: {})",
                game_over_winner.unwrap_or(Faction::Britain),
                state.vp
            ));
        } else {
            state.turn += 1;
            state.phase = Phase::TurnSetup;
        }
    }

    let continue_button_label = if triggers_game_over {
        "Finish Game ✓".to_string()
    } else if let Some(w) = next_war {
        format!("Continue to War Phase ({}) ▶", w.display_abbr())
    } else {
        format!("Continue to Turn {} ▶", turn + 1)
    };

    PeaceScoringSummary {
        turn,
        era,
        vp_before,
        vp_after: state.vp,
        net_vp_delta: state.vp - vp_before,
        britain_tp_before,
        britain_tp_after: state.tracks(Faction::Britain).treaty_points,
        france_tp_before,
        france_tp_after: state.tracks(Faction::France).treaty_points,
        britain_debt_before,
        britain_debt_after: state.tracks(Faction::Britain).debt,
        france_debt_before,
        france_debt_after: state.tracks(Faction::France).debt,
        next_war_abbr: next_war.map(|w| w.display_abbr().to_string()),
        next_war_full_name: next_war.map(|w| w.full_name().to_string()),
        triggers_game_over,
        game_over_winner,
        continue_button_label,
        regional_awards,
        prestige,
        global_demand: global_demand_lines,
        post_scoring_notes,
    }
}

/// Returns the primary Map Region(s) belonging to regional conflict `(war, t_idx)`
/// for Conflict Marker Bonus Strength and theater-scoped War Tile bonus effects.
pub fn war_theater_regions(war: WarCode, t_idx: usize) -> &'static [Region] {
    match (war, t_idx) {
        (WarCode::Wss, 0) | (WarCode::Wss, 1) | (WarCode::Wss, 3) => &[Region::Europe],
        (WarCode::Wss, 2) => &[Region::NorthAmerica],

        (WarCode::Was, 0) | (WarCode::Was, 3) => &[Region::Europe],
        (WarCode::Was, 1) => &[Region::NorthAmerica],
        (WarCode::Was, 2) => &[Region::India],

        (WarCode::SevenYears, 0) => &[Region::Europe, Region::NorthAmerica, Region::Caribbean],
        (WarCode::SevenYears, 1) => &[Region::India],
        (WarCode::SevenYears, 2) => &[Region::NorthAmerica, Region::Caribbean],
        (WarCode::SevenYears, 3) => &[Region::Europe],

        (WarCode::Awi, 0) => &[Region::NorthAmerica],
        (WarCode::Awi, 1) => &[Region::India],
        (WarCode::Awi, 2) => &[Region::Caribbean],
        _ => &[],
    }
}

/// Returns whether the printed War Display sheet lists `Conflict Markers` under Bonus Strength.
fn theater_uses_conflict_markers(war: WarCode, t_idx: usize) -> bool {
    matches!(
        (war, t_idx),
        (WarCode::Wss, 2 | 3)
            | (WarCode::Was, 1 | 2 | 3)
            | (WarCode::SevenYears, 1 | 2)
            | (WarCode::Awi, 0 | 1 | 2)
    )
}

/// Returns the Ministry keyword (if any) that provides +1 Bonus Strength per active Ministry
/// in regional conflict `(war, t_idx)`: `Governance` in WSS2, `Style` in WSS4 / WAS4.
fn theater_bonus_keyword(war: WarCode, t_idx: usize) -> Option<&'static str> {
    match (war, t_idx) {
        (WarCode::Wss, 1) => Some("Governance"),
        (WarCode::Wss, 3) | (WarCode::Was, 3) => Some("Style"),
        _ => None,
    }
}

/// Itemized Rule 7.1.3 Bonus Strength breakdown for a single regional conflict.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TheaterBonusBreakdown {
    pub britain_total: i16,
    pub france_total: i16,
    pub britain_alliances: i16,
    pub france_alliances: i16,
    pub britain_keywords: i16,
    pub france_keywords: i16,
    pub britain_conflicts: i16,
    pub france_conflicts: i16,
    pub britain_squadrons: i16,
    pub france_squadrons: i16,
    pub britain_forts: i16,
    pub france_forts: i16,
    pub britain_lines: Vec<String>,
    pub france_lines: Vec<String>,
}

/// Computes exact 2nd Printing Rule 7.1.3 Bonus Strength Box totals and itemized breakdown
/// for regional conflict `(war, t_idx, tag)`:
/// 1. Alliances: +1 per flagged Political space marked Alliance (or Alliance_Prestige / Sons of Liberty in AWI1)
///    in each country listed on the Theater's Bonus Strength box (never Prestige-only spaces).
/// 2. Ministry Card Keywords: +1 per active Ministry card carrying the listed keyword (`Governance` in WSS2,
///    `Style` in WSS4 / WAS4).
/// 3. Conflict Markers: When listed, each Conflict marker on a flagged space in the Theater's Region(s)
///    grants +1 strength to the OPPONENT of the player who controls that flagged space.
/// 4. Squadrons: +1 per deployed Squadron in every Region listed on the Theater's Bonus Strength box
///    (including multi-Region 7YW1 Caribbean/Europe/NA and 7YW3 Caribbean/NA).
/// 5. Undamaged Forts: +1 per undamaged Fort in the Theater (damaged Fort = 0).
pub fn compute_theater_bonus_strength_detailed(
    state: &GameState,
    war: WarCode,
    t_idx: usize,
    tag: &str,
    data: &GameData,
) -> TheaterBonusBreakdown {
    let mut bd = TheaterBonusBreakdown::default();
    let mut br_ally_names: Vec<&str> = Vec::new();
    let mut fr_ally_names: Vec<&str> = Vec::new();
    let mut br_fort_names: Vec<&str> = Vec::new();
    let mut fr_fort_names: Vec<&str> = Vec::new();
    let mut br_sq_names: Vec<&str> = Vec::new();
    let mut fr_sq_names: Vec<&str> = Vec::new();

    if let Some(sp_list) = data.spaces_by_war_theater.get(tag) {
        for &s_idx in sp_list {
            let sd = &data.spaces[s_idx];
            let st = &state.spaces[s_idx];
            match sd.category {
                SpaceCategory::Political => {
                    // Rule 7.1.3 & Section 3.8(f): ONLY un-conflicted Alliance spaces (and Sons of Liberty in AWI1), never Prestige-only spaces
                    if st.conflict_markers == 0
                        && matches!(
                            sd.sub_category,
                            SpaceSubCategory::Alliance
                                | SpaceSubCategory::AlliancePrestige
                                | SpaceSubCategory::LocalAlliance
                        )
                    {
                        match st.alignment {
                            Alignment::Britain => {
                                bd.britain_alliances += 1;
                                br_ally_names.push(sd.name.as_str());
                            }
                            Alignment::France => {
                                bd.france_alliances += 1;
                                fr_ally_names.push(sd.name.as_str());
                            }
                            _ => {}
                        }
                    }
                }
                SpaceCategory::Fort if sd.sub_category == SpaceSubCategory::Fort => {
                    if !st.fort_damaged {
                        match st.alignment {
                            Alignment::Britain => {
                                bd.britain_forts += 1;
                                br_fort_names.push(sd.name.as_str());
                            }
                            Alignment::France => {
                                bd.france_forts += 1;
                                fr_fort_names.push(sd.name.as_str());
                            }
                            _ => {}
                        }
                    }
                }
                SpaceCategory::Naval => match st.squadron {
                    Some(Faction::Britain) => {
                        bd.britain_squadrons += 1;
                        br_sq_names.push(sd.name.as_str());
                    }
                    Some(Faction::France) => {
                        bd.france_squadrons += 1;
                        fr_sq_names.push(sd.name.as_str());
                    }
                    None => {}
                },
                // Territories (`SpaceCategory::Territory`) & Markets do not add Bonus Strength directly
                _ => {}
            }
        }
    }

    if bd.britain_alliances > 0 {
        bd.britain_lines.push(format!(
            "Alliances +{} ({})",
            bd.britain_alliances,
            br_ally_names.join(", ")
        ));
    }
    if bd.france_alliances > 0 {
        bd.france_lines.push(format!(
            "Alliances +{} ({})",
            bd.france_alliances,
            fr_ally_names.join(", ")
        ));
    }
    if bd.britain_forts > 0 {
        bd.britain_lines.push(format!(
            "Undamaged Forts +{} ({})",
            bd.britain_forts,
            br_fort_names.join(", ")
        ));
    }
    if bd.france_forts > 0 {
        bd.france_lines.push(format!(
            "Undamaged Forts +{} ({})",
            bd.france_forts,
            fr_fort_names.join(", ")
        ));
    }
    if bd.britain_squadrons > 0 {
        bd.britain_lines.push(format!(
            "Squadrons +{} ({})",
            bd.britain_squadrons,
            br_sq_names.join(", ")
        ));
    }
    if bd.france_squadrons > 0 {
        bd.france_lines.push(format!(
            "Squadrons +{} ({})",
            bd.france_squadrons,
            fr_sq_names.join(", ")
        ));
    }

    // 2. Ministry Keyword Bonus Strength (+1 per active Ministry with Governance / Style)
    if let Some(kw) = theater_bonus_keyword(war, t_idx) {
        let mut br_kw_names: Vec<&str> = Vec::new();
        let mut fr_kw_names: Vec<&str> = Vec::new();
        for slot in state.tracks(Faction::Britain).active_ministries.iter().flatten() {
            let mdef = &data.ministry_cards[slot.ministry_idx];
            if mdef.keywords.iter().any(|k| k.eq_ignore_ascii_case(kw)) {
                bd.britain_keywords += 1;
                br_kw_names.push(mdef.title.as_str());
            }
        }
        for slot in state.tracks(Faction::France).active_ministries.iter().flatten() {
            let mdef = &data.ministry_cards[slot.ministry_idx];
            if mdef.keywords.iter().any(|k| k.eq_ignore_ascii_case(kw)) {
                bd.france_keywords += 1;
                fr_kw_names.push(mdef.title.as_str());
            }
        }
        if bd.britain_keywords > 0 {
            bd.britain_lines.push(format!(
                "Ministry {} +{} ({})",
                kw,
                bd.britain_keywords,
                br_kw_names.join(", ")
            ));
        }
        if bd.france_keywords > 0 {
            bd.france_lines.push(format!(
                "Ministry {} +{} ({})",
                kw,
                bd.france_keywords,
                fr_kw_names.join(", ")
            ));
        }
    }

    // 3. Conflict Markers Bonus Strength (+1 to OPPONENT of the flagged space's controller in Theater Region(s))
    if theater_uses_conflict_markers(war, t_idx) {
        let regions = war_theater_regions(war, t_idx);
        let mut br_cf_spaces: Vec<&str> = Vec::new();
        let mut fr_cf_spaces: Vec<&str> = Vec::new();
        for &s_idx in &data.map_space_indices {
            let sd = &data.spaces[s_idx];
            let st = &state.spaces[s_idx];
            if st.conflict_markers == 0 || !regions.contains(&sd.region) {
                continue;
            }
            match st.alignment {
                Alignment::Britain => {
                    bd.france_conflicts += st.conflict_markers as i16;
                    fr_cf_spaces.push(sd.name.as_str());
                }
                Alignment::France => {
                    bd.britain_conflicts += st.conflict_markers as i16;
                    br_cf_spaces.push(sd.name.as_str());
                }
                _ => {}
            }
        }
        if bd.britain_conflicts > 0 {
            bd.britain_lines.push(format!(
                "Conflict Markers +{} (on FR: {})",
                bd.britain_conflicts,
                br_cf_spaces.join(", ")
            ));
        }
        if bd.france_conflicts > 0 {
            bd.france_lines.push(format!(
                "Conflict Markers +{} (on BR: {})",
                bd.france_conflicts,
                fr_cf_spaces.join(", ")
            ));
        }
    }

    bd.britain_total = bd.britain_alliances
        + bd.britain_keywords
        + bd.britain_conflicts
        + bd.britain_squadrons
        + bd.britain_forts;
    bd.france_total = bd.france_alliances
        + bd.france_keywords
        + bd.france_conflicts
        + bd.france_squadrons
        + bd.france_forts;
    bd
}

/// Computes exact 2nd Printing Map + Ministry Bonus Strength `(britain, france)` for regional
/// conflict `(war, t_idx, tag)`. Delegates to `compute_theater_bonus_strength_detailed`.
pub fn compute_theater_bonus_strength(
    state: &GameState,
    war: WarCode,
    t_idx: usize,
    tag: &str,
    data: &GameData,
) -> (i16, i16) {
    let bd = compute_theater_bonus_strength_detailed(state, war, t_idx, tag, data);
    (bd.britain_total, bd.france_total)
}

#[derive(Debug, Default, Clone, Copy)]
struct TheaterSpoils {
    winner_vp: i8,
    winner_cp: u8,
    loser_trp: u8,
    unflag_market_region: Option<Region>,
    unflag_europe_political: bool,
    loser_remove_squadrons: u8,
    permanent_squadron_removal: bool,
    award_atlantic_dominance: bool,
    fr_jacobite_marker: bool,
    br_jacobite_defeat: bool,
    awi_usa_independence: bool,
    awi_canada_conquest: bool,
}

/// Exact 2nd Printing War Display Winner & Loser Spoils table for all 15 regional conflicts
/// (verified directly against `docs/scans/War Display_{WSS,WAS,7YW,AWI}.jpg`).
fn compute_theater_spoils(
    war: WarCode,
    t_idx: usize,
    winner: Faction,
    margin: u8,
) -> TheaterSpoils {
    let mut s = TheaterSpoils::default();
    if margin == 0 {
        return s;
    }

    match (war, t_idx) {
        // --- WSS (War of the Spanish Succession) ---
        (WarCode::Wss, 0) => match margin {
            1..=2 => { s.winner_vp = 2; s.loser_trp = 1; }
            3..=4 => { s.winner_vp = 2; s.winner_cp = 1; s.loser_trp = 2; }
            _ =>     { s.winner_vp = 3; s.winner_cp = 2; s.loser_trp = 3; }
        },
        (WarCode::Wss, 1) => match margin {
            1 =>     { s.winner_vp = 1; s.loser_trp = 1; }
            2..=3 => { s.winner_vp = 1; s.winner_cp = 1; s.loser_trp = 2; }
            _ =>     { s.winner_vp = 1; s.winner_cp = 2; s.loser_trp = 2; }
        },
        (WarCode::Wss, 2) => match margin {
            1..=2 => { s.winner_vp = 1; }
            3 =>     { s.winner_vp = 1; s.winner_cp = 1; s.loser_trp = 1; }
            _ =>     { s.winner_vp = 1; s.winner_cp = 1; s.unflag_market_region = Some(Region::NorthAmerica); s.loser_trp = 2; }
        },
        (WarCode::Wss, 3) => {
            match margin {
                1..=2 => { s.winner_vp = 1; }
                3..=4 => { s.winner_vp = 2; s.loser_trp = 1; }
                _ =>     { s.winner_vp = 4; s.loser_trp = 2; }
            }
            if winner == Faction::France && margin >= 3 {
                s.fr_jacobite_marker = true;
            }
        }

        // --- WAS (War of the Austrian Succession) ---
        (WarCode::Was, 0) => match margin {
            1..=2 => { s.winner_vp = 1; }
            _ =>     { s.winner_vp = 1; s.winner_cp = 1; s.loser_trp = 1; }
        },
        (WarCode::Was, 1) => match margin {
            1..=2 => { s.winner_cp = 1; }
            _ =>     { s.winner_cp = 1; s.unflag_market_region = Some(Region::NorthAmerica); s.loser_trp = 1; }
        },
        (WarCode::Was, 2) => match margin {
            1..=2 => { s.winner_cp = 1; }
            3 =>     { s.winner_cp = 2; s.loser_trp = 1; }
            _ =>     { s.winner_cp = 2; s.unflag_market_region = Some(Region::India); s.loser_trp = 2; }
        },
        (WarCode::Was, 3) => match winner {
            Faction::France => {
                match margin {
                    1 =>     { s.winner_vp = 2; s.loser_trp = 1; }
                    2..=3 => { s.winner_vp = 3; s.unflag_europe_political = true; s.loser_trp = 2; }
                    _ =>     { s.winner_vp = 5; s.unflag_europe_political = true; s.loser_trp = 3; }
                }
                s.fr_jacobite_marker = true;
            }
            Faction::Britain => {
                match margin {
                    1 => { s.winner_vp = 1; }
                    2 => { s.winner_vp = 2; s.unflag_europe_political = true; s.loser_trp = 1; }
                    _ => { s.winner_vp = 3; s.unflag_europe_political = true; s.loser_trp = 2; }
                }
                if margin >= 2 {
                    s.br_jacobite_defeat = true;
                }
            }
        },

        // --- SYW / 7YW (Seven Years' War) ---
        (WarCode::SevenYears, 0) => match margin {
            1 => {}
            2 =>     { s.award_atlantic_dominance = true; }
            3..=4 => { s.award_atlantic_dominance = true; s.loser_remove_squadrons = 1; }
            _ =>     { s.award_atlantic_dominance = true; s.loser_remove_squadrons = 2; }
        },
        (WarCode::SevenYears, 1) => match margin {
            1..=2 => { s.winner_cp = 1; s.loser_trp = 1; }
            3..=4 => { s.winner_cp = 1; s.unflag_market_region = Some(Region::India); s.loser_trp = 2; }
            _ =>     { s.winner_cp = 2; s.unflag_market_region = Some(Region::India); s.loser_trp = 3; }
        },
        (WarCode::SevenYears, 2) => match margin {
            1..=2 => { s.winner_cp = 1; s.unflag_market_region = Some(Region::NorthAmerica); s.loser_trp = 1; }
            3..=4 => { s.winner_vp = 1; s.winner_cp = 2; s.loser_trp = 3; }
            _ =>     { s.winner_vp = 2; s.winner_cp = 3; s.loser_trp = 4; }
        },
        (WarCode::SevenYears, 3) => match margin {
            1..=2 => { s.winner_vp = 2; }
            3..=4 => { s.winner_vp = 3; }
            _ =>     { s.winner_vp = 4; s.loser_trp = 1; }
        },

        // --- AWI (American War of Independence) ---
        (WarCode::Awi, 0) => match winner {
            Faction::France => match margin {
                1..=2 => { s.winner_vp = 2; s.awi_usa_independence = true; s.loser_trp = 2; }
                3..=4 => { s.winner_vp = 3; s.awi_usa_independence = true; s.loser_trp = 2; }
                _ =>     { s.winner_vp = 4; s.awi_usa_independence = true; s.awi_canada_conquest = true; s.loser_trp = 3; }
            },
            Faction::Britain => match margin {
                1 =>     { s.winner_vp = 2; }
                2..=3 => { s.winner_vp = 3; s.winner_cp = 1; s.loser_trp = 1; }
                _ =>     { s.winner_vp = 4; s.winner_cp = 2; s.loser_trp = 2; }
            },
        },
        (WarCode::Awi, 1) => match margin {
            1..=2 => { s.winner_cp = 1; s.loser_trp = 1; }
            _ =>     { s.winner_cp = 2; s.loser_trp = 3; }
        },
        (WarCode::Awi, 2) => {
            match margin {
                1 =>     { s.winner_cp = 1; }
                2..=3 => { s.winner_cp = 1; s.unflag_market_region = Some(Region::Caribbean); s.loser_trp = 1; }
                _ =>     { s.winner_cp = 2; s.unflag_market_region = Some(Region::Caribbean); s.loser_trp = 2; }
            }
            // AWI3 Special: Loser removes 1 built Squadron from the game per point of Margin (max 2)
            s.loser_remove_squadrons = margin.min(2);
            s.permanent_squadron_removal = true;
        }
        _ => {}
    }

    s
}

/// Returns whether `winner` can legally spend Conquest Points to take/shift `space_idx`
/// per Section 7.2.1.1 (Forts, Markets, Naval spaces) and Section 7.2.1.2 (Territories):
/// - **Territory (7.2.1.2)**: Blocked if already owned by `winner` or refused earlier in this War (7.2.2).
///   If it has `dashed` Conquest Lines on the board, requires controlling at least one connected
///   un-conflicted Territory, Fort, or Naval Squadron; isolated Territories with zero `dashed` lines
///   (Gibraltar, Minorca, Asiento, Hudson Bay, Acadia) require no Conquest Line.
/// - **Fort (7.2.1.1)**: Physically in the Theater (`1 CP`), eligible unless already an undamaged friendly Fort.
/// - **Market (7.2.1.1)**: Physically in the Theater's Region(s) (`1 CP`), eligible unless already owned by `winner`.
/// - **Naval space (7.2.1.1)**: Physically in the Theater (`1 CP`), not already taken via CP this War,
///   not already occupied by `winner`, and `winner` has a Squadron in the Navy Box or another Naval space in that Theater.
pub fn can_conquer_space_via_cp(
    state: &GameState,
    winner: Faction,
    space_idx: usize,
    data: &GameData,
) -> bool {
    let sdef = &data.spaces[space_idx];
    let st = &state.spaces[space_idx];
    let own_align = Alignment::from_faction(winner);
    match sdef.sub_category {
        SpaceSubCategory::Territory => {
            // Section 7.3: Territories with a USA Flag cannot be taken using Conquest Points!
            if st.alignment == own_align || st.alignment == Alignment::Usa {
                return false;
            }
            if let Some(awr) = &state.active_war_resolution {
                if awr.refused_territories_this_war.contains(&space_idx) {
                    return false;
                }
            }
            if sdef.dashed.is_empty() {
                return true;
            }
            sdef.dashed.iter().any(|&nb| {
                let nb_st = &state.spaces[nb];
                if nb_st.conflict_markers > 0 {
                    return false;
                }
                let nb_def = &data.spaces[nb];
                if nb_def.category == SpaceCategory::Naval {
                    nb_st.squadron == Some(winner)
                } else {
                    nb_st.alignment == own_align
                }
            })
        }
        SpaceSubCategory::Fort => {
            if st.alignment == own_align && !st.fort_damaged {
                return false;
            }
            if st.alignment == own_align && st.fort_damaged {
                return true; // Repairing own damaged Fort via 1 CP
            }
            if sdef.dashed.is_empty() {
                return true;
            }
            sdef.dashed.iter().any(|&nb| {
                let nb_st = &state.spaces[nb];
                if nb_st.conflict_markers > 0 {
                    return false;
                }
                let nb_def = &data.spaces[nb];
                if nb_def.category == SpaceCategory::Naval {
                    nb_st.squadron == Some(winner)
                } else {
                    nb_st.alignment == own_align
                }
            })
        }
        _ if sdef.category == SpaceCategory::Market => st.alignment != own_align,
        _ if sdef.category == SpaceCategory::Naval => {
            if st.squadron == Some(winner) {
                return false;
            }
            if let Some(awr) = &state.active_war_resolution {
                if awr.cp_naval_taken_this_war.contains(&space_idx) {
                    return false;
                }
            }
            state.tracks(winner).navy_box_squadrons > 0
                || data.map_space_indices.iter().any(|&other| {
                    other != space_idx
                        && data.spaces[other].category == SpaceCategory::Naval
                        && state.spaces[other].squadron == Some(winner)
                })
        }
        _ => false,
    }
}

/// Maps a War Theater tag (`WSS1`..`AWI3`) to `(WarCode, theater_idx)`.
fn war_tag_to_code_and_idx(tag: &str) -> Option<(WarCode, usize)> {
    match tag {
        "WSS1" => Some((WarCode::Wss, 0)),
        "WSS2" => Some((WarCode::Wss, 1)),
        "WSS3" => Some((WarCode::Wss, 2)),
        "WSS4" => Some((WarCode::Wss, 3)),
        "WAS1" => Some((WarCode::Was, 0)),
        "WAS2" => Some((WarCode::Was, 1)),
        "WAS3" => Some((WarCode::Was, 2)),
        "WAS4" => Some((WarCode::Was, 3)),
        "7YW1" => Some((WarCode::SevenYears, 0)),
        "7YW2" => Some((WarCode::SevenYears, 1)),
        "7YW3" => Some((WarCode::SevenYears, 2)),
        "7YW4" => Some((WarCode::SevenYears, 3)),
        "AWI1" => Some((WarCode::Awi, 0)),
        "AWI2" => Some((WarCode::Awi, 1)),
        "AWI3" => Some((WarCode::Awi, 2)),
        _ => None,
    }
}

/// Official 2nd Printing War Sheet "Additional Territories" lookup across all 4 Wars (15 Theaters).
pub fn is_additional_territory_for_theater(tag: &str, space_id: &str) -> bool {
    match tag {
        // WSS1 (Central Europe): San Agustín, Asiento, Hudson Bay, Acadia
        "WSS1" => matches!(space_id, "Space_065" | "Space_063" | "Space_001" | "Space_017"),
        // WSS2 (Spain): San Agustín, Asiento
        "WSS2" => matches!(space_id, "Space_065" | "Space_063"),
        // WAS1 (Central Europe): Hudson Bay, San Agustín, Acadia, Asiento
        "WAS1" => matches!(space_id, "Space_001" | "Space_065" | "Space_017" | "Space_063"),
        // WAS2 (King George's War): San Agustín
        "WAS2" => space_id == "Space_065",
        // 7YW3 (French & Indian War): Minorca, Gibraltar
        "7YW3" => matches!(space_id, "Space_059" | "Space_056"),
        // AWI1 (American Revolution): San Agustín
        "AWI1" => space_id == "Space_065",
        // AWI3 (Antilles War): Hudson Bay, Acadia
        "AWI3" => matches!(space_id, "Space_001" | "Space_017"),
        _ => false,
    }
}

/// Theater-aware Rule 7.2.1.1 & 7.2.1.2 eligibility check.
pub fn can_conquer_space_via_cp_in_theater(
    state: &GameState,
    winner: Faction,
    space_idx: usize,
    tag: &str,
    data: &GameData,
) -> bool {
    let sdef = &data.spaces[space_idx];
    if sdef.category == SpaceCategory::Naval {
        if state.spaces[space_idx].squadron == Some(winner) {
            return false;
        }
        if let Some(awr) = &state.active_war_resolution {
            if awr.cp_naval_taken_this_war.contains(&space_idx) {
                return false;
            }
        }
        // Section 7.2.1.1: Squadron must come from Navy Box or another Naval space in the SAME Theater
        if state.tracks(winner).navy_box_squadrons > 0 {
            return true;
        }
        if let Some(sp_list) = data.spaces_by_war_theater.get(tag) {
            return sp_list.iter().any(|&other| {
                other != space_idx
                    && data.spaces[other].category == SpaceCategory::Naval
                    && state.spaces[other].squadron == Some(winner)
            });
        }
        return false;
    }
    can_conquer_space_via_cp(state, winner, space_idx, data)
}

/// Rule 7.2.1 Conquest Point cost for seizing/shifting `space_idx` during War Resolution:
/// - **Territory (7.2.1.2)**: **1 CP** if unflagged (`Neutral`/`Spain`), **2 CP** if enemy-flagged.
/// - **Fort / Market / Naval space (7.2.1.1)**: **1 CP**.
/// Returns `None` if `space_idx` is not legally conquerable by `winner`.
pub fn conquest_cp_cost(
    state: &GameState,
    winner: Faction,
    space_idx: usize,
    data: &GameData,
) -> Option<u8> {
    conquest_cp_cost_in_theater(state, winner, space_idx, "", data)
}

/// Theater-aware Rule 7.2.1 Conquest Point cost (accounting for 7.2.1.1 Forts/Markets/Naval = 1 CP
/// and 7.2.1.2 Territories = 1 CP unflagged / 2 CP enemy-flagged).
pub fn conquest_cp_cost_in_theater(
    state: &GameState,
    winner: Faction,
    space_idx: usize,
    tag: &str,
    data: &GameData,
) -> Option<u8> {
    if !can_conquer_space_via_cp_in_theater(state, winner, space_idx, tag, data) {
        return None;
    }
    let sdef = &data.spaces[space_idx];
    if sdef.sub_category == SpaceSubCategory::Territory {
        let opp_align = Alignment::from_faction(winner.opponent());
        if state.spaces[space_idx].alignment == opp_align {
            Some(2)
        } else {
            Some(1)
        }
    } else {
        // Section 7.2.1.1: Forts, Markets, and Naval spaces cost 1 CP
        Some(1)
    }
}

/// Returns all `(space_idx, cp_cost)` eligible targets in regional conflict `tag` that `winner`
/// can afford right now with `cp_remaining` Conquest Points:
/// - Territories listed in the Theater's Region or Additional Territories box (excluding Section 7.2.2 refused Territories)
/// - Forts & Naval spaces physically in the Theater (1 CP; Naval spaces at most once per War)
/// - Markets physically in the Theater's Region(s) (1 CP per shift step)
pub fn eligible_conquest_targets(
    state: &GameState,
    winner: Faction,
    cp_remaining: u8,
    tag: &str,
    data: &GameData,
) -> Vec<(usize, u8)> {
    if cp_remaining == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(sp_list) = data.spaces_by_war_theater.get(tag) {
        for &idx in sp_list {
            let sd = &data.spaces[idx];
            if matches!(
                sd.sub_category,
                SpaceSubCategory::Territory | SpaceSubCategory::Fort
            ) || sd.category == SpaceCategory::Naval
            {
                if let Some(cost) = conquest_cp_cost_in_theater(state, winner, idx, tag, data) {
                    if cost <= cp_remaining {
                        out.push((idx, cost));
                    }
                }
            }
        }
    }
    // Section 7.2.1.1: Markets physically in the Theater's Region(s) are eligible for 1 CP
    if let Some((war_code, t_idx)) = war_tag_to_code_and_idx(tag) {
        let regions = war_theater_regions(war_code, t_idx);
        for &idx in &data.map_space_indices {
            let sd = &data.spaces[idx];
            if sd.category == SpaceCategory::Market && regions.contains(&sd.region) {
                if let Some(cost) = conquest_cp_cost_in_theater(state, winner, idx, tag, data) {
                    if cost <= cp_remaining && !out.iter().any(|&(e, _)| e == idx) {
                        out.push((idx, cost));
                    }
                }
            }
        }
    }
    out
}

/// Returns all eligible `(space_idx, is_squadron)` targets belonging to `affected_faction` in
/// regional conflict `(war, theater_idx)` that can be chosen for a War Tile's
/// `DamageFortOrReturnSquadron` effect (deployed Squadrons or undamaged Forts in the theater's region(s)).
pub fn eligible_war_tile_casualty_targets(
    state: &GameState,
    affected_faction: Faction,
    war: WarCode,
    theater_idx: usize,
    data: &GameData,
) -> Vec<(usize, bool)> {
    let theater_regions = war_theater_regions(war, theater_idx);
    let aff_align = Alignment::from_faction(affected_faction);
    let mut out = Vec::new();
    for &idx in &data.map_space_indices {
        let sd = &data.spaces[idx];
        if !theater_regions.contains(&sd.region) {
            continue;
        }
        if sd.category == SpaceCategory::Naval && state.spaces[idx].squadron == Some(affected_faction) {
            out.push((idx, true));
        } else if sd.category == SpaceCategory::Fort
            && sd.sub_category == SpaceSubCategory::Fort
            && state.spaces[idx].alignment == aff_align
            && !state.spaces[idx].fort_damaged
        {
            out.push((idx, false));
        }
    }
    out
}

/// Applies `cp` Conquest Points won in regional conflict `tag`, enforcing Rule 7.2.1
/// (`1 CP` unflagged, `2 CP` enemy-flagged), `dashed_conquest_line` connectivity (with
/// standalone Territories having no Conquest Lines always eligible), and multi-hop chaining
/// across newly conquered Territories/Forts within the same War Resolution.
/// Returns a log of conquered space descriptions.
pub fn apply_conquest_points(
    state: &mut GameState,
    winner: Faction,
    cp: u8,
    tag: &str,
    data: &GameData,
) -> Vec<String> {
    let mut spent_log = Vec::new();
    if cp == 0 {
        return spent_log;
    }
    let own_align = Alignment::from_faction(winner);
    let opp_align = Alignment::from_faction(winner.opponent());
    let Some(sp_list) = data.spaces_by_war_theater.get(tag) else {
        return spent_log;
    };

    let mut remaining_cp = cp;
    while remaining_cp > 0 {
        let best = sp_list
            .iter()
            .copied()
            .filter_map(|idx| {
                let cost = conquest_cp_cost_in_theater(state, winner, idx, tag, data)?;
                if cost > remaining_cp {
                    return None;
                }
                let sd = &data.spaces[idx];
                let allowed = if sd.sub_category == SpaceSubCategory::Territory {
                    true
                } else {
                    // For a Fort hex: seize an opponent Fort, or seize a neutral Fort if remaining CP after it
                    // allows chaining via dashed_connections into an unconquered Territory in this theater.
                    state.spaces[idx].alignment == opp_align
                        || (remaining_cp > cost
                            && sd.dashed.iter().any(|&next| {
                                sp_list.contains(&next)
                                    && data.spaces[next].sub_category == SpaceSubCategory::Territory
                                    && state.spaces[next].alignment != own_align
                            }))
                };
                allowed.then_some((idx, cost))
            })
            .max_by_key(|&(idx, cost)| {
                let st = state.spaces[idx];
                let sd = &data.spaces[idx];
                let is_territory: u8 = u8::from(sd.sub_category == SpaceSubCategory::Territory);
                let align_prio: u8 = if st.alignment == opp_align {
                    3
                } else if st.alignment == Alignment::Spain {
                    2
                } else {
                    1
                };
                // Bonus if this Fort/Territory unlocks a dashed-linked enemy Territory for remaining CP!
                let rem_after = remaining_cp.saturating_sub(cost);
                let unlocks_enemy_terr: u8 = u8::from(
                    rem_after >= 1
                        && sd.dashed.iter().any(|&next| {
                            sp_list.contains(&next)
                                && data.spaces[next].sub_category == SpaceSubCategory::Territory
                                && state.spaces[next].alignment != own_align
                                && (if state.spaces[next].alignment == opp_align { 2 } else { 1 }) <= rem_after
                        }),
                );
                let adv_bonus: u8 = u8::from(sd.connected_advantage.is_some());
                (
                    if is_territory == 1 && align_prio == 3 { 4 }
                    else if unlocks_enemy_terr == 1 { 3 }
                    else if is_territory == 1 { 2 }
                    else { 1 },
                    align_prio,
                    adv_bonus,
                    usize::MAX - idx,
                )
            });

        if let Some((target_idx, cost)) = best {
            let verb = if state.spaces[target_idx].alignment == opp_align {
                "flips"
            } else {
                "flags"
            };
            state.spaces[target_idx].alignment = own_align;
            state.spaces[target_idx].fort_damaged = false;
            state.spaces[target_idx].conflict_markers = 0;
            state.spaces[target_idx].conflict_source = None;
            state.recompute_advantage_owners(data);
            remaining_cp = remaining_cp.saturating_sub(cost);
            spent_log.push(format!(
                "{:?} {} {} ({} CP)",
                winner, verb, data.spaces[target_idx].name, cost
            ));
        } else {
            break;
        }
    }
    spent_log
}

fn unflag_best_opponent_space(
    state: &mut GameState,
    opp: Faction,
    regions: &[Region],
    category_filter: Option<SpaceCategory>,
    data: &GameData,
) -> Option<String> {
    let opp_align = Alignment::from_faction(opp);
    let best = data
        .map_space_indices
        .iter()
        .copied()
        .filter(|&idx| {
            let sd = &data.spaces[idx];
            state.spaces[idx].alignment == opp_align
                && regions.contains(&sd.region)
                && match category_filter {
                    Some(cat) => sd.category == cat,
                    None => matches!(sd.category, SpaceCategory::Political | SpaceCategory::Market),
                }
        })
        .max_by_key(|&idx| {
            let sd = &data.spaces[idx];
            let gd_hit: u8 = sd
                .commodity
                .map_or(0, |c| u8::from(state.global_demand.contains(&c)));
            let prestige_hit: u8 = u8::from(sd.is_prestige);
            let adv_hit: u8 = u8::from(sd.connected_advantage.is_some());
            (gd_hit, prestige_hit, adv_hit, sd.control_cost)
        });

    if let Some(target_idx) = best {
        state.spaces[target_idx].alignment = Alignment::Neutral;
        state.spaces[target_idx].huguenot_marker = false;
        state.spaces[target_idx].conflict_markers = 0;
        state.spaces[target_idx].conflict_source = None;
        state.recompute_advantage_owners(data);
        return Some(data.spaces[target_idx].name.clone());
    }
    None
}

fn remove_built_squadrons(
    state: &mut GameState,
    loser: Faction,
    count: u8,
    regions: &[Region],
    permanent: bool,
    data: &GameData,
) {
    for _ in 0..count {
        // 1. Prefer removing a deployed Squadron in the theater's region(s)
        let mut removed = false;
        for &idx in &data.map_space_indices {
            if data.spaces[idx].category == SpaceCategory::Naval
                && regions.contains(&data.spaces[idx].region)
                && state.spaces[idx].squadron == Some(loser)
            {
                state.spaces[idx].squadron = None;
                removed = true;
                break;
            }
        }
        // 2. Otherwise remove a deployed Squadron anywhere on the map
        if !removed {
            for &idx in &data.map_space_indices {
                if data.spaces[idx].category == SpaceCategory::Naval
                    && state.spaces[idx].squadron == Some(loser)
                {
                    state.spaces[idx].squadron = None;
                    removed = true;
                    break;
                }
            }
        }
        // 3. Otherwise remove a Squadron from the Navy Box
        if !removed && state.tracks(loser).navy_box_squadrons > 0 {
            state.tracks_mut(loser).navy_box_squadrons -= 1;
            removed = true;
        }
        // Return to unbuilt pool unless permanently removed from game (AWI3 Special)
        if removed && !permanent {
            state.tracks_mut(loser).unbuilt_squadrons += 1;
        }
    }
}

/// Formats a concise human-readable outcome summary for a single resolved regional conflict.
pub fn format_theater_outcome(th: &ResolvedTheaterSummary) -> String {
    if !th.is_used {
        return "Not Used".to_string();
    }
    if !th.is_resolved {
        return "Pending Resolution".to_string();
    }
    let Some(winner) = th.winner else {
        return "Tie (no spoils)".to_string();
    };
    let loser = winner.opponent();
    let mut rewards = Vec::new();
    if th.vp_awarded > 0 {
        rewards.push(format!("+{} VP", th.vp_awarded));
    }
    if th.cp_awarded > 0 {
        rewards.push(format!("+{} CP", th.cp_awarded));
    }
    if th.loser_trp_awarded > 0 {
        rewards.push(format!("{:?} +{} TP", loser, th.loser_trp_awarded));
    }
    if rewards.is_empty() {
        format!("{:?} wins by {}", winner, th.margin)
    } else {
        format!("{:?} wins by {} ({})", winner, th.margin, rewards.join(", "))
    }
}

/// Builds the initial `ActiveWarResolutionState` when entering War Resolution.
fn init_active_war_resolution(state: &mut GameState, data: &GameData) -> Option<ActiveWarResolutionState> {
    let war = state.pending_war?;
    let war_start_vp = state.vp;

    // Ensure `upcoming_war` matches `war` (defensive fallback if a test jumped straight to WarResolution)
    let matches_war = state
        .upcoming_war
        .as_ref()
        .map_or(false, |uw| uw.war_code == war);
    if !matches_war {
        state.setup_upcoming_war(war, data);
    }
    // Defensive flush: if an interactive Basic War Tile setup was somehow left uncompleted, finish placing blindly
    if let Some(mut pb) = state.pending_basic_war_setup.take() {
        if let Some(uw) = &mut state.upcoming_war {
            while (pb.placed_tiles.len() as u8) < pb.required_count {
                let Some(tid) = pb.face_down_pool.pop() else {
                    break;
                };
                let t_idx = pb.placed_tiles.len();
                pb.placed_tiles.push(tid);
                if t_idx < 4 && uw.theaters[t_idx].is_used {
                    match pb.faction {
                        Faction::Britain => {
                            uw.theaters[t_idx].britain_tiles.insert(0, tid);
                            uw.theaters[t_idx].britain_tile_count =
                                uw.theaters[t_idx].britain_tiles.len() as u8;
                        }
                        Faction::France => {
                            uw.theaters[t_idx].france_tiles.insert(0, tid);
                            uw.theaters[t_idx].france_tile_count =
                                uw.theaters[t_idx].france_tiles.len() as u8;
                        }
                    }
                }
            }
            uw.remaining_basic_pool[pb.faction.idx()] = pb.face_down_pool;
        }
    }
    let war_snapshot = state.upcoming_war.take()?;

    // WAS Special: count each faction's Bonus War Tiles used in WAS (up to 3) for free SYW carryover
    let mut was_carryover_bonus = [0u8; 2];
    if war == WarCode::Was {
        for th in &war_snapshot.theaters {
            if !th.is_used {
                continue;
            }
            for &wt_idx in &th.britain_tiles {
                if !data.war_tiles[wt_idx].is_basic {
                    was_carryover_bonus[0] = (was_carryover_bonus[0] + 1).min(3);
                }
            }
            for &wt_idx in &th.france_tiles {
                if !data.war_tiles[wt_idx].is_basic {
                    was_carryover_bonus[1] = (was_carryover_bonus[1] + 1).min(3);
                }
            }
        }
    }

    let tags = war.theater_tags();
    let mut theaters = Vec::with_capacity(4);
    for i in 0..4 {
        let slot = &war_snapshot.theaters[i];
        theaters.push(ResolvedTheaterSummary {
            theater_idx: i,
            position: slot.position,
            tag: tags.get(i).cloned().unwrap_or_default(),
            name: slot.name.clone(),
            is_used: slot.is_used,
            is_resolved: false,
            britain_tiles: Vec::new(),
            france_tiles: Vec::new(),
            britain_board_bonus: 0,
            france_board_bonus: 0,
            britain_tile_strength: 0,
            france_tile_strength: 0,
            britain_total: 0,
            france_total: 0,
            winner: None,
            margin: 0,
            vp_awarded: 0,
            vp_before: war_start_vp,
            vp_after: war_start_vp,
            cp_awarded: 0,
            loser_trp_awarded: 0,
            britain_bonus_breakdown: Vec::new(),
            france_bonus_breakdown: Vec::new(),
            cp_spent_log: Vec::new(),
            special_notes: Vec::new(),
        });
    }

    Some(ActiveWarResolutionState {
        war_code: war,
        abbreviation: war_snapshot.abbreviation.clone(),
        full_name: war_snapshot.full_name.clone(),
        war_start_vp,
        current_theater_idx: 0,
        phase_step: WarResolutionStep::ShowingTheaterResult,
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
        was_carryover_bonus,
        war_snapshot,
    })
}

/// Resolves a single regional conflict `t_idx` inside `awr`, updating board state, VP, TP,
/// special spoils, and `awr.theaters[t_idx]`.
/// When `interactive_cp` is `true` and the winner earned affordable CP, pauses in
/// `WarResolutionStep::SpendingConquestPoints`; when `false`, spends CP automatically via
/// `apply_conquest_points`.
fn resolve_single_war_theater(
    state: &mut GameState,
    awr: &mut ActiveWarResolutionState,
    t_idx: usize,
    interactive_cp: bool,
    data: &GameData,
) {
    let war = awr.war_code;
    let tag = awr.theaters[t_idx].tag.clone();
    let regions = war_theater_regions(war, t_idx);
    let vp_before = state.vp;
    let mut special_notes: Vec<String> = Vec::new();

    // 1. Exact 2nd Printing Rule 7.1.3 Bonus Strength Box (Alliances, Undamaged Forts +1, Squadrons +1, Keywords, Conflict Markers)
    let mut bonus_bd = compute_theater_bonus_strength_detailed(state, war, t_idx, &tag, data);
    let mut br_board = bonus_bd.britain_total;
    let mut fr_board = bonus_bd.france_total;

    // Reveal ALL qualifying Ministries that contributed Keyword Bonus Strength (Governance / Style)
    if let Some(kw) = theater_bonus_keyword(war, t_idx) {
        state.reveal_keyword_ministry(Faction::Britain, kw, data);
        state.reveal_keyword_ministry(Faction::France, kw, data);
    }

    // Byng Marker (+1 in Theater 1) & SYW Atlantic Dominance Tile (+2 in SYW3)
    if t_idx == 0 {
        if let Some(owner) = state.byng_marker_owner {
            match owner {
                Faction::Britain => {
                    br_board += 1;
                    bonus_bd.britain_lines.push("Byng Marker +1".to_string());
                }
                Faction::France => {
                    fr_board += 1;
                    bonus_bd.france_lines.push("Byng Marker +1".to_string());
                }
            }
            special_notes.push(format!("Byng Marker (+1 to {:?})", owner));
        }
    }
    if war == WarCode::SevenYears && t_idx == 2 {
        if let Some(ad_owner) = awr.atlantic_dominance_winner {
            match ad_owner {
                Faction::Britain => {
                    br_board += 2;
                    bonus_bd.britain_lines.push("Atlantic Dominance +2".to_string());
                }
                Faction::France => {
                    fr_board += 2;
                    bonus_bd.france_lines.push("Atlantic Dominance +2".to_string());
                }
            }
            special_notes.push(format!("Atlantic Dominance (+2 to {:?})", ad_owner));
        }
    }

    // 2. Reveal & sum allocated Basic + Bonus War Tiles + apply theater-scoped tile effects
    let br_tiles = awr.war_snapshot.theaters[t_idx].britain_tiles.clone();
    let fr_tiles = awr.war_snapshot.theaters[t_idx].france_tiles.clone();
    let mut br_tile_str: i16 = 0;
    let mut fr_tile_str: i16 = 0;

    for &wt_idx in &br_tiles {
        let wt = &data.war_tiles[wt_idx];
        br_tile_str += wt.strength as i16;
        if interactive_cp && wt.bonus_effect == WarTileBonusEffect::DamageFortOrReturnSquadron {
            let targets = eligible_war_tile_casualty_targets(state, Faction::France, war, t_idx, data);
            if targets.len() >= 2 {
                awr.pending_casualties.push(PendingWarTileCasualty {
                    affected_faction: Faction::France,
                    source_faction: Faction::Britain,
                    source_tile_name: wt.name.clone(),
                    theater_idx: t_idx,
                    kind: WarCasualtyKind::DamageFortOrReturnSquadron,
                });
            } else if let Some(note) = apply_war_tile_bonus_effect(state, Faction::Britain, wt.bonus_effect, regions, data) {
                special_notes.push(format!("BR {}: {}", wt.name, note));
            }
        } else if let Some(note) = apply_war_tile_bonus_effect(state, Faction::Britain, wt.bonus_effect, regions, data) {
            special_notes.push(format!("BR {}: {}", wt.name, note));
        }
    }
    for &wt_idx in &fr_tiles {
        let wt = &data.war_tiles[wt_idx];
        fr_tile_str += wt.strength as i16;
        if interactive_cp && wt.bonus_effect == WarTileBonusEffect::DamageFortOrReturnSquadron {
            let targets = eligible_war_tile_casualty_targets(state, Faction::Britain, war, t_idx, data);
            if targets.len() >= 2 {
                awr.pending_casualties.push(PendingWarTileCasualty {
                    affected_faction: Faction::Britain,
                    source_faction: Faction::France,
                    source_tile_name: wt.name.clone(),
                    theater_idx: t_idx,
                    kind: WarCasualtyKind::DamageFortOrReturnSquadron,
                });
            } else if let Some(note) = apply_war_tile_bonus_effect(state, Faction::France, wt.bonus_effect, regions, data) {
                special_notes.push(format!("FR {}: {}", wt.name, note));
            }
        } else if let Some(note) = apply_war_tile_bonus_effect(state, Faction::France, wt.bonus_effect, regions, data) {
            special_notes.push(format!("FR {}: {}", wt.name, note));
        }
    }

    let br_total = br_board + br_tile_str;
    let fr_total = fr_board + fr_tile_str;

    let mut winner_opt = None;
    let mut margin: u8 = 0;
    let mut vp_awarded: i8 = 0;
    let mut cp_awarded: u8 = 0;
    let mut loser_trp_awarded: u8 = 0;
    let mut cp_spent_log: Vec<String> = Vec::new();
    let mut enter_cp_step = false;

    // 3. Exact 2nd Printing Margin-Tiered Winner & Loser Spoils
    if br_total != fr_total {
        let winner = if br_total > fr_total {
            Faction::Britain
        } else {
            Faction::France
        };
        let loser = winner.opponent();
        margin = br_total.abs_diff(fr_total).min(u8::MAX as u16) as u8;
        winner_opt = Some(winner);
        let spoils = compute_theater_spoils(war, t_idx, winner, margin);

        vp_awarded = spoils.winner_vp;
        cp_awarded = spoils.winner_cp;
        loser_trp_awarded = spoils.loser_trp;

        if spoils.winner_vp > 0 {
            state.score_vp_for(winner, spoils.winner_vp);
        }
        if spoils.loser_trp > 0 {
            state.tracks_mut(loser).treaty_points =
                state.tracks(loser).treaty_points.saturating_add(spoils.loser_trp);
        }
        if let Some(mkt_reg) = spoils.unflag_market_region {
            if let Some(sp_name) = unflag_best_opponent_space(
                state,
                loser,
                &[mkt_reg],
                Some(SpaceCategory::Market),
                data,
            ) {
                special_notes.push(format!("Unflagged {:?} Market: {}", loser, sp_name));
            }
        }
        if spoils.unflag_europe_political {
            if let Some(sp_name) = unflag_best_opponent_space(
                state,
                loser,
                &[Region::Europe],
                Some(SpaceCategory::Political),
                data,
            ) {
                special_notes.push(format!("Unflagged {:?} Europe Political: {}", loser, sp_name));
            }
        }
        if spoils.loser_remove_squadrons > 0 {
            remove_built_squadrons(
                state,
                loser,
                spoils.loser_remove_squadrons,
                regions,
                spoils.permanent_squadron_removal,
                data,
            );
            special_notes.push(format!(
                "{:?} removes {} Squadron{}",
                loser,
                spoils.loser_remove_squadrons,
                if spoils.loser_remove_squadrons == 1 { "" } else { "s" }
            ));
        }
        if spoils.award_atlantic_dominance {
            awr.atlantic_dominance_winner = Some(winner);
            special_notes.push(format!("{:?} gains Atlantic Dominance (+2 in French & Indian War)", winner));
        }
        if spoils.fr_jacobite_marker {
            state.jacobite_victory_markers = state.jacobite_victory_markers.saturating_add(1).min(2);
            special_notes.push(format!(
                "France places Jacobite Victory marker #{} on Turn Track",
                state.jacobite_victory_markers
            ));
        }
        if spoils.br_jacobite_defeat {
            apply_jacobite_defeat(state, data);
            special_notes.push("Jacobite Defeat marker placed — Jacobite Uprisings (M-4) permanently removed".to_string());
        }
        // Section 7.3: AWI Theater 1 Special Rewards (USA Independence on 1+ margin, Canada on 5+ margin)
        if spoils.awi_usa_independence || spoils.awi_canada_conquest {
            let mut usa_territories: Vec<usize> = Vec::new();
            if spoils.awi_usa_independence {
                // Northern Colonies (Space_028), Carolinas (Space_062), San Agustín (Space_065)
                for sid in ["Space_028", "Space_062", "Space_065"] {
                    if let Some(idx) = data.space_idx(sid) {
                        if state.spaces[idx].alignment != Alignment::Usa {
                            usa_territories.push(idx);
                        }
                    }
                }
            }
            if spoils.awi_canada_conquest {
                // Québec & Montreal (Space_004)
                if let Some(idx) = data.space_idx("Space_004") {
                    if state.spaces[idx].alignment != Alignment::Usa && !usa_territories.contains(&idx) {
                        usa_territories.push(idx);
                    }
                }
            }
            let mut nc_forts: Vec<usize> = Vec::new();
            if spoils.awi_usa_independence {
                // Flagged Forts in Northern Colonies sub-Region: Champlain Valley (Space_008), Ohio Forks (Space_023)
                for sid in ["Space_008", "Space_023"] {
                    if let Some(idx) = data.space_idx(sid) {
                        if state.spaces[idx].alignment != Alignment::Neutral {
                            nc_forts.push(idx);
                        }
                    }
                }
            }

            if interactive_cp && (!usa_territories.is_empty() || !nc_forts.is_empty()) {
                awr.pending_awi_reward = Some(PendingAwiSpecialReward {
                    include_usa_reward: spoils.awi_usa_independence,
                    include_canada_reward: spoils.awi_canada_conquest,
                    theater_idx: t_idx,
                    remaining_usa_territories: usa_territories,
                    remaining_nc_forts: nc_forts,
                });
                let label = if spoils.awi_canada_conquest {
                    "AWI Special Reward (USA + Canada): France may place USA Flags and remove Northern Colonies Fort flags"
                } else {
                    "AWI Special Reward (USA Independence): France may place USA Flags and remove Northern Colonies Fort flags"
                };
                special_notes.push(label.to_string());
            } else {
                // Batch/atomic War Resolution: France places USA Flags on non-French eligible Territories,
                // removes British flags from Northern Colonies Forts, and sweeps newly Isolated Markets.
                let mut placed_names = Vec::new();
                for idx in usa_territories {
                    if state.spaces[idx].alignment != Alignment::France {
                        state.spaces[idx].alignment = Alignment::Usa;
                        state.spaces[idx].conflict_markers = 0;
                        state.spaces[idx].conflict_source = None;
                        placed_names.push(data.spaces[idx].name.clone());
                    }
                }
                let mut removed_fort_names = Vec::new();
                for idx in nc_forts {
                    if state.spaces[idx].alignment == Alignment::Britain {
                        state.spaces[idx].alignment = Alignment::Neutral;
                        state.spaces[idx].fort_damaged = false;
                        state.spaces[idx].conflict_markers = 0;
                        state.spaces[idx].conflict_source = None;
                        removed_fort_names.push(data.spaces[idx].name.clone());
                    }
                }
                let sweep_regions: &[Region] = if spoils.awi_usa_independence {
                    &[Region::NorthAmerica, Region::Caribbean]
                } else {
                    &[Region::NorthAmerica]
                };
                let isolated_removed = sweep_isolated_markets_after_awi(state, sweep_regions, data);
                if !placed_names.is_empty() {
                    special_notes.push(format!(
                        "Section 7.3 AWI Reward: USA Flags placed on {}",
                        placed_names.join(", ")
                    ));
                }
                if !removed_fort_names.is_empty() {
                    special_notes.push(format!(
                        "Section 7.3 AWI Reward: removed Fort flags at {}",
                        removed_fort_names.join(", ")
                    ));
                }
                if !isolated_removed.is_empty() {
                    special_notes.push(format!(
                        "Section 7.3 Isolation Sweep: removed flags from Isolated Markets ({})",
                        isolated_removed.join(", ")
                    ));
                }
            }
        }

        // Rule 7.2.1: Spend Conquest Points immediately after this Theater resolves (before next Theater)
        if spoils.winner_cp > 0 && !check_vp_instant_victory(state) {
            if interactive_cp {
                let targets = eligible_conquest_targets(state, winner, spoils.winner_cp, &tag, data);
                if !targets.is_empty() {
                    enter_cp_step = true;
                    awr.conquest_winner = Some(winner);
                    awr.conquest_cp_remaining = spoils.winner_cp;
                    awr.conquest_theater_tag = tag.clone();
                    state.active_player = winner;
                } else {
                    special_notes.push(format!("{} CP won — no eligible Territories to conquer", spoils.winner_cp));
                }
            } else {
                cp_spent_log = apply_conquest_points(state, winner, spoils.winner_cp, &tag, data);
            }
        }
    }

    let vp_after = state.vp;
    awr.current_theater_idx = t_idx;
    awr.theaters[t_idx] = ResolvedTheaterSummary {
        theater_idx: t_idx,
        position: awr.war_snapshot.theaters[t_idx].position,
        tag,
        name: awr.war_snapshot.theaters[t_idx].name.clone(),
        is_used: true,
        is_resolved: true,
        britain_tiles: br_tiles,
        france_tiles: fr_tiles,
        britain_board_bonus: br_board,
        france_board_bonus: fr_board,
        britain_tile_strength: br_tile_str,
        france_tile_strength: fr_tile_str,
        britain_total: br_total,
        france_total: fr_total,
        winner: winner_opt,
        margin,
        vp_awarded,
        vp_before,
        vp_after,
        cp_awarded,
        loser_trp_awarded,
        britain_bonus_breakdown: bonus_bd.britain_lines,
        france_bonus_breakdown: bonus_bd.france_lines,
        cp_spent_log,
        special_notes,
    };

    // Prune/auto-resolve any queued casualties whose eligible target count dropped to 0 or 1 after theater spoils
    // (e.g., 7YW1 / AWI3 squadron removal spoils reducing remaining squadrons below 2).
    while let Some(next_cas) = awr.pending_casualties.first().cloned() {
        let next_targets = eligible_war_tile_casualty_targets(
            state,
            next_cas.affected_faction,
            war,
            next_cas.theater_idx,
            data,
        );
        if next_targets.len() >= 2 {
            break;
        }
        awr.pending_casualties.remove(0);
        if let Some(&(only_idx, only_is_sq)) = next_targets.first() {
            let only_name = data.spaces[only_idx].name.clone();
            let s_tag = if next_cas.source_faction == Faction::Britain { "BR" } else { "FR" };
            let auto_note = if only_is_sq {
                state.spaces[only_idx].squadron = None;
                state.tracks_mut(next_cas.affected_faction).navy_box_squadrons += 1;
                format!(
                    "{} {}: {:?} retired Squadron from {}",
                    s_tag, next_cas.source_tile_name, next_cas.affected_faction, only_name
                )
            } else {
                state.spaces[only_idx].fort_damaged = true;
                format!(
                    "{} {}: {:?} damaged Fort at {}",
                    s_tag, next_cas.source_tile_name, next_cas.affected_faction, only_name
                )
            };
            if let Some(th) = awr.theaters.get_mut(next_cas.theater_idx) {
                th.special_notes.push(auto_note);
            }
        }
    }

    if !awr.pending_casualties.is_empty() && !check_vp_instant_victory(state) {
        awr.phase_step = WarResolutionStep::SelectingWarTileCasualty;
        state.active_player = awr.pending_casualties[0].affected_faction;
    } else if awr.pending_awi_reward.is_some() && !check_vp_instant_victory(state) {
        awr.phase_step = WarResolutionStep::SelectingAwiSpecialReward;
        state.active_player = Faction::France;
    } else if enter_cp_step {
        awr.phase_step = WarResolutionStep::SpendingConquestPoints;
    } else {
        awr.conquest_winner = None;
        awr.conquest_cp_remaining = 0;
        awr.conquest_theater_tag.clear();
        let has_more = (t_idx + 1) < war.theater_count();
        awr.phase_step = if has_more && !check_vp_instant_victory(state) {
            WarResolutionStep::ShowingTheaterResult
        } else {
            WarResolutionStep::WarSummary
        };
    }

    // Keep live net VP swing continuously accurate during the War
    state.last_war_vp_swing = (state.vp as i16 - awr.war_start_vp as i16).clamp(-128, 127) as i8;
}

/// Section 7.4: Minimum victory margin required to earn the MAXIMUM possible Spoils of War
/// (top margin bracket on the official 2nd Printing War Display) in regional conflict `(war, t_idx)` for `winner`.
pub fn theater_max_spoils_margin(war: WarCode, t_idx: usize, winner: Faction) -> u8 {
    match (war, t_idx) {
        // WSS: Central Europe (5+), Spain (4+), Queen Anne's War (4+), Jacobite Rebellion (5+)
        (WarCode::Wss, 0) => 5,
        (WarCode::Wss, 1) => 4,
        (WarCode::Wss, 2) => 4,
        (WarCode::Wss, 3) => 5,
        // WAS: Central Europe (3+), King George's War (3+), Carnatic War (4+), The '45 (FR 4+ / BR 3+)
        (WarCode::Was, 0) => 3,
        (WarCode::Was, 1) => 3,
        (WarCode::Was, 2) => 4,
        (WarCode::Was, 3) => if winner == Faction::France { 4 } else { 3 },
        // 7YW: Naval War (5+), India (5+), French & Indian War (5+), Europe (5+)
        (WarCode::SevenYears, 0) => 5,
        (WarCode::SevenYears, 1) => 5,
        (WarCode::SevenYears, 2) => 5,
        (WarCode::SevenYears, 3) => 5,
        // AWI: American Revolution (FR 5+ / BR 4+), India (3+), Antilles War (4+)
        (WarCode::Awi, 0) => if winner == Faction::France { 5 } else { 4 },
        (WarCode::Awi, 1) => 3,
        (WarCode::Awi, 2) => 4,
        _ => u8::MAX,
    }
}

/// Section 7.4 (War Victory Check Phase): Returns `Some(winner)` if one player won EVERY active
/// regional conflict in the just-resolved War with the MAXIMUM possible Spoils of War (top margin bracket).
pub fn check_war_max_spoils_sweep(awr: &ActiveWarResolutionState) -> Option<Faction> {
    let count = awr.war_code.theater_count();
    if count == 0 {
        return None;
    }
    let mut sweep_faction: Option<Faction> = None;
    for t_idx in 0..count {
        let th = awr.theaters.get(t_idx)?;
        if !th.is_used || !th.is_resolved {
            return None;
        }
        let w = th.winner?;
        if let Some(prev) = sweep_faction {
            if prev != w {
                return None;
            }
        } else {
            sweep_faction = Some(w);
        }
        if th.margin < theater_max_spoils_margin(awr.war_code, t_idx, w) {
            return None;
        }
    }
    sweep_faction
}

/// Section 7.3: Immediately removes flags from any flagged Markets in `regions` that are Isolated
/// (per `compute_market_isolated`) after placing a USA Flag or removing a Northern Colonies Fort flag.
/// Returns the names of every Market whose flag was removed.
pub fn sweep_isolated_markets_after_awi(
    state: &mut GameState,
    regions: &[Region],
    data: &GameData,
) -> Vec<String> {
    let mut removed = Vec::new();
    loop {
        let mut newly_removed = Vec::new();
        for &idx in &data.map_space_indices {
            let sd = &data.spaces[idx];
            if sd.category != SpaceCategory::Market || !regions.contains(&sd.region) {
                continue;
            }
            if state.spaces[idx].alignment.to_faction().is_some()
                && compute_market_isolated(state, idx, data)
            {
                newly_removed.push(idx);
            }
        }
        if newly_removed.is_empty() {
            break;
        }
        for idx in newly_removed {
            state.spaces[idx].alignment = Alignment::Neutral;
            state.spaces[idx].huguenot_marker = false;
            state.spaces[idx].conflict_markers = 0;
            state.spaces[idx].conflict_source = None;
            removed.push(data.spaces[idx].name.clone());
        }
    }
    state.recompute_advantage_owners(data);
    removed
}

/// Finalizes War Steps 2-4 once all active theaters are resolved (or sudden death VP occurred).
fn finalize_war_resolution(
    state: &mut GameState,
    awr: ActiveWarResolutionState,
    data: &GameData,
) {
    let war = awr.war_code;
    let sweep_winner = check_war_max_spoils_sweep(&awr);
    state.last_war_vp_swing = (state.vp as i16 - awr.war_start_vp as i16).clamp(-128, 127) as i8;
    state.pending_war = None;
    state.active_war_resolution = None;

    // Section 7.4 (War Victory Check Phase):
    // 1. Maximum-Spoils Sweep across EVERY theater of the War grants Immediate Victory!
    if let Some(winner) = sweep_winner {
        state.winner = Some(winner);
        state.phase = Phase::GameOver;
        return;
    }

    // 2. Standard VP Sudden Death (<= 0 Britain, >= 30 France)
    if check_vp_instant_victory(state) {
        return;
    }

    // War Step 3-4 & Rule 3.8.2: Automatically remove Conflict markers ONLY in regions where they
    // contributed strength during this War (i.e., theaters with `theater_uses_conflict_markers(war, t)`),
    // clear markers, advance turn, and set up the next upcoming War (WAS -> SYW carryover).
    for &idx in &data.map_space_indices {
        let reg = data.spaces[idx].region;
        let contributed_in_war = (0..war.theater_count())
            .any(|t| theater_uses_conflict_markers(war, t) && war_theater_regions(war, t).contains(&reg));
        if contributed_in_war {
            state.spaces[idx].conflict_markers = 0;
            state.spaces[idx].conflict_source = None;
        }
    }
    state.recompute_advantage_owners(data);
    state.byng_marker_owner = None;
    state.tracks_mut(Faction::Britain).bonus_war_tiles_assigned = 0;
    state.tracks_mut(Faction::France).bonus_war_tiles_assigned = 0;

    if state.turn >= 6 {
        finalize_game_winner(state);
    } else {
        state.turn += 1;
        if let Some(next_war) = WarCode::upcoming_for_turn(state.turn) {
            state.setup_upcoming_war(next_war, data);
            if war == WarCode::Was && next_war == WarCode::SevenYears {
                for _ in 0..awr.was_carryover_bonus[0] {
                    state.assign_bonus_war_tile(Faction::Britain, None);
                }
                for _ in 0..awr.was_carryover_bonus[1] {
                    state.assign_bonus_war_tile(Faction::France, None);
                }
            }
        } else {
            state.upcoming_war = None;
        }
        state.phase = Phase::TurnSetup;
    }
}

/// Interactive step 1: begins War Resolution and resolves Theater 1 (index 0).
fn start_interactive_war_resolution(state: &mut GameState, data: &GameData) {
    let Some(mut awr) = init_active_war_resolution(state, data) else {
        state.phase = Phase::TurnSetup;
        return;
    };
    resolve_single_war_theater(state, &mut awr, 0, true, data);
    if check_vp_instant_victory(state) {
        finalize_war_resolution(state, awr, data);
        return;
    }
    state.active_war_resolution = Some(awr);
}

/// Interactive Rule 7.2.1 CP spending step: conquers `space_idx` for 1 CP (empty) or 2 CP (enemy).
fn apply_interactive_conquest_point(
    state: &mut GameState,
    space_idx: usize,
    data: &GameData,
) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::SpendingConquestPoints {
        state.active_war_resolution = Some(awr);
        return Err("Not currently in Conquest Point spending step.".into());
    }
    let Some(winner) = awr.conquest_winner else {
        state.active_war_resolution = Some(awr);
        return Err("No conquest winner set.".into());
    };
    let targets = {
        state.active_war_resolution = Some(awr);
        let t = eligible_conquest_targets(
            state,
            winner,
            state.active_war_resolution.as_ref().unwrap().conquest_cp_remaining,
            &state.active_war_resolution.as_ref().unwrap().conquest_theater_tag,
            data,
        );
        awr = state.active_war_resolution.take().unwrap();
        t
    };
    let Some(&(_, cost)) = targets.iter().find(|&&(idx, _)| idx == space_idx) else {
        let tag_err = awr.conquest_theater_tag.clone();
        state.active_war_resolution = Some(awr);
        return Err(format!(
            "Space {} is not an affordable eligible Conquest target in {}.",
            space_idx, tag_err
        ));
    };

    let own_align = Alignment::from_faction(winner);
    let defender = winner.opponent();
    let opp_align = Alignment::from_faction(defender);
    let sd = &data.spaces[space_idx];
    let t_idx = awr.current_theater_idx;

    // Deduct CP immediately (under Section 7.2.2, CP remains spent even if defender refuses conquest!)
    awr.conquest_cp_remaining = awr.conquest_cp_remaining.saturating_sub(cost);

    // Section 7.2.2: If targeting an enemy-controlled Territory and defender has < 2 refusals this War,
    // pause and prompt the defender to either Cede Territory or Refuse Territory Conquest (3 VP 1st / 5 VP 2nd).
    if sd.sub_category == SpaceSubCategory::Territory
        && state.spaces[space_idx].alignment == opp_align
        && awr.refuse_conquest_used_this_war[defender.idx()] < 2
    {
        let used = awr.refuse_conquest_used_this_war[defender.idx()];
        let vp_cost: i8 = if used == 0 { 3 } else { 5 };
        awr.pending_conquest_refusal = Some(PendingConquestRefusal {
            attacker: winner,
            defender,
            space_idx,
            theater_idx: t_idx,
            cp_spent: cost,
            refusal_vp_cost: vp_cost,
        });
        awr.phase_step = WarResolutionStep::RespondingToConquestRefusal;
        state.active_player = defender;
        state.active_war_resolution = Some(awr);
        return Ok(());
    }

    // Apply immediate conquest effect (Section 7.2.1.1 Forts/Markets/Naval or 7.2.1.2 unflagged/un-refusable Territory)
    let log_entry = if sd.category == SpaceCategory::Naval {
        awr.cp_naval_taken_this_war.push(space_idx);
        let displaced = state.spaces[space_idx].squadron == Some(defender);
        if displaced {
            state.tracks_mut(defender).navy_box_squadrons += 1;
        }
        let from_desc = if state.tracks(winner).navy_box_squadrons > 0 {
            state.tracks_mut(winner).navy_box_squadrons -= 1;
            "from Navy Box".to_string()
        } else {
            let donor = data
                .spaces_by_war_theater
                .get(&awr.conquest_theater_tag)
                .and_then(|list| {
                    list.iter()
                        .copied()
                        .filter(|&other| {
                            other != space_idx
                                && data.spaces[other].category == SpaceCategory::Naval
                                && state.spaces[other].squadron == Some(winner)
                        })
                        .min_by_key(|&other| {
                            data.spaces[other]
                                .adjacent
                                .iter()
                                .filter(|&&nb| {
                                    data.spaces[nb].category == SpaceCategory::Market
                                        && state.spaces[nb].alignment == own_align
                                })
                                .count()
                        })
                });
            if let Some(d_idx) = donor {
                state.spaces[d_idx].squadron = None;
                format!("from {}", data.spaces[d_idx].name)
            } else {
                "from Navy Box".to_string()
            }
        };
        state.spaces[space_idx].squadron = Some(winner);
        state.recompute_advantage_owners(data);
        if displaced {
            format!(
                "{:?} deploys Squadron to {} {} (displacing {:?}, {} CP)",
                winner, sd.name, from_desc, defender, cost
            )
        } else {
            format!(
                "{:?} deploys Squadron to {} {} ({} CP)",
                winner, sd.name, from_desc, cost
            )
        }
    } else if sd.category == SpaceCategory::Market {
        let was_neutral = state.spaces[space_idx].alignment == Alignment::Neutral;
        if was_neutral {
            state.spaces[space_idx].alignment = own_align;
            state.spaces[space_idx].conflict_markers = 0;
            state.spaces[space_idx].conflict_source = None;
            state.recompute_advantage_owners(data);
            format!("{:?} flags Market {} ({} CP)", winner, sd.name, cost)
        } else {
            state.spaces[space_idx].alignment = Alignment::Neutral;
            state.spaces[space_idx].conflict_markers = 0;
            state.spaces[space_idx].conflict_source = None;
            state.recompute_advantage_owners(data);
            format!("{:?} unflags Market {} ({} CP)", winner, sd.name, cost)
        }
    } else if sd.sub_category == SpaceSubCategory::Fort {
        let verb = if state.spaces[space_idx].alignment == own_align && state.spaces[space_idx].fort_damaged {
            "repairs Fort"
        } else if state.spaces[space_idx].alignment == opp_align {
            "seizes Fort"
        } else {
            "builds Fort"
        };
        state.spaces[space_idx].alignment = own_align;
        state.spaces[space_idx].fort_damaged = false;
        state.spaces[space_idx].conflict_markers = 0;
        state.spaces[space_idx].conflict_source = None;
        state.recompute_advantage_owners(data);
        format!("{:?} {} {} ({} CP)", winner, verb, sd.name, cost)
    } else {
        let verb = if state.spaces[space_idx].alignment == opp_align {
            "flips"
        } else {
            "flags"
        };
        state.spaces[space_idx].alignment = own_align;
        state.spaces[space_idx].fort_damaged = false;
        state.spaces[space_idx].conflict_markers = 0;
        state.spaces[space_idx].conflict_source = None;
        state.recompute_advantage_owners(data);
        format!("{:?} {} {} ({} CP)", winner, verb, sd.name, cost)
    };

    if let Some(th) = awr.theaters.get_mut(t_idx) {
        th.cp_spent_log.push(log_entry);
    }

    finalize_or_continue_cp_spending(state, awr, winner, data);
    Ok(())
}

/// Section 7.2.2: Applies the defender's choice (`refuse = true` pays 3 VP on 1st use / 5 VP on 2nd use,
/// keeps defender's Territory, keeps attacker's CP spent, and blocks that Territory from CP conquest for
/// the rest of this War; `refuse = false` cedes the Territory to the attacker).
fn apply_interactive_conquest_refusal(
    state: &mut GameState,
    refuse: bool,
    data: &GameData,
) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::RespondingToConquestRefusal {
        state.active_war_resolution = Some(awr);
        return Err("Not currently responding to a Territory Conquest refusal.".into());
    }
    let Some(req) = awr.pending_conquest_refusal.take() else {
        state.active_war_resolution = Some(awr);
        return Err("No pending Territory Conquest refusal found.".into());
    };

    let sp_name = data
        .spaces
        .get(req.space_idx)
        .map_or("Territory", |s| s.name.as_str());

    if refuse {
        awr.refuse_conquest_used_this_war[req.defender.idx()] =
            awr.refuse_conquest_used_this_war[req.defender.idx()].saturating_add(1);
        if !awr.refused_territories_this_war.contains(&req.space_idx) {
            awr.refused_territories_this_war.push(req.space_idx);
        }
        state.score_vp_for(req.attacker, req.refusal_vp_cost);
        if let Some(th) = awr.theaters.get_mut(req.theater_idx) {
            th.cp_spent_log.push(format!(
                "{:?} REFUSES conquest of {} (pays {} VP to {:?}; {} CP spent, blocked for rest of {})",
                req.defender, sp_name, req.refusal_vp_cost, req.attacker, req.cp_spent, awr.abbreviation
            ));
        }
        if check_vp_instant_victory(state) {
            finalize_war_resolution(state, awr, data);
            return Ok(());
        }
    } else {
        state.spaces[req.space_idx].alignment = Alignment::from_faction(req.attacker);
        state.spaces[req.space_idx].fort_damaged = false;
        state.spaces[req.space_idx].conflict_markers = 0;
        state.spaces[req.space_idx].conflict_source = None;
        state.recompute_advantage_owners(data);
        if let Some(th) = awr.theaters.get_mut(req.theater_idx) {
            th.cp_spent_log.push(format!(
                "{:?} flips {} ({} CP; {:?} ceded)",
                req.attacker, sp_name, req.cp_spent, req.defender
            ));
        }
    }

    state.active_player = req.attacker;
    finalize_or_continue_cp_spending(state, awr, req.attacker, data);
    Ok(())
}

fn finalize_or_continue_cp_spending(
    state: &mut GameState,
    awr: ActiveWarResolutionState,
    winner: Faction,
    data: &GameData,
) {
    let t_idx = awr.current_theater_idx;
    let rem_cp = awr.conquest_cp_remaining;
    let tag = awr.conquest_theater_tag.clone();
    state.active_war_resolution = Some(awr);
    let remaining_targets = eligible_conquest_targets(state, winner, rem_cp, &tag, data);
    let mut awr = state.active_war_resolution.take().unwrap();

    if awr.conquest_cp_remaining == 0 || remaining_targets.is_empty() {
        awr.conquest_winner = None;
        awr.conquest_cp_remaining = 0;
        awr.conquest_theater_tag.clear();
        let has_more = (t_idx + 1) < awr.war_code.theater_count();
        awr.phase_step = if has_more {
            WarResolutionStep::ShowingTheaterResult
        } else {
            WarResolutionStep::WarSummary
        };
    } else {
        awr.phase_step = WarResolutionStep::SpendingConquestPoints;
        state.active_player = winner;
    }

    state.active_war_resolution = Some(awr);
}

/// Finishes spending remaining Conquest Points for the active theater.
fn finish_interactive_conquest_step(state: &mut GameState) -> Result<(), String> {
    let Some(awr) = state.active_war_resolution.as_mut() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::SpendingConquestPoints {
        return Err("Not currently in Conquest Point spending step.".into());
    }
    let t_idx = awr.current_theater_idx;
    awr.conquest_winner = None;
    awr.conquest_cp_remaining = 0;
    awr.conquest_theater_tag.clear();
    let has_more = (t_idx + 1) < awr.war_code.theater_count();
    awr.phase_step = if has_more {
        WarResolutionStep::ShowingTheaterResult
    } else {
        WarResolutionStep::WarSummary
    };
    Ok(())
}

/// Applies an interactive War Tile casualty choice (`Action::SelectWarTileCasualty`) for
/// the affected player (retiring the chosen Squadron to the Navy Box or damaging the chosen Fort),
/// then drains any queued casualties with 0 or 1 remaining eligible target and transitions cleanly
/// to the next step (`SelectingWarTileCasualty`, `SpendingConquestPoints`, `ShowingTheaterResult`, or `WarSummary`).
fn apply_interactive_war_tile_casualty(
    state: &mut GameState,
    space_idx: usize,
    data: &GameData,
) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::SelectingWarTileCasualty || awr.pending_casualties.is_empty() {
        state.active_war_resolution = Some(awr);
        return Err("No pending War Tile casualty choice.".into());
    }

    let cas = awr.pending_casualties[0].clone();
    let targets = eligible_war_tile_casualty_targets(
        state,
        cas.affected_faction,
        awr.war_code,
        cas.theater_idx,
        data,
    );
    let Some(&(_, is_sq)) = targets.iter().find(|&&(idx, _)| idx == space_idx) else {
        state.active_war_resolution = Some(awr);
        return Err(format!("Space {} is not an eligible War Tile casualty target.", space_idx));
    };

    awr.pending_casualties.remove(0);
    let sp_name = data.spaces[space_idx].name.clone();
    let src_tag = if cas.source_faction == Faction::Britain { "BR" } else { "FR" };
    let note = if is_sq {
        state.spaces[space_idx].squadron = None;
        state.tracks_mut(cas.affected_faction).navy_box_squadrons += 1;
        format!(
            "{} {}: {:?} retired Squadron from {}",
            src_tag, cas.source_tile_name, cas.affected_faction, sp_name
        )
    } else {
        state.spaces[space_idx].fort_damaged = true;
        format!(
            "{} {}: {:?} damaged Fort at {}",
            src_tag, cas.source_tile_name, cas.affected_faction, sp_name
        )
    };
    if let Some(th) = awr.theaters.get_mut(cas.theater_idx) {
        th.special_notes.push(note);
    }

    // Drain any subsequent queued casualties that now have 0 or 1 eligible target
    while let Some(next_cas) = awr.pending_casualties.first().cloned() {
        let next_targets = eligible_war_tile_casualty_targets(
            state,
            next_cas.affected_faction,
            awr.war_code,
            next_cas.theater_idx,
            data,
        );
        if next_targets.len() >= 2 {
            awr.phase_step = WarResolutionStep::SelectingWarTileCasualty;
            state.active_player = next_cas.affected_faction;
            state.active_war_resolution = Some(awr);
            return Ok(());
        }
        awr.pending_casualties.remove(0);
        if let Some(&(only_idx, only_is_sq)) = next_targets.first() {
            let only_name = data.spaces[only_idx].name.clone();
            let s_tag = if next_cas.source_faction == Faction::Britain { "BR" } else { "FR" };
            let auto_note = if only_is_sq {
                state.spaces[only_idx].squadron = None;
                state.tracks_mut(next_cas.affected_faction).navy_box_squadrons += 1;
                format!(
                    "{} {}: {:?} retired Squadron from {}",
                    s_tag, next_cas.source_tile_name, next_cas.affected_faction, only_name
                )
            } else {
                state.spaces[only_idx].fort_damaged = true;
                format!(
                    "{} {}: {:?} damaged Fort at {}",
                    s_tag, next_cas.source_tile_name, next_cas.affected_faction, only_name
                )
            };
            if let Some(th) = awr.theaters.get_mut(next_cas.theater_idx) {
                th.special_notes.push(auto_note);
            }
        }
    }

    // All casualties for this theater are resolved -> check Section 7.3 AWI Special Reward first,
    // then enter CP spending if winner earned affordable CP.
    let t_idx = awr.current_theater_idx;
    if awr.pending_awi_reward.is_some() {
        awr.phase_step = WarResolutionStep::SelectingAwiSpecialReward;
        state.active_player = Faction::France;
        state.active_war_resolution = Some(awr);
        return Ok(());
    }
    if let Some(winner) = awr.conquest_winner {
        if awr.conquest_cp_remaining > 0 {
            let cp_targets = eligible_conquest_targets(
                state,
                winner,
                awr.conquest_cp_remaining,
                &awr.conquest_theater_tag,
                data,
            );
            if !cp_targets.is_empty() {
                awr.phase_step = WarResolutionStep::SpendingConquestPoints;
                state.active_player = winner;
                state.active_war_resolution = Some(awr);
                return Ok(());
            }
        }
    }

    awr.conquest_winner = None;
    awr.conquest_cp_remaining = 0;
    awr.conquest_theater_tag.clear();
    let has_more = (t_idx + 1) < awr.war_code.theater_count();
    awr.phase_step = if has_more {
        WarResolutionStep::ShowingTheaterResult
    } else {
        WarResolutionStep::WarSummary
    };
    state.active_war_resolution = Some(awr);
    Ok(())
}

/// Section 7.3: Places a USA Flag (`Alignment::Usa`) on an eligible AWI Territory chosen by France
/// (cannot be refused via Section 7.2.2) and immediately removes flags from newly Isolated Markets.
fn apply_interactive_awi_usa_flag(
    state: &mut GameState,
    space_idx: usize,
    data: &GameData,
) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::SelectingAwiSpecialReward {
        state.active_war_resolution = Some(awr);
        return Err("Not currently selecting AWI Special Reward.".into());
    }
    let Some(mut awi) = awr.pending_awi_reward.take() else {
        state.active_war_resolution = Some(awr);
        return Err("No pending AWI Special Reward.".into());
    };
    let Some(pos) = awi.remaining_usa_territories.iter().position(|&i| i == space_idx) else {
        awr.pending_awi_reward = Some(awi);
        state.active_war_resolution = Some(awr);
        return Err(format!("Space {} is not an eligible AWI USA Flag Territory.", space_idx));
    };
    awi.remaining_usa_territories.remove(pos);

    state.spaces[space_idx].alignment = Alignment::Usa;
    state.spaces[space_idx].fort_damaged = false;
    state.spaces[space_idx].conflict_markers = 0;
    state.spaces[space_idx].conflict_source = None;

    let sp_name = data.spaces[space_idx].name.clone();
    let sweep_regions: &[Region] = if awi.include_usa_reward {
        &[Region::NorthAmerica, Region::Caribbean]
    } else {
        &[Region::NorthAmerica]
    };
    let isolated_removed = sweep_isolated_markets_after_awi(state, sweep_regions, data);

    if let Some(th) = awr.theaters.get_mut(awi.theater_idx) {
        th.special_notes.push(format!(
            "Section 7.3 AWI Reward: France places USA Flag on {}",
            sp_name
        ));
        if !isolated_removed.is_empty() {
            th.special_notes.push(format!(
                "Section 7.3 Isolation Sweep: removed flags from Isolated Markets ({})",
                isolated_removed.join(", ")
            ));
        }
    }

    if awi.remaining_usa_territories.is_empty() && awi.remaining_nc_forts.is_empty() {
        transition_after_awi_reward(state, awr, data);
    } else {
        awr.pending_awi_reward = Some(awi);
        awr.phase_step = WarResolutionStep::SelectingAwiSpecialReward;
        state.active_player = Faction::France;
        state.active_war_resolution = Some(awr);
    }
    Ok(())
}

/// Section 7.3: Removes the flag from a Northern Colonies sub-Region Fort (`Champlain Valley` or
/// `Ohio Forks`) chosen by France and immediately sweeps newly Isolated Markets.
fn apply_interactive_awi_fort_removal(
    state: &mut GameState,
    space_idx: usize,
    data: &GameData,
) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::SelectingAwiSpecialReward {
        state.active_war_resolution = Some(awr);
        return Err("Not currently selecting AWI Special Reward.".into());
    }
    let Some(mut awi) = awr.pending_awi_reward.take() else {
        state.active_war_resolution = Some(awr);
        return Err("No pending AWI Special Reward.".into());
    };
    let Some(pos) = awi.remaining_nc_forts.iter().position(|&i| i == space_idx) else {
        awr.pending_awi_reward = Some(awi);
        state.active_war_resolution = Some(awr);
        return Err(format!("Space {} is not an eligible Northern Colonies Fort.", space_idx));
    };
    awi.remaining_nc_forts.remove(pos);

    state.spaces[space_idx].alignment = Alignment::Neutral;
    state.spaces[space_idx].fort_damaged = false;
    state.spaces[space_idx].conflict_markers = 0;
    state.spaces[space_idx].conflict_source = None;

    let sp_name = data.spaces[space_idx].name.clone();
    let isolated_removed = sweep_isolated_markets_after_awi(
        state,
        &[Region::NorthAmerica, Region::Caribbean],
        data,
    );

    if let Some(th) = awr.theaters.get_mut(awi.theater_idx) {
        th.special_notes.push(format!(
            "Section 7.3 AWI Reward: France removes Fort flag from {}",
            sp_name
        ));
        if !isolated_removed.is_empty() {
            th.special_notes.push(format!(
                "Section 7.3 Isolation Sweep: removed flags from Isolated Markets ({})",
                isolated_removed.join(", ")
            ));
        }
    }

    if awi.remaining_usa_territories.is_empty() && awi.remaining_nc_forts.is_empty() {
        transition_after_awi_reward(state, awr, data);
    } else {
        awr.pending_awi_reward = Some(awi);
        awr.phase_step = WarResolutionStep::SelectingAwiSpecialReward;
        state.active_player = Faction::France;
        state.active_war_resolution = Some(awr);
    }
    Ok(())
}

/// Section 7.3: Finishes France's interactive AWI Special Reward selection.
fn finish_interactive_awi_reward(state: &mut GameState, data: &GameData) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step != WarResolutionStep::SelectingAwiSpecialReward {
        state.active_war_resolution = Some(awr);
        return Err("Not currently selecting AWI Special Reward.".into());
    }
    awr.pending_awi_reward = None;
    transition_after_awi_reward(state, awr, data);
    Ok(())
}

fn transition_after_awi_reward(
    state: &mut GameState,
    mut awr: ActiveWarResolutionState,
    data: &GameData,
) {
    let t_idx = awr.current_theater_idx;
    if let Some(winner) = awr.conquest_winner {
        if awr.conquest_cp_remaining > 0 {
            let tag = awr.conquest_theater_tag.clone();
            let rem_cp = awr.conquest_cp_remaining;
            state.active_war_resolution = Some(awr);
            let cp_targets = eligible_conquest_targets(state, winner, rem_cp, &tag, data);
            awr = state.active_war_resolution.take().unwrap();
            if !cp_targets.is_empty() {
                awr.phase_step = WarResolutionStep::SpendingConquestPoints;
                state.active_player = winner;
                state.active_war_resolution = Some(awr);
                return;
            }
        }
    }
    awr.conquest_winner = None;
    awr.conquest_cp_remaining = 0;
    awr.conquest_theater_tag.clear();
    let has_more = (t_idx + 1) < awr.war_code.theater_count();
    awr.phase_step = if has_more {
        WarResolutionStep::ShowingTheaterResult
    } else {
        WarResolutionStep::WarSummary
    };
    state.active_war_resolution = Some(awr);
}

/// Advances to the next active theater (resolving it immediately) or finishes the War.
fn advance_interactive_war_theater(state: &mut GameState, data: &GameData) -> Result<(), String> {
    let Some(mut awr) = state.active_war_resolution.take() else {
        return Err("No active War Resolution in progress.".into());
    };
    if awr.phase_step == WarResolutionStep::SelectingWarTileCasualty {
        let has_valid = awr.pending_casualties.first().map_or(false, |cas| {
            !eligible_war_tile_casualty_targets(
                state,
                cas.affected_faction,
                awr.war_code,
                cas.theater_idx,
                data,
            )
            .is_empty()
        });
        if has_valid {
            state.active_war_resolution = Some(awr);
            return Err("Select a War Tile casualty before advancing to the next theater.".into());
        }
        awr.pending_casualties.clear();
        let has_more = (awr.current_theater_idx + 1) < awr.war_code.theater_count();
        awr.phase_step = if has_more {
            WarResolutionStep::ShowingTheaterResult
        } else {
            WarResolutionStep::WarSummary
        };
    }
    if awr.phase_step == WarResolutionStep::SelectingAwiSpecialReward {
        state.active_war_resolution = Some(awr);
        return Err("Finish Section 7.3 AWI Special Reward selections before advancing.".into());
    }
    if awr.phase_step == WarResolutionStep::SpendingConquestPoints {
        state.active_war_resolution = Some(awr);
        return Err("Finish spending Conquest Points before advancing to the next theater.".into());
    }
    if awr.phase_step == WarResolutionStep::RespondingToConquestRefusal {
        state.active_war_resolution = Some(awr);
        return Err("Defender must respond to Territory Conquest (Cede or Refuse) before advancing.".into());
    }
    let next_idx = awr.current_theater_idx + 1;
    if awr.phase_step == WarResolutionStep::ShowingTheaterResult
        && next_idx < awr.war_code.theater_count()
    {
        resolve_single_war_theater(state, &mut awr, next_idx, true, data);
        if check_vp_instant_victory(state) {
            finalize_war_resolution(state, awr, data);
            return Ok(());
        }
        state.active_war_resolution = Some(awr);
    } else {
        finalize_war_resolution(state, awr, data);
    }
    Ok(())
}

/// Batch/atomic War Resolution (legacy `Action::ResolveWar` used by unit tests):
/// runs the exact same theater-by-theater engine with automatic CP spending after each theater.
fn apply_war_resolution(state: &mut GameState, data: &GameData) {
    let Some(mut awr) = state
        .active_war_resolution
        .take()
        .or_else(|| init_active_war_resolution(state, data))
    else {
        state.phase = Phase::TurnSetup;
        return;
    };

    let start_idx = if awr.theaters.get(awr.current_theater_idx).map_or(false, |t| t.is_resolved) {
        if let Some(awi) = awr.pending_awi_reward.take() {
            for idx in awi.remaining_usa_territories {
                if state.spaces[idx].alignment != Alignment::France {
                    state.spaces[idx].alignment = Alignment::Usa;
                    state.spaces[idx].conflict_markers = 0;
                    state.spaces[idx].conflict_source = None;
                }
            }
            for idx in awi.remaining_nc_forts {
                if state.spaces[idx].alignment == Alignment::Britain {
                    state.spaces[idx].alignment = Alignment::Neutral;
                    state.spaces[idx].fort_damaged = false;
                    state.spaces[idx].conflict_markers = 0;
                    state.spaces[idx].conflict_source = None;
                }
            }
            let sweep_regions: &[Region] = if awi.include_usa_reward {
                &[Region::NorthAmerica, Region::Caribbean]
            } else {
                &[Region::NorthAmerica]
            };
            let _ = sweep_isolated_markets_after_awi(state, sweep_regions, data);
        }
        if awr.phase_step == WarResolutionStep::SpendingConquestPoints {
            if let Some(winner) = awr.conquest_winner {
                let tag = awr.conquest_theater_tag.clone();
                let log = apply_conquest_points(state, winner, awr.conquest_cp_remaining, &tag, data);
                if let Some(th) = awr.theaters.get_mut(awr.current_theater_idx) {
                    th.cp_spent_log.extend(log);
                }
            }
            awr.conquest_winner = None;
            awr.conquest_cp_remaining = 0;
        }
        awr.current_theater_idx + 1
    } else {
        0
    };

    for t_idx in start_idx..awr.war_code.theater_count() {
        resolve_single_war_theater(state, &mut awr, t_idx, false, data);
        if check_vp_instant_victory(state) {
            finalize_war_resolution(state, awr, data);
            return;
        }
    }

    finalize_war_resolution(state, awr, data);
}

/// Applies a War Tile's special icon effect strictly scoped to spaces in the active
/// regional conflict's `theater_regions`. Returns a human-readable summary if triggered.
fn apply_war_tile_bonus_effect(
    state: &mut GameState,
    faction: Faction,
    effect: WarTileBonusEffect,
    theater_regions: &[Region],
    data: &GameData,
) -> Option<String> {
    let opp = faction.opponent();
    let opp_align = Alignment::from_faction(opp);
    match effect {
        WarTileBonusEffect::None => None,
        WarTileBonusEffect::OpponentDebt1 => {
            let (_, ovf) = state.add_debt(opp, 1, data);
            if ovf > 0 {
                Some(format!(
                    "{:?} Debt clamped at limit → {:?} gains +{} VP (Rule 6.3)",
                    opp, faction, ovf
                ))
            } else {
                Some(format!("{:?} +1 Debt", opp))
            }
        }
        WarTileBonusEffect::DamageFortOrReturnSquadron => {
            // Scoped to the active regional conflict's region(s): return a deployed Squadron or damage an undamaged Fort
            for &idx in &data.map_space_indices {
                let sd = &data.spaces[idx];
                if sd.category == SpaceCategory::Naval
                    && theater_regions.contains(&sd.region)
                    && state.spaces[idx].squadron == Some(opp)
                {
                    state.spaces[idx].squadron = None;
                    state.tracks_mut(opp).navy_box_squadrons += 1;
                    return Some(format!("Returned {:?} Squadron from {}", opp, sd.name));
                }
            }
            for &idx in &data.map_space_indices {
                let sd = &data.spaces[idx];
                if sd.category == SpaceCategory::Fort
                    && sd.sub_category == SpaceSubCategory::Fort
                    && theater_regions.contains(&sd.region)
                    && state.spaces[idx].alignment == opp_align
                    && !state.spaces[idx].fort_damaged
                {
                    state.spaces[idx].fort_damaged = true;
                    return Some(format!("Damaged {:?} Fort at {}", opp, sd.name));
                }
            }
            None
        }
        WarTileBonusEffect::OpponentUnflagSpace => {
            // Scoped to the active regional conflict's region(s): prioritize high-value opponent Political/Market space
            unflag_best_opponent_space(state, opp, theater_regions, None, data)
                .map(|sp_name| format!("Unflagged {:?} {}", opp, sp_name))
        }
    }
}

fn finalize_game_winner(state: &mut GameState) {
    state.phase = Phase::GameOver;
    if state.vp < 15 {
        state.winner = Some(Faction::Britain);
    } else if state.vp > 15 {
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

/// Appends a clear per-Theater revealed-tile + strength + spoils breakdown to the public log.
fn append_resolved_theater_logs(
    entries: &mut Vec<String>,
    war_abbr: &str,
    th: &ResolvedTheaterSummary,
    data: &GameData,
) {
    let fmt_tiles = |ids: &[usize]| -> String {
        ids.iter()
            .filter_map(|&idx| data.war_tiles.get(idx))
            .map(|wt| {
                if wt.strength > 0 {
                    format!("{} (+{})", wt.name, wt.strength)
                } else {
                    format!("{} ({})", wt.name, wt.strength)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let outcome = format_theater_outcome(th);
    entries.push(format!(
        "Theater {} [{}]: Britain {:+} vs France {:+} → {}",
        th.position, th.name, th.britain_total, th.france_total, outcome
    ));
    entries.push(format!(
        "{} {} Tiles — Britain [{}] (Board {:+}) vs France [{}] (Board {:+})",
        war_abbr,
        th.name,
        fmt_tiles(&th.britain_tiles),
        th.britain_board_bonus,
        fmt_tiles(&th.france_tiles),
        th.france_board_bonus
    ));
    for note in &th.special_notes {
        entries.push(format!("  • {}", note));
    }
}

/// Produces strictly sanitized, zero-leakage public Action & Combat Log entries for a single
/// applied `Action` by comparing `before` and `after` game states.
///
/// Hidden information guarantees:
/// - Never logs unrevealed Ministry card titles (only logs `"<Faction> selects 2 hidden Ministry cards"`
///   or `"<Faction> exchanges a hidden Ministry card"`, revealing names ONLY when `is_revealed` flips `true`).
/// - Never logs card names drawn into hands or trimmed (only logs `"<Faction> draws <N> Event cards"`).
/// - Never logs War Tile names/values on placement (only logs `"<Faction> places a hidden War Tile in <Theater>"`,
///   revealing tile names/values ONLY during `ResolveWar`).
pub fn collect_public_action_logs(
    before: &GameState,
    after: &GameState,
    action: &Action,
    data: &GameData,
) -> Vec<String> {
    let mut entries = Vec::new();
    let actor = before.active_player;
    let actor_name = match actor {
        Faction::Britain => "Britain",
        Faction::France => "France",
    };

    match action {
        Action::SetupTurn => {
            entries.push(format!("Turn {} ({:?}) Setup started", after.turn, after.era));
            for f in [Faction::Britain, Faction::France] {
                let fname = match f {
                    Faction::Britain => "Britain",
                    Faction::France => "France",
                };
                entries.push(format!("{} draws 3 Event cards", fname));
                let before_hand = before.hand_cards(f).len();
                let after_hand = after.hand_cards(f).len();
                let trimmed = (before_hand + 3).saturating_sub(after_hand);
                if trimmed > 0 {
                    entries.push(format!(
                        "{} discards {} excess Event card(s) down to 3",
                        fname, trimmed
                    ));
                }
            }
            if !after.global_demand.is_empty() {
                let gd: Vec<String> = after.global_demand.iter().map(|c| format!("{:?}", c)).collect();
                entries.push(format!("Global Demand revealed: {}", gd.join(", ")));
            }
        }
        Action::DiscardEventCard { card_idx } => {
            if let Some(c) = data.event_cards.get(*card_idx) {
                let rem = after.hand_cards(actor).len();
                entries.push(format!(
                    "{} discards {} down to {} card{}",
                    actor_name,
                    c.title,
                    rem,
                    if rem == 1 { "" } else { "s" }
                ));
            }
        }
        Action::SelectMinistry { .. } => {
            let before_cnt = before.tracks(actor).active_ministries.iter().flatten().count();
            let after_cnt = after.tracks(actor).active_ministries.iter().flatten().count();
            if before_cnt < 2 && after_cnt == 2 {
                entries.push(format!("{} selects 2 hidden Ministry cards", actor_name));
            }
        }
        Action::ExchangeMinistry { .. } => {
            entries.push(format!("{} exchanges a hidden Ministry card", actor_name));
        }
        Action::FinishMinistryPhase => {
            entries.push(format!("{} keeps its face-down Ministry cards", actor_name));
        }
        Action::DraftInvestmentTile { tile_idx } => {
            if let Some(t) = data.investment_tiles.get(*tile_idx) {
                entries.push(format!("{} drafts Investment Tile [{}]", actor_name, t.name));
            }
        }
        Action::PlayEventCard { card_idx, pay_tp, .. } => {
            if let Some(c) = data.event_cards.get(*card_idx) {
                let tp_note = if *pay_tp { " (paid 1 TP)" } else { "" };
                let mut event_notes = Vec::new();
                for &idx in &data.map_space_indices {
                    let bs = &before.spaces[idx];
                    let as_ = &after.spaces[idx];
                    let sname = &data.spaces[idx].name;

                    if as_.alignment != bs.alignment {
                        if bs.alignment != Alignment::Neutral && as_.alignment == Alignment::Neutral {
                            event_notes.push(format!("unflagged {}", sname));
                        } else if bs.alignment == Alignment::Neutral && as_.alignment != Alignment::Neutral {
                            event_notes.push(format!("flagged {} ({:?})", sname, as_.alignment));
                        } else {
                            event_notes.push(format!(
                                "shifted {} ({:?} -> {:?})",
                                sname, bs.alignment, as_.alignment
                            ));
                        }
                    }
                    if as_.conflict_markers > bs.conflict_markers {
                        event_notes.push(format!("placed Conflict on {}", sname));
                    } else if as_.conflict_markers < bs.conflict_markers {
                        event_notes.push(format!("removed Conflict on {}", sname));
                    }
                    if !bs.fort_damaged && as_.fort_damaged {
                        event_notes.push(format!("damaged Fort at {}", sname));
                    } else if bs.fort_damaged && !as_.fort_damaged {
                        event_notes.push(format!("repaired Fort at {}", sname));
                    }
                    if bs.squadron != as_.squadron {
                        match (bs.squadron, as_.squadron) {
                            (Some(prev), None) => {
                                event_notes.push(format!("displaced {:?} Squadron at {}", prev, sname));
                            }
                            (Some(prev), Some(next)) => {
                                event_notes.push(format!(
                                    "displaced {:?} Squadron and deployed {:?} Squadron at {}",
                                    prev, next, sname
                                ));
                            }
                            (None, Some(next)) => {
                                event_notes.push(format!("deployed {:?} Squadron to {}", next, sname));
                            }
                            (None, None) => {}
                        }
                    }
                    if !bs.huguenot_marker && as_.huguenot_marker {
                        event_notes.push(format!("placed Huguenots at {}", sname));
                    }
                }

                if before.global_demand.len() == after.global_demand.len() {
                    for (slot_i, (old_c, new_c)) in
                        before.global_demand.iter().zip(after.global_demand.iter()).enumerate()
                    {
                        if old_c != new_c {
                            event_notes.push(format!(
                                "replaced Global Demand Slot {}: {:?} -> {:?}",
                                slot_i + 1,
                                old_c,
                                new_c
                            ));
                        }
                    }
                }
                if after.tracks(actor).unbuilt_squadrons < before.tracks(actor).unbuilt_squadrons {
                    let built = before.tracks(actor).unbuilt_squadrons - after.tracks(actor).unbuilt_squadrons;
                    event_notes.push(if built == 1 {
                        "constructed 1 new Squadron".into()
                    } else {
                        format!("constructed {} new Squadrons", built)
                    });
                }
                if after.ar_squadron_cost_discount > before.ar_squadron_cost_discount {
                    let disc = after.ar_squadron_cost_discount - before.ar_squadron_cost_discount;
                    event_notes.push(format!("-{} MP Squadron discount this AR", disc));
                }
                if after.dip_ap > before.dip_ap {
                    event_notes.push(format!("+{} DP", after.dip_ap - before.dip_ap));
                }
                if after.mil_ap > before.mil_ap {
                    event_notes.push(format!("+{} MP", after.mil_ap - before.mil_ap));
                }
                if after.econ_ap > before.econ_ap {
                    event_notes.push(format!("+{} EP", after.econ_ap - before.econ_ap));
                }
                if after.vp != before.vp {
                    event_notes.push(format!("VP {} -> {}", before.vp, after.vp));
                }
                for f in [Faction::Britain, Faction::France] {
                    let fnm = if f == Faction::Britain { "Britain" } else { "France" };
                    let bd = before.tracks(f).debt;
                    let ad = after.tracks(f).debt;
                    if ad != bd {
                        event_notes.push(format!("{} Debt {} -> {}", fnm, bd, ad));
                    }
                    let bdl = before.tracks(f).debt_limit;
                    let adl = after.tracks(f).debt_limit;
                    if adl != bdl {
                        event_notes.push(format!("{} Debt Limit {} -> {}", fnm, bdl, adl));
                    }
                    let btp = before.tracks(f).treaty_points;
                    let atp = after.tracks(f).treaty_points;
                    // Skip the 1 TP play cost already noted in `tp_note`
                    let expected_btp = if f == actor && *pay_tp { btp.saturating_sub(1) } else { btp };
                    if atp != expected_btp {
                        event_notes.push(format!("{} TP {} -> {}", fnm, expected_btp, atp));
                    }
                }

                if event_notes.is_empty() {
                    entries.push(format!("{} plays {}{}", actor_name, c.title, tp_note));
                } else {
                    entries.push(format!(
                        "{} plays {}{}: {}",
                        actor_name,
                        c.title,
                        tp_note,
                        event_notes.join("; ")
                    ));
                }
            }
        }
        Action::SkipEvent => {
            entries.push(format!("{} skips Event play", actor_name));
        }
        Action::ShiftSpace { space_idx, ap_type } => {
            if let Some(s) = data.spaces.get(*space_idx) {
                let was_non_friendly = before
                    .spaces
                    .get(*space_idx)
                    .map_or(false, |st| is_non_friendly_flag(st.alignment, actor));
                let verb = if was_non_friendly { "unflags" } else { "flags" };
                let bd = compute_shift_cost_breakdown(before, actor, *space_idx, data);
                let short = ap_short(*ap_type);
                let mut modifiers = Vec::new();
                if bd.advantage_discount > 0 {
                    let src = active_advantage_discount_source(before, s.region).unwrap_or("Advantage");
                    modifiers.push(format!("-{} {} via {}", bd.advantage_discount, short, src));
                }
                if bd.multi_region_surcharge > 0 {
                    modifiers.push(format!("+{} {} Multi-Region", bd.multi_region_surcharge, short));
                }
                if !modifiers.is_empty() {
                    entries.push(format!(
                        "{} {} {} ({} {}, {})",
                        actor_name,
                        verb,
                        s.name,
                        bd.total_cost,
                        short,
                        modifiers.join(", ")
                    ));
                } else {
                    entries.push(format!(
                        "{} {} {} ({} {})",
                        actor_name, verb, s.name, bd.total_cost, short
                    ));
                }
            }
        }
        Action::BuildOrRepairFort { space_idx } => {
            if let Some(s) = data.spaces.get(*space_idx) {
                let bst = before.spaces[*space_idx];
                let own_align = Alignment::from_faction(actor);
                let cost = fort_action_cost(before, actor, *space_idx, data).unwrap_or(s.control_cost.max(1));
                let mr_tag = if before.multi_region_surcharge(ApType::Military, s.region) > 0 {
                    ", +1 MP Multi-Region"
                } else {
                    ""
                };
                if bst.alignment == Alignment::Neutral {
                    entries.push(format!(
                        "{} builds Fort at {} ({} MP{})",
                        actor_name, s.name, cost, mr_tag
                    ));
                } else if bst.alignment == own_align {
                    entries.push(format!(
                        "{} repairs friendly Fort at {} ({} MP, Printed - 1{})",
                        actor_name, s.name, cost, mr_tag
                    ));
                } else {
                    entries.push(format!(
                        "{} captures & repairs damaged Fort at {} ({} MP, Printed + 1{})",
                        actor_name, s.name, cost, mr_tag
                    ));
                }
            }
        }
        Action::DeploySquadron {
            space_idx,
            from_space_idx,
        } => {
            if let Some(s) = data.spaces.get(*space_idx) {
                let displaced_opp = before
                    .spaces
                    .get(*space_idx)
                    .and_then(|st| st.squadron)
                    .filter(|&sq| sq != actor);
                let cost = deploy_squadron_total_cost(before, actor, *space_idx, *from_space_idx, data);
                let mr_tag = if before.multi_region_surcharge(ApType::Military, s.region) > 0 {
                    ", +1 MP Multi-Region"
                } else {
                    ""
                };
                match (from_space_idx, displaced_opp) {
                    (None, Some(opp)) => entries.push(format!(
                        "{} deploys Squadron from Navy Box to {}, displacing {:?} Squadron ({} MP, From Navy Box vs Enemy Squadron{})",
                        actor_name, s.name, opp, cost, mr_tag
                    )),
                    (None, None) => entries.push(format!(
                        "{} deploys Squadron from Navy Box to {} ({} MP{})",
                        actor_name, s.name, cost, mr_tag
                    )),
                    (Some(src), Some(opp)) => {
                        let src_name = data.spaces.get(*src).map_or("On-Map", |sp| sp.name.as_str());
                        entries.push(format!(
                            "{} relocates Squadron from {} to {}, displacing {:?} Squadron ({} MP, Relocate On-Map vs Enemy Squadron{})",
                            actor_name, src_name, s.name, opp, cost, mr_tag
                        ));
                    }
                    (Some(src), None) => {
                        let src_name = data.spaces.get(*src).map_or("On-Map", |sp| sp.name.as_str());
                        entries.push(format!(
                            "{} relocates Squadron from {} to {} ({} MP{})",
                            actor_name, src_name, s.name, cost, mr_tag
                        ));
                    }
                }
            }
        }
        Action::ConstructSquadron => {
            entries.push(format!("{} constructs a new Naval Squadron", actor_name));
        }
        Action::RemoveConflict { space_idx, .. } => {
            if let Some(s) = data.spaces.get(*space_idx) {
                if before.multi_region_surcharge(ApType::Military, s.region) > 0 {
                    entries.push(format!(
                        "{} removes Conflict marker at {} (+1 MP Multi-Region)",
                        actor_name, s.name
                    ));
                } else {
                    entries.push(format!("{} removes Conflict marker at {}", actor_name, s.name));
                }
            }
        }
        Action::PickBasicWarTile { .. } => {
            let actor_f = before
                .pending_basic_war_setup
                .as_ref()
                .map_or(before.active_player, |pb| pb.faction);
            let fname = match actor_f {
                Faction::Britain => "Britain",
                Faction::France => "France",
            };
            let theater_num = after
                .pending_basic_war_setup
                .as_ref()
                .map_or(1, |pb| pb.placed_tiles.len());
            entries.push(format!(
                "{} draws a Basic War Tile into Theater {}",
                fname, theater_num
            ));
        }
        Action::ConfirmBasicWarSetup => {}
        Action::BuyBonusWarTile => {
            entries.push(format!("{} draws 1 Bonus War Tile", actor_name));
        }
        Action::PickBonusWarTile { .. } => {
            // Strict Fog of War: never log drawn Bonus War Tile name or strength;
            // theater assignment is logged when PlaceBonusWarTile completes.
        }
        Action::PlaceBonusWarTile {
            theater_idx,
            relocate_theater_idx,
            ..
        } => {
            let p_actor = before
                .pending_bonus_war_tile
                .as_ref()
                .map_or(actor, |p| p.faction);
            let p_name = match p_actor {
                Faction::Britain => "Britain",
                Faction::France => "France",
            };
            if let Some(uw) = &after.upcoming_war {
                let tname = uw
                    .theaters
                    .get(*theater_idx)
                    .map_or("War Theater", |t| t.name.as_str());
                if let Some(dest) = relocate_theater_idx {
                    let dname = uw
                        .theaters
                        .get(*dest)
                        .map_or("War Theater", |t| t.name.as_str());
                    entries.push(format!(
                        "{} assigns 1 Bonus War Tile to Theater {} ({}) (relocating 1 Bonus War Tile to Theater {} ({}))",
                        p_name,
                        theater_idx + 1,
                        tname,
                        dest + 1,
                        dname
                    ));
                } else {
                    entries.push(format!(
                        "{} assigns 1 Bonus War Tile to Theater {} ({})",
                        p_name,
                        theater_idx + 1,
                        tname
                    ));
                }
            }
        }
        Action::SelectOpponentBonusWarTileToRemove { theater_idx, .. } => {
            if let Some(rem) = &before.pending_opponent_war_tile_removal {
                let chooser = match rem.choosing_faction {
                    Faction::Britain => "Britain",
                    Faction::France => "France",
                };
                let opp = match rem.opponent_faction {
                    Faction::Britain => "Britain",
                    Faction::France => "France",
                };
                let th_name = before
                    .upcoming_war
                    .as_ref()
                    .and_then(|uw| uw.theaters.get(*theater_idx))
                    .map_or("War Theater", |t| t.name.as_str());
                entries.push(format!(
                    "{} ({}) removes a hidden {} Bonus War Tile from {} (returned to pool)",
                    chooser, rem.source_name, opp, th_name
                ));
            }
        }
        Action::ReduceDebt { ap_type } => {
            entries.push(format!("{} reduces Debt by 1 ({:?})", actor_name, ap_type));
        }
        Action::TakeDebtForAp { ap_type } => {
            let gained = match ap_type {
                ApType::Diplomacy => after.dip_ap.saturating_sub(before.dip_ap),
                ApType::Military => after.mil_ap.saturating_sub(before.mil_ap),
                ApType::Economic => after.econ_ap.saturating_sub(before.econ_ap),
            };
            entries.push(format!(
                "{} takes +1 Debt for +{} {:?} AP",
                actor_name,
                gained.max(1),
                ap_type
            ));
        }
        Action::SpendTreatyPointForAp { ap_type } => {
            entries.push(format!("{} spends 1 TP for +1 {:?} AP", actor_name, ap_type));
        }
        Action::ActivateAdvantage { advantage_idx } => {
            if let Some(a) = data.advantages.get(*advantage_idx) {
                let mut detail_parts = Vec::new();
                if let Some(s_idx) = data.map_space_indices.iter().copied().find(|&idx| {
                    after.spaces[idx].conflict_markers > before.spaces[idx].conflict_markers
                }) {
                    detail_parts.push(format!("places Conflict on {}", data.spaces[s_idx].name));
                }
                if let Some(s_idx) = data.map_space_indices.iter().copied().find(|&idx| {
                    before.spaces[idx].alignment != Alignment::Neutral
                        && after.spaces[idx].alignment == Alignment::Neutral
                }) {
                    detail_parts.push(format!("unflags {}", data.spaces[s_idx].name));
                }
                if let Some(s_idx) = data.map_space_indices.iter().copied().find(|&idx| {
                    before.spaces[idx].squadron.is_some() && after.spaces[idx].squadron.is_none()
                }) {
                    detail_parts.push(format!(
                        "returns opposing Squadron from {} to Navy Box",
                        data.spaces[s_idx].name
                    ));
                }
                if after.tracks(actor).unbuilt_squadrons < before.tracks(actor).unbuilt_squadrons {
                    detail_parts.push("constructs 1 new Squadron".into());
                }
                if after.ar_india_unflag_discount > before.ar_india_unflag_discount {
                    detail_parts.push("-1 EP to unflag in India".into());
                }
                if after.ar_caribbean_unflag_discount > before.ar_caribbean_unflag_discount {
                    detail_parts.push("-1 EP to unflag in Caribbean".into());
                }
                if after.ar_na_unflag_discount > before.ar_na_unflag_discount {
                    detail_parts.push("-1 EP to unflag in North America".into());
                }
                let debt_red = before.tracks(actor).debt.saturating_sub(after.tracks(actor).debt);
                if debt_red > 0 {
                    detail_parts.push(format!("reduces Debt by {}", debt_red));
                }
                if detail_parts.is_empty() {
                    entries.push(format!("{} activates {}", actor_name, a.name));
                } else {
                    entries.push(format!(
                        "{} activates {} ({})",
                        actor_name,
                        a.name,
                        detail_parts.join("; ")
                    ));
                }
            }
        }
        Action::ActivateMinistry { slot_idx } => {
            if let Some(slot) = before.tracks(actor).active_ministries.get(*slot_idx).and_then(|s| *s) {
                if let Some(mdef) = data.ministry_cards.get(slot.ministry_idx) {
                    let mut parts = Vec::new();
                    let dl_before = before.tracks(actor).debt_limit;
                    let dl_after = after.tracks(actor).debt_limit;
                    if dl_after > dl_before {
                        parts.push(format!("Debt Limit +{} ({} -> {})", dl_after - dl_before, dl_before, dl_after));
                    }
                    let dp_gain = after.dip_ap.saturating_sub(before.dip_ap);
                    let mp_gain = after.mil_ap.saturating_sub(before.mil_ap);
                    let ep_gain = after.econ_ap.saturating_sub(before.econ_ap);
                    if dp_gain > 0 { parts.push(format!("+{} DP", dp_gain)); }
                    if mp_gain > 0 { parts.push(format!("+{} MP", mp_gain)); }
                    if ep_gain > 0 { parts.push(format!("+{} EP", ep_gain)); }
                    let mp_paid = before.mil_ap.saturating_sub(after.mil_ap);
                    if mp_paid > 0 { parts.push(format!("paid {} MP", mp_paid)); }
                    if after.vp != before.vp {
                        let swing = (after.vp as i16 - before.vp as i16).abs();
                        parts.push(format!("+{} VP (VP now {})", swing, after.vp));
                    }
                    let tp_gain = after.tracks(actor).treaty_points.saturating_sub(before.tracks(actor).treaty_points);
                    if tp_gain > 0 { parts.push(format!("discarded 1 Event -> +{} TP", tp_gain)); }
                    if mdef.id == "M-5" { parts.push("drew 1 Event & discarded 1 Event".into()); }
                    if after.ar_ch_williams_discount && !before.ar_ch_williams_discount {
                        parts.push("-1 DP to unflag FR in Prussia/German States/Russia this AR".into());
                    }
                    if let Some(comm) = after.turn_townshend_commodity {
                        if before.turn_townshend_commodity.is_none() {
                            parts.push(format!("marked Global Demand {:?} (-1 EP unflag this turn)", comm));
                        }
                    }
                    if let Some(t_idx) = data.map_space_indices.iter().copied().find(|&idx| {
                        after.spaces[idx].huguenot_marker && !before.spaces[idx].huguenot_marker
                    }) {
                        parts.push(format!("placed Huguenots marker on {}", data.spaces[t_idx].name));
                    }
                    let suffix = if parts.is_empty() { String::new() } else { format!(" -> {}", parts.join("; ")) };
                    entries.push(format!("{} activates Ministry [{}]{}", actor_name, mdef.title, suffix));
                }
            }
        }
        Action::EndActionRound => {
            entries.push(format!("{} ends Action Round {}", actor_name, before.action_round));
        }
        Action::ResolveScoring => {
            let summary = preview_end_of_turn_scoring(before, data);
            entries.push(format!(
                "Peace Turn {} ({:?}) Scoring (Rule 4.1.12):",
                summary.turn, summary.era
            ));
            for ra in &summary.regional_awards {
                entries.push(format!(
                    "  [Region] {} ({}): BR {} vs FR {} → {}",
                    ra.region_name, ra.award_name, ra.britain_count, ra.france_count, ra.outcome_text
                ));
            }
            entries.push(format!(
                "  [Prestige] {}: {}",
                if summary.prestige.usa_included {
                    "Europe + USA"
                } else {
                    "Europe"
                },
                summary.prestige.outcome_text
            ));
            for gd in &summary.global_demand {
                entries.push(format!(
                    "  [Global Demand #{}] {}: {}",
                    gd.slot_number, gd.commodity_name, gd.outcome_text
                ));
            }
            for note in &summary.post_scoring_notes {
                entries.push(format!("  • {}", note));
            }
            entries.push(format!(
                "Turn {} Scoring complete — VP: {} → {} ({:+})",
                summary.turn, summary.vp_before, after.vp, after.vp - summary.vp_before
            ));
        }
        Action::ResolveWar => {
            // During War Resolution, all allocated War Tiles are now legally revealed!
            if let Some(uw) = &before.upcoming_war {
                entries.push(format!("War Resolution: {} ({})", uw.full_name, uw.abbreviation));
                for (t_idx, th) in uw.theaters.iter().enumerate() {
                    if !th.is_used {
                        continue;
                    }
                    let fmt_tiles = |ids: &[usize]| -> String {
                        ids.iter()
                            .filter_map(|&idx| data.war_tiles.get(idx))
                            .map(|wt| {
                                if wt.strength > 0 {
                                    format!("{} (+{})", wt.name, wt.strength)
                                } else {
                                    format!("{} ({})", wt.name, wt.strength)
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    let theater_tags = uw.war_code.theater_tags();
                    let tag = theater_tags.get(t_idx).map(String::as_str).unwrap_or("");
                    let (br_b, fr_b) = compute_theater_bonus_strength(before, uw.war_code, t_idx, tag, data);
                    let br_t: i16 = th.britain_tiles.iter().filter_map(|&i| data.war_tiles.get(i)).map(|w| w.strength as i16).sum();
                    let fr_t: i16 = th.france_tiles.iter().filter_map(|&i| data.war_tiles.get(i)).map(|w| w.strength as i16).sum();
                    entries.push(format!(
                        "Theater {} [{}]: Britain {:+} [{}] vs France {:+} [{}]",
                        th.position,
                        th.name,
                        br_b + br_t,
                        fmt_tiles(&th.britain_tiles),
                        fr_b + fr_t,
                        fmt_tiles(&th.france_tiles)
                    ));
                }
                let net_swing = after.vp as i16 - before.vp as i16;
                entries.push(format!(
                    "{} complete — VP: {} → {} ({:+})",
                    uw.abbreviation, before.vp, after.vp, net_swing
                ));
            }
        }
        Action::ResolveNextWarTheater => {
            if let Some(awr) = &after.active_war_resolution {
                entries.push(format!(
                    "War Resolution: {} ({}) — Start VP: {}",
                    awr.full_name, awr.abbreviation, awr.war_start_vp
                ));
                if let Some(th) = awr.theaters.get(awr.current_theater_idx) {
                    append_resolved_theater_logs(&mut entries, &awr.abbreviation, th, data);
                }
            } else if let Some(uw) = &before.upcoming_war {
                let net_swing = after.vp as i16 - before.vp as i16;
                entries.push(format!(
                    "{} complete — VP: {} → {} ({:+})",
                    uw.abbreviation, before.vp, after.vp, net_swing
                ));
            }
        }
        Action::SpendWarConquestPoint { space_idx } => {
            let sp_name = data
                .spaces
                .get(*space_idx)
                .map_or("Territory", |s| s.name.as_str());
            if let Some(bawr) = &before.active_war_resolution {
                let winner = bawr.conquest_winner.unwrap_or(before.active_player);
                let theater_name = bawr
                    .theaters
                    .get(bawr.current_theater_idx)
                    .map_or("", |t| t.name.as_str());
                let cost = bawr
                    .conquest_cp_remaining
                    .saturating_sub(
                        after
                            .active_war_resolution
                            .as_ref()
                            .map_or(0, |a| a.conquest_cp_remaining),
                    )
                    .max(1);
                let awaiting_refusal = after
                    .active_war_resolution
                    .as_ref()
                    .map_or(false, |a| a.phase_step == WarResolutionStep::RespondingToConquestRefusal);
                if awaiting_refusal {
                    entries.push(format!(
                        "{:?} spends {} CP in {} to target {} (awaiting {:?} Section 7.2.2 defense)",
                        winner, cost, theater_name, sp_name, winner.opponent()
                    ));
                } else {
                    let opp_align = Alignment::from_faction(winner.opponent());
                    let verb = if data.spaces.get(*space_idx).map_or(false, |s| s.category == SpaceCategory::Naval) {
                        "deploys Squadron to"
                    } else if data.spaces.get(*space_idx).map_or(false, |s| s.category == SpaceCategory::Market) {
                        if before.spaces.get(*space_idx).map_or(false, |s| s.alignment == Alignment::Neutral) {
                            "flags Market"
                        } else {
                            "unflags Market"
                        }
                    } else if before.spaces.get(*space_idx).map_or(false, |s| s.alignment == opp_align) {
                        "flips"
                    } else {
                        "flags"
                    };
                    entries.push(format!(
                        "{:?} spends {} CP in {}: {} {}",
                        winner, cost, theater_name, verb, sp_name
                    ));
                }
            }
        }
        Action::RespondToConquestRefusal { refuse } => {
            if let Some(bawr) = &before.active_war_resolution {
                if let Some(req) = &bawr.pending_conquest_refusal {
                    let sp_name = data
                        .spaces
                        .get(req.space_idx)
                        .map_or("Territory", |s| s.name.as_str());
                    if *refuse {
                        entries.push(format!(
                            "Section 7.2.2: {:?} REFUSES conquest of {} (pays {} VP to {:?}; {} CP spent, blocked for rest of {})",
                            req.defender, sp_name, req.refusal_vp_cost, req.attacker, req.cp_spent, bawr.abbreviation
                        ));
                    } else {
                        entries.push(format!(
                            "{:?} cedes {} to {:?} ({} CP)",
                            req.defender, sp_name, req.attacker, req.cp_spent
                        ));
                    }
                }
            }
        }
        Action::FinishWarConquest => {
            if let Some(bawr) = &before.active_war_resolution {
                let winner = bawr.conquest_winner.unwrap_or(before.active_player);
                if bawr.conquest_cp_remaining > 0 {
                    entries.push(format!(
                        "{:?} finishes Conquest Point spending ({} CP unused)",
                        winner, bawr.conquest_cp_remaining
                    ));
                }
            }
        }
        Action::SelectWarTileCasualty { space_idx } => {
            let sp_name = data
                .spaces
                .get(*space_idx)
                .map_or("Space", |s| s.name.as_str());
            if let Some(bawr) = &before.active_war_resolution {
                if let Some(cas) = bawr.pending_casualties.first() {
                    let is_sq = data
                        .spaces
                        .get(*space_idx)
                        .map_or(false, |s| s.category == SpaceCategory::Naval);
                    let verb = if is_sq {
                        "retires Squadron from"
                    } else {
                        "damages Fort at"
                    };
                    entries.push(format!(
                        "{:?} {} {} (from {:?} War Tile [{}])",
                        cas.affected_faction, verb, sp_name, cas.source_faction, cas.source_tile_name
                    ));
                }
            }
        }
        Action::ApplyAwiUsaFlag { space_idx } => {
            let sp_name = data
                .spaces
                .get(*space_idx)
                .map_or("Territory", |s| s.name.as_str());
            entries.push(format!(
                "Section 7.3 AWI Reward: France places USA Flag on {}",
                sp_name
            ));
            for &idx in &data.map_space_indices {
                if data.spaces[idx].category == SpaceCategory::Market
                    && before.spaces[idx].alignment != Alignment::Neutral
                    && after.spaces[idx].alignment == Alignment::Neutral
                {
                    entries.push(format!(
                        "Section 7.3 Isolation Sweep: {} flag removed (Isolated Market)",
                        data.spaces[idx].name
                    ));
                }
            }
        }
        Action::RemoveAwiFortFlag { space_idx } => {
            let sp_name = data
                .spaces
                .get(*space_idx)
                .map_or("Fort", |s| s.name.as_str());
            entries.push(format!(
                "Section 7.3 AWI Reward: France removes Fort flag from {}",
                sp_name
            ));
            for &idx in &data.map_space_indices {
                if data.spaces[idx].category == SpaceCategory::Market
                    && before.spaces[idx].alignment != Alignment::Neutral
                    && after.spaces[idx].alignment == Alignment::Neutral
                {
                    entries.push(format!(
                        "Section 7.3 Isolation Sweep: {} flag removed (Isolated Market)",
                        data.spaces[idx].name
                    ));
                }
            }
        }
        Action::FinishAwiSpecialReward => {
            entries.push("Section 7.3 AWI Reward: France finishes USA / Canada Special Reward".to_string());
        }
        Action::AdvanceWarTheater => {
            if let Some(awr) = &after.active_war_resolution {
                // Advanced to and resolved the next theater
                let before_idx = before
                    .active_war_resolution
                    .as_ref()
                    .map_or(usize::MAX, |b| b.current_theater_idx);
                if awr.current_theater_idx != before_idx {
                    if let Some(th) = awr.theaters.get(awr.current_theater_idx) {
                        append_resolved_theater_logs(&mut entries, &awr.abbreviation, th, data);
                    }
                }
            } else if let Some(bawr) = &before.active_war_resolution {
                // Finished the final theater & closed the War!
                let net_swing = after.vp as i16 - bawr.war_start_vp as i16;
                entries.push(format!(
                    "{} complete — VP: {} → {} ({:+})",
                    bawr.abbreviation, bawr.war_start_vp, after.vp, net_swing
                ));
                if let Some(sweep_winner) = check_war_max_spoils_sweep(bawr) {
                    entries.push(format!(
                        "Section 7.4 War Victory Check: {:?} swept EVERY theater of {} at Maximum Spoils — IMMEDIATE VICTORY!",
                        sweep_winner, bawr.abbreviation
                    ));
                }
            }
        }
    }

    // Rule 6.3: Surface any Debt Limit overflow or Debt Limit push-down VP transfers in the Action Log
    for note in &after.last_debt_notes {
        entries.push(note.clone());
    }

    // Detect any hidden War Tiles newly placed or removed in a theater (from Event/Effect actions)
    if !matches!(
        action,
        Action::PlaceBonusWarTile { .. }
            | Action::PickBasicWarTile { .. }
            | Action::ConfirmBasicWarSetup
            | Action::SelectOpponentBonusWarTileToRemove { .. }
    ) {
        if let (Some(buw), Some(auw)) = (&before.upcoming_war, &after.upcoming_war) {
            if buw.war_code == auw.war_code {
                for i in 0..4 {
                    if !auw.theaters[i].is_used {
                        continue;
                    }
                    let br_delta = auw.theaters[i]
                        .britain_tile_count
                        .saturating_sub(buw.theaters[i].britain_tile_count);
                    for _ in 0..br_delta {
                        entries.push(format!(
                            "Britain places a hidden War Tile in {}",
                            auw.theaters[i].name
                        ));
                    }
                    let fr_delta = auw.theaters[i]
                        .france_tile_count
                        .saturating_sub(buw.theaters[i].france_tile_count);
                    for _ in 0..fr_delta {
                        entries.push(format!(
                            "France places a hidden War Tile in {}",
                            auw.theaters[i].name
                        ));
                    }
                    let br_rem = buw.theaters[i]
                        .britain_tile_count
                        .saturating_sub(auw.theaters[i].britain_tile_count);
                    for _ in 0..br_rem {
                        entries.push(format!(
                            "Britain loses a hidden Bonus War Tile from {} (returned to pool)",
                            auw.theaters[i].name
                        ));
                    }
                    let fr_rem = buw.theaters[i]
                        .france_tile_count
                        .saturating_sub(auw.theaters[i].france_tile_count);
                    for _ in 0..fr_rem {
                        entries.push(format!(
                            "France loses a hidden Bonus War Tile from {} (returned to pool)",
                            auw.theaters[i].name
                        ));
                    }
                }
            }
        }
    }

    // Detect any Ministry card newly flipped face-up (`is_revealed: false -> true`) and announce its revealed title!
    for f in [Faction::Britain, Faction::France] {
        let fname = match f {
            Faction::Britain => "Britain",
            Faction::France => "France",
        };
        let b_slots = before.tracks(f).active_ministries;
        let a_slots = after.tracks(f).active_ministries;
        for slot_i in 0..2 {
            if let Some(a_slot) = a_slots[slot_i] {
                let was_revealed = b_slots[slot_i].map_or(false, |bs| {
                    bs.ministry_idx == a_slot.ministry_idx && bs.is_revealed
                });
                if a_slot.is_revealed && !was_revealed {
                    if let Some(mdef) = data.ministry_cards.get(a_slot.ministry_idx) {
                        entries.push(format!("{} reveals Ministry [{}]", fname, mdef.title));
                    }
                }
            }
        }
    }

    // Rule 5.3.2: Log any unused Minor AP remainder discarded after a single Minor expenditure
    if after.last_discarded_minor_ap > 0 {
        let mshort = after.last_discarded_minor_ap_type.map_or("AP", ap_short);
        entries.push(format!(
            "{}: Rule 5.3.2 discarded {} unspent Minor {} remainder",
            actor_name, after.last_discarded_minor_ap, mshort
        ));
    }

    entries
}

/// One itemized step inside an Action Round's AP Accounting Ledger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApAuditStep {
    pub step_no: u32,
    pub action_label: String,
    pub cost_breakdown: String,
    pub delta_dip: i8,
    pub delta_mil: i8,
    pub delta_econ: i8,
    pub rem_dip: u8,
    pub rem_mil: u8,
    pub rem_econ: u8,
}

/// Complete AP Accounting Ledger for a single Action Round (Tile base AP + Event/Ministry/TP modifiers,
/// every action taken with exact Protection/Isolation/Conflict cost breakdown, and running balance).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApAuditRound {
    pub turn: u8,
    pub action_round: u8,
    pub faction: Faction,
    pub tile_summary: String,
    pub accrued_summary: String,
    pub start_dip: u8,
    pub start_mil: u8,
    pub start_econ: u8,
    pub steps: Vec<ApAuditStep>,
}

fn ap_short(ap: ApType) -> &'static str {
    match ap {
        ApType::Diplomacy => "DP",
        ApType::Military => "MP",
        ApType::Economic => "EP",
    }
}

/// Records an Action Round AP ledger entry comparing `before` and `after` states.
/// Strictly uses publicly observable information (no unrevealed Ministry or War Tile leakage).
pub fn record_ap_audit_action(
    rounds: &mut Vec<ApAuditRound>,
    before: &GameState,
    after: &GameState,
    action: &Action,
    data: &GameData,
) {
    let actor = before.active_player;
    let delta_dip = (after.dip_ap as i16 - before.dip_ap as i16).clamp(-128, 127) as i8;
    let delta_mil = (after.mil_ap as i16 - before.mil_ap as i16).clamp(-128, 127) as i8;
    let delta_econ = (after.econ_ap as i16 - before.econ_ap as i16).clamp(-128, 127) as i8;

    match action {
        Action::DraftInvestmentTile { tile_idx } => {
            let Some(tdef) = data.investment_tiles.get(*tile_idx) else {
                return;
            };
            let mut accrued_parts = vec![format!(
                "Major: {} {} | Minor (Single): {} {}",
                after.major_ap_remaining,
                after.major_ap_type.map_or("AP", ap_short),
                after.minor_ap_remaining,
                after.minor_ap_type.map_or("AP", ap_short),
            )];
            let extra_ep = after.econ_ap.saturating_sub(tdef.economic_ap);
            if extra_ep > 0 {
                accrued_parts.push(format!("Ministry M-24 (+{} EP)", extra_ep));
            }
            if tdef.allows_military_upgrade {
                accrued_parts.push("Free Mil Upgrade Icon".into());
            }
            if tdef.major_event {
                accrued_parts.push("Event Icon".into());
            }
            let accrued_summary = format!(
                "{} => Start: {} DP / {} MP / {} EP",
                accrued_parts.join(" + "),
                after.dip_ap,
                after.mil_ap,
                after.econ_ap
            );
            rounds.push(ApAuditRound {
                turn: before.turn,
                action_round: before.action_round,
                faction: actor,
                tile_summary: tdef.name.clone(),
                accrued_summary,
                start_dip: after.dip_ap,
                start_mil: after.mil_ap,
                start_econ: after.econ_ap,
                steps: vec![ApAuditStep {
                    step_no: 1,
                    action_label: format!("Draft Tile [{}]", tdef.name),
                    cost_breakdown: format!(
                        "+{} DP, +{} MP, +{} EP accrued",
                        after.dip_ap, after.mil_ap, after.econ_ap
                    ),
                    delta_dip: after.dip_ap as i8,
                    delta_mil: after.mil_ap as i8,
                    delta_econ: after.econ_ap as i8,
                    rem_dip: after.dip_ap,
                    rem_mil: after.mil_ap,
                    rem_econ: after.econ_ap,
                }],
            });
            return;
        }
        Action::SetupTurn
        | Action::PickBasicWarTile { .. }
        | Action::ConfirmBasicWarSetup
        | Action::PickBonusWarTile { .. }
        | Action::SelectOpponentBonusWarTileToRemove { .. }
        | Action::DiscardEventCard { .. }
        | Action::SelectMinistry { .. }
        | Action::ExchangeMinistry { .. }
        | Action::FinishMinistryPhase
        | Action::ResolveScoring
        | Action::ResolveWar
        | Action::ResolveNextWarTheater
        | Action::SpendWarConquestPoint { .. }
        | Action::RespondToConquestRefusal { .. }
        | Action::FinishWarConquest
        | Action::SelectWarTileCasualty { .. }
        | Action::ApplyAwiUsaFlag { .. }
        | Action::RemoveAwiFortFlag { .. }
        | Action::FinishAwiSpecialReward
        | Action::AdvanceWarTheater => return,
        _ => {}
    }

    let Some(round) = rounds.last_mut() else {
        return;
    };
    if round.turn != before.turn || round.action_round != before.action_round || round.faction != actor {
        return;
    }

/// Summarizes every resolved board-space mutation between `before` and `after`
/// (Conflict markers placed/removed, spaces flagged/unflagged/shifted, Forts built/damaged/repaired,
/// Squadrons deployed/displaced/retired, and Huguenots markers placed) for the AI AP Audit Ledger.
fn describe_resolved_board_targets(
    before: &GameState,
    after: &GameState,
    data: &GameData,
) -> Vec<String> {
    let mut out = Vec::new();
    for &idx in &data.map_space_indices {
        let bs = &before.spaces[idx];
        let as_ = &after.spaces[idx];
        let sd = &data.spaces[idx];
        let sname = sd.name.as_str();

        if as_.alignment != bs.alignment {
            if bs.alignment != Alignment::Neutral && as_.alignment == Alignment::Neutral {
                out.push(format!("Unflagged {}", sname));
            } else if bs.alignment == Alignment::Neutral && as_.alignment != Alignment::Neutral {
                if sd.category == SpaceCategory::Fort {
                    out.push(format!("Built Fort at {} ({:?})", sname, as_.alignment));
                } else {
                    out.push(format!("Flagged {} ({:?})", sname, as_.alignment));
                }
            } else {
                out.push(format!(
                    "Shifted {} ({:?} → {:?})",
                    sname, bs.alignment, as_.alignment
                ));
            }
        }
        if as_.conflict_markers > bs.conflict_markers {
            out.push(format!("Placed Conflict Marker at {}", sname));
        } else if as_.conflict_markers < bs.conflict_markers {
            out.push(format!("Removed Conflict Marker at {}", sname));
        }
        if !bs.fort_damaged && as_.fort_damaged {
            out.push(format!("Damaged Fort at {}", sname));
        } else if bs.fort_damaged && !as_.fort_damaged {
            out.push(format!("Repaired Fort at {}", sname));
        }
        if bs.squadron != as_.squadron {
            match (bs.squadron, as_.squadron) {
                (Some(prev), None) => {
                    out.push(format!("Retired {:?} Squadron from {}", prev, sname));
                }
                (None, Some(next)) => {
                    out.push(format!("Deployed {:?} Squadron to {}", next, sname));
                }
                (Some(prev), Some(next)) => {
                    out.push(format!(
                        "Displaced {:?} Squadron & Deployed {:?} Squadron at {}",
                        prev, next, sname
                    ));
                }
                (None, None) => {}
            }
        }
        if !bs.huguenot_marker && as_.huguenot_marker {
            out.push(format!("Placed Huguenots at {}", sname));
        }
    }
    out
}

    let step_no = (round.steps.len() as u32) + 1;
    let (action_label, cost_breakdown) = match action {
        Action::PlayEventCard { card_idx, pay_tp, .. } => {
            let title = data
                .event_cards
                .get(*card_idx)
                .map_or("Event", |c| c.title.as_str());
            let mut notes = Vec::new();
            if *pay_tp {
                notes.push("Paid 1 TP".into());
            } else {
                notes.push("Free via Tile/Ministry".into());
            }

            let board_targets = describe_resolved_board_targets(before, after, data);
            let mut effect_notes = board_targets.clone();

            if before.global_demand.len() == after.global_demand.len() {
                for (slot_i, (old_c, new_c)) in
                    before.global_demand.iter().zip(after.global_demand.iter()).enumerate()
                {
                    if old_c != new_c {
                        effect_notes.push(format!(
                            "Replaced Global Demand Slot {}: {:?} → {:?}",
                            slot_i + 1,
                            old_c,
                            new_c
                        ));
                    }
                }
            }
            if after.tracks(actor).unbuilt_squadrons < before.tracks(actor).unbuilt_squadrons {
                let built = before.tracks(actor).unbuilt_squadrons - after.tracks(actor).unbuilt_squadrons;
                effect_notes.push(if built == 1 {
                    "Constructed 1 Squadron".into()
                } else {
                    format!("Constructed {} Squadrons", built)
                });
            }
            if after.ar_squadron_cost_discount > before.ar_squadron_cost_discount {
                let disc = after.ar_squadron_cost_discount - before.ar_squadron_cost_discount;
                effect_notes.push(format!("-{} MP Squadron discount this AR", disc));
            }
            if after.pending_bonus_war_tile.is_some() && before.pending_bonus_war_tile.is_none() {
                effect_notes.push("Drew Hidden Bonus War Tile".into());
            }
            if after.vp != before.vp {
                effect_notes.push(format!("VP {} → {}", before.vp, after.vp));
            }
            for f in [Faction::Britain, Faction::France] {
                let fnm = if f == Faction::Britain { "Britain" } else { "France" };
                let bd = before.tracks(f).debt;
                let ad = after.tracks(f).debt;
                if ad != bd {
                    effect_notes.push(format!("{} Debt {} → {}", fnm, bd, ad));
                }
                let bdl = before.tracks(f).debt_limit;
                let adl = after.tracks(f).debt_limit;
                if adl != bdl {
                    effect_notes.push(format!("{} Debt Limit {} → {}", fnm, bdl, adl));
                }
                let btp = before.tracks(f).treaty_points;
                let atp = after.tracks(f).treaty_points;
                let expected_btp = if f == actor && *pay_tp { btp.saturating_sub(1) } else { btp };
                if atp != expected_btp {
                    effect_notes.push(format!("{} TP {} → {}", fnm, expected_btp, atp));
                }
            }

            if delta_dip != 0 || delta_mil != 0 || delta_econ != 0 {
                let mut gains = Vec::new();
                if delta_dip != 0 {
                    gains.push(format!("{:+} DP", delta_dip));
                }
                if delta_mil != 0 {
                    gains.push(format!("{:+} MP", delta_mil));
                }
                if delta_econ != 0 {
                    gains.push(format!("{:+} EP", delta_econ));
                }
                let gain_str = gains.join(", ");
                notes.push(format!("Event/Ministry AP: {}", gain_str));
                round.accrued_summary.push_str(&format!(" | Event [{}]: {}", title, gain_str));
            }
            if !effect_notes.is_empty() {
                notes.push(effect_notes.join("; "));
            }

            let label = if !board_targets.is_empty() {
                format!("Event: {} → {}", title, board_targets.join("; "))
            } else if !effect_notes.is_empty() {
                format!("Event: {} → {}", title, effect_notes.join("; "))
            } else {
                format!("Event: {}", title)
            };
            (label, notes.join(" • "))
        }
        Action::SkipEvent => ("Skip Event".into(), "0 AP".into()),
        Action::ShiftSpace { space_idx, ap_type } => {
            let sdef = data.spaces.get(*space_idx);
            let sname = sdef.map_or("Space", |s| s.name.as_str());
            let was_non_friendly = before
                .spaces
                .get(*space_idx)
                .map_or(false, |s| is_non_friendly_flag(s.alignment, actor));
            let verb = if was_non_friendly { "Unflag" } else { "Flag" };
            let bd = compute_shift_cost_breakdown(before, actor, *space_idx, data);
            let adv_src = if bd.advantage_discount > 0 {
                sdef.and_then(|s| active_advantage_discount_source(before, s.region))
            } else {
                None
            };
            (
                format!("{} {}", verb, sname),
                bd.format_explanation_with_source(ap_short(*ap_type), adv_src),
            )
        }
        Action::BuildOrRepairFort { space_idx } => {
            let sdef = &data.spaces[*space_idx];
            let bst = before.spaces[*space_idx];
            let own_align = Alignment::from_faction(actor);
            let printed = sdef.control_cost.max(1);
            let mr_note = if before.multi_region_surcharge(ApType::Military, sdef.region) > 0 {
                " • Multi-Region (+1 MP, Rule 5.3.4)"
            } else {
                ""
            };
            let (label, detail) = if bst.alignment == Alignment::Neutral {
                (
                    format!("Build Fort: {}", sdef.name),
                    format!("Rule 5.6.3 Base {} MP{} = {} MP", printed, mr_note, -delta_mil),
                )
            } else if bst.alignment == own_align {
                (
                    format!("Repair Friendly Fort: {}", sdef.name),
                    format!(
                        "Rule 5.6.4 Printed {} - 1 = {} MP{} = {} MP",
                        printed,
                        printed.saturating_sub(1).max(1),
                        mr_note,
                        -delta_mil
                    ),
                )
            } else {
                (
                    format!("Capture & Repair Damaged Fort: {}", sdef.name),
                    format!(
                        "Rule 5.6.4 Printed {} + 1 = {} MP{} = {} MP",
                        printed,
                        printed.saturating_add(1),
                        mr_note,
                        -delta_mil
                    ),
                )
            };
            (label, detail)
        }
        Action::DeploySquadron {
            space_idx,
            from_space_idx,
        } => {
            let sdef = &data.spaces[*space_idx];
            let sname = sdef.name.as_str();
            let displaced = before
                .spaces
                .get(*space_idx)
                .and_then(|s| s.squadron)
                .map_or(false, |sq| sq != actor);
            let cost = deploy_squadron_total_cost(before, actor, *space_idx, *from_space_idx, data);
            let mr_note = if before.multi_region_surcharge(ApType::Military, sdef.region) > 0 {
                " • Multi-Region (+1 MP, Rule 5.3.4)"
            } else {
                ""
            };
            let (label, detail) = match from_space_idx {
                None => {
                    let base: u8 = if displaced { 3 } else { 1 };
                    let kind = if displaced {
                        "From Navy Box vs Enemy Squadron"
                    } else {
                        "From Navy Box -> Empty Naval"
                    };
                    let d = if before.ar_squadron_cost_discount > 0 {
                        format!(
                            "Rule 5.6.6: {} MP ({}) - {} MP EV_04 Discount{} = {} MP",
                            base, kind, before.ar_squadron_cost_discount, mr_note, cost
                        )
                    } else {
                        format!("Rule 5.6.6: {} MP ({}){} = {} MP", base, kind, mr_note, cost)
                    };
                    (format!("Deploy Squadron -> {} (Navy Box)", sname), d)
                }
                Some(src) => {
                    let src_name = data.spaces.get(*src).map_or("On-Map", |s| s.name.as_str());
                    let base: u8 = if displaced { 2 } else { 1 };
                    let kind = if displaced {
                        "Relocate On-Map vs Enemy Squadron"
                    } else {
                        "Relocate On-Map -> Empty Naval"
                    };
                    (
                        format!("Relocate Squadron: {} -> {}", src_name, sname),
                        format!("Rule 5.6.6: {} MP ({}){} = {} MP", base, kind, mr_note, cost),
                    )
                }
            };
            (label, detail)
        }
        Action::ConstructSquadron => {
            let base_cost = squadron_construct_base_cost(before, actor, data);
            let cost = squadron_construct_cost(before, actor, data);
            let detail = match (base_cost < 4, before.ar_squadron_cost_discount > 0) {
                (true, true) => format!(
                    "Ministry 2 MP - {} MP EV_04 Discount = {} MP",
                    before.ar_squadron_cost_discount, cost
                ),
                (false, true) => format!(
                    "Base 4 MP - {} MP EV_04 Discount = {} MP",
                    before.ar_squadron_cost_discount, cost
                ),
                (true, false) => format!("Base 4 MP • Ministry Discount = {} MP", cost),
                (false, false) => "Base 4 MP = 4 MP".into(),
            };
            ("Construct Squadron".into(), detail)
        }
        Action::RemoveConflict { space_idx, .. } => {
            let sdef = &data.spaces[*space_idx];
            let cost = remove_conflict_cost(before, before.active_player, *space_idx, data);
            let plus_one = before.spaces[*space_idx]
                .conflict_source
                .map_or(false, |src| src.is_plus_one_markup());
            let protected = is_protected_by_player(before, before.active_player, *space_idx, data);
            let mr_note = if before.multi_region_surcharge(ApType::Military, sdef.region) > 0 {
                " • Multi-Region (+1 MP, Rule 5.3.4)"
            } else {
                ""
            };
            let detail = match (plus_one, protected) {
                (true, true) => format!("Rule 5.6.2 (+1 Markup, Protected){} = {} MP", mr_note, cost),
                (true, false) => format!("Rule 5.6.2 (+1 Markup){} = {} MP", mr_note, cost),
                (false, true) => format!("Rule 5.6.2 (Standard, Protected){} = {} MP", mr_note, cost),
                (false, false) => format!("Rule 5.6.2 (Standard){} = {} MP", mr_note, cost),
            };
            (format!("Clear Conflict: {}", sdef.name), detail)
        }
        Action::BuyBonusWarTile => {
            let detail = if before.can_mil_upgrade {
                "Free via Tile Military Upgrade Icon (0 MP)".into()
            } else {
                "Rule 5.6.1 Base Cost = 2 MP".into()
            };
            ("Draw Bonus War Tile".into(), detail)
        }
        Action::PlaceBonusWarTile {
            theater_idx,
            relocate_theater_idx,
            ..
        } => {
            let tname = after
                .upcoming_war
                .as_ref()
                .and_then(|u| u.theaters.get(*theater_idx))
                .map_or("War Theater", |t| t.name.as_str());
            if let Some(dest) = relocate_theater_idx {
                let dname = after
                    .upcoming_war
                    .as_ref()
                    .and_then(|u| u.theaters.get(*dest))
                    .map_or("War Theater", |t| t.name.as_str());
                (
                    format!(
                        "Assign 1 Bonus War Tile -> Theater {} ({}) (Relocate -> Theater {} ({}))",
                        theater_idx + 1,
                        tname,
                        dest + 1,
                        dname
                    ),
                    "0 AP (Rule 5.6.1)".into(),
                )
            } else {
                (
                    format!("Assign 1 Bonus War Tile -> Theater {} ({})", theater_idx + 1, tname),
                    "0 AP (Rule 5.6.1)".into(),
                )
            }
        }
        Action::ReduceDebt { ap_type } => (
            "Reduce Debt (-1)".into(),
            format!("2 {}", ap_short(*ap_type)),
        ),
        Action::TakeDebtForAp { ap_type } => {
            let gained = match ap_type {
                ApType::Diplomacy => delta_dip,
                ApType::Military => delta_mil,
                ApType::Economic => delta_econ,
            };
            let note = if gained >= 2 {
                format!("+1 Debt -> +{} {} (M-23 Turgot)", gained, ap_short(*ap_type))
            } else {
                format!("+1 Debt -> +{} {}", gained, ap_short(*ap_type))
            };
            round.accrued_summary.push_str(&format!(" | Debt: +{} {}", gained, ap_short(*ap_type)));
            (format!("Take Debt (+{} {})", gained, ap_short(*ap_type)), note)
        }
        Action::SpendTreatyPointForAp { ap_type } => {
            let note = format!("-1 TP -> +1 {} (Rule 9.1)", ap_short(*ap_type));
            round.accrued_summary.push_str(&format!(" | TP: +1 {}", ap_short(*ap_type)));
            (format!("Spend 1 TP (+1 {})", ap_short(*ap_type)), note)
        }
        Action::ActivateAdvantage { advantage_idx } => {
            let aname = data
                .advantages
                .get(*advantage_idx)
                .map_or("Advantage", |a| a.name.as_str());
            let mut notes = Vec::new();
            if delta_dip < 0 {
                notes.push(format!("Paid {} DP", -delta_dip));
            }
            if delta_mil < 0 {
                notes.push(format!("Paid {} MP", -delta_mil));
            }
            if delta_econ < 0 {
                notes.push(format!("Paid {} EP", -delta_econ));
            }
            if after.ar_india_unflag_discount > before.ar_india_unflag_discount {
                notes.push("-1 EP unflag India Markets this AR".into());
            }
            if after.ar_caribbean_unflag_discount > before.ar_caribbean_unflag_discount {
                notes.push("-1 EP unflag Caribbean Markets this AR".into());
            }
            if after.ar_na_unflag_discount > before.ar_na_unflag_discount {
                notes.push("-1 EP unflag NA Markets this AR".into());
            }
            let board_targets = describe_resolved_board_targets(before, after, data);
            if !board_targets.is_empty() {
                notes.push(board_targets.join("; "));
            }
            if after.tracks(actor).unbuilt_squadrons < before.tracks(actor).unbuilt_squadrons {
                notes.push("Constructed 1 Squadron".into());
            }
            let tp_gain = after
                .tracks(actor)
                .treaty_points
                .saturating_sub(before.tracks(actor).treaty_points);
            if tp_gain > 0 {
                notes.push(format!("+{} TP (Ministry)", tp_gain));
            }
            let debt_reduced = before.tracks(actor).debt.saturating_sub(after.tracks(actor).debt);
            if debt_reduced > 0 {
                notes.push(format!("-{} Debt", debt_reduced));
            }
            let note_str = if notes.is_empty() {
                "Activated (0 AP)".into()
            } else {
                notes.join(" • ")
            };
            let label = if !board_targets.is_empty() {
                format!("Advantage: {} → {}", aname, board_targets.join("; "))
            } else {
                format!("Advantage: {}", aname)
            };
            (label, note_str)
        }
        Action::ActivateMinistry { slot_idx } => {
            let mtitle = before
                .tracks(actor)
                .active_ministries
                .get(*slot_idx)
                .and_then(|s| *s)
                .and_then(|s| data.ministry_cards.get(s.ministry_idx))
                .map_or("Ministry", |m| m.title.as_str());
            let mut notes = Vec::new();
            let mut target_notes = describe_resolved_board_targets(before, after, data);
            if after.tracks(actor).debt_limit > before.tracks(actor).debt_limit {
                notes.push(format!(
                    "Debt Limit {} -> {}",
                    before.tracks(actor).debt_limit,
                    after.tracks(actor).debt_limit
                ));
            }
            if delta_dip > 0 {
                notes.push(format!("+{} DP", delta_dip));
                round.accrued_summary.push_str(&format!(" | {}: +{} DP", mtitle, delta_dip));
            }
            if delta_mil > 0 {
                notes.push(format!("+{} MP", delta_mil));
                round.accrued_summary.push_str(&format!(" | {}: +{} MP", mtitle, delta_mil));
            } else if delta_mil < 0 {
                notes.push(format!("Paid {} MP", -delta_mil));
            }
            if delta_econ > 0 {
                notes.push(format!("+{} EP", delta_econ));
                round.accrued_summary.push_str(&format!(" | {}: +{} EP", mtitle, delta_econ));
            }
            if after.vp != before.vp {
                notes.push(format!("VP {} -> {}", before.vp, after.vp));
            }
            if after.tracks(actor).treaty_points > before.tracks(actor).treaty_points {
                notes.push("+1 TP".into());
            }
            if after.ar_ch_williams_discount && !before.ar_ch_williams_discount {
                notes.push("-1 DP unflag PR/DE/RU this AR".into());
            }
            if let Some(comm) = after.turn_townshend_commodity {
                if before.turn_townshend_commodity.is_none() {
                    let msg = format!("Marked Global Demand {:?} (-1 EP unflag)", comm);
                    target_notes.push(msg);
                }
            }
            if !target_notes.is_empty() {
                notes.push(target_notes.join("; "));
            }
            if notes.is_empty() {
                notes.push("Once-per-turn ability (0 AP)".into());
            }
            let label = if !target_notes.is_empty() {
                format!("Ministry: {} → {}", mtitle, target_notes.join("; "))
            } else {
                format!("Ministry: {}", mtitle)
            };
            (label, notes.join(" • "))
        }
        Action::EndActionRound => (
            format!("End Action Round {}", before.action_round),
            format!(
                "Unspent discarded: {} DP / {} MP / {} EP",
                before.dip_ap, before.mil_ap, before.econ_ap
            ),
        ),
        _ => return,
    };

    let mut final_breakdown = cost_breakdown;
    if after.last_discarded_minor_ap > 0 {
        let mshort = after
            .last_discarded_minor_ap_type
            .map_or("AP", ap_short);
        final_breakdown.push_str(&format!(
            " | Rule 5.3.2: -{} unspent Minor {} discarded",
            after.last_discarded_minor_ap, mshort
        ));
    }

    if !after.last_debt_notes.is_empty() {
        final_breakdown.push_str(&format!(" | {}", after.last_debt_notes.join("; ")));
    }

    round.steps.push(ApAuditStep {
        step_no,
        action_label,
        cost_breakdown: final_breakdown,
        delta_dip,
        delta_mil,
        delta_econ,
        rem_dip: after.dip_ap,
        rem_mil: after.mil_ap,
        rem_econ: after.econ_ap,
    });
}

/// Structured, fog-of-war-safe playback descriptor emitted alongside every `UiStateSnapshot`
/// after an action executes, driving the WPF Two-Beat AI Move Animation & Narration System:
/// - **Beat 1**: Card / Tile spotlight fly-in (`card_or_tile_asset`, `card_title`, `card_subtitle`)
/// - **Beat 2**: Smooth map camera pan/zoom onto `target_space_ids` + counter action & narration banner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiAnimatedStep {
    pub actor: Faction,
    pub action_type: String,
    pub narration_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_or_tile_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_subtitle: Option<String>,
    #[serde(default)]
    pub target_space_ids: Vec<String>,
    pub is_visual_step: bool,
}

fn collect_changed_board_space_ids_and_notes(
    before: &GameState,
    after: &GameState,
    data: &GameData,
) -> (Vec<String>, Vec<String>) {
    let mut ids = Vec::new();
    let mut notes = Vec::new();
    for &idx in &data.map_space_indices {
        let bs = &before.spaces[idx];
        let as_ = &after.spaces[idx];
        let sd = &data.spaces[idx];
        let mut changed = false;

        if as_.alignment != bs.alignment {
            changed = true;
            if bs.alignment != Alignment::Neutral && as_.alignment == Alignment::Neutral {
                notes.push(format!("unflagged {}", sd.name));
            } else if as_.alignment == Alignment::Usa {
                notes.push(format!("USA Flag on {}", sd.name));
            } else if bs.alignment == Alignment::Neutral {
                if sd.sub_category == SpaceSubCategory::Fort {
                    notes.push(format!("built Fort at {}", sd.name));
                } else {
                    notes.push(format!("flagged {}", sd.name));
                }
            } else {
                notes.push(format!("flipped {}", sd.name));
            }
        }
        if as_.conflict_markers > bs.conflict_markers {
            changed = true;
            notes.push(format!("Conflict marker on {}", sd.name));
        } else if as_.conflict_markers < bs.conflict_markers && as_.alignment == bs.alignment {
            changed = true;
            notes.push(format!("removed Conflict from {}", sd.name));
        }
        if !bs.fort_damaged && as_.fort_damaged {
            changed = true;
            notes.push(format!("damaged Fort at {}", sd.name));
        } else if bs.fort_damaged && !as_.fort_damaged && as_.alignment == bs.alignment {
            changed = true;
            notes.push(format!("repaired Fort at {}", sd.name));
        }
        if bs.squadron != as_.squadron {
            changed = true;
            match (bs.squadron, as_.squadron) {
                (Some(_), None) => notes.push(format!("retired Squadron from {}", sd.name)),
                (None, Some(_)) => notes.push(format!("deployed Squadron to {}", sd.name)),
                (Some(prev), Some(_)) => {
                    notes.push(format!("displaced {:?} Squadron at {}", prev, sd.name))
                }
                (None, None) => {}
            }
        }
        if !bs.huguenot_marker && as_.huguenot_marker {
            changed = true;
            notes.push(format!("Huguenots at {}", sd.name));
        }

        if changed && !ids.contains(&sd.id) {
            ids.push(sd.id.clone());
        }
    }
    (ids, notes)
}

/// Builds a strictly fog-of-war-safe `AiAnimatedStep` describing a publicly observable move.
/// Returns `None` for hidden or silent housekeeping transitions (Ministry draft/exchange, hidden
/// Basic/Bonus War Tile draw/placement, excess Event discard, SkipEvent, EndActionRound, etc.)
/// so no secret AI state is ever leaked and playback stays snappy.
pub fn build_animated_step(
    before: &GameState,
    after: &GameState,
    action: &Action,
    data: &GameData,
) -> Option<AiAnimatedStep> {
    let actor = match action {
        Action::SelectWarTileCasualty { .. } => before
            .active_war_resolution
            .as_ref()
            .and_then(|awr| awr.pending_casualties.first().map(|c| c.affected_faction))
            .unwrap_or(before.active_player),
        Action::RespondToConquestRefusal { .. } => before
            .active_war_resolution
            .as_ref()
            .and_then(|awr| awr.pending_conquest_refusal.as_ref().map(|r| r.defender))
            .unwrap_or(before.active_player),
        Action::SpendWarConquestPoint { .. } => before
            .active_war_resolution
            .as_ref()
            .and_then(|awr| awr.conquest_winner)
            .unwrap_or(before.active_player),
        Action::ApplyAwiUsaFlag { .. } | Action::RemoveAwiFortFlag { .. } => Faction::France,
        _ => before.active_player,
    };
    let actor_name = match actor {
        Faction::Britain => "Britain",
        Faction::France => "France",
    };
    let actor_upper = match actor {
        Faction::Britain => "BRITAIN",
        Faction::France => "FRANCE",
    };

    let spent_dip = before.dip_ap.saturating_sub(after.dip_ap);
    let spent_mil = before.mil_ap.saturating_sub(after.mil_ap);
    let spent_econ = before.econ_ap.saturating_sub(after.econ_ap);

    let (diff_ids, diff_notes) = collect_changed_board_space_ids_and_notes(before, after, data);

    // Detect any Ministry card newly flipped face-up during this action (publicly revealed!)
    let mut newly_revealed_ministry: Option<&crate::data::MinistryCardDef> = None;
    for slot_i in 0..2 {
        let was_rev = before.tracks(actor).active_ministries[slot_i].map_or(false, |s| s.is_revealed);
        if let Some(a_slot) = after.tracks(actor).active_ministries[slot_i] {
            if a_slot.is_revealed && !was_rev {
                newly_revealed_ministry = data.ministry_cards.get(a_slot.ministry_idx);
                break;
            }
        }
    }

    let step = match action {
        Action::DraftInvestmentTile { tile_idx } => {
            let tdef = data.investment_tiles.get(*tile_idx)?;
            let asset = (!tdef.image_file.is_empty()).then(|| tdef.image_file.clone());
            AiAnimatedStep {
                actor,
                action_type: "DraftInvestmentTile".into(),
                narration_text: format!("{} drafts Investment Tile: {}", actor_name, tdef.name),
                card_or_tile_asset: asset,
                card_title: Some(tdef.name.clone()),
                card_subtitle: Some(format!("{} • INVESTMENT TILE DRAFTED", actor_upper)),
                target_space_ids: Vec::new(),
                is_visual_step: true,
            }
        }
        Action::PlayEventCard {
            card_idx, pay_tp, ..
        } => {
            let cdef = data.event_cards.get(*card_idx)?;
            let asset = (!cdef.image_file.is_empty()).then(|| cdef.image_file.clone());
            let mut nar = format!("{} plays Event: {}", actor_name, cdef.title);
            if *pay_tp {
                nar.push_str(" (1 TP)");
            }
            if !diff_notes.is_empty() {
                nar.push_str(&format!(" — {}", diff_notes.join(", ")));
            }
            if let Some(rm) = newly_revealed_ministry {
                nar.push_str(&format!(" [Ministry Revealed: {}]", rm.title));
            }
            let subtitle = if cdef.is_dual_faction {
                format!("EVENT CARD • {} HALF TRIGGERED", actor_upper)
            } else {
                format!("EVENT CARD PLAYED BY {}", actor_upper)
            };
            AiAnimatedStep {
                actor,
                action_type: "PlayEventCard".into(),
                narration_text: nar,
                card_or_tile_asset: asset,
                card_title: Some(format!("{} — {}", cdef.id, cdef.title)),
                card_subtitle: Some(subtitle),
                target_space_ids: diff_ids,
                is_visual_step: true,
            }
        }
        Action::ActivateMinistry { slot_idx } => {
            let m_idx = before
                .tracks(actor)
                .active_ministries
                .get(*slot_idx)
                .and_then(|s| *s)
                .map(|s| s.ministry_idx)?;
            let mdef = data.ministry_cards.get(m_idx)?;
            let asset = (!mdef.image_file.is_empty()).then(|| mdef.image_file.clone());
            let mut nar = format!("{} activates Ministry: {}", actor_name, mdef.title);
            if !diff_notes.is_empty() {
                nar.push_str(&format!(" — {}", diff_notes.join(", ")));
            } else if after.tracks(actor).debt < before.tracks(actor).debt {
                nar.push_str(&format!(
                    " (Debt {} → {})",
                    before.tracks(actor).debt,
                    after.tracks(actor).debt
                ));
            } else if after.tracks(actor).debt_limit > before.tracks(actor).debt_limit {
                nar.push_str(&format!(
                    " (Debt Limit {} → {})",
                    before.tracks(actor).debt_limit,
                    after.tracks(actor).debt_limit
                ));
            }
            AiAnimatedStep {
                actor,
                action_type: "ActivateMinistry".into(),
                narration_text: nar,
                card_or_tile_asset: asset,
                card_title: Some(format!("{} — {}", mdef.id, mdef.title)),
                card_subtitle: Some(format!("{} MINISTRY ABILITY", actor_upper)),
                target_space_ids: diff_ids,
                is_visual_step: true,
            }
        }
        Action::ActivateAdvantage { advantage_idx } => {
            let adv = data.advantages.get(*advantage_idx)?;
            let asset = (!adv.image_file.is_empty()).then(|| adv.image_file.clone());
            let mut nar = format!("{} activates Advantage: {}", actor_name, adv.name);
            if !diff_notes.is_empty() {
                nar.push_str(&format!(" — {}", diff_notes.join(", ")));
            } else if after.tracks(actor).debt < before.tracks(actor).debt {
                nar.push_str(&format!(
                    " (Debt {} → {})",
                    before.tracks(actor).debt,
                    after.tracks(actor).debt
                ));
            }
            AiAnimatedStep {
                actor,
                action_type: "ActivateAdvantage".into(),
                narration_text: nar,
                card_or_tile_asset: asset,
                card_title: Some(adv.name.clone()),
                card_subtitle: Some(format!("{} ADVANTAGE TILE", actor_upper)),
                target_space_ids: diff_ids,
                is_visual_step: true,
            }
        }
        Action::ShiftSpace { space_idx, ap_type } => {
            let sd = data.spaces.get(*space_idx)?;
            let cost = match ap_type {
                ApType::Diplomacy => spent_dip,
                ApType::Military => spent_mil,
                ApType::Economic => spent_econ,
            };
            let verb = if before.spaces[*space_idx].alignment == Alignment::Neutral {
                "flags"
            } else {
                "unflags"
            };
            let mut nar = format!(
                "{} {} {} ({} {})",
                actor_name,
                verb,
                sd.name,
                cost,
                ap_short(*ap_type)
            );
            let (asset, title, subtitle) = if let Some(rm) = newly_revealed_ministry {
                nar.push_str(&format!(" [Reveals {}]", rm.title));
                (
                    (!rm.image_file.is_empty()).then(|| rm.image_file.clone()),
                    Some(format!("{} — {}", rm.id, rm.title)),
                    Some(format!("{} MINISTRY REVEALED", actor_upper)),
                )
            } else {
                (None, None, None)
            };
            AiAnimatedStep {
                actor,
                action_type: "ShiftSpace".into(),
                narration_text: nar,
                card_or_tile_asset: asset,
                card_title: title,
                card_subtitle: subtitle,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::BuildOrRepairFort { space_idx } => {
            let sd = data.spaces.get(*space_idx)?;
            let verb = if before.spaces[*space_idx].alignment == Alignment::Neutral {
                "builds Fort at"
            } else if before.spaces[*space_idx].alignment == Alignment::from_faction(actor) {
                "repairs Fort at"
            } else {
                "seizes & repairs Fort at"
            };
            AiAnimatedStep {
                actor,
                action_type: "BuildOrRepairFort".into(),
                narration_text: format!("{} {} {} ({} MP)", actor_name, verb, sd.name, spent_mil),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::DeploySquadron {
            space_idx,
            from_space_idx,
        } => {
            let sd = data.spaces.get(*space_idx)?;
            let displaced = before.spaces[*space_idx].squadron == Some(actor.opponent());
            let nar = match (from_space_idx, displaced) {
                (None, true) => format!(
                    "{} deploys Squadron to {} from Navy Box — displaces {:?} ({} MP)",
                    actor_name,
                    sd.name,
                    actor.opponent(),
                    spent_mil
                ),
                (None, false) => format!(
                    "{} deploys Squadron to {} ({} MP)",
                    actor_name, sd.name, spent_mil
                ),
                (Some(src), true) => {
                    let src_name = data.spaces.get(*src).map_or("Sea", |s| s.name.as_str());
                    format!(
                        "{} relocates Squadron from {} to {} — displaces {:?} ({} MP)",
                        actor_name,
                        src_name,
                        sd.name,
                        actor.opponent(),
                        spent_mil
                    )
                }
                (Some(src), false) => {
                    let src_name = data.spaces.get(*src).map_or("Sea", |s| s.name.as_str());
                    format!(
                        "{} relocates Squadron from {} to {} ({} MP)",
                        actor_name, src_name, sd.name, spent_mil
                    )
                }
            };
            AiAnimatedStep {
                actor,
                action_type: "DeploySquadron".into(),
                narration_text: nar,
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::RemoveConflict { space_idx, ap_type } => {
            let sd = data.spaces.get(*space_idx)?;
            let ap_str = ap_type.map_or("AP", ap_short);
            let cost = spent_dip.max(spent_mil).max(spent_econ).max(1);
            AiAnimatedStep {
                actor,
                action_type: "RemoveConflict".into(),
                narration_text: format!(
                    "{} removes Conflict marker from {} ({} {})",
                    actor_name, sd.name, cost, ap_str
                ),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::ConstructSquadron => AiAnimatedStep {
            actor,
            action_type: "ConstructSquadron".into(),
            narration_text: format!(
                "{} constructs a new Squadron into Navy Box ({} MP)",
                actor_name, spent_mil
            ),
            card_or_tile_asset: None,
            card_title: None,
            card_subtitle: None,
            target_space_ids: Vec::new(),
            is_visual_step: true,
        },
        Action::BuyBonusWarTile => {
            let cost_str = if before.can_mil_upgrade {
                "Free Military Upgrade"
            } else {
                "2 MP"
            };
            AiAnimatedStep {
                actor,
                action_type: "BuyBonusWarTile".into(),
                narration_text: format!(
                    "{} acquires a hidden Bonus War Tile ({})",
                    actor_name, cost_str
                ),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: Vec::new(),
                is_visual_step: true,
            }
        }
        Action::SelectOpponentBonusWarTileToRemove { theater_idx, .. } => {
            let rem = before.pending_opponent_war_tile_removal.as_ref()?;
            let opp_name = match rem.opponent_faction {
                Faction::Britain => "Britain",
                Faction::France => "France",
            };
            let th_name = before
                .upcoming_war
                .as_ref()
                .and_then(|uw| uw.theaters.get(*theater_idx))
                .map_or("War Theater", |t| t.name.as_str());
            AiAnimatedStep {
                actor: rem.choosing_faction,
                action_type: "SelectOpponentBonusWarTileToRemove".into(),
                narration_text: format!(
                    "{} removes a hidden {} Bonus War Tile from {} (returned to pool)",
                    actor_name, opp_name, th_name
                ),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: Vec::new(),
                is_visual_step: true,
            }
        }
        Action::ReduceDebt { ap_type } => AiAnimatedStep {
            actor,
            action_type: "ReduceDebt".into(),
            narration_text: format!(
                "{} reduces Debt by 1 (2 {} • Debt {} → {})",
                actor_name,
                ap_short(*ap_type),
                before.tracks(actor).debt,
                after.tracks(actor).debt
            ),
            card_or_tile_asset: None,
            card_title: None,
            card_subtitle: None,
            target_space_ids: Vec::new(),
            is_visual_step: true,
        },
        Action::TakeDebtForAp { ap_type } => AiAnimatedStep {
            actor,
            action_type: "TakeDebtForAp".into(),
            narration_text: format!(
                "{} takes +1 Debt for +1 {} (Debt {}/{})",
                actor_name,
                ap_short(*ap_type),
                after.tracks(actor).debt,
                after.tracks(actor).debt_limit
            ),
            card_or_tile_asset: None,
            card_title: None,
            card_subtitle: None,
            target_space_ids: Vec::new(),
            is_visual_step: true,
        },
        Action::SpendTreatyPointForAp { ap_type } => AiAnimatedStep {
            actor,
            action_type: "SpendTreatyPointForAp".into(),
            narration_text: format!(
                "{} spends 1 Treaty Point for +1 {}",
                actor_name,
                ap_short(*ap_type)
            ),
            card_or_tile_asset: None,
            card_title: None,
            card_subtitle: None,
            target_space_ids: Vec::new(),
            is_visual_step: true,
        },
        Action::SpendWarConquestPoint { space_idx } => {
            let sd = data.spaces.get(*space_idx)?;
            let awaiting_refusal = after
                .active_war_resolution
                .as_ref()
                .map_or(false, |a| a.phase_step == WarResolutionStep::RespondingToConquestRefusal);
            let nar = if awaiting_refusal {
                format!("{} targets {} with Conquest Points", actor_name, sd.name)
            } else if !diff_notes.is_empty() {
                format!("{} conquers: {}", actor_name, diff_notes.join(", "))
            } else {
                format!("{} conquers {} with Conquest Points", actor_name, sd.name)
            };
            AiAnimatedStep {
                actor,
                action_type: "SpendWarConquestPoint".into(),
                narration_text: nar,
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::RespondToConquestRefusal { refuse } => {
            let req = before
                .active_war_resolution
                .as_ref()
                .and_then(|a| a.pending_conquest_refusal.as_ref())?;
            let sd = data.spaces.get(req.space_idx)?;
            let nar = if *refuse {
                format!(
                    "{} REFUSES conquest of {} (pays {} VP to {:?})",
                    actor_name, sd.name, req.refusal_vp_cost, req.attacker
                )
            } else {
                format!("{} cedes {} to {:?}", actor_name, sd.name, req.attacker)
            };
            AiAnimatedStep {
                actor,
                action_type: "RespondToConquestRefusal".into(),
                narration_text: nar,
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::SelectWarTileCasualty { space_idx } => {
            let sd = data.spaces.get(*space_idx)?;
            let verb = if sd.category == SpaceCategory::Naval {
                "retires Squadron from"
            } else {
                "damages Fort at"
            };
            AiAnimatedStep {
                actor,
                action_type: "SelectWarTileCasualty".into(),
                narration_text: format!("{} {} {}", actor_name, verb, sd.name),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: vec![sd.id.clone()],
                is_visual_step: true,
            }
        }
        Action::ApplyAwiUsaFlag { space_idx } => {
            let sd = data.spaces.get(*space_idx)?;
            AiAnimatedStep {
                actor: Faction::France,
                action_type: "ApplyAwiUsaFlag".into(),
                narration_text: format!("France places USA Flag on {}", sd.name),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: if diff_ids.is_empty() {
                    vec![sd.id.clone()]
                } else {
                    diff_ids
                },
                is_visual_step: true,
            }
        }
        Action::RemoveAwiFortFlag { space_idx } => {
            let sd = data.spaces.get(*space_idx)?;
            AiAnimatedStep {
                actor: Faction::France,
                action_type: "RemoveAwiFortFlag".into(),
                narration_text: format!("France removes Fort flag from {}", sd.name),
                card_or_tile_asset: None,
                card_title: None,
                card_subtitle: None,
                target_space_ids: if diff_ids.is_empty() {
                    vec![sd.id.clone()]
                } else {
                    diff_ids
                },
                is_visual_step: true,
            }
        }
        // Hidden / housekeeping steps produce no visual animation step (zero hidden-info leakage!)
        Action::SetupTurn
        | Action::DiscardEventCard { .. }
        | Action::SelectMinistry { .. }
        | Action::ExchangeMinistry { .. }
        | Action::FinishMinistryPhase
        | Action::SkipEvent
        | Action::PickBasicWarTile { .. }
        | Action::ConfirmBasicWarSetup
        | Action::PickBonusWarTile { .. }
        | Action::PlaceBonusWarTile { .. }
        | Action::EndActionRound
        | Action::ResolveScoring
        | Action::ResolveWar
        | Action::ResolveNextWarTheater
        | Action::FinishWarConquest
        | Action::FinishAwiSpecialReward
        | Action::AdvanceWarTheater => return None,
    };

    Some(step)
}

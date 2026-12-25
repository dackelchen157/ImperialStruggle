use crate::data::{
    Alignment, ApType, AwardTileKind, Commodity, Era, Faction, GameData, Region, SpaceCategory,
    WarCode,
};
use serde::{Deserialize, Serialize};

/// Five mutually exclusive Event Card zones for card-aware IS-MCTS tracking
/// (see docs/Rules_Spec.md Section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardZone {
    /// Not yet shuffled into the deck (future Era cards).
    FutureEraPool,
    InDrawDeck,
    InBritainHand,
    InFranceHand,
    InDiscardPile,
    RemovedFromGame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Phase {
    TurnSetup,
    /// Section 4.1.2 / 4.1.6: Interactive excess Event Card discard down to 3 cards after dealing 3 cards at start of Peace Turns 2–6.
    EventHandDiscard,
    MinistrySelection,
    ActionRoundSelectTile,
    ActionRoundPlayEvent,
    ActionRoundSpendAp,
    Scoring,
    WarResolution,
    GameOver,
}

/// Exact Vassal counter filename for a Conflict Marker placed on a board space.
/// `Copy` (1-byte enum) so `SpaceState` stays zero-allocation across IS-MCTS clones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConflictSource {
    #[serde(rename = "Markers_Conflict.png")]
    Generic,
    #[serde(rename = "Markers_Conflictb.png")]
    PlusOne,
    #[serde(rename = "Markers_Conflict_Algonquin.png")]
    Algonquin,
    #[serde(rename = "Markers_Conflict_Iroquois.png")]
    Iroquois,
    #[serde(rename = "Markers_Conflict_Sons of Liberty.png")]
    SonsOfLiberty,
    #[serde(rename = "Markers_Conflict_Privateers.png")]
    Privateers,
    #[serde(rename = "Markers_Conflict_Buccaneers.png")]
    Buccaneers,
    #[serde(rename = "Markers_Conflict_Med Intrigue.png")]
    MedIntrigue,
    #[serde(rename = "Markers_Conflict_German States.png")]
    GermanStates,
    #[serde(rename = "Markers_Conflict_Maratha.png")]
    Maratha,
    #[serde(rename = "Markers_Conflict_Mysore.png")]
    Mysore,
    #[serde(rename = "Markers_Conflict_Nizam.png")]
    Nizam,
    #[serde(rename = "Markers_Conflict_Haitian Rev.png")]
    HaitianRev,
}

impl ConflictSource {
    /// Per Rule 5.6.2:
    /// - Standard Conflict marker (`Markers_Conflict.png`, including Advantage Tiles like Algonquin Raids):
    ///   **2 MP** (or **1 MP** if protected).
    /// - `+1 MP` markup Conflict marker (`Markers_Conflictb.png`, strictly for Events explicitly specifying
    ///   `+1 MP` removal cost such as EV_32 Haitian Revolution): **3 MP** (or **2 MP** if protected).
    #[inline]
    pub fn is_plus_one_markup(self) -> bool {
        matches!(self, ConflictSource::PlusOne | ConflictSource::HaitianRev)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceState {
    pub alignment: Alignment,
    pub exhausted: bool,
    pub fort_damaged: bool,
    pub conflict_markers: u8,
    #[serde(default)]
    pub conflict_source: Option<ConflictSource>,
    pub squadron: Option<Faction>,
    pub huguenot_marker: bool,
}

impl Default for SpaceState {
    fn default() -> Self {
        Self {
            alignment: Alignment::Neutral,
            exhausted: false,
            fort_damaged: false,
            conflict_markers: 0,
            conflict_source: None,
            squadron: None,
            huguenot_marker: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvantageState {
    pub owner: Option<Faction>,
    /// `false` while unowned on the board pentagon, `true` once earned onto a player mat.
    pub is_face_up: bool,
    /// Rule 8.2: `true` during the Action Round earned (cannot be activated until the next Action Round).
    pub acquired_this_turn: bool,
    /// `true` once activated until Reset Phase (persists even if lost/returned to board mid-turn).
    pub is_exhausted: bool,
}

impl Default for AdvantageState {
    fn default() -> Self {
        Self {
            owner: None,
            is_face_up: false,
            acquired_this_turn: false,
            is_exhausted: false,
        }
    }
}

/// Status of one of the 9 Investment Tiles dealt for the current Peace Turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnTileStatus {
    Available,
    Active,
    UsedByBritain,
    UsedByFrance,
}

/// Fixed-position display record for one of the 9 Investment Tiles dealt this turn,
/// preserving its 5+4 grid slot and per-faction draft order (1..=4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnTileSlot {
    pub tile_idx: usize,
    pub status: TurnTileStatus,
    pub drafted_by: Option<Faction>,
    pub draft_order: Option<u8>,
}

/// A single Regional Award tile occupying either the Top or Bottom slot of a Region Award box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionAwardSlot {
    pub tile: AwardTileKind,
    pub is_revealed: bool,
}

/// Stacked Top & Bottom Regional Award tiles for one of the 4 Map Regions
/// (indexed by `Region::idx()`: 0 = NorthAmerica, 1 = Europe, 2 = Caribbean, 3 = India).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionAwardBox {
    pub top: Option<RegionAwardSlot>,
    pub bottom: Option<RegionAwardSlot>,
}

/// One of the 4 regional conflict positions (1..=4) in the upcoming War Display.
/// Public tile counts (`britain_tile_count`, `france_tile_count`) are visible to both players,
/// while tile identities (`britain_tiles`, `france_tiles`) remain hidden from the opponent
/// until War Resolution (enforced by `CardTracker::determinize`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarTheaterSlot {
    pub position: u8,
    pub name: String,
    pub is_used: bool,
    pub britain_tiles: Vec<usize>,
    pub france_tiles: Vec<usize>,
    pub britain_tile_count: u8,
    pub france_tile_count: u8,
}

/// Complete War Tile allocation state for the upcoming War Phase (WSS, WAS, SYW, or AWI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcomingWarState {
    pub war_code: WarCode,
    pub abbreviation: String,
    pub full_name: String,
    pub theaters: [WarTheaterSlot; 4],
    /// Remaining undealt Basic War Tile pools `[Britain, France]`.
    pub remaining_basic_pool: [Vec<usize>; 2],
    /// Remaining undealt Bonus War Tile pools `[Britain, France]` for this War.
    pub remaining_bonus_pool: [Vec<usize>; 2],
}

/// Rule 7.6: Interactive blind sequential Basic War Tile setup for a faction at the start of a War.
/// Player clicks face-down tiles one-by-one into Theater 1 -> 2 -> 3 -> 4 (or 1 -> 2 -> 3 in AWI)
/// without seeing their front faces until all Basic tiles for that War are placed, then sees all
/// placed Basic tiles privately before closing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingBasicWarSetup {
    pub war_code: WarCode,
    pub faction: Faction,
    /// Shuffled face-down Basic War Tile pool (each slot maps to an actual remaining Basic War Tile idx).
    pub face_down_pool: Vec<usize>,
    /// Basic War Tile indices placed so far in sequential Theater order (index 0 = Theater 1, ...).
    pub placed_tiles: Vec<usize>,
    /// Number of Basic War Tiles to place for this War (4 for WSS/WAS/7YW; 3 for AWI).
    pub required_count: u8,
}

fn default_true() -> bool {
    true
}

/// Rule 5.6.1: A Bonus War Tile draw awaiting (1) face-down pick from the remaining pool
/// (`is_picked == false`), then (2) private reveal & theater placement / optional bump-relocation
/// (`is_picked == true`). Exposed to the drawing player only (masked from opponent by `CardTracker`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingWarTileDraw {
    pub faction: Faction,
    /// `false` while the player is choosing 1 face-down Bonus War Tile from `face_down_pool`;
    /// `true` once picked & flipped face-up privately (final pick — ready for `PlaceBonusWarTile`).
    /// Defaults to `true` for backwards compatibility with pre-update save files.
    #[serde(default = "default_true")]
    pub is_picked: bool,
    /// Drawn Bonus War Tile index (valid when `is_picked == true`).
    #[serde(default)]
    pub tile_idx: usize,
    /// Shuffled remaining un-drawn Bonus War Tile pool for this War & faction (when `is_picked == false`).
    #[serde(default)]
    pub face_down_pool: Vec<usize>,
    /// Optional theater restriction (None = player may pick any active theater).
    #[serde(default)]
    pub forced_theater_idx: Option<usize>,
    /// Additional Bonus War Tile draws queued immediately after this one (e.g. multi-draw Events).
    #[serde(default)]
    pub remaining_draws_after: u8,
    /// Phase to resume once all pending Bonus War Tile draws have been placed.
    pub return_phase: Phase,
}

/// Pending choice for removing an opponent's placed Bonus War Tile from the upcoming War
/// and returning it face-down to their unplaced Bonus War Tile pool (e.g., EV_07 Austro-Spanish Rivalry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingOpponentWarTileRemoval {
    pub choosing_faction: Faction,
    pub opponent_faction: Faction,
    pub source_name: String,
    pub remaining_removals: u8,
    pub return_phase: Phase,
}

/// Sub-step within an interactive theater-by-theater War Resolution (`Phase::WarResolution`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarResolutionStep {
    /// Affected player must choose which eligible Squadron to retire or Fort to damage
    /// when a revealed War Tile effect has 2+ valid targets in the active Theater.
    SelectingWarTileCasualty,
    /// Section 7.3: France chooses which eligible AWI Territories (`Northern Colonies`, `Carolinas`,
    /// `San Agustín`, plus `Québec & Montreal` on 5+ Canada reward) receive USA Flags and which
    /// Northern Colonies sub-Region Forts have their flags removed (immediately sweeping Isolated Markets).
    SelectingAwiSpecialReward,
    /// Current theater's winner has Conquest Points (`conquest_cp_remaining > 0`) to spend immediately
    /// on eligible Territories/Forts/Markets/Naval spaces in this theater before the next theater resolves (Rule 7.2.1).
    SpendingConquestPoints,
    /// Section 7.2.2: Defender must choose to Cede their targeted Territory or Refuse Territory Conquest
    /// (paying 3 VP on 1st use in this War, or 5 VP on 2nd use; attacker's CP stays spent and Territory is blocked).
    RespondingToConquestRefusal,
    /// Current theater is resolved and CP spending is complete; waiting to advance to the next theater.
    ShowingTheaterResult,
    /// All active theaters in this War are resolved; waiting to finish the War and advance to next Turn.
    WarSummary,
}

/// Section 7.3: Pending interactive AWI Theater 1 Special Reward for France
/// (USA Independence reward on 1+ margin; Canada reward on 5+ margin).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingAwiSpecialReward {
    pub include_usa_reward: bool,
    pub include_canada_reward: bool,
    pub theater_idx: usize,
    /// Territories France may still choose to place a USA Flag on (`Alignment::Usa`).
    pub remaining_usa_territories: Vec<usize>,
    /// Flagged Northern Colonies sub-Region Forts (`Champlain Valley`, `Ohio Forks`)
    /// whose flags France may choose to remove.
    pub remaining_nc_forts: Vec<usize>,
}

/// Section 7.2.2: Pending decision for `defender` when `attacker` spends Conquest Points
/// to seize an enemy-controlled Territory (and `defender` has < 2 refusals used this War).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingConquestRefusal {
    pub attacker: Faction,
    pub defender: Faction,
    pub space_idx: usize,
    pub theater_idx: usize,
    pub cp_spent: u8,
    /// 3 VP on 1st refusal in this War; 5 VP on 2nd refusal in this War.
    pub refusal_vp_cost: i8,
}

/// Kind of interactive casualty choice triggered by a revealed War Tile effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarCasualtyKind {
    /// Retire 1 deployed Squadron to Navy Box OR damage 1 undamaged Fort in the active Theater.
    DamageFortOrReturnSquadron,
}

/// A queued War Tile casualty choice awaiting selection by `affected_faction` when multiple
/// eligible Squadrons or Forts exist in the active regional conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingWarTileCasualty {
    pub affected_faction: Faction,
    pub source_faction: Faction,
    pub source_tile_name: String,
    pub theater_idx: usize,
    pub kind: WarCasualtyKind,
}

/// Complete revealed outcome of one regional conflict slot (Positions 1..=4) during War Resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTheaterSummary {
    pub theater_idx: usize,
    pub position: u8,
    pub tag: String,
    pub name: String,
    pub is_used: bool,
    pub is_resolved: bool,
    pub britain_tiles: Vec<usize>,
    pub france_tiles: Vec<usize>,
    pub britain_board_bonus: i16,
    pub france_board_bonus: i16,
    pub britain_tile_strength: i16,
    pub france_tile_strength: i16,
    pub britain_total: i16,
    pub france_total: i16,
    pub winner: Option<Faction>,
    pub margin: u8,
    pub vp_awarded: i8,
    pub vp_before: i16,
    pub vp_after: i16,
    pub cp_awarded: u8,
    pub loser_trp_awarded: u8,
    #[serde(default)]
    pub britain_bonus_breakdown: Vec<String>,
    #[serde(default)]
    pub france_bonus_breakdown: Vec<String>,
    pub cp_spent_log: Vec<String>,
    pub special_notes: Vec<String>,
}

/// Live interactive theater-by-theater War Resolution state tracked while `phase == Phase::WarResolution`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveWarResolutionState {
    pub war_code: WarCode,
    pub abbreviation: String,
    pub full_name: String,
    /// Exact VP track reading at the moment this War began (for accurate signed net VP swing).
    pub war_start_vp: i16,
    pub current_theater_idx: usize,
    pub phase_step: WarResolutionStep,
    pub theaters: Vec<ResolvedTheaterSummary>,
    pub conquest_winner: Option<Faction>,
    pub conquest_cp_remaining: u8,
    pub conquest_theater_tag: String,
    /// Queued interactive War Tile casualty choices (when >= 2 eligible Squadrons/Forts exist).
    #[serde(default)]
    pub pending_casualties: Vec<PendingWarTileCasualty>,
    /// Section 7.2.2: Number of times each faction `[Britain, France]` has refused Territory conquest this War (max 2).
    #[serde(default)]
    pub refuse_conquest_used_this_war: [u8; 2],
    /// Section 7.2.2: Territories refused during this War (cannot be retaken with CP for the remainder of the War).
    #[serde(default)]
    pub refused_territories_this_war: Vec<usize>,
    /// Section 7.2.1.1: Naval spaces taken via CP Squadron deployment during this War (at most once per War).
    #[serde(default)]
    pub cp_naval_taken_this_war: Vec<usize>,
    /// Section 7.2.2: Pending Cede vs Refuse decision when an attacker targets an enemy Territory with CP.
    #[serde(default)]
    pub pending_conquest_refusal: Option<PendingConquestRefusal>,
    /// Section 7.3: Pending AWI USA / Canada special reward choices for France.
    #[serde(default)]
    pub pending_awi_reward: Option<PendingAwiSpecialReward>,
    pub atlantic_dominance_winner: Option<Faction>,
    pub was_carryover_bonus: [u8; 2],
    /// Snapshot of the `UpcomingWarState` being resolved across theaters 0..theater_count.
    pub war_snapshot: UpcomingWarState,
}

/// One of a faction's two active Ministry Card slots for the current Peace Turn.
/// Starts face-down (`is_revealed: false`) upon selection and flips face-up
/// (`is_revealed: true`) automatically once triggered or used during play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveMinistrySlot {
    pub ministry_idx: usize,
    pub is_revealed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactionTracks {
    pub treaty_points: u8,
    pub debt: u8,
    pub debt_limit: u8,
    /// Squadrons sitting in the Navy Box ready for deployment.
    pub navy_box_squadrons: u8,
    /// Squadrons still in the off-board construction pool (max 6 BR / 7 FR total).
    pub unbuilt_squadrons: u8,
    /// Number of Bonus War Tiles accumulated for the upcoming War.
    pub bonus_war_tiles_assigned: u8,
    /// Active Ministry card slots selected for the current Peace turn (max 2),
    /// each tracking face-down / face-up state via `is_revealed`.
    pub active_ministries: [Option<ActiveMinistrySlot>; 2],
    /// Whether the once-per-turn Ministry ability has been used this turn.
    pub ministry_used_this_turn: [bool; 2],
}

/// Deterministic, fast, Clone-able SplitMix64 PRNG so every simulation and
/// MCTS rollout is reproducible without external RNG dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FastRng {
    state: u64,
}

impl FastRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.gen_range(i + 1);
            slice.swap(i, j);
        }
    }

    /// Mixes OS/wall-clock entropy into the PRNG state so interactive face-down War Tile draws
    /// never repeat identical orderings when a save file is reloaded.
    pub fn mix_os_entropy(&mut self) {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        use std::time::{SystemTime, UNIX_EPOCH};

        let rs = RandomState::new();
        let mut hasher = rs.build_hasher();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0u128, |d| d.as_nanos());
        hasher.write_u128(nanos);
        hasher.write_u64(self.state);
        let mixed = hasher.finish();
        self.state ^= mixed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let _ = self.next_u64();
    }
}

/// Complete, lightweight, Clone-able Imperial Struggle game state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    /// Victory Points on the General Records Track (start 15; may overflow past 30 or below 0).
    /// <= 0 = French sudden death win, >= 30 = British sudden death win.
    pub vp: i16,
    /// Current Peace Turn (1..=6).
    pub turn: u8,
    pub era: Era,
    pub phase: Phase,
    /// Winner if phase == Phase::GameOver (None only if exact tie / unresolved).
    pub winner: Option<Faction>,

    /// Who holds Initiative for the current turn (France starts with Initiative per Vassal SetupStack).
    pub initiative: Faction,
    /// Whose decision is currently required.
    pub active_player: Faction,
    /// Current Action Round within the Peace turn (1..=8; 4 per player).
    pub action_round: u8,

    /// Per-faction tracks: index 0 = Britain, index 1 = France.
    pub factions: [FactionTracks; 2],

    /// State of every space in `GameData.spaces` (indexed identically).
    pub spaces: Vec<SpaceState>,
    /// State of all 22 Advantage tiles in `GameData.advantages`.
    pub advantages: Vec<AdvantageState>,
    /// Current turn's 3 revealed Global Demand commodities.
    pub global_demand: Vec<Commodity>,
    /// Stacked Top/Bottom Regional Award tiles for the 4 Map Regions
    /// (`[NorthAmerica, Europe, Caribbean, India]`).
    #[serde(default)]
    pub region_awards: [RegionAwardBox; 4],
    /// Whether Byng marker is placed for the next War (from Card 18).
    pub byng_marker_owner: Option<Faction>,
    /// Number of Jacobite Victory markers France has earned on the Turn Track (WSS4 3+ / WAS4 FR win).
    #[serde(default)]
    pub jacobite_victory_markers: u8,
    #[serde(default)]
    pub jacobite_defeated: bool,

    /// Investment Tile pools (indices into `GameData.investment_tiles`).
    pub available_tiles: Vec<usize>,
    pub discarded_tiles: Vec<usize>,
    pub selected_tile: Option<usize>,
    /// Fixed-order 9 Investment Tile slots dealt for the current Peace Turn,
    /// tracking Available / Active / UsedByBritain / UsedByFrance + per-faction draft order (1..=4).
    pub turn_tiles: Vec<TurnTileSlot>,

    /// Action Points remaining in the current Action Round (synchronized totals across Major, Minor, and Bonus pools).
    pub dip_ap: u8,
    pub mil_ap: u8,
    pub econ_ap: u8,
    pub active_major_action: Option<ApType>,
    /// Rule 5.3.2: Separate Major AP pool (splittable across any number of expenditures).
    #[serde(default)]
    pub major_ap_type: Option<ApType>,
    #[serde(default)]
    pub major_ap_remaining: u8,
    /// Rule 5.3.2: Separate Minor AP pool (single expenditure only; unspent remainder discarded immediately).
    #[serde(default)]
    pub minor_ap_type: Option<ApType>,
    #[serde(default)]
    pub minor_ap_remaining: u8,
    #[serde(default)]
    pub minor_ap_used: bool,
    /// Bonus / Event AP outside the drafted tile's Major/Minor pools (splittable).
    #[serde(default)]
    pub bonus_diplomacy: u8,
    #[serde(default)]
    pub bonus_economic: u8,
    #[serde(default)]
    pub bonus_military: u8,
    /// Tracks unused Minor AP remainder discarded on the most recent expenditure (for Action Log & Audit Ledger).
    #[serde(default)]
    pub last_discarded_minor_ap: u8,
    #[serde(default)]
    pub last_discarded_minor_ap_type: Option<ApType>,
    pub can_play_event: bool,
    pub can_mil_upgrade: bool,
    pub event_played_this_ar: bool,
    /// Rule 5.2: Once ANY non-Event Action Round action executes (spending/converting AP, flagging,
    /// building, deploying, removing conflict, reducing/taking debt, spending TP, buying a War tile,
    /// or activating a Ministry/Advantage), the pre-action Event Card window closes permanently for this AR.
    #[serde(default)]
    pub event_window_closed: bool,
    pub advantage_used_this_ar: bool,
    pub debt_taken_this_ar: u8,
    /// Rule 6.1: AP types granted by an Event card played during the current Action Round
    /// (eligible for Taking Debt in addition to the drafted Investment Tile's Major & Minor AP types).
    #[serde(default)]
    pub ar_event_ap_types: Vec<ApType>,
    /// Rule 5.3.4: Top-level map Regions (`NorthAmerica`, `Europe`, `Caribbean`, `India`) visited
    /// during the current Action Round, tracked **separately per AP type**:
    /// `[0 = Diplomacy (DP), 1 = Military (MP), 2 = Economic (EP)]`.
    #[serde(default)]
    pub ar_visited_regions_by_ap: [u8; 3],
    /// Temporary AR-scoped Squadron construction discount (EV_04 South Sea Speculation Bonus: -2 MP).
    #[serde(default)]
    pub ar_squadron_cost_discount: u8,
    /// Temporary AR-scoped -1 DP discount for Britain unflagging FR spaces in Spain/Austria (EV_17 Pacte de Famille).
    #[serde(default)]
    pub ar_spain_austria_unflag_discount: bool,
    /// Temporary AR-scoped -1 EP discount for unflagging opponent Markets in India (Silk / Textiles Advantages).
    #[serde(default)]
    pub ar_india_unflag_discount: u8,
    #[serde(default)]
    pub ar_india_unflag_source: Option<String>,
    /// Temporary AR-scoped -1 EP discount for unflagging opponent Markets in the Caribbean (Fruit / Rum Advantages).
    #[serde(default)]
    pub ar_caribbean_unflag_discount: u8,
    #[serde(default)]
    pub ar_caribbean_unflag_source: Option<String>,
    /// Temporary AR-scoped -1 EP discount for unflagging opponent Markets in North America (Wheat Advantage).
    #[serde(default)]
    pub ar_na_unflag_discount: u8,
    #[serde(default)]
    pub ar_na_unflag_source: Option<String>,
    /// Temporary AR-scoped -1 DP discount for Britain unflagging FR spaces in Prussia/German States/Russia (M-16 Charles Hanbury Williams).
    #[serde(default)]
    pub ar_ch_williams_discount: bool,
    /// Turn-scoped Global Demand commodity marked by M-21 Townshend Acts (gives -1 EP unflag discount on that commodity's Markets this turn).
    #[serde(default)]
    pub turn_townshend_commodity: Option<Commodity>,
    /// Turn-scoped counter of Debt ignored by Britain when taking Economic AP via M-17 Merchant Banks (max 2 per Peace turn).
    #[serde(default)]
    pub turn_m17_ignored_debt: u8,
    /// Turn-scoped flag: M-8 Bank of England's once-per-turn Economic Event play override used this turn.
    #[serde(default)]
    pub turn_m8_econ_event_used: bool,
    /// Turn-scoped flag: M-25 Marquis de Condorcet's once-per-turn no-Event-icon play override used this turn.
    #[serde(default)]
    pub turn_m25_event_used: bool,
    /// Squadrons parked on the Turn Track (`[Britain, France]`) returning to Navy Box on next Reset Phase (EV_18, EV_25).
    #[serde(default)]
    pub turn_track_squadrons: [u8; 2],

    /// Start-of-Action-Round snapshots for Market anti-chaining, damaged enemy Fort capture,
    /// and Start-of-AR Isolation BFS evaluation.
    #[serde(default)]
    pub ar_start_alignments: Option<Vec<Alignment>>,
    #[serde(default)]
    pub ar_start_squadrons: Option<Vec<Option<Faction>>>,
    #[serde(default)]
    pub ar_start_isolated: Option<Vec<bool>>,

    /// 5-zone Event Card tracker (indexed by `EventCardDef.idx`, 0..41).
    pub card_zones: Vec<CardZone>,
    /// Ordered draw deck (top = last element) for deterministic shuffling/dealing.
    pub draw_deck_order: Vec<usize>,

    /// Permanently removed Ministry cards (e.g., Jacobite Uprisings).
    pub removed_ministries: Vec<bool>,
    /// Ministries already selected during the current Era (to track refresh/availability).
    pub ministries_exhausted_prev_turn: Vec<bool>,
    /// Tracks whether each faction (`[Britain, France]`) has completed the current turn's
    /// Ministry Phase (Step 7a selection on Turns 1/3/5 or Step 7b optional exchange on Turns 2/4/6).
    #[serde(default)]
    pub ministry_phase_done: [bool; 2],
    /// Tracks whether each Ministry slot `[faction][slot]` has already been exchanged during
    /// Step 7b (Turns 2/4/6) so a face-down slot can be swapped at most once per turn.
    #[serde(default)]
    pub ministry_slot_exchanged: [[bool; 2]; 2],

    /// Pending War to resolve if `phase == Phase::WarResolution`.
    pub pending_war: Option<WarCode>,
    /// Pre-dealt War Tiles & public theater counts for the upcoming War Phase (WSS, WAS, SYW, AWI).
    #[serde(default)]
    pub upcoming_war: Option<UpcomingWarState>,
    /// Optional faction using interactive Rule 7.6 blind Basic War Tile setup (set for human player).
    #[serde(default)]
    pub interactive_basic_war_faction: Option<Faction>,
    /// Rule 7.6: Interactive blind sequential Basic War Tile setup awaiting picks / reveal confirmation.
    #[serde(default)]
    pub pending_basic_war_setup: Option<PendingBasicWarSetup>,
    /// Rule 5.6.1: Drawn Bonus War Tile awaiting face-down pick & theater placement by the drawing faction.
    #[serde(default)]
    pub pending_bonus_war_tile: Option<PendingWarTileDraw>,
    /// Event Bonus (e.g., EV_07 Austro-Spanish Rivalry): awaiting choice of which opponent Bonus War Tile
    /// to remove from the upcoming War and return face-down to the opponent's pool.
    #[serde(default)]
    pub pending_opponent_war_tile_removal: Option<PendingOpponentWarTileRemoval>,
    /// Interactive theater-by-theater War Resolution state (populated while resolving a War).
    #[serde(default)]
    pub active_war_resolution: Option<ActiveWarResolutionState>,
    /// Last War net signed VP swing (`after_vp - war_start_vp`, positive = Britain, negative = France).
    pub last_war_vp_swing: i8,
    /// Rule 6.3: Transient Debt Limit overflow / Debt Limit push-down VP notes from the most recent action
    /// (surfaced in both the Action Log and AI AP Audit Ledger).
    #[serde(default)]
    pub last_debt_notes: Vec<String>,

    /// Deterministic PRNG for shuffles, Global Demand draws, and War tile draws.
    pub rng: FastRng,
}

impl GameState {
    /// Initializes a brand-new Turn 1 Imperial Struggle game from static `GameData`.
    pub fn new(data: &GameData, seed: u64) -> Self {
        let mut spaces = Vec::with_capacity(data.spaces.len());
        for sdef in &data.spaces {
            spaces.push(SpaceState {
                alignment: sdef.starting_alignment,
                exhausted: false,
                fort_damaged: false,
                conflict_markers: 0,
                conflict_source: None,
                squadron: None,
                huguenot_marker: false,
            });
        }

        let advantages = vec![AdvantageState::default(); data.advantages.len()];

        // Initial Navy Box & Debt Limit match Vassal SetupStack (Debt Limit = 6,
        // Navy Box: 2 BR squadrons + 1 FR squadron; total pools: 6 BR, 7 FR).
        let br_tracks = FactionTracks {
            treaty_points: 0,
            debt: 0,
            debt_limit: 6,
            navy_box_squadrons: 2,
            unbuilt_squadrons: 4,
            bonus_war_tiles_assigned: 0,
            active_ministries: [None, None],
            ministry_used_this_turn: [false, false],
        };
        let fr_tracks = FactionTracks {
            treaty_points: 0,
            debt: 0,
            debt_limit: 6,
            navy_box_squadrons: 1,
            unbuilt_squadrons: 6,
            bonus_war_tiles_assigned: 0,
            active_ministries: [None, None],
            ministry_used_this_turn: [false, false],
        };

        let mut card_zones = vec![CardZone::FutureEraPool; data.event_cards.len()];
        let mut draw_deck_order = Vec::new();
        for card in &data.event_cards {
            if card.era == Era::Succession {
                card_zones[card.idx] = CardZone::InDrawDeck;
                draw_deck_order.push(card.idx);
            }
        }

        let mut rng = FastRng::new(seed);
        rng.shuffle(&mut draw_deck_order);

        let mut state = Self {
            vp: 15,
            turn: 1,
            era: Era::Succession,
            phase: Phase::TurnSetup,
            winner: None,
            initiative: Faction::France,
            active_player: Faction::France,
            action_round: 0,
            factions: [br_tracks, fr_tracks],
            spaces,
            advantages,
            global_demand: Vec::new(),
            region_awards: [RegionAwardBox::default(); 4],
            byng_marker_owner: None,
            jacobite_victory_markers: 0,
            jacobite_defeated: false,
            available_tiles: Vec::new(),
            discarded_tiles: Vec::new(),
            selected_tile: None,
            turn_tiles: Vec::new(),
            dip_ap: 0,
            mil_ap: 0,
            econ_ap: 0,
            active_major_action: None,
            major_ap_type: None,
            major_ap_remaining: 0,
            minor_ap_type: None,
            minor_ap_remaining: 0,
            minor_ap_used: false,
            bonus_diplomacy: 0,
            bonus_economic: 0,
            bonus_military: 0,
            last_discarded_minor_ap: 0,
            last_discarded_minor_ap_type: None,
            can_play_event: false,
            can_mil_upgrade: false,
            event_played_this_ar: false,
            event_window_closed: false,
            advantage_used_this_ar: false,
            debt_taken_this_ar: 0,
            ar_event_ap_types: Vec::new(),
            ar_visited_regions_by_ap: [0; 3],
            ar_squadron_cost_discount: 0,
            ar_spain_austria_unflag_discount: false,
            ar_india_unflag_discount: 0,
            ar_india_unflag_source: None,
            ar_caribbean_unflag_discount: 0,
            ar_caribbean_unflag_source: None,
            ar_na_unflag_discount: 0,
            ar_na_unflag_source: None,
            ar_ch_williams_discount: false,
            turn_townshend_commodity: None,
            turn_m17_ignored_debt: 0,
            turn_m8_econ_event_used: false,
            turn_m25_event_used: false,
            turn_track_squadrons: [0, 0],
            ar_start_alignments: None,
            ar_start_squadrons: None,
            ar_start_isolated: None,
            card_zones,
            draw_deck_order,
            removed_ministries: vec![false; data.ministry_cards.len()],
            ministries_exhausted_prev_turn: vec![false; data.ministry_cards.len()],
            ministry_phase_done: [false, false],
            ministry_slot_exchanged: [[false, false], [false, false]],
            pending_war: None,
            upcoming_war: None,
            interactive_basic_war_faction: None,
            pending_basic_war_setup: None,
            pending_bonus_war_tile: None,
            pending_opponent_war_tile_removal: None,
            active_war_resolution: None,
            last_war_vp_swing: 0,
            last_debt_notes: Vec::new(),
            rng,
        };

        state.initialize_starting_advantages(data);
        state.setup_upcoming_war(WarCode::Wss, data);
        state
    }

    /// Initializes the upcoming War Display (`WSS`, `WAS`, `SYW`, or `AWI`):
    /// - For non-interactive (AI) factions: auto-deals 1 random Basic War Tile per active regional
    ///   conflict sequentially (4 for WSS/WAS/SYW; 3 for AWI) without pausing.
    /// - For `self.interactive_basic_war_faction` (human player, Rule 7.6): shuffles all 16 Basic War
    ///   Tiles with OS entropy into `pending_basic_war_setup` so the player picks them blindly into
    ///   Theater 1 -> 2 -> 3 -> 4 (or 1 -> 2 -> 3 for AWI) and views them privately once all are placed.
    /// - Per the Living Playbook, deals 1 random WSS Bonus War Tile to France in WSS Position 1
    ///   (Central Europe) so France starts WSS Position 1 with 1 Bonus War Tile (+ its Basic tile).
    pub fn setup_upcoming_war(&mut self, war: WarCode, data: &GameData) {
        let mut br_basic: Vec<usize> = data
            .war_tiles
            .iter()
            .filter(|t| t.is_basic && t.faction == Faction::Britain)
            .map(|t| t.idx)
            .collect();
        let mut fr_basic: Vec<usize> = data
            .war_tiles
            .iter()
            .filter(|t| t.is_basic && t.faction == Faction::France)
            .map(|t| t.idx)
            .collect();
        let mut br_bonus: Vec<usize> = data
            .war_tiles
            .iter()
            .filter(|t| !t.is_basic && t.faction == Faction::Britain && t.war_code == Some(war))
            .map(|t| t.idx)
            .collect();
        let mut fr_bonus: Vec<usize> = data
            .war_tiles
            .iter()
            .filter(|t| !t.is_basic && t.faction == Faction::France && t.war_code == Some(war))
            .map(|t| t.idx)
            .collect();

        if self.interactive_basic_war_faction.is_some() {
            let mut war_rng = FastRng::new(self.rng.next_u64());
            war_rng.mix_os_entropy();
            war_rng.shuffle(&mut br_basic);
            war_rng.shuffle(&mut fr_basic);
            war_rng.shuffle(&mut br_bonus);
            war_rng.shuffle(&mut fr_bonus);
        } else {
            self.rng.shuffle(&mut br_basic);
            self.rng.shuffle(&mut fr_basic);
            self.rng.shuffle(&mut br_bonus);
            self.rng.shuffle(&mut fr_bonus);
        }

        let names = war.theater_names();
        let active_count = war.theater_count();
        let interactive_f = self.interactive_basic_war_faction;
        let mut theaters: [WarTheaterSlot; 4] = Default::default();

        for i in 0..4 {
            let is_used = i < active_count;
            let mut br_t = Vec::new();
            let mut fr_t = Vec::new();
            if is_used {
                if interactive_f != Some(Faction::Britain) {
                    if let Some(tid) = br_basic.pop() {
                        br_t.push(tid);
                    }
                }
                if interactive_f != Some(Faction::France) {
                    if let Some(tid) = fr_basic.pop() {
                        fr_t.push(tid);
                    }
                }
            }
            theaters[i] = WarTheaterSlot {
                position: (i + 1) as u8,
                name: names[i].to_string(),
                is_used,
                britain_tile_count: br_t.len() as u8,
                france_tile_count: fr_t.len() as u8,
                britain_tiles: br_t,
                france_tiles: fr_t,
            };
        }

        self.tracks_mut(Faction::Britain).bonus_war_tiles_assigned = 0;
        self.tracks_mut(Faction::France).bonus_war_tiles_assigned = 0;

        // Living Playbook WSS setup: France starts with 1 Bonus War Tile in Position 1 (Central Europe)
        if war == WarCode::Wss {
            if let Some(bonus_tid) = fr_bonus.pop() {
                theaters[0].france_tiles.push(bonus_tid);
                theaters[0].france_tile_count = theaters[0].france_tiles.len() as u8;
                self.tracks_mut(Faction::France).bonus_war_tiles_assigned = 1;
            }
        }

        self.pending_basic_war_setup = match interactive_f {
            Some(Faction::Britain) => {
                let pool = std::mem::take(&mut br_basic);
                Some(PendingBasicWarSetup {
                    war_code: war,
                    faction: Faction::Britain,
                    face_down_pool: pool,
                    placed_tiles: Vec::new(),
                    required_count: active_count as u8,
                })
            }
            Some(Faction::France) => {
                let pool = std::mem::take(&mut fr_basic);
                Some(PendingBasicWarSetup {
                    war_code: war,
                    faction: Faction::France,
                    face_down_pool: pool,
                    placed_tiles: Vec::new(),
                    required_count: active_count as u8,
                })
            }
            None => None,
        };

        self.upcoming_war = Some(UpcomingWarState {
            war_code: war,
            abbreviation: war.display_abbr().to_string(),
            full_name: war.full_name().to_string(),
            theaters,
            remaining_basic_pool: [br_basic, fr_basic],
            remaining_bonus_pool: [br_bonus, fr_bonus],
        });
    }

    /// Enables interactive Rule 7.6 blind Basic War Tile setup for `human_faction`.
    /// When called at Turn 1 `TurnSetup` (right after `init_game`), re-opens `human_faction`'s
    /// WSS Basic War Tile pool into `pending_basic_war_setup` (shuffled with OS entropy) while
    /// keeping the AI's Basic tiles placed (and France's WSS Living Playbook Bonus tile intact).
    pub fn enable_interactive_basic_war_setup(&mut self, human_faction: Faction, data: &GameData) {
        self.interactive_basic_war_faction = Some(human_faction);
        if self.turn == 1 && self.phase == Phase::TurnSetup && self.pending_basic_war_setup.is_none() {
            self.setup_upcoming_war(WarCode::Wss, data);
        }
    }

    /// Assigns 1 random Bonus War Tile for `faction` into an active theater with `< 3` tiles
    /// (enforcing max 3 War Tiles per player per regional conflict). Returns `true` if assigned.
    pub fn assign_bonus_war_tile(&mut self, faction: Faction, preferred_slot: Option<usize>) -> bool {
        let Some(uw) = &mut self.upcoming_war else {
            return false;
        };
        let f_idx = faction.idx();
        if uw.remaining_bonus_pool[f_idx].is_empty() {
            return false;
        }
        // Choose preferred slot if valid & < 3 tiles, else pick the active theater with the fewest tiles
        let target_idx = preferred_slot
            .filter(|&i| {
                i < 4
                    && uw.theaters[i].is_used
                    && match faction {
                        Faction::Britain => uw.theaters[i].britain_tiles.len() < 3,
                        Faction::France => uw.theaters[i].france_tiles.len() < 3,
                    }
            })
            .or_else(|| {
                (0..4)
                    .filter(|&i| {
                        uw.theaters[i].is_used
                            && match faction {
                                Faction::Britain => uw.theaters[i].britain_tiles.len() < 3,
                                Faction::France => uw.theaters[i].france_tiles.len() < 3,
                            }
                    })
                    .min_by_key(|&i| match faction {
                        Faction::Britain => (uw.theaters[i].britain_tiles.len(), i),
                        Faction::France => (uw.theaters[i].france_tiles.len(), i),
                    })
            });

        let Some(slot_i) = target_idx else {
            return false;
        };
        let Some(tile_idx) = uw.remaining_bonus_pool[f_idx].pop() else {
            return false;
        };

        match faction {
            Faction::Britain => {
                uw.theaters[slot_i].britain_tiles.push(tile_idx);
                uw.theaters[slot_i].britain_tile_count = uw.theaters[slot_i].britain_tiles.len() as u8;
            }
            Faction::France => {
                uw.theaters[slot_i].france_tiles.push(tile_idx);
                uw.theaters[slot_i].france_tile_count = uw.theaters[slot_i].france_tiles.len() as u8;
            }
        }
        self.tracks_mut(faction).bonus_war_tiles_assigned =
            self.tracks(faction).bonus_war_tiles_assigned.saturating_add(1);
        true
    }

    /// Returns all incumbent Bonus War Tile indices currently placed in `theater_idx` for `faction`
    /// (excluding the theater's fixed Basic War Tile).
    pub fn theater_bonus_tiles(&self, faction: Faction, theater_idx: usize, data: &GameData) -> Vec<usize> {
        let Some(uw) = &self.upcoming_war else {
            return Vec::new();
        };
        if theater_idx >= 4 || !uw.theaters[theater_idx].is_used {
            return Vec::new();
        }
        let tiles = match faction {
            Faction::Britain => &uw.theaters[theater_idx].britain_tiles,
            Faction::France => &uw.theaters[theater_idx].france_tiles,
        };
        tiles
            .iter()
            .copied()
            .filter(|&tid| data.war_tiles.get(tid).map_or(false, |wt| !wt.is_basic))
            .collect()
    }

    /// Returns how many Bonus War Tiles `faction` currently has in `theater_idx` (0..=2).
    pub fn theater_bonus_tile_count(&self, faction: Faction, theater_idx: usize, data: &GameData) -> usize {
        self.theater_bonus_tiles(faction, theater_idx, data).len()
    }

    /// Rule 5.6.1: Opens an interactive face-down Bonus War Tile draw from `faction`'s remaining
    /// upcoming War Bonus pool (shuffled with OS entropy so reloaded saves never repeat identical draws).
    /// Step 1 (`is_picked == false`): player picks 1 face-down tile (`Action::PickBonusWarTile`).
    /// Step 2 (`is_picked == true`): tile flips face-up privately and player chooses its theater
    /// (`Action::PlaceBonusWarTile`, enforcing the 2-Bonus-tile overflow rule).
    /// If a pending draw for `faction` is already active (e.g. multi-draw Event), queues it
    /// in `remaining_draws_after`. Returns `true` if started/queued.
    pub fn draw_pending_bonus_war_tile(
        &mut self,
        faction: Faction,
        forced_theater_idx: Option<usize>,
        extra_draws: u8,
        return_phase: Phase,
        data: &GameData,
    ) -> bool {
        if !self.can_assign_bonus_war_tile_checked(faction, data) {
            return false;
        }
        if let Some(ref mut existing) = self.pending_bonus_war_tile {
            if existing.faction == faction {
                existing.remaining_draws_after = existing
                    .remaining_draws_after
                    .saturating_add(1)
                    .saturating_add(extra_draws);
                return true;
            }
        }
        let mut pool = {
            let Some(uw) = &mut self.upcoming_war else {
                return false;
            };
            if uw.remaining_bonus_pool[faction.idx()].is_empty() {
                return false;
            }
            std::mem::take(&mut uw.remaining_bonus_pool[faction.idx()])
        };
        let mut war_rng = FastRng::new(self.rng.next_u64());
        war_rng.mix_os_entropy();
        war_rng.shuffle(&mut pool);
        self.pending_bonus_war_tile = Some(PendingWarTileDraw {
            faction,
            is_picked: false,
            tile_idx: 0,
            face_down_pool: pool,
            forced_theater_idx,
            remaining_draws_after: extra_draws,
            return_phase,
        });
        true
    }

    /// Returns true if `faction` can still receive a Bonus War Tile in the upcoming War
    /// (remaining pool non-empty AND at least one active theater has `< 2` Bonus War Tiles).
    pub fn can_assign_bonus_war_tile_checked(&self, faction: Faction, data: &GameData) -> bool {
        let Some(uw) = &self.upcoming_war else {
            return false;
        };
        let f_idx = faction.idx();
        let has_pool_tile = if !uw.remaining_bonus_pool[f_idx].is_empty() {
            true
        } else if let Some(ref pending) = self.pending_bonus_war_tile {
            pending.faction == faction
                && !pending.is_picked
                && pending.face_down_pool.len() > 1 + pending.remaining_draws_after as usize
        } else {
            false
        };
        if !has_pool_tile {
            return false;
        }
        (0..4).any(|i| uw.theaters[i].is_used && self.theater_bonus_tile_count(faction, i, data) < 2)
    }

    /// Returns true if `faction` can still receive a Bonus War Tile in the upcoming War (< 3 tiles in at least one active theater).
    pub fn can_assign_bonus_war_tile(&self, faction: Faction) -> bool {
        let Some(uw) = &self.upcoming_war else {
            return false;
        };
        let f_idx = faction.idx();
        if uw.remaining_bonus_pool[f_idx].is_empty() {
            return false;
        }
        uw.theaters.iter().any(|th| {
            th.is_used
                && match faction {
                    Faction::Britain => th.britain_tiles.len() < 3,
                    Faction::France => th.france_tiles.len() < 3,
                }
        })
    }

    /// Lists every placed Bonus War Tile belonging to `faction` across active theaters of
    /// `self.upcoming_war`, returning `(theater_idx, tile_slot_idx, tile_id)`.
    /// Strictly filters out Basic War Tiles (`!data.war_tiles[tid].is_basic`).
    pub fn list_placed_bonus_war_tiles(
        &self,
        faction: Faction,
        data: &GameData,
    ) -> Vec<(usize, usize, usize)> {
        let Some(uw) = &self.upcoming_war else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (t_idx, th) in uw.theaters.iter().enumerate() {
            if !th.is_used {
                continue;
            }
            let tiles = match faction {
                Faction::Britain => &th.britain_tiles,
                Faction::France => &th.france_tiles,
            };
            for (slot_idx, &tid) in tiles.iter().enumerate() {
                if data.war_tiles.get(tid).map_or(false, |wt| !wt.is_basic) {
                    out.push((t_idx, slot_idx, tid));
                }
            }
        }
        out
    }

    /// Removes the placed Bonus War Tile at `(theater_idx, tile_slot_idx)` belonging to `opp`
    /// from `self.upcoming_war`, returns it face-down to `remaining_bonus_pool[opp.idx()]`
    /// (shuffled with OS entropy), updates counts, and returns `(theater_name, removed_tile_id)`.
    pub fn remove_placed_bonus_war_tile(
        &mut self,
        opp: Faction,
        theater_idx: usize,
        tile_slot_idx: usize,
        data: &GameData,
    ) -> Result<(String, usize), String> {
        let Some(uw) = &mut self.upcoming_war else {
            return Err("No upcoming War is active.".into());
        };
        let Some(th) = uw.theaters.get_mut(theater_idx) else {
            return Err("Invalid theater index.".into());
        };
        if !th.is_used {
            return Err("Selected theater is not used in this War.".into());
        }
        let tiles = match opp {
            Faction::Britain => &mut th.britain_tiles,
            Faction::France => &mut th.france_tiles,
        };
        let Some(&tid) = tiles.get(tile_slot_idx) else {
            return Err("Invalid War Tile slot index.".into());
        };
        if !data.war_tiles.get(tid).map_or(false, |wt| !wt.is_basic) {
            return Err("Only Bonus War Tiles (never Basic War Tiles) may be removed.".into());
        }
        let removed_tid = tiles.remove(tile_slot_idx);
        let th_name = th.name.clone();
        match opp {
            Faction::Britain => th.britain_tile_count = th.britain_tiles.len() as u8,
            Faction::France => th.france_tile_count = th.france_tiles.len() as u8,
        }
        uw.remaining_bonus_pool[opp.idx()].push(removed_tid);
        self.rng.mix_os_entropy();
        if let Some(uw_shuf) = &mut self.upcoming_war {
            self.rng.shuffle(&mut uw_shuf.remaining_bonus_pool[opp.idx()]);
        }
        let t = self.tracks_mut(opp);
        t.bonus_war_tiles_assigned = t.bonus_war_tiles_assigned.saturating_sub(1);
        Ok((th_name, removed_tid))
    }

    #[inline]
    pub fn tracks(&self, f: Faction) -> &FactionTracks {
        &self.factions[f.idx()]
    }

    #[inline]
    pub fn tracks_mut(&mut self, f: Faction) -> &mut FactionTracks {
        &mut self.factions[f.idx()]
    }

    /// Recomputes aggregate `dip_ap`, `mil_ap`, `econ_ap`, and `active_major_action` from
    /// the authoritative Rule 5.3.2 Major, Minor, and Bonus AP pools.
    pub fn sync_ap_totals(&mut self) {
        if self.minor_ap_used {
            self.minor_ap_remaining = 0;
        }
        let mut dip = self.bonus_diplomacy;
        let mut mil = self.bonus_military;
        let mut econ = self.bonus_economic;
        if let Some(maj_t) = self.major_ap_type {
            match maj_t {
                ApType::Diplomacy => dip = dip.saturating_add(self.major_ap_remaining),
                ApType::Military => mil = mil.saturating_add(self.major_ap_remaining),
                ApType::Economic => econ = econ.saturating_add(self.major_ap_remaining),
            }
        }
        if let Some(min_t) = self.minor_ap_type {
            if !self.minor_ap_used {
                match min_t {
                    ApType::Diplomacy => dip = dip.saturating_add(self.minor_ap_remaining),
                    ApType::Military => mil = mil.saturating_add(self.minor_ap_remaining),
                    ApType::Economic => econ = econ.saturating_add(self.minor_ap_remaining),
                }
            }
        }
        self.dip_ap = dip;
        self.mil_ap = mil;
        self.econ_ap = econ;
        if self.major_ap_type.is_some() {
            self.active_major_action = self.major_ap_type;
        }
    }

    /// Clears all Major, Minor, Bonus, and aggregate AP pools (called at EndActionRound).
    pub fn clear_ap_pools(&mut self) {
        self.dip_ap = 0;
        self.mil_ap = 0;
        self.econ_ap = 0;
        self.active_major_action = None;
        self.major_ap_type = None;
        self.major_ap_remaining = 0;
        self.minor_ap_type = None;
        self.minor_ap_remaining = 0;
        self.minor_ap_used = false;
        self.bonus_diplomacy = 0;
        self.bonus_economic = 0;
        self.bonus_military = 0;
        self.ar_visited_regions_by_ap = [0; 3];
    }

    /// Rule 5.3.4: Returns `+1` if spending `ap_type` in `region` enters a 2nd, 3rd, or 4th
    /// distinct top-level map Region for that AP type during the current Action Round;
    /// returns `0` for the 1st Region, re-entering an already-visited Region of that AP type,
    /// or non-map/non-regional actions.
    #[inline]
    pub fn multi_region_surcharge(&self, ap_type: ApType, region: Region) -> u8 {
        let bit = region.bit();
        if bit == 0 {
            return 0;
        }
        let mask = self.ar_visited_regions_by_ap[ap_type.idx()];
        if mask != 0 && (mask & bit) == 0 {
            1
        } else {
            0
        }
    }

    /// Rule 5.3.4: Marks `region` as visited for `ap_type` during the current Action Round
    /// (never affects other AP types and ignores non-map regions).
    #[inline]
    pub fn record_ap_region_visit(&mut self, ap_type: ApType, region: Region) {
        let bit = region.bit();
        if bit != 0 {
            self.ar_visited_regions_by_ap[ap_type.idx()] |= bit;
        }
    }

    /// Adds splittable bonus/Event AP of `ap_type` into `bonus_*` (or directly into legacy totals
    /// when called outside an active tile draft in standalone tests).
    pub fn add_bonus_ap(&mut self, ap_type: ApType, amount: u8) {
        if amount == 0 {
            return;
        }
        let pools_active = self.major_ap_type.is_some()
            || self.minor_ap_type.is_some()
            || (self.dip_ap == self.bonus_diplomacy
                && self.mil_ap == self.bonus_military
                && self.econ_ap == self.bonus_economic);
        if pools_active {
            match ap_type {
                ApType::Diplomacy => self.bonus_diplomacy = self.bonus_diplomacy.saturating_add(amount),
                ApType::Military => self.bonus_military = self.bonus_military.saturating_add(amount),
                ApType::Economic => self.bonus_economic = self.bonus_economic.saturating_add(amount),
            }
            self.sync_ap_totals();
        } else {
            match ap_type {
                ApType::Diplomacy => self.dip_ap = self.dip_ap.saturating_add(amount),
                ApType::Military => self.mil_ap = self.mil_ap.saturating_add(amount),
                ApType::Economic => self.econ_ap = self.econ_ap.saturating_add(amount),
            }
        }
    }

    /// Credits Rule 6.1 Debt, Rule 9.1 Treaty Points, or Ministry AP to the appropriate pool:
    /// - If `ap_type` matches `major_ap_type` (including when Major & Minor share the same type),
    ///   credits `major_ap_remaining` so it is NOT subject to single-expenditure discard.
    /// - Else if `ap_type` matches `minor_ap_type` and `!minor_ap_used`, credits `minor_ap_remaining`.
    /// - Otherwise credits `bonus_*`.
    pub fn add_ap_to_pool(&mut self, ap_type: ApType, amount: u8) {
        if amount == 0 {
            return;
        }
        if self.major_ap_type == Some(ap_type) {
            self.major_ap_remaining = self.major_ap_remaining.saturating_add(amount);
            self.sync_ap_totals();
        } else if self.minor_ap_type == Some(ap_type) && !self.minor_ap_used {
            self.minor_ap_remaining = self.minor_ap_remaining.saturating_add(amount);
            self.sync_ap_totals();
        } else {
            self.add_bonus_ap(ap_type, amount);
        }
    }

    /// Reconstructs separate Major/Minor/Bonus pools when loading a pre-Rule-5.3.2 save file.
    pub fn restore_legacy_ap_pools(&mut self, data: &GameData) {
        if self.major_ap_type.is_some() || self.minor_ap_type.is_some() {
            return;
        }
        if !matches!(self.phase, Phase::ActionRoundPlayEvent | Phase::ActionRoundSpendAp) {
            return;
        }
        let mut rem_dip = self.dip_ap;
        let mut rem_mil = self.mil_ap;
        let mut rem_econ = self.econ_ap;
        if let Some(tid) = self.selected_tile {
            if let Some(tdef) = data.investment_tiles.get(tid) {
                let take = |t: ApType, rd: &mut u8, rm: &mut u8, re: &mut u8, cap: u8| -> u8 {
                    let slot = match t {
                        ApType::Diplomacy => rd,
                        ApType::Military => rm,
                        ApType::Economic => re,
                    };
                    let taken = (*slot).min(cap);
                    *slot -= taken;
                    taken
                };
                self.major_ap_type = Some(tdef.major_action);
                self.minor_ap_type = Some(tdef.minor_action);
                self.major_ap_remaining = take(
                    tdef.major_action,
                    &mut rem_dip,
                    &mut rem_mil,
                    &mut rem_econ,
                    tdef.ap_for(tdef.major_action),
                );
                let min_taken = take(
                    tdef.minor_action,
                    &mut rem_dip,
                    &mut rem_mil,
                    &mut rem_econ,
                    tdef.ap_for(tdef.minor_action),
                );
                self.minor_ap_remaining = min_taken;
                self.minor_ap_used = min_taken == 0 && tdef.ap_for(tdef.minor_action) > 0;
                self.bonus_diplomacy = rem_dip;
                self.bonus_military = rem_mil;
                self.bonus_economic = rem_econ;
                self.sync_ap_totals();
                return;
            }
        }
        self.bonus_diplomacy = rem_dip;
        self.bonus_military = rem_mil;
        self.bonus_economic = rem_econ;
    }

    #[inline]
    pub fn available_debt(&self, f: Faction) -> i16 {
        let t = self.tracks(f);
        t.debt_limit as i16 - t.debt as i16
    }

    /// Adjusts VP on the official Imperial Struggle track (negative favors Britain toward 0 Auto Win;
    /// positive favors France toward 30 Auto Win) without clamping to 0..=30 (allowing overflow past 0 or 30).
    /// Immediately checks sudden-death victory thresholds (`<= 0` Britain, `>= 30` France).
    pub fn adjust_vp(&mut self, delta_for_france: i8) {
        self.vp = self.vp.saturating_add(delta_for_france as i16);
        if self.vp <= 0 {
            self.phase = Phase::GameOver;
            self.winner = Some(Faction::Britain);
        } else if self.vp >= 30 {
            self.phase = Phase::GameOver;
            self.winner = Some(Faction::France);
        }
    }

    /// Adjusts VP (negative = Britain toward 0, positive = France toward 30) without triggering
    /// immediate mid-phase `GameOver` (used during Peace Turn Scoring so all 3 Scoring Steps,
    /// Ministry triggers, and Debt Limit penalties complete before Step 13 Victory Check).
    pub fn adjust_vp_deferred(&mut self, delta_for_france: i8) {
        self.vp = self.vp.saturating_add(delta_for_france as i16);
    }

    /// Adjusts VP relative to `faction` (positive = good for `faction`: Britain subtracts toward 0,
    /// France adds toward 30) without mid-phase `GameOver`.
    pub fn score_vp_for_deferred(&mut self, faction: Faction, amount: i8) {
        match faction {
            Faction::Britain => self.adjust_vp_deferred(-amount),
            Faction::France => self.adjust_vp_deferred(amount),
        }
    }

    /// Adjusts VP relative to the given `faction` (positive = good for `faction`: Britain subtracts
    /// toward 0, France adds toward 30).
    pub fn score_vp_for(&mut self, faction: Faction, amount: i8) {
        match faction {
            Faction::Britain => self.adjust_vp(-amount),
            Faction::France => self.adjust_vp(amount),
        }
    }

    /// Rule 6.3: Adds forced Debt to `faction` while strictly enforcing the hard cap
    /// `0 <= current_debt <= debt_limit`. Clamps `debt` at `debt_limit` and immediately
    /// awards 1 VP to the opponent for every overflow point that cannot fit under `debt_limit`
    /// (unless blocked by M-19 James Watt). Returns `(debt_added, overflow_vp_awarded)`.
    pub fn add_debt(&mut self, faction: Faction, amount: u8, data: &GameData) -> (u8, u8) {
        self.add_debt_internal(faction, amount, false, data)
    }

    /// Deferred-VP variant of `add_debt` used during Peace Step 12 Scoring (so Sudden-Death VP
    /// is checked cleanly in Peace Step 13 after all scoring steps finish).
    pub fn add_debt_deferred(&mut self, faction: Faction, amount: u8, data: &GameData) -> (u8, u8) {
        self.add_debt_internal(faction, amount, true, data)
    }

    fn add_debt_internal(
        &mut self,
        faction: Faction,
        amount: u8,
        deferred_vp: bool,
        data: &GameData,
    ) -> (u8, u8) {
        if amount == 0 {
            return (0, 0);
        }
        let has_james_watt = self.has_active_ministry(faction, "M-19", data);
        let prev = self.tracks(faction).debt;
        let limit = self.tracks(faction).debt_limit;
        let new_raw = prev.saturating_add(amount);
        let clamped = new_raw.min(limit);
        let added = clamped.saturating_sub(prev);
        let overflow = new_raw.saturating_sub(limit);
        self.tracks_mut(faction).debt = clamped;

        if overflow > 0 {
            if has_james_watt {
                self.reveal_ministry(faction, "M-19", data);
                self.last_debt_notes.push(format!(
                    "Rule 6.3 Debt Limit: {:?} Debt clamped at limit {} (+{} overflow blocked by M-19 James Watt, 0 VP lost)",
                    faction, limit, overflow
                ));
                return (added, 0);
            } else {
                if deferred_vp {
                    self.score_vp_for_deferred(faction.opponent(), overflow as i8);
                } else {
                    self.score_vp_for(faction.opponent(), overflow as i8);
                }
                self.last_debt_notes.push(format!(
                    "Rule 6.3 Debt Limit Overflow: {:?} Debt clamped at {} (+{} overflow → {:?} gains +{} VP)",
                    faction,
                    limit,
                    overflow,
                    faction.opponent(),
                    overflow
                ));
                return (added, overflow);
            }
        }
        (added, 0)
    }

    /// Rule 6.3: Reduces `faction`'s `debt_limit` by `amount` (floored at 0).
    /// If the new `debt_limit` drops below `current_debt`, pushes `current_debt` down to equal
    /// `debt_limit` and immediately awards 1 VP to the opponent for each point pushed down
    /// (unless blocked by M-19 James Watt). Returns `(limit_reduced, pushdown_vp_awarded)`.
    pub fn reduce_debt_limit(&mut self, faction: Faction, amount: u8, data: &GameData) -> (u8, u8) {
        if amount == 0 {
            return (0, 0);
        }
        let has_james_watt = self.has_active_ministry(faction, "M-19", data);
        let old_limit = self.tracks(faction).debt_limit;
        let new_limit = old_limit.saturating_sub(amount);
        let limit_reduced = old_limit.saturating_sub(new_limit);
        self.tracks_mut(faction).debt_limit = new_limit;

        let old_debt = self.tracks(faction).debt;
        let pushed_down = old_debt.saturating_sub(new_limit);
        if pushed_down > 0 {
            self.tracks_mut(faction).debt = new_limit;
            if has_james_watt {
                self.reveal_ministry(faction, "M-19", data);
                self.last_debt_notes.push(format!(
                    "Rule 6.3 Debt Limit Push-Down: {:?} Debt Limit {} → {}, Debt {} → {} (M-19 James Watt prevents +{} VP loss)",
                    faction, old_limit, new_limit, old_debt, new_limit, pushed_down
                ));
                return (limit_reduced, 0);
            } else {
                self.score_vp_for(faction.opponent(), pushed_down as i8);
                self.last_debt_notes.push(format!(
                    "Rule 6.3 Debt Limit Push-Down: {:?} Debt Limit {} → {}, Debt {} → {} → {:?} gains +{} VP",
                    faction,
                    old_limit,
                    new_limit,
                    old_debt,
                    new_limit,
                    faction.opponent(),
                    pushed_down
                ));
                return (limit_reduced, pushed_down);
            }
        }
        (limit_reduced, 0)
    }

    pub fn reduce_debt(&mut self, faction: Faction, amount: u8) -> u8 {
        let t = self.tracks_mut(faction);
        let actual = amount.min(t.debt);
        t.debt -= actual;
        actual
    }

    pub fn hand_cards(&self, faction: Faction) -> Vec<usize> {
        let target = match faction {
            Faction::Britain => CardZone::InBritainHand,
            Faction::France => CardZone::InFranceHand,
        };
        self.card_zones
            .iter()
            .enumerate()
            .filter_map(|(i, &z)| if z == target { Some(i) } else { None })
            .collect()
    }

    pub fn has_active_ministry(&self, faction: Faction, ministry_id: &str, data: &GameData) -> bool {
        self.tracks(faction)
            .active_ministries
            .iter()
            .flatten()
            .any(|slot| data.ministry_cards[slot.ministry_idx].id == ministry_id)
    }

    /// Marks the active Ministry card matching `ministry_id` as face-up (`is_revealed = true`).
    /// Returns `true` if `faction` has that Ministry active.
    pub fn reveal_ministry(&mut self, faction: Faction, ministry_id: &str, data: &GameData) -> bool {
        let slots = &mut self.tracks_mut(faction).active_ministries;
        for slot in slots.iter_mut().flatten() {
            if data.ministry_cards[slot.ministry_idx].id == ministry_id {
                slot.is_revealed = true;
                return true;
            }
        }
        false
    }

    pub fn has_keyword(&self, faction: Faction, keyword: &str, data: &GameData) -> bool {
        self.tracks(faction)
            .active_ministries
            .iter()
            .flatten()
            .any(|slot| {
                data.ministry_cards[slot.ministry_idx]
                    .keywords
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(keyword))
            })
    }

    /// Reveals ALL active Ministry cards belonging to `faction` that carry `keyword` (Rule 7.1.3).
    /// Returns `true` if at least one matching Ministry card was found.
    pub fn reveal_keyword_ministry(
        &mut self,
        faction: Faction,
        keyword: &str,
        data: &GameData,
    ) -> bool {
        let mut revealed_any = false;
        let slots = &mut self.tracks_mut(faction).active_ministries;
        for slot in slots.iter_mut().flatten() {
            if data.ministry_cards[slot.ministry_idx]
                .keywords
                .iter()
                .any(|k| k.eq_ignore_ascii_case(keyword))
            {
                slot.is_revealed = true;
                revealed_any = true;
            }
        }
        revealed_any
    }

    /// Initializes starting Advantage Tile placement at Turn 1 setup:
    /// Britain starts with `Wheat` and France starts with `Algonquin Raids` face-up and ready
    /// on their respective player mats (`is_face_up = true, acquired_this_turn = false, is_exhausted = false`),
    /// while all other Advantages begin unowned on their board pentagons.
    pub fn initialize_starting_advantages(&mut self, data: &GameData) {
        for adv in &mut self.advantages {
            *adv = AdvantageState::default();
        }
        if let Some(&wheat_idx) = data.advantage_by_name.get("Wheat") {
            self.advantages[wheat_idx] = AdvantageState {
                owner: Some(Faction::Britain),
                is_face_up: true,
                acquired_this_turn: false,
                is_exhausted: false,
            };
        }
        if let Some(&algonquin_idx) = data.advantage_by_name.get("Algonquin Raids") {
            self.advantages[algonquin_idx] = AdvantageState {
                owner: Some(Faction::France),
                is_face_up: true,
                acquired_this_turn: false,
                is_exhausted: false,
            };
        }
    }

    /// Rule 8.1: Returns `true` if `adv_idx` is currently owned by a faction AND at least one of
    /// its connected spaces contains a Conflict marker (`conflict_markers > 0`), suspending
    /// activation without stripping ownership.
    pub fn is_advantage_suspended(&self, adv_idx: usize, data: &GameData) -> bool {
        let Some(st) = self.advantages.get(adv_idx) else {
            return false;
        };
        if st.owner.is_none() {
            return false;
        }
        data.advantages
            .get(adv_idx)
            .map_or(false, |adv| {
                adv.linked_spaces
                    .iter()
                    .any(|&s_idx| self.spaces[s_idx].conflict_markers > 0)
            })
    }

    /// Recomputes ownership of all 22 Advantage tiles from current board space control (Rule 8.1):
    /// - Claiming an unowned Advantage Tile requires controlling ALL (`iter().all(...)`) connected
    ///   `linked_spaces` AND having NONE of them Conflicted (`conflict_markers == 0`).
    /// - Keeping an ALREADY OWNED Advantage Tile: if a connected space receives a Conflict marker
    ///   while still flagged by the owner, the Advantage Tile REMAINS with its owner (suspended via
    ///   `is_advantage_suspended` until the Conflict marker is removed — NOT returned to the map
    ///   unless a linked flag is actually removed/flipped away!).
    /// - Earning/claiming an Advantage moves it face-up onto the owner's player mat with
    ///   `is_face_up = true` and `acquired_this_turn = true` (Rule 8.2: cannot be activated during the AR acquired).
    /// - Losing an Advantage (a linked flag is removed/flipped away) returns it to its board pentagon
    ///   (`owner = None, is_face_up = false, acquired_this_turn = false`) while preserving `is_exhausted`.
    pub fn recompute_advantage_owners(&mut self, data: &GameData) {
        for adv in &data.advantages {
            let cur_owner = self.advantages[adv.idx].owner;
            let all_flagged_by = |f: Faction| -> bool {
                let align = Alignment::from_faction(f);
                !adv.linked_spaces.is_empty()
                    && adv
                        .linked_spaces
                        .iter()
                        .all(|&s_idx| self.spaces[s_idx].alignment == align)
            };
            let any_conflicted = adv
                .linked_spaces
                .iter()
                .any(|&s_idx| self.spaces[s_idx].conflict_markers > 0);

            let new_owner = if let Some(owner) = cur_owner {
                // Rule 8.1: Owner retains the Advantage as long as all linked spaces remain flagged by them
                // (even if a linked space is Conflicted -> suspended, NOT returned to the map!)
                if all_flagged_by(owner) {
                    Some(owner)
                } else if !any_conflicted && all_flagged_by(owner.opponent()) {
                    Some(owner.opponent())
                } else {
                    None
                }
            } else if any_conflicted {
                // Section 3.8(b): Cannot CLAIM an Advantage while any linked space has a Conflict marker
                None
            } else if all_flagged_by(Faction::Britain) {
                Some(Faction::Britain)
            } else if all_flagged_by(Faction::France) {
                Some(Faction::France)
            } else {
                None
            };

            let st = &mut self.advantages[adv.idx];
            if st.owner != new_owner {
                st.owner = new_owner;
                if new_owner.is_some() {
                    st.is_face_up = true;
                    st.acquired_this_turn = true;
                } else {
                    st.is_face_up = false;
                    st.acquired_this_turn = false;
                }
                // Preserve `st.is_exhausted` across mid-turn ownership loss/return until Reset Phase!
            }
        }
    }

    /// Returns the currently active (face-up) Regional Award tile for `region`, if any.
    /// On Turns 1/3/5 this is the Top slot; on Turns 2/4/6 (after Top is removed) this is the Bottom slot.
    pub fn active_revealed_award(&self, region: Region) -> Option<AwardTileKind> {
        let idx = region.idx()?;
        let bx = self.region_awards[idx];
        if let Some(top) = bx.top {
            if top.is_revealed {
                return Some(top.tile);
            }
        }
        if let Some(bot) = bx.bottom {
            if bot.is_revealed {
                return Some(bot.tile);
            }
        }
        None
    }

    /// Counts squadrons belonging to `faction` currently deployed on the map (optionally in a region).
    pub fn count_deployed_squadrons(
        &self,
        faction: Faction,
        region: Option<crate::data::Region>,
        data: &GameData,
    ) -> u8 {
        data.map_space_indices
            .iter()
            .filter(|&&idx| {
                data.spaces[idx].category == SpaceCategory::Naval
                    && self.spaces[idx].squadron == Some(faction)
                    && region.map_or(true, |r| data.spaces[idx].region == r)
            })
            .count() as u8
    }
}

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Faction {
    Britain,
    France,
}

impl Faction {
    #[inline]
    pub fn opponent(self) -> Self {
        match self {
            Faction::Britain => Faction::France,
            Faction::France => Faction::Britain,
        }
    }

    #[inline]
    pub fn idx(self) -> usize {
        match self {
            Faction::Britain => 0,
            Faction::France => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Alignment {
    Neutral,
    Britain,
    France,
    Spain,
    Usa,
}

impl Alignment {
    pub fn from_faction(f: Faction) -> Self {
        match f {
            Faction::Britain => Alignment::Britain,
            Faction::France => Alignment::France,
        }
    }

    pub fn to_faction(self) -> Option<Faction> {
        match self {
            Alignment::Britain => Some(Faction::Britain),
            Alignment::France => Some(Faction::France),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "Britain" => Alignment::Britain,
            "France" => Alignment::France,
            "Spain" => Alignment::Spain,
            "Usa" | "USA" => Alignment::Usa,
            _ => Alignment::Neutral,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Era {
    Succession,
    Empire,
    Revolution,
}

impl Era {
    pub fn parse(s: &str) -> Self {
        match s {
            "Empire" => Era::Empire,
            "Revolution" => Era::Revolution,
            _ => Era::Succession,
        }
    }

    pub fn for_turn(turn: u8) -> Self {
        match turn {
            1 | 2 => Era::Succession,
            3 | 4 => Era::Empire,
            _ => Era::Revolution,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Region {
    NorthAmerica,
    Europe,
    Caribbean,
    India,
    TrackGeneralRecords,
    TrackTurn,
    TrackGlobalDemand,
}

impl Region {
    pub const MAP_REGIONS: [Region; 4] = [
        Region::NorthAmerica,
        Region::Europe,
        Region::Caribbean,
        Region::India,
    ];

    pub fn parse(s: &str) -> Self {
        match s {
            "North_America" | "North America" => Region::NorthAmerica,
            "Europe" => Region::Europe,
            "Caribbean" => Region::Caribbean,
            "India" => Region::India,
            "Track_General_Records" => Region::TrackGeneralRecords,
            "Track_Turn" => Region::TrackTurn,
            _ => Region::TrackGlobalDemand,
        }
    }

    pub fn is_map_region(self) -> bool {
        matches!(
            self,
            Region::NorthAmerica | Region::Europe | Region::Caribbean | Region::India
        )
    }

    pub fn idx(self) -> Option<usize> {
        match self {
            Region::NorthAmerica => Some(0),
            Region::Europe => Some(1),
            Region::Caribbean => Some(2),
            Region::India => Some(3),
            _ => None,
        }
    }

    /// Bitmask for Rule 5.3.4 per-AP-type visited region tracking (non-zero for the 4 map regions).
    #[inline]
    pub fn bit(self) -> u8 {
        match self {
            Region::NorthAmerica => 1 << 0,
            Region::Europe => 1 << 1,
            Region::Caribbean => 1 << 2,
            Region::India => 1 << 3,
            _ => 0,
        }
    }

    #[inline]
    pub fn display_name(self) -> &'static str {
        match self {
            Region::NorthAmerica => "North America",
            Region::Europe => "Europe",
            Region::Caribbean => "Caribbean",
            Region::India => "India",
            Region::TrackGeneralRecords => "General Records Track",
            Region::TrackTurn => "Turn Track",
            Region::TrackGlobalDemand => "Global Demand Track",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpaceCategory {
    Political,
    Market,
    Territory,
    Fort,
    Naval,
    Track,
}

/// Alias for `SpaceCategory` matching tabletop rule terminology (`SpaceType::Territory`, `SpaceType::Fort`, etc.).
pub type SpaceType = SpaceCategory;

impl SpaceCategory {
    pub fn parse(s: &str) -> Self {
        match s {
            "Political" => SpaceCategory::Political,
            "Market" => SpaceCategory::Market,
            "Territory" => SpaceCategory::Territory,
            "Fort" => SpaceCategory::Fort,
            "Naval" => SpaceCategory::Naval,
            _ => SpaceCategory::Track,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpaceSubCategory {
    Alliance,
    Prestige,
    AlliancePrestige,
    LocalAlliance,
    Territory,
    Market,
    Fort,
    Naval,
    GeneralRecords,
    PeaceTurn,
    WarTurn,
    Initiative,
    GlobalDemand,
}

impl SpaceSubCategory {
    pub fn parse(s: &str) -> Self {
        match s {
            "Alliance" => SpaceSubCategory::Alliance,
            "Prestige" => SpaceSubCategory::Prestige,
            "Alliance_Prestige" => SpaceSubCategory::AlliancePrestige,
            "Local_Alliance" => SpaceSubCategory::LocalAlliance,
            "Territory" => SpaceSubCategory::Territory,
            "Market" => SpaceSubCategory::Market,
            "Fort" => SpaceSubCategory::Fort,
            "Naval" => SpaceSubCategory::Naval,
            "General_Records" => SpaceSubCategory::GeneralRecords,
            "Peace_Turn" => SpaceSubCategory::PeaceTurn,
            "War_Turn" => SpaceSubCategory::WarTurn,
            "Initiative" => SpaceSubCategory::Initiative,
            _ => SpaceSubCategory::GlobalDemand,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Commodity {
    Furs,
    Spice,
    Fish,
    Tobacco,
    Sugar,
    Cotton,
}

impl Commodity {
    pub const ALL: [Commodity; 6] = [
        Commodity::Furs,
        Commodity::Spice,
        Commodity::Fish,
        Commodity::Tobacco,
        Commodity::Sugar,
        Commodity::Cotton,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "Furs" | "Fur" => Some(Commodity::Furs),
            "Spice" => Some(Commodity::Spice),
            "Fish" => Some(Commodity::Fish),
            "Tobacco" => Some(Commodity::Tobacco),
            "Sugar" => Some(Commodity::Sugar),
            "Cotton" => Some(Commodity::Cotton),
            _ => None,
        }
    }

    /// Global Demand scoring reward `(vp_swing, tp_gain, debt_delta)` by Era,
    /// matching the exact printed Global Demand Display Table on `board_map.png`.
    /// `debt_delta < 0` reduces Debt (`-1 Debt`); `debt_delta > 0` increases Debt (`+1 Debt`).
    pub fn demand_reward(self, era: Era) -> (i8, u8, i8) {
        match (self, era) {
            // Furs: Succession 2 VP / +1 TRP | Empire 2 VP / +1 TRP | Revolution 1 VP
            (Commodity::Furs, Era::Succession) => (2, 1, 0),
            (Commodity::Furs, Era::Empire) => (2, 1, 0),
            (Commodity::Furs, Era::Revolution) => (1, 0, 0),

            // Spice: Succession 1 VP / -1 Debt | Empire 2 VP / -1 Debt | Revolution 3 VP / -1 Debt
            (Commodity::Spice, Era::Succession) => (1, 0, -1),
            (Commodity::Spice, Era::Empire) => (2, 0, -1),
            (Commodity::Spice, Era::Revolution) => (3, 0, -1),

            // Fish: Succession 2 VP / +1 Debt | Empire 2 VP | Revolution 2 VP
            (Commodity::Fish, Era::Succession) => (2, 0, 1),
            (Commodity::Fish, Era::Empire) => (2, 0, 0),
            (Commodity::Fish, Era::Revolution) => (2, 0, 0),

            // Tobacco: Succession 3 VP / +1 Debt | Empire 2 VP / +1 Debt | Revolution 1 VP / +1 Debt
            (Commodity::Tobacco, Era::Succession) => (3, 0, 1),
            (Commodity::Tobacco, Era::Empire) => (2, 0, 1),
            (Commodity::Tobacco, Era::Revolution) => (1, 0, 1),

            // Sugar: Succession 2 VP | Empire 3 VP / +1 TRP | Revolution 3 VP
            (Commodity::Sugar, Era::Succession) => (2, 0, 0),
            (Commodity::Sugar, Era::Empire) => (3, 1, 0),
            (Commodity::Sugar, Era::Revolution) => (3, 0, 0),

            // Cotton: Succession 2 VP / +1 TRP | Empire 2 VP / +1 TRP | Revolution 3 VP
            (Commodity::Cotton, Era::Succession) => (2, 1, 0),
            (Commodity::Cotton, Era::Empire) => (2, 1, 0),
            (Commodity::Cotton, Era::Revolution) => (3, 0, 0),
        }
    }

    pub fn format_demand_reward(self, era: Era) -> String {
        let (vp, trp, debt_delta) = self.demand_reward(era);
        let mut parts = Vec::new();
        if vp != 0 {
            parts.push(format!("{} VP", vp));
        }
        if trp > 0 {
            parts.push(format!("+{} TRP", trp));
        }
        if debt_delta < 0 {
            parts.push(format!("{} Debt", debt_delta));
        } else if debt_delta > 0 {
            parts.push(format!("+{} Debt", debt_delta));
        }
        parts.join(" / ")
    }

    pub fn image_file(self) -> &'static str {
        match self {
            Commodity::Furs => "Assets/Tiles/GD_Furs.png",
            Commodity::Spice => "Assets/Tiles/GD_Spice.png",
            Commodity::Fish => "Assets/Tiles/GD_Fish.png",
            Commodity::Tobacco => "Assets/Tiles/GD_Tobacco.png",
            Commodity::Sugar => "Assets/Tiles/GD_Sugar.png",
            Commodity::Cotton => "Assets/Tiles/GD_Cotton.png",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ApType {
    Diplomacy,
    Military,
    Economic,
}

impl ApType {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "Diplomacy" => Some(ApType::Diplomacy),
            "Military" => Some(ApType::Military),
            "Economic" => Some(ApType::Economic),
            _ => None,
        }
    }

    #[inline]
    pub fn idx(self) -> usize {
        match self {
            ApType::Diplomacy => 0,
            ApType::Military => 1,
            ApType::Economic => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WarCode {
    Wss,
    Was,
    SevenYears,
    Awi,
}

impl WarCode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "WSS" => Some(WarCode::Wss),
            "WAS" => Some(WarCode::Was),
            "7YW" => Some(WarCode::SevenYears),
            "AWI" => Some(WarCode::Awi),
            _ => None,
        }
    }

    pub fn code_str(self) -> &'static str {
        match self {
            WarCode::Wss => "WSS",
            WarCode::Was => "WAS",
            WarCode::SevenYears => "7YW",
            WarCode::Awi => "AWI",
        }
    }

    /// Standard UI abbreviation for the War Display (`WSS`, `WAS`, `SYW`, `AWI`).
    pub fn display_abbr(self) -> &'static str {
        match self {
            WarCode::Wss => "WSS",
            WarCode::Was => "WAS",
            WarCode::SevenYears => "SYW",
            WarCode::Awi => "AWI",
        }
    }

    pub fn full_name(self) -> &'static str {
        match self {
            WarCode::Wss => "War of the Spanish Succession",
            WarCode::Was => "War of the Austrian Succession",
            WarCode::SevenYears => "Seven Years' War",
            WarCode::Awi => "American War of Independence",
        }
    }

    /// Exact 4 regional conflict display names (Positions 1..=4) for each War Phase.
    pub fn theater_names(self) -> [&'static str; 4] {
        match self {
            WarCode::Wss => [
                "Central Europe",
                "Spain",
                "Queen Anne's War",
                "Jacobite Rebellion",
            ],
            WarCode::Was => [
                "Central Europe",
                "King George's War",
                "First Carnatic War",
                "Jacobite Rebellion",
            ],
            WarCode::SevenYears => [
                "Atlantic Dominance",
                "Third Carnatic War",
                "French & Indian War",
                "Prussia's Wars",
            ],
            WarCode::Awi => [
                "American Revolution",
                "Mysore War",
                "Antilles War",
                "Not Used",
            ],
        }
    }

    /// Standard Imperial Struggle Turn Track war schedule:
    /// WSS after Turn 1, WAS after Turn 3, SYW (7YW) after Turn 4, AWI after Turn 5.
    pub fn after_turn(turn: u8) -> Option<Self> {
        match turn {
            1 => Some(WarCode::Wss),
            3 => Some(WarCode::Was),
            4 => Some(WarCode::SevenYears),
            5 => Some(WarCode::Awi),
            _ => None,
        }
    }

    /// Returns the next upcoming War Phase being prepared during Peace Turn `turn` (`1..=6`).
    pub fn upcoming_for_turn(turn: u8) -> Option<Self> {
        match turn {
            1 => Some(WarCode::Wss),
            2 | 3 => Some(WarCode::Was),
            4 => Some(WarCode::SevenYears),
            5 => Some(WarCode::Awi),
            _ => None,
        }
    }

    /// Number of active theaters in each War (4 for WSS/WAS/SYW; 3 for AWI where Position 4 is Not Used).
    pub fn theater_count(self) -> usize {
        match self {
            WarCode::Wss => 4,
            WarCode::Was => 4,
            WarCode::SevenYears => 4,
            WarCode::Awi => 3,
        }
    }

    /// Theater IDs matching Vassal `Flag_<War><N>` prototypes (e.g., "WSS1".."WSS4").
    pub fn theater_tags(self) -> Vec<String> {
        (1..=self.theater_count())
            .map(|i| format!("{}{}", self.code_str(), i))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WarTileBonusEffect {
    None,
    OpponentUnflagSpace,
    DamageFortOrReturnSquadron,
    OpponentDebt1,
}

// ---------------------------------------------------------------------------
// Raw JSON Deserialization Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct SpacesFileRaw {
    spaces: Vec<SpaceRaw>,
    missing_vassal_spaces: Vec<MissingVassalSpaceRaw>,
}

#[derive(Debug, Clone, Deserialize)]
struct SpaceRaw {
    id: String,
    name: String,
    region: String,
    category: String,
    sub_category: String,
    control_cost: Option<u8>,
    starting_alignment: String,
    commodity: Option<String>,
    is_prestige: bool,
    era_restriction: Option<String>,
    war_theaters: Vec<String>,
    connected_advantage: Option<String>,
    adjacent_spaces: Vec<String>,
    dashed_connections: Vec<String>,
    center: Point2D,
}

#[derive(Debug, Clone, Deserialize)]
struct MissingVassalSpaceRaw {
    name: String,
    #[serde(rename = "type")]
    space_type: String,
    region: String,
    center: Point2D,
    #[serde(default)]
    required_spaces: Vec<String>,
    #[serde(default)]
    image_file: String,
    #[serde(default)]
    face_up_image_file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AwardTileKind {
    /// 1x copy: +3 VP, requires leading region by +2 or more flags
    Award3,
    /// 1x copy: +2 VP, requires leading region by +2 or more flags
    Award2,
    /// 2x copies: +1 VP, requires simple majority (+1 or more flags)
    Award1,
    /// 2x copies: +1 VP + 1 Treaty Point, requires simple majority (+1 or more flags)
    Award1Trp,
    /// 2x copies: 0 VP + 1 Treaty Point, requires simple majority (+1 or more flags)
    Award0Trp,
}

impl AwardTileKind {
    /// Full 8-tile Regional Award Era pool (distributed 2 per region at the start of Turns 1, 3, 5).
    pub const ERA_POOL: [AwardTileKind; 8] = [
        AwardTileKind::Award3,
        AwardTileKind::Award2,
        AwardTileKind::Award1,
        AwardTileKind::Award1,
        AwardTileKind::Award1Trp,
        AwardTileKind::Award1Trp,
        AwardTileKind::Award0Trp,
        AwardTileKind::Award0Trp,
    ];

    pub fn parse_id(id: &str) -> Option<Self> {
        match id {
            "AWARD_3" => Some(Self::Award3),
            "AWARD_2" => Some(Self::Award2),
            "AWARD_1" => Some(Self::Award1),
            "AWARD_1_TRP" => Some(Self::Award1Trp),
            "AWARD_0_TRP" => Some(Self::Award0Trp),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Award3 => "AWARD_3",
            Self::Award2 => "AWARD_2",
            Self::Award1 => "AWARD_1",
            Self::Award1Trp => "AWARD_1_TRP",
            Self::Award0Trp => "AWARD_0_TRP",
        }
    }

    pub fn vp(self) -> i8 {
        match self {
            Self::Award3 => 3,
            Self::Award2 => 2,
            Self::Award1 | Self::Award1Trp => 1,
            Self::Award0Trp => 0,
        }
    }

    pub fn tp(self) -> u8 {
        match self {
            Self::Award1Trp | Self::Award0Trp => 1,
            _ => 0,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Award3 => "3 VP (Req. +2 margin)",
            Self::Award2 => "2 VP (Req. +2 margin)",
            Self::Award1 => "1 VP (Simple majority)",
            Self::Award1Trp => "1 VP + 1 TRP (Simple majority)",
            Self::Award0Trp => "0 VP + 1 TRP (Simple majority)",
        }
    }

    pub fn image_file(self) -> &'static str {
        match self {
            Self::Award3 => "Assets/Counters/Award_3.png",
            Self::Award2 => "Assets/Counters/Award_2.png",
            Self::Award1 => "Assets/Counters/Award_1(x2).png",
            Self::Award1Trp => "Assets/Counters/Award_1 TRP(x2).png",
            Self::Award0Trp => "Assets/Counters/Award_0 TRP(x2).png",
        }
    }

    pub fn min_margin(self) -> u8 {
        match self {
            Self::Award3 | Self::Award2 => 2,
            Self::Award1 | Self::Award1Trp | Self::Award0Trp => 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct AwardTileRaw {
    id: String,
    name: String,
    vp: i8,
    tp: u8,
    min_margin: u8,
    copies: u8,
    #[serde(default)]
    rules_text: String,
}

#[derive(Debug, Clone, Deserialize)]
struct AdvantageTileRaw {
    name: String,
    #[serde(default)]
    required_spaces: Vec<String>,
    #[serde(default)]
    image_file: String,
    #[serde(default)]
    face_up_image_file: String,
}

#[derive(Debug, Clone, Deserialize)]
struct TilesFileRaw {
    investment_tiles: Vec<InvestmentTileRaw>,
    war_tiles: Vec<WarTileRaw>,
    #[serde(default)]
    award_tiles: Vec<AwardTileRaw>,
    #[serde(default)]
    advantage_tiles: Vec<AdvantageTileRaw>,
}

#[derive(Debug, Clone, Deserialize)]
struct InvestmentTileRaw {
    id: String,
    name: String,
    major_action_type: String,
    minor_action_type: String,
    diplomacy_ap: u8,
    military_ap: u8,
    economic_ap: u8,
    major_event: bool,
    allows_military_upgrade: bool,
    bonus_effects: Vec<String>,
    #[serde(default)]
    image_file: String,
}

#[derive(Debug, Clone, Deserialize)]
struct WarTileRaw {
    id: String,
    name: String,
    tile_class: String,
    faction: String,
    war_code: String,
    strength: i8,
    bonus_effects: Vec<String>,
    #[serde(default)]
    image_file: String,
}

#[derive(Debug, Clone, Deserialize)]
struct CardsFileRaw {
    event_cards: Vec<EventCardRaw>,
    ministry_cards: Vec<MinistryCardRaw>,
}

#[derive(Debug, Clone, Deserialize)]
struct EventCardRaw {
    id: String,
    card_number: u8,
    title: String,
    era: String,
    faction: String,
    tile_match_icon: Option<String>,
    bonus_condition: Option<String>,
    rules_text: String,
    britain_effect: Option<String>,
    france_effect: Option<String>,
    remove_after_play: bool,
    #[serde(default)]
    image_file: String,
}

#[derive(Debug, Clone, Deserialize)]
struct MinistryCardRaw {
    id: String,
    title: String,
    era: String,
    available_eras: Vec<String>,
    faction: String,
    keywords: Vec<String>,
    rules_text: String,
    remove_after_play: bool,
    #[serde(default)]
    image_file: String,
}

// ---------------------------------------------------------------------------
// Indexed Static Runtime Definitions (Immutable, Shared Across Clones)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SpaceDef {
    pub idx: usize,
    pub id: String,
    pub name: String,
    pub region: Region,
    pub category: SpaceCategory,
    pub sub_category: SpaceSubCategory,
    pub control_cost: u8,
    pub starting_alignment: Alignment,
    pub commodity: Option<Commodity>,
    pub is_prestige: bool,
    pub era_restriction: Option<String>,
    pub war_theaters: Vec<String>,
    pub connected_advantage: Option<usize>,
    pub adjacent: Vec<usize>,
    pub dashed: Vec<usize>,
    pub center: Point2D,
}

#[derive(Debug, Clone)]
pub struct AdvantageDef {
    pub idx: usize,
    pub name: String,
    pub region: Region,
    pub center: Point2D,
    /// Spaces that grant ownership of this Advantage (controller of linked spaces).
    pub linked_spaces: Vec<usize>,
    /// Face-up artwork path (e.g. `Assets/Counters/Adv_Baltic_Tradeb.jpg`) for AI spotlight playback.
    pub image_file: String,
}

#[derive(Debug, Clone)]
pub struct InvestmentTileDef {
    pub idx: usize,
    pub id: String,
    pub name: String,
    pub major_action: ApType,
    pub minor_action: ApType,
    pub diplomacy_ap: u8,
    pub military_ap: u8,
    pub economic_ap: u8,
    pub major_event: bool,
    pub allows_military_upgrade: bool,
    pub bonus_effects: Vec<String>,
    pub image_file: String,
}

impl InvestmentTileDef {
    #[inline]
    pub fn ap_for(&self, ap_type: ApType) -> u8 {
        match ap_type {
            ApType::Diplomacy => self.diplomacy_ap,
            ApType::Military => self.military_ap,
            ApType::Economic => self.economic_ap,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WarTileDef {
    pub idx: usize,
    pub id: String,
    pub name: String,
    pub is_basic: bool,
    pub faction: Faction,
    pub war_code: Option<WarCode>,
    pub strength: i8,
    pub bonus_effect: WarTileBonusEffect,
    pub bonus_effects_text: Vec<String>,
    pub image_file: String,
}

#[derive(Debug, Clone)]
pub struct EventCardDef {
    pub idx: usize,
    pub id: String,
    pub number: u8,
    pub title: String,
    pub era: Era,
    pub is_dual_faction: bool,
    pub tile_match_icon: Option<ApType>,
    pub bonus_condition: Option<String>,
    pub rules_text: String,
    pub britain_effect: Option<String>,
    pub france_effect: Option<String>,
    pub remove_after_play: bool,
    pub image_file: String,
}

#[derive(Debug, Clone)]
pub struct MinistryCardDef {
    pub idx: usize,
    pub id: String,
    pub title: String,
    pub primary_era: Era,
    pub available_eras: Vec<Era>,
    pub faction: Faction,
    pub keywords: Vec<String>,
    pub rules_text: String,
    pub remove_after_play: bool,
    pub image_file: String,
}

#[derive(Debug, Clone)]
pub struct AwardTileDef {
    pub id: String,
    pub kind: AwardTileKind,
    pub name: String,
    pub vp: i8,
    pub tp: u8,
    pub min_margin: u8,
    pub copies: u8,
    pub rules_text: String,
}

#[derive(Debug, Clone)]
pub struct GameData {
    pub spaces: Vec<SpaceDef>,
    pub map_space_indices: Vec<usize>,
    pub space_by_id: HashMap<String, usize>,
    pub advantages: Vec<AdvantageDef>,
    pub advantage_by_name: HashMap<String, usize>,
    pub investment_tiles: Vec<InvestmentTileDef>,
    pub war_tiles: Vec<WarTileDef>,
    pub award_tiles: Vec<AwardTileDef>,
    pub event_cards: Vec<EventCardDef>,
    pub ministry_cards: Vec<MinistryCardDef>,
    pub spaces_by_war_theater: HashMap<String, Vec<usize>>,
}

impl GameData {
    pub fn load_from_dir<P: AsRef<Path>>(data_dir: P) -> Result<Self, String> {
        let dir = data_dir.as_ref();
        let spaces_str = fs::read_to_string(dir.join("spaces.json"))
            .map_err(|e| format!("Failed to read spaces.json: {}", e))?;
        let tiles_str = fs::read_to_string(dir.join("tiles.json"))
            .map_err(|e| format!("Failed to read tiles.json: {}", e))?;
        let cards_str = fs::read_to_string(dir.join("cards.json"))
            .map_err(|e| format!("Failed to read cards.json: {}", e))?;

        let spaces_raw: SpacesFileRaw = serde_json::from_str(&spaces_str)
            .map_err(|e| format!("Failed to parse spaces.json: {}", e))?;
        let tiles_raw: TilesFileRaw = serde_json::from_str(&tiles_str)
            .map_err(|e| format!("Failed to parse tiles.json: {}", e))?;
        let cards_raw: CardsFileRaw = serde_json::from_str(&cards_str)
            .map_err(|e| format!("Failed to parse cards.json: {}", e))?;

        // Build space_by_id first
        let mut space_by_id = HashMap::new();
        for (idx, sr) in spaces_raw.spaces.iter().enumerate() {
            space_by_id.insert(sr.id.clone(), idx);
        }

        // Build 22 Advantage definitions from missing_vassal_spaces (+ explicit required_spaces from spaces.json & tiles.json)
        let mut advantages = Vec::new();
        let mut advantage_by_name = HashMap::new();
        for mv in &spaces_raw.missing_vassal_spaces {
            if mv.space_type == "Advantage_Pentagon" {
                let clean_name = mv.name.replace(" (Advantage)", "").trim().to_string();
                let idx = advantages.len();
                let mut linked_spaces: Vec<usize> = mv
                    .required_spaces
                    .iter()
                    .filter_map(|id| space_by_id.get(id).copied())
                    .collect();
                let mut adv_image = if !mv.face_up_image_file.is_empty() {
                    mv.face_up_image_file.clone()
                } else {
                    mv.image_file.clone()
                };
                if let Some(tile_adv) = tiles_raw
                    .advantage_tiles
                    .iter()
                    .find(|a| a.name.eq_ignore_ascii_case(&clean_name))
                {
                    for id in &tile_adv.required_spaces {
                        if let Some(&s_idx) = space_by_id.get(id) {
                            if !linked_spaces.contains(&s_idx) {
                                linked_spaces.push(s_idx);
                            }
                        }
                    }
                    if !tile_adv.face_up_image_file.is_empty() {
                        adv_image = tile_adv.face_up_image_file.clone();
                    } else if adv_image.is_empty() && !tile_adv.image_file.is_empty() {
                        adv_image = tile_adv.image_file.clone();
                    }
                }
                advantage_by_name.insert(clean_name.clone(), idx);
                advantages.push(AdvantageDef {
                    idx,
                    name: clean_name,
                    region: Region::parse(&mv.region),
                    center: mv.center.clone(),
                    linked_spaces,
                    image_file: adv_image,
                });
            }
        }

        // Build indexed SpaceDef list
        let mut spaces = Vec::with_capacity(spaces_raw.spaces.len());
        let mut map_space_indices = Vec::new();
        let mut spaces_by_war_theater: HashMap<String, Vec<usize>> = HashMap::new();

        for (idx, sr) in spaces_raw.spaces.into_iter().enumerate() {
            let region = Region::parse(&sr.region);
            let category = SpaceCategory::parse(&sr.category);
            let sub_category = SpaceSubCategory::parse(&sr.sub_category);
            let adjacent = sr
                .adjacent_spaces
                .iter()
                .filter_map(|id| space_by_id.get(id).copied())
                .collect();
            let dashed = sr
                .dashed_connections
                .iter()
                .filter_map(|id| space_by_id.get(id).copied())
                .collect();
            let conn_adv = sr
                .connected_advantage
                .as_deref()
                .and_then(|n| advantage_by_name.get(n).copied());

            if let Some(a_idx) = conn_adv {
                if !advantages[a_idx].linked_spaces.contains(&idx) {
                    advantages[a_idx].linked_spaces.push(idx);
                }
            }
            for wt in &sr.war_theaters {
                spaces_by_war_theater.entry(wt.clone()).or_default().push(idx);
            }
            if region.is_map_region() && category != SpaceCategory::Track {
                map_space_indices.push(idx);
            }

            spaces.push(SpaceDef {
                idx,
                id: sr.id,
                name: sr.name,
                region,
                category,
                sub_category,
                control_cost: sr.control_cost.unwrap_or(0),
                starting_alignment: Alignment::parse(&sr.starting_alignment),
                commodity: sr.commodity.as_deref().and_then(Commodity::parse),
                is_prestige: sr.is_prestige,
                era_restriction: sr.era_restriction,
                war_theaters: sr.war_theaters,
                connected_advantage: conn_adv,
                adjacent,
                dashed,
                center: sr.center,
            });
        }

        // Ensure every space listed in an Advantage's `required_spaces` points back via `connected_advantage`
        for adv in &advantages {
            for &s_idx in &adv.linked_spaces {
                if spaces[s_idx].connected_advantage.is_none() {
                    spaces[s_idx].connected_advantage = Some(adv.idx);
                }
            }
        }

        // Investment Tiles
        let investment_tiles = tiles_raw
            .investment_tiles
            .into_iter()
            .enumerate()
            .map(|(idx, tr)| InvestmentTileDef {
                idx,
                id: tr.id,
                name: tr.name,
                major_action: ApType::parse(&tr.major_action_type).unwrap_or(ApType::Diplomacy),
                minor_action: ApType::parse(&tr.minor_action_type).unwrap_or(ApType::Economic),
                diplomacy_ap: tr.diplomacy_ap,
                military_ap: tr.military_ap,
                economic_ap: tr.economic_ap,
                major_event: tr.major_event,
                allows_military_upgrade: tr.allows_military_upgrade,
                bonus_effects: tr.bonus_effects,
                image_file: tr.image_file,
            })
            .collect();

        // War Tiles
        let war_tiles = tiles_raw
            .war_tiles
            .into_iter()
            .enumerate()
            .map(|(idx, wr)| {
                let eff = match wr.bonus_effects.first().map(|s| s.as_str()) {
                    Some(s) if s.contains("unflag") => WarTileBonusEffect::OpponentUnflagSpace,
                    Some(s) if s.contains("Fort") => WarTileBonusEffect::DamageFortOrReturnSquadron,
                    Some(s) if s.contains("Debt") => WarTileBonusEffect::OpponentDebt1,
                    _ => WarTileBonusEffect::None,
                };
                WarTileDef {
                    idx,
                    id: wr.id,
                    name: wr.name,
                    is_basic: wr.tile_class == "Basic",
                    faction: if wr.faction == "Britain" {
                        Faction::Britain
                    } else {
                        Faction::France
                    },
                    war_code: WarCode::parse(&wr.war_code),
                    strength: wr.strength,
                    bonus_effect: eff,
                    bonus_effects_text: wr.bonus_effects,
                    image_file: wr.image_file,
                }
            })
            .collect();

        // Event Cards
        let event_cards = cards_raw
            .event_cards
            .into_iter()
            .enumerate()
            .map(|(idx, er)| EventCardDef {
                idx,
                id: er.id,
                number: er.card_number,
                title: er.title,
                era: Era::parse(&er.era),
                is_dual_faction: er.faction == "Both",
                tile_match_icon: er.tile_match_icon.as_deref().and_then(ApType::parse),
                bonus_condition: er.bonus_condition,
                rules_text: er.rules_text,
                britain_effect: er.britain_effect,
                france_effect: er.france_effect,
                remove_after_play: er.remove_after_play,
                image_file: er.image_file,
            })
            .collect();

        // Ministry Cards
        let ministry_cards = cards_raw
            .ministry_cards
            .into_iter()
            .enumerate()
            .map(|(idx, mr)| MinistryCardDef {
                idx,
                id: mr.id,
                title: mr.title,
                primary_era: Era::parse(&mr.era),
                available_eras: mr.available_eras.iter().map(|e| Era::parse(e)).collect(),
                faction: if mr.faction == "Britain" {
                    Faction::Britain
                } else {
                    Faction::France
                },
                keywords: mr.keywords,
                rules_text: mr.rules_text,
                remove_after_play: mr.remove_after_play,
                image_file: mr.image_file,
            })
            .collect();

        // Regional Award Tiles (5 distinct designs expanding to 8-tile Era pool)
        let award_tiles: Vec<AwardTileDef> = tiles_raw
            .award_tiles
            .into_iter()
            .filter_map(|ar| {
                let kind = AwardTileKind::parse_id(&ar.id)?;
                Some(AwardTileDef {
                    id: ar.id,
                    kind,
                    name: ar.name,
                    vp: ar.vp,
                    tp: ar.tp,
                    min_margin: ar.min_margin,
                    copies: ar.copies,
                    rules_text: ar.rules_text,
                })
            })
            .collect();

        Ok(Self {
            spaces,
            map_space_indices,
            space_by_id,
            advantages,
            advantage_by_name,
            investment_tiles,
            war_tiles,
            award_tiles,
            event_cards,
            ministry_cards,
            spaces_by_war_theater,
        })
    }

    pub fn space_idx(&self, id: &str) -> Option<usize> {
        self.space_by_id.get(id).copied()
    }
}

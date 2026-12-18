use crate::data::{Alignment, ApType, Commodity, Faction, GameData, Region, SpaceCategory};
use crate::state::{ConflictSource, GameState};
use serde::{Deserialize, Serialize};

/// Conditions required to trigger the "Bonus:" clause of an Event Card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BonusCondition {
    Keyword(&'static str),
    MoreAvailableDebt { min_margin: i16 },
    MoreBonusWarTiles,
    MoreScotlandIrelandPrestige,
    ControlsAdvantage(&'static str),
}

/// Metrics used by dynamic VP/AP scoring cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScoreMetric {
    OpponentExcessDebt,
    IndiaLocalAlliancesConflict,
    BritainFlagsInSpain,
    FranceFlagsInSpain,
    FriendlySquadronsPairs,
    MoreFlagsInNorthAmerica,
    MoreIndiaMilitaryAssets,
    NoEnemySquadronsInEurope,
    NoBritainFlagsInSpain,
    NoBritainFlagsInSpainAndAustria,
    BothSavoyAndSardiniaFrench,
    BothGermanStatesBritish,
}

/// Structured, composable Card Effect schema covering all 41 Event Cards
/// and all 26 Ministry Cards in Imperial Struggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardEffect {
    NoOp,
    Composite(Vec<CardEffect>),
    FactionSplit {
        britain: Box<CardEffect>,
        france: Box<CardEffect>,
    },
    WithBonus {
        base: Box<CardEffect>,
        condition: BonusCondition,
        bonus: Box<CardEffect>,
    },
    GainAp {
        ap_type: ApType,
        amount: u8,
        region: Option<Region>,
    },
    GainVp {
        amount: i8,
    },
    GainTp {
        amount: u8,
    },
    ReduceDebt {
        amount: u8,
        econ_ap_for_unused: bool,
    },
    AddOpponentDebt {
        amount: u8,
    },
    ReduceOpponentDebtLimit {
        amount: u8,
    },
    PlaceConflict {
        region: Option<Region>,
        category: Option<SpaceCategory>,
        commodity: Option<Commodity>,
        count: u8,
        enemy_only: bool,
    },
    UnflagSpace {
        region: Option<Region>,
        category: Option<SpaceCategory>,
        commodity: Option<Commodity>,
        country_prefix: Option<&'static str>,
        count: u8,
        friendly_instead: bool,
    },
    ShiftSpace {
        region: Option<Region>,
        category: Option<SpaceCategory>,
        country_prefix: Option<&'static str>,
        count: u8,
    },
    DamageEnemyFort {
        region: Option<Region>,
    },
    ConstructSquadron {
        free: bool,
    },
    DisplaceEnemySquadron {
        region: Option<Region>,
        remove_permanently: bool,
    },
    DrawBonusWarTile {
        count: u8,
    },
    RemoveOpponentBonusWarTile {
        count: u8,
    },
    RefreshAdvantages {
        region: Option<Region>,
        count: u8,
    },
    ExhaustOpponentAdvantages {
        count: u8,
    },
    SwapGlobalDemand,
    ScoreCommodity {
        commodity: Commodity,
    },
    PlaceByngMarker,
    ScoreConditional {
        metric: ScoreMetric,
        vp_reward: i8,
        ap_reward: Option<(ApType, u8)>,
    },
    MinistryPassive {
        ministry_id: &'static str,
        summary: &'static str,
    },
}

/// Returns the structured `CardEffect` for any Event Card (1..=41).
pub fn event_card_effect(card_number: u8) -> CardEffect {
    use ApType::*;
    use BonusCondition::*;
    use CardEffect::*;
    use Commodity::*;
    use Region::*;
    use SpaceCategory::*;

    let split = |br: CardEffect, fr: CardEffect| FactionSplit {
        britain: Box::new(br),
        france: Box::new(fr),
    };
    let with_bonus = |base: CardEffect, condition: BonusCondition, bonus: CardEffect| WithBonus {
        base: Box::new(base),
        condition,
        bonus: Box::new(bonus),
    };

    match card_number {
        // 01 Carnatic War
        1 => with_bonus(
            PlaceConflict { region: Some(India), category: None, commodity: None, count: 1, enemy_only: false },
            Keyword("Mercantilism"),
            Composite(vec![
                DamageEnemyFort { region: Some(India) },
                ShiftSpace { region: Some(India), category: Some(Market), country_prefix: None, count: 1 },
            ]),
        ),
        // 02 Acts of Union
        2 => split(
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 1, region: Some(Europe) },
                MoreScotlandIrelandPrestige,
                GainVp { amount: 2 },
            ),
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 2, region: None },
                MoreScotlandIrelandPrestige,
                UnflagSpace { region: Some(Europe), category: Some(Political), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
            ),
        ),
        // 03 Tropical Diseases
        3 => with_bonus(
            Composite(vec![
                UnflagSpace { region: Some(Caribbean), category: Some(Market), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
                UnflagSpace { region: Some(Caribbean), category: Some(Market), commodity: None, country_prefix: None, count: 1, friendly_instead: true },
            ]),
            Keyword("Scholarship"),
            UnflagSpace { region: Some(Caribbean), category: Some(Market), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
        ),
        // 04 South Sea Speculation
        4 => with_bonus(
            UnflagSpace { region: None, category: Some(Market), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
            Keyword("Finance"),
            GainAp { ap_type: Military, amount: 2, region: None },
        ),
        // 05 War of Jenkins' Ear
        5 => split(
            with_bonus(ReduceDebt { amount: 2, econ_ap_for_unused: false }, Keyword("Mercantilism"), AddOpponentDebt { amount: 1 }),
            with_bonus(
                PlaceConflict { region: Some(Caribbean), category: Some(Market), commodity: None, count: 1, enemy_only: true },
                Keyword("Mercantilism"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
        ),
        // 06 Native American Alliances
        6 => split(
            with_bonus(
                ShiftSpace { region: Some(NorthAmerica), category: Some(Political), country_prefix: None, count: 1 },
                Keyword("Mercantilism"),
                RefreshAdvantages { region: Some(NorthAmerica), count: 1 },
            ),
            with_bonus(
                GainAp { ap_type: Economic, amount: 2, region: Some(NorthAmerica) },
                Keyword("Mercantilism"),
                UnflagSpace { region: Some(NorthAmerica), category: Some(Political), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
            ),
        ),
        // 07 Austro-Spanish Rivalry
        7 => split(
            with_bonus(
                PlaceConflict { region: Some(Europe), category: Some(Political), commodity: None, count: 1, enemy_only: false },
                Keyword("Governance"),
                RemoveOpponentBonusWarTile { count: 1 },
            ),
            with_bonus(
                UnflagSpace { region: Some(Europe), category: Some(Political), commodity: None, country_prefix: Some("Dutch"), count: 1, friendly_instead: false },
                Keyword("Governance"),
                GainAp { ap_type: Economic, amount: 2, region: Some(India) },
            ),
        ),
        // 08 Tax Reform
        8 => with_bonus(
            ReduceDebt { amount: 2, econ_ap_for_unused: true },
            Keyword("Finance"),
            ReduceDebt { amount: 1, econ_ap_for_unused: true },
        ),
        // 09 Great Northern War
        9 => split(
            with_bonus(
                Composite(vec![
                    ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("German"), count: 1 },
                    ScoreConditional { metric: ScoreMetric::BothGermanStatesBritish, vp_reward: 2, ap_reward: None },
                ]),
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
            with_bonus(
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Russia"), count: 1 },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
        ),
        // 10 Vatican Politics
        10 => split(
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 1, region: Some(Europe) },
            ),
            with_bonus(
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Spain"), count: 1 },
                Keyword("Style"),
                ScoreConditional { metric: ScoreMetric::NoBritainFlagsInSpainAndAustria, vp_reward: 2, ap_reward: None },
            ),
        ),
        // 11 Calico Acts
        11 => split(
            with_bonus(
                GainAp { ap_type: Economic, amount: 2, region: None },
                Keyword("Mercantilism"),
                ScoreCommodity { commodity: Cotton },
            ),
            with_bonus(
                UnflagSpace { region: None, category: Some(Market), commodity: Some(Cotton), country_prefix: None, count: 1, friendly_instead: false },
                Keyword("Mercantilism"),
                DisplaceEnemySquadron { region: None, remove_permanently: false },
            ),
        ),
        // 12 Military Spending Overruns
        12 => with_bonus(
            RemoveOpponentBonusWarTile { count: 1 },
            MoreAvailableDebt { min_margin: 1 },
            DisplaceEnemySquadron { region: None, remove_permanently: false },
        ),
        // 13 Alberoni's Ambition
        13 => split(
            with_bonus(
                GainAp { ap_type: Economic, amount: 2, region: None },
                Keyword("Governance"),
                GainAp { ap_type: Economic, amount: 1, region: None },
            ),
            with_bonus(
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Austria"), count: 1 },
                Keyword("Governance"),
                ScoreConditional { metric: ScoreMetric::BothSavoyAndSardiniaFrench, vp_reward: 3, ap_reward: None },
            ),
        ),
        // 14 Famine in Ireland
        14 => split(
            UnflagSpace { region: Some(Europe), category: Some(Political), commodity: None, country_prefix: Some("Ireland"), count: 1, friendly_instead: false },
            DrawBonusWarTile { count: 1 },
        ),
        // 15 Interest Payments
        15 => with_bonus(
            ReduceOpponentDebtLimit { amount: 1 },
            MoreAvailableDebt { min_margin: 1 },
            ReduceDebt { amount: 2, econ_ap_for_unused: false },
        ),
        // 16 Caribbean Slave Unrest
        16 => with_bonus(
            PlaceConflict { region: Some(Caribbean), category: Some(Market), commodity: None, count: 1, enemy_only: false },
            MoreBonusWarTiles,
            PlaceConflict { region: Some(Caribbean), category: Some(Market), commodity: None, count: 1, enemy_only: false },
        ),
        // 17 Pacte de Famille
        17 => split(
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 1, region: Some(Europe) },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
            with_bonus(
                RefreshAdvantages { region: Some(Europe), count: 2 },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
            ),
        ),
        // 18 Byng's Trial
        18 => split(
            PlaceByngMarker,
            DisplaceEnemySquadron { region: None, remove_permanently: false },
        ),
        // 19 Le Beau Monde
        19 => split(
            with_bonus(SwapGlobalDemand, Keyword("Style"), GainAp { ap_type: Economic, amount: 1, region: None }),
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 1, region: Some(Europe) },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
            ),
        ),
        // 20 Hyder Ali
        20 => with_bonus(
            ShiftSpace { region: Some(India), category: Some(Political), country_prefix: None, count: 1 },
            Keyword("Mercantilism"),
            GainAp { ap_type: Economic, amount: 2, region: Some(India) },
        ),
        // 21 Co-Hong System
        21 => with_bonus(
            SwapGlobalDemand,
            Keyword("Scholarship"),
            GainAp { ap_type: Economic, amount: 2, region: Some(India) },
        ),
        // 22 Corsican Crisis
        22 => split(
            with_bonus(
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Sardinia"), count: 1 },
                Keyword("Governance"),
                ScoreConditional { metric: ScoreMetric::NoEnemySquadronsInEurope, vp_reward: 1, ap_reward: None },
            ),
            with_bonus(
                UnflagSpace { region: Some(Europe), category: Some(Political), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
                Keyword("Governance"),
                ScoreConditional { metric: ScoreMetric::NoBritainFlagsInSpain, vp_reward: 1, ap_reward: None },
            ),
        ),
        // 23 European Panic
        23 => with_bonus(
            ScoreConditional { metric: ScoreMetric::OpponentExcessDebt, vp_reward: 1, ap_reward: None },
            MoreAvailableDebt { min_margin: 3 },
            UnflagSpace { region: Some(Europe), category: Some(Political), commodity: None, country_prefix: None, count: 1, friendly_instead: false },
        ),
        // 24 West African Gold Mining
        24 => with_bonus(
            GainAp { ap_type: Economic, amount: 1, region: None },
            MoreAvailableDebt { min_margin: 1 },
            GainAp { ap_type: Economic, amount: 2, region: Some(Caribbean) },
        ),
        // 25 War of the Quadruple Alliance
        25 => split(
            with_bonus(
                GainVp { amount: 2 },
                Keyword("Governance"),
                ConstructSquadron { free: true },
            ),
            with_bonus(
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Spain"), count: 1 },
                Keyword("Governance"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
        ),
        // 26 Salon d'Hercule
        26 => split(
            with_bonus(AddOpponentDebt { amount: 1 }, Keyword("Style"), AddOpponentDebt { amount: 2 }),
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
            ),
        ),
        // 27 Bengal Famine
        27 => PlaceConflict { region: Some(India), category: None, commodity: None, count: 2, enemy_only: false },
        // 28 Father Le Loutre
        28 => split(
            with_bonus(
                PlaceConflict { region: Some(NorthAmerica), category: Some(Market), commodity: Some(Fish), count: 1, enemy_only: false },
                Keyword("Governance"),
                GainAp { ap_type: Military, amount: 2, region: Some(NorthAmerica) },
            ),
            with_bonus(
                PlaceConflict { region: Some(NorthAmerica), category: Some(Market), commodity: None, count: 1, enemy_only: true },
                Keyword("Governance"),
                GainAp { ap_type: Economic, amount: 2, region: Some(NorthAmerica) },
            ),
        ),
        // 29 War of the Polish Succession
        29 => split(
            with_bonus(
                GainTp { amount: 2 },
                Keyword("Finance"),
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Russia"), count: 1 },
            ),
            with_bonus(
                GainVp { amount: 2 },
                Keyword("Finance"),
                ShiftSpace { region: Some(Europe), category: Some(Political), country_prefix: Some("Sweden"), count: 1 },
            ),
        ),
        // 30 Jonathan's Coffee-House
        30 => with_bonus(
            GainAp { ap_type: Economic, amount: 2, region: None },
            Keyword("Finance"),
            Composite(vec![
                GainAp { ap_type: Economic, amount: 1, region: None },
                ReduceDebt { amount: 1, econ_ap_for_unused: false },
            ]),
        ),
        // 31 Nootka Incident
        31 => split(
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 2, region: None },
                Keyword("Mercantilism"),
                ScoreConditional { metric: ScoreMetric::BritainFlagsInSpain, vp_reward: 2, ap_reward: None },
            ),
            with_bonus(
                DisplaceEnemySquadron { region: None, remove_permanently: false },
                Keyword("Mercantilism"),
                ConstructSquadron { free: true },
            ),
        ),
        // 32 Haitian Revolution
        32 => with_bonus(
            PlaceConflict { region: Some(Caribbean), category: Some(Market), commodity: Some(Sugar), count: 1, enemy_only: false },
            MoreBonusWarTiles,
            PlaceConflict { region: Some(Caribbean), category: Some(Market), commodity: Some(Sugar), count: 2, enemy_only: false },
        ),
        // 33 Loge des Neuf Soeurs
        33 => split(
            with_bonus(
                PlaceConflict { region: Some(NorthAmerica), category: None, commodity: None, count: 1, enemy_only: false },
                Keyword("Style"),
                ScoreConditional { metric: ScoreMetric::MoreFlagsInNorthAmerica, vp_reward: 3, ap_reward: None },
            ),
            with_bonus(
                RefreshAdvantages { region: None, count: 1 },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 2, region: None },
            ),
        ),
        // 34 La Gabelle
        34 => split(
            with_bonus(
                ExhaustOpponentAdvantages { count: 2 },
                MoreAvailableDebt { min_margin: 1 },
                GainAp { ap_type: Economic, amount: 2, region: None },
            ),
            with_bonus(
                GainAp { ap_type: Economic, amount: 2, region: None },
                MoreAvailableDebt { min_margin: 1 },
                GainVp { amount: 2 },
            ),
        ),
        // 35 Jesuit Abolition
        35 => split(
            with_bonus(
                UnflagSpace { region: Some(Caribbean), category: Some(Market), commodity: Some(Sugar), country_prefix: None, count: 1, friendly_instead: false },
                Keyword("Governance"),
                GainAp { ap_type: Economic, amount: 3, region: Some(Caribbean) },
            ),
            with_bonus(
                ReduceDebt { amount: 2, econ_ap_for_unused: false },
                Keyword("Governance"),
                GainVp { amount: 2 },
            ),
        ),
        // 36 Wealth of Nations
        36 => with_bonus(
            ReduceDebt { amount: 2, econ_ap_for_unused: false },
            Keyword("Scholarship"),
            GainAp { ap_type: Economic, amount: 3, region: None },
        ),
        // 37 Debt Crisis
        37 => with_bonus(
            GainAp { ap_type: Economic, amount: 3, region: None },
            MoreAvailableDebt { min_margin: 3 },
            GainVp { amount: 2 },
        ),
        // 38 East Asia Piracy
        38 => ScoreConditional { metric: ScoreMetric::MoreIndiaMilitaryAssets, vp_reward: 3, ap_reward: None },
        // 39 Stamp Act
        39 => split(
            with_bonus(
                ReduceDebt { amount: 2, econ_ap_for_unused: false },
                Keyword("Mercantilism"),
                GainAp { ap_type: Economic, amount: 2, region: None },
            ),
            with_bonus(
                PlaceConflict { region: Some(NorthAmerica), category: None, commodity: None, count: 1, enemy_only: false },
                Keyword("Mercantilism"),
                PlaceConflict { region: Some(NorthAmerica), category: None, commodity: None, count: 2, enemy_only: false },
            ),
        ),
        // 40 Falklands Crisis
        40 => split(
            with_bonus(
                ScoreConditional { metric: ScoreMetric::BritainFlagsInSpain, vp_reward: 1, ap_reward: None },
                ControlsAdvantage("Mediterranean Intrigue"),
                UnflagSpace { region: Some(Europe), category: Some(Political), commodity: None, country_prefix: Some("Spain"), count: 1, friendly_instead: false },
            ),
            with_bonus(
                ScoreConditional { metric: ScoreMetric::FranceFlagsInSpain, vp_reward: 0, ap_reward: Some((Military, 1)) },
                ControlsAdvantage("Mediterranean Intrigue"),
                DisplaceEnemySquadron { region: None, remove_permanently: true },
            ),
        ),
        // 41 Cook and Bougainville
        41 => split(
            with_bonus(
                ScoreConditional { metric: ScoreMetric::FriendlySquadronsPairs, vp_reward: 0, ap_reward: Some((Economic, 1)) },
                Keyword("Mercantilism"),
                DrawBonusWarTile { count: 1 },
            ),
            with_bonus(
                ConstructSquadron { free: true },
                Keyword("Mercantilism"),
                ReduceDebt { amount: 2, econ_ap_for_unused: false },
            ),
        ),
        _ => NoOp,
    }
}

/// Returns the structured `CardEffect` descriptor for all 26 Ministry Cards (`M-1`..`M-26`).
pub fn ministry_card_effect(ministry_id: &str) -> CardEffect {
    let mp = |id: &'static str, summary: &'static str| CardEffect::MinistryPassive {
        ministry_id: id,
        summary,
    };
    match ministry_id {
        "M-1" => mp("M-1", "+1 Diplomacy AP per controlled Savoy/Sardinia/Spain-Austria Prestige (max 3), once/turn"),
        "M-2" => mp("M-2", "End of Peace turn: reduce Debt by 1 (or 2 if controlling any Scotland space)"),
        "M-3" => mp("M-3", "Europe Region Award worth +1 VP to France"),
        "M-4" => mp("M-4", "Use Military AP in Scotland/Ireland; 3 Mil AP -> score up to 4 VP; removable"),
        "M-5" => mp("M-5", "Once/turn: draw 1 Event card, then discard 1 Event card"),
        "M-6" => mp("M-6", "Ireland/Scotland cost -1 Diplomacy AP to flag; Minor Dip unflags FR in Europe"),
        "M-7" => mp("M-7", "Scoring: +1 VP per unexhausted Textiles/Silk/Fruit/Fur Trade/Rum Advantage (max 3)"),
        "M-8" => mp("M-8", "Once/turn: +1 Debt Limit; once/turn: play Economic event without Econ Major"),
        "M-9" => mp("M-9", "Once/turn: place Huguenot marker on FR Territory in NA/Car (+1 CP cost, flip for -1 Econ)"),
        "M-10" => mp("M-10", "Once/turn: 2 Mil AP to build Squadron; discard Event -> +1 TP if Squadron in Europe"),
        "M-11" => mp("M-11", "+1 Mil AP for Bonus War Tiles/Squadrons; 2 Mil AP to build Squadron if Squadron in NA"),
        "M-12" => mp("M-12", "Awards for India, Cotton, and Spice worth +1 TP to France"),
        "M-13" => mp("M-13", "First time per AR exhausting an Advantage in Europe: +1 TP"),
        "M-14" => mp("M-14", "On Europe Award: +1 TP per multi-space country where FR controls a Prestige space (max 3)"),
        "M-15" => mp("M-15", "+1 Dip AP on non-Prestige Political spaces; 2 Mil AP to build Squadron once/turn"),
        "M-16" => mp("M-16", "Once/turn: FR spaces in Prussia/German States/Russia cost -1 Dip AP to unflag for 1 AR"),
        "M-17" => mp("M-17", "Ignore first 2 Debt taken as Economic AP each Peace turn"),
        "M-18" => mp("M-18", "Europe Award worth +1 VP to Britain and -1 VP to France (min 0)"),
        "M-19" => mp("M-19", "No VP penalty for exceeding Debt Limit; +1 TP first time/AR opponent exhausts Advantage"),
        "M-20" => mp("M-20", "Remove Jacobite Uprisings from game; +2 Dip AP once/turn in Scotland/Ireland"),
        "M-21" => mp("M-21", "Once/turn: mark Global Demand commodity; Minor Actions can unflag its Markets"),
        "M-22" => mp("M-22", "Europe Major Dip worth +1 per Ireland space (max 2); Sons of Liberty/USA cost -1 Dip"),
        "M-23" => mp("M-23", "First Debt taken per AR worth +1 extra AP if FR has more Available Debt than BR"),
        "M-24" => mp("M-24", "+1 Econ AP if controlling more Fur+Fish Markets than BR; refresh Huguenot markers"),
        "M-25" => mp("M-25", "Once/turn: play Event without Event icon on tile (must still match Major Action icon)"),
        "M-26" => mp("M-26", "When playing an Event with triggered Bonus, Major & Minor tile actions gain +1 AP"),
        _ => CardEffect::NoOp,
    }
}

/// Evaluates whether `faction` satisfies a card's `BonusCondition`.
pub fn evaluate_bonus_condition(
    state: &GameState,
    faction: Faction,
    cond: &BonusCondition,
    data: &GameData,
) -> bool {
    match cond {
        BonusCondition::Keyword(kw) => state.has_keyword(faction, kw, data),
        BonusCondition::MoreAvailableDebt { min_margin } => {
            let diff = state.available_debt(faction) - state.available_debt(faction.opponent());
            diff >= *min_margin
        }
        BonusCondition::MoreBonusWarTiles => {
            state.tracks(faction).bonus_war_tiles_assigned
                > state.tracks(faction.opponent()).bonus_war_tiles_assigned
        }
        BonusCondition::MoreScotlandIrelandPrestige => {
            let count = |f: Faction| -> u8 {
                let align = Alignment::from_faction(f);
                data.map_space_indices
                    .iter()
                    .filter(|&&i| {
                        let sd = &data.spaces[i];
                        sd.is_prestige
                            && (sd.name.starts_with("Scotland") || sd.name.starts_with("Ireland"))
                            && state.spaces[i].alignment == align
                    })
                    .count() as u8
            };
            count(faction) > count(faction.opponent())
        }
        BonusCondition::ControlsAdvantage(adv_name) => data
            .advantage_by_name
            .get(*adv_name)
            .map_or(false, |&idx| state.advantages[idx].owner == Some(faction)),
    }
}

/// Executes a `CardEffect` deterministically on `state` for `faction`.
/// Returns `true` if a `WithBonus` bonus clause triggered (used by Lavoisier M-26).
pub fn execute_card_effect(
    state: &mut GameState,
    faction: Faction,
    effect: &CardEffect,
    data: &GameData,
) -> bool {
    let mut bonus_triggered = false;
    match effect {
        CardEffect::NoOp | CardEffect::MinistryPassive { .. } => {}
        CardEffect::Composite(list) => {
            for e in list {
                if execute_card_effect(state, faction, e, data) {
                    bonus_triggered = true;
                }
            }
        }
        CardEffect::FactionSplit { britain, france } => {
            let chosen = match faction {
                Faction::Britain => britain,
                Faction::France => france,
            };
            bonus_triggered = execute_card_effect(state, faction, chosen, data);
        }
        CardEffect::WithBonus { base, condition, bonus } => {
            execute_card_effect(state, faction, base, data);
            if evaluate_bonus_condition(state, faction, condition, data) {
                if let BonusCondition::Keyword(kw) = condition {
                    state.reveal_keyword_ministry(faction, kw, data);
                }
                execute_card_effect(state, faction, bonus, data);
                bonus_triggered = true;
            }
        }
        CardEffect::GainAp { ap_type, amount, .. } => match ap_type {
            ApType::Diplomacy => state.dip_ap = state.dip_ap.saturating_add(*amount),
            ApType::Military => state.mil_ap = state.mil_ap.saturating_add(*amount),
            ApType::Economic => state.econ_ap = state.econ_ap.saturating_add(*amount),
        },
        CardEffect::GainVp { amount } => {
            state.score_vp_for(faction, *amount);
        }
        CardEffect::GainTp { amount } => {
            state.tracks_mut(faction).treaty_points =
                state.tracks(faction).treaty_points.saturating_add(*amount);
        }
        CardEffect::ReduceDebt { amount, econ_ap_for_unused } => {
            let reduced = state.reduce_debt(faction, *amount);
            if *econ_ap_for_unused && reduced < *amount {
                state.econ_ap = state.econ_ap.saturating_add(*amount - reduced);
            }
        }
        CardEffect::AddOpponentDebt { amount } => {
            state.add_debt(faction.opponent(), *amount, data);
        }
        CardEffect::ReduceOpponentDebtLimit { amount } => {
            let opp = faction.opponent();
            let at_limit = state.tracks(opp).debt >= state.tracks(opp).debt_limit;
            let t = state.tracks_mut(opp);
            t.debt_limit = t.debt_limit.saturating_sub(*amount).max(1);
            if at_limit {
                t.debt = t.debt.saturating_sub(*amount);
                state.score_vp_for(faction, 1);
            }
        }
        CardEffect::PlaceConflict { region, category, commodity, count, enemy_only } => {
            let opp_align = Alignment::from_faction(faction.opponent());
            let mut placed = 0u8;
            for &idx in &data.map_space_indices {
                if placed >= *count {
                    break;
                }
                let sd = &data.spaces[idx];
                if region.map_or(false, |r| sd.region != r) {
                    continue;
                }
                if category.map_or(false, |c| sd.category != c) {
                    continue;
                }
                if commodity.map_or(false, |cm| sd.commodity != Some(cm)) {
                    continue;
                }
                if sd.category == SpaceCategory::Fort || sd.category == SpaceCategory::Naval {
                    continue;
                }
                if *enemy_only && state.spaces[idx].alignment != opp_align {
                    continue;
                }
                if state.spaces[idx].conflict_markers == 0 {
                    state.spaces[idx].conflict_markers = 1;
                    state.spaces[idx].conflict_source = Some(
                        if *region == Some(Region::Caribbean) && *commodity == Some(Commodity::Sugar) {
                            ConflictSource::HaitianRev
                        } else {
                            ConflictSource::Generic
                        },
                    );
                    placed += 1;
                }
            }
        }
        CardEffect::UnflagSpace { region, category, commodity, country_prefix, count, friendly_instead } => {
            let target_align = if *friendly_instead {
                Alignment::from_faction(faction)
            } else {
                Alignment::from_faction(faction.opponent())
            };
            let mut done = 0u8;
            for &idx in &data.map_space_indices {
                if done >= *count {
                    break;
                }
                let sd = &data.spaces[idx];
                if region.map_or(false, |r| sd.region != r) {
                    continue;
                }
                if category.map_or(false, |c| sd.category != c) {
                    continue;
                }
                if commodity.map_or(false, |cm| sd.commodity != Some(cm)) {
                    continue;
                }
                if country_prefix.map_or(false, |p| !sd.name.starts_with(p)) {
                    continue;
                }
                if state.spaces[idx].alignment == target_align {
                    state.spaces[idx].alignment = Alignment::Neutral;
                    done += 1;
                }
            }
            if done > 0 {
                state.recompute_advantage_owners(data);
            }
        }
        CardEffect::ShiftSpace { region, category, country_prefix, count } => {
            let own_align = Alignment::from_faction(faction);
            let mut done = 0u8;
            for &idx in &data.map_space_indices {
                if done >= *count {
                    break;
                }
                let sd = &data.spaces[idx];
                if region.map_or(false, |r| sd.region != r) {
                    continue;
                }
                if category.map_or(false, |c| sd.category != c) {
                    continue;
                }
                if country_prefix.map_or(false, |p| !sd.name.starts_with(p)) {
                    continue;
                }
                if state.spaces[idx].alignment != own_align {
                    state.spaces[idx].alignment = own_align;
                    done += 1;
                }
            }
            if done > 0 {
                state.recompute_advantage_owners(data);
            }
        }
        CardEffect::DamageEnemyFort { region } => {
            let opp_align = Alignment::from_faction(faction.opponent());
            for &idx in &data.map_space_indices {
                let sd = &data.spaces[idx];
                if sd.category == SpaceCategory::Fort
                    && region.map_or(true, |r| sd.region == r)
                    && state.spaces[idx].alignment == opp_align
                    && !state.spaces[idx].fort_damaged
                {
                    state.spaces[idx].fort_damaged = true;
                    break;
                }
            }
        }
        CardEffect::ConstructSquadron { .. } => {
            let t = state.tracks_mut(faction);
            if t.unbuilt_squadrons > 0 {
                t.unbuilt_squadrons -= 1;
                t.navy_box_squadrons += 1;
            }
        }
        CardEffect::DisplaceEnemySquadron { region, remove_permanently } => {
            let opp = faction.opponent();
            for &idx in &data.map_space_indices {
                let sd = &data.spaces[idx];
                if sd.category == SpaceCategory::Naval
                    && region.map_or(true, |r| sd.region == r)
                    && state.spaces[idx].squadron == Some(opp)
                {
                    state.spaces[idx].squadron = None;
                    if !*remove_permanently {
                        state.tracks_mut(opp).navy_box_squadrons += 1;
                    }
                    break;
                }
            }
        }
        CardEffect::DrawBonusWarTile { count } => {
            for _ in 0..*count {
                state.assign_bonus_war_tile(faction, None);
            }
        }
        CardEffect::RemoveOpponentBonusWarTile { count } => {
            let opp = faction.opponent();
            for _ in 0..*count {
                if let Some(uw) = &mut state.upcoming_war {
                    // Remove 1 Bonus tile (>1 tile in a theater) from opponent if present
                    let mut removed = false;
                    for th in &mut uw.theaters {
                        let vec = match opp {
                            Faction::Britain => &mut th.britain_tiles,
                            Faction::France => &mut th.france_tiles,
                        };
                        if vec.len() > 1 {
                            if let Some(tid) = vec.pop() {
                                uw.remaining_bonus_pool[opp.idx()].push(tid);
                            }
                            match opp {
                                Faction::Britain => th.britain_tile_count = th.britain_tiles.len() as u8,
                                Faction::France => th.france_tile_count = th.france_tiles.len() as u8,
                            }
                            removed = true;
                            break;
                        }
                    }
                    if removed {
                        let t = state.tracks_mut(opp);
                        t.bonus_war_tiles_assigned = t.bonus_war_tiles_assigned.saturating_sub(1);
                    }
                }
            }
        }
        CardEffect::RefreshAdvantages { region, count } => {
            let mut done = 0u8;
            for adv in &data.advantages {
                if done >= *count {
                    break;
                }
                if region.map_or(true, |r| adv.region == r)
                    && state.advantages[adv.idx].owner == Some(faction)
                    && state.advantages[adv.idx].is_exhausted
                {
                    state.advantages[adv.idx].is_exhausted = false;
                    done += 1;
                }
            }
        }
        CardEffect::ExhaustOpponentAdvantages { count } => {
            let opp = faction.opponent();
            let mut done = 0u8;
            for adv in &data.advantages {
                if done >= *count {
                    break;
                }
                if state.advantages[adv.idx].owner == Some(opp)
                    && !state.advantages[adv.idx].is_exhausted
                {
                    state.advantages[adv.idx].is_exhausted = true;
                    done += 1;
                }
            }
        }
        CardEffect::SwapGlobalDemand => {
            let unused: Vec<Commodity> = Commodity::ALL
                .iter()
                .copied()
                .filter(|c| !state.global_demand.contains(c))
                .collect();
            if !unused.is_empty() && !state.global_demand.is_empty() {
                let pick = unused[state.rng.gen_range(unused.len())];
                state.global_demand[0] = pick;
            }
        }
        CardEffect::ScoreCommodity { commodity } => {
            let (br, fr) = count_commodity_markets(state, *commodity, data);
            let (vp_val, tp_val, debt_red) = commodity.demand_reward(state.era);
            if br > fr {
                state.score_vp_for(Faction::Britain, vp_val);
                state.tracks_mut(Faction::Britain).treaty_points += tp_val;
                state.reduce_debt(Faction::Britain, debt_red);
            } else if fr > br {
                state.score_vp_for(Faction::France, vp_val);
                state.tracks_mut(Faction::France).treaty_points += tp_val;
                state.reduce_debt(Faction::France, debt_red);
            }
        }
        CardEffect::PlaceByngMarker => {
            state.byng_marker_owner = Some(faction);
        }
        CardEffect::ScoreConditional { metric, vp_reward, ap_reward } => {
            let units: i8 = match metric {
                ScoreMetric::OpponentExcessDebt => {
                    let opp_d = state.tracks(faction.opponent()).debt as i16;
                    let own_d = state.tracks(faction).debt as i16;
                    (opp_d - own_d).clamp(0, 4) as i8
                }
                ScoreMetric::BritainFlagsInSpain => count_country_flags(state, "Spain", Faction::Britain, data) as i8,
                ScoreMetric::FranceFlagsInSpain => count_country_flags(state, "Spain", Faction::France, data) as i8,
                ScoreMetric::FriendlySquadronsPairs => {
                    let total = state.tracks(faction).navy_box_squadrons
                        + state.count_deployed_squadrons(faction, None, data);
                    (total / 2) as i8
                }
                ScoreMetric::MoreFlagsInNorthAmerica => {
                    let br = count_region_flags(state, Region::NorthAmerica, Faction::Britain, data);
                    let fr = count_region_flags(state, Region::NorthAmerica, Faction::France, data);
                    if (faction == Faction::Britain && br > fr) || (faction == Faction::France && fr > br) { 1 } else { 0 }
                }
                ScoreMetric::MoreIndiaMilitaryAssets => {
                    let assets = |f: Faction| -> u8 {
                        let align = Alignment::from_faction(f);
                        let sq = state.count_deployed_squadrons(f, Some(Region::India), data);
                        let other = data.map_space_indices.iter().filter(|&&i| {
                            let sd = &data.spaces[i];
                            sd.region == Region::India
                                && matches!(sd.category, SpaceCategory::Fort | SpaceCategory::Political)
                                && state.spaces[i].alignment == align
                        }).count() as u8;
                        sq + other
                    };
                    if assets(faction) > assets(faction.opponent()) { 1 } else { 0 }
                }
                ScoreMetric::NoEnemySquadronsInEurope => {
                    if state.count_deployed_squadrons(faction.opponent(), Some(Region::Europe), data) == 0 { 1 } else { 0 }
                }
                ScoreMetric::NoBritainFlagsInSpain => {
                    if count_country_flags(state, "Spain", Faction::Britain, data) == 0 { 1 } else { 0 }
                }
                ScoreMetric::NoBritainFlagsInSpainAndAustria => {
                    let s = count_country_flags(state, "Spain", Faction::Britain, data);
                    let a = count_country_flags(state, "Austria", Faction::Britain, data);
                    if s + a == 0 { 1 } else { 0 }
                }
                ScoreMetric::BothSavoyAndSardiniaFrench => {
                    let sv = count_country_flags(state, "Savoy", Faction::France, data);
                    let sd = count_country_flags(state, "Sardinia", Faction::France, data);
                    if sv > 0 && sd > 0 { 1 } else { 0 }
                }
                ScoreMetric::BothGermanStatesBritish => {
                    if count_country_flags(state, "German", Faction::Britain, data) >= 2 { 1 } else { 0 }
                }
                ScoreMetric::IndiaLocalAlliancesConflict => 1,
            };
            if units > 0 && *vp_reward != 0 {
                state.score_vp_for(faction, units.saturating_mul(*vp_reward));
            }
            if units > 0 {
                if let Some((ap_t, amt)) = ap_reward {
                    let gain = (units as u8).saturating_mul(*amt);
                    match ap_t {
                        ApType::Diplomacy => state.dip_ap = state.dip_ap.saturating_add(gain),
                        ApType::Military => state.mil_ap = state.mil_ap.saturating_add(gain),
                        ApType::Economic => state.econ_ap = state.econ_ap.saturating_add(gain),
                    }
                }
            }
        }
    }
    bonus_triggered
}

pub fn count_commodity_markets(state: &GameState, commodity: Commodity, data: &GameData) -> (u8, u8) {
    let mut br = 0u8;
    let mut fr = 0u8;
    for &idx in &data.map_space_indices {
        let sd = &data.spaces[idx];
        if sd.category == SpaceCategory::Market
            && sd.commodity == Some(commodity)
            && !state.spaces[idx].exhausted
            && state.spaces[idx].conflict_markers == 0
        {
            match state.spaces[idx].alignment {
                Alignment::Britain => br += 1,
                Alignment::France => fr += 1,
                _ => {}
            }
        }
    }
    (br, fr)
}

pub fn count_country_flags(state: &GameState, prefix: &str, faction: Faction, data: &GameData) -> u8 {
    let align = Alignment::from_faction(faction);
    data.map_space_indices
        .iter()
        .filter(|&&i| data.spaces[i].name.starts_with(prefix) && state.spaces[i].alignment == align)
        .count() as u8
}

pub fn count_region_flags(state: &GameState, region: Region, faction: Faction, data: &GameData) -> u8 {
    let align = Alignment::from_faction(faction);
    data.map_space_indices
        .iter()
        .filter(|&&i| data.spaces[i].region == region && state.spaces[i].alignment == align)
        .count() as u8
}

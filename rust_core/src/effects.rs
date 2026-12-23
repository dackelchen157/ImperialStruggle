use crate::data::{
    Alignment, ApType, Commodity, Faction, GameData, Region, SpaceCategory, SpaceSubCategory,
};
use crate::rules::{
    compute_market_isolated, execute_advantage_effect, is_space_unlocked,
};
use crate::state::{ConflictSource, GameState};
use serde::{Deserialize, Serialize};

/// Northern Colonies sub-region spaces (used by EV_33 Loge des Neuf Soeurs & EV_39 Stamp Act).
const NORTHERN_COLONIES_IDS: &[&str] = &[
    "Space_012", // Oswego
    "Space_013", // Albany
    "Space_014", // Mass. Bay
    "Space_019", // Philadelphia
    "Space_021", // Allegheny
    "Space_024", // Sons of Liberty
    "Space_025", // USA Prestige 1
    "Space_026", // USA Prestige 2
    "Space_027", // Cumberland
    "Space_029", // Virginia
    "Space_030", // Chesapeake
];

/// Conditions required to trigger the "Bonus:" clause (or conditional base clause) of an Event Card.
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
    HasBritainFlagInSpain,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
    ConditionalEffect {
        condition: BonusCondition,
        effect: Box<CardEffect>,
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
        country_prefixes: &'static [&'static str],
        sub_region_ids: &'static [&'static str],
        count: u8,
        enemy_only: bool,
        unprotected_only: bool,
        per_india_local_alliance: bool,
        haitian_rev: bool,
    },
    UnflagSpace {
        region: Option<Region>,
        category: Option<SpaceCategory>,
        sub_category: Option<SpaceSubCategory>,
        commodity: Option<Commodity>,
        country_prefixes: &'static [&'static str],
        exclude_prefixes: &'static [&'static str],
        count: u8,
        friendly_instead: bool,
        avoid_isolation: bool,
    },
    ShiftSpace {
        region: Option<Region>,
        category: Option<SpaceCategory>,
        sub_category: Option<SpaceSubCategory>,
        commodity: Option<Commodity>,
        country_prefixes: &'static [&'static str],
        count: u8,
        /// When `true` ("Take control of"), flips directly to friendly alignment;
        /// when `false` ("Shift"), shifts 1 step (Enemy -> Neutral, Neutral/Spain -> Friendly).
        take_control: bool,
        /// If > 0 and all matching spaces are already friendly-controlled, score this VP instead (EV_09 FR).
        score_vp_if_already_controlled: i8,
    },
    DamageEnemyFort {
        region: Option<Region>,
    },
    DamageFortOrShift {
        damage_region: Region,
        fallback_shift: Box<CardEffect>,
    },
    HyderAliChoice,
    OpponentMilitaryPenalty {
        count: u8,
    },
    ConstructSquadron {
        free: bool,
    },
    BuildSquadronWithCost,
    DiscountSquadronConstruction {
        amount: u8,
    },
    DiscountSpainAustriaUnflag,
    DisplaceEnemySquadron {
        region: Option<Region>,
        remove_permanently: bool,
    },
    SendSquadronToTurnTrack {
        target_opponent: bool,
        vp_if_removed: i8,
    },
    DrawBonusWarTile {
        count: u8,
    },
    DrawBonusWarTilesPerCountry {
        country_prefix: &'static str,
        theater_idx: usize,
    },
    RemoveOpponentBonusWarTile {
        count: u8,
    },
    RefreshAdvantages {
        region: Option<Region>,
        count: u8,
    },
    ActivateAdvantageFree {
        region: Option<Region>,
        exclude_europe: bool,
    },
    ExhaustOpponentAdvantages {
        count: u8,
    },
    SwapGlobalDemand,
    PutCommodityInGlobalDemand(&'static [Commodity]),
    ScoreCommodity {
        commodity: Commodity,
    },
    PlaceByngMarker,
    NootkaSpainBonus,
    ScoreGovernanceBonusVp {
        base_vp: i8,
        governance_vp: i8,
    },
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

/// Returns the structured `CardEffect` for any Event Card (1..=41), verified against `data/cards.json`.
pub fn event_card_effect(card_number: u8) -> CardEffect {
    use ApType::*;
    use BonusCondition::*;
    use CardEffect::*;
    use Commodity::*;
    use Region::*;
    use SpaceCategory::*;
    use SpaceSubCategory as Sub;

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
            PlaceConflict {
                region: Some(India),
                category: None,
                commodity: None,
                country_prefixes: &[],
                sub_region_ids: &[],
                count: 1,
                enemy_only: false,
                unprotected_only: false,
                per_india_local_alliance: true,
                haitian_rev: false,
            },
            Keyword("Mercantilism"),
            DamageFortOrShift {
                damage_region: India,
                fallback_shift: Box::new(ShiftSpace {
                    region: Some(India),
                    category: Some(Market),
                    sub_category: None,
                    commodity: Some(Cotton),
                    country_prefixes: &[],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                }),
            },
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
                UnflagSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &[],
                    exclude_prefixes: &["Spain", "Austria"],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
            ),
        ),
        // 03 Tropical Diseases
        3 => with_bonus(
            Composite(vec![
                UnflagSpace {
                    region: Some(Caribbean),
                    category: Some(Market),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &[],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
                UnflagSpace {
                    region: Some(Caribbean),
                    category: Some(Market),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &[],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: true,
                    avoid_isolation: false,
                },
            ]),
            Keyword("Scholarship"),
            UnflagSpace {
                region: Some(Caribbean),
                category: Some(Market),
                sub_category: None,
                commodity: None,
                country_prefixes: &[],
                exclude_prefixes: &[],
                count: 1,
                friendly_instead: false,
                avoid_isolation: false,
            },
        ),
        // 04 South Sea Speculation
        4 => with_bonus(
            UnflagSpace {
                region: None,
                category: Some(Market),
                sub_category: None,
                commodity: None,
                country_prefixes: &[],
                exclude_prefixes: &[],
                count: 1,
                friendly_instead: false,
                avoid_isolation: true,
            },
            Keyword("Finance"),
            DiscountSquadronConstruction { amount: 2 },
        ),
        // 05 War of Jenkins' Ear
        5 => split(
            with_bonus(
                ReduceDebt { amount: 2, econ_ap_for_unused: false },
                Keyword("Mercantilism"),
                AddOpponentDebt { amount: 1 },
            ),
            with_bonus(
                PlaceConflict {
                    region: Some(Caribbean),
                    category: Some(Market),
                    commodity: None,
                    country_prefixes: &[],
                    sub_region_ids: &[],
                    count: 1,
                    enemy_only: true,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
                Keyword("Mercantilism"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
        ),
        // 06 Native American Alliances
        6 => split(
            with_bonus(
                ShiftSpace {
                    region: Some(NorthAmerica),
                    category: Some(Political),
                    sub_category: Some(Sub::LocalAlliance),
                    commodity: None,
                    country_prefixes: &[],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
                Keyword("Mercantilism"),
                ActivateAdvantageFree {
                    region: Some(NorthAmerica),
                    exclude_europe: false,
                },
            ),
            with_bonus(
                GainAp { ap_type: Economic, amount: 2, region: Some(NorthAmerica) },
                Keyword("Mercantilism"),
                UnflagSpace {
                    region: Some(NorthAmerica),
                    category: Some(Political),
                    sub_category: Some(Sub::LocalAlliance),
                    commodity: None,
                    country_prefixes: &[],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
            ),
        ),
        // 07 Austro-Spanish Rivalry
        7 => split(
            with_bonus(
                PlaceConflict {
                    region: Some(Europe),
                    category: Some(Political),
                    commodity: None,
                    country_prefixes: &["Spain"],
                    sub_region_ids: &[],
                    count: 1,
                    enemy_only: false,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
                Keyword("Governance"),
                RemoveOpponentBonusWarTile { count: 1 },
            ),
            with_bonus(
                UnflagSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Dutch"],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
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
                    ShiftSpace {
                        region: Some(Europe),
                        category: Some(Political),
                        sub_category: None,
                        commodity: None,
                        country_prefixes: &["German"],
                        count: 1,
                        take_control: false,
                        score_vp_if_already_controlled: 0,
                    },
                    ScoreConditional {
                        metric: ScoreMetric::BothGermanStatesBritish,
                        vp_reward: 2,
                        ap_reward: None,
                    },
                ]),
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
            with_bonus(
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Russia"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 2,
                },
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
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Spain", "Austria"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
                Keyword("Style"),
                ScoreConditional {
                    metric: ScoreMetric::NoBritainFlagsInSpainAndAustria,
                    vp_reward: 2,
                    ap_reward: None,
                },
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
                UnflagSpace {
                    region: None,
                    category: Some(Market),
                    sub_category: None,
                    commodity: Some(Cotton),
                    country_prefixes: &[],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
                Keyword("Mercantilism"),
                DisplaceEnemySquadron { region: None, remove_permanently: false },
            ),
        ),
        // 12 Military Spending Overruns
        12 => with_bonus(
            OpponentMilitaryPenalty { count: 1 },
            MoreAvailableDebt { min_margin: 1 },
            OpponentMilitaryPenalty { count: 1 },
        ),
        // 13 Alberoni's Ambition
        13 => split(
            with_bonus(
                GainAp { ap_type: Economic, amount: 2, region: None },
                Keyword("Governance"),
                GainAp { ap_type: Economic, amount: 1, region: None },
            ),
            with_bonus(
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: Some(Sub::Alliance),
                    commodity: None,
                    country_prefixes: &["Austria", "Dutch", "Spain"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
                Keyword("Governance"),
                ScoreConditional {
                    metric: ScoreMetric::BothSavoyAndSardiniaFrench,
                    vp_reward: 3,
                    ap_reward: None,
                },
            ),
        ),
        // 14 Famine in Ireland
        14 => split(
            UnflagSpace {
                region: Some(Europe),
                category: Some(Political),
                sub_category: None,
                commodity: None,
                country_prefixes: &["Ireland", "Scotland"],
                exclude_prefixes: &[],
                count: 1,
                friendly_instead: false,
                avoid_isolation: false,
            },
            DrawBonusWarTilesPerCountry {
                country_prefix: "Ireland",
                theater_idx: 3, // Jacobite Rebellion theater
            },
        ),
        // 15 Interest Payments
        15 => with_bonus(
            ReduceOpponentDebtLimit { amount: 1 },
            MoreAvailableDebt { min_margin: 1 },
            ReduceDebt { amount: 2, econ_ap_for_unused: false },
        ),
        // 16 Caribbean Slave Unrest
        16 => with_bonus(
            PlaceConflict {
                region: Some(Caribbean),
                category: Some(Market),
                commodity: None,
                country_prefixes: &[],
                sub_region_ids: &[],
                count: 1,
                enemy_only: false,
                unprotected_only: false,
                per_india_local_alliance: false,
                haitian_rev: false,
            },
            MoreBonusWarTiles,
            PlaceConflict {
                region: Some(Caribbean),
                category: Some(Market),
                commodity: None,
                country_prefixes: &[],
                sub_region_ids: &[],
                count: 1,
                enemy_only: false,
                unprotected_only: false,
                per_india_local_alliance: false,
                haitian_rev: false,
            },
        ),
        // 17 Pacte de Famille
        17 => split(
            with_bonus(
                DiscountSpainAustriaUnflag,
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
            SendSquadronToTurnTrack {
                target_opponent: true,
                vp_if_removed: 0,
            },
        ),
        // 19 Le Beau Monde
        19 => split(
            with_bonus(
                PutCommodityInGlobalDemand(&[Furs, Cotton]),
                Keyword("Style"),
                GainAp { ap_type: Economic, amount: 1, region: None },
            ),
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 1, region: Some(Europe) },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
            ),
        ),
        // 20 Hyder Ali
        20 => with_bonus(
            HyderAliChoice,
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
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Sardinia", "Savoy"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
                Keyword("Governance"),
                ScoreConditional {
                    metric: ScoreMetric::NoEnemySquadronsInEurope,
                    vp_reward: 1,
                    ap_reward: None,
                },
            ),
            with_bonus(
                UnflagSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &[],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
                Keyword("Governance"),
                ScoreConditional {
                    metric: ScoreMetric::NoBritainFlagsInSpain,
                    vp_reward: 1,
                    ap_reward: None,
                },
            ),
        ),
        // 23 European Panic
        23 => with_bonus(
            ScoreConditional {
                metric: ScoreMetric::OpponentExcessDebt,
                vp_reward: 1,
                ap_reward: None,
            },
            MoreAvailableDebt { min_margin: 3 },
            UnflagSpace {
                region: Some(Europe),
                category: Some(Political),
                sub_category: None,
                commodity: None,
                country_prefixes: &[],
                exclude_prefixes: &[],
                count: 1,
                friendly_instead: false,
                avoid_isolation: false,
            },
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
                SendSquadronToTurnTrack {
                    target_opponent: false,
                    vp_if_removed: 2,
                },
                Keyword("Governance"),
                BuildSquadronWithCost,
            ),
            with_bonus(
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Spain"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
                Keyword("Governance"),
                GainAp { ap_type: Diplomacy, amount: 1, region: None },
            ),
        ),
        // 26 Salon d'Hercule
        26 => split(
            with_bonus(
                AddOpponentDebt { amount: 1 },
                Keyword("Style"),
                AddOpponentDebt { amount: 2 },
            ),
            with_bonus(
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
                Keyword("Style"),
                GainAp { ap_type: Diplomacy, amount: 2, region: Some(Europe) },
            ),
        ),
        // 27 Bengal Famine
        27 => PlaceConflict {
            region: Some(India),
            category: None,
            commodity: None,
            country_prefixes: &[],
            sub_region_ids: &[],
            count: 2,
            enemy_only: false,
            unprotected_only: false,
            per_india_local_alliance: false,
            haitian_rev: false,
        },
        // 28 Father Le Loutre
        28 => split(
            with_bonus(
                PlaceConflict {
                    region: Some(NorthAmerica),
                    category: Some(Market),
                    commodity: Some(Fish),
                    country_prefixes: &[],
                    sub_region_ids: &[],
                    count: 1,
                    enemy_only: false,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
                Keyword("Governance"),
                GainAp { ap_type: Military, amount: 2, region: Some(NorthAmerica) },
            ),
            with_bonus(
                PlaceConflict {
                    region: None,
                    category: Some(Market),
                    commodity: None,
                    country_prefixes: &[],
                    sub_region_ids: &[],
                    count: 1,
                    enemy_only: true,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
                Keyword("Governance"),
                GainAp { ap_type: Economic, amount: 2, region: Some(NorthAmerica) },
            ),
        ),
        // 29 War of the Polish Succession
        29 => split(
            with_bonus(
                GainTp { amount: 2 },
                Keyword("Finance"),
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Russia"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
            ),
            with_bonus(
                GainVp { amount: 2 },
                Keyword("Finance"),
                ShiftSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Russia", "Sweden"],
                    count: 1,
                    take_control: false,
                    score_vp_if_already_controlled: 0,
                },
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
                NootkaSpainBonus,
            ),
            with_bonus(
                DisplaceEnemySquadron { region: None, remove_permanently: false },
                Keyword("Mercantilism"),
                ConstructSquadron { free: true },
            ),
        ),
        // 32 Haitian Revolution
        32 => with_bonus(
            PlaceConflict {
                region: Some(Caribbean),
                category: Some(Market),
                commodity: Some(Sugar),
                country_prefixes: &[],
                sub_region_ids: &[],
                count: 1,
                enemy_only: false,
                unprotected_only: false,
                per_india_local_alliance: false,
                haitian_rev: true,
            },
            MoreBonusWarTiles,
            PlaceConflict {
                region: Some(Caribbean),
                category: Some(Market),
                commodity: Some(Sugar),
                country_prefixes: &[],
                sub_region_ids: &[],
                count: 2,
                enemy_only: false,
                unprotected_only: false,
                per_india_local_alliance: false,
                haitian_rev: true,
            },
        ),
        // 33 Loge des Neuf Soeurs
        33 => split(
            with_bonus(
                PlaceConflict {
                    region: Some(NorthAmerica),
                    category: None,
                    commodity: None,
                    country_prefixes: &[],
                    sub_region_ids: NORTHERN_COLONIES_IDS,
                    count: 1,
                    enemy_only: false,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
                Keyword("Style"),
                ScoreConditional {
                    metric: ScoreMetric::MoreFlagsInNorthAmerica,
                    vp_reward: 3,
                    ap_reward: None,
                },
            ),
            with_bonus(
                ActivateAdvantageFree {
                    region: None,
                    exclude_europe: true,
                },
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
                ScoreGovernanceBonusVp {
                    base_vp: 2,
                    governance_vp: 3,
                },
            ),
        ),
        // 35 Jesuit Abolition
        35 => split(
            with_bonus(
                UnflagSpace {
                    region: Some(Caribbean),
                    category: Some(Market),
                    sub_category: None,
                    commodity: Some(Sugar),
                    country_prefixes: &[],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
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
            ConditionalEffect {
                condition: MoreAvailableDebt { min_margin: 1 },
                effect: Box::new(GainAp { ap_type: Economic, amount: 3, region: None }),
            },
            MoreAvailableDebt { min_margin: 3 },
            GainVp { amount: 2 },
        ),
        // 38 East Asia Piracy
        38 => ScoreConditional {
            metric: ScoreMetric::MoreIndiaMilitaryAssets,
            vp_reward: 3,
            ap_reward: None,
        },
        // 39 Stamp Act
        39 => split(
            with_bonus(
                ReduceDebt { amount: 2, econ_ap_for_unused: false },
                Keyword("Mercantilism"),
                GainAp { ap_type: Economic, amount: 2, region: None },
            ),
            with_bonus(
                PlaceConflict {
                    region: Some(NorthAmerica),
                    category: None,
                    commodity: None,
                    country_prefixes: &[],
                    sub_region_ids: NORTHERN_COLONIES_IDS,
                    count: 1,
                    enemy_only: false,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
                Keyword("Mercantilism"),
                PlaceConflict {
                    region: Some(NorthAmerica),
                    category: None,
                    commodity: None,
                    country_prefixes: &[],
                    sub_region_ids: NORTHERN_COLONIES_IDS,
                    count: 2,
                    enemy_only: false,
                    unprotected_only: false,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                },
            ),
        ),
        // 40 Falklands Crisis
        40 => split(
            with_bonus(
                ScoreConditional {
                    metric: ScoreMetric::HasBritainFlagInSpain,
                    vp_reward: 1,
                    ap_reward: None,
                },
                ControlsAdvantage("Mediterranean Intrigue"),
                UnflagSpace {
                    region: Some(Europe),
                    category: Some(Political),
                    sub_category: None,
                    commodity: None,
                    country_prefixes: &["Spain"],
                    exclude_prefixes: &[],
                    count: 1,
                    friendly_instead: false,
                    avoid_isolation: false,
                },
            ),
            with_bonus(
                ScoreConditional {
                    metric: ScoreMetric::FranceFlagsInSpain,
                    vp_reward: 0,
                    ap_reward: Some((Military, 1)),
                },
                ControlsAdvantage("Mediterranean Intrigue"),
                DisplaceEnemySquadron { region: None, remove_permanently: true },
            ),
        ),
        // 41 Cook and Bougainville
        41 => split(
            with_bonus(
                ScoreConditional {
                    metric: ScoreMetric::FriendlySquadronsPairs,
                    vp_reward: 0,
                    ap_reward: Some((Economic, 1)),
                },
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

fn matches_prefixes(name: &str, prefixes: &[&str]) -> bool {
    prefixes.is_empty() || prefixes.iter().any(|p| name.starts_with(p))
}

fn matches_sub_category(actual: SpaceSubCategory, req: Option<SpaceSubCategory>) -> bool {
    match req {
        None => true,
        Some(SpaceSubCategory::Alliance) => matches!(
            actual,
            SpaceSubCategory::Alliance | SpaceSubCategory::AlliancePrestige
        ),
        Some(other) => actual == other,
    }
}

fn is_protected_by_opponent(state: &GameState, faction: Faction, idx: usize, data: &GameData) -> bool {
    let opp = faction.opponent();
    let opp_align = Alignment::from_faction(opp);
    data.spaces[idx].adjacent.iter().any(|&nb| {
        let nb_def = &data.spaces[nb];
        let nb_st = &state.spaces[nb];
        (nb_def.sub_category == SpaceSubCategory::Fort
            && nb_st.alignment == opp_align
            && !nb_st.fort_damaged)
            || (nb_def.category == SpaceCategory::Naval && nb_st.squadron == Some(opp))
    })
}

/// Computes priority key for AI / automatic Event target selection (higher = better for `faction`).
fn space_target_priority(state: &GameState, faction: Faction, idx: usize, data: &GameData) -> (u8, u8, u8, u8, usize) {
    let sd = &data.spaces[idx];
    let st = state.spaces[idx];
    let opp_align = Alignment::from_faction(faction.opponent());
    let is_enemy: u8 = u8::from(st.alignment == opp_align);
    let gd_hit: u8 = sd
        .commodity
        .map_or(0, |c| u8::from(state.global_demand.contains(&c)));
    let prestige_or_adv: u8 = u8::from(sd.is_prestige || sd.connected_advantage.is_some());
    (is_enemy, gd_hit, prestige_or_adv, sd.control_cost, usize::MAX - idx)
}

/// Returns the list of valid selectable board space indices for the primary board-targeting
/// clause of Event Card `card_number` when played by `faction` (used by WPF interactive target modal).
pub fn get_event_card_valid_targets(
    state: &GameState,
    faction: Faction,
    card_number: u8,
    data: &GameData,
) -> Vec<usize> {
    let eff = event_card_effect(card_number);
    collect_effect_targets(state, faction, &eff, data)
}

fn collect_effect_targets(
    state: &GameState,
    faction: Faction,
    effect: &CardEffect,
    data: &GameData,
) -> Vec<usize> {
    match effect {
        CardEffect::FactionSplit { britain, france } => match faction {
            Faction::Britain => collect_effect_targets(state, faction, britain, data),
            Faction::France => collect_effect_targets(state, faction, france, data),
        },
        CardEffect::WithBonus { base, condition, bonus } => {
            let base_targets = collect_effect_targets(state, faction, base, data);
            if !base_targets.is_empty() {
                return base_targets;
            }
            if evaluate_bonus_condition(state, faction, condition, data) {
                return collect_effect_targets(state, faction, bonus, data);
            }
            Vec::new()
        }
        CardEffect::Composite(list) => {
            for e in list {
                let t = collect_effect_targets(state, faction, e, data);
                if !t.is_empty() {
                    return t;
                }
            }
            Vec::new()
        }
        CardEffect::ShiftSpace {
            region,
            category,
            sub_category,
            commodity,
            country_prefixes,
            ..
        } => {
            let own_align = Alignment::from_faction(faction);
            data.map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    is_space_unlocked(state, idx, data)
                        && state.spaces[idx].alignment != own_align
                        && region.map_or(true, |r| sd.region == r)
                        && category.map_or(true, |c| sd.category == c)
                        && matches_sub_category(sd.sub_category, *sub_category)
                        && commodity.map_or(true, |cm| sd.commodity == Some(cm))
                        && matches_prefixes(&sd.name, country_prefixes)
                })
                .collect()
        }
        CardEffect::UnflagSpace {
            region,
            category,
            sub_category,
            commodity,
            country_prefixes,
            exclude_prefixes,
            friendly_instead,
            ..
        } => {
            let target_align = if *friendly_instead {
                Alignment::from_faction(faction)
            } else {
                Alignment::from_faction(faction.opponent())
            };
            data.map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    is_space_unlocked(state, idx, data)
                        && state.spaces[idx].alignment == target_align
                        && region.map_or(true, |r| sd.region == r)
                        && category.map_or(true, |c| sd.category == c)
                        && matches_sub_category(sd.sub_category, *sub_category)
                        && commodity.map_or(true, |cm| sd.commodity == Some(cm))
                        && matches_prefixes(&sd.name, country_prefixes)
                        && !exclude_prefixes.iter().any(|ex| sd.name.starts_with(ex))
                })
                .collect()
        }
        CardEffect::PlaceConflict {
            region,
            category,
            commodity,
            country_prefixes,
            sub_region_ids,
            enemy_only,
            unprotected_only,
            ..
        } => {
            let opp_align = Alignment::from_faction(faction.opponent());
            let mut candidates: Vec<usize> = data
                .map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    is_space_unlocked(state, idx, data)
                        && state.spaces[idx].conflict_markers == 0
                        && !matches!(sd.category, SpaceCategory::Fort | SpaceCategory::Territory)
                        && sd.category != SpaceCategory::Naval
                        && region.map_or(true, |r| sd.region == r)
                        && category.map_or(true, |c| sd.category == c)
                        && commodity.map_or(true, |cm| sd.commodity == Some(cm))
                        && matches_prefixes(&sd.name, country_prefixes)
                        && (sub_region_ids.is_empty() || sub_region_ids.contains(&sd.id.as_str()))
                        && (!*enemy_only || state.spaces[idx].alignment == opp_align)
                        && (!*unprotected_only || !is_protected_by_opponent(state, faction, idx, data))
                })
                .collect();
            // Fallback to full region if strict sub-region list has no unconflicted spaces left
            if candidates.is_empty() && !sub_region_ids.is_empty() {
                candidates = data
                    .map_space_indices
                    .iter()
                    .copied()
                    .filter(|&idx| {
                        let sd = &data.spaces[idx];
                        is_space_unlocked(state, idx, data)
                            && state.spaces[idx].conflict_markers == 0
                            && !matches!(sd.category, SpaceCategory::Fort | SpaceCategory::Territory)
                            && sd.category != SpaceCategory::Naval
                            && region.map_or(true, |r| sd.region == r)
                    })
                    .collect();
            }
            candidates
        }
        CardEffect::HyderAliChoice => {
            let own_align = Alignment::from_faction(faction);
            let local_alliances: Vec<usize> = data
                .map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    is_space_unlocked(state, idx, data)
                        && sd.region == Region::India
                        && sd.sub_category == SpaceSubCategory::LocalAlliance
                        && state.spaces[idx].alignment != own_align
                })
                .collect();
            if !local_alliances.is_empty() {
                local_alliances
            } else {
                data.map_space_indices
                    .iter()
                    .copied()
                    .filter(|&idx| {
                        let sd = &data.spaces[idx];
                        is_space_unlocked(state, idx, data)
                            && sd.region == Region::India
                            && !matches!(sd.category, SpaceCategory::Fort | SpaceCategory::Territory)
                            && sd.category != SpaceCategory::Naval
                            && state.spaces[idx].conflict_markers == 0
                            && !is_protected_by_opponent(state, faction, idx, data)
                    })
                    .collect()
            }
        }
        CardEffect::DisplaceEnemySquadron { region, .. } => {
            let opp = faction.opponent();
            data.map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    sd.category == SpaceCategory::Naval
                        && region.map_or(true, |r| sd.region == r)
                        && state.spaces[idx].squadron == Some(opp)
                })
                .collect()
        }
        CardEffect::DamageEnemyFort { region } => {
            let opp_align = Alignment::from_faction(faction.opponent());
            data.map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    sd.sub_category == SpaceSubCategory::Fort
                        && region.map_or(true, |r| sd.region == r)
                        && state.spaces[idx].alignment == opp_align
                        && !state.spaces[idx].fort_damaged
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Executes a `CardEffect` deterministically on `state` for `faction` (AI / automatic targeting).
/// Returns `true` if a `WithBonus` bonus clause triggered (used by Lavoisier M-26).
pub fn execute_card_effect(
    state: &mut GameState,
    faction: Faction,
    effect: &CardEffect,
    data: &GameData,
) -> bool {
    let mut pref = None;
    execute_card_effect_inner(state, faction, effect, &mut pref, data)
}

/// Executes a `CardEffect` with an optional human-selected `preferred_target` space index.
pub fn execute_card_effect_with_target(
    state: &mut GameState,
    faction: Faction,
    effect: &CardEffect,
    preferred_target: Option<usize>,
    data: &GameData,
) -> bool {
    let mut pref = preferred_target;
    execute_card_effect_inner(state, faction, effect, &mut pref, data)
}

fn execute_card_effect_inner(
    state: &mut GameState,
    faction: Faction,
    effect: &CardEffect,
    preferred_target: &mut Option<usize>,
    data: &GameData,
) -> bool {
    let mut bonus_triggered = false;
    match effect {
        CardEffect::NoOp | CardEffect::MinistryPassive { .. } => {}
        CardEffect::Composite(list) => {
            for e in list {
                if execute_card_effect_inner(state, faction, e, preferred_target, data) {
                    bonus_triggered = true;
                }
            }
        }
        CardEffect::FactionSplit { britain, france } => {
            let chosen = match faction {
                Faction::Britain => britain,
                Faction::France => france,
            };
            bonus_triggered = execute_card_effect_inner(state, faction, chosen, preferred_target, data);
        }
        CardEffect::WithBonus { base, condition, bonus } => {
            execute_card_effect_inner(state, faction, base, preferred_target, data);
            if evaluate_bonus_condition(state, faction, condition, data) {
                if let BonusCondition::Keyword(kw) = condition {
                    state.reveal_keyword_ministry(faction, kw, data);
                }
                execute_card_effect_inner(state, faction, bonus, preferred_target, data);
                bonus_triggered = true;
            }
        }
        CardEffect::ConditionalEffect { condition, effect: inner } => {
            if evaluate_bonus_condition(state, faction, condition, data) {
                if let BonusCondition::Keyword(kw) = condition {
                    state.reveal_keyword_ministry(faction, kw, data);
                }
                execute_card_effect_inner(state, faction, inner, preferred_target, data);
            }
        }
        CardEffect::GainAp { ap_type, amount, .. } => {
            state.add_bonus_ap(*ap_type, *amount);
        }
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
                state.add_bonus_ap(ApType::Economic, *amount - reduced);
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
        CardEffect::PlaceConflict {
            region,
            category,
            commodity,
            country_prefixes,
            sub_region_ids,
            count,
            enemy_only,
            unprotected_only,
            per_india_local_alliance,
            haitian_rev,
        } => {
            let own_align = Alignment::from_faction(faction);
            let opp_align = Alignment::from_faction(faction.opponent());
            let target_count: u8 = if *per_india_local_alliance {
                data.map_space_indices
                    .iter()
                    .filter(|&&i| {
                        let sd = &data.spaces[i];
                        sd.region == Region::India
                            && sd.sub_category == SpaceSubCategory::LocalAlliance
                            && state.spaces[i].alignment == own_align
                    })
                    .count() as u8
            } else {
                *count
            };
            let source = if *haitian_rev {
                ConflictSource::HaitianRev
            } else {
                ConflictSource::Generic
            };

            for _ in 0..target_count {
                let mut candidates: Vec<usize> = data
                    .map_space_indices
                    .iter()
                    .copied()
                    .filter(|&idx| {
                        let sd = &data.spaces[idx];
                        is_space_unlocked(state, idx, data)
                            && state.spaces[idx].conflict_markers == 0
                            && !matches!(sd.category, SpaceCategory::Fort | SpaceCategory::Territory)
                            && sd.category != SpaceCategory::Naval
                            && region.map_or(true, |r| sd.region == r)
                            && category.map_or(true, |c| sd.category == c)
                            && commodity.map_or(true, |cm| sd.commodity == Some(cm))
                            && matches_prefixes(&sd.name, country_prefixes)
                            && (sub_region_ids.is_empty() || sub_region_ids.contains(&sd.id.as_str()))
                            && (!*enemy_only || state.spaces[idx].alignment == opp_align)
                            && (!*unprotected_only || !is_protected_by_opponent(state, faction, idx, data))
                    })
                    .collect();
                if candidates.is_empty() && !sub_region_ids.is_empty() {
                    candidates = data
                        .map_space_indices
                        .iter()
                        .copied()
                        .filter(|&idx| {
                            let sd = &data.spaces[idx];
                            is_space_unlocked(state, idx, data)
                                && state.spaces[idx].conflict_markers == 0
                                && !matches!(sd.category, SpaceCategory::Fort | SpaceCategory::Territory)
                                && sd.category != SpaceCategory::Naval
                                && region.map_or(true, |r| sd.region == r)
                        })
                        .collect();
                }

                let chosen = if let Some(pref) = *preferred_target {
                    if candidates.contains(&pref) {
                        *preferred_target = None;
                        Some(pref)
                    } else {
                        candidates
                            .into_iter()
                            .max_by_key(|&idx| space_target_priority(state, faction, idx, data))
                    }
                } else {
                    candidates
                        .into_iter()
                        .max_by_key(|&idx| space_target_priority(state, faction, idx, data))
                };

                if let Some(idx) = chosen {
                    state.spaces[idx].conflict_markers = 1;
                    state.spaces[idx].conflict_source = Some(source);
                    state.recompute_advantage_owners(data);
                } else {
                    break;
                }
            }
        }
        CardEffect::UnflagSpace {
            region,
            category,
            sub_category,
            commodity,
            country_prefixes,
            exclude_prefixes,
            count,
            friendly_instead,
            avoid_isolation,
        } => {
            let target_align = if *friendly_instead {
                Alignment::from_faction(faction)
            } else {
                Alignment::from_faction(faction.opponent())
            };
            let mut done = 0u8;
            for _ in 0..*count {
                let candidates: Vec<usize> = data
                    .map_space_indices
                    .iter()
                    .copied()
                    .filter(|&idx| {
                        let sd = &data.spaces[idx];
                        is_space_unlocked(state, idx, data)
                            && state.spaces[idx].alignment == target_align
                            && region.map_or(true, |r| sd.region == r)
                            && category.map_or(true, |c| sd.category == c)
                            && matches_sub_category(sd.sub_category, *sub_category)
                            && commodity.map_or(true, |cm| sd.commodity == Some(cm))
                            && matches_prefixes(&sd.name, country_prefixes)
                            && !exclude_prefixes.iter().any(|ex| sd.name.starts_with(ex))
                    })
                    .collect();

                // EV_04 South Sea Speculation: prefer a Market whose removal does not Isolate any other Market
                let filtered: Vec<usize> = if *avoid_isolation {
                    let non_iso: Vec<usize> = candidates
                        .iter()
                        .copied()
                        .filter(|&idx| {
                            let mut probe = state.clone();
                            probe.spaces[idx].alignment = Alignment::Neutral;
                            !data.spaces[idx].adjacent.iter().any(|&nb| {
                                data.spaces[nb].category == SpaceCategory::Market
                                    && state.spaces[nb].alignment == target_align
                                    && !compute_market_isolated(state, nb, data)
                                    && compute_market_isolated(&probe, nb, data)
                            })
                        })
                        .collect();
                    if !non_iso.is_empty() { non_iso } else { candidates }
                } else {
                    candidates
                };

                let chosen = if let Some(pref) = *preferred_target {
                    if !*friendly_instead && filtered.contains(&pref) {
                        *preferred_target = None;
                        Some(pref)
                    } else {
                        None
                    }
                } else {
                    None
                }
                .or_else(|| {
                    if *friendly_instead {
                        // When removing our own flag (EV_03), sacrifice lowest-value friendly Market
                        filtered
                            .into_iter()
                            .min_by_key(|&idx| space_target_priority(state, faction.opponent(), idx, data))
                    } else {
                        filtered
                            .into_iter()
                            .max_by_key(|&idx| space_target_priority(state, faction, idx, data))
                    }
                });

                if let Some(idx) = chosen {
                    state.spaces[idx].alignment = Alignment::Neutral;
                    state.spaces[idx].huguenot_marker = false;
                    // Rule 3.8.2: Removing/changing a space's control status removes any Conflict marker
                    state.spaces[idx].conflict_markers = 0;
                    state.spaces[idx].conflict_source = None;
                    done += 1;
                } else {
                    break;
                }
            }
            if done > 0 {
                state.recompute_advantage_owners(data);
            }
        }
        CardEffect::ShiftSpace {
            region,
            category,
            sub_category,
            commodity,
            country_prefixes,
            count,
            take_control,
            score_vp_if_already_controlled,
        } => {
            let own_align = Alignment::from_faction(faction);
            let mut done = 0u8;
            for _ in 0..*count {
                let candidates: Vec<usize> = data
                    .map_space_indices
                    .iter()
                    .copied()
                    .filter(|&idx| {
                        let sd = &data.spaces[idx];
                        is_space_unlocked(state, idx, data)
                            && state.spaces[idx].alignment != own_align
                            && region.map_or(true, |r| sd.region == r)
                            && category.map_or(true, |c| sd.category == c)
                            && matches_sub_category(sd.sub_category, *sub_category)
                            && commodity.map_or(true, |cm| sd.commodity == Some(cm))
                            && matches_prefixes(&sd.name, country_prefixes)
                    })
                    .collect();

                let chosen = if let Some(pref) = *preferred_target {
                    if candidates.contains(&pref) {
                        *preferred_target = None;
                        Some(pref)
                    } else {
                        candidates
                            .into_iter()
                            .max_by_key(|&idx| space_target_priority(state, faction, idx, data))
                    }
                } else {
                    candidates
                        .into_iter()
                        .max_by_key(|&idx| space_target_priority(state, faction, idx, data))
                };

                if let Some(idx) = chosen {
                    let cur = state.spaces[idx].alignment;
                    if *take_control || cur == Alignment::Neutral || cur == Alignment::Spain {
                        state.spaces[idx].alignment = own_align;
                    } else {
                        // True 1-step Shift on opponent-controlled space: Enemy -> Neutral
                        state.spaces[idx].alignment = Alignment::Neutral;
                        state.spaces[idx].huguenot_marker = false;
                    }
                    // Rule 3.8.2: Any change of control status removes any Conflict marker on the space
                    state.spaces[idx].conflict_markers = 0;
                    state.spaces[idx].conflict_source = None;
                    done += 1;
                } else {
                    break;
                }
            }
            if done > 0 {
                state.recompute_advantage_owners(data);
            } else if *score_vp_if_already_controlled != 0 {
                // EV_09 FR ("Shift Russia. If it's already FR-flagged, score 2 VP instead.")
                state.score_vp_for(faction, *score_vp_if_already_controlled);
            }
        }
        CardEffect::DamageEnemyFort { region } => {
            let opp_align = Alignment::from_faction(faction.opponent());
            let candidates: Vec<usize> = data
                .map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    sd.sub_category == SpaceSubCategory::Fort
                        && region.map_or(true, |r| sd.region == r)
                        && state.spaces[idx].alignment == opp_align
                        && !state.spaces[idx].fort_damaged
                })
                .collect();
            let chosen = preferred_target
                .filter(|p| candidates.contains(p))
                .map(|p| {
                    *preferred_target = None;
                    p
                })
                .or_else(|| candidates.first().copied());
            if let Some(idx) = chosen {
                state.spaces[idx].fort_damaged = true;
            }
        }
        CardEffect::DamageFortOrShift {
            damage_region,
            fallback_shift,
        } => {
            let opp_align = Alignment::from_faction(faction.opponent());
            let enemy_fort = data.map_space_indices.iter().copied().find(|&idx| {
                let sd = &data.spaces[idx];
                sd.sub_category == SpaceSubCategory::Fort
                    && sd.region == *damage_region
                    && state.spaces[idx].alignment == opp_align
                    && !state.spaces[idx].fort_damaged
            });
            if let Some(f_idx) = enemy_fort {
                state.spaces[f_idx].fort_damaged = true;
            } else {
                execute_card_effect_inner(state, faction, fallback_shift, preferred_target, data);
            }
        }
        CardEffect::HyderAliChoice => {
            let own_align = Alignment::from_faction(faction);
            let local_alliances: Vec<usize> = data
                .map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    is_space_unlocked(state, idx, data)
                        && sd.region == Region::India
                        && sd.sub_category == SpaceSubCategory::LocalAlliance
                        && state.spaces[idx].alignment != own_align
                })
                .collect();
            if !local_alliances.is_empty() {
                let chosen = preferred_target
                    .filter(|p| local_alliances.contains(p))
                    .map(|p| {
                        *preferred_target = None;
                        p
                    })
                    .or_else(|| {
                        local_alliances
                            .into_iter()
                            .max_by_key(|&idx| space_target_priority(state, faction, idx, data))
                    });
                if let Some(idx) = chosen {
                    state.spaces[idx].alignment = own_align;
                    state.recompute_advantage_owners(data);
                }
            } else {
                // Fallback: place 2 Conflict markers in unprotected spaces in India
                let fallback = CardEffect::PlaceConflict {
                    region: Some(Region::India),
                    category: None,
                    commodity: None,
                    country_prefixes: &[],
                    sub_region_ids: &[],
                    count: 2,
                    enemy_only: false,
                    unprotected_only: true,
                    per_india_local_alliance: false,
                    haitian_rev: false,
                };
                execute_card_effect_inner(state, faction, &fallback, preferred_target, data);
            }
        }
        CardEffect::OpponentMilitaryPenalty { count } => {
            let opp = faction.opponent();
            let opp_align = Alignment::from_faction(opp);
            for _ in 0..*count {
                // 1. Remove opponent Bonus War Tile if any
                let mut applied = false;
                if let Some(uw) = &mut state.upcoming_war {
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
                            let t = state.tracks_mut(opp);
                            t.bonus_war_tiles_assigned = t.bonus_war_tiles_assigned.saturating_sub(1);
                            applied = true;
                            break;
                        }
                    }
                }
                // 2. Otherwise remove a deployed opponent Squadron to Navy Box
                if !applied {
                    for &idx in &data.map_space_indices {
                        if data.spaces[idx].category == SpaceCategory::Naval
                            && state.spaces[idx].squadron == Some(opp)
                        {
                            state.spaces[idx].squadron = None;
                            state.tracks_mut(opp).navy_box_squadrons += 1;
                            applied = true;
                            break;
                        }
                    }
                }
                // 3. Otherwise damage an undamaged opponent Fort
                if !applied {
                    for &idx in &data.map_space_indices {
                        if data.spaces[idx].sub_category == SpaceSubCategory::Fort
                            && state.spaces[idx].alignment == opp_align
                            && !state.spaces[idx].fort_damaged
                        {
                            state.spaces[idx].fort_damaged = true;
                            break;
                        }
                    }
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
        CardEffect::BuildSquadronWithCost => {
            if state.tracks(faction).unbuilt_squadrons > 0 {
                let t = state.tracks_mut(faction);
                t.unbuilt_squadrons -= 1;
                t.navy_box_squadrons += 1;
                if t.treaty_points > 0 {
                    t.treaty_points -= 1;
                } else {
                    state.add_debt(faction, 1, data);
                }
            }
        }
        CardEffect::DiscountSquadronConstruction { amount } => {
            state.ar_squadron_cost_discount = state.ar_squadron_cost_discount.saturating_add(*amount);
        }
        CardEffect::DiscountSpainAustriaUnflag => {
            state.ar_spain_austria_unflag_discount = true;
        }
        CardEffect::DisplaceEnemySquadron {
            region,
            remove_permanently,
        } => {
            let opp = faction.opponent();
            let candidates: Vec<usize> = data
                .map_space_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let sd = &data.spaces[idx];
                    sd.category == SpaceCategory::Naval
                        && region.map_or(true, |r| sd.region == r)
                        && state.spaces[idx].squadron == Some(opp)
                })
                .collect();
            let chosen = preferred_target
                .filter(|p| candidates.contains(p))
                .map(|p| {
                    *preferred_target = None;
                    p
                })
                .or_else(|| candidates.first().copied());
            if let Some(idx) = chosen {
                state.spaces[idx].squadron = None;
                if !*remove_permanently {
                    state.tracks_mut(opp).navy_box_squadrons += 1;
                }
            }
        }
        CardEffect::SendSquadronToTurnTrack {
            target_opponent,
            vp_if_removed,
        } => {
            let victim = if *target_opponent {
                faction.opponent()
            } else {
                faction
            };
            let mut removed = false;
            if *target_opponent {
                // Prefer removing a deployed enemy Squadron from the map first, then Navy Box
                for &idx in &data.map_space_indices {
                    if data.spaces[idx].category == SpaceCategory::Naval
                        && state.spaces[idx].squadron == Some(victim)
                    {
                        state.spaces[idx].squadron = None;
                        removed = true;
                        break;
                    }
                }
                if !removed && state.tracks(victim).navy_box_squadrons > 0 {
                    state.tracks_mut(victim).navy_box_squadrons -= 1;
                    removed = true;
                }
            } else {
                // For friendly Squadron removal (EV_25 BR), prefer Navy Box first, then map
                if state.tracks(victim).navy_box_squadrons > 0 {
                    state.tracks_mut(victim).navy_box_squadrons -= 1;
                    removed = true;
                } else {
                    for &idx in &data.map_space_indices {
                        if data.spaces[idx].category == SpaceCategory::Naval
                            && state.spaces[idx].squadron == Some(victim)
                        {
                            state.spaces[idx].squadron = None;
                            removed = true;
                            break;
                        }
                    }
                }
            }
            if removed {
                state.turn_track_squadrons[victim.idx()] =
                    state.turn_track_squadrons[victim.idx()].saturating_add(1);
                if *vp_if_removed != 0 {
                    state.score_vp_for(faction, *vp_if_removed);
                }
            }
        }
        CardEffect::DrawBonusWarTile { count } => {
            if *count > 0 {
                if matches!(
                    state.phase,
                    crate::state::Phase::ActionRoundPlayEvent
                        | crate::state::Phase::ActionRoundSpendAp
                ) {
                    state.draw_pending_bonus_war_tile(
                        faction,
                        None,
                        count.saturating_sub(1),
                        crate::state::Phase::ActionRoundSpendAp,
                        data,
                    );
                } else {
                    for _ in 0..*count {
                        state.assign_bonus_war_tile(faction, None);
                    }
                }
            }
        }
        CardEffect::DrawBonusWarTilesPerCountry {
            country_prefix,
            theater_idx,
        } => {
            let count = count_country_flags(state, country_prefix, faction, data);
            if count > 0 {
                if matches!(
                    state.phase,
                    crate::state::Phase::ActionRoundPlayEvent
                        | crate::state::Phase::ActionRoundSpendAp
                ) {
                    state.draw_pending_bonus_war_tile(
                        faction,
                        Some(*theater_idx),
                        (count as u8).saturating_sub(1),
                        crate::state::Phase::ActionRoundSpendAp,
                        data,
                    );
                } else {
                    for _ in 0..count {
                        state.assign_bonus_war_tile(faction, Some(*theater_idx));
                    }
                }
            }
        }
        CardEffect::RemoveOpponentBonusWarTile { count } => {
            let opp = faction.opponent();
            for _ in 0..*count {
                if let Some(uw) = &mut state.upcoming_war {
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
        CardEffect::ActivateAdvantageFree {
            region,
            exclude_europe,
        } => {
            // Pick best owned Advantage matching filter (preferring exhausted ones since we ignore Exhaustion!)
            let best_adv = data
                .advantages
                .iter()
                .filter(|adv| {
                    state.advantages[adv.idx].owner == Some(faction)
                        && !state.advantages[adv.idx].acquired_this_turn
                        && region.map_or(true, |r| adv.region == r)
                        && (!*exclude_europe || adv.region != Region::Europe)
                })
                .max_by_key(|adv| u8::from(state.advantages[adv.idx].is_exhausted))
                .map(|adv| adv.idx);
            if let Some(a_idx) = best_adv {
                execute_advantage_effect(state, faction, a_idx, data);
                state.advantages[a_idx].is_exhausted = true;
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
                // EV_21 Co-Hong System: Mix OS entropy with the game seed so reloaded saves
                // never repeat identical replacement draws, and never duplicate an active tile.
                let mut gd_rng = crate::state::FastRng::new(state.rng.next_u64());
                gd_rng.mix_os_entropy();
                let pick = unused[gd_rng.gen_range(unused.len())];
                // Replace the active Global Demand slot where `faction` currently trails most
                let replace_idx = state
                    .global_demand
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, &c)| {
                        let (br, fr) = count_commodity_markets(state, c, data);
                        match faction {
                            Faction::Britain => br as i16 - fr as i16,
                            Faction::France => fr as i16 - br as i16,
                        }
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                state.global_demand[replace_idx] = pick;
            }
        }
        CardEffect::PutCommodityInGlobalDemand(options) => {
            // Pick the commodity in `options` not yet in Global Demand where `faction` leads best
            let pick = options
                .iter()
                .copied()
                .filter(|c| !state.global_demand.contains(c))
                .max_by_key(|&c| {
                    let (br, fr) = count_commodity_markets(state, c, data);
                    match faction {
                        Faction::Britain => br as i16 - fr as i16,
                        Faction::France => fr as i16 - br as i16,
                    }
                });
            if let Some(comm) = pick {
                if !state.global_demand.is_empty() {
                    // Replace the Global Demand slot where `faction` is trailing most
                    let replace_idx = state
                        .global_demand
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, &c)| {
                            let (br, fr) = count_commodity_markets(state, c, data);
                            match faction {
                                Faction::Britain => br as i16 - fr as i16,
                                Faction::France => fr as i16 - br as i16,
                            }
                        })
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    state.global_demand[replace_idx] = comm;
                }
            }
        }
        CardEffect::ScoreCommodity { commodity } => {
            let (br, fr) = count_commodity_markets(state, *commodity, data);
            let (vp_val, tp_val, debt_delta) = commodity.demand_reward(state.era);
            let winner_opt = if br > fr {
                Some(Faction::Britain)
            } else if fr > br {
                Some(Faction::France)
            } else {
                None
            };
            if let Some(winner) = winner_opt {
                state.score_vp_for(winner, vp_val);
                state.tracks_mut(winner).treaty_points =
                    state.tracks(winner).treaty_points.saturating_add(tp_val);
                if debt_delta < 0 {
                    state.reduce_debt(winner, (-debt_delta) as u8);
                } else if debt_delta > 0 {
                    state.add_debt(winner, debt_delta as u8, data);
                }
            }
        }
        CardEffect::PlaceByngMarker => {
            state.byng_marker_owner = Some(faction);
        }
        CardEffect::NootkaSpainBonus => {
            // EV_31 BR Bonus: Score 2 VP per BR-flagged Alliance space in Spain, then remove those flags
            let mut spain_alliances = Vec::new();
            for &idx in &data.map_space_indices {
                let sd = &data.spaces[idx];
                if sd.name.starts_with("Spain")
                    && matches!(
                        sd.sub_category,
                        SpaceSubCategory::Alliance | SpaceSubCategory::AlliancePrestige
                    )
                    && state.spaces[idx].alignment == Alignment::Britain
                {
                    spain_alliances.push(idx);
                }
            }
            let cnt = spain_alliances.len() as i8;
            if cnt > 0 {
                state.score_vp_for(Faction::Britain, cnt.saturating_mul(2));
                for idx in spain_alliances {
                    state.spaces[idx].alignment = Alignment::Neutral;
                }
                state.recompute_advantage_owners(data);
            }
        }
        CardEffect::ScoreGovernanceBonusVp {
            base_vp,
            governance_vp,
        } => {
            let vp = if state.has_keyword(faction, "Governance", data) {
                state.reveal_keyword_ministry(faction, "Governance", data);
                *governance_vp
            } else {
                *base_vp
            };
            state.score_vp_for(faction, vp);
        }
        CardEffect::ScoreConditional {
            metric,
            vp_reward,
            ap_reward,
        } => {
            let units: i8 = match metric {
                ScoreMetric::OpponentExcessDebt => {
                    let opp_d = state.tracks(faction.opponent()).debt as i16;
                    let own_d = state.tracks(faction).debt as i16;
                    (opp_d - own_d).clamp(0, 4) as i8
                }
                ScoreMetric::HasBritainFlagInSpain => {
                    i8::from(count_country_flags(state, "Spain", Faction::Britain, data) > 0)
                }
                ScoreMetric::FranceFlagsInSpain => {
                    count_country_flags(state, "Spain", Faction::France, data) as i8
                }
                ScoreMetric::FriendlySquadronsPairs => {
                    let total = state.tracks(faction).navy_box_squadrons
                        + state.count_deployed_squadrons(faction, None, data);
                    (total / 2) as i8
                }
                ScoreMetric::MoreFlagsInNorthAmerica => {
                    let br = count_region_flags(state, Region::NorthAmerica, Faction::Britain, data);
                    let fr = count_region_flags(state, Region::NorthAmerica, Faction::France, data);
                    if (faction == Faction::Britain && br > fr)
                        || (faction == Faction::France && fr > br)
                    {
                        1
                    } else {
                        0
                    }
                }
                ScoreMetric::MoreIndiaMilitaryAssets => {
                    // EV_38 East Asia Piracy: combined Squadrons, Forts (strictly Fort hexes), and Local Alliances in India
                    let assets = |f: Faction| -> u8 {
                        let align = Alignment::from_faction(f);
                        let sq = state.count_deployed_squadrons(f, Some(Region::India), data);
                        let other = data
                            .map_space_indices
                            .iter()
                            .filter(|&&i| {
                                let sd = &data.spaces[i];
                                sd.region == Region::India
                                    && matches!(
                                        sd.sub_category,
                                        SpaceSubCategory::Fort | SpaceSubCategory::LocalAlliance
                                    )
                                    && state.spaces[i].alignment == align
                            })
                            .count() as u8;
                        sq + other
                    };
                    if assets(faction) > assets(faction.opponent()) {
                        1
                    } else {
                        0
                    }
                }
                ScoreMetric::NoEnemySquadronsInEurope => {
                    if state.count_deployed_squadrons(faction.opponent(), Some(Region::Europe), data) == 0 {
                        1
                    } else {
                        0
                    }
                }
                ScoreMetric::NoBritainFlagsInSpain => {
                    if count_country_flags(state, "Spain", Faction::Britain, data) == 0 {
                        1
                    } else {
                        0
                    }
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
                    if count_country_flags(state, "German", Faction::Britain, data) >= 2 {
                        1
                    } else {
                        0
                    }
                }
            };
            if units > 0 && *vp_reward != 0 {
                state.score_vp_for(faction, units.saturating_mul(*vp_reward));
            }
            if units > 0 {
                if let Some((ap_t, amt)) = ap_reward {
                    let gain = (units as u8).saturating_mul(*amt);
                    state.add_bonus_ap(*ap_t, gain);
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
        .filter(|&&i| {
            data.spaces[i].name.starts_with(prefix)
                && state.spaces[i].conflict_markers == 0
                && state.spaces[i].alignment == align
        })
        .count() as u8
}

/// Returns the exact names of all un-conflicted spaces and Naval Squadrons counted for `faction`
/// in `region` (Section 4.1.12 Step 1 & Section 3.8) for the Scoring Audit Tally breakdown.
pub fn list_region_flag_names(
    state: &GameState,
    region: Region,
    faction: Faction,
    data: &GameData,
) -> Vec<String> {
    let align = Alignment::from_faction(faction);
    let mut names = Vec::new();
    for &i in &data.map_space_indices {
        let sd = &data.spaces[i];
        let st = &state.spaces[i];
        if sd.region != region || st.conflict_markers > 0 {
            continue;
        }
        if sd.category == SpaceCategory::Naval {
            if st.squadron == Some(faction) {
                names.push(format!("{} (Squadron)", sd.name));
            }
        } else if st.alignment == align {
            names.push(sd.name.clone());
        }
    }
    names
}

/// Returns the exact names of all un-conflicted Prestige spaces counted for `faction`
/// in Europe (plus post-AWI USA on Turn 6 when `include_usa` is true).
pub fn list_prestige_space_names(
    state: &GameState,
    faction: Faction,
    include_usa: bool,
    data: &GameData,
) -> Vec<String> {
    let align = Alignment::from_faction(faction);
    let mut names = Vec::new();
    for &i in &data.map_space_indices {
        let sd = &data.spaces[i];
        let st = &state.spaces[i];
        if !sd.is_prestige || st.conflict_markers > 0 || st.alignment != align {
            continue;
        }
        if sd.region == Region::Europe || (include_usa && sd.name.starts_with("USA")) {
            names.push(sd.name.clone());
        }
    }
    names
}

/// Returns the exact names of all un-conflicted, non-exhausted Markets counted for `faction`
/// for Global Demand `commodity`.
pub fn list_commodity_market_names(
    state: &GameState,
    commodity: Commodity,
    faction: Faction,
    data: &GameData,
) -> Vec<String> {
    let align = Alignment::from_faction(faction);
    let mut names = Vec::new();
    for &idx in &data.map_space_indices {
        let sd = &data.spaces[idx];
        let st = &state.spaces[idx];
        if sd.category == SpaceCategory::Market
            && sd.commodity == Some(commodity)
            && !st.exhausted
            && st.conflict_markers == 0
            && st.alignment == align
        {
            names.push(sd.name.clone());
        }
    }
    names
}

/// Section 4.1.12 Step 1 & Section 3.8: Counts un-conflicted spaces controlled by `faction`
/// in `region`: Markets, Forts, Political spaces, Territories (`alignment == faction`), AND
/// Naval spaces occupied by a friendly Squadron (`squadron == Some(faction)`).
/// Per Section 3.8, any space containing a Conflict marker (`conflict_markers > 0`) is EXCLUDED.
pub fn count_region_flags(state: &GameState, region: Region, faction: Faction, data: &GameData) -> u8 {
    let align = Alignment::from_faction(faction);
    data.map_space_indices
        .iter()
        .filter(|&&i| {
            let sd = &data.spaces[i];
            let st = &state.spaces[i];
            if sd.region != region || st.conflict_markers > 0 {
                return false;
            }
            if sd.category == SpaceCategory::Naval {
                st.squadron == Some(faction)
            } else {
                st.alignment == align
            }
        })
        .count() as u8
}

/// Section 4.1.12 Step 2 & Section 3.8: Counts un-conflicted Prestige spaces (`sd.is_prestige`)
/// controlled by `faction` in Europe — plus un-conflicted USA Prestige spaces (`Space_025`, `Space_026`)
/// on Turn 6 (after AWI) when `include_usa` is `true`.
pub fn count_prestige_spaces(
    state: &GameState,
    faction: Faction,
    include_usa: bool,
    data: &GameData,
) -> u8 {
    let align = Alignment::from_faction(faction);
    data.map_space_indices
        .iter()
        .filter(|&&i| {
            let sd = &data.spaces[i];
            let st = &state.spaces[i];
            if !sd.is_prestige || st.conflict_markers > 0 || st.alignment != align {
                return false;
            }
            if sd.region == Region::Europe {
                true
            } else {
                include_usa && sd.name.starts_with("USA")
            }
        })
        .count() as u8
}

/// Returns `true` if at least one USA space on the map is flagged by Britain or France (post-AWI Turn 6 check).
pub fn has_any_usa_flag_on_map(state: &GameState, data: &GameData) -> bool {
    data.map_space_indices.iter().any(|&i| {
        let sd = &data.spaces[i];
        sd.name.starts_with("USA")
            && matches!(state.spaces[i].alignment, Alignment::Britain | Alignment::France)
    })
}

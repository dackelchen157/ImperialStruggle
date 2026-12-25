using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace ImperialStruggle.WPF.Models;

// ---------------------------------------------------------------------------
// Live Runtime State DTOs (from Rust get_ui_state_json / apply_action_json)
// ---------------------------------------------------------------------------

public sealed class UiStateSnapshotDto
{
    [JsonPropertyName("state")]
    public GameStateDto State { get; set; } = new();

    [JsonPropertyName("legal_actions")]
    public List<ActionDto> LegalActions { get; set; } = new();

    [JsonPropertyName("public_log")]
    public List<string> PublicLog { get; set; } = new();

    [JsonPropertyName("ap_audit_rounds")]
    public List<ApAuditRoundDto> ApAuditRounds { get; set; } = new();

    [JsonPropertyName("event_card_targets")]
    public Dictionary<int, List<int>> EventCardTargets { get; set; } = new();

    [JsonPropertyName("space_action_hints")]
    public Dictionary<int, string> SpaceActionHints { get; set; } = new();

    [JsonPropertyName("eligible_debt_ap_types")]
    public List<string> EligibleDebtApTypes { get; set; } = new();

    [JsonPropertyName("eligible_tp_ap_types")]
    public List<string> EligibleTpApTypes { get; set; } = new();

    [JsonPropertyName("pending_basic_war_setup")]
    public PendingBasicWarSetupViewDto? PendingBasicWarSetup { get; set; }

    [JsonPropertyName("pending_bonus_war_tile")]
    public PendingWarTileViewDto? PendingBonusWarTile { get; set; }

    [JsonPropertyName("pending_opponent_war_tile_removal")]
    public PendingOpponentWarTileRemovalViewDto? PendingOpponentWarTileRemoval { get; set; }

    [JsonPropertyName("war_resolution")]
    public WarResolutionViewDto? WarResolution { get; set; }

    [JsonPropertyName("scoring_summary")]
    public PeaceScoringSummaryDto? ScoringSummary { get; set; }

    [JsonPropertyName("last_animated_step")]
    public AiAnimatedStepDto? LastAnimatedStep { get; set; }
}

/// <summary>
/// Structured, fog-of-war-safe playback event emitted by Rust alongside each updated snapshot,
/// driving Beat 1 (Card/Tile Spotlight Fly-In) and Beat 2 (Map Pan/Zoom + Counter Highlight).
/// </summary>
public sealed class AiAnimatedStepDto
{
    [JsonPropertyName("actor")]
    public string Actor { get; set; } = string.Empty;

    [JsonPropertyName("action_type")]
    public string ActionType { get; set; } = string.Empty;

    [JsonPropertyName("narration_text")]
    public string NarrationText { get; set; } = string.Empty;

    [JsonPropertyName("card_or_tile_asset")]
    public string? CardOrTileAsset { get; set; }

    [JsonPropertyName("card_title")]
    public string? CardTitle { get; set; }

    [JsonPropertyName("card_subtitle")]
    public string? CardSubtitle { get; set; }

    [JsonPropertyName("target_space_ids")]
    public List<string> TargetSpaceIds { get; set; } = new();

    [JsonPropertyName("is_visual_step")]
    public bool IsVisualStep { get; set; }
}

public sealed class PendingBasicWarSetupViewDto
{
    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("abbreviation")]
    public string Abbreviation { get; set; } = string.Empty;

    [JsonPropertyName("full_name")]
    public string FullName { get; set; } = string.Empty;

    [JsonPropertyName("faction")]
    public string Faction { get; set; } = string.Empty;

    [JsonPropertyName("face_down_count")]
    public int FaceDownCount { get; set; }

    [JsonPropertyName("placed_count")]
    public int PlacedCount { get; set; }

    [JsonPropertyName("required_count")]
    public int RequiredCount { get; set; }

    [JsonPropertyName("is_complete")]
    public bool IsComplete { get; set; }

    [JsonPropertyName("theater_names")]
    public List<string> TheaterNames { get; set; } = new();

    [JsonPropertyName("revealed_placed_tiles")]
    public List<RevealedWarTileViewDto> RevealedPlacedTiles { get; set; } = new();
}

public sealed class OpponentBonusWarTileChoiceViewDto
{
    [JsonPropertyName("theater_idx")]
    public int TheaterIdx { get; set; }

    [JsonPropertyName("position")]
    public int Position { get; set; }

    [JsonPropertyName("theater_name")]
    public string TheaterName { get; set; } = string.Empty;

    [JsonPropertyName("tile_slot_idx")]
    public int TileSlotIdx { get; set; }

    [JsonPropertyName("opponent_total_tiles_in_theater")]
    public int OpponentTotalTilesInTheater { get; set; }

    [JsonPropertyName("opponent_bonus_tiles_in_theater")]
    public int OpponentBonusTilesInTheater { get; set; }

    [JsonPropertyName("bonus_tile_ordinal")]
    public int BonusTileOrdinal { get; set; }

    [JsonPropertyName("label")]
    public string Label { get; set; } = string.Empty;

    [JsonPropertyName("back_image_path")]
    public string BackImagePath { get; set; } = string.Empty;
}

public sealed class PendingOpponentWarTileRemovalViewDto
{
    [JsonPropertyName("choosing_faction")]
    public string ChoosingFaction { get; set; } = string.Empty;

    [JsonPropertyName("opponent_faction")]
    public string OpponentFaction { get; set; } = string.Empty;

    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("war_abbreviation")]
    public string WarAbbreviation { get; set; } = string.Empty;

    [JsonPropertyName("war_full_name")]
    public string WarFullName { get; set; } = string.Empty;

    [JsonPropertyName("source_name")]
    public string SourceName { get; set; } = string.Empty;

    [JsonPropertyName("remaining_removals")]
    public int RemainingRemovals { get; set; }

    [JsonPropertyName("prompt")]
    public string Prompt { get; set; } = string.Empty;

    [JsonPropertyName("options")]
    public List<OpponentBonusWarTileChoiceViewDto> Options { get; set; } = new();
}

public sealed class PendingWarTileViewDto
{
    [JsonPropertyName("faction")]
    public string Faction { get; set; } = string.Empty;

    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("war_abbreviation")]
    public string WarAbbreviation { get; set; } = string.Empty;

    [JsonPropertyName("war_full_name")]
    public string WarFullName { get; set; } = string.Empty;

    [JsonPropertyName("is_picked")]
    public bool IsPicked { get; set; } = true;

    [JsonPropertyName("face_down_count")]
    public int FaceDownCount { get; set; }

    [JsonPropertyName("tile_idx")]
    public int TileIdx { get; set; }

    [JsonPropertyName("tile_id")]
    public string TileId { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("strength")]
    public int Strength { get; set; }

    [JsonPropertyName("effect")]
    public string Effect { get; set; } = string.Empty;

    [JsonPropertyName("image_path")]
    public string ImagePath { get; set; } = string.Empty;

    [JsonPropertyName("remaining_draws_after")]
    public int RemainingDrawsAfter { get; set; }

    [JsonPropertyName("forced_theater_idx")]
    public int? ForcedTheaterIdx { get; set; }
}

public sealed class RevealedWarTileViewDto
{
    [JsonPropertyName("tile_idx")]
    public int TileIdx { get; set; }

    [JsonPropertyName("tile_id")]
    public string TileId { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("strength")]
    public int Strength { get; set; }

    [JsonPropertyName("is_basic")]
    public bool IsBasic { get; set; }

    [JsonPropertyName("effect")]
    public string Effect { get; set; } = string.Empty;

    [JsonPropertyName("image_path")]
    public string ImagePath { get; set; } = string.Empty;
}

public sealed class WarTheaterResolutionViewDto
{
    [JsonPropertyName("theater_idx")]
    public int TheaterIdx { get; set; }

    [JsonPropertyName("position")]
    public int Position { get; set; }

    [JsonPropertyName("tag")]
    public string Tag { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("is_used")]
    public bool IsUsed { get; set; }

    [JsonPropertyName("is_resolved")]
    public bool IsResolved { get; set; }

    [JsonPropertyName("is_current")]
    public bool IsCurrent { get; set; }

    [JsonPropertyName("britain_tiles")]
    public List<RevealedWarTileViewDto> BritainTiles { get; set; } = new();

    [JsonPropertyName("france_tiles")]
    public List<RevealedWarTileViewDto> FranceTiles { get; set; } = new();

    [JsonPropertyName("britain_tile_count")]
    public int BritainTileCount { get; set; }

    [JsonPropertyName("france_tile_count")]
    public int FranceTileCount { get; set; }

    [JsonPropertyName("britain_board_bonus")]
    public int BritainBoardBonus { get; set; }

    [JsonPropertyName("france_board_bonus")]
    public int FranceBoardBonus { get; set; }

    [JsonPropertyName("britain_tile_strength")]
    public int BritainTileStrength { get; set; }

    [JsonPropertyName("france_tile_strength")]
    public int FranceTileStrength { get; set; }

    [JsonPropertyName("britain_total")]
    public int BritainTotal { get; set; }

    [JsonPropertyName("france_total")]
    public int FranceTotal { get; set; }

    [JsonPropertyName("winner")]
    public string? Winner { get; set; }

    [JsonPropertyName("margin")]
    public int Margin { get; set; }

    [JsonPropertyName("vp_awarded")]
    public int VpAwarded { get; set; }

    [JsonPropertyName("cp_awarded")]
    public int CpAwarded { get; set; }

    [JsonPropertyName("loser_trp_awarded")]
    public int LoserTrpAwarded { get; set; }

    [JsonPropertyName("outcome_summary")]
    public string OutcomeSummary { get; set; } = string.Empty;

    [JsonPropertyName("britain_bonus_breakdown")]
    public List<string> BritainBonusBreakdown { get; set; } = new();

    [JsonPropertyName("france_bonus_breakdown")]
    public List<string> FranceBonusBreakdown { get; set; } = new();

    [JsonPropertyName("cp_spent_log")]
    public List<string> CpSpentLog { get; set; } = new();

    [JsonPropertyName("special_notes")]
    public List<string> SpecialNotes { get; set; } = new();
}

public sealed class WarConquestTargetViewDto
{
    [JsonPropertyName("space_idx")]
    public int SpaceIdx { get; set; }

    [JsonPropertyName("space_id")]
    public string SpaceId { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("sub_category")]
    public string SubCategory { get; set; } = string.Empty;

    [JsonPropertyName("current_alignment")]
    public string CurrentAlignment { get; set; } = string.Empty;

    [JsonPropertyName("cp_cost")]
    public int CpCost { get; set; }

    [JsonPropertyName("action_label")]
    public string ActionLabel { get; set; } = string.Empty;
}

public sealed class WarTileCasualtyOptionViewDto
{
    [JsonPropertyName("space_idx")]
    public int SpaceIdx { get; set; }

    [JsonPropertyName("space_id")]
    public string SpaceId { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("is_squadron")]
    public bool IsSquadron { get; set; }

    [JsonPropertyName("action_label")]
    public string ActionLabel { get; set; } = string.Empty;
}

public sealed class WarTileCasualtyViewDto
{
    [JsonPropertyName("affected_faction")]
    public string AffectedFaction { get; set; } = string.Empty;

    [JsonPropertyName("source_faction")]
    public string SourceFaction { get; set; } = string.Empty;

    [JsonPropertyName("source_tile_name")]
    public string SourceTileName { get; set; } = string.Empty;

    [JsonPropertyName("theater_name")]
    public string TheaterName { get; set; } = string.Empty;

    [JsonPropertyName("prompt")]
    public string Prompt { get; set; } = string.Empty;

    [JsonPropertyName("options")]
    public List<WarTileCasualtyOptionViewDto> Options { get; set; } = new();
}

public sealed class WarConquestRefusalViewDto
{
    [JsonPropertyName("attacker")]
    public string Attacker { get; set; } = string.Empty;

    [JsonPropertyName("defender")]
    public string Defender { get; set; } = string.Empty;

    [JsonPropertyName("space_idx")]
    public int SpaceIdx { get; set; }

    [JsonPropertyName("space_name")]
    public string SpaceName { get; set; } = string.Empty;

    [JsonPropertyName("theater_name")]
    public string TheaterName { get; set; } = string.Empty;

    [JsonPropertyName("cp_spent")]
    public int CpSpent { get; set; }

    [JsonPropertyName("refusal_vp_cost")]
    public int RefusalVpCost { get; set; }

    [JsonPropertyName("uses_so_far")]
    public int UsesSoFar { get; set; }

    [JsonPropertyName("prompt")]
    public string Prompt { get; set; } = string.Empty;
}

public sealed class WarAwiOptionViewDto
{
    [JsonPropertyName("space_idx")]
    public int SpaceIdx { get; set; }

    [JsonPropertyName("space_id")]
    public string SpaceId { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("current_alignment")]
    public string CurrentAlignment { get; set; } = string.Empty;

    [JsonPropertyName("action_label")]
    public string ActionLabel { get; set; } = string.Empty;
}

public sealed class WarAwiSpecialRewardViewDto
{
    [JsonPropertyName("include_usa_reward")]
    public bool IncludeUsaReward { get; set; }

    [JsonPropertyName("include_canada_reward")]
    public bool IncludeCanadaReward { get; set; }

    [JsonPropertyName("theater_name")]
    public string TheaterName { get; set; } = string.Empty;

    [JsonPropertyName("prompt")]
    public string Prompt { get; set; } = string.Empty;

    [JsonPropertyName("territory_options")]
    public List<WarAwiOptionViewDto> TerritoryOptions { get; set; } = new();

    [JsonPropertyName("fort_options")]
    public List<WarAwiOptionViewDto> FortOptions { get; set; } = new();
}

public sealed class WarResolutionViewDto
{
    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("abbreviation")]
    public string Abbreviation { get; set; } = string.Empty;

    [JsonPropertyName("full_name")]
    public string FullName { get; set; } = string.Empty;

    [JsonPropertyName("war_start_vp")]
    public int WarStartVp { get; set; }

    [JsonPropertyName("current_vp")]
    public int CurrentVp { get; set; }

    [JsonPropertyName("net_vp_swing")]
    public int NetVpSwing { get; set; }

    [JsonPropertyName("current_theater_idx")]
    public int CurrentTheaterIdx { get; set; }

    [JsonPropertyName("phase_step")]
    public string PhaseStep { get; set; } = string.Empty;

    [JsonPropertyName("conquest_winner")]
    public string? ConquestWinner { get; set; }

    [JsonPropertyName("conquest_cp_remaining")]
    public int ConquestCpRemaining { get; set; }

    [JsonPropertyName("conquest_theater_name")]
    public string ConquestTheaterName { get; set; } = string.Empty;

    [JsonPropertyName("is_final_theater")]
    public bool IsFinalTheater { get; set; }

    [JsonPropertyName("theaters")]
    public List<WarTheaterResolutionViewDto> Theaters { get; set; } = new();

    [JsonPropertyName("eligible_conquest_targets")]
    public List<WarConquestTargetViewDto> EligibleConquestTargets { get; set; } = new();

    [JsonPropertyName("pending_casualty")]
    public WarTileCasualtyViewDto? PendingCasualty { get; set; }

    [JsonPropertyName("pending_conquest_refusal")]
    public WarConquestRefusalViewDto? PendingConquestRefusal { get; set; }

    [JsonPropertyName("pending_awi_reward")]
    public WarAwiSpecialRewardViewDto? PendingAwiReward { get; set; }
}

public sealed class RegionalAwardScoreLineDto
{
    [JsonPropertyName("region_name")]
    public string RegionName { get; set; } = string.Empty;

    [JsonPropertyName("award_name")]
    public string AwardName { get; set; } = string.Empty;

    [JsonPropertyName("award_image_path")]
    public string AwardImagePath { get; set; } = string.Empty;

    [JsonPropertyName("min_margin")]
    public int MinMargin { get; set; } = 1;

    [JsonPropertyName("britain_count")]
    public int BritainCount { get; set; }

    [JsonPropertyName("france_count")]
    public int FranceCount { get; set; }

    [JsonPropertyName("margin")]
    public int Margin { get; set; }

    [JsonPropertyName("winner")]
    public string? Winner { get; set; }

    [JsonPropertyName("vp_awarded")]
    public int VpAwarded { get; set; }

    [JsonPropertyName("trp_awarded")]
    public int TrpAwarded { get; set; }

    [JsonPropertyName("outcome_text")]
    public string OutcomeText { get; set; } = string.Empty;

    [JsonPropertyName("notes")]
    public List<string> Notes { get; set; } = new();

    [JsonPropertyName("britain_counted_names")]
    public List<string> BritainCountedNames { get; set; } = new();

    [JsonPropertyName("france_counted_names")]
    public List<string> FranceCountedNames { get; set; } = new();
}

public sealed class PrestigeScoreSummaryDto
{
    [JsonPropertyName("britain_count")]
    public int BritainCount { get; set; }

    [JsonPropertyName("france_count")]
    public int FranceCount { get; set; }

    [JsonPropertyName("usa_included")]
    public bool UsaIncluded { get; set; }

    [JsonPropertyName("winner")]
    public string? Winner { get; set; }

    [JsonPropertyName("vp_awarded")]
    public int VpAwarded { get; set; }

    [JsonPropertyName("outcome_text")]
    public string OutcomeText { get; set; } = string.Empty;

    [JsonPropertyName("britain_counted_names")]
    public List<string> BritainCountedNames { get; set; } = new();

    [JsonPropertyName("france_counted_names")]
    public List<string> FranceCountedNames { get; set; } = new();
}

public sealed class GlobalDemandScoreLineDto
{
    [JsonPropertyName("slot_number")]
    public int SlotNumber { get; set; }

    [JsonPropertyName("commodity_name")]
    public string CommodityName { get; set; } = string.Empty;

    [JsonPropertyName("image_path")]
    public string ImagePath { get; set; } = string.Empty;

    [JsonPropertyName("reward_text")]
    public string RewardText { get; set; } = string.Empty;

    [JsonPropertyName("britain_markets")]
    public int BritainMarkets { get; set; }

    [JsonPropertyName("france_markets")]
    public int FranceMarkets { get; set; }

    [JsonPropertyName("winner")]
    public string? Winner { get; set; }

    [JsonPropertyName("vp_awarded")]
    public int VpAwarded { get; set; }

    [JsonPropertyName("trp_awarded")]
    public int TrpAwarded { get; set; }

    [JsonPropertyName("debt_delta")]
    public int DebtDelta { get; set; }

    [JsonPropertyName("outcome_text")]
    public string OutcomeText { get; set; } = string.Empty;

    [JsonPropertyName("notes")]
    public List<string> Notes { get; set; } = new();

    [JsonPropertyName("britain_counted_names")]
    public List<string> BritainCountedNames { get; set; } = new();

    [JsonPropertyName("france_counted_names")]
    public List<string> FranceCountedNames { get; set; } = new();
}

public sealed class PeaceScoringSummaryDto
{
    [JsonPropertyName("turn")]
    public int Turn { get; set; }

    [JsonPropertyName("era")]
    public string Era { get; set; } = string.Empty;

    [JsonPropertyName("vp_before")]
    public int VpBefore { get; set; }

    [JsonPropertyName("vp_after")]
    public int VpAfter { get; set; }

    [JsonPropertyName("net_vp_delta")]
    public int NetVpDelta { get; set; }

    [JsonPropertyName("britain_tp_before")]
    public int BritainTpBefore { get; set; }

    [JsonPropertyName("britain_tp_after")]
    public int BritainTpAfter { get; set; }

    [JsonPropertyName("france_tp_before")]
    public int FranceTpBefore { get; set; }

    [JsonPropertyName("france_tp_after")]
    public int FranceTpAfter { get; set; }

    [JsonPropertyName("britain_debt_before")]
    public int BritainDebtBefore { get; set; }

    [JsonPropertyName("britain_debt_after")]
    public int BritainDebtAfter { get; set; }

    [JsonPropertyName("france_debt_before")]
    public int FranceDebtBefore { get; set; }

    [JsonPropertyName("france_debt_after")]
    public int FranceDebtAfter { get; set; }

    [JsonPropertyName("next_war_abbr")]
    public string? NextWarAbbr { get; set; }

    [JsonPropertyName("next_war_full_name")]
    public string? NextWarFullName { get; set; }

    [JsonPropertyName("triggers_game_over")]
    public bool TriggersGameOver { get; set; }

    [JsonPropertyName("game_over_winner")]
    public string? GameOverWinner { get; set; }

    [JsonPropertyName("continue_button_label")]
    public string ContinueButtonLabel { get; set; } = "Continue";

    [JsonPropertyName("regional_awards")]
    public List<RegionalAwardScoreLineDto> RegionalAwards { get; set; } = new();

    [JsonPropertyName("prestige")]
    public PrestigeScoreSummaryDto Prestige { get; set; } = new();

    [JsonPropertyName("global_demand")]
    public List<GlobalDemandScoreLineDto> GlobalDemand { get; set; } = new();

    [JsonPropertyName("post_scoring_notes")]
    public List<string> PostScoringNotes { get; set; } = new();
}

/// <summary>
/// Full Save Game / Autosave envelope written to %LocalAppData%\ImperialStruggle\Saves\*.json,
/// wrapping UI session preferences (human faction, difficulty, UI log, last played event) alongside
/// the authoritative Rust <c>export_save_json</c> payload.
/// </summary>
public sealed class SavedGameFileDto
{
    [JsonPropertyName("format_version")]
    public int FormatVersion { get; set; } = 1;

    [JsonPropertyName("saved_at_utc")]
    public string SavedAtUtc { get; set; } = string.Empty;

    [JsonPropertyName("human_faction")]
    public string HumanFaction { get; set; } = "Britain";

    [JsonPropertyName("ai_difficulty")]
    public string AiDifficulty { get; set; } = "Hard";

    [JsonPropertyName("last_played_event_header")]
    public string LastPlayedEventHeader { get; set; } = "LAST PLAYED EVENT";

    [JsonPropertyName("last_played_event_summary")]
    public string LastPlayedEventSummary { get; set; } = "None yet";

    [JsonPropertyName("last_played_event_image_file")]
    public string? LastPlayedEventImageFile { get; set; }

    [JsonPropertyName("ui_action_log")]
    public List<string> UiActionLog { get; set; } = new();

    [JsonPropertyName("engine_save")]
    public JsonElement EngineSave { get; set; }
}

public sealed class ApAuditStepDto
{
    [JsonPropertyName("step_no")]
    public int StepNo { get; set; }

    [JsonPropertyName("action_label")]
    public string ActionLabel { get; set; } = string.Empty;

    [JsonPropertyName("cost_breakdown")]
    public string CostBreakdown { get; set; } = string.Empty;

    [JsonPropertyName("delta_dip")]
    public int DeltaDip { get; set; }

    [JsonPropertyName("delta_mil")]
    public int DeltaMil { get; set; }

    [JsonPropertyName("delta_econ")]
    public int DeltaEcon { get; set; }

    [JsonPropertyName("rem_dip")]
    public int RemDip { get; set; }

    [JsonPropertyName("rem_mil")]
    public int RemMil { get; set; }

    [JsonPropertyName("rem_econ")]
    public int RemEcon { get; set; }
}

public sealed class ApAuditRoundDto
{
    [JsonPropertyName("turn")]
    public int Turn { get; set; }

    [JsonPropertyName("action_round")]
    public int ActionRound { get; set; }

    [JsonPropertyName("faction")]
    public string Faction { get; set; } = string.Empty;

    [JsonPropertyName("tile_summary")]
    public string TileSummary { get; set; } = string.Empty;

    [JsonPropertyName("accrued_summary")]
    public string AccruedSummary { get; set; } = string.Empty;

    [JsonPropertyName("start_dip")]
    public int StartDip { get; set; }

    [JsonPropertyName("start_mil")]
    public int StartMil { get; set; }

    [JsonPropertyName("start_econ")]
    public int StartEcon { get; set; }

    [JsonPropertyName("steps")]
    public List<ApAuditStepDto> Steps { get; set; } = new();
}

public sealed class GameStateDto
{
    [JsonPropertyName("vp")]
    public int Vp { get; set; } = 15;

    [JsonPropertyName("turn")]
    public int Turn { get; set; } = 1;

    [JsonPropertyName("era")]
    public string Era { get; set; } = "Succession";

    [JsonPropertyName("phase")]
    public string Phase { get; set; } = "TurnSetup";

    [JsonPropertyName("winner")]
    public string? Winner { get; set; }

    [JsonPropertyName("initiative")]
    public string Initiative { get; set; } = "France";

    [JsonPropertyName("active_player")]
    public string ActivePlayer { get; set; } = "France";

    [JsonPropertyName("action_round")]
    public int ActionRound { get; set; }

    [JsonPropertyName("factions")]
    public List<FactionTracksDto> Factions { get; set; } = new();

    [JsonPropertyName("spaces")]
    public List<SpaceStateDto> Spaces { get; set; } = new();

    [JsonPropertyName("advantages")]
    public List<AdvantageStateDto> Advantages { get; set; } = new();

    [JsonPropertyName("global_demand")]
    public List<string> GlobalDemand { get; set; } = new();

    [JsonPropertyName("region_awards")]
    public List<RegionAwardBoxDto> RegionAwards { get; set; } = new();

    [JsonPropertyName("available_tiles")]
    public List<int> AvailableTiles { get; set; } = new();

    [JsonPropertyName("discarded_tiles")]
    public List<int> DiscardedTiles { get; set; } = new();

    [JsonPropertyName("selected_tile")]
    public int? SelectedTile { get; set; }

    [JsonPropertyName("turn_tiles")]
    public List<TurnTileSlotDto> TurnTiles { get; set; } = new();

    [JsonPropertyName("dip_ap")]
    public int DipAp { get; set; }

    [JsonPropertyName("mil_ap")]
    public int MilAp { get; set; }

    [JsonPropertyName("econ_ap")]
    public int EconAp { get; set; }

    [JsonPropertyName("ar_visited_regions_by_ap")]
    public List<int> ArVisitedRegionsByAp { get; set; } = new();

    [JsonPropertyName("active_major_action")]
    public string? ActiveMajorAction { get; set; }

    [JsonPropertyName("major_ap_type")]
    public string? MajorApType { get; set; }

    [JsonPropertyName("major_ap_remaining")]
    public int MajorApRemaining { get; set; }

    [JsonPropertyName("minor_ap_type")]
    public string? MinorApType { get; set; }

    [JsonPropertyName("minor_ap_remaining")]
    public int MinorApRemaining { get; set; }

    [JsonPropertyName("minor_ap_used")]
    public bool MinorApUsed { get; set; }

    [JsonPropertyName("bonus_diplomacy")]
    public int BonusDiplomacy { get; set; }

    [JsonPropertyName("bonus_economic")]
    public int BonusEconomic { get; set; }

    [JsonPropertyName("bonus_military")]
    public int BonusMilitary { get; set; }

    [JsonPropertyName("last_discarded_minor_ap")]
    public int LastDiscardedMinorAp { get; set; }

    [JsonPropertyName("last_discarded_minor_ap_type")]
    public string? LastDiscardedMinorApType { get; set; }

    [JsonPropertyName("can_play_event")]
    public bool CanPlayEvent { get; set; }

    [JsonPropertyName("can_mil_upgrade")]
    public bool CanMilUpgrade { get; set; }

    [JsonPropertyName("debt_taken_this_ar")]
    public int DebtTakenThisAr { get; set; }

    [JsonPropertyName("ar_event_ap_types")]
    public List<string> ArEventApTypes { get; set; } = new();

    [JsonPropertyName("ar_squadron_cost_discount")]
    public int ArSquadronCostDiscount { get; set; }

    [JsonPropertyName("turn_m8_econ_event_used")]
    public bool TurnM8EconEventUsed { get; set; }

    [JsonPropertyName("turn_m25_event_used")]
    public bool TurnM25EventUsed { get; set; }

    [JsonPropertyName("card_zones")]
    public List<string> CardZones { get; set; } = new();

    [JsonPropertyName("draw_deck_order")]
    public List<int> DrawDeckOrder { get; set; } = new();

    [JsonPropertyName("pending_war")]
    public string? PendingWar { get; set; }

    [JsonPropertyName("upcoming_war")]
    public UpcomingWarStateDto? UpcomingWar { get; set; }

    [JsonPropertyName("last_war_vp_swing")]
    public int LastWarVpSwing { get; set; }

    [JsonPropertyName("jacobite_victory_markers")]
    public int JacobiteVictoryMarkers { get; set; }

    [JsonPropertyName("jacobite_defeated")]
    public bool JacobiteDefeated { get; set; }
}

public sealed class WarTheaterSlotDto
{
    [JsonPropertyName("position")]
    public int Position { get; set; }

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("is_used")]
    public bool IsUsed { get; set; }

    [JsonPropertyName("britain_tiles")]
    public List<int> BritainTiles { get; set; } = new();

    [JsonPropertyName("france_tiles")]
    public List<int> FranceTiles { get; set; } = new();

    [JsonPropertyName("britain_tile_count")]
    public int BritainTileCount { get; set; }

    [JsonPropertyName("france_tile_count")]
    public int FranceTileCount { get; set; }
}

public sealed class UpcomingWarStateDto
{
    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("abbreviation")]
    public string Abbreviation { get; set; } = string.Empty;

    [JsonPropertyName("full_name")]
    public string FullName { get; set; } = string.Empty;

    [JsonPropertyName("theaters")]
    public List<WarTheaterSlotDto> Theaters { get; set; } = new();
}

public sealed class RegionAwardSlotDto
{
    [JsonPropertyName("tile")]
    public string Tile { get; set; } = string.Empty;

    [JsonPropertyName("is_revealed")]
    public bool IsRevealed { get; set; }
}

public sealed class RegionAwardBoxDto
{
    [JsonPropertyName("top")]
    public RegionAwardSlotDto? Top { get; set; }

    [JsonPropertyName("bottom")]
    public RegionAwardSlotDto? Bottom { get; set; }
}

public sealed class TurnTileSlotDto
{
    [JsonPropertyName("tile_idx")]
    public int TileIdx { get; set; }

    [JsonPropertyName("status")]
    public string Status { get; set; } = "Available";

    [JsonPropertyName("drafted_by")]
    public string? DraftedBy { get; set; }

    [JsonPropertyName("draft_order")]
    public int? DraftOrder { get; set; }
}

public sealed class ActiveMinistrySlotDto
{
    [JsonPropertyName("ministry_idx")]
    public int MinistryIdx { get; set; }

    [JsonPropertyName("is_revealed")]
    public bool IsRevealed { get; set; }
}

/// <summary>
/// Deserializes Rust's <c>active_ministries</c> array whether emitted as the new
/// <c>{"ministry_idx": 0, "is_revealed": true}</c> objects or legacy bare integer indices.
/// </summary>
public sealed class ActiveMinistrySlotListConverter : JsonConverter<List<ActiveMinistrySlotDto?>>
{
    public override List<ActiveMinistrySlotDto?> Read(ref Utf8JsonReader reader, System.Type typeToConvert, JsonSerializerOptions options)
    {
        var result = new List<ActiveMinistrySlotDto?>();
        if (reader.TokenType != JsonTokenType.StartArray)
            return result;

        while (reader.Read())
        {
            if (reader.TokenType == JsonTokenType.EndArray)
                break;

            if (reader.TokenType == JsonTokenType.Null)
            {
                result.Add(null);
            }
            else if (reader.TokenType == JsonTokenType.Number)
            {
                result.Add(new ActiveMinistrySlotDto { MinistryIdx = reader.GetInt32(), IsRevealed = false });
            }
            else if (reader.TokenType == JsonTokenType.StartObject)
            {
                result.Add(JsonSerializer.Deserialize<ActiveMinistrySlotDto>(ref reader, options));
            }
            else
            {
                reader.Skip();
            }
        }
        return result;
    }

    public override void Write(Utf8JsonWriter writer, List<ActiveMinistrySlotDto?> value, JsonSerializerOptions options)
    {
        JsonSerializer.Serialize(writer, value, options);
    }
}

public sealed class FactionTracksDto
{
    [JsonPropertyName("treaty_points")]
    public int TreatyPoints { get; set; }

    [JsonPropertyName("debt")]
    public int Debt { get; set; }

    [JsonPropertyName("debt_limit")]
    public int DebtLimit { get; set; }

    [JsonPropertyName("navy_box_squadrons")]
    public int NavyBoxSquadrons { get; set; }

    [JsonPropertyName("unbuilt_squadrons")]
    public int UnbuiltSquadrons { get; set; }

    [JsonPropertyName("bonus_war_tiles_assigned")]
    public int BonusWarTilesAssigned { get; set; }

    [JsonPropertyName("active_ministries")]
    [JsonConverter(typeof(ActiveMinistrySlotListConverter))]
    public List<ActiveMinistrySlotDto?> ActiveMinistries { get; set; } = new();

    [JsonPropertyName("ministry_used_this_turn")]
    public List<bool> MinistryUsedThisTurn { get; set; } = new();
}

public sealed class SpaceStateDto
{
    [JsonPropertyName("alignment")]
    public string Alignment { get; set; } = "Neutral";

    [JsonPropertyName("exhausted")]
    public bool Exhausted { get; set; }

    [JsonPropertyName("fort_damaged")]
    public bool FortDamaged { get; set; }

    [JsonPropertyName("conflict_markers")]
    public int ConflictMarkers { get; set; }

    [JsonPropertyName("conflict_source")]
    public string? ConflictSource { get; set; }

    [JsonPropertyName("squadron")]
    public string? Squadron { get; set; }

    [JsonPropertyName("huguenot_marker")]
    public bool HuguenotMarker { get; set; }
}

public sealed class AdvantageStateDto
{
    [JsonPropertyName("owner")]
    public string? Owner { get; set; }

    [JsonPropertyName("is_face_up")]
    public bool IsFaceUp { get; set; }

    [JsonPropertyName("acquired_this_turn")]
    public bool AcquiredThisTurn { get; set; }

    [JsonPropertyName("is_exhausted")]
    public bool IsExhausted { get; set; }
}

public sealed class ActionDto
{
    [JsonPropertyName("type")]
    public string Type { get; set; } = string.Empty;

    [JsonPropertyName("rules_text")]
    public string? RulesText { get; set; }

    [JsonPropertyName("ministry_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? MinistryIdx { get; set; }

    [JsonPropertyName("slot_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? SlotIdx { get; set; }

    [JsonPropertyName("tile_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? TileIdx { get; set; }

    [JsonPropertyName("card_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? CardIdx { get; set; }

    [JsonPropertyName("pay_tp")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public bool? PayTp { get; set; }

    [JsonPropertyName("target_space_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? TargetSpaceIdx { get; set; }

    [JsonPropertyName("space_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? SpaceIdx { get; set; }

    [JsonPropertyName("from_space_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? FromSpaceIdx { get; set; }

    [JsonPropertyName("ap_type")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public string? ApType { get; set; }

    [JsonPropertyName("advantage_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? AdvantageIdx { get; set; }

    [JsonPropertyName("theater_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? TheaterIdx { get; set; }

    [JsonPropertyName("bump_tile_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? BumpTileIdx { get; set; }

    [JsonPropertyName("refuse")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public bool? Refuse { get; set; }

    [JsonPropertyName("relocate_theater_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? RelocateTheaterIdx { get; set; }

    [JsonPropertyName("pool_slot_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? PoolSlotIdx { get; set; }

    [JsonPropertyName("tile_slot_idx")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public int? TileSlotIdx { get; set; }
}

// ---------------------------------------------------------------------------
// Static Game Data Catalog DTOs (from data/spaces.json, tiles.json, cards.json)
// ---------------------------------------------------------------------------

public sealed class PointDto
{
    [JsonPropertyName("x")]
    public double X { get; set; }

    [JsonPropertyName("y")]
    public double Y { get; set; }
}

public sealed class BoundsDto
{
    [JsonPropertyName("left")]
    public double Left { get; set; }

    [JsonPropertyName("top")]
    public double Top { get; set; }

    [JsonPropertyName("width")]
    public double Width { get; set; }

    [JsonPropertyName("height")]
    public double Height { get; set; }
}

public sealed class SpacesCatalogFile
{
    [JsonPropertyName("spaces")]
    public List<SpaceMetaDto> Spaces { get; set; } = new();

    [JsonPropertyName("missing_vassal_spaces")]
    public List<MissingVassalSpaceDto> MissingVassalSpaces { get; set; } = new();

    [JsonPropertyName("counter_images")]
    public Dictionary<string, string> CounterImages { get; set; } = new();
}

public sealed class SpaceMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("region")]
    public string Region { get; set; } = string.Empty;

    [JsonPropertyName("category")]
    public string Category { get; set; } = string.Empty;

    [JsonPropertyName("sub_category")]
    public string SubCategory { get; set; } = string.Empty;

    [JsonPropertyName("shape")]
    public string Shape { get; set; } = "Square";

    [JsonPropertyName("control_cost")]
    public int? ControlCost { get; set; }

    [JsonPropertyName("commodity")]
    public string? Commodity { get; set; }

    [JsonPropertyName("era_restriction")]
    public string? EraRestriction { get; set; }

    [JsonPropertyName("center")]
    public PointDto Center { get; set; } = new();

    [JsonPropertyName("bounds")]
    public BoundsDto Bounds { get; set; } = new();

    [JsonPropertyName("polygon_points_local")]
    public List<List<double>>? PolygonPointsLocal { get; set; }

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }
}

public sealed class MissingVassalSpaceDto
{
    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("type")]
    public string Type { get; set; } = string.Empty;

    [JsonPropertyName("rules_text")]
    public string? RulesText { get; set; }

    [JsonPropertyName("region")]
    public string Region { get; set; } = string.Empty;

    [JsonPropertyName("center")]
    public PointDto Center { get; set; } = new();

    [JsonPropertyName("bounds")]
    public BoundsDto? Bounds { get; set; }

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }

    [JsonPropertyName("face_up_image_file")]
    public string? FaceUpImageFile { get; set; }

    [JsonPropertyName("exhausted_image_file")]
    public string? ExhaustedImageFile { get; set; }
}

public sealed class TilesCatalogFile
{
    [JsonPropertyName("investment_tiles")]
    public List<InvestmentTileMetaDto> InvestmentTiles { get; set; } = new();

    [JsonPropertyName("global_demand_back_image")]
    public string? GlobalDemandBackImage { get; set; }

    [JsonPropertyName("global_demand_tiles")]
    public List<GlobalDemandTileMetaDto> GlobalDemandTiles { get; set; } = new();

    [JsonPropertyName("award_back_image")]
    public string? AwardBackImage { get; set; }

    [JsonPropertyName("award_tiles")]
    public List<AwardTileMetaDto> AwardTiles { get; set; } = new();

    [JsonPropertyName("war_tiles")]
    public List<WarTileMetaDto> WarTiles { get; set; } = new();

    [JsonPropertyName("advantage_tiles")]
    public List<AdvantageTileMetaDto> AdvantageTiles { get; set; } = new();
}

public sealed class AdvantageTileMetaDto
{
    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("region")]
    public string Region { get; set; } = string.Empty;

    [JsonPropertyName("required_spaces")]
    public List<string> RequiredSpaces { get; set; } = new();
}

public sealed class WarTileMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("tile_class")]
    public string TileClass { get; set; } = "Basic";

    [JsonPropertyName("faction")]
    public string Faction { get; set; } = string.Empty;

    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("strength")]
    public int Strength { get; set; }

    [JsonPropertyName("bonus_effects")]
    public List<string> BonusEffects { get; set; } = new();

    [JsonPropertyName("image")]
    public string? Image { get; set; }

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }
}

public sealed class AwardTileMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("vp")]
    public int Vp { get; set; }

    [JsonPropertyName("tp")]
    public int Tp { get; set; }

    [JsonPropertyName("min_margin")]
    public int MinMargin { get; set; } = 1;

    [JsonPropertyName("copies")]
    public int Copies { get; set; } = 1;

    [JsonPropertyName("image")]
    public string? Image { get; set; }

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }

    [JsonPropertyName("rules_text")]
    public string RulesText { get; set; } = string.Empty;
}

public sealed class GlobalDemandTileMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("commodity")]
    public string Commodity { get; set; } = string.Empty;

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }
}

public sealed class InvestmentTileMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("major_action_type")]
    public string MajorActionType { get; set; } = string.Empty;

    [JsonPropertyName("minor_action_type")]
    public string MinorActionType { get; set; } = string.Empty;

    [JsonPropertyName("diplomacy_ap")]
    public int DiplomacyAp { get; set; }

    [JsonPropertyName("military_ap")]
    public int MilitaryAp { get; set; }

    [JsonPropertyName("economic_ap")]
    public int EconomicAp { get; set; }

    [JsonPropertyName("major_event")]
    public bool MajorEvent { get; set; }

    [JsonPropertyName("allows_military_upgrade")]
    public bool AllowsMilitaryUpgrade { get; set; }

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }
}

public sealed class CardsCatalogFile
{
    [JsonPropertyName("card_back_image")]
    public string? CardBackImage { get; set; }

    [JsonPropertyName("event_cards")]
    public List<EventCardMetaDto> EventCards { get; set; } = new();

    [JsonPropertyName("ministry_cards")]
    public List<MinistryCardMetaDto> MinistryCards { get; set; } = new();
}

public sealed class EventCardMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("card_number")]
    public int CardNumber { get; set; }

    [JsonPropertyName("title")]
    public string Title { get; set; } = string.Empty;

    [JsonPropertyName("era")]
    public string Era { get; set; } = string.Empty;

    [JsonPropertyName("faction")]
    public string Faction { get; set; } = string.Empty;

    [JsonPropertyName("tile_match_icon")]
    public string? TileMatchIcon { get; set; }

    [JsonPropertyName("bonus_condition")]
    public string? BonusCondition { get; set; }

    [JsonPropertyName("rules_text")]
    public string RulesText { get; set; } = string.Empty;

    [JsonPropertyName("britain_effect")]
    public string? BritainEffect { get; set; }

    [JsonPropertyName("france_effect")]
    public string? FranceEffect { get; set; }

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }
}

public sealed class MinistryCardMetaDto
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("title")]
    public string Title { get; set; } = string.Empty;

    [JsonPropertyName("era")]
    public string Era { get; set; } = string.Empty;

    [JsonPropertyName("available_eras")]
    public List<string> AvailableEras { get; set; } = new();

    [JsonPropertyName("faction")]
    public string Faction { get; set; } = string.Empty;

    [JsonPropertyName("keywords")]
    public List<string> Keywords { get; set; } = new();

    [JsonPropertyName("rules_text")]
    public string RulesText { get; set; } = string.Empty;

    [JsonPropertyName("image_file")]
    public string? ImageFile { get; set; }
}

public sealed class WarsCatalogFile
{
    [JsonPropertyName("wars")]
    public List<WarDefinitionDto> Wars { get; set; } = new();
}

public sealed class WarDefinitionDto
{
    [JsonPropertyName("war_code")]
    public string WarCode { get; set; } = string.Empty;

    [JsonPropertyName("abbreviation")]
    public string Abbreviation { get; set; } = string.Empty;

    [JsonPropertyName("full_name")]
    public string FullName { get; set; } = string.Empty;

    [JsonPropertyName("turn_after")]
    public int TurnAfter { get; set; }

    [JsonPropertyName("theaters")]
    public List<WarTheaterCardDto> Theaters { get; set; } = new();
}

public sealed class WarTheaterCardDto
{
    [JsonPropertyName("position")]
    public int Position { get; set; }

    [JsonPropertyName("tag")]
    public string Tag { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("region")]
    public string Region { get; set; } = string.Empty;

    [JsonPropertyName("bonus_alliances")]
    public string BonusAlliances { get; set; } = string.Empty;

    [JsonPropertyName("bonus_forts")]
    public string BonusForts { get; set; } = string.Empty;

    [JsonPropertyName("bonus_squadrons")]
    public string BonusSquadrons { get; set; } = string.Empty;

    [JsonPropertyName("bonus_other")]
    public string BonusOther { get; set; } = string.Empty;

    [JsonPropertyName("tiers")]
    public List<WarTheaterTierDto> Tiers { get; set; } = new();

    [JsonPropertyName("additional_territories")]
    public string AdditionalTerritories { get; set; } = string.Empty;

    [JsonPropertyName("special")]
    public string Special { get; set; } = string.Empty;
}

public sealed class WarTheaterTierDto
{
    [JsonPropertyName("margin")]
    public string Margin { get; set; } = string.Empty;

    [JsonPropertyName("winner_gets")]
    public string WinnerGets { get; set; } = string.Empty;

    [JsonPropertyName("loser_gets")]
    public string LoserGets { get; set; } = string.Empty;
}

public sealed class StaticGameCatalog
{
    public SpacesCatalogFile Spaces { get; }
    public TilesCatalogFile Tiles { get; }
    public CardsCatalogFile Cards { get; }
    public WarsCatalogFile Wars { get; }

    private StaticGameCatalog(SpacesCatalogFile spaces, TilesCatalogFile tiles, CardsCatalogFile cards, WarsCatalogFile wars)
    {
        Spaces = spaces;
        Tiles = tiles;
        Cards = cards;
        Wars = wars;
    }

    public WarTheaterCardDto? FindTheaterCard(string warAbbreviationOrCode, int position)
    {
        foreach (var w in Wars.Wars)
        {
            if (string.Equals(w.Abbreviation, warAbbreviationOrCode, StringComparison.OrdinalIgnoreCase) ||
                string.Equals(w.WarCode, warAbbreviationOrCode, StringComparison.OrdinalIgnoreCase))
            {
                return w.Theaters.Find(t => t.Position == position);
            }
        }
        return null;
    }

    public static StaticGameCatalog Load(string dataDir)
    {
        var opts = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        var spaces = JsonSerializer.Deserialize<SpacesCatalogFile>(File.ReadAllText(Path.Combine(dataDir, "spaces.json")), opts)
            ?? new SpacesCatalogFile();
        var tiles = JsonSerializer.Deserialize<TilesCatalogFile>(File.ReadAllText(Path.Combine(dataDir, "tiles.json")), opts)
            ?? new TilesCatalogFile();
        var cards = JsonSerializer.Deserialize<CardsCatalogFile>(File.ReadAllText(Path.Combine(dataDir, "cards.json")), opts)
            ?? new CardsCatalogFile();
        string warsPath = Path.Combine(dataDir, "wars.json");
        var wars = File.Exists(warsPath)
            ? (JsonSerializer.Deserialize<WarsCatalogFile>(File.ReadAllText(warsPath), opts) ?? new WarsCatalogFile())
            : new WarsCatalogFile();
        return new StaticGameCatalog(spaces, tiles, cards, wars);
    }
}

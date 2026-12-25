using System.Collections.Generic;
using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

/// <summary>
/// Represents a single face-up War Tile (Basic or Bonus) displayed inside the
/// human player's War Theater inspection popup or War Resolution Sheet.
/// </summary>
public sealed class WarTileVisualViewModel : ViewModelBase
{
    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string TileClass { get; init; } = "Basic";
    public int Strength { get; init; }
    public string StrengthText => Strength > 0 ? $"+{Strength}" : Strength.ToString();
    public string EffectText { get; init; } = string.Empty;
    public bool HasEffect => !string.IsNullOrWhiteSpace(EffectText);
    public string ImageFile { get; init; } = string.Empty;
    public BitmapImage? TileImage { get; init; }
    public bool HasTileImage => TileImage is not null;
    public bool ShowFallbackText => TileImage is null;

    public string ToolTipText => HasEffect
        ? $"{Name} ({TileClass}) • Strength {StrengthText}\nEffect: {EffectText}"
        : $"{Name} ({TileClass}) • Strength {StrengthText}";
}

/// <summary>
/// Represents a single clickable face-down Basic or Bonus War Tile inside the Rule 7.6 / Rule 5.6.1
/// interactive tile draw modals. Each slot maps to a live shuffled tile in the Rust pool.
/// </summary>
public sealed class FaceDownWarTileSlotViewModel : ViewModelBase
{
    public int SlotIndex { get; init; }
    public string SlotNumberText => $"#{SlotIndex + 1}";
    public BitmapImage? BackImage { get; init; }
    public bool HasBackImage => BackImage is not null;
    public string ToolTipText { get; init; } = string.Empty;
    public ICommand? PickCommand { get; init; }
}

/// <summary>
/// Represents one Theater slot (`1..4`, or `1..3` in AWI) inside the Rule 7.6 Basic War Tile
/// blind setup modal: shows waiting / next target / face-down placed / private post-placement reveal.
/// </summary>
public sealed class BasicWarTheaterProgressViewModel : ViewModelBase
{
    public int Position { get; init; }
    public string TheaterName { get; init; } = string.Empty;
    public bool IsPlaced { get; init; }
    public bool IsNextTarget { get; init; }
    public bool IsRevealed { get; init; }
    public bool ShowFaceDown => IsPlaced && !IsRevealed;
    public bool ShowEmptyPlaceholder => !IsPlaced;
    public BitmapImage? BackImage { get; init; }
    public WarTileVisualViewModel? RevealedTile { get; init; }

    public string StatusLabel => IsRevealed && RevealedTile is not null
        ? $"{RevealedTile.Name} ({RevealedTile.StrengthText})"
        : IsPlaced
            ? "Placed (Face-Down)"
            : IsNextTarget
                ? "Next Assignment"
                : "Awaiting Tile";
}

/// <summary>
/// Represents one of the 4 stacked regional conflict rows inside the Left Sidebar's
/// Pending War Theater Box (Positions 1..4).
/// </summary>
public sealed class WarTheaterSlotViewModel : ViewModelBase
{
    public int Position { get; init; }
    public string Name { get; init; } = string.Empty;
    public bool IsUsed { get; init; } = true;
    public bool IsNotUsed => !IsUsed;

    public int BritainTileCount { get; init; }
    public int FranceTileCount { get; init; }

    public string BritainCountText => IsUsed ? BritainTileCount.ToString() : string.Empty;
    public string FranceCountText => IsUsed ? FranceTileCount.ToString() : string.Empty;

    public bool IsBritainClickable { get; init; }
    public bool IsFranceClickable { get; init; }

    public string BritainSquareToolTip { get; init; } = string.Empty;
    public string FranceSquareToolTip { get; init; } = string.Empty;
    public string TitleToolTip => IsUsed
        ? $"Click to inspect {Name} War Card details (Bonus Strength, Margins, Spoils)"
        : "Not Used in this War";

    public ICommand? InspectBritainCommand { get; init; }
    public ICommand? InspectFranceCommand { get; init; }
    public ICommand? InspectTheaterDetailCommand { get; init; }

    public IReadOnlyList<WarTileVisualViewModel> HumanTiles { get; init; } = new List<WarTileVisualViewModel>();
}

/// <summary>
/// One Margin of Victory row inside <see cref="TheaterDetailViewModel"/>.
/// </summary>
public sealed class TheaterMarginTierViewModel : ViewModelBase
{
    public string Margin { get; init; } = string.Empty;
    public string WinnerGets { get; init; } = string.Empty;
    public string LoserGets { get; init; } = string.Empty;
}

/// <summary>
/// Full active War Card details displayed inside <see cref="Views.TheaterDetailWindow"/>
/// when a player clicks any Region War title inside the Pending War box.
/// </summary>
public sealed class TheaterDetailViewModel : ViewModelBase
{
    public string WarFullName { get; init; } = string.Empty;
    public string WarAbbreviation { get; init; } = string.Empty;
    public int Position { get; init; }
    public string Tag { get; init; } = string.Empty;
    public string TheaterName { get; init; } = string.Empty;
    public string Region { get; init; } = string.Empty;
    public string HeaderTitle => $"{Position}. {TheaterName.ToUpperInvariant()}";
    public string HeaderSubtitle => $"{WarFullName} ({WarAbbreviation}) • Region: {Region}";

    public string BonusAlliances { get; init; } = "None";
    public string BonusForts { get; init; } = "None";
    public string BonusSquadrons { get; init; } = "None";
    public string BonusOther { get; init; } = string.Empty;
    public bool HasBonusOther => !string.IsNullOrWhiteSpace(BonusOther);

    public IReadOnlyList<TheaterMarginTierViewModel> Tiers { get; init; } = new List<TheaterMarginTierViewModel>();

    public string AdditionalTerritories { get; init; } = string.Empty;
    public bool HasAdditionalTerritories => !string.IsNullOrWhiteSpace(AdditionalTerritories);

    public string Special { get; init; } = string.Empty;
    public bool HasSpecial => !string.IsNullOrWhiteSpace(Special);
}

/// <summary>
/// Represents one regional conflict option inside the Rule 5.6.1 Bonus War Tile Placement Modal.
/// </summary>
public sealed class BonusWarTheaterOptionViewModel : ViewModelBase
{
    private bool _isSelectedForBump;

    public int TheaterIndex { get; init; }
    public int Position { get; init; }
    public string Name { get; init; } = string.Empty;
    public int BonusCount { get; init; }
    public bool IsFull => BonusCount >= 2;
    public bool CanSelect { get; init; } = true;
    public string CountBadgeText => IsFull ? "2/2 — Bump Required" : $"{BonusCount}/2 Bonus";
    public string ActionButtonText => IsFull ? "Select to Bump" : "Place Here";
    public string IncumbentSummary { get; init; } = string.Empty;

    public bool IsSelectedForBump
    {
        get => _isSelectedForBump;
        set => SetProperty(ref _isSelectedForBump, value);
    }

    public ICommand? SelectCommand { get; init; }
}

/// <summary>
/// Represents an incumbent Bonus War Tile in a 2/2 theater eligible to be bumped to another theater.
/// </summary>
public sealed class BumpIncumbentTileOptionViewModel : ViewModelBase
{
    private bool _isSelected;

    public int TileIndex { get; init; }
    public string Name { get; init; } = string.Empty;
    public string StrengthText { get; init; } = string.Empty;
    public string EffectText { get; init; } = string.Empty;
    public bool HasEffect => !string.IsNullOrWhiteSpace(EffectText);
    public BitmapImage? TileImage { get; init; }
    public bool HasTileImage => TileImage is not null;

    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }

    public ICommand? SelectCommand { get; init; }
}

/// <summary>
/// Represents an open (&lt; 2/2 Bonus) theater that can receive a bumped incumbent Bonus War Tile.
/// </summary>
public sealed class RelocateDestinationOptionViewModel : ViewModelBase
{
    private bool _isSelected;

    public int TheaterIndex { get; init; }
    public string Name { get; init; } = string.Empty;
    public string CountBadgeText { get; init; } = string.Empty;

    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }

    public ICommand? SelectCommand { get; init; }
}

/// <summary>
/// Represents one regional conflict row (Positions 1..4) inside the interactive War Resolution Modal,
/// displaying revealed War Tiles, board/tile strength totals, itemized Rule 7.1.3 breakdown, winner/margin, spoils, and Conquest Log.
/// </summary>
public sealed class WarTheaterResolutionItemViewModel : ViewModelBase
{
    public int TheaterIndex { get; init; }
    public int Position { get; init; }
    public string Tag { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public bool IsUsed { get; init; } = true;
    public bool IsNotUsed => !IsUsed;
    public bool IsResolved { get; init; }
    public bool IsPending => IsUsed && !IsResolved;
    public bool IsCurrent { get; init; }

    public int BritainTileCount { get; init; }
    public int FranceTileCount { get; init; }
    public string PendingBritainText => $"{BritainTileCount} hidden tile{(BritainTileCount == 1 ? "" : "s")}";
    public string PendingFranceText => $"{FranceTileCount} hidden tile{(FranceTileCount == 1 ? "" : "s")}";

    public int BritainBoardBonus { get; init; }
    public int FranceBoardBonus { get; init; }
    public int BritainTileStrength { get; init; }
    public int FranceTileStrength { get; init; }
    public int BritainTotal { get; init; }
    public int FranceTotal { get; init; }

    public string BritainStrengthBreakdown =>
        $"Total {FmtSigned(BritainTotal)} (Map {FmtSigned(BritainBoardBonus)} + Tiles {FmtSigned(BritainTileStrength)})";
    public string FranceStrengthBreakdown =>
        $"Total {FmtSigned(FranceTotal)} (Map {FmtSigned(FranceBoardBonus)} + Tiles {FmtSigned(FranceTileStrength)})";

    public string? Winner { get; init; }
    public bool IsBritainWinner => string.Equals(Winner, "Britain", System.StringComparison.OrdinalIgnoreCase);
    public bool IsFranceWinner => string.Equals(Winner, "France", System.StringComparison.OrdinalIgnoreCase);
    public bool IsTie => IsResolved && string.IsNullOrEmpty(Winner);
    public int Margin { get; init; }

    public string OutcomeSummary { get; init; } = string.Empty;
    public string DetailsSummary { get; init; } = string.Empty;
    public bool HasDetailsSummary => !string.IsNullOrWhiteSpace(DetailsSummary);
    public string BritainBonusBreakdownText { get; init; } = string.Empty;
    public bool HasBritainBonusBreakdown => !string.IsNullOrWhiteSpace(BritainBonusBreakdownText);
    public string FranceBonusBreakdownText { get; init; } = string.Empty;
    public bool HasFranceBonusBreakdown => !string.IsNullOrWhiteSpace(FranceBonusBreakdownText);

    public IReadOnlyList<WarTileVisualViewModel> BritainTiles { get; init; } = new List<WarTileVisualViewModel>();
    public IReadOnlyList<WarTileVisualViewModel> FranceTiles { get; init; } = new List<WarTileVisualViewModel>();

    private static string FmtSigned(int v) => v >= 0 ? $"+{v}" : v.ToString();
}

/// <summary>
/// Represents one clickable Territory/Fort button inside the War Resolution Modal's Rule 7.2.1
/// Conquest Point spending panel (1 CP to flag empty, 2 CP to flip enemy).
/// </summary>
public sealed class WarConquestTargetItemViewModel : ViewModelBase
{
    public int SpaceIndex { get; init; }
    public string SpaceId { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string SubCategory { get; init; } = "Territory";
    public string CurrentAlignment { get; init; } = "Neutral";
    public int CpCost { get; init; } = 1;
    public bool IsFlipEnemy => CpCost >= 2;
    public string ActionLabel { get; init; } = string.Empty;
    public string ToolTipText => IsFlipEnemy
        ? $"Rule 7.2.1: Spend 2 CP to flip enemy-controlled {Name} ({CurrentAlignment})"
        : $"Rule 7.2.1: Spend 1 CP to flag unflagged {Name} ({CurrentAlignment})";

    public ICommand? ConquerCommand { get; init; }
}

/// <summary>
/// Represents one clickable Squadron retirement or Fort damage target inside the War Sheet modal
/// when an opponent's War Tile forces a casualty choice across 2+ eligible targets in a Theater.
/// </summary>
public sealed class WarTileCasualtyOptionItemViewModel : ViewModelBase
{
    public int SpaceIndex { get; init; }
    public string SpaceId { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public bool IsSquadron { get; init; }
    public string ActionLabel { get; init; } = string.Empty;
    public string ToolTipText => IsSquadron
        ? $"Retire your deployed Squadron from {Name} back to the Navy Box"
        : $"Damage your undamaged Fort at {Name}";

    public ICommand? SelectCommand { get; init; }
}

/// <summary>
/// Section 7.3 (AWI USA &amp; Canada Special Rewards): Represents one clickable Territory (place USA Flag)
/// or Northern Colonies sub-Region Fort (remove flag) choice for France inside the War Resolution Modal.
/// </summary>
public sealed class WarAwiOptionItemViewModel : ViewModelBase
{
    public int SpaceIndex { get; init; }
    public string SpaceId { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string CurrentAlignment { get; init; } = string.Empty;
    public bool IsFortRemoval { get; init; }
    public string ActionLabel { get; init; } = string.Empty;
    public string ToolTipText => IsFortRemoval
        ? $"Section 7.3: Remove {CurrentAlignment} Fort flag from {Name} (immediately removes flags from any newly Isolated Markets)"
        : $"Section 7.3: Place USA Flag on {Name} (currently {CurrentAlignment}; immune to CP & cannot be refused; immediately removes flags from newly Isolated Markets)";

    public ICommand? SelectCommand { get; init; }
}

/// <summary>
/// Event Bonus (e.g. EV_07 Austro-Spanish Rivalry): Represents one clickable hidden opponent
/// Bonus War Tile in a specific Theater that the player can remove and return to the opponent's pool.
/// </summary>
public sealed class OpponentBonusWarTileOptionViewModel : ViewModelBase
{
    public int TheaterIndex { get; init; }
    public int Position { get; init; }
    public string TheaterName { get; init; } = string.Empty;
    public int TileSlotIndex { get; init; }
    public string Label { get; init; } = string.Empty;
    public string TheaterCountBadge { get; init; } = string.Empty;
    public BitmapImage? BackImage { get; init; }
    public bool HasBackImage => BackImage is not null;
    public string ToolTipText { get; init; } = string.Empty;
    public ICommand? SelectCommand { get; init; }
}

/// <summary>
/// Step 1 Regional Award row inside the Peace Turn Scoring Summary Modal &amp; Live Right Pane Scoring Box (Rule 4.1.12).
/// </summary>
public sealed class RegionalAwardScoreItemViewModel : ViewModelBase
{
    public string RegionName { get; init; } = string.Empty;
    public string ShortRegionName => RegionName == "North America" ? "N. America" : RegionName;
    public string AwardName { get; init; } = string.Empty;
    public BitmapImage? AwardImage { get; init; }
    public bool HasAwardImage => AwardImage is not null;
    public int MinMargin { get; init; } = 1;
    public bool RequiresRedMargin => MinMargin >= 2;
    public string MarginBadgeText => RequiresRedMargin ? $"Req. +{MinMargin} margin" : "Majority (+1)";
    public string MarginPillText => $"+{MinMargin}";
    public int BritainCount { get; init; }
    public int FranceCount { get; init; }
    public int VpAwarded { get; init; }
    public int TrpAwarded { get; init; }
    public string TallyText => $"Britain {BritainCount}  vs  France {FranceCount}";
    public string? Winner { get; init; }
    public bool IsBritainWinner => string.Equals(Winner, "Britain", System.StringComparison.OrdinalIgnoreCase);
    public bool IsFranceWinner => string.Equals(Winner, "France", System.StringComparison.OrdinalIgnoreCase);
    public string LiveWinnerBadgeText
    {
        get
        {
            if (IsBritainWinner)
                return FormatAwardWinner("BR", VpAwarded, TrpAwarded);
            if (IsFranceWinner)
                return FormatAwardWinner("FR", VpAwarded, TrpAwarded);
            return BritainCount == FranceCount ? "Tie" : $"<{MinMargin}";
        }
    }
    public string OutcomeText { get; init; } = string.Empty;
    public string NotesText { get; init; } = string.Empty;
    public bool HasNotes => !string.IsNullOrWhiteSpace(NotesText);
    public string BritainAuditListText { get; init; } = string.Empty;
    public string FranceAuditListText { get; init; } = string.Empty;
    public string LiveRowToolTip =>
        $"{RegionName} — {AwardName} (Req. +{MinMargin} margin)\n{BritainAuditListText}\n{FranceAuditListText}\nProjected: {OutcomeText}";

    private static string FormatAwardWinner(string fac, int vp, int trp)
    {
        if (vp > 0 && trp > 0) return $"{fac} +{vp}VP/{trp}TP";
        if (vp > 0) return $"{fac} +{vp} VP";
        if (trp > 0) return $"{fac} +{trp} TP";
        return fac;
    }
}

/// <summary>
/// Step 3 Global Demand row (Slot 1 -> Slot 2 -> Slot 3) inside the Peace Turn Scoring Summary Modal &amp; Live Right Pane Scoring Box.
/// </summary>
public sealed class GlobalDemandScoreItemViewModel : ViewModelBase
{
    public int SlotNumber { get; init; }
    public string SlotBadgeText => $"SLOT {SlotNumber}";
    public string CommodityName { get; init; } = string.Empty;
    public string SlotCommodityLabel => $"{SlotNumber}. {CommodityName}";
    public BitmapImage? TileImage { get; init; }
    public bool HasTileImage => TileImage is not null;
    public string RewardText { get; init; } = string.Empty;
    public int BritainMarkets { get; init; }
    public int FranceMarkets { get; init; }
    public int VpAwarded { get; init; }
    public int TrpAwarded { get; init; }
    public int DebtDelta { get; init; }
    public string TallyText => $"Britain {BritainMarkets}  vs  France {FranceMarkets}";
    public string? Winner { get; init; }
    public bool IsBritainWinner => string.Equals(Winner, "Britain", System.StringComparison.OrdinalIgnoreCase);
    public bool IsFranceWinner => string.Equals(Winner, "France", System.StringComparison.OrdinalIgnoreCase);
    public string LiveLeaderBadgeText => IsBritainWinner ? "BR" : IsFranceWinner ? "FR" : "Tie";
    public string OutcomeText { get; init; } = string.Empty;
    public string NotesText { get; init; } = string.Empty;
    public bool HasNotes => !string.IsNullOrWhiteSpace(NotesText);
    public string BritainAuditListText { get; init; } = string.Empty;
    public string FranceAuditListText { get; init; } = string.Empty;
    public string LiveRowToolTip =>
        $"Slot {SlotNumber}: {CommodityName} ({RewardText})\n{BritainAuditListText}\n{FranceAuditListText}\nProjected: {OutcomeText}";
}

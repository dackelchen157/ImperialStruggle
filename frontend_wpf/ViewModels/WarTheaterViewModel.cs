using System.Collections.Generic;
using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

/// <summary>
/// Represents a single face-up War Tile (Basic or Bonus) displayed inside the
/// human player's War Theater inspection popup.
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

    public ICommand? InspectBritainCommand { get; init; }
    public ICommand? InspectFranceCommand { get; init; }

    public IReadOnlyList<WarTileVisualViewModel> HumanTiles { get; init; } = new List<WarTileVisualViewModel>();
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

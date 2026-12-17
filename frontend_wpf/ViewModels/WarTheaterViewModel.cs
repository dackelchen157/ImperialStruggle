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

using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

/// <summary>
/// ViewModel for a single slot inside the 2 x 6 Advantage Tiles tray in the Left or Right Sidebar.
/// Renders face-up "b" artwork, a red border (<c>#D9383A</c>) when newly acquired this turn,
/// a frozen grayscale <see cref="BitmapSource"/> when exhausted until the Reset Phase,
/// and official Advantage Tile Guide rules + live status in its tooltip.
/// </summary>
public sealed class AdvantageTileViewModel : ViewModelBase
{
    public int AdvantageIndex { get; init; } = -1;
    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string Region { get; init; } = string.Empty;
    public string RulesText { get; init; } = string.Empty;
    public string ImageFile { get; init; } = string.Empty;

    public bool IsEmptySlot { get; init; }
    public bool IsOccupied => !IsEmptySlot;

    public bool IsFaceUp { get; init; }
    public bool AcquiredThisTurn { get; init; }
    public bool IsExhausted { get; init; }
    public bool IsSuspended { get; init; }
    public bool IsOpponentTile { get; init; }
    public bool CanActivate { get; init; }

    public bool IsReady => IsOccupied && !AcquiredThisTurn && !IsExhausted && !IsSuspended;
    public bool ShowRedAcquiredBorder => IsOccupied && AcquiredThisTurn;

    /// <summary>Color face-up "b" artwork when unexhausted; frozen grayscale BitmapSource when exhausted.</summary>
    public BitmapSource? TileImage { get; init; }
    public bool HasTileImage => IsOccupied && TileImage is not null;
    public bool ShowFallbackText => IsOccupied && TileImage is null;

    public string ToolTipText
    {
        get
        {
            if (IsEmptySlot)
                return "Advantage Tile Slot (Empty)";

            string prettyRegion = Region.Replace('_', ' ');
            string statusLine = IsExhausted
                ? "Status: Exhausted Until Reset Phase"
                : IsSuspended
                    ? "Status: Suspended — Conflict Marker on linked space (retained by owner per Rule 8.1)"
                    : AcquiredThisTurn
                        ? "Status: Acquired this Action Round (available next AR)"
                        : CanActivate
                            ? "Status: Ready to Activate (Click to use)"
                            : "Status: Ready to Activate";

            return string.IsNullOrWhiteSpace(RulesText)
                ? $"{Name} ({prettyRegion})\n{statusLine}"
                : $"{Name} ({prettyRegion})\n{RulesText}\n{statusLine}";
        }
    }

    public ICommand? ActivateCommand { get; init; }
}

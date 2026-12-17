using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

/// <summary>
/// ViewModel for a single slot inside the 2 x 6 Advantage Tiles tray in the Left or Right Sidebar.
/// Renders face-up active artwork, a red border (<c>#D9383A</c>) when newly acquired this turn,
/// and a grayscale <see cref="FormatConvertedBitmap"/> when exhausted until the Reset Phase.
/// </summary>
public sealed class AdvantageTileViewModel : ViewModelBase
{
    public int AdvantageIndex { get; init; } = -1;
    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string Region { get; init; } = string.Empty;
    public string ImageFile { get; init; } = string.Empty;

    public bool IsEmptySlot { get; init; }
    public bool IsOccupied => !IsEmptySlot;

    public bool IsFaceUp { get; init; }
    public bool AcquiredThisTurn { get; init; }
    public bool IsExhausted { get; init; }
    public bool IsOpponentTile { get; init; }
    public bool CanActivate { get; init; }

    public bool IsReady => IsOccupied && !AcquiredThisTurn && !IsExhausted;
    public bool ShowRedAcquiredBorder => IsOccupied && AcquiredThisTurn;

    /// <summary>Color artwork when unexhausted; frozen Gray8 FormatConvertedBitmap when exhausted.</summary>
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
            if (IsExhausted)
                return $"{Name} ({prettyRegion})\nExhausted — refreshes during Reset Phase.";
            if (AcquiredThisTurn)
                return $"{Name} ({prettyRegion})\nNewly acquired this turn — cannot be activated until next turn's Reset Phase.";
            if (CanActivate)
                return $"{Name} ({prettyRegion})\nReady — Click to activate this Advantage ability!";
            return $"{Name} ({prettyRegion})\nFace-up & Ready.";
        }
    }

    public ICommand? ActivateCommand { get; init; }
}

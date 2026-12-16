using System.Collections.Generic;
using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

public sealed class TileViewModel : ViewModelBase
{
    private bool _isAvailable;
    private bool _isSelected;
    private bool _isUsed;
    private BitmapImage? _tileImage;

    public int TileIndex { get; init; }
    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string MajorAction { get; init; } = string.Empty;
    public string MinorAction { get; init; } = string.Empty;
    public int DiplomacyAp { get; init; }
    public int MilitaryAp { get; init; }
    public int EconomicAp { get; init; }
    public bool HasEventIcon { get; init; }
    public bool HasMilUpgradeIcon { get; init; }
    public string ImageFile { get; init; } = string.Empty;

    // Optional BoardCanvas placement & tooltip (used for Global Demand tiles rendered on the map)
    public double Left { get; init; }
    public double Top { get; init; }
    public double Width { get; init; } = 120.0;
    public double Height { get; init; } = 120.0;
    public string ToolTipText { get; init; } = string.Empty;

    public BitmapImage? TileImage
    {
        get => _tileImage;
        set
        {
            if (SetProperty(ref _tileImage, value))
            {
                OnPropertyChanged(nameof(HasTileImage));
                OnPropertyChanged(nameof(ShowFallbackText));
            }
        }
    }

    public bool HasTileImage => _tileImage is not null;
    public bool ShowFallbackText => _tileImage is null;

    public bool HasDiplomacy => DiplomacyAp > 0;
    public bool HasMilitary => MilitaryAp > 0;
    public bool HasEconomic => EconomicAp > 0;

    public string ApSummary
    {
        get
        {
            var parts = new List<string>();
            if (DiplomacyAp > 0) parts.Add($"DIP {DiplomacyAp}");
            if (EconomicAp > 0) parts.Add($"ECO {EconomicAp}");
            if (MilitaryAp > 0) parts.Add($"MIL {MilitaryAp}");
            return parts.Count > 0 ? string.Join(" / ", parts) : Name;
        }
    }

    public string IconsSummary
    {
        get
        {
            if (HasEventIcon && HasMilUpgradeIcon) return "+ Event  + Mil Upgrade";
            if (HasEventIcon) return "+ Event";
            if (HasMilUpgradeIcon) return "+ Mil Upgrade";
            return "Pure Action Points";
        }
    }

    public bool IsAvailable
    {
        get => _isAvailable;
        set => SetProperty(ref _isAvailable, value);
    }

    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }

    public bool IsUsed
    {
        get => _isUsed;
        set => SetProperty(ref _isUsed, value);
    }

    public ICommand? DraftCommand { get; init; }
}

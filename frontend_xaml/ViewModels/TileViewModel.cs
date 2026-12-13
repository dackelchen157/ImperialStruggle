using System.Windows.Input;

namespace ImperialStruggle.UI.ViewModels;

public sealed class TileViewModel : ViewModelBase
{
    private bool _isAvailable;
    private bool _isSelected;
    private bool _isUsed;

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

    public bool HasDiplomacy => DiplomacyAp > 0;
    public bool HasMilitary => MilitaryAp > 0;
    public bool HasEconomic => EconomicAp > 0;

    public string ApSummary
    {
        get
        {
            var parts = new System.Collections.Generic.List<string>();
            if (DiplomacyAp > 0) parts.Add($"DIP {DiplomacyAp}");
            if (EconomicAp > 0) parts.Add($"ECO {EconomicAp}");
            if (MilitaryAp > 0) parts.Add($"MIL {MilitaryAp}");
            return string.Join(" / ", parts);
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

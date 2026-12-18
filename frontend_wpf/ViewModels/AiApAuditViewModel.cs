using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Windows.Input;

namespace ImperialStruggle.WPF.ViewModels;

public sealed class AiApAuditStepViewModel
{
    public int StepNo { get; init; }
    public string ActionLabel { get; init; } = string.Empty;
    public string CostBreakdown { get; init; } = string.Empty;
    public int DeltaDip { get; init; }
    public int DeltaMil { get; init; }
    public int DeltaEcon { get; init; }
    public int RemDip { get; init; }
    public int RemMil { get; init; }
    public int RemEcon { get; init; }

    public string DeltaSummary
    {
        get
        {
            var parts = new List<string>(3);
            if (DeltaDip != 0) parts.Add($"{(DeltaDip > 0 ? "+" : "")}{DeltaDip} DP");
            if (DeltaMil != 0) parts.Add($"{(DeltaMil > 0 ? "+" : "")}{DeltaMil} MP");
            if (DeltaEcon != 0) parts.Add($"{(DeltaEcon > 0 ? "+" : "")}{DeltaEcon} EP");
            return parts.Count == 0 ? "—" : string.Join("  ", parts);
        }
    }

    public string RemainingSummary => $"{RemDip} DP  |  {RemMil} MP  |  {RemEcon} EP";
    public bool IsGain => DeltaDip > 0 || DeltaMil > 0 || DeltaEcon > 0;
    public bool IsSpend => DeltaDip < 0 || DeltaMil < 0 || DeltaEcon < 0;
}

public sealed class AiApAuditRoundViewModel
{
    public int Turn { get; init; }
    public int ActionRound { get; init; }
    public string Faction { get; init; } = string.Empty;
    public string TileSummary { get; init; } = string.Empty;
    public string AccruedSummary { get; init; } = string.Empty;
    public int StartDip { get; init; }
    public int StartMil { get; init; }
    public int StartEcon { get; init; }

    public ObservableCollection<AiApAuditStepViewModel> Steps { get; init; } = new();

    public string HeaderTitle => $"Turn {Turn} • AR {ActionRound} — {Faction}  [{TileSummary}]";
    public string StartPoolBadge => $"Start: {StartDip} DP / {StartMil} MP / {StartEcon} EP";
    public bool IsBritain => Faction == "Britain";
    public bool IsFrance => Faction == "France";
}

public sealed class EventTargetChoiceViewModel
{
    public int SpaceIndex { get; init; }
    public string SpaceName { get; init; } = string.Empty;
    public string Detail { get; init; } = string.Empty;
    public ICommand? SelectCommand { get; init; }
}

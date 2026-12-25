using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

/// <summary>
/// A single live counter positioned inside a track or box space on BoardCanvas
/// (General Records 0-30, Turn Track, Initiative Box, or Navy Box squadrons).
/// </summary>
public sealed class TrackMarkerViewModel
{
    public string Label { get; init; } = string.Empty;
    public BitmapImage? Image { get; init; }
    public double Left { get; init; }
    public double Top { get; init; }
    public double Width { get; init; }
    public double Height { get; init; }
    public bool ShowFrame { get; init; } = true;
}

public sealed class BoardSpaceViewModel : ViewModelBase
{
    private string _alignment = "Neutral";
    private bool _isExhausted;
    private bool _isAdvantageFaceUp;
    private bool _isAdvantageAcquiredThisTurn;
    private bool _isFortDamaged;
    private int _conflictMarkers;
    private string? _conflictSource;
    private string? _squadronOwner;
    private bool _isLegalTarget;
    private bool _isConquestEligible;
    private bool _isAiTargetHighlighted;
    private string _legalActionHint = string.Empty;
    private string _statusBadge = string.Empty;

    private BitmapImage? _controlFlagImage;
    private BitmapImage? _fortImage;
    private BitmapImage? _squadronImage;
    private BitmapSource? _advantageImage;
    private BitmapImage? _conflictImage;
    private BitmapImage? _topAwardImage;
    private BitmapImage? _bottomAwardImage;
    private string _topAwardToolTip = string.Empty;
    private string _bottomAwardToolTip = string.Empty;
    private bool _showEmptyTopAwardSlot;

    public string Id { get; init; } = string.Empty;
    public int? SpaceIndex { get; init; }
    public int? AdvantageIndex { get; init; }
    public int? GeneralRecordsValue { get; init; }
    public int? PeaceTurnNumber { get; init; }
    public string? WarTurnCode { get; init; }
    public bool IsInitiativeBox { get; init; }
    public bool IsNavyBox { get; init; }
    public bool IsAwardBox { get; init; }

    public string Name { get; init; } = string.Empty;
    public string Region { get; init; } = string.Empty;
    public string Category { get; init; } = string.Empty;
    public string SubCategory { get; init; } = string.Empty;
    public string Shape { get; init; } = "Square";
    public int? ControlCost { get; init; }
    public string? Commodity { get; init; }
    public string? AdvantageFaceDownImageFile { get; init; }
    public string? AdvantageFaceUpImageFile { get; init; }
    public string AdvantageRulesText { get; init; } = string.Empty;

    public double Left { get; init; }
    public double Top { get; init; }
    public double Width { get; init; }
    public double Height { get; init; }

    /// <summary>Local polygon coordinates (relative to Left/Top) for Diamond, Hexagon, Pentagon, Triangle hitboxes.</summary>
    public PointCollection PolygonPoints { get; init; } = new();

    public bool IsCircle => Shape == "Circle";
    public bool IsPolygon => Shape is "Diamond" or "Hexagon" or "Pentagon" or "Triangle";
    public bool IsRectangle => !IsCircle && !IsPolygon;
    public bool IsTrack => Category == "Track";
    public bool IsTerritory => Category == "Territory" || SubCategory == "Territory";
    public bool IsFort => Category == "Fort" && SubCategory != "Territory";

    // --- Real Vassal Artwork Counter Overlays (null-safe fallback for Design Mode / missing files) ---

    public BitmapImage? ControlFlagImage
    {
        get => _controlFlagImage;
        set
        {
            if (SetProperty(ref _controlFlagImage, value))
                OnPropertyChanged(nameof(HasControlFlagImage));
        }
    }
    public bool HasControlFlagImage => _controlFlagImage is not null;

    public BitmapImage? FortImage
    {
        get => _fortImage;
        set
        {
            if (SetProperty(ref _fortImage, value))
                OnPropertyChanged(nameof(HasFortImage));
        }
    }
    public bool HasFortImage => _fortImage is not null;

    public BitmapImage? SquadronImage
    {
        get => _squadronImage;
        set
        {
            if (SetProperty(ref _squadronImage, value))
                OnPropertyChanged(nameof(HasSquadronImage));
        }
    }
    public bool HasSquadronImage => _squadronImage is not null;

    public BitmapSource? AdvantageImage
    {
        get => _advantageImage;
        set
        {
            if (SetProperty(ref _advantageImage, value))
                OnPropertyChanged(nameof(HasAdvantageImage));
        }
    }
    public bool HasAdvantageImage => _advantageImage is not null;

    public BitmapImage? ConflictImage
    {
        get => _conflictImage;
        set
        {
            if (SetProperty(ref _conflictImage, value))
                OnPropertyChanged(nameof(HasConflictImage));
        }
    }
    public bool HasConflictImage => _conflictImage is not null;

    // --- Stacked Regional Award Tiles (Top & Bottom inside Region Award Box) ---
    public BitmapImage? TopAwardImage
    {
        get => _topAwardImage;
        private set
        {
            if (SetProperty(ref _topAwardImage, value))
                OnPropertyChanged(nameof(HasTopAwardImage));
        }
    }
    public bool HasTopAwardImage => _topAwardImage is not null;

    public string TopAwardToolTip
    {
        get => _topAwardToolTip;
        private set => SetProperty(ref _topAwardToolTip, value);
    }

    public bool ShowEmptyTopAwardSlot
    {
        get => _showEmptyTopAwardSlot;
        private set => SetProperty(ref _showEmptyTopAwardSlot, value);
    }

    public BitmapImage? BottomAwardImage
    {
        get => _bottomAwardImage;
        private set
        {
            if (SetProperty(ref _bottomAwardImage, value))
                OnPropertyChanged(nameof(HasBottomAwardImage));
        }
    }
    public bool HasBottomAwardImage => _bottomAwardImage is not null;

    public string BottomAwardToolTip
    {
        get => _bottomAwardToolTip;
        private set => SetProperty(ref _bottomAwardToolTip, value);
    }

    /// <summary>
    /// Updates the stacked Top &amp; Bottom Regional Award tile slots inside a Region Award box.
    /// When the Top tile has been scored and removed while a Bottom tile remains (Turns 2, 4, 6),
    /// renders an empty Top slot above the revealed Bottom tile.
    /// </summary>
    public void SetRegionalAwardTiles(BitmapImage? topImg, string topTip, BitmapImage? bottomImg, string bottomTip)
    {
        TopAwardImage = topImg;
        TopAwardToolTip = topTip;
        BottomAwardImage = bottomImg;
        BottomAwardToolTip = bottomTip;
        ShowEmptyTopAwardSlot = IsAwardBox && topImg is null && bottomImg is not null;
        OnPropertyChanged(nameof(ToolTipText));
    }

    // --- Live General Records Track Markers (VP, Debt, Debt Limit, Treaty Points on 0-30) ---
    public ObservableCollection<TrackMarkerViewModel> TrackMarkers { get; } = new();
    public bool HasTrackMarkers => TrackMarkers.Count > 0;

    /// <summary>
    /// Arranges 1..7 track markers cleanly inside this General Records cell (115 x 119)
    /// using adaptive corner/grid offsets so stacked markers remain clearly distinguishable.
    /// </summary>
    public void SetTrackMarkers(IReadOnlyList<(string Label, BitmapImage? Image)> items)
    {
        TrackMarkers.Clear();
        int count = items.Count;
        if (count == 0)
        {
            OnPropertyChanged(nameof(HasTrackMarkers));
            OnPropertyChanged(nameof(ToolTipText));
            return;
        }

        double w = Width > 0 ? Width : 115.0;
        double h = Height > 0 ? Height : 119.0;

        if (count == 1)
        {
            const double size = 76.0;
            TrackMarkers.Add(new TrackMarkerViewModel
            {
                Label = items[0].Label,
                Image = items[0].Image,
                Left = (w - size) / 2.0,
                Top = (h - size) / 2.0,
                Width = size,
                Height = size
            });
        }
        else if (count == 2)
        {
            const double size = 58.0;
            var slots = new (double X, double Y)[]
            {
                (5.0, 7.0),
                (w - size - 5.0, h - size - 7.0)
            };
            for (int i = 0; i < 2; i++)
            {
                TrackMarkers.Add(new TrackMarkerViewModel
                {
                    Label = items[i].Label,
                    Image = items[i].Image,
                    Left = slots[i].X,
                    Top = slots[i].Y,
                    Width = size,
                    Height = size
                });
            }
        }
        else if (count <= 4)
        {
            const double size = 52.0;
            var slots = new (double X, double Y)[]
            {
                (4.0, 5.0),
                (w - size - 4.0, 5.0),
                (4.0, h - size - 5.0),
                (w - size - 4.0, h - size - 5.0)
            };
            for (int i = 0; i < count; i++)
            {
                TrackMarkers.Add(new TrackMarkerViewModel
                {
                    Label = items[i].Label,
                    Image = items[i].Image,
                    Left = slots[i].X,
                    Top = slots[i].Y,
                    Width = size,
                    Height = size
                });
            }
        }
        else
        {
            // 5..7 markers: crisp 3-column grid across up to 3 rows
            const double size = 36.0;
            double colStep = (w - size - 6.0) / 2.0;
            double rowStep = (h - size - 6.0) / 2.0;
            for (int i = 0; i < count; i++)
            {
                int row = i / 3;
                int col = i % 3;
                TrackMarkers.Add(new TrackMarkerViewModel
                {
                    Label = items[i].Label,
                    Image = items[i].Image,
                    Left = 3.0 + col * colStep,
                    Top = 3.0 + row * rowStep,
                    Width = size,
                    Height = size
                });
            }
        }

        OnPropertyChanged(nameof(HasTrackMarkers));
        OnPropertyChanged(nameof(ToolTipText));
    }

    /// <summary>
    /// Places a single square marker (Game Turn / War marker or Initiative counter) inside this box/triangle.
    /// </summary>
    public void SetSingleBoxMarker(string? label, BitmapImage? image, double size, double? leftOverride = null, double? topOverride = null)
    {
        TrackMarkers.Clear();
        if (image is not null && !string.IsNullOrEmpty(label))
        {
            double w = Width > 0 ? Width : size;
            double h = Height > 0 ? Height : size;
            TrackMarkers.Add(new TrackMarkerViewModel
            {
                Label = label,
                Image = image,
                Left = leftOverride ?? (w - size) / 2.0,
                Top = topOverride ?? (h - size) / 2.0,
                Width = size,
                Height = size,
                ShowFrame = true
            });
        }
        OnPropertyChanged(nameof(HasTrackMarkers));
        OnPropertyChanged(nameof(ToolTipText));
    }

    /// <summary>
    /// Arranges British (top row) and French (bottom row) hexagonal naval squadron counters
    /// cleanly inside the Navy Box (607 x 320).
    /// </summary>
    public void SetNavyBoxSquadrons(int britainCount, BitmapImage? brImg, int franceCount, BitmapImage? frImg)
    {
        TrackMarkers.Clear();
        double w = Width > 0 ? Width : 607.0;

        void AddRow(int count, BitmapImage? img, string faction, double y)
        {
            if (count <= 0 || img is null)
                return;

            const double counterW = 114.0;
            const double counterH = 98.0;
            const double padX = 18.0;
            double maxSpan = w - 2.0 * padX - counterW;
            double step = count <= 1 ? 0.0 : Math.Min(counterW + 6.0, maxSpan / (count - 1));
            double totalW = counterW + step * (count - 1);
            double startX = (w - totalW) / 2.0;

            for (int i = 0; i < count; i++)
            {
                TrackMarkers.Add(new TrackMarkerViewModel
                {
                    Label = $"{faction} Squadron ({i + 1}/{count})",
                    Image = img,
                    Left = startX + i * step,
                    Top = y,
                    Width = counterW,
                    Height = counterH,
                    ShowFrame = false
                });
            }
        }

        // Top row: Britain Squadrons; Bottom row: France Squadrons (below printed "NAVY BOX" header)
        AddRow(britainCount, brImg, "Britain", 56.0);
        AddRow(franceCount, frImg, "France", 184.0);

        OnPropertyChanged(nameof(HasTrackMarkers));
        OnPropertyChanged(nameof(ToolTipText));
    }

    // --- Logical Space States ---

    public string Alignment
    {
        get => _alignment;
        set
        {
            if (SetProperty(ref _alignment, value))
            {
                OnPropertyChanged(nameof(IsBritain));
                OnPropertyChanged(nameof(IsFrance));
                OnPropertyChanged(nameof(IsSpain));
                OnPropertyChanged(nameof(IsUsa));
                OnPropertyChanged(nameof(IsNeutral));
                OnPropertyChanged(nameof(ToolTipText));
            }
        }
    }

    public bool IsBritain => _alignment == "Britain";
    public bool IsFrance => _alignment == "France";
    public bool IsSpain => _alignment == "Spain";
    public bool IsUsa => _alignment == "Usa";
    public bool IsNeutral => _alignment == "Neutral";

    public bool IsExhausted
    {
        get => _isExhausted;
        set
        {
            if (SetProperty(ref _isExhausted, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public bool IsAdvantageFaceUp
    {
        get => _isAdvantageFaceUp;
        set
        {
            if (SetProperty(ref _isAdvantageFaceUp, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public bool IsAdvantageAcquiredThisTurn
    {
        get => _isAdvantageAcquiredThisTurn;
        set
        {
            if (SetProperty(ref _isAdvantageAcquiredThisTurn, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public bool IsFortDamaged
    {
        get => _isFortDamaged;
        set
        {
            if (SetProperty(ref _isFortDamaged, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public int ConflictMarkers
    {
        get => _conflictMarkers;
        set
        {
            if (SetProperty(ref _conflictMarkers, value))
            {
                OnPropertyChanged(nameof(HasConflict));
                OnPropertyChanged(nameof(IsConflicted));
                OnPropertyChanged(nameof(ToolTipText));
            }
        }
    }

    public bool HasConflict => _conflictMarkers > 0;
    public bool IsConflicted => _conflictMarkers > 0;

    public string? ConflictSource
    {
        get => _conflictSource;
        set
        {
            if (SetProperty(ref _conflictSource, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public string? SquadronOwner
    {
        get => _squadronOwner;
        set
        {
            if (SetProperty(ref _squadronOwner, value))
            {
                OnPropertyChanged(nameof(HasSquadron));
                OnPropertyChanged(nameof(IsBritainSquadron));
                OnPropertyChanged(nameof(IsFranceSquadron));
                OnPropertyChanged(nameof(ToolTipText));
            }
        }
    }

    public bool HasSquadron => !string.IsNullOrEmpty(_squadronOwner);
    public bool IsBritainSquadron => _squadronOwner == "Britain";
    public bool IsFranceSquadron => _squadronOwner == "France";

    public bool IsLegalTarget
    {
        get => _isLegalTarget;
        set
        {
            if (SetProperty(ref _isLegalTarget, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public bool IsConquestEligible
    {
        get => _isConquestEligible;
        set
        {
            if (SetProperty(ref _isConquestEligible, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    /// <summary>
    /// True during Beat 2 of AI Move Playback when the camera pans/zooms onto this target space
    /// to display a glowing, pulsating gold highlight ring around the AI's board change.
    /// </summary>
    public bool IsAiTargetHighlighted
    {
        get => _isAiTargetHighlighted;
        set => SetProperty(ref _isAiTargetHighlighted, value);
    }

    public string LegalActionHint
    {
        get => _legalActionHint;
        set
        {
            if (SetProperty(ref _legalActionHint, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    private string _multiRegionSurchargeNote = string.Empty;
    public string MultiRegionSurchargeNote
    {
        get => _multiRegionSurchargeNote;
        set
        {
            if (SetProperty(ref _multiRegionSurchargeNote, value))
                OnPropertyChanged(nameof(ToolTipText));
        }
    }

    public string StatusBadge
    {
        get => _statusBadge;
        set
        {
            if (SetProperty(ref _statusBadge, value))
                OnPropertyChanged(nameof(HasStatusBadge));
        }
    }

    public bool HasStatusBadge => !string.IsNullOrEmpty(_statusBadge);

    public string ToolTipText
    {
        get
        {
            if (GeneralRecordsValue.HasValue)
            {
                if (TrackMarkers.Count == 0)
                    return $"{Name} (General Records Track)";
                return $"{Name} (General Records Track)\nMarkers: {string.Join(", ", TrackMarkers.Select(m => m.Label))}";
            }

            if (PeaceTurnNumber.HasValue || !string.IsNullOrEmpty(WarTurnCode))
            {
                return TrackMarkers.Count > 0
                    ? $"{Name} (Turn Track)\nActive: {TrackMarkers[0].Label}"
                    : $"{Name} (Turn Track)";
            }

            if (IsInitiativeBox)
            {
                return TrackMarkers.Count > 0
                    ? $"Initiative Box\n{TrackMarkers[0].Label}"
                    : "Initiative Box";
            }

            if (IsNavyBox)
            {
                int brSq = TrackMarkers.Count(m => m.Label.StartsWith("Britain"));
                int frSq = TrackMarkers.Count(m => m.Label.StartsWith("France"));
                var navyHint = IsLegalTarget && !string.IsNullOrEmpty(LegalActionHint)
                    ? $"\nClick: {LegalActionHint}"
                    : "";
                return $"Navy Box\nBritain: {brSq} Squadron(s) | France: {frSq} Squadron(s){navyHint}";
            }

            if (IsAwardBox)
            {
                string prettyRegion = Region.Replace('_', ' ');
                string topLine = HasTopAwardImage
                    ? $"Top: {TopAwardToolTip.Replace("\n", " — ")}"
                    : ShowEmptyTopAwardSlot
                        ? "Top: Empty (Scored & Removed)"
                        : "Top: Empty";
                string botLine = HasBottomAwardImage
                    ? $"Bottom: {BottomAwardToolTip.Replace("\n", " — ")}"
                    : "Bottom: Empty";
                return $"{Name} ({prettyRegion})\n{topLine}\n{botLine}";
            }

            if (AdvantageIndex.HasValue)
            {
                string prettyRegion = Region.Replace('_', ' ');
                string statusLine = IsAdvantageFaceUp && !IsNeutral
                    ? (IsExhausted
                        ? $"Status: Held by {Alignment} \u2013 Exhausted Until Reset Phase"
                        : IsAdvantageAcquiredThisTurn
                            ? $"Status: Held by {Alignment} \u2013 Acquired this Action Round (available next AR)"
                            : $"Status: Held by {Alignment} (see Advantage Tray)")
                    : IsExhausted
                        ? "Status: On Board \u2013 Exhausted Until Reset Phase"
                        : "Status: Available on Board (Flag linked spaces to claim)";
                return string.IsNullOrWhiteSpace(AdvantageRulesText)
                    ? $"{Name} (Advantage \u2022 {prettyRegion})\n{statusLine}"
                    : $"{Name} (Advantage \u2022 {prettyRegion})\n{AdvantageRulesText}\n{statusLine}";
            }

            var costStr = ControlCost.HasValue ? $" | Cost: {ControlCost.Value}" : "";
            var commStr = !string.IsNullOrEmpty(Commodity) ? $" | {Commodity}" : "";
            var sqStr = HasSquadron ? $" | Squadron: {SquadronOwner}" : "";
            string conflictDetail = string.Empty;
            if (IsConflicted)
            {
                bool isPlusOne = Helpers.AssetImageLoader.IsPlusOneConflictSource(ConflictSource);
                string rmCost = isPlusOne ? "3 MP / 2 MP if protected" : "2 MP / 1 MP if protected";
                string srcTag = string.Empty;
                if (!string.IsNullOrWhiteSpace(ConflictSource) &&
                    ConflictSource.StartsWith("Markers_Conflict_", StringComparison.OrdinalIgnoreCase))
                {
                    srcTag = ConflictSource["Markers_Conflict_".Length..].Replace(".png", "", StringComparison.OrdinalIgnoreCase).Trim();
                }
                else if (isPlusOne)
                {
                    srcTag = "+1 MP";
                }
                conflictDetail = !string.IsNullOrEmpty(srcTag)
                    ? $" | CONFLICTED ({srcTag}, remove: {rmCost})"
                    : $" | CONFLICTED (remove: {rmCost})";
            }
            var cfStr = conflictDetail;
            var dmgStr = IsFortDamaged ? " | DAMAGED" : "";
            var exStr = IsExhausted ? " | Exhausted" : "";
            var hintStr = IsLegalTarget && !string.IsNullOrEmpty(LegalActionHint)
                ? $"\nClick: {LegalActionHint}"
                : "";
            var mrStr = !string.IsNullOrEmpty(MultiRegionSurchargeNote) && !hintStr.Contains("Rule 5.3.4", StringComparison.OrdinalIgnoreCase)
                ? $"\n{MultiRegionSurchargeNote}"
                : "";
            if (IsTerritory)
            {
                return $"{Name} (Territory)\nControl: {Alignment}{cfStr}{exStr}\nRule 7.2.1: Conquered via War Conquest Points (1 CP unflagged / 2 CP enemy) or Events{hintStr}{mrStr}";
            }
            if (IsFort)
            {
                int printed = ControlCost ?? 3;
                int friendlyRepair = Math.Max(1, printed - 1);
                int captureRepair = printed + 1;
                var buildStr = $" | Build: {printed} MP • Friendly Repair: {friendlyRepair} MP • Capture Damaged: {captureRepair} MP";
                var ruleHint = !IsLegalTarget && IsNeutral
                    ? "\nRule 5.6.3: Requires connected Market, Naval space, or Territory controlled at start of Action Round"
                    : !IsLegalTarget && !IsNeutral && !IsFortDamaged
                        ? "\nRule 5.6.3: Undamaged opposing Forts cannot be taken during a Peace Turn"
                        : !IsLegalTarget && !IsNeutral && IsFortDamaged
                            ? $"\nRule 5.6.4: Friendly repair costs {friendlyRepair} MP; opposing capture-repair costs {captureRepair} MP (requires connected Squadron/Market)"
                            : "";
                return $"{Name} (Fort){buildStr}\nControl: {Alignment}{cfStr}{dmgStr}{exStr}{ruleHint}{hintStr}{mrStr}";
            }
            if (string.Equals(Category, "Naval", StringComparison.OrdinalIgnoreCase))
            {
                string sqStatus = HasSquadron ? $"Squadron: {SquadronOwner}" : "Squadron: Empty";
                string navalCostRule = "Rule 5.6.6: Empty 1 MP • Displace Enemy: 3 MP (From Navy Box) / 2 MP (Relocate On-Map)";
                return $"{Name} (Naval)\n{sqStatus}{cfStr}{exStr}\n{navalCostRule}{hintStr}{mrStr}";
            }
            return $"{Name} ({Category}){costStr}{commStr}\nControl: {Alignment}{sqStr}{cfStr}{dmgStr}{exStr}{hintStr}{mrStr}";
        }
    }

    public ICommand? ClickCommand { get; init; }
}

using System.Collections.Generic;
using System.Windows.Input;
using Avalonia;
using Avalonia.Media.Imaging;

namespace ImperialStruggle.UI.ViewModels;

public sealed class BoardSpaceViewModel : ViewModelBase
{
    private string _alignment = "Neutral";
    private bool _isExhausted;
    private bool _isFortDamaged;
    private int _conflictMarkers;
    private string? _squadronOwner;
    private bool _isLegalTarget;
    private string _legalActionHint = string.Empty;
    private string _statusBadge = string.Empty;

    private Bitmap? _controlFlagImage;
    private Bitmap? _fortImage;
    private Bitmap? _squadronImage;
    private Bitmap? _advantageImage;
    private Bitmap? _conflictImage;

    public string Id { get; init; } = string.Empty;
    public int? SpaceIndex { get; init; }
    public int? AdvantageIndex { get; init; }
    public bool IsNavyBox { get; init; }
    public bool IsAwardBox { get; init; }

    public string Name { get; init; } = string.Empty;
    public string Region { get; init; } = string.Empty;
    public string Category { get; init; } = string.Empty;
    public string SubCategory { get; init; } = string.Empty;
    public string Shape { get; init; } = "Square";
    public int? ControlCost { get; init; }
    public string? Commodity { get; init; }
    public string? AdvantageActiveImageFile { get; init; }
    public string? AdvantageExhaustedImageFile { get; init; }

    public double Left { get; init; }
    public double Top { get; init; }
    public double Width { get; init; }
    public double Height { get; init; }

    /// <summary>Local polygon coordinates (relative to Left/Top) for Diamond, Hexagon, Pentagon, Triangle hitboxes.</summary>
    public IList<Point> PolygonPoints { get; init; } = new List<Point>();

    public bool IsCircle => Shape == "Circle";
    public bool IsPolygon => Shape is "Diamond" or "Hexagon" or "Pentagon" or "Triangle";
    public bool IsRectangle => !IsCircle && !IsPolygon;
    public bool IsTrack => Category == "Track";
    public bool IsFort => Category == "Fort";

    // --- Real Vassal Artwork Counter Overlays (null-safe fallback for Design Mode / missing files) ---

    public Bitmap? ControlFlagImage
    {
        get => _controlFlagImage;
        set
        {
            if (SetProperty(ref _controlFlagImage, value))
                OnPropertyChanged(nameof(HasControlFlagImage));
        }
    }
    public bool HasControlFlagImage => _controlFlagImage is not null;

    public Bitmap? FortImage
    {
        get => _fortImage;
        set
        {
            if (SetProperty(ref _fortImage, value))
                OnPropertyChanged(nameof(HasFortImage));
        }
    }
    public bool HasFortImage => _fortImage is not null;

    public Bitmap? SquadronImage
    {
        get => _squadronImage;
        set
        {
            if (SetProperty(ref _squadronImage, value))
                OnPropertyChanged(nameof(HasSquadronImage));
        }
    }
    public bool HasSquadronImage => _squadronImage is not null;

    public Bitmap? AdvantageImage
    {
        get => _advantageImage;
        set
        {
            if (SetProperty(ref _advantageImage, value))
                OnPropertyChanged(nameof(HasAdvantageImage));
        }
    }
    public bool HasAdvantageImage => _advantageImage is not null;

    public Bitmap? ConflictImage
    {
        get => _conflictImage;
        set
        {
            if (SetProperty(ref _conflictImage, value))
                OnPropertyChanged(nameof(HasConflictImage));
        }
    }
    public bool HasConflictImage => _conflictImage is not null;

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
                OnPropertyChanged(nameof(IsNeutral));
                OnPropertyChanged(nameof(ToolTipText));
            }
        }
    }

    public bool IsBritain => _alignment == "Britain";
    public bool IsFrance => _alignment == "France";
    public bool IsSpain => _alignment == "Spain";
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
                OnPropertyChanged(nameof(ToolTipText));
            }
        }
    }

    public bool HasConflict => _conflictMarkers > 0;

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

    public string LegalActionHint
    {
        get => _legalActionHint;
        set
        {
            if (SetProperty(ref _legalActionHint, value))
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
            var costStr = ControlCost.HasValue ? $" | Cost: {ControlCost.Value}" : "";
            var commStr = !string.IsNullOrEmpty(Commodity) ? $" | {Commodity}" : "";
            var sqStr = HasSquadron ? $" | Squadron: {SquadronOwner}" : "";
            var cfStr = HasConflict ? $" | Conflict: {ConflictMarkers}" : "";
            var dmgStr = IsFortDamaged ? " | DAMAGED" : "";
            var exStr = IsExhausted ? " | Exhausted" : "";
            var hintStr = IsLegalTarget && !string.IsNullOrEmpty(LegalActionHint)
                ? $"\nClick: {LegalActionHint}"
                : "";
            return $"{Name} ({Category}){costStr}{commStr}\nControl: {Alignment}{sqStr}{cfStr}{dmgStr}{exStr}{hintStr}";
        }
    }

    public ICommand? ClickCommand { get; init; }
}

using System.Windows.Input;
using Avalonia.Media.Imaging;

namespace ImperialStruggle.UI.ViewModels;

public sealed class CardViewModel : ViewModelBase
{
    private bool _isPlayable;
    private bool _requiresTp;
    private string _zone = string.Empty;
    private Bitmap? _cardImage;

    public int Index { get; init; }
    public string Id { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string CardType { get; init; } = "Event"; // "Event" or "Ministry"
    public string Era { get; init; } = "Succession";
    public string Faction { get; init; } = "Neutral";
    public string TileMatchIcon { get; init; } = string.Empty;
    public string BonusCondition { get; init; } = string.Empty;
    public string KeywordsText { get; init; } = string.Empty;
    public string RulesText { get; init; } = string.Empty;
    public string ImageFile { get; init; } = string.Empty;

    public Bitmap? CardImage
    {
        get => _cardImage;
        set
        {
            if (SetProperty(ref _cardImage, value))
            {
                OnPropertyChanged(nameof(HasCardImage));
                OnPropertyChanged(nameof(ShowFallbackText));
            }
        }
    }

    public bool HasCardImage => _cardImage is not null;
    public bool ShowFallbackText => _cardImage is null;

    public bool HasTileIcon => !string.IsNullOrEmpty(TileMatchIcon);
    public bool HasBonus => !string.IsNullOrEmpty(BonusCondition);
    public bool HasKeywords => !string.IsNullOrEmpty(KeywordsText);
    public bool IsEvent => CardType == "Event";
    public bool IsMinistry => CardType == "Ministry";

    public bool IsSuccession => Era == "Succession";
    public bool IsEmpire => Era == "Empire";
    public bool IsRevolution => Era == "Revolution";

    public string Zone
    {
        get => _zone;
        set => SetProperty(ref _zone, value);
    }

    public bool IsPlayable
    {
        get => _isPlayable;
        set => SetProperty(ref _isPlayable, value);
    }

    public bool RequiresTp
    {
        get => _requiresTp;
        set
        {
            if (SetProperty(ref _requiresTp, value))
                OnPropertyChanged(nameof(PlayBadgeText));
        }
    }

    public string PlayBadgeText => RequiresTp ? "PLAY (1 TP)" : "PLAY EVENT";

    public ICommand? PlayCommand { get; init; }
}

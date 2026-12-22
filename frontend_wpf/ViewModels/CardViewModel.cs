using System.Windows.Input;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.ViewModels;

public sealed class CardViewModel : ViewModelBase
{
    private bool _isPlayable;
    private bool _isDiscardable;
    private bool _requiresTp;
    private bool _isFirstInHand;
    private bool _hasMinistryBonusMatch;
    private string _ministryBonusMatchLabel = string.Empty;
    private string _ministryBonusMatchToolTip = string.Empty;
    private bool _hasMinistryEventOverride;
    private string _ministryEventOverrideLabel = string.Empty;
    private string _ministryEventOverrideToolTip = string.Empty;
    private bool _isRevealed;
    private bool _isSelectedInModal;
    private bool _canActivateMinistryAbility;
    private bool _isMinistryAbilityUsedThisTurn;
    private string _ministryAbilityButtonText = string.Empty;
    private string _ministryAbilityToolTip = string.Empty;
    private bool _isSecondaryMinistryAbilityReady;
    private string _secondaryMinistryAbilityLabel = string.Empty;
    private string _secondaryMinistryAbilityToolTip = string.Empty;
    private string _zone = string.Empty;
    private BitmapImage? _cardImage;
    private BitmapImage? _cardBackImage;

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

    public bool IsOpponentCard { get; init; }
    public bool IsEmptySlot { get; init; }
    public bool IsOccupiedSlot => !IsEmptySlot;
    public int MinistrySlotIndex { get; init; } = -1;
    public bool HasActiveMinistryAbility { get; init; }
    public bool ShowMinistryAbilityButton => !IsEmptySlot && !IsOpponentCard && HasActiveMinistryAbility;
    public bool HasSecondaryMinistryAbility { get; init; }
    public bool ShowSecondaryMinistryAbility => !IsEmptySlot && !IsOpponentCard && HasSecondaryMinistryAbility;
    public string HandSynergyLabel { get; init; } = string.Empty;
    public string HandSynergyToolTip { get; init; } = string.Empty;
    public bool HasHandSynergy => !string.IsNullOrWhiteSpace(HandSynergyLabel);

    public bool IsSecondaryMinistryAbilityReady
    {
        get => _isSecondaryMinistryAbilityReady;
        set => SetProperty(ref _isSecondaryMinistryAbilityReady, value);
    }

    public string SecondaryMinistryAbilityLabel
    {
        get => _secondaryMinistryAbilityLabel;
        set => SetProperty(ref _secondaryMinistryAbilityLabel, value);
    }

    public string SecondaryMinistryAbilityToolTip
    {
        get => _secondaryMinistryAbilityToolTip;
        set => SetProperty(ref _secondaryMinistryAbilityToolTip, value);
    }

    public bool CanActivateMinistryAbility
    {
        get => _canActivateMinistryAbility;
        set => SetProperty(ref _canActivateMinistryAbility, value);
    }

    public bool IsMinistryAbilityUsedThisTurn
    {
        get => _isMinistryAbilityUsedThisTurn;
        set => SetProperty(ref _isMinistryAbilityUsedThisTurn, value);
    }

    public string MinistryAbilityButtonText
    {
        get => _ministryAbilityButtonText;
        set => SetProperty(ref _ministryAbilityButtonText, value);
    }

    public string MinistryAbilityToolTip
    {
        get => _ministryAbilityToolTip;
        set => SetProperty(ref _ministryAbilityToolTip, value);
    }

    public BitmapImage? CardImage
    {
        get => _cardImage;
        set
        {
            if (SetProperty(ref _cardImage, value))
            {
                OnPropertyChanged(nameof(HasCardImage));
                OnPropertyChanged(nameof(DisplayImage));
                OnPropertyChanged(nameof(HasDisplayImage));
                OnPropertyChanged(nameof(ShowFallbackText));
            }
        }
    }

    public BitmapImage? CardBackImage
    {
        get => _cardBackImage;
        set
        {
            if (SetProperty(ref _cardBackImage, value))
            {
                OnPropertyChanged(nameof(DisplayImage));
                OnPropertyChanged(nameof(HasDisplayImage));
                OnPropertyChanged(nameof(ShowFallbackText));
            }
        }
    }

    public bool HasCardImage => _cardImage is not null;

    /// <summary>True when this is an opponent's active Ministry card that has not yet been revealed.</summary>
    public bool IsFaceDownToViewer => IsOpponentCard && !_isRevealed && !IsEmptySlot;

    /// <summary>Artwork displayed for this card (Card_Back.png for opponent unrevealed Ministries).</summary>
    public BitmapImage? DisplayImage => IsFaceDownToViewer ? _cardBackImage : _cardImage;
    public bool HasDisplayImage => !IsEmptySlot && DisplayImage is not null;
    public bool ShowFallbackText => !IsEmptySlot && DisplayImage is null;

    public bool IsRevealed
    {
        get => _isRevealed;
        set
        {
            if (SetProperty(ref _isRevealed, value))
            {
                OnPropertyChanged(nameof(IsHidden));
                OnPropertyChanged(nameof(IsFaceDownToViewer));
                OnPropertyChanged(nameof(DisplayImage));
                OnPropertyChanged(nameof(HasDisplayImage));
                OnPropertyChanged(nameof(ShowFallbackText));
                OnPropertyChanged(nameof(RevealBadgeText));
                OnPropertyChanged(nameof(CanHoverZoom));
                OnPropertyChanged(nameof(HoverToolTip));
            }
        }
    }

    public bool IsHidden => !_isRevealed && !IsEmptySlot;
    public string RevealBadgeText => _isRevealed ? "REVEALED" : "HIDDEN";
    public bool CanHoverZoom => !IsEmptySlot && !IsFaceDownToViewer;

    public string HoverToolTip
    {
        get
        {
            if (IsEmptySlot)
                return "Ministry Slot (unassigned)";
            if (IsFaceDownToViewer)
                return "Opponent Ministry Card (Hidden until activated)";
            if (IsMinistry)
            {
                string stateStr = _isRevealed ? "REVEALED — Face-up in play" : "HIDDEN — Face-down to opponent until activated";
                return $"{Title} ({Era} • {KeywordsText})\n[{stateStr}]\n{RulesText}";
            }
            return RulesText;
        }
    }

    public bool IsSelectedInModal
    {
        get => _isSelectedInModal;
        set => SetProperty(ref _isSelectedInModal, value);
    }

    public bool HasTileIcon => !string.IsNullOrEmpty(TileMatchIcon);
    public bool HasBonus => !string.IsNullOrEmpty(BonusCondition);
    public bool HasKeywords => !string.IsNullOrEmpty(KeywordsText);
    public bool IsEvent => CardType == "Event";
    public bool IsMinistry => CardType == "Ministry";

    public bool IsSuccession => Era == "Succession";
    public bool IsEmpire => Era == "Empire";
    public bool IsRevolution => Era == "Revolution";

    public bool IsFirstInHand
    {
        get => _isFirstInHand;
        set => SetProperty(ref _isFirstInHand, value);
    }

    public string Zone
    {
        get => _zone;
        set => SetProperty(ref _zone, value);
    }

    public bool IsPlayable
    {
        get => _isPlayable;
        set
        {
            if (SetProperty(ref _isPlayable, value))
                OnPropertyChanged(nameof(ShowCardActionButton));
        }
    }

    public bool IsDiscardable
    {
        get => _isDiscardable;
        set
        {
            if (SetProperty(ref _isDiscardable, value))
            {
                OnPropertyChanged(nameof(ShowCardActionButton));
                OnPropertyChanged(nameof(PlayBadgeText));
                OnPropertyChanged(nameof(EventToolTip));
            }
        }
    }

    public bool ShowCardActionButton => _isPlayable || _isDiscardable;

    public bool RequiresTp
    {
        get => _requiresTp;
        set
        {
            if (SetProperty(ref _requiresTp, value))
                OnPropertyChanged(nameof(PlayBadgeText));
        }
    }

    public bool HasMinistryBonusMatch
    {
        get => _hasMinistryBonusMatch;
        set
        {
            if (SetProperty(ref _hasMinistryBonusMatch, value))
                OnPropertyChanged(nameof(EventToolTip));
        }
    }

    public string MinistryBonusMatchLabel
    {
        get => _ministryBonusMatchLabel;
        set => SetProperty(ref _ministryBonusMatchLabel, value);
    }

    public string MinistryBonusMatchToolTip
    {
        get => _ministryBonusMatchToolTip;
        set
        {
            if (SetProperty(ref _ministryBonusMatchToolTip, value))
                OnPropertyChanged(nameof(EventToolTip));
        }
    }

    public bool HasMinistryEventOverride
    {
        get => _hasMinistryEventOverride;
        set
        {
            if (SetProperty(ref _hasMinistryEventOverride, value))
                OnPropertyChanged(nameof(EventToolTip));
        }
    }

    public string MinistryEventOverrideLabel
    {
        get => _ministryEventOverrideLabel;
        set => SetProperty(ref _ministryEventOverrideLabel, value);
    }

    public string MinistryEventOverrideToolTip
    {
        get => _ministryEventOverrideToolTip;
        set
        {
            if (SetProperty(ref _ministryEventOverrideToolTip, value))
                OnPropertyChanged(nameof(EventToolTip));
        }
    }

    public string EventToolTip
    {
        get
        {
            var lines = new System.Collections.Generic.List<string>();
            if (_isDiscardable)
                lines.Add("Section 4.1.2 — Hand exceeds 3 Event Cards: click '✕ DISCARD' on this card to discard it to the Discard Pile.");
            if (!string.IsNullOrWhiteSpace(_ministryBonusMatchToolTip))
                lines.Add(_ministryBonusMatchToolTip);
            if (!string.IsNullOrWhiteSpace(_ministryEventOverrideToolTip))
                lines.Add(_ministryEventOverrideToolTip);
            if (!string.IsNullOrWhiteSpace(RulesText))
                lines.Add(RulesText);
            return string.Join("\n\n", lines);
        }
    }

    public string PlayBadgeText => _isDiscardable
        ? "✕ DISCARD"
        : (RequiresTp ? "PLAY (1 TP)" : "PLAY EVENT");

    public ICommand? PlayCommand { get; init; }
    public ICommand? ToggleSelectCommand { get; init; }
    public ICommand? ActivateMinistryCommand { get; init; }
}

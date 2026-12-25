using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using ImperialStruggle.UI.Interop;
using ImperialStruggle.WPF.Helpers;
using ImperialStruggle.WPF.Models;

namespace ImperialStruggle.WPF.ViewModels;

public sealed class MainWindowViewModel : ViewModelBase, IDisposable
{
    private static readonly JsonSerializerOptions JsonOpts = new()
    {
        PropertyNameCaseInsensitive = true
    };

    // Frozen dark desaturated faction-tint palettes (Britain = deep crimson, France = Bourbon navy)
    private static SolidColorBrush CreateFrozenBrush(byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromRgb(r, g, b));
        brush.Freeze();
        return brush;
    }

    private static readonly SolidColorBrush BritainPaneBgBrush = CreateFrozenBrush(0x2B, 0x14, 0x18);
    private static readonly SolidColorBrush BritainSectionBgBrush = CreateFrozenBrush(0x34, 0x18, 0x1E);
    private static readonly SolidColorBrush BritainSectionBorderBrush = CreateFrozenBrush(0x63, 0x30, 0x3B);
    private static readonly SolidColorBrush BritainInnerWellBrush = CreateFrozenBrush(0x22, 0x0F, 0x13);
    private static readonly SolidColorBrush BritainFooterBgBrush = CreateFrozenBrush(0x2F, 0x15, 0x1B);
    private static readonly SolidColorBrush BritainEmptySlotBgBrush = CreateFrozenBrush(0x19, 0x0A, 0x0D);
    private static readonly SolidColorBrush BritainEmptySlotBorderBrush = CreateFrozenBrush(0x47, 0x21, 0x2A);
    private static readonly SolidColorBrush BritainReadySlotBgBrush = CreateFrozenBrush(0x2B, 0x12, 0x17);
    private static readonly SolidColorBrush BritainHoverSlotBgBrush = CreateFrozenBrush(0x47, 0x1A, 0x23);
    private static readonly SolidColorBrush BritainNationalBtnBgBrush = CreateFrozenBrush(0x6B, 0x1D, 0x26);
    private static readonly SolidColorBrush BritainNationalBtnHoverBrush = CreateFrozenBrush(0x85, 0x24, 0x30);
    private static readonly SolidColorBrush BritainNationalBtnPressedBrush = CreateFrozenBrush(0x52, 0x15, 0x1D);
    private static readonly SolidColorBrush BritainNationalBtnDisabledBgBrush = CreateFrozenBrush(0x2A, 0x11, 0x15);
    private static readonly SolidColorBrush BritainNationalBtnDisabledBorderBrush = CreateFrozenBrush(0x54, 0x2B, 0x33);

    private static readonly SolidColorBrush FrancePaneBgBrush = CreateFrozenBrush(0x13, 0x1E, 0x30);
    private static readonly SolidColorBrush FranceSectionBgBrush = CreateFrozenBrush(0x18, 0x26, 0x3C);
    private static readonly SolidColorBrush FranceSectionBorderBrush = CreateFrozenBrush(0x31, 0x4B, 0x73);
    private static readonly SolidColorBrush FranceInnerWellBrush = CreateFrozenBrush(0x0F, 0x18, 0x26);
    private static readonly SolidColorBrush FranceFooterBgBrush = CreateFrozenBrush(0x15, 0x21, 0x35);
    private static readonly SolidColorBrush FranceEmptySlotBgBrush = CreateFrozenBrush(0x0B, 0x12, 0x1F);
    private static readonly SolidColorBrush FranceEmptySlotBorderBrush = CreateFrozenBrush(0x22, 0x36, 0x54);
    private static readonly SolidColorBrush FranceReadySlotBgBrush = CreateFrozenBrush(0x12, 0x1E, 0x33);
    private static readonly SolidColorBrush FranceHoverSlotBgBrush = CreateFrozenBrush(0x1B, 0x2E, 0x4E);
    private static readonly SolidColorBrush FranceNationalBtnBgBrush = CreateFrozenBrush(0x1B, 0x3B, 0x6F);
    private static readonly SolidColorBrush FranceNationalBtnHoverBrush = CreateFrozenBrush(0x24, 0x4D, 0x8F);
    private static readonly SolidColorBrush FranceNationalBtnPressedBrush = CreateFrozenBrush(0x13, 0x2B, 0x52);
    private static readonly SolidColorBrush FranceNationalBtnDisabledBgBrush = CreateFrozenBrush(0x10, 0x1A, 0x2B);
    private static readonly SolidColorBrush FranceNationalBtnDisabledBorderBrush = CreateFrozenBrush(0x2A, 0x40, 0x63);

    private static bool IsInDesignMode => DesignerProperties.GetIsInDesignMode(new DependencyObject());

    private readonly string _dataDir;
    private readonly StaticGameCatalog? _catalog;
    private RustEngineBridge? _bridge;
    private UiStateSnapshotDto _snapshot = new();
    private readonly Dictionary<int, List<ActionDto>> _legalSpaceActions = new();
    private readonly Dictionary<int, ActionDto> _legalAdvantageActions = new();
    private readonly List<Point> _globalDemandSlotCenters = new()
    {
        new Point(2391.0, 228.0),
        new Point(2546.0, 228.0),
        new Point(2702.0, 228.0)
    };
    private const double GlobalDemandTileSize = 120.0;

    private string _selectedHumanFaction = "Britain";
    private string _selectedDifficulty = "Normal";
    private string _selectedAiSpeed = "Normal";
    private bool _isAiThinking;
    private bool _isAdvancingEngine;
    private int _sessionGeneration;
    private CancellationTokenSource? _beatAdvanceCts;
    private bool _isAiNarrationVisible;
    private string _aiNarrationFaction = "France";
    private string _aiNarrationText = string.Empty;
    private bool _isAiSpotlightVisible;
    private string _aiSpotlightTitle = string.Empty;
    private string _aiSpotlightSubtitle = string.Empty;
    private BitmapImage? _aiSpotlightImage;
    private string _statusBanner = "Ready. Choose your faction and click New Game.";

    private int _vp = 15;
    private int _turn = 1;
    private string _era = "Succession";
    private string _phase = "TurnSetup";
    private string _initiative = "France";
    private string _activePlayer = "France";
    private int _actionRound;
    private string? _winner;
    private string? _pendingWar;

    private int _dipAp;
    private int _milAp;
    private int _econAp;
    private bool _hasActiveApPools;
    private string _majorApBadgeText = string.Empty;
    private string _minorApBadgeText = string.Empty;
    private bool _isMinorApUsed;
    private bool _hasBonusAp;
    private string _bonusApBadgeText = string.Empty;
    private string _dipApRoleLabel = string.Empty;
    private string _econApRoleLabel = string.Empty;
    private string _milApRoleLabel = string.Empty;
    private string _globalDemandText = "-";
    private int _drawDeckCount;
    private int _discardPileCount;
    private int _removedPileCount;
    private int _opponentHandCount;
    private string _lastPlayedEventHeader = "LAST PLAYED EVENT";
    private string _lastPlayedEventSummary = "None yet";
    private string? _lastPlayedEventImageFile;
    private bool _hasAutosave;
    private string _resumeAutosaveToolTip = "Resume the latest rolling autosave";
    private bool _isAiEventPreviewVisible;
    private string _aiEventPreviewTitle = string.Empty;
    private string _aiEventPreviewFaction = string.Empty;
    private string _aiEventPreviewFactionBadge = string.Empty;
    private string _aiEventPreviewHalfText = string.Empty;
    private BitmapImage? _aiEventPreviewImage;
    private CancellationTokenSource? _aiEventPreviewCts;

    private int _brTp, _brDebt, _brDebtLimit = 6, _brNavyBox = 2, _brBonusWarTiles;
    private int _frTp, _frDebt, _frDebtLimit = 6, _frNavyBox = 1, _frBonusWarTiles;
    private bool _isDebtDipEligible;
    private bool _isDebtEconEligible;
    private bool _isDebtMilEligible;
    private bool _isTpDipEligible;
    private bool _isTpEconEligible;
    private bool _isTpMilEligible;
    private string _takeDebtDipToolTip = "Take +1 Debt -> +1 Diplomacy AP (Rule 6.1)";
    private string _takeDebtEconToolTip = "Take +1 Debt -> +1 Economic AP (Rule 6.1)";
    private string _takeDebtMilToolTip = "Take +1 Debt -> +1 Military AP (Rule 6.1)";
    private string? _activeMajorApType;
    private string? _activeMinorApType;
    private string _takeDebtMajorButtonText = "Debt: +1 Major";
    private string _takeDebtMinorButtonText = "Debt: +1 Minor";
    private string _takeDebtMajorToolTip = "Rule 6.1 / 6.3: Draft an Investment Tile to take +1 Debt for +1 Major AP";
    private string _takeDebtMinorToolTip = "Rule 6.1 / 6.3: Draft an Investment Tile to take +1 Debt for +1 Minor AP";
    private string _spendTpDipToolTip = "Rule 9.1: Spend 1 TP -> +1 Diplomacy AP";
    private string _spendTpEconToolTip = "Rule 9.1: Spend 1 TP -> +1 Economic AP";
    private string _spendTpMilToolTip = "Rule 9.1: Spend 1 TP -> +1 Military AP";
    private string _buildSquadronToolTip = "Construct a new Squadron into Navy Box (Base 4 MP; 2 MP with Halley/Anson/M-11; -2 MP with EV_04)";

    private bool _isPileModalOpen;
    private string _pileModalTitle = string.Empty;
    private bool _isWarTileModalOpen;
    private string _warTileModalTitle = string.Empty;
    private string _warTileModalSubtitle = string.Empty;
    private bool _isBasicWarTileSetupOpen;
    private string _basicWarSetupTitle = "BASIC WAR TILE SETUP";
    private string _basicWarSetupSubtitle = string.Empty;
    private string _basicWarSetupProgressText = string.Empty;
    private bool _basicWarSetupIsComplete;
    private bool _isBonusWarTilePlacementOpen;
    private bool _isOpponentWarTileRemovalOpen;
    private string _opponentWarTileRemovalTitle = string.Empty;
    private string _opponentWarTileRemovalPrompt = string.Empty;
    private bool _isBonusWarTilePicked = true;
    private string _pendingBonusWarTileTitle = "PLACE BONUS WAR TILE";
    private string _pendingBonusWarTileSubtitle = "Choose a regional conflict (max 2 Bonus War Tiles per theater)";
    private string _pendingBonusWarTileName = string.Empty;
    private string _pendingBonusWarTileStrengthText = "+1";
    private string _pendingBonusWarTileEffectText = string.Empty;
    private BitmapImage? _pendingBonusWarTileImage;
    private bool _isBumpStepActive;
    private string _bumpSourceTheaterName = string.Empty;
    private int? _selectedBumpSourceTheaterIdx;
    private int? _selectedBumpTileIdx;
    private int? _selectedBumpRelocateTheaterIdx;
    private bool _hasActiveWarResolution;
    private bool _isWarModalMinimized;
    private string _warResTitle = string.Empty;
    private string _warResVpSummary = string.Empty;
    private string _warResPhaseStatus = string.Empty;
    private bool _isWarConquestActive;
    private string _warConquestHeader = string.Empty;
    private bool _isWarCasualtyChoiceActive;
    private string _warCasualtyHeader = string.Empty;
    private string _warCasualtyPrompt = string.Empty;
    private bool _isWarAwiRewardActive;
    private string _warAwiRewardHeader = string.Empty;
    private string _warAwiRewardPrompt = string.Empty;
    private bool _isWarConquestRefusalActive;
    private string _warConquestRefusalHeader = string.Empty;
    private string _warConquestRefusalPrompt = string.Empty;
    private string _warConquestRefuseButtonText = "Refuse Conquest";
    private string _warConquestCedeButtonText = "Cede Territory";
    private bool _canAdvanceWarTheater;
    private string _advanceWarTheaterButtonText = "Continue to Next Theater";
    private bool _hasActiveScoringModal;
    private bool _isScoringModalMinimized;
    private bool _isScoringAuditExpanded;
    private bool _isMinistryModalMinimized;
    private string _scoringModalTitle = string.Empty;
    private string _scoringModalVpSummary = string.Empty;
    private string _scoringModalTrackSummary = string.Empty;
    private string _scoringPrestigeHeader = string.Empty;
    private string _scoringPrestigeOutcome = string.Empty;
    private string _scoringPrestigeBritainAuditText = string.Empty;
    private string _scoringPrestigeFranceAuditText = string.Empty;
    private string? _scoringPrestigeWinner;
    private string _scoringContinueButtonText = "Continue";
    private bool _isEventTargetModalOpen;
    private string _eventTargetModalTitle = string.Empty;
    private string _eventTargetModalSubtitle = string.Empty;
    private string _pendingWarAbbreviation = "WSS";
    private string _pendingWarFullName = "War of the Spanish Succession";
    private bool _hasPendingWarBox;
    private bool _isHandDrawerOpen = true;
    private bool _isHandPoppedOut;
    private bool _isAiApAuditOpen;
    private bool _isTheaterDetailOpen;
    private TheaterDetailViewModel? _selectedTheaterDetail;
    private bool _hasLiveScoringStatus;
    private string _liveScoringProjectedNetText = "Even";
    private int _liveScoringNetVpDelta;
    private string _livePrestigeLabel = "Prestige";
    private int _livePrestigeBritainCount;
    private int _livePrestigeFranceCount;
    private string _livePrestigeWinnerBadgeText = "Tie";
    private string? _livePrestigeWinner;
    private string _livePrestigeToolTip = string.Empty;
    private bool _showAllFactionsInApAudit;
    private int _requiredMinistrySelections = 2;
    private bool _isMinistryExchangeStep;
    private readonly List<(int SlotIdx, int CurrentMinistryIdx)> _exchangeableMinistrySlots = new();
    private BitmapImage? _boardMapImage;
    private BitmapImage? _cardBackImage;
    private BitmapImage? _lastPlayedEventImage;

    public MainWindowViewModel() : this(IsInDesignMode ? null : ResolveDataDir())
    {
    }

    public MainWindowViewModel(string? dataDir)
    {
        _dataDir = dataDir ?? string.Empty;

        FactionOptions = new[] { "Britain", "France" };
        DifficultyOptions = new[] { "Easy", "Normal", "Hard" };
        AiSpeedOptions = new[] { "Normal", "Fast", "Instant" };

        NewGameCommand = new AsyncRelayCommand(() => StartNewGameAsync());
        SaveGameCommand = new RelayCommand(SaveGameViaDialog, () => CanSaveGame);
        LoadGameCommand = new AsyncRelayCommand(LoadGameViaDialogAsync, () => CanLoadGame);
        ResumeAutosaveCommand = new AsyncRelayCommand(ResumeAutosaveAsync, () => CanResumeAutosave);
        ReturnToTitleScreenCommand = new RelayCommand(() => ReturnToTitleScreenRequested?.Invoke(), () => !_isAiThinking);
        EndActionRoundCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "EndActionRound" }), () => CanEndActionRound);
        SkipEventCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "SkipEvent" }), () => CanSkipEvent);
        ConstructSquadronCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "ConstructSquadron" }), () => CanConstructSquadron);
        BuyBonusWarTileCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "BuyBonusWarTile" }), () => CanBuyBonusWarTile);
        ReduceDebtCommand = new AsyncRelayCommand(ReduceDebtAsync, () => CanReduceDebt);
        TakeDebtCommand = new AsyncRelayCommand(() => TakeDebtForApAsync(null), () => CanTakeDebt);
        TakeDebtDipCommand = new AsyncRelayCommand(() => TakeDebtForApAsync("Diplomacy"), () => CanTakeDebtDip);
        TakeDebtEconCommand = new AsyncRelayCommand(() => TakeDebtForApAsync("Economic"), () => CanTakeDebtEcon);
        TakeDebtMilCommand = new AsyncRelayCommand(() => TakeDebtForApAsync("Military"), () => CanTakeDebtMil);
        TakeDebtMajorApCommand = new AsyncRelayCommand(() => TakeDebtForApAsync(_activeMajorApType), () => CanTakeDebtMajorAp);
        TakeDebtMinorApCommand = new AsyncRelayCommand(() => TakeDebtForApAsync(_activeMinorApType), () => CanTakeDebtMinorAp);
        SpendTpDipCommand = new AsyncRelayCommand(() => SpendTpForApAsync("Diplomacy"), () => CanSpendTpDip);
        SpendTpEconCommand = new AsyncRelayCommand(() => SpendTpForApAsync("Economic"), () => CanSpendTpEcon);
        SpendTpMilCommand = new AsyncRelayCommand(() => SpendTpForApAsync("Military"), () => CanSpendTpMil);

        OpenDiscardPileCommand = new RelayCommand(() => OpenPileModal("Event Discard Pile", DiscardPileCards));
        OpenRemovedPileCommand = new RelayCommand(() => OpenPileModal("Removed From Game", RemovedPileCards));
        ClosePileModalCommand = new RelayCommand(() => IsPileModalOpen = false);
        CloseWarTileModalCommand = new RelayCommand(() => IsWarTileModalOpen = false);
        ConfirmBasicWarTileSetupCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "ConfirmBasicWarSetup" }),
            () => IsBasicWarTileSetupOpen && BasicWarSetupIsComplete && !_isAiThinking);
        ConfirmBumpPlacementCommand = new AsyncRelayCommand(ConfirmBumpPlacementAsync, () => CanConfirmBumpPlacement);
        CancelBumpSelectionCommand = new RelayCommand(ClearBumpSelection);
        AdvanceWarTheaterCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "AdvanceWarTheater" }),
            () => CanAdvanceWarTheater && !_isAiThinking);
        FinishWarConquestCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "FinishWarConquest" }),
            () => IsWarConquestActive && !_isAiThinking);
        FinishWarAwiRewardCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "FinishAwiSpecialReward" }),
            () => IsWarAwiRewardActive && !_isAiThinking);
        RefuseWarConquestCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "RespondToConquestRefusal", Refuse = true }),
            () => IsWarConquestRefusalActive && !_isAiThinking);
        CedeWarConquestCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "RespondToConquestRefusal", Refuse = false }),
            () => IsWarConquestRefusalActive && !_isAiThinking);
        ToggleWarModalMinimizedCommand = new RelayCommand(() => IsWarModalMinimized = !IsWarModalMinimized);
        ConfirmScoringCommand = new AsyncRelayCommand(
            () => ExecuteHumanActionAsync(new ActionDto { Type = "ResolveScoring" }),
            () => HasActiveScoringModal && !_isAiThinking);
        ToggleScoringModalMinimizedCommand = new RelayCommand(() => IsScoringModalMinimized = !IsScoringModalMinimized);
        ToggleScoringAuditCommand = new RelayCommand(() => IsScoringAuditExpanded = !IsScoringAuditExpanded);
        ToggleMinistryModalMinimizedCommand = new RelayCommand(() => IsMinistryModalMinimized = !IsMinistryModalMinimized);
        CloseEventTargetModalCommand = new RelayCommand(() => IsEventTargetModalOpen = false);
        ToggleHandDrawerCommand = new RelayCommand(() => IsHandDrawerOpen = !IsHandDrawerOpen);
        ToggleHandPopoutCommand = new RelayCommand(() => IsHandPoppedOut = !IsHandPoppedOut);
        ToggleAiApAuditCommand = new RelayCommand(() => IsAiApAuditOpen = !IsAiApAuditOpen);
        CloseTheaterDetailCommand = new RelayCommand(() => IsTheaterDetailOpen = false);
        AdvanceAiPlaybackBeatCommand = new RelayCommand(AdvanceAiPlaybackBeat);
        ConfirmMinistrySelectionCommand = new AsyncRelayCommand(ConfirmMinistrySelectionAsync, () => CanConfirmMinistrySelection);

        BoardMapImage = AssetImageLoader.TryLoad("Assets/board_map.png");

        // In Blend for Visual Studio / XAML Designer (or if data JSONs are unavailable), populate
        // lightweight in-memory mock data and never touch disk or Rust FFI.
        if (IsInDesignMode || string.IsNullOrEmpty(_dataDir) || !File.Exists(Path.Combine(_dataDir, "spaces.json")))
        {
            LoadDesignTimeSampleData();
            return;
        }

        _catalog = StaticGameCatalog.Load(_dataDir);
        CardBackImage = AssetImageLoader.TryLoad(_catalog.Cards.CardBackImage ?? "Assets/Cards/Card_Back.png");
        InitializeBoardHitboxes();
        RefreshAutosaveStatus();
    }

    /// <summary>
    /// Populates realistic in-memory sample cards, investment tiles, tracks, and board spaces
    /// for Blend for Visual Studio's native WPF XAML Designer with zero disk I/O or native DLL calls.
    /// </summary>
    private void LoadDesignTimeSampleData()
    {
        Vp = 13;
        Turn = 2;
        Era = "Succession";
        Phase = "ActionRoundSpendAp";
        Initiative = "France";
        ActivePlayer = "Britain";
        ActionRound = 3;
        DipAp = 3;
        EconAp = 2;
        MilAp = 1;
        GlobalDemandText = "Furs • Sugar • Cotton";
        DrawDeckCount = 7;
        DiscardPileCount = 2;
        RemovedPileCount = 3;
        OpponentHandCount = 4;
        LastPlayedEventHeader = "EV_02 Acts of Union • Played by France";
        LastPlayedEventSummary = "EV_02 Acts of Union: Unified Parliament reduces Scottish intrigue in Europe.";
        LastPlayedEventImage = AssetImageLoader.TryLoad("Assets/Cards/EV_02.png");
        _lastPlayedEventImageFile = "Assets/Cards/EV_02.png";
        HasAutosave = true;
        ResumeAutosaveToolTip = "Resume rolling autosave (Design Preview)";
        AiEventPreviewTitle = "EV_02 — Acts of Union";
        AiEventPreviewFaction = "France";
        AiEventPreviewFactionBadge = "AI PLAYED EVENT • FRANCE HALF TRIGGERED";
        AiEventPreviewHalfText = "Hapsburgs isolated: 2 Diplomacy AP. Bonus: Unflag a Political space in Europe (not in Spain or Austria).";
        AiEventPreviewImage = LastPlayedEventImage;
        IsAiEventPreviewVisible = false;
        CardBackImage = AssetImageLoader.TryLoad("Assets/Cards/Card_Back.png");
        StatusBanner = "[Design Preview] AR 3/8 — Spend AP (DIP 3 / ECO 2 / MIL 1) on highlighted board spaces.";

        _brTp = 2; _brDebt = 1; _brDebtLimit = 6; _brNavyBox = 2; _brBonusWarTiles = 1;
        _frTp = 1; _frDebt = 2; _frDebtLimit = 6; _frNavyBox = 1; _frBonusWarTiles = 2;
        HasActiveApPools = true;
        MajorApBadgeText = "MAJOR: 3 DP (Splittable)";
        MinorApBadgeText = "MINOR: 2 EP (1 Action)";
        IsMinorApUsed = false;
        HasBonusAp = true;
        BonusApBadgeText = "EVENT BONUS: +1 MP";
        DipApRoleLabel = "MAJOR";
        EconApRoleLabel = "MINOR • 1 ACT";
        MilApRoleLabel = "BONUS";
        IsDebtDipEligible = true;
        IsDebtEconEligible = false;
        IsDebtMilEligible = true;
        IsTpDipEligible = true;
        IsTpEconEligible = false;
        IsTpMilEligible = true;
        TakeDebtDipToolTip = "Rule 6.1: Take +1 Debt -> +1 Diplomacy AP (Drafted Tile Major)";
        TakeDebtMilToolTip = "Rule 6.1: Take +1 Debt -> +1 Military AP (Drafted Tile Minor)";
        _activeMajorApType = "Diplomacy";
        _activeMinorApType = "Economic";
        TakeDebtMajorButtonText = "Debt: +1 DP";
        TakeDebtMinorButtonText = "Debt: +1 EP";
        TakeDebtMajorToolTip = "Rule 6.1 / 6.3 (Tile Major AP): Take +1 Debt (1/6) -> +1 DP";
        TakeDebtMinorToolTip = "Rule 6.1 / 6.3 (Tile Minor AP): Take +1 Debt (1/6) -> +1 EP";
        SpendTpDipToolTip = "Rule 9.1: Spend 1 Treaty Point (2 TP) -> +1 Diplomacy AP";
        SpendTpMilToolTip = "Rule 9.1: Spend 1 Treaty Point (2 TP) -> +1 Military AP";
        OnPropertyChanged(nameof(BritainSummary));
        OnPropertyChanged(nameof(FranceSummary));
        OnPropertyChanged(nameof(HumanTreatyPoints));

        // Sample Global Demand Tiles positioned on the 3 BoardCanvas header slots (Global Demand 1/2/3)
        AddGlobalDemandTile("Furs", 0, "Succession", "GD_Furs", "Assets/Tiles/GD_Furs.png");
        AddGlobalDemandTile("Sugar", 1, "Succession", "GD_Sugar", "Assets/Tiles/GD_Sugar.png");
        AddGlobalDemandTile("Cotton", 2, "Succession", "GD_Cotton", "Assets/Tiles/GD_Cotton.png");

        // Sample Active Ministries (Left Sidebar: 2 Human slots showing REVEALED active ability button + Used this Turn badge)
        ActiveMinistries.Add(new CardViewModel
        {
            Index = 7, Id = "M-8", Title = "Bank of England", CardType = "Ministry", Era = "Succession",
            Faction = "Britain", KeywordsText = "Finance", IsRevealed = true,
            MinistrySlotIndex = 0,
            HasActiveMinistryAbility = true,
            CanActivateMinistryAbility = true,
            IsMinistryAbilityUsedThisTurn = false,
            MinistryAbilityButtonText = "Debt Limit +1 (1/Turn)",
            MinistryAbilityToolTip = "Bank of England (M-8): Once per turn, increase your Debt Limit by 1. Ready to activate.",
            HasSecondaryMinistryAbility = true,
            IsSecondaryMinistryAbilityReady = true,
            SecondaryMinistryAbilityLabel = "Econ Event Override: Ready (1/Turn)",
            SecondaryMinistryAbilityToolTip = "Bank of England (M-8) Clause 2: Once per turn, play any Economic Event Card from hand on a non-Economic Event tile (tile must still have the Event symbol).",
            ImageFile = "Assets/Cards/M-8.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-8.png"),
            CardBackImage = CardBackImage,
            RulesText = "Once per turn, you may increase your Debt Limit by 1. Once per turn, you may play an Economic event even if your selected Investment Tile does not have an Economic Major Action."
        });
        ActiveMinistries.Add(new CardViewModel
        {
            Index = 4, Id = "M-5", Title = "Robert Walpole", CardType = "Ministry", Era = "Succession",
            Faction = "Britain", KeywordsText = "Governance", IsRevealed = false,
            MinistrySlotIndex = 1,
            HasActiveMinistryAbility = true,
            CanActivateMinistryAbility = false,
            IsMinistryAbilityUsedThisTurn = true,
            MinistryAbilityButtonText = "Used this Turn",
            MinistryAbilityToolTip = "Robert Walpole (M-5): Already used this Turn (refreshes during Reset Phase).",
            ImageFile = "Assets/Cards/M-5.jpg", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-5.jpg"),
            CardBackImage = CardBackImage,
            RulesText = "Once per turn, you may draw one Event card, then discard one Event card."
        });

        // Sample Opponent Active Ministries (Right Sidebar: 2 AI slots — 1 REVEALED face-up, 1 HIDDEN Card_Back)
        OpponentActiveMinistries.Add(new CardViewModel
        {
            Index = 13, Id = "M-1", Title = "Cardinal Fleury", CardType = "Ministry", Era = "Succession",
            Faction = "France", KeywordsText = "Governance", IsOpponentCard = true, IsRevealed = true,
            ImageFile = "Assets/Cards/M-1.jpg", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-1.jpg"),
            CardBackImage = CardBackImage,
            RulesText = "Once per turn, adjust a French-aligned or neutral European political space."
        });
        OpponentActiveMinistries.Add(new CardViewModel
        {
            Index = 14, Id = "M-2", Title = "John Law", CardType = "Ministry", Era = "Succession",
            Faction = "France", KeywordsText = "Finance", IsOpponentCard = true, IsRevealed = false,
            ImageFile = "Assets/Cards/M-2.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-2.png"),
            CardBackImage = CardBackImage,
            RulesText = "During Scoring, France reduces Debt by 1 (or 2 if controlling Scotland)."
        });

        // Sample Selectable Ministries (for Blend preview of MinistrySelectionModal.xaml)
        var designModalCards = new[]
        {
            new CardViewModel
            {
                Index = 0, Id = "M-5", Title = "Robert Walpole", CardType = "Ministry", Era = "Succession",
                Faction = "Britain", KeywordsText = "Governance", IsSelectedInModal = true,
                ImageFile = "Assets/Cards/M-5.jpg", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-5.jpg"),
                RulesText = "Once per turn, draw one Event card and discard one Event card."
            },
            new CardViewModel
            {
                Index = 1, Id = "M-6", Title = "Jonathan Swift", CardType = "Ministry", Era = "Succession",
                Faction = "Britain", KeywordsText = "Governance", IsSelectedInModal = true,
                ImageFile = "Assets/Cards/M-6.jpg", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-6.jpg"),
                RulesText = "Scotland and Ireland spaces cost 1 less Diplomacy AP to flag."
            },
            new CardViewModel
            {
                Index = 2, Id = "M-7", Title = "East India Company", CardType = "Ministry", Era = "Succession",
                Faction = "Britain", KeywordsText = "Mercantilism",
                ImageFile = "Assets/Cards/M-7.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-7.png"),
                RulesText = "During Scoring, score 1 VP per unexhausted trade Advantage (max 3)."
            },
            new CardViewModel
            {
                Index = 3, Id = "M-8", Title = "Bank of England", CardType = "Ministry", Era = "Succession",
                Faction = "Britain", KeywordsText = "Finance",
                ImageFile = "Assets/Cards/M-8.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-8.png"),
                RulesText = "Play Economic-icon Event cards without matching the tile's Major Action."
            },
            new CardViewModel
            {
                Index = 4, Id = "M-9", Title = "Duke of Marlborough", CardType = "Ministry", Era = "Succession",
                Faction = "Britain", KeywordsText = "Military",
                ImageFile = "Assets/Cards/M-9.jpg", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-9.jpg"),
                RulesText = "Provides Military keyword bonuses and War of the Spanish Succession support."
            },
            new CardViewModel
            {
                Index = 5, Id = "M-10", Title = "Royal Navy", CardType = "Ministry", Era = "Succession",
                Faction = "Britain", KeywordsText = "Mercantilism",
                ImageFile = "Assets/Cards/M-10.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/M-10.png"),
                RulesText = "Constructing Naval Squadrons costs 2 Military AP instead of 4."
            }
        };
        foreach (var dm in designModalCards)
            SelectableMinistries.Add(dm);
        RequiredMinistrySelections = 2;

        // Sample 9 Investment Tiles in unified 5 + 4 grid (Active green, British Red 1/2, French Blue 1, + 5 Available)
        var designTurnTiles = new[]
        {
            new TileViewModel
            {
                TileIndex = 0, Id = "INV_01", Name = "Diplomacy 4 / Military 2",
                MajorAction = "Diplomacy", MinorAction = "Military", DiplomacyAp = 4, MilitaryAp = 2,
                ImageFile = "Assets/Tiles/INV_01.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_01.jpg"),
                TileStatus = "UsedByBritain", DraftedBy = "Britain", DraftOrder = 1, IsUsed = true
            },
            new TileViewModel
            {
                TileIndex = 1, Id = "INV_02", Name = "Diplomacy 4 / Economic 2",
                MajorAction = "Diplomacy", MinorAction = "Economic", DiplomacyAp = 4, EconomicAp = 2,
                ImageFile = "Assets/Tiles/INV_02.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_02.jpg"),
                TileStatus = "UsedByFrance", DraftedBy = "France", DraftOrder = 1, IsUsed = true
            },
            new TileViewModel
            {
                TileIndex = 3, Id = "INV_04", Name = "Diplomacy 3 / Military 2 + Event",
                MajorAction = "Diplomacy", MinorAction = "Military", DiplomacyAp = 3, MilitaryAp = 2, HasEventIcon = true,
                ImageFile = "Assets/Tiles/INV_04.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_04.jpg"),
                TileStatus = "UsedByBritain", DraftedBy = "Britain", DraftOrder = 2, IsUsed = true
            },
            new TileViewModel
            {
                TileIndex = 5, Id = "INV_06", Name = "Diplomacy 3 / Economic 2 + Event",
                MajorAction = "Diplomacy", MinorAction = "Economic", DiplomacyAp = 3, EconomicAp = 2, HasEventIcon = true,
                ImageFile = "Assets/Tiles/INV_06.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_06.jpg"),
                TileStatus = "Active", DraftedBy = "France", DraftOrder = 2, IsSelected = true
            },
            new TileViewModel
            {
                TileIndex = 8, Id = "INV_09", Name = "Economic 4 / Diplomacy 2",
                MajorAction = "Economic", MinorAction = "Diplomacy", EconomicAp = 4, DiplomacyAp = 2,
                ImageFile = "Assets/Tiles/INV_09.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_09.jpg"),
                TileStatus = "Available", IsAvailable = true
            },
            new TileViewModel
            {
                TileIndex = 12, Id = "INV_13", Name = "Economic 2 / Military 2 + Event + Military Upgrade",
                MajorAction = "Economic", MinorAction = "Military", EconomicAp = 2, MilitaryAp = 2,
                HasEventIcon = true, HasMilUpgradeIcon = true,
                ImageFile = "Assets/Tiles/INV_13.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_13.jpg"),
                TileStatus = "Available", IsAvailable = true
            },
            new TileViewModel
            {
                TileIndex = 14, Id = "INV_15", Name = "Economic 3 / Military 2 + Event",
                MajorAction = "Economic", MinorAction = "Military", EconomicAp = 3, MilitaryAp = 2, HasEventIcon = true,
                ImageFile = "Assets/Tiles/INV_15.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_15.jpg"),
                TileStatus = "Available", IsAvailable = true
            },
            new TileViewModel
            {
                TileIndex = 16, Id = "INV_17", Name = "Military 4 / Economic 2",
                MajorAction = "Military", MinorAction = "Economic", MilitaryAp = 4, EconomicAp = 2,
                ImageFile = "Assets/Tiles/INV_17.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_17.jpg"),
                TileStatus = "Available", IsAvailable = true
            },
            new TileViewModel
            {
                TileIndex = 20, Id = "INV_21", Name = "Military 3 / Diplomacy 2 + Event",
                MajorAction = "Military", MinorAction = "Diplomacy", MilitaryAp = 3, DiplomacyAp = 2, HasEventIcon = true,
                ImageFile = "Assets/Tiles/INV_21.jpg", TileImage = AssetImageLoader.TryLoad("Assets/Tiles/INV_21.jpg"),
                TileStatus = "Available", IsAvailable = true
            }
        };
        for (int i = 0; i < designTurnTiles.Length; i++)
        {
            var dt = designTurnTiles[i];
            TurnTilesAll.Add(dt);
            if (i < 5) TurnTilesTopRow.Add(dt);
            else TurnTilesBottomRow.Add(dt);

            if (dt.IsAvailableStatus) AvailableTiles.Add(dt);
            else UsedTiles.Add(dt);
        }

        // Sample Player Event Hand (4 cards; leftmost card is anchored at bottom-left for unclipped hover-zoom)
        PlayerHand.Add(new CardViewModel
        {
            Index = 0, Id = "EV_01", Title = "Carnatic War", Era = "Succession", Faction = "Neutral",
            BonusCondition = "Mercantilism", IsPlayable = true, IsFirstInHand = true,
            ImageFile = "Assets/Cards/EV_01.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/EV_01.png"),
            RulesText = "Place 1 Conflict marker in India for each Local Alliance you control there. Bonus: Damage an enemy Fort or shift a Cotton market in India."
        });
        PlayerHand.Add(new CardViewModel
        {
            Index = 4, Id = "EV_05", Title = "War of Jenkins' Ear", Era = "Succession", Faction = "Both",
            TileMatchIcon = "Military", BonusCondition = "Mercantilism", IsPlayable = true, RequiresTp = true,
            ImageFile = "Assets/Cards/EV_05.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/EV_05.png"),
            RulesText = "Britain — Reduce your Debt by 2. Bonus: Add 1 FR Debt. | France — Place a Conflict marker in a BR-flagged Market in the Caribbean."
        });
        PlayerHand.Add(new CardViewModel
        {
            Index = 7, Id = "EV_08", Title = "Tax Reform", Era = "Succession", Faction = "Neutral",
            TileMatchIcon = "Economic", BonusCondition = "Finance", IsPlayable = true,
            HasMinistryBonusMatch = true,
            MinistryBonusMatchLabel = "★ FINANCE BONUS",
            MinistryBonusMatchToolTip = "★ Ministry Bonus Match: Finance (Bank of England) — Playing this Event triggers its Bonus effect!",
            HasMinistryEventOverride = true,
            MinistryEventOverrideLabel = "★ Bank of England Override",
            MinistryEventOverrideToolTip = "★ Bank of England (M-8) Override: Playable on a non-Economic Event tile once per turn!",
            ImageFile = "Assets/Cards/EV_08.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/EV_08.png"),
            RulesText = "Reduce your Debt by 2. Bonus: Reduce your Debt by an additional 1."
        });
        PlayerHand.Add(new CardViewModel
        {
            Index = 10, Id = "EV_11", Title = "Calico Acts", Era = "Succession", Faction = "Both",
            TileMatchIcon = "Economic", BonusCondition = "Mercantilism",
            ImageFile = "Assets/Cards/EV_11.png", CardImage = AssetImageLoader.TryLoad("Assets/Cards/EV_11.png"),
            RulesText = "Britain — 2 Economic AP to unflag Markets. Bonus: Score Cotton. | France — Unflag a Cotton Market."
        });

        // Sample 2 x 6 Advantage Tile Trays (Left Sidebar = Human, Right Sidebar = AI Opponent)
        // Uses face-up "b" artwork: Ready (color), Newly Acquired (Red #D9383A border), Exhausted (Grayscale)
        PopulateDesignAdvantageTray(
            HumanAdvantages,
            isOpponent: false,
            (3, "Adv_04", "Wheat", "North_America", "Assets/Counters/Adv_Wheatb.jpg", false, false, true),
            (1, "Adv_02", "Fur Trade", "North_America", "Assets/Counters/Adv_Fur_Tradeb.jpg", true, false, false),
            (15, "Adv_16", "Baltic Trade", "Europe", "Assets/Counters/Adv_Baltic_Tradeb.jpg", false, true, false));

        PopulateDesignAdvantageTray(
            OpponentAdvantages,
            isOpponent: true,
            (0, "Adv_01", "Algonquin Raids", "North_America", "Assets/Counters/Adv_Algonquin_Raidsb.jpg", false, false, false),
            (11, "Adv_12", "Silk", "India", "Assets/Counters/Adv_Silkb.jpg", true, false, false),
            (8, "Adv_09", "Pirate Havens", "Caribbean", "Assets/Counters/Adv_Pirate_Havensb.jpg", false, true, false));

        // Sample Board Hitboxes (Britain, France, Spain, Squadron, Legal Target, Navy Box, Advantage Pentagon)
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_004", Name = "Québec & Montreal", Region = "North_America", Category = "Fort", Shape = "Square",
            Left = 862, Top = 218, Width = 144, Height = 144, Alignment = "France",
            ControlFlagImage = AssetImageLoader.TryLoad("Assets/Counters/Control_France.png")
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_014", Name = "Mass. Bay", Region = "North_America", Category = "Market", Shape = "Circle",
            Commodity = "Fish", ControlCost = 3, Left = 947, Top = 800, Width = 148, Height = 148,
            Alignment = "Britain", ControlFlagImage = AssetImageLoader.TryLoad("Assets/Counters/Control_Britain.png")
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_015", Name = "Gulf of Maine", Region = "North_America", Category = "Naval", Shape = "Hexagon",
            Left = 1220, Top = 862, Width = 168, Height = 146,
            PolygonPoints = CreateFrozenPoints(new[] { new Point(168, 73), new Point(126, 146), new Point(42, 146), new Point(0, 73), new Point(42, 0), new Point(126, 0) }),
            SquadronOwner = "Britain", SquadronImage = AssetImageLoader.TryLoad("Assets/Counters/Squadron_Britain.png")
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_032", Name = "Scotland (Alliance)", Region = "Europe", Category = "Political", Shape = "Diamond",
            ControlCost = 2, Left = 3362, Top = 226, Width = 184, Height = 184,
            PolygonPoints = CreateFrozenPoints(new[] { new Point(92, 0), new Point(184, 92), new Point(92, 184), new Point(0, 92) }),
            Alignment = "Neutral", IsLegalTarget = true, LegalActionHint = "ShiftSpace (Diplomacy)"
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_056", Name = "Gibraltar", Region = "Europe", Category = "Fort", Shape = "Square",
            ControlCost = 1, Left = 2619, Top = 1349, Width = 144, Height = 144, Alignment = "Spain",
            ControlFlagImage = AssetImageLoader.TryLoad("Assets/Counters/Control_Spain.png")
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_003", Name = "York Factory", Region = "North_America", Category = "Market", Shape = "Circle",
            Commodity = "Furs", ControlCost = 2, Left = 514, Top = 314, Width = 148, Height = 148,
            Alignment = "Britain", ConflictMarkers = 1,
            ConflictSource = "Markers_Conflict_Algonquin.png",
            ControlFlagImage = AssetImageLoader.TryLoad("Assets/Counters/Control_Britain.png"),
            ConflictImage = AssetImageLoader.TryLoad(AssetImageLoader.ResolveConflictCounterPath("Markers_Conflict_Algonquin.png"))
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Navy_Box", IsNavyBox = true, Name = "Navy Box", Region = "Global", Category = "Naval", Shape = "Square",
            Left = 1752, Top = 1646, Width = 607, Height = 320
        });
        var pentPts = BuildRegularPentagonLocal(64.0, out double pw, out double ph);
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Adv_01", AdvantageIndex = 0, Name = "Fur Trade", Region = "North_America", Category = "Advantage",
            Shape = "Pentagon", Left = 527 - pw / 2, Top = 165 - ph / 2, Width = pw, Height = ph,
            PolygonPoints = pentPts, Alignment = "Neutral",
            AdvantageRulesText = GetOfficialAdvantageRules("Fur Trade"),
            AdvantageImage = AssetImageLoader.TryLoad("Assets/Counters/Adv_Fur_Trade.jpg")
        });

        // Sample Turn Track & Initiative Box spaces for Blend Designer
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_145", Name = "Turn 2", Region = "Track_Turn", Category = "Track",
            SubCategory = "Peace_Turn", Shape = "Square", PeaceTurnNumber = 2,
            Left = 246, Top = 2980, Width = 125, Height = 102
        });
        BoardSpaces.Add(new BoardSpaceViewModel
        {
            Id = "Space_154", Name = "Initiative Box", Region = "Track_Turn", Category = "Track",
            SubCategory = "Initiative", Shape = "Square", IsInitiativeBox = true,
            Left = 442, Top = 2976, Width = 208, Height = 212
        });

        // Sample General Records Track boxes (1, 2, 6, 17) with live markers for Blend Designer
        var gr1 = new BoardSpaceViewModel
        {
            Id = "Space_114", Name = "General Records 1", Region = "Track_General_Records", Category = "Track",
            SubCategory = "General_Records", Shape = "Square", GeneralRecordsValue = 1,
            Left = 4287, Top = 2605, Width = 115, Height = 119
        };
        var gr2 = new BoardSpaceViewModel
        {
            Id = "Space_115", Name = "General Records 2", Region = "Track_General_Records", Category = "Track",
            SubCategory = "General_Records", Shape = "Square", GeneralRecordsValue = 2,
            Left = 4404.5, Top = 2605, Width = 115, Height = 119
        };
        var gr6 = new BoardSpaceViewModel
        {
            Id = "Space_119", Name = "General Records 6", Region = "Track_General_Records", Category = "Track",
            SubCategory = "General_Records", Shape = "Square", GeneralRecordsValue = 6,
            Left = 4874.5, Top = 2605, Width = 115, Height = 119
        };
        var gr17 = new BoardSpaceViewModel
        {
            Id = "Space_130", Name = "General Records 17", Region = "Track_General_Records", Category = "Track",
            SubCategory = "General_Records", Shape = "Square", GeneralRecordsValue = 17,
            Left = 4757, Top = 2850, Width = 115, Height = 119
        };
        BoardSpaces.Add(gr1);
        BoardSpaces.Add(gr2);
        BoardSpaces.Add(gr6);
        BoardSpaces.Add(gr17);

        // Sample Stacked Top (face-up) & Bottom (Award_Back.png) Regional Award Boxes for Blend Designer
        BitmapImage? designAwardBack = AssetImageLoader.TryLoad("Assets/Counters/Award_Back.png");
        var designAwardBoxes = new (string Region, string Name, double Cx, double Cy, string TopKind)[]
        {
            ("North_America", "North America Award", 1454, 187, "Award3"),
            ("Europe", "Europe Award", 2730, 1164, "Award2"),
            ("Caribbean", "Caribbean Award", 2317, 2577, "Award1Trp"),
            ("India", "India Award", 2991, 1869, "Award1"),
        };
        foreach (var ab in designAwardBoxes)
        {
            var boxVm = new BoardSpaceViewModel
            {
                Id = $"Award_{ab.Region}",
                IsAwardBox = true,
                Name = ab.Name,
                Region = ab.Region,
                Category = "Award",
                SubCategory = "Award",
                Shape = "Square",
                Left = ab.Cx - 108.0,
                Top = ab.Cy - 108.0,
                Width = 216.0,
                Height = 216.0
            };
            var (topImg, topTip) = ResolveAwardTileVisual(ab.TopKind, isRevealed: true, isTopSlot: true, ab.Name, designAwardBack);
            var (botImg, botTip) = ResolveAwardTileVisual("Award0Trp", isRevealed: false, isTopSlot: false, ab.Name, designAwardBack);
            boxVm.SetRegionalAwardTiles(topImg, topTip, botImg, botTip);
            BoardSpaces.Add(boxVm);
        }

        UpdateGeneralRecordsTrackMarkers();
        UpdateTurnInitiativeAndNavyMarkers();
        UpdateTurnTrackJacobiteMarkers(jacobiteVictories: 1, jacobiteDefeated: false);

        // Sample Pending War Theater Box (WSS) for Blend for Visual Studio design preview
        PendingWarAbbreviation = "WSS";
        PendingWarFullName = "War of the Spanish Succession";
        HasPendingWarBox = true;
        var sampleBrTilesPos1 = new List<WarTileVisualViewModel>
        {
            new()
            {
                Id = "WT_BASIC_BR_08", Name = "Basic +2", TileClass = "Basic", Strength = 2,
                ImageFile = "Assets/Tiles/War/WarTile_Basic_BR_2_x3.png",
                TileImage = AssetImageLoader.TryLoad("Assets/Tiles/War/WarTile_Basic_BR_2_x3.png")
            },
            new()
            {
                Id = "WT_WSS_BR_06", Name = "Marlborough", TileClass = "Bonus", Strength = 3,
                ImageFile = "Assets/Tiles/War/WarTile_WSS_BR_Bonus_Marlborough.png",
                TileImage = AssetImageLoader.TryLoad("Assets/Tiles/War/WarTile_WSS_BR_Bonus_Marlborough.png")
            }
        };
        var sampleBrBasic = new List<WarTileVisualViewModel>
        {
            new()
            {
                Id = "WT_BASIC_BR_04", Name = "Basic +1", TileClass = "Basic", Strength = 1,
                ImageFile = "Assets/Tiles/War/WarTile_Basic_BR_1_x4.png",
                TileImage = AssetImageLoader.TryLoad("Assets/Tiles/War/WarTile_Basic_BR_1_x4.png")
            }
        };
        var designWarRows = new (int Pos, string Name, int BrCnt, int FrCnt, IReadOnlyList<WarTileVisualViewModel> Tiles)[]
        {
            (1, "Central Europe", 2, 2, sampleBrTilesPos1),
            (2, "Spain", 1, 1, sampleBrBasic),
            (3, "Queen Anne's War", 1, 1, sampleBrBasic),
            (4, "Jacobite Rebellion", 1, 1, sampleBrBasic),
        };
        foreach (var row in designWarRows)
        {
            var captured = row;
            PendingWarTheaters.Add(new WarTheaterSlotViewModel
            {
                Position = captured.Pos,
                Name = captured.Name,
                IsUsed = true,
                BritainTileCount = captured.BrCnt,
                FranceTileCount = captured.FrCnt,
                IsBritainClickable = true,
                IsFranceClickable = false,
                BritainSquareToolTip = $"Click to inspect your British War Tiles in {captured.Name}",
                FranceSquareToolTip = $"France has {captured.FrCnt} hidden War Tile(s) in {captured.Name}",
                HumanTiles = captured.Tiles,
                InspectBritainCommand = new RelayCommand(() => OpenWarTileModal(captured.Name, "Britain", captured.Tiles)),
                InspectTheaterDetailCommand = new RelayCommand(() => OpenTheaterDetail("WSS", "War of the Spanish Succession", captured.Pos, captured.Name))
            });
        }

        SelectedTheaterDetail = new TheaterDetailViewModel
        {
            WarAbbreviation = "WSS",
            WarFullName = "War of the Spanish Succession",
            Position = 1,
            Tag = "WSS1",
            TheaterName = "Central Europe",
            Region = "Europe",
            BonusAlliances = "Denmark • Norway, Dutch Republic, German States • Saxony (×2), Bavaria, Austria (×2), Savoy",
            BonusForts = "None",
            BonusSquadrons = "None",
            BonusOther = "Byng Marker (+1 if owned)",
            Tiers = new[]
            {
                new TheaterMarginTierViewModel { Margin = "1–2", WinnerGets = "+2 VP", LoserGets = "+1 TRP" },
                new TheaterMarginTierViewModel { Margin = "3–4", WinnerGets = "+2 VP, 1 CP", LoserGets = "+2 TRP" },
                new TheaterMarginTierViewModel { Margin = "5+", WinnerGets = "+3 VP, 2 CP", LoserGets = "+3 TRP" }
            },
            AdditionalTerritories = "San Agustín, Asiento, Hudson Bay, Acadia (plus Gibraltar, Minorca)",
            Special = "France starts Turn 1 with 1 extra Bonus War Tile in Central Europe (2 tiles total)."
        };

        ActionLog.Add("[T2 AR3] Britain: Shifted Scotland (Alliance) (Diplomacy)");
        ActionLog.Add("[T2 AR3] Britain: Drafted Tile [Diplomacy 3 / Economic 2 + Event]");
        ActionLog.Add("[T2 AR2] France places a hidden War Tile in Central Europe");
        ActionLog.Add("[T2 AR2] France: Shifted Gibraltar (Military)");
        ActionLog.Add("[T2 AR2] France: Played Event [Acts of Union]");
        ActionLog.Add("[T2 AR2] France: Drafted Tile [Diplomacy 4 / Economic 2]");
        ActionLog.Add("[T2 AR1] Britain: Deployed Squadron to Gulf of Maine");
        ActionLog.Add("[T2 AR0] France selects 2 hidden Ministry cards");
        ActionLog.Add("[T2 AR0] Britain draws 3 Event cards; France draws 3 Event cards");

        // Sample AI AP Accounting Ledger rounds for Blend Designer preview of AiApAuditWindow.xaml
        AiApAuditRounds.Add(new AiApAuditRoundViewModel
        {
            Turn = 2,
            ActionRound = 2,
            Faction = "France",
            TileSummary = "Economic 3 / Military 2 + Event",
            AccruedSummary = "Major: 3 EP | Minor (Single): 2 MP + Event Icon => Start: 0 DP / 2 MP / 3 EP",
            StartDip = 0,
            StartMil = 2,
            StartEcon = 3,
            Steps = new ObservableCollection<AiApAuditStepViewModel>
            {
                new() { StepNo = 1, ActionLabel = "Draft Tile [Economic 3 / Military 2 + Event]", CostBreakdown = "+0 DP, +2 MP, +3 EP accrued", DeltaMil = 2, DeltaEcon = 3, RemDip = 0, RemMil = 2, RemEcon = 3 },
                new() { StepNo = 2, ActionLabel = "Skip Event", CostBreakdown = "0 AP", RemDip = 0, RemMil = 2, RemEcon = 3 },
                new() { StepNo = 3, ActionLabel = "Unflag York Factory", CostBreakdown = "Base 2 • Conflicted (->1) • Protected (+1) = 2 EP", DeltaEcon = -2, RemDip = 0, RemMil = 2, RemEcon = 1 },
                new() { StepNo = 4, ActionLabel = "Unflag New Orleans", CostBreakdown = "Base 2 • Isolated (->1) = 1 EP", DeltaEcon = -1, RemDip = 0, RemMil = 2, RemEcon = 0 },
                new() { StepNo = 5, ActionLabel = "Deploy Squadron -> Gulf of Maine", CostBreakdown = "Empty Naval Space = 1 MP | Rule 5.3.2: -1 unspent Minor MP discarded", DeltaMil = -2, RemDip = 0, RemMil = 0, RemEcon = 0 },
                new() { StepNo = 6, ActionLabel = "End Action Round 2", CostBreakdown = "Unspent discarded: 0 DP / 0 MP / 0 EP", RemDip = 0, RemMil = 0, RemEcon = 0 }
            }
        });
        OnPropertyChanged(nameof(AiApAuditCountSummary));
        OnPropertyChanged(nameof(HasNoAiApAuditRounds));

        // Sample Live Peace Time Scoring Status for Blend preview of RightSidebarView.xaml
        LiveScoringRegionalAwards.Add(new RegionalAwardScoreItemViewModel { RegionName = "Europe", AwardName = "2 VP / 1 TRP", MinMargin = 1, BritainCount = 6, FranceCount = 5, VpAwarded = 2, TrpAwarded = 1, Winner = "Britain", OutcomeText = "Britain +2 VP, +1 TRP" });
        LiveScoringRegionalAwards.Add(new RegionalAwardScoreItemViewModel { RegionName = "North America", AwardName = "3 VP (+2)", MinMargin = 2, BritainCount = 5, FranceCount = 4, VpAwarded = 0, TrpAwarded = 0, Winner = null, OutcomeText = "No Award (margin 1 < 2)" });
        LiveScoringRegionalAwards.Add(new RegionalAwardScoreItemViewModel { RegionName = "Caribbean", AwardName = "1 VP / 1 TRP", MinMargin = 1, BritainCount = 2, FranceCount = 4, VpAwarded = 1, TrpAwarded = 1, Winner = "France", OutcomeText = "France +1 VP, +1 TRP" });
        LiveScoringRegionalAwards.Add(new RegionalAwardScoreItemViewModel { RegionName = "India", AwardName = "2 VP", MinMargin = 1, BritainCount = 3, FranceCount = 3, VpAwarded = 0, TrpAwarded = 0, Winner = null, OutcomeText = "Tie" });
        LiveScoringGlobalDemands.Add(new GlobalDemandScoreItemViewModel { SlotNumber = 1, CommodityName = "Spices", RewardText = "+1 VP, +1 TRP", BritainMarkets = 2, FranceMarkets = 1, Winner = "Britain", OutcomeText = "Britain +1 VP, +1 TRP" });
        LiveScoringGlobalDemands.Add(new GlobalDemandScoreItemViewModel { SlotNumber = 2, CommodityName = "Sugar", RewardText = "+1 VP, -1 Debt", BritainMarkets = 1, FranceMarkets = 2, Winner = "France", OutcomeText = "France +1 VP, -1 Debt" });
        LiveScoringGlobalDemands.Add(new GlobalDemandScoreItemViewModel { SlotNumber = 3, CommodityName = "Tobacco", RewardText = "+1 VP", BritainMarkets = 2, FranceMarkets = 2, Winner = null, OutcomeText = "Tie" });
        LivePrestigeLabel = "Prestige";
        LivePrestigeBritainCount = 3;
        LivePrestigeFranceCount = 2;
        LivePrestigeWinnerBadgeText = "BR +2 VP";
        _livePrestigeWinner = "Britain";
        _liveScoringNetVpDelta = -3;
        LiveScoringProjectedNetText = "BR +3 VP";
        HasLiveScoringStatus = true;
    }

    public static string ResolveDataDir()
    {
        var baseDir = AppContext.BaseDirectory;
        var candidates = new[]
        {
            Path.Combine(baseDir, "data"),
            Path.GetFullPath(Path.Combine(baseDir, "..", "..", "..", "..", "data")),
            Path.GetFullPath(Path.Combine(Directory.GetCurrentDirectory(), "data")),
            Path.GetFullPath(Path.Combine(Directory.GetCurrentDirectory(), "..", "data")),
        };
        foreach (var c in candidates)
        {
            if (File.Exists(Path.Combine(c, "spaces.json")))
                return c;
        }
        return Path.Combine(baseDir, "data");
    }

    // --- Setup & Status Properties ---
    public IReadOnlyList<string> FactionOptions { get; }
    public IReadOnlyList<string> DifficultyOptions { get; }
    public IReadOnlyList<string> AiSpeedOptions { get; }

    public string SelectedAiSpeed
    {
        get => _selectedAiSpeed;
        set
        {
            if (SetProperty(ref _selectedAiSpeed, value))
            {
                if (string.Equals(value, "Instant", StringComparison.OrdinalIgnoreCase))
                    AdvanceAiPlaybackBeat();
            }
        }
    }

    public bool IsAiNarrationVisible
    {
        get => _isAiNarrationVisible;
        private set => SetProperty(ref _isAiNarrationVisible, value);
    }

    public string AiNarrationFaction
    {
        get => _aiNarrationFaction;
        private set
        {
            if (SetProperty(ref _aiNarrationFaction, value))
            {
                OnPropertyChanged(nameof(IsAiNarrationBritain));
                OnPropertyChanged(nameof(IsAiNarrationFrance));
                OnPropertyChanged(nameof(AiNarrationFactionLabel));
            }
        }
    }

    public bool IsAiNarrationBritain => string.Equals(_aiNarrationFaction, "Britain", StringComparison.OrdinalIgnoreCase);
    public bool IsAiNarrationFrance => string.Equals(_aiNarrationFaction, "France", StringComparison.OrdinalIgnoreCase);
    public string AiNarrationFactionLabel => string.IsNullOrWhiteSpace(_aiNarrationFaction) ? "AI" : _aiNarrationFaction.ToUpperInvariant();

    public string AiNarrationText
    {
        get => _aiNarrationText;
        private set => SetProperty(ref _aiNarrationText, value);
    }

    public bool IsAiSpotlightVisible
    {
        get => _isAiSpotlightVisible;
        private set => SetProperty(ref _isAiSpotlightVisible, value);
    }

    public string AiSpotlightTitle
    {
        get => _aiSpotlightTitle;
        private set => SetProperty(ref _aiSpotlightTitle, value);
    }

    public string AiSpotlightSubtitle
    {
        get => _aiSpotlightSubtitle;
        private set => SetProperty(ref _aiSpotlightSubtitle, value);
    }

    public BitmapImage? AiSpotlightImage
    {
        get => _aiSpotlightImage;
        private set
        {
            if (SetProperty(ref _aiSpotlightImage, value))
                OnPropertyChanged(nameof(HasAiSpotlightImage));
        }
    }
    public bool HasAiSpotlightImage => _aiSpotlightImage is not null;

    /// <summary>View-wired camera delegate hooks (attached by MainWindow.xaml.cs to GameBoardView).</summary>
    public Func<object?>? CaptureBoardCameraFunc { get; set; }
    public Func<IReadOnlyList<BoardSpaceViewModel>, TimeSpan, CancellationToken, Task>? AnimateBoardFocusAsyncFunc { get; set; }
    public Func<object, TimeSpan, CancellationToken, Task>? RestoreBoardCameraAsyncFunc { get; set; }

    public string SelectedHumanFaction
    {
        get => _selectedHumanFaction;
        set
        {
            if (SetProperty(ref _selectedHumanFaction, value))
                NotifyFactionThemeChanged();
        }
    }

    public bool IsHumanBritain => !string.Equals(_selectedHumanFaction, "France", StringComparison.OrdinalIgnoreCase);
    public bool IsHumanFrance => !IsHumanBritain;

    // Human-faction tinted brushes (Left Pane & Player Hand Pane)
    public Brush HumanPaneBackground => IsHumanBritain ? BritainPaneBgBrush : FrancePaneBgBrush;
    public Brush HumanSectionBackground => IsHumanBritain ? BritainSectionBgBrush : FranceSectionBgBrush;
    public Brush HumanSectionBorder => IsHumanBritain ? BritainSectionBorderBrush : FranceSectionBorderBrush;
    public Brush HumanInnerWellBackground => IsHumanBritain ? BritainInnerWellBrush : FranceInnerWellBrush;
    public Brush HumanFooterBackground => IsHumanBritain ? BritainFooterBgBrush : FranceFooterBgBrush;
    public Brush HumanEmptySlotBackground => IsHumanBritain ? BritainEmptySlotBgBrush : FranceEmptySlotBgBrush;
    public Brush HumanEmptySlotBorder => IsHumanBritain ? BritainEmptySlotBorderBrush : FranceEmptySlotBorderBrush;
    public Brush HumanReadySlotBackground => IsHumanBritain ? BritainReadySlotBgBrush : FranceReadySlotBgBrush;
    public Brush HumanHoverSlotBackground => IsHumanBritain ? BritainHoverSlotBgBrush : FranceHoverSlotBgBrush;
    public Brush HumanNationalButtonBackground => IsHumanBritain ? BritainNationalBtnBgBrush : FranceNationalBtnBgBrush;
    public Brush HumanNationalButtonHoverBackground => IsHumanBritain ? BritainNationalBtnHoverBrush : FranceNationalBtnHoverBrush;
    public Brush HumanNationalButtonPressedBackground => IsHumanBritain ? BritainNationalBtnPressedBrush : FranceNationalBtnPressedBrush;
    public Brush HumanNationalButtonDisabledBackground => IsHumanBritain ? BritainNationalBtnDisabledBgBrush : FranceNationalBtnDisabledBgBrush;
    public Brush HumanNationalButtonDisabledBorder => IsHumanBritain ? BritainNationalBtnDisabledBorderBrush : FranceNationalBtnDisabledBorderBrush;

    // AI Opponent-faction tinted brushes (Right Pane & AI Hidden Hand badge)
    public Brush OpponentPaneBackground => IsHumanBritain ? FrancePaneBgBrush : BritainPaneBgBrush;
    public Brush OpponentSectionBackground => IsHumanBritain ? FranceSectionBgBrush : BritainSectionBgBrush;
    public Brush OpponentSectionBorder => IsHumanBritain ? FranceSectionBorderBrush : BritainSectionBorderBrush;
    public Brush OpponentInnerWellBackground => IsHumanBritain ? FranceInnerWellBrush : BritainInnerWellBrush;
    public Brush OpponentEmptySlotBackground => IsHumanBritain ? FranceEmptySlotBgBrush : BritainEmptySlotBgBrush;
    public Brush OpponentEmptySlotBorder => IsHumanBritain ? FranceEmptySlotBorderBrush : BritainEmptySlotBorderBrush;
    public Brush OpponentReadySlotBackground => IsHumanBritain ? FranceReadySlotBgBrush : BritainReadySlotBgBrush;

    // Period-authentic 18th-century Coat of Arms watermark for the active Human faction
    public BitmapImage? HumanCoatOfArmsImage => AssetImageLoader.TryLoadCoatOfArms(_selectedHumanFaction);
    public bool HasHumanCoatOfArmsImage => HumanCoatOfArmsImage is not null;

    private void NotifyFactionThemeChanged()
    {
        OnPropertyChanged(nameof(IsHumanBritain));
        OnPropertyChanged(nameof(IsHumanFrance));
        OnPropertyChanged(nameof(HumanPaneBackground));
        OnPropertyChanged(nameof(HumanSectionBackground));
        OnPropertyChanged(nameof(HumanSectionBorder));
        OnPropertyChanged(nameof(HumanInnerWellBackground));
        OnPropertyChanged(nameof(HumanFooterBackground));
        OnPropertyChanged(nameof(HumanEmptySlotBackground));
        OnPropertyChanged(nameof(HumanEmptySlotBorder));
        OnPropertyChanged(nameof(HumanReadySlotBackground));
        OnPropertyChanged(nameof(HumanHoverSlotBackground));
        OnPropertyChanged(nameof(HumanNationalButtonBackground));
        OnPropertyChanged(nameof(HumanNationalButtonHoverBackground));
        OnPropertyChanged(nameof(HumanNationalButtonPressedBackground));
        OnPropertyChanged(nameof(HumanNationalButtonDisabledBackground));
        OnPropertyChanged(nameof(HumanNationalButtonDisabledBorder));
        OnPropertyChanged(nameof(OpponentPaneBackground));
        OnPropertyChanged(nameof(OpponentSectionBackground));
        OnPropertyChanged(nameof(OpponentSectionBorder));
        OnPropertyChanged(nameof(OpponentInnerWellBackground));
        OnPropertyChanged(nameof(OpponentEmptySlotBackground));
        OnPropertyChanged(nameof(OpponentEmptySlotBorder));
        OnPropertyChanged(nameof(OpponentReadySlotBackground));
        OnPropertyChanged(nameof(HumanCoatOfArmsImage));
        OnPropertyChanged(nameof(HasHumanCoatOfArmsImage));
    }

    public string SelectedDifficulty
    {
        get => _selectedDifficulty;
        set => SetProperty(ref _selectedDifficulty, value);
    }

    public uint DifficultyLevel => SelectedDifficulty switch
    {
        "Easy" => 0,
        "Normal" => 1,
        _ => 2
    };

    public bool IsAiThinking
    {
        get => _isAiThinking;
        private set
        {
            if (SetProperty(ref _isAiThinking, value))
                RaiseCommandStates();
        }
    }

    public string StatusBanner
    {
        get => _statusBanner;
        private set => SetProperty(ref _statusBanner, value);
    }

    public int Vp { get => _vp; private set { if (SetProperty(ref _vp, value)) OnPropertyChanged(nameof(VpSummary)); } }
    public string VpSummary => $"VP: {Vp} / 30";
    public string VpToolTip => "Victory Points (0 = Britain Auto Win  |  30 = France Auto Win)";
    public int Turn
    {
        get => _turn;
        private set
        {
            if (SetProperty(ref _turn, value))
                OnPropertyChanged(nameof(TurnPhaseScriptLabel));
        }
    }
    public string Era { get => _era; private set => SetProperty(ref _era, value); }
    public string Phase
    {
        get => _phase;
        private set
        {
            if (SetProperty(ref _phase, value))
            {
                OnPropertyChanged(nameof(IsMinistrySelectionPhase));
                OnPropertyChanged(nameof(IsEventHandDiscardPhase));
                OnPropertyChanged(nameof(EventHandDiscardBannerText));
                OnPropertyChanged(nameof(IsPlayEventPhase));
                OnPropertyChanged(nameof(IsSpendApPhase));
                OnPropertyChanged(nameof(TurnPhaseScriptLabel));
            }
        }
    }
    public string? PendingWar
    {
        get => _pendingWar;
        private set
        {
            if (SetProperty(ref _pendingWar, value))
                OnPropertyChanged(nameof(TurnPhaseScriptLabel));
        }
    }

    /// <summary>
    /// 18th-century script banner text displayed beneath IMPERIAL STRUGGLE in the top-left HUD.
    /// Shows "Turn N – Peace" during Peace turns and the official historical War title during War turns.
    /// </summary>
    public string TurnPhaseScriptLabel => FormatTurnPhaseScript(Turn, Phase, PendingWar);

    public static string FormatTurnPhaseScript(int turn, string phase, string? pendingWar)
    {
        if (phase == "WarResolution" || !string.IsNullOrWhiteSpace(pendingWar))
        {
            if (!string.IsNullOrWhiteSpace(pendingWar))
            {
                return pendingWar.Trim().ToUpperInvariant() switch
                {
                    "WSS" => "War of the Spanish Succession",
                    "WAS" => "War of the Austrian Succession",
                    "SEVENYEARS" or "7YW" => "Seven Years' War",
                    "AWI" => "American War of Independence",
                    _ => pendingWar
                };
            }

            return turn switch
            {
                <= 1 => "War of the Spanish Succession",
                2 or 3 => "War of the Austrian Succession",
                4 or 5 => "Seven Years' War",
                _ => "American War of Independence"
            };
        }

        return $"Turn {Math.Max(1, turn)} \u2013 Peace";
    }
    public string Initiative { get => _initiative; private set => SetProperty(ref _initiative, value); }
    public string ActivePlayer { get => _activePlayer; private set => SetProperty(ref _activePlayer, value); }
    public int ActionRound { get => _actionRound; private set => SetProperty(ref _actionRound, value); }
    public string? Winner { get => _winner; private set => SetProperty(ref _winner, value); }

    public bool IsEventHandDiscardPhase => _phase == "EventHandDiscard" && _activePlayer == _selectedHumanFaction && !_isAiThinking && !_isBasicWarTileSetupOpen;
    public string EventHandDiscardBannerText
    {
        get
        {
            int count = PlayerHand.Count;
            int excess = Math.Max(1, count - 3);
            return $"Section 4.1.2 — Excess Event Cards ({count} / 3): Inspect your hand below (pan/zoom map freely) and click '✕ DISCARD' on {excess} card{(excess == 1 ? "" : "s")}.";
        }
    }
    public bool IsMinistrySelectionPhase => _phase == "MinistrySelection" && _activePlayer == _selectedHumanFaction && !_isAiThinking && !_isBasicWarTileSetupOpen;
    public bool IsPlayEventPhase => _phase == "ActionRoundPlayEvent" && _activePlayer == _selectedHumanFaction && !_isAiThinking;
    public bool IsSpendApPhase => _phase == "ActionRoundSpendAp" && _activePlayer == _selectedHumanFaction && !_isAiThinking;

    public int RequiredMinistrySelections
    {
        get => _requiredMinistrySelections;
        private set
        {
            if (SetProperty(ref _requiredMinistrySelections, value))
                RaiseMinistrySelectionState();
        }
    }

    public int SelectedModalMinistryCount => SelectableMinistries.Count(c => c.IsSelectedInModal);
    public string MinistrySelectionCounterText => $"{SelectedModalMinistryCount} of {RequiredMinistrySelections} Selected";
    public string MinistrySelectionSubtitle => _isMinistryExchangeStep
        ? $"Turn {Turn} • {Era} Era (Step 7b) — Keep or Exchange {RequiredMinistrySelections} Face-Down Ministry Card(s) for {SelectedHumanFaction}"
        : $"Turn {Turn} • {Era} Era — Choose {RequiredMinistrySelections} Ministry Card(s) for {SelectedHumanFaction}";
    public bool CanConfirmMinistrySelection => IsMinistrySelectionPhase && (_isMinistryExchangeStep ? SelectedModalMinistryCount == RequiredMinistrySelections : (RequiredMinistrySelections > 0 && SelectedModalMinistryCount == RequiredMinistrySelections));

    public int DipAp { get => _dipAp; private set => SetProperty(ref _dipAp, value); }
    public int MilAp { get => _milAp; private set => SetProperty(ref _milAp, value); }
    public int EconAp { get => _econAp; private set => SetProperty(ref _econAp, value); }
    public bool HasActiveApPools { get => _hasActiveApPools; private set => SetProperty(ref _hasActiveApPools, value); }
    public string MajorApBadgeText { get => _majorApBadgeText; private set => SetProperty(ref _majorApBadgeText, value); }
    public string MinorApBadgeText { get => _minorApBadgeText; private set => SetProperty(ref _minorApBadgeText, value); }
    public bool IsMinorApUsed { get => _isMinorApUsed; private set => SetProperty(ref _isMinorApUsed, value); }
    public bool HasBonusAp { get => _hasBonusAp; private set => SetProperty(ref _hasBonusAp, value); }
    public string BonusApBadgeText { get => _bonusApBadgeText; private set => SetProperty(ref _bonusApBadgeText, value); }
    public string DipApRoleLabel { get => _dipApRoleLabel; private set => SetProperty(ref _dipApRoleLabel, value); }
    public string EconApRoleLabel { get => _econApRoleLabel; private set => SetProperty(ref _econApRoleLabel, value); }
    public string MilApRoleLabel { get => _milApRoleLabel; private set => SetProperty(ref _milApRoleLabel, value); }
    public string GlobalDemandText { get => _globalDemandText; private set => SetProperty(ref _globalDemandText, value); }

    public int DrawDeckCount { get => _drawDeckCount; private set => SetProperty(ref _drawDeckCount, value); }
    public int DiscardPileCount { get => _discardPileCount; private set => SetProperty(ref _discardPileCount, value); }
    public int RemovedPileCount { get => _removedPileCount; private set => SetProperty(ref _removedPileCount, value); }
    public int OpponentHandCount { get => _opponentHandCount; private set => SetProperty(ref _opponentHandCount, value); }
    public string LastPlayedEventHeader { get => _lastPlayedEventHeader; private set => SetProperty(ref _lastPlayedEventHeader, value); }
    public string LastPlayedEventSummary { get => _lastPlayedEventSummary; private set => SetProperty(ref _lastPlayedEventSummary, value); }

    public bool IsAiEventPreviewVisible { get => _isAiEventPreviewVisible; private set => SetProperty(ref _isAiEventPreviewVisible, value); }
    public string AiEventPreviewTitle { get => _aiEventPreviewTitle; private set => SetProperty(ref _aiEventPreviewTitle, value); }
    public string AiEventPreviewFaction
    {
        get => _aiEventPreviewFaction;
        private set
        {
            if (SetProperty(ref _aiEventPreviewFaction, value))
            {
                OnPropertyChanged(nameof(IsAiEventPreviewBritain));
                OnPropertyChanged(nameof(IsAiEventPreviewFrance));
            }
        }
    }
    public bool IsAiEventPreviewBritain => _aiEventPreviewFaction == "Britain";
    public bool IsAiEventPreviewFrance => _aiEventPreviewFaction == "France";
    public string AiEventPreviewFactionBadge { get => _aiEventPreviewFactionBadge; private set => SetProperty(ref _aiEventPreviewFactionBadge, value); }
    public string AiEventPreviewHalfText { get => _aiEventPreviewHalfText; private set => SetProperty(ref _aiEventPreviewHalfText, value); }
    public BitmapImage? AiEventPreviewImage
    {
        get => _aiEventPreviewImage;
        private set
        {
            if (SetProperty(ref _aiEventPreviewImage, value))
                OnPropertyChanged(nameof(HasAiEventPreviewImage));
        }
    }
    public bool HasAiEventPreviewImage => _aiEventPreviewImage is not null;

    public string BritainSummary => $"BR  TP:{_brTp}  Debt:{_brDebt}/{_brDebtLimit}  Navy:{_brNavyBox}  WarT:{_brBonusWarTiles}";
    public string FranceSummary => $"FR  TP:{_frTp}  Debt:{_frDebt}/{_frDebtLimit}  Navy:{_frNavyBox}  WarT:{_frBonusWarTiles}";
    public int HumanTreatyPoints => _selectedHumanFaction == "Britain" ? _brTp : _frTp;

    public bool IsPileModalOpen { get => _isPileModalOpen; set => SetProperty(ref _isPileModalOpen, value); }
    public string PileModalTitle { get => _pileModalTitle; private set => SetProperty(ref _pileModalTitle, value); }

    public bool HasPendingWarBox { get => _hasPendingWarBox; private set => SetProperty(ref _hasPendingWarBox, value); }
    public string PendingWarAbbreviation { get => _pendingWarAbbreviation; private set => SetProperty(ref _pendingWarAbbreviation, value); }
    public string PendingWarFullName { get => _pendingWarFullName; private set => SetProperty(ref _pendingWarFullName, value); }

    public bool IsWarTileModalOpen { get => _isWarTileModalOpen; set => SetProperty(ref _isWarTileModalOpen, value); }
    public string WarTileModalTitle { get => _warTileModalTitle; private set => SetProperty(ref _warTileModalTitle, value); }
    public string WarTileModalSubtitle { get => _warTileModalSubtitle; private set => SetProperty(ref _warTileModalSubtitle, value); }

    public bool IsBasicWarTileSetupOpen
    {
        get => _isBasicWarTileSetupOpen;
        private set
        {
            if (SetProperty(ref _isBasicWarTileSetupOpen, value))
            {
                OnPropertyChanged(nameof(IsMinistrySelectionPhase));
                OnPropertyChanged(nameof(IsMinistryModalVisible));
                OnPropertyChanged(nameof(IsMinistryModalMinimizedBannerVisible));
                OnPropertyChanged(nameof(IsEventHandDiscardPhase));
            }
        }
    }

    public string BasicWarSetupTitle
    {
        get => _basicWarSetupTitle;
        private set => SetProperty(ref _basicWarSetupTitle, value);
    }

    public string BasicWarSetupSubtitle
    {
        get => _basicWarSetupSubtitle;
        private set => SetProperty(ref _basicWarSetupSubtitle, value);
    }

    public string BasicWarSetupProgressText
    {
        get => _basicWarSetupProgressText;
        private set => SetProperty(ref _basicWarSetupProgressText, value);
    }

    public bool BasicWarSetupIsComplete
    {
        get => _basicWarSetupIsComplete;
        private set
        {
            if (SetProperty(ref _basicWarSetupIsComplete, value))
                OnPropertyChanged(nameof(BasicWarSetupIsPicking));
        }
    }

    public bool BasicWarSetupIsPicking => !BasicWarSetupIsComplete;

    public bool IsBonusWarTilePlacementOpen
    {
        get => _isBonusWarTilePlacementOpen;
        private set => SetProperty(ref _isBonusWarTilePlacementOpen, value);
    }

    public bool IsOpponentWarTileRemovalOpen
    {
        get => _isOpponentWarTileRemovalOpen;
        private set => SetProperty(ref _isOpponentWarTileRemovalOpen, value);
    }

    public string OpponentWarTileRemovalTitle
    {
        get => _opponentWarTileRemovalTitle;
        private set => SetProperty(ref _opponentWarTileRemovalTitle, value);
    }

    public string OpponentWarTileRemovalPrompt
    {
        get => _opponentWarTileRemovalPrompt;
        private set => SetProperty(ref _opponentWarTileRemovalPrompt, value);
    }

    public bool IsBonusWarTilePicked
    {
        get => _isBonusWarTilePicked;
        private set
        {
            if (SetProperty(ref _isBonusWarTilePicked, value))
                OnPropertyChanged(nameof(IsBonusWarTileUnpicked));
        }
    }

    public bool IsBonusWarTileUnpicked => !IsBonusWarTilePicked;

    public string PendingBonusWarTileTitle
    {
        get => _pendingBonusWarTileTitle;
        private set => SetProperty(ref _pendingBonusWarTileTitle, value);
    }

    public string PendingBonusWarTileSubtitle
    {
        get => _pendingBonusWarTileSubtitle;
        private set => SetProperty(ref _pendingBonusWarTileSubtitle, value);
    }

    public string PendingBonusWarTileName
    {
        get => _pendingBonusWarTileName;
        private set => SetProperty(ref _pendingBonusWarTileName, value);
    }

    public string PendingBonusWarTileStrengthText
    {
        get => _pendingBonusWarTileStrengthText;
        private set => SetProperty(ref _pendingBonusWarTileStrengthText, value);
    }

    public string PendingBonusWarTileEffectText
    {
        get => _pendingBonusWarTileEffectText;
        private set
        {
            if (SetProperty(ref _pendingBonusWarTileEffectText, value))
                OnPropertyChanged(nameof(HasPendingBonusWarTileEffect));
        }
    }

    public bool HasPendingBonusWarTileEffect => !string.IsNullOrWhiteSpace(_pendingBonusWarTileEffectText);

    public BitmapImage? PendingBonusWarTileImage
    {
        get => _pendingBonusWarTileImage;
        private set
        {
            if (SetProperty(ref _pendingBonusWarTileImage, value))
                OnPropertyChanged(nameof(HasPendingBonusWarTileImage));
        }
    }

    public bool HasPendingBonusWarTileImage => _pendingBonusWarTileImage is not null;

    public bool IsBumpStepActive
    {
        get => _isBumpStepActive;
        private set => SetProperty(ref _isBumpStepActive, value);
    }

    public string BumpSourceTheaterName
    {
        get => _bumpSourceTheaterName;
        private set => SetProperty(ref _bumpSourceTheaterName, value);
    }

    public bool CanConfirmBumpPlacement =>
        !_isAiThinking
        && _selectedBumpSourceTheaterIdx.HasValue
        && _selectedBumpTileIdx.HasValue
        && _selectedBumpRelocateTheaterIdx.HasValue;

    public bool HasActiveWarResolution
    {
        get => _hasActiveWarResolution;
        private set
        {
            if (SetProperty(ref _hasActiveWarResolution, value))
            {
                OnPropertyChanged(nameof(IsWarResolutionModalOpen));
                OnPropertyChanged(nameof(IsWarModalMinimizedBannerVisible));
            }
        }
    }

    public bool IsWarModalMinimized
    {
        get => _isWarModalMinimized;
        set
        {
            if (SetProperty(ref _isWarModalMinimized, value))
            {
                OnPropertyChanged(nameof(IsWarResolutionModalOpen));
                OnPropertyChanged(nameof(IsWarModalMinimizedBannerVisible));
                OnPropertyChanged(nameof(WarModalPeekButtonText));
            }
        }
    }

    public bool IsWarResolutionModalOpen => _hasActiveWarResolution && !_isWarModalMinimized;
    public bool IsWarModalMinimizedBannerVisible => _hasActiveWarResolution && _isWarModalMinimized;
    public string WarModalPeekButtonText => _isWarModalMinimized ? "Return to War Sheet" : "Peek Map";

    public string WarResTitle
    {
        get => _warResTitle;
        private set => SetProperty(ref _warResTitle, value);
    }

    public string WarResVpSummary
    {
        get => _warResVpSummary;
        private set => SetProperty(ref _warResVpSummary, value);
    }

    public string WarResPhaseStatus
    {
        get => _warResPhaseStatus;
        private set => SetProperty(ref _warResPhaseStatus, value);
    }

    public bool IsWarConquestActive
    {
        get => _isWarConquestActive;
        private set => SetProperty(ref _isWarConquestActive, value);
    }

    public string WarConquestHeader
    {
        get => _warConquestHeader;
        private set => SetProperty(ref _warConquestHeader, value);
    }

    public bool IsWarCasualtyChoiceActive
    {
        get => _isWarCasualtyChoiceActive;
        private set => SetProperty(ref _isWarCasualtyChoiceActive, value);
    }

    public string WarCasualtyHeader
    {
        get => _warCasualtyHeader;
        private set => SetProperty(ref _warCasualtyHeader, value);
    }

    public string WarCasualtyPrompt
    {
        get => _warCasualtyPrompt;
        private set => SetProperty(ref _warCasualtyPrompt, value);
    }

    public bool IsWarAwiRewardActive
    {
        get => _isWarAwiRewardActive;
        private set => SetProperty(ref _isWarAwiRewardActive, value);
    }

    public string WarAwiRewardHeader
    {
        get => _warAwiRewardHeader;
        private set => SetProperty(ref _warAwiRewardHeader, value);
    }

    public string WarAwiRewardPrompt
    {
        get => _warAwiRewardPrompt;
        private set => SetProperty(ref _warAwiRewardPrompt, value);
    }

    public bool HasWarAwiTerritoryOptions => WarAwiTerritoryOptions.Count > 0;
    public bool HasWarAwiFortOptions => WarAwiFortOptions.Count > 0;

    public bool IsWarConquestRefusalActive
    {
        get => _isWarConquestRefusalActive;
        private set => SetProperty(ref _isWarConquestRefusalActive, value);
    }

    public string WarConquestRefusalHeader
    {
        get => _warConquestRefusalHeader;
        private set => SetProperty(ref _warConquestRefusalHeader, value);
    }

    public string WarConquestRefusalPrompt
    {
        get => _warConquestRefusalPrompt;
        private set => SetProperty(ref _warConquestRefusalPrompt, value);
    }

    public string WarConquestRefuseButtonText
    {
        get => _warConquestRefuseButtonText;
        private set => SetProperty(ref _warConquestRefuseButtonText, value);
    }

    public string WarConquestCedeButtonText
    {
        get => _warConquestCedeButtonText;
        private set => SetProperty(ref _warConquestCedeButtonText, value);
    }

    public bool CanAdvanceWarTheater
    {
        get => _canAdvanceWarTheater;
        private set => SetProperty(ref _canAdvanceWarTheater, value);
    }

    public string AdvanceWarTheaterButtonText
    {
        get => _advanceWarTheaterButtonText;
        private set => SetProperty(ref _advanceWarTheaterButtonText, value);
    }

    public bool HasActiveScoringModal
    {
        get => _hasActiveScoringModal;
        private set
        {
            if (SetProperty(ref _hasActiveScoringModal, value))
            {
                OnPropertyChanged(nameof(IsScoringModalOpen));
                OnPropertyChanged(nameof(IsScoringModalMinimizedBannerVisible));
            }
        }
    }

    public bool IsScoringModalMinimized
    {
        get => _isScoringModalMinimized;
        set
        {
            if (SetProperty(ref _isScoringModalMinimized, value))
            {
                OnPropertyChanged(nameof(IsScoringModalOpen));
                OnPropertyChanged(nameof(IsScoringModalMinimizedBannerVisible));
                OnPropertyChanged(nameof(ScoringPeekButtonText));
            }
        }
    }

    public bool IsScoringModalOpen => _hasActiveScoringModal && !_isScoringModalMinimized;
    public bool IsScoringModalMinimizedBannerVisible => _hasActiveScoringModal && _isScoringModalMinimized;
    public string ScoringPeekButtonText => _isScoringModalMinimized ? "Return to Scoring Summary" : "Peek Map";

    public bool IsScoringAuditExpanded
    {
        get => _isScoringAuditExpanded;
        set
        {
            if (SetProperty(ref _isScoringAuditExpanded, value))
                OnPropertyChanged(nameof(ScoringAuditToggleButtonText));
        }
    }

    public string ScoringAuditToggleButtonText => _isScoringAuditExpanded ? "Hide Audit Tally" : "Audit Tally";

    public string ScoringPrestigeBritainAuditText
    {
        get => _scoringPrestigeBritainAuditText;
        private set => SetProperty(ref _scoringPrestigeBritainAuditText, value);
    }

    public string ScoringPrestigeFranceAuditText
    {
        get => _scoringPrestigeFranceAuditText;
        private set => SetProperty(ref _scoringPrestigeFranceAuditText, value);
    }

    public bool IsMinistryModalMinimized
    {
        get => _isMinistryModalMinimized;
        set
        {
            if (SetProperty(ref _isMinistryModalMinimized, value))
            {
                OnPropertyChanged(nameof(IsMinistryModalVisible));
                OnPropertyChanged(nameof(IsMinistryModalMinimizedBannerVisible));
            }
        }
    }

    public bool IsMinistryModalVisible => IsMinistrySelectionPhase && !_isMinistryModalMinimized;
    public bool IsMinistryModalMinimizedBannerVisible => IsMinistrySelectionPhase && _isMinistryModalMinimized;
    public bool HasPlayerHandCards => PlayerHand.Count > 0;

    public string ScoringModalTitle
    {
        get => _scoringModalTitle;
        private set => SetProperty(ref _scoringModalTitle, value);
    }

    public string ScoringModalVpSummary
    {
        get => _scoringModalVpSummary;
        private set => SetProperty(ref _scoringModalVpSummary, value);
    }

    public string ScoringModalTrackSummary
    {
        get => _scoringModalTrackSummary;
        private set => SetProperty(ref _scoringModalTrackSummary, value);
    }

    public string ScoringPrestigeHeader
    {
        get => _scoringPrestigeHeader;
        private set => SetProperty(ref _scoringPrestigeHeader, value);
    }

    public string ScoringPrestigeOutcome
    {
        get => _scoringPrestigeOutcome;
        private set => SetProperty(ref _scoringPrestigeOutcome, value);
    }

    public bool IsScoringPrestigeBritainWinner => string.Equals(_scoringPrestigeWinner, "Britain", StringComparison.OrdinalIgnoreCase);
    public bool IsScoringPrestigeFranceWinner => string.Equals(_scoringPrestigeWinner, "France", StringComparison.OrdinalIgnoreCase);

    public string ScoringContinueButtonText
    {
        get => _scoringContinueButtonText;
        private set => SetProperty(ref _scoringContinueButtonText, value);
    }

    public bool HasScoringPostNotes => ScoringPostNotes.Count > 0;

    public bool IsEventTargetModalOpen { get => _isEventTargetModalOpen; set => SetProperty(ref _isEventTargetModalOpen, value); }
    public string EventTargetModalTitle { get => _eventTargetModalTitle; private set => SetProperty(ref _eventTargetModalTitle, value); }
    public string EventTargetModalSubtitle { get => _eventTargetModalSubtitle; private set => SetProperty(ref _eventTargetModalSubtitle, value); }

    public bool IsHandDrawerOpen
    {
        get => _isHandDrawerOpen;
        set
        {
            if (SetProperty(ref _isHandDrawerOpen, value))
                OnPropertyChanged(nameof(HandDrawerToggleToolTip));
        }
    }

    public bool IsHandPoppedOut
    {
        get => _isHandPoppedOut;
        set
        {
            if (SetProperty(ref _isHandPoppedOut, value))
            {
                if (!value)
                    IsHandDrawerOpen = true;
                OnPropertyChanged(nameof(IsHandDocked));
                OnPropertyChanged(nameof(HandPopoutButtonText));
                OnPropertyChanged(nameof(HandPopoutToolTip));
            }
        }
    }

    public bool IsHandDocked => !_isHandPoppedOut;
    public string HandDrawerToggleToolTip => _isHandDrawerOpen ? "Collapse Event Hand drawer to the left" : "Expand Event Hand drawer";
    public string HandPopoutButtonText => _isHandPoppedOut ? "Dock" : "Pop Out";
    public string HandPopoutToolTip => _isHandPoppedOut ? "Dock Event Hand back into the main window" : "Pop Event Hand out into a floating window";

    public bool IsAiApAuditOpen
    {
        get => _isAiApAuditOpen;
        set => SetProperty(ref _isAiApAuditOpen, value);
    }

    public bool IsTheaterDetailOpen
    {
        get => _isTheaterDetailOpen;
        set => SetProperty(ref _isTheaterDetailOpen, value);
    }

    public TheaterDetailViewModel? SelectedTheaterDetail
    {
        get => _selectedTheaterDetail;
        private set => SetProperty(ref _selectedTheaterDetail, value);
    }

    public bool HasLiveScoringStatus
    {
        get => _hasLiveScoringStatus;
        private set => SetProperty(ref _hasLiveScoringStatus, value);
    }

    public string LiveScoringProjectedNetText
    {
        get => _liveScoringProjectedNetText;
        private set => SetProperty(ref _liveScoringProjectedNetText, value);
    }

    public bool IsLiveScoringNetBritain => _liveScoringNetVpDelta < 0;
    public bool IsLiveScoringNetFrance => _liveScoringNetVpDelta > 0;

    public string LivePrestigeLabel
    {
        get => _livePrestigeLabel;
        private set => SetProperty(ref _livePrestigeLabel, value);
    }

    public int LivePrestigeBritainCount
    {
        get => _livePrestigeBritainCount;
        private set => SetProperty(ref _livePrestigeBritainCount, value);
    }

    public int LivePrestigeFranceCount
    {
        get => _livePrestigeFranceCount;
        private set => SetProperty(ref _livePrestigeFranceCount, value);
    }

    public string LivePrestigeWinnerBadgeText
    {
        get => _livePrestigeWinnerBadgeText;
        private set => SetProperty(ref _livePrestigeWinnerBadgeText, value);
    }

    public bool IsLivePrestigeBritainWinner => string.Equals(_livePrestigeWinner, "Britain", StringComparison.OrdinalIgnoreCase);
    public bool IsLivePrestigeFranceWinner => string.Equals(_livePrestigeWinner, "France", StringComparison.OrdinalIgnoreCase);

    public string LivePrestigeToolTip
    {
        get => _livePrestigeToolTip;
        private set => SetProperty(ref _livePrestigeToolTip, value);
    }

    public bool ShowAllFactionsInApAudit
    {
        get => _showAllFactionsInApAudit;
        set
        {
            if (SetProperty(ref _showAllFactionsInApAudit, value))
                RebuildAiApAuditRounds();
        }
    }

    public string AiApAuditCountSummary => AiApAuditRounds.Count == 1
        ? "1 Round"
        : $"{AiApAuditRounds.Count} Rounds";
    public bool HasNoAiApAuditRounds => AiApAuditRounds.Count == 0;

    public BitmapImage? BoardMapImage
    {
        get => _boardMapImage;
        private set => SetProperty(ref _boardMapImage, value);
    }

    public BitmapImage? CardBackImage
    {
        get => _cardBackImage;
        private set
        {
            if (SetProperty(ref _cardBackImage, value))
                OnPropertyChanged(nameof(HasCardBackImage));
        }
    }
    public bool HasCardBackImage => _cardBackImage is not null;

    public BitmapImage? LastPlayedEventImage
    {
        get => _lastPlayedEventImage;
        private set
        {
            if (SetProperty(ref _lastPlayedEventImage, value))
                OnPropertyChanged(nameof(HasLastPlayedEventImage));
        }
    }
    public bool HasLastPlayedEventImage => _lastPlayedEventImage is not null;

    // --- Observable Collections for 3-Pane Views ---
    public ObservableCollection<BoardSpaceViewModel> BoardSpaces { get; } = new();
    public ObservableCollection<CardViewModel> PlayerHand { get; } = new();
    public ObservableCollection<CardViewModel> ActiveMinistries { get; } = new();
    public ObservableCollection<CardViewModel> OpponentActiveMinistries { get; } = new();
    public ObservableCollection<CardViewModel> SelectableMinistries { get; } = new();
    public ObservableCollection<TileViewModel> AvailableTiles { get; } = new();
    public ObservableCollection<TileViewModel> UsedTiles { get; } = new();
    public ObservableCollection<TileViewModel> TurnTilesAll { get; } = new();
    public ObservableCollection<TileViewModel> TurnTilesTopRow { get; } = new();
    public ObservableCollection<TileViewModel> TurnTilesBottomRow { get; } = new();
    public ObservableCollection<AdvantageTileViewModel> HumanAdvantages { get; } = new();
    public ObservableCollection<AdvantageTileViewModel> OpponentAdvantages { get; } = new();
    public ObservableCollection<TileViewModel> ActiveGlobalDemandTiles { get; } = new();
    public ObservableCollection<TileViewModel> TurnTrackJacobiteMarkers { get; } = new();
    public bool HasTurnTrackJacobiteMarkers => TurnTrackJacobiteMarkers.Count > 0;
    public ObservableCollection<CardViewModel> DiscardPileCards { get; } = new();
    public ObservableCollection<CardViewModel> RemovedPileCards { get; } = new();
    public ObservableCollection<CardViewModel> PileModalCards { get; } = new();
    public ObservableCollection<WarTheaterSlotViewModel> PendingWarTheaters { get; } = new();
    public ObservableCollection<WarTileVisualViewModel> WarTileModalItems { get; } = new();
    public ObservableCollection<FaceDownWarTileSlotViewModel> BasicWarSetupFaceDownTiles { get; } = new();
    public ObservableCollection<BasicWarTheaterProgressViewModel> BasicWarSetupTheaters { get; } = new();
    public ObservableCollection<FaceDownWarTileSlotViewModel> BonusWarFaceDownPool { get; } = new();
    public ObservableCollection<BonusWarTheaterOptionViewModel> BonusWarTheaterOptions { get; } = new();
    public ObservableCollection<OpponentBonusWarTileOptionViewModel> OpponentWarTileRemovalOptions { get; } = new();
    public ObservableCollection<RegionalAwardScoreItemViewModel> LiveScoringRegionalAwards { get; } = new();
    public ObservableCollection<GlobalDemandScoreItemViewModel> LiveScoringGlobalDemands { get; } = new();
    public ObservableCollection<BumpIncumbentTileOptionViewModel> BumpIncumbentTiles { get; } = new();
    public ObservableCollection<RelocateDestinationOptionViewModel> BumpRelocateDestinations { get; } = new();
    public ObservableCollection<WarTheaterResolutionItemViewModel> WarResolutionTheaters { get; } = new();
    public ObservableCollection<WarConquestTargetItemViewModel> WarConquestTargets { get; } = new();
    public ObservableCollection<WarTileCasualtyOptionItemViewModel> WarCasualtyOptions { get; } = new();
    public ObservableCollection<WarAwiOptionItemViewModel> WarAwiTerritoryOptions { get; } = new();
    public ObservableCollection<WarAwiOptionItemViewModel> WarAwiFortOptions { get; } = new();
    public ObservableCollection<RegionalAwardScoreItemViewModel> ScoringRegionalAwards { get; } = new();
    public ObservableCollection<GlobalDemandScoreItemViewModel> ScoringGlobalDemands { get; } = new();
    public ObservableCollection<string> ScoringPostNotes { get; } = new();
    public ObservableCollection<EventTargetChoiceViewModel> EventTargetChoices { get; } = new();
    public ObservableCollection<AiApAuditRoundViewModel> AiApAuditRounds { get; } = new();
    public ObservableCollection<string> ActionLog { get; } = new();

    public event Action? ReturnToTitleScreenRequested;

    // --- Commands ---
    public AsyncRelayCommand NewGameCommand { get; }
    public RelayCommand SaveGameCommand { get; }
    public AsyncRelayCommand LoadGameCommand { get; }
    public AsyncRelayCommand ResumeAutosaveCommand { get; }
    public RelayCommand ReturnToTitleScreenCommand { get; }
    public AsyncRelayCommand EndActionRoundCommand { get; }
    public AsyncRelayCommand SkipEventCommand { get; }
    public AsyncRelayCommand ConstructSquadronCommand { get; }
    public AsyncRelayCommand BuyBonusWarTileCommand { get; }
    public AsyncRelayCommand ReduceDebtCommand { get; }
    public AsyncRelayCommand TakeDebtCommand { get; }
    public AsyncRelayCommand TakeDebtDipCommand { get; }
    public AsyncRelayCommand TakeDebtEconCommand { get; }
    public AsyncRelayCommand TakeDebtMilCommand { get; }
    public AsyncRelayCommand TakeDebtMajorApCommand { get; }
    public AsyncRelayCommand TakeDebtMinorApCommand { get; }
    public AsyncRelayCommand SpendTpDipCommand { get; }
    public AsyncRelayCommand SpendTpEconCommand { get; }
    public AsyncRelayCommand SpendTpMilCommand { get; }
    public RelayCommand OpenDiscardPileCommand { get; }
    public RelayCommand OpenRemovedPileCommand { get; }
    public RelayCommand ClosePileModalCommand { get; }
    public RelayCommand CloseWarTileModalCommand { get; }
    public AsyncRelayCommand ConfirmBasicWarTileSetupCommand { get; }
    public AsyncRelayCommand ConfirmBumpPlacementCommand { get; }
    public RelayCommand CancelBumpSelectionCommand { get; }
    public AsyncRelayCommand AdvanceWarTheaterCommand { get; }
    public AsyncRelayCommand FinishWarConquestCommand { get; }
    public AsyncRelayCommand FinishWarAwiRewardCommand { get; }
    public AsyncRelayCommand RefuseWarConquestCommand { get; }
    public AsyncRelayCommand CedeWarConquestCommand { get; }
    public RelayCommand ToggleWarModalMinimizedCommand { get; }
    public AsyncRelayCommand ConfirmScoringCommand { get; }
    public RelayCommand ToggleScoringModalMinimizedCommand { get; }
    public RelayCommand ToggleScoringAuditCommand { get; }
    public RelayCommand ToggleMinistryModalMinimizedCommand { get; }
    public RelayCommand CloseEventTargetModalCommand { get; }
    public RelayCommand ToggleHandDrawerCommand { get; }
    public RelayCommand ToggleHandPopoutCommand { get; }
    public RelayCommand ToggleAiApAuditCommand { get; }
    public RelayCommand CloseTheaterDetailCommand { get; }
    public RelayCommand AdvanceAiPlaybackBeatCommand { get; }
    public AsyncRelayCommand ConfirmMinistrySelectionCommand { get; }

    public bool CanSaveGame => !_isAiThinking && _bridge is not null && !IsInDesignMode;
    public bool CanLoadGame => !_isAiThinking && _catalog is not null && !IsInDesignMode;
    public bool CanResumeAutosave => !_isAiThinking && _catalog is not null && HasAutosave && !IsInDesignMode;
    public bool CanEndActionRound => !_isAiThinking && HasLegalAction("EndActionRound");

    /// <summary>
    /// Disabled during automated smoke tests so test runs never overwrite the user's rolling autosave.
    /// </summary>
    internal bool EnableAutosave { get; set; } = true;

    /// <summary>
    /// Resolves the save directory: when running from a portable published folder containing a
    /// sibling <c>saves/</c> directory (or <c>portable.flag</c>), stores manual saves and rolling
    /// autosave right alongside the executable so they travel cleanly on USB/NAS; otherwise uses
    /// <c>%LocalAppData%\ImperialStruggle\Saves</c>.
    /// </summary>
    public static string SavesDirectoryPath
    {
        get
        {
            string baseDir = AppContext.BaseDirectory;
            string portableSavesDir = Path.Combine(baseDir, "saves");
            if (Directory.Exists(portableSavesDir) || File.Exists(Path.Combine(baseDir, "portable.flag")))
                return portableSavesDir;

            return Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ImperialStruggle",
                "Saves");
        }
    }

    public static string AutosaveFilePath =>
        Path.Combine(SavesDirectoryPath, "autosave_latest.json");

    public bool HasAutosave
    {
        get => _hasAutosave;
        private set
        {
            if (SetProperty(ref _hasAutosave, value))
            {
                OnPropertyChanged(nameof(CanResumeAutosave));
                ResumeAutosaveCommand.RaiseCanExecuteChanged();
            }
        }
    }

    public string ResumeAutosaveToolTip
    {
        get => _resumeAutosaveToolTip;
        private set => SetProperty(ref _resumeAutosaveToolTip, value);
    }
    public bool CanSkipEvent => !_isAiThinking && HasLegalAction("SkipEvent");
    public bool CanConstructSquadron => !_isAiThinking && HasLegalAction("ConstructSquadron");
    public bool CanBuyBonusWarTile => !_isAiThinking && HasLegalAction("BuyBonusWarTile");
    public bool CanReduceDebt => !_isAiThinking && HasLegalAction("ReduceDebt");
    public bool CanTakeDebt => !_isAiThinking && HasLegalAction("TakeDebtForAp");
    public bool CanTakeDebtDip => !_isAiThinking && HasTakeDebtLegalAction("Diplomacy");
    public bool CanTakeDebtEcon => !_isAiThinking && HasTakeDebtLegalAction("Economic");
    public bool CanTakeDebtMil => !_isAiThinking && HasTakeDebtLegalAction("Military");
    public bool CanTakeDebtMajorAp => !_isAiThinking && !string.IsNullOrEmpty(_activeMajorApType) && HasTakeDebtLegalAction(_activeMajorApType);
    public bool CanTakeDebtMinorAp => !_isAiThinking && !string.IsNullOrEmpty(_activeMinorApType) && HasTakeDebtLegalAction(_activeMinorApType);

    public string TakeDebtMajorButtonText
    {
        get => _takeDebtMajorButtonText;
        private set => SetProperty(ref _takeDebtMajorButtonText, value);
    }

    public string TakeDebtMinorButtonText
    {
        get => _takeDebtMinorButtonText;
        private set => SetProperty(ref _takeDebtMinorButtonText, value);
    }

    public string TakeDebtMajorToolTip
    {
        get => _takeDebtMajorToolTip;
        private set => SetProperty(ref _takeDebtMajorToolTip, value);
    }

    public string TakeDebtMinorToolTip
    {
        get => _takeDebtMinorToolTip;
        private set => SetProperty(ref _takeDebtMinorToolTip, value);
    }
    public bool CanSpendTpDip => !_isAiThinking && HasSpendTpLegalAction("Diplomacy");
    public bool CanSpendTpEcon => !_isAiThinking && HasSpendTpLegalAction("Economic");
    public bool CanSpendTpMil => !_isAiThinking && HasSpendTpLegalAction("Military");

    public bool IsTpDipEligible
    {
        get => _isTpDipEligible;
        private set
        {
            if (SetProperty(ref _isTpDipEligible, value))
                OnPropertyChanged(nameof(HasEligibleTpOptions));
        }
    }

    public bool IsTpEconEligible
    {
        get => _isTpEconEligible;
        private set
        {
            if (SetProperty(ref _isTpEconEligible, value))
                OnPropertyChanged(nameof(HasEligibleTpOptions));
        }
    }

    public bool IsTpMilEligible
    {
        get => _isTpMilEligible;
        private set
        {
            if (SetProperty(ref _isTpMilEligible, value))
                OnPropertyChanged(nameof(HasEligibleTpOptions));
        }
    }

    public bool HasEligibleTpOptions => IsTpDipEligible || IsTpEconEligible || IsTpMilEligible;

    public string SpendTpDipToolTip
    {
        get => _spendTpDipToolTip;
        private set => SetProperty(ref _spendTpDipToolTip, value);
    }

    public string SpendTpEconToolTip
    {
        get => _spendTpEconToolTip;
        private set => SetProperty(ref _spendTpEconToolTip, value);
    }

    public string SpendTpMilToolTip
    {
        get => _spendTpMilToolTip;
        private set => SetProperty(ref _spendTpMilToolTip, value);
    }

    public bool IsDebtDipEligible
    {
        get => _isDebtDipEligible;
        private set
        {
            if (SetProperty(ref _isDebtDipEligible, value))
                OnPropertyChanged(nameof(HasEligibleDebtOptions));
        }
    }

    public bool IsDebtEconEligible
    {
        get => _isDebtEconEligible;
        private set
        {
            if (SetProperty(ref _isDebtEconEligible, value))
                OnPropertyChanged(nameof(HasEligibleDebtOptions));
        }
    }

    public bool IsDebtMilEligible
    {
        get => _isDebtMilEligible;
        private set
        {
            if (SetProperty(ref _isDebtMilEligible, value))
                OnPropertyChanged(nameof(HasEligibleDebtOptions));
        }
    }

    public bool HasEligibleDebtOptions => IsDebtDipEligible || IsDebtEconEligible || IsDebtMilEligible;

    public string TakeDebtDipToolTip
    {
        get => _takeDebtDipToolTip;
        private set => SetProperty(ref _takeDebtDipToolTip, value);
    }

    public string TakeDebtEconToolTip
    {
        get => _takeDebtEconToolTip;
        private set => SetProperty(ref _takeDebtEconToolTip, value);
    }

    public string TakeDebtMilToolTip
    {
        get => _takeDebtMilToolTip;
        private set => SetProperty(ref _takeDebtMilToolTip, value);
    }

    public string BuildSquadronToolTip
    {
        get => _buildSquadronToolTip;
        private set => SetProperty(ref _buildSquadronToolTip, value);
    }

    private bool HasLegalAction(string type)
        => _activePlayer == _selectedHumanFaction && _snapshot.LegalActions.Any(a => a.Type == type);

    private bool HasTakeDebtLegalAction(string apType)
        => _activePlayer == _selectedHumanFaction
           && _snapshot.LegalActions.Any(a => a.Type == "TakeDebtForAp"
               && string.Equals(a.ApType, apType, StringComparison.OrdinalIgnoreCase));

    private bool HasSpendTpLegalAction(string apType)
        => _activePlayer == _selectedHumanFaction
           && _snapshot.LegalActions.Any(a => a.Type == "SpendTreatyPointForAp"
               && string.Equals(a.ApType, apType, StringComparison.OrdinalIgnoreCase));

    // -----------------------------------------------------------------------
    // Board Hitbox Construction (172 board spaces + Navy Box + 22 Advantages + 4 Awards)
    // -----------------------------------------------------------------------

    private void InitializeBoardHitboxes()
    {
        BoardSpaces.Clear();
        if (_catalog is null)
            return;

        // 1. All 172 detected spaces from data/spaces.json
        for (int i = 0; i < _catalog.Spaces.Spaces.Count; i++)
        {
            var meta = _catalog.Spaces.Spaces[i];
            int capturedIdx = i;
            var pts = new PointCollection();
            if (meta.PolygonPointsLocal is not null)
            {
                foreach (var pair in meta.PolygonPointsLocal)
                {
                    if (pair.Count >= 2)
                        pts.Add(new Point(pair[0], pair[1]));
                }
            }
            pts.Freeze();

            int? generalRecordsVal = null;
            int? peaceTurnNum = null;
            string? warTurnCode = null;
            bool isInitiativeBox = false;

            if (meta.SubCategory == "General_Records")
            {
                var parts = meta.Name.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                if (parts.Length > 0 && int.TryParse(parts[^1], out int parsedGr))
                    generalRecordsVal = parsedGr;
                else if (meta.Id.StartsWith("Space_") && int.TryParse(meta.Id["Space_".Length..], out int spaceNum) && spaceNum >= 113 && spaceNum <= 143)
                    generalRecordsVal = spaceNum - 113;
            }
            else if (meta.SubCategory == "Peace_Turn")
            {
                var parts = meta.Name.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                if (parts.Length > 0 && int.TryParse(parts[^1], out int parsedTurn))
                    peaceTurnNum = parsedTurn;
                else if (meta.Id.StartsWith("Space_") && int.TryParse(meta.Id["Space_".Length..], out int spaceNum) && spaceNum >= 144 && spaceNum <= 149)
                    peaceTurnNum = spaceNum - 143;
            }
            else if (meta.SubCategory == "War_Turn")
            {
                warTurnCode = meta.Id switch
                {
                    "Space_150" => "WSS",
                    "Space_151" => "WAS",
                    "Space_152" => "SEVENYEARS",
                    "Space_153" => "AWI",
                    _ => meta.Name.Contains("Spanish", StringComparison.OrdinalIgnoreCase) ? "WSS"
                       : meta.Name.Contains("Austrian", StringComparison.OrdinalIgnoreCase) ? "WAS"
                       : meta.Name.Contains("Seven", StringComparison.OrdinalIgnoreCase) ? "SEVENYEARS"
                       : "AWI"
                };
            }
            else if (meta.SubCategory == "Initiative" || meta.Id == "Space_154")
            {
                isInitiativeBox = true;
            }

            BoardSpaces.Add(new BoardSpaceViewModel
            {
                Id = meta.Id,
                SpaceIndex = capturedIdx,
                GeneralRecordsValue = generalRecordsVal,
                PeaceTurnNumber = peaceTurnNum,
                WarTurnCode = warTurnCode,
                IsInitiativeBox = isInitiativeBox,
                Name = meta.Name,
                Region = meta.Region,
                Category = meta.Category,
                SubCategory = meta.SubCategory,
                Shape = meta.Shape,
                ControlCost = meta.ControlCost,
                Commodity = meta.Commodity,
                Left = meta.Bounds.Left,
                Top = meta.Bounds.Top,
                Width = meta.Bounds.Width,
                Height = meta.Bounds.Height,
                PolygonPoints = pts,
                ClickCommand = new AsyncRelayCommand(() => OnSpaceClickedAsync(capturedIdx, null))
            });
        }

        // 2. Missing Vassal spaces: Navy Box, 22 Advantage Pentagons, 4 Region Award Boxes, 3 Global Demand Slots
        var gdSlots = _catalog.Spaces.MissingVassalSpaces
            .Where(mv => mv.Type == "Global_Demand_Tile_Slot")
            .OrderBy(mv => mv.Center.X)
            .Select(mv => new Point(mv.Center.X, mv.Center.Y))
            .ToList();
        if (gdSlots.Count > 0)
        {
            _globalDemandSlotCenters.Clear();
            _globalDemandSlotCenters.AddRange(gdSlots);
        }

        int advIndex = 0;
        foreach (var mv in _catalog.Spaces.MissingVassalSpaces)
        {
            if (mv.Type == "Box" && mv.Name == "Navy Box" && mv.Bounds is not null)
            {
                BoardSpaces.Add(new BoardSpaceViewModel
                {
                    Id = "Navy_Box",
                    IsNavyBox = true,
                    Name = "Navy Box",
                    Region = "Global",
                    Category = "Naval",
                    SubCategory = "NavyBox",
                    Shape = "Square",
                    Left = mv.Bounds.Left,
                    Top = mv.Bounds.Top,
                    Width = mv.Bounds.Width,
                    Height = mv.Bounds.Height,
                    ClickCommand = new AsyncRelayCommand(() =>
                    {
                        if (CanConstructSquadron) return ExecuteHumanActionAsync(new ActionDto { Type = "ConstructSquadron" });
                        return Task.CompletedTask;
                    })
                });
            }
            else if (mv.Type == "Advantage_Pentagon")
            {
                int capturedAdv = advIndex++;
                const double r = 64.0; // Pointy-top pentagon radius on 5100x3300 canvas
                var pentPts = BuildRegularPentagonLocal(r, out double w, out double h);
                string cleanAdvName = mv.Name.Replace(" (Advantage)", "").Trim();
                BoardSpaces.Add(new BoardSpaceViewModel
                {
                    Id = $"Adv_{capturedAdv + 1:00}",
                    AdvantageIndex = capturedAdv,
                    Name = cleanAdvName,
                    Region = mv.Region,
                    Category = "Advantage",
                    SubCategory = "Advantage",
                    Shape = "Pentagon",
                    Left = mv.Center.X - w / 2.0,
                    Top = mv.Center.Y - h / 2.0,
                    Width = w,
                    Height = h,
                    PolygonPoints = pentPts,
                    AdvantageFaceDownImageFile = mv.ImageFile,
                    AdvantageFaceUpImageFile = mv.FaceUpImageFile ?? AssetImageLoader.ResolveFaceUpAdvantagePath(mv.ImageFile),
                    AdvantageRulesText = !string.IsNullOrWhiteSpace(mv.RulesText) ? mv.RulesText : GetOfficialAdvantageRules(cleanAdvName),
                    AdvantageImage = AssetImageLoader.TryLoad(mv.ImageFile),
                    ClickCommand = new AsyncRelayCommand(() => OnSpaceClickedAsync(null, capturedAdv))
                });
            }
            else if (mv.Type == "Region_Award_Box")
            {
                const double aw = 216.0;
                const double ah = 216.0;
                BoardSpaces.Add(new BoardSpaceViewModel
                {
                    Id = $"Award_{mv.Region}",
                    IsAwardBox = true,
                    Name = mv.Name,
                    Region = mv.Region,
                    Category = "Award",
                    SubCategory = "Award",
                    Shape = "Square",
                    Left = mv.Center.X - aw / 2.0,
                    Top = mv.Center.Y - ah / 2.0,
                    Width = aw,
                    Height = ah,
                    ClickCommand = new RelayCommand(() => StatusBanner = $"{mv.Name}: scored at end of Peace Turn.")
                });
            }
        }
    }

    private static PointCollection CreateFrozenPoints(IEnumerable<Point> points)
    {
        var col = new PointCollection(points);
        col.Freeze();
        return col;
    }

    private static PointCollection BuildRegularPentagonLocal(double radius, out double width, out double height)
    {
        var raw = new List<Point>(5);
        double minX = double.MaxValue, maxX = double.MinValue;
        double minY = double.MaxValue, maxY = double.MinValue;
        for (int i = 0; i < 5; i++)
        {
            double rad = (-90.0 + i * 72.0) * Math.PI / 180.0;
            double x = radius * Math.Cos(rad);
            double y = radius * Math.Sin(rad);
            raw.Add(new Point(x, y));
            if (x < minX) minX = x;
            if (x > maxX) maxX = x;
            if (y < minY) minY = y;
            if (y > maxY) maxY = y;
        }
        width = maxX - minX;
        height = maxY - minY;
        return CreateFrozenPoints(raw.Select(p => new Point(p.X - minX, p.Y - minY)));
    }

    // -----------------------------------------------------------------------
    // Game Loop & Async AI Orchestration
    // -----------------------------------------------------------------------

    public async Task StartNewGameAsync(ulong? seedOverride = null)
    {
        if (IsInDesignMode || _catalog is null)
            return;

        _sessionGeneration++;
        _bridge?.Dispose();
        ulong seed = seedOverride ?? (ulong)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        _bridge = new RustEngineBridge(_dataDir, seed);
        _bridge.SetHumanFaction(SelectedHumanFaction);

        ActionLog.Clear();
        CancelAiEventPreview();
        LastPlayedEventHeader = "LAST PLAYED EVENT";
        LastPlayedEventSummary = "None yet";
        LastPlayedEventImage = null;
        _lastPlayedEventImageFile = null;
        AddLog($"New game started: Human = {SelectedHumanFaction}, AI = {OpponentFaction} ({SelectedDifficulty})");

        string json = _bridge.GetUiStateJson();
        ApplySnapshot(json);
        RaiseCommandStates();
        await AdvanceEngineAndAiTurnsAsync();
    }

    /// <summary>
    /// Writes a full Save Game JSON envelope (UI session state + Rust <c>export_save_json</c>) to disk.
    /// </summary>
    public void SaveGameToFile(string filePath)
    {
        if (_bridge is null)
            throw new InvalidOperationException("No active game session to save.");

        string? dir = Path.GetDirectoryName(filePath);
        if (!string.IsNullOrEmpty(dir))
            Directory.CreateDirectory(dir);

        string engineJson = _bridge.ExportSaveJson();
        using var doc = JsonDocument.Parse(engineJson);

        var envelope = new SavedGameFileDto
        {
            FormatVersion = 1,
            SavedAtUtc = DateTimeOffset.UtcNow.ToString("O"),
            HumanFaction = SelectedHumanFaction,
            AiDifficulty = SelectedDifficulty,
            LastPlayedEventHeader = LastPlayedEventHeader,
            LastPlayedEventSummary = LastPlayedEventSummary,
            LastPlayedEventImageFile = _lastPlayedEventImageFile,
            UiActionLog = ActionLog.ToList(),
            EngineSave = doc.RootElement.Clone()
        };

        string outJson = JsonSerializer.Serialize(envelope, new JsonSerializerOptions { WriteIndented = true });
        string tempPath = filePath + ".tmp";
        File.WriteAllText(tempPath, outJson);
        File.Move(tempPath, filePath, overwrite: true);
    }

    /// <summary>
    /// Loads a saved game JSON file (full WPF envelope or raw Rust <c>EngineSavePayload</c>) and
    /// restores the exact board, hands, ministries, war tiles, AP audit ledger, and Action Log.
    /// </summary>
    public async Task LoadGameFromFileAsync(string filePath)
    {
        if (IsInDesignMode || _catalog is null)
            return;
        if (!File.Exists(filePath))
            throw new FileNotFoundException("Save file not found.", filePath);

        string rawJson = File.ReadAllText(filePath);
        string engineSaveJson;
        SavedGameFileDto? envelope = null;

        using (var doc = JsonDocument.Parse(rawJson))
        {
            if (doc.RootElement.TryGetProperty("engine_save", out var engineProp) &&
                engineProp.ValueKind == JsonValueKind.Object)
            {
                envelope = JsonSerializer.Deserialize<SavedGameFileDto>(rawJson, JsonOpts);
                engineSaveJson = engineProp.GetRawText();
            }
            else
            {
                engineSaveJson = rawJson;
            }
        }

        if (_bridge is null)
            _bridge = new RustEngineBridge(_dataDir, 1);

        _bridge.ImportSaveJson(engineSaveJson);

        CancelAiEventPreview();
        IsEventTargetModalOpen = false;
        IsPileModalOpen = false;
        IsWarTileModalOpen = false;

        if (envelope is not null)
        {
            if (FactionOptions.Contains(envelope.HumanFaction))
                SelectedHumanFaction = envelope.HumanFaction;
            if (DifficultyOptions.Contains(envelope.AiDifficulty))
                SelectedDifficulty = envelope.AiDifficulty;

            LastPlayedEventHeader = string.IsNullOrWhiteSpace(envelope.LastPlayedEventHeader)
                ? "LAST PLAYED EVENT"
                : envelope.LastPlayedEventHeader;
            LastPlayedEventSummary = string.IsNullOrWhiteSpace(envelope.LastPlayedEventSummary)
                ? "None yet"
                : envelope.LastPlayedEventSummary;
            _lastPlayedEventImageFile = envelope.LastPlayedEventImageFile;
            LastPlayedEventImage = string.IsNullOrWhiteSpace(_lastPlayedEventImageFile)
                ? null
                : AssetImageLoader.TryLoad(_lastPlayedEventImageFile);

            ActionLog.Clear();
            foreach (string line in envelope.UiActionLog)
                ActionLog.Add(line);
        }

        _bridge.SetHumanFaction(SelectedHumanFaction);
        string uiJson = _bridge.GetUiStateJson();
        ApplySnapshot(uiJson);

        if (envelope is null || ActionLog.Count == 0)
        {
            ActionLog.Clear();
            for (int i = _snapshot.PublicLog.Count - 1; i >= 0; i--)
                ActionLog.Add(_snapshot.PublicLog[i]);
        }

        AddLog($"Loaded saved game: {Path.GetFileName(filePath)} (T{Turn} AR{ActionRound}, {Phase})");
        RaiseCommandStates();

        if (_snapshot.State.Phase != "GameOver"
            && (_snapshot.State.ActivePlayer != _selectedHumanFaction
                || _snapshot.State.Phase is "TurnSetup" or "Scoring" or "WarResolution"
                || (_snapshot.State.Phase == "ActionRoundPlayEvent"
                    && !_snapshot.LegalActions.Any(a => a.Type == "PlayEventCard")
                    && _snapshot.LegalActions.Any(a => a.Type == "SkipEvent"))))
        {
            await AdvanceEngineAndAiTurnsAsync();
        }
        else if (_snapshot.State.Phase == "GameOver")
        {
            StatusBanner = $"GAME OVER — Winner: {_snapshot.State.Winner} (Final VP: {_snapshot.State.Vp})";
        }
        else
        {
            StatusBanner = BuildHumanPromptBanner();
        }
    }

    /// <summary>
    /// Saves the active session directly into <see cref="SavesDirectoryPath"/> with a descriptive filename
    /// (and updates the rolling autosave if enabled), returning the written path for confirmation UI.
    /// </summary>
    public string SaveGameToSavesFolder()
    {
        if (!CanSaveGame)
            throw new InvalidOperationException("No active game session available to save.");

        Directory.CreateDirectory(SavesDirectoryPath);
        string fileName = $"ImperialStruggle_T{Turn}_AR{ActionRound}_{SelectedHumanFaction}.json";
        string targetPath = Path.Combine(SavesDirectoryPath, fileName);
        SaveGameToFile(targetPath);
        if (EnableAutosave)
        {
            SaveGameToFile(AutosaveFilePath);
            RefreshAutosaveStatus();
        }
        AddLog($"Saved game to {fileName}");
        StatusBanner = $"Game saved: {fileName}";
        return targetPath;
    }

    private void SaveGameViaDialog()
    {
        if (!CanSaveGame)
            return;

        try
        {
            Directory.CreateDirectory(SavesDirectoryPath);
            var dlg = new Microsoft.Win32.SaveFileDialog
            {
                Title = "Save Imperial Struggle Game",
                InitialDirectory = SavesDirectoryPath,
                Filter = "Imperial Struggle Save (*.json)|*.json|All Files (*.*)|*.*",
                DefaultExt = ".json",
                FileName = $"ImperialStruggle_T{Turn}_AR{ActionRound}_{SelectedHumanFaction}.json"
            };
            if (dlg.ShowDialog() == true)
            {
                SaveGameToFile(dlg.FileName);
                AddLog($"Saved game to {Path.GetFileName(dlg.FileName)}");
                StatusBanner = $"Game saved: {Path.GetFileName(dlg.FileName)}";
            }
        }
        catch (Exception ex)
        {
            StatusBanner = $"Save failed: {ex.Message}";
        }
    }

    private async Task LoadGameViaDialogAsync()
    {
        if (!CanLoadGame)
            return;

        try
        {
            Directory.CreateDirectory(SavesDirectoryPath);
            var dlg = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Load Imperial Struggle Game",
                InitialDirectory = SavesDirectoryPath,
                Filter = "Imperial Struggle Save (*.json)|*.json|All Files (*.*)|*.*",
                DefaultExt = ".json"
            };
            if (dlg.ShowDialog() == true)
            {
                await LoadGameFromFileAsync(dlg.FileName);
            }
        }
        catch (Exception ex)
        {
            StatusBanner = $"Load failed: {ex.Message}";
        }
    }

    private async Task ResumeAutosaveAsync()
    {
        if (!CanResumeAutosave)
            return;

        try
        {
            await LoadGameFromFileAsync(AutosaveFilePath);
        }
        catch (Exception ex)
        {
            StatusBanner = $"Resume Autosave failed: {ex.Message}";
            RefreshAutosaveStatus();
        }
    }

    private void WriteRollingAutosaveSafe()
    {
        if (!EnableAutosave || IsInDesignMode || _bridge is null || _snapshot.State.Phase == "GameOver")
            return;

        try
        {
            SaveGameToFile(AutosaveFilePath);
            RefreshAutosaveStatus();
        }
        catch
        {
            // Never interrupt active gameplay if autosave storage is temporarily locked.
        }
    }

    private void RefreshAutosaveStatus()
    {
        if (IsInDesignMode)
            return;

        try
        {
            bool exists = File.Exists(AutosaveFilePath);
            HasAutosave = exists;
            if (exists)
            {
                var ts = File.GetLastWriteTime(AutosaveFilePath);
                ResumeAutosaveToolTip = $"Resume rolling autosave (saved {ts:yyyy-MM-dd HH:mm:ss})";
            }
            else
            {
                ResumeAutosaveToolTip = "No autosave available yet";
            }
        }
        catch
        {
            HasAutosave = false;
        }
    }

    public string OpponentFaction => SelectedHumanFaction == "Britain" ? "France" : "Britain";
    public IReadOnlyList<string> EnginePublicLog => _snapshot.PublicLog;
    public UiStateSnapshotDto CurrentSnapshot => _snapshot;

    public async Task ExecuteHumanActionAsync(ActionDto action)
    {
        if (_bridge is null || _isAiThinking)
            return;

        try
        {
            var beforeSnap = _snapshot;
            string actionJson = JsonSerializer.Serialize(action, JsonOpts);
            string nextJson = _bridge.ApplyActionJson(actionJson);
            RecordEventIfPlayed(action, beforeSnap.State.ActivePlayer, isAiPlay: false);
            ApplySnapshot(nextJson);
            LogHumanAction(action, beforeSnap, _snapshot);
            LogNewlyRevealedMinistries(beforeSnap, _snapshot);
            await AdvanceEngineAndAiTurnsAsync();
        }
        catch (Exception ex)
        {
            StatusBanner = $"Action failed: {ex.Message}";
        }
    }

    private async Task OnSpaceClickedAsync(int? spaceIdx, int? advantageIdx)
    {
        if (_isAiThinking)
            return;

        if (_activePlayer != _selectedHumanFaction)
        {
            StatusBanner = $"Waiting for {_activePlayer} to complete their turn.";
            return;
        }

        if (advantageIdx.HasValue)
        {
            if (_legalAdvantageActions.TryGetValue(advantageIdx.Value, out var advAction))
            {
                await ExecuteHumanActionAsync(advAction);
                return;
            }
            StatusBanner = ExplainInvalidAdvantageClick(advantageIdx.Value);
            return;
        }

        if (spaceIdx.HasValue)
        {
            if (_legalSpaceActions.TryGetValue(spaceIdx.Value, out var list) && list.Count > 0)
            {
                // If multiple DeploySquadron sources are legal (e.g., Navy Box 3 MP vs On-Map Relocate 2 MP),
                // let the human player choose the source Squadron cleanly in the modal!
                var deployActs = list.Where(a => a.Type == "DeploySquadron").ToList();
                if (deployActs.Count > 1 && !list.Any(a => a.Type is "SelectWarTileCasualty" or "SpendWarConquestPoint" or "ShiftSpace" or "BuildOrRepairFort"))
                {
                    OpenSquadronDeploySourceModal(spaceIdx.Value, deployActs);
                    return;
                }

                // Prioritize War Casualty / War Conquest / ShiftSpace / BuildOrRepairFort / DeploySquadron / RemoveConflict
                var preferred = list.FirstOrDefault(a => a.Type == "SelectWarTileCasualty")
                    ?? list.FirstOrDefault(a => a.Type == "SpendWarConquestPoint")
                    ?? list.FirstOrDefault(a => a.Type == "ShiftSpace")
                    ?? list.FirstOrDefault(a => a.Type == "BuildOrRepairFort")
                    ?? list.FirstOrDefault(a => a.Type == "DeploySquadron")
                    ?? list[0];
                await ExecuteHumanActionAsync(preferred);
                return;
            }

            string? reason = ExplainInvalidSpaceClick(spaceIdx.Value);
            if (!string.IsNullOrWhiteSpace(reason))
                StatusBanner = reason;
        }
    }

    private bool IsAdvantageSuspendedInSnapshot(int advIdx, GameStateDto? stateOverride = null)
    {
        var st = stateOverride ?? _snapshot.State;
        if (_catalog is null)
            return false;

        string? advName = BoardSpaces.FirstOrDefault(s => s.AdvantageIndex == advIdx)?.Name;
        if (string.IsNullOrWhiteSpace(advName))
            return false;

        var meta = _catalog.Tiles.AdvantageTiles
            .FirstOrDefault(a => string.Equals(a.Name, advName, StringComparison.OrdinalIgnoreCase));
        if (meta is null || meta.RequiredSpaces.Count == 0)
            return false;

        foreach (string reqId in meta.RequiredSpaces)
        {
            int spIdx = _catalog.Spaces.Spaces.FindIndex(
                s => string.Equals(s.Id, reqId, StringComparison.OrdinalIgnoreCase));
            if (spIdx >= 0 && spIdx < st.Spaces.Count && st.Spaces[spIdx].ConflictMarkers > 0)
                return true;
        }
        return false;
    }

    private string ExplainInvalidAdvantageClick(int advIdx)
    {
        string name = BoardSpaces.FirstOrDefault(s => s.AdvantageIndex == advIdx)?.Name
            ?? $"Advantage #{advIdx}";

        if (_phase != "ActionRoundSpendAp")
            return $"{name}: Advantages can only be activated during Spend AP (current phase: {_phase}).";

        if (advIdx >= 0 && advIdx < _snapshot.State.Advantages.Count)
        {
            var ast = _snapshot.State.Advantages[advIdx];
            if (ast.Owner != _selectedHumanFaction)
                return $"{name}: Not controlled by {_selectedHumanFaction}.";
            if (IsAdvantageSuspendedInSnapshot(advIdx))
                return $"{name}: Suspended while a linked space has a Conflict Marker (Rule 8.1 — remains with {_selectedHumanFaction}).";
            if (ast.AcquiredThisTurn)
                return $"{name}: Acquired this Action Round (available next AR).";
            if (ast.IsExhausted)
                return $"{name}: Already exhausted until the Reset Phase.";
        }
        return $"{name}: Only one Advantage Tile may be activated per Action Round.";
    }

    private string? ExplainInvalidSpaceClick(int spaceIdx)
    {
        if (_catalog is null || spaceIdx < 0 || spaceIdx >= _catalog.Spaces.Spaces.Count)
            return null;

        var meta = _catalog.Spaces.Spaces[spaceIdx];
        if (meta.Category == "Track")
            return null;

        if (_phase == "EventHandDiscard")
            return $"{meta.Name}: Discard excess Event Card(s) down to 3 from your hand below first.";
        if (_phase == "MinistrySelection")
            return $"{meta.Name}: Complete Ministry Selection in the popup first.";
        if (_phase == "ActionRoundSelectTile")
            return $"{meta.Name}: Draft an Investment Tile from the left sidebar first.";
        if (_phase == "ActionRoundPlayEvent")
            return $"{meta.Name}: Play an Event Card from your hand or click 'Skip Event' before spending AP.";
        if (_phase == "WarResolution")
        {
            if (IsWarConquestActive)
                return $"{meta.Name}: Not an eligible Conquest target for the active War theater (choose a highlighted Territory or click Done Spending CP).";
            return $"{meta.Name}: Review the War Sheet and click Continue to advance.";
        }
        if (_phase != "ActionRoundSpendAp")
            return $"{meta.Name}: Cannot act on board spaces during {_phase}.";

        if (!string.IsNullOrWhiteSpace(meta.EraRestriction))
        {
            bool locked = (meta.EraRestriction.Equals("Empire", StringComparison.OrdinalIgnoreCase) && _era == "Succession")
                || (meta.EraRestriction.Equals("Revolution", StringComparison.OrdinalIgnoreCase) && _era != "Revolution");
            if (locked)
                return $"{meta.Name}: Locked until {meta.EraRestriction} Era.";
        }

        if (spaceIdx >= _snapshot.State.Spaces.Count)
            return $"{meta.Name}: No legal action available.";

        var ss = _snapshot.State.Spaces[spaceIdx];
        bool isOwned = string.Equals(ss.Alignment, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);

        if (ss.ConflictMarkers > 0)
        {
            bool isPlusOne = AssetImageLoader.IsPlusOneConflictSource(ss.ConflictSource);
            string mpCost = isPlusOne
                ? "3 MP (2 MP if protected)"
                : "2 MP (1 MP if protected)";
            string shiftAp = meta.Category == "Political" ? "Diplomacy (DP)" : "Economic (EP)";
            return $"{meta.Name}: Conflicted — need {mpCost} Military AP to remove Conflict Marker (Rule 5.6.2), or {shiftAp} to shift at base cost 1.";
        }

        return meta.Category switch
        {
            "Political" => isOwned
                ? $"{meta.Name}: Already controlled by {_selectedHumanFaction}."
                : $"{meta.Name}: Needs {meta.ControlCost} Diplomacy AP to flag (have {DipAp} DP).",
            "Market" => isOwned
                ? $"{meta.Name}: Already controlled by {_selectedHumanFaction}."
                : EconAp <= 0
                    ? $"{meta.Name}: Needs Economic AP to flag Market (have 0 EP)."
                    : $"{meta.Name}: Requires an adjacent un-conflicted {_selectedHumanFaction} Territory, Fort, Squadron, or non-isolated Start-of-AR Market (and enough EP; have {EconAp} EP).",
            "Territory" =>
                $"{meta.Name}: Territories cannot be built or flagged with Peace Turn AP (conquer via War Conquest Points or Events).",
            "Fort" when meta.SubCategory == "Territory" =>
                $"{meta.Name}: Territories cannot be built or flagged with Peace Turn AP (conquer via War Conquest Points or Events).",
            "Fort" => ExplainInvalidFortClick(meta, ss, isOwned),
            "Naval" => string.Equals(ss.Squadron, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase)
                ? $"{meta.Name}: Your Squadron is already deployed here."
                : ExplainInvalidNavalClick(meta, ss),
            _ => $"{meta.Name}: No legal action available right now."
        };
    }

    private async Task ReduceDebtAsync()
    {
        var act = _snapshot.LegalActions.FirstOrDefault(a => a.Type == "ReduceDebt");
        if (act is not null)
            await ExecuteHumanActionAsync(act);
    }

    private async Task TakeDebtForApAsync(string? apType)
    {
        ActionDto? act = string.IsNullOrWhiteSpace(apType)
            ? _snapshot.LegalActions.FirstOrDefault(a => a.Type == "TakeDebtForAp")
            : _snapshot.LegalActions.FirstOrDefault(a =>
                a.Type == "TakeDebtForAp"
                && string.Equals(a.ApType, apType, StringComparison.OrdinalIgnoreCase));
        if (act is not null)
            await ExecuteHumanActionAsync(act);
    }

    private async Task SpendTpForApAsync(string apType)
    {
        var act = _snapshot.LegalActions.FirstOrDefault(a =>
            a.Type == "SpendTreatyPointForAp"
            && string.Equals(a.ApType, apType, StringComparison.OrdinalIgnoreCase));
        if (act is not null)
            await ExecuteHumanActionAsync(act);
    }

    private async Task ActivateMinistrySlotAsync(int slotIdx)
    {
        var act = _snapshot.LegalActions.FirstOrDefault(a =>
            a.Type == "ActivateMinistry" && a.SlotIdx == slotIdx);
        if (act is not null)
            await ExecuteHumanActionAsync(act);
    }

    /// <summary>
    /// Automatically steps forced engine transitions (TurnSetup, Scoring, WarResolution)
    /// and asynchronously runs Rust IS-MCTS turns on a background thread whenever it is the AI's turn.
    /// </summary>
    public async Task AdvanceEngineAndAiTurnsAsync(uint? difficultyOverride = null)
    {
        if (_bridge is null || _isAdvancingEngine)
            return;

        _isAdvancingEngine = true;
        int myGeneration = _sessionGeneration;
        var activeBridge = _bridge;
        uint diff = difficultyOverride ?? DifficultyLevel;
        object? savedPlayerCamera = null;
        bool cameraMovedByAi = false;

        try
        {
            while (_snapshot.State.Phase != "GameOver" && myGeneration == _sessionGeneration && ReferenceEquals(_bridge, activeBridge))
            {
                var phase = _snapshot.State.Phase;
                if (phase == "TurnSetup")
                {
                    var beforeSnap = _snapshot;
                    string nextJson = activeBridge.ApplyActionJson(JsonSerializer.Serialize(new ActionDto { Type = "SetupTurn" }, JsonOpts));
                    ApplySnapshot(nextJson);
                    LogEngineTransition("SetupTurn", beforeSnap, _snapshot);
                    LogNewlyRevealedMinistries(beforeSnap, _snapshot);
                    continue;
                }

                if (phase == "Scoring")
                {
                    // Rule 4.1.12: Pause on Peace Turn Scoring so the player can review Regional Awards,
                    // Prestige Scoring, Global Demand Slots 1-3, and Debt Limit adjustments before continuing!
                    StatusBanner = BuildHumanPromptBanner();
                    break;
                }

                if (phase == "WarResolution")
                {
                    var warView = _snapshot.WarResolution;
                    if (warView is null)
                    {
                        // Auto-begin the interactive War Resolution modal on Theater 1
                        var beforeSnap = _snapshot;
                        string nextJson = activeBridge.ApplyActionJson(JsonSerializer.Serialize(new ActionDto { Type = "ResolveNextWarTheater" }, JsonOpts));
                        ApplySnapshot(nextJson);
                        AppendEnginePublicLogDelta(beforeSnap, _snapshot);
                        LogNewlyRevealedMinistries(beforeSnap, _snapshot);
                        continue;
                    }

                    if (warView.PhaseStep == "SelectingWarTileCasualty")
                    {
                        if (string.Equals(warView.PendingCasualty?.AffectedFaction, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase))
                        {
                            StatusBanner = BuildHumanPromptBanner();
                            break;
                        }
                        // AI must choose which Squadron to retire or Fort to damage -> run AI move live
                    }
                    else if (warView.PhaseStep == "SelectingAwiSpecialReward")
                    {
                        if (string.Equals("France", _selectedHumanFaction, StringComparison.OrdinalIgnoreCase))
                        {
                            // Section 7.3: Pause so human France chooses USA Flag Territories & Northern Colonies Fort removals
                            StatusBanner = BuildHumanPromptBanner();
                            break;
                        }
                        // AI France chooses USA Flags & Fort removals -> run AI move live
                    }
                    else if (warView.PhaseStep == "RespondingToConquestRefusal")
                    {
                        if (string.Equals(warView.PendingConquestRefusal?.Defender, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase))
                        {
                            // Section 7.2.2: Pause so human defender chooses Cede vs Refuse Conquest (3 VP / 5 VP)
                            StatusBanner = BuildHumanPromptBanner();
                            break;
                        }
                        // AI defender evaluates whether to Cede or Refuse Territory Conquest -> run AI move live
                    }
                    else if (warView.PhaseStep == "SpendingConquestPoints")
                    {
                        if (string.Equals(warView.ConquestWinner, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase))
                        {
                            // Pause for human player to choose Conquest targets in the War Sheet or on the board map
                            StatusBanner = BuildHumanPromptBanner();
                            break;
                        }
                        // AI won Conquest Points in this theater -> let AI spend CP step-by-step live in the War Sheet!
                    }
                    else
                    {
                        // ShowingTheaterResult or WarSummary -> pause so the player can review every Theater before advancing
                        StatusBanner = BuildHumanPromptBanner();
                        break;
                    }
                }

                if (phase == "ActionRoundPlayEvent"
                    && _snapshot.State.ActivePlayer == _selectedHumanFaction
                    && !_snapshot.LegalActions.Any(a => a.Type == "PlayEventCard")
                    && _snapshot.LegalActions.Any(a => a.Type == "SkipEvent"))
                {
                    // Auto-advance past ActionRoundPlayEvent if no Event Card can legally be played (e.g. legacy save or non-Event tile)
                    string nextJson = activeBridge.ApplyActionJson(JsonSerializer.Serialize(new ActionDto { Type = "SkipEvent" }, JsonOpts));
                    ApplySnapshot(nextJson);
                    continue;
                }

                // Rule 7.6: If blind Basic War Tile setup is pending for the human player, stop and let the modal handle it
                if (_snapshot.PendingBasicWarSetup is { } pbws && pbws.Faction == _selectedHumanFaction)
                {
                    StatusBanner = BuildHumanPromptBanner();
                    break;
                }

                // Rule 5.6.1: If a Bonus War Tile draw/placement is pending for the human player, stop and let the modal handle it
                if (_snapshot.PendingBonusWarTile is { } pbwt && pbwt.Faction == _selectedHumanFaction)
                {
                    StatusBanner = BuildHumanPromptBanner();
                    break;
                }

                // Event Bonus (e.g. EV_07): If choosing which opponent Bonus War Tile to remove is pending for the human player, pause
                if (_snapshot.PendingOpponentWarTileRemoval is { } powtr && powtr.ChoosingFaction == _selectedHumanFaction)
                {
                    StatusBanner = BuildHumanPromptBanner();
                    break;
                }

                if (_snapshot.State.ActivePlayer == _selectedHumanFaction
                    && (_snapshot.PendingBasicWarSetup is null || _snapshot.PendingBasicWarSetup.Faction == _selectedHumanFaction)
                    && (_snapshot.PendingBonusWarTile is null || _snapshot.PendingBonusWarTile.Faction == _selectedHumanFaction)
                    && (_snapshot.PendingOpponentWarTileRemoval is null || _snapshot.PendingOpponentWarTileRemoval.ChoosingFaction == _selectedHumanFaction))
                {
                    WriteRollingAutosaveSafe();
                    StatusBanner = BuildHumanPromptBanner();
                    break;
                }

                // AI's turn -> execute IS-MCTS asynchronously on a dedicated 4 MB-stack worker thread
                if (savedPlayerCamera is null && !IsAiSpeedInstant())
                    savedPlayerCamera = CaptureBoardCameraFunc?.Invoke();

                IsAiThinking = true;
                string aiFaction = _snapshot.PendingBonusWarTile?.Faction
                    ?? _snapshot.PendingOpponentWarTileRemoval?.ChoosingFaction
                    ?? _snapshot.PendingBasicWarSetup?.Faction
                    ?? (_snapshot.WarResolution?.PhaseStep == "SelectingAwiSpecialReward" ? "France" : null)
                    ?? _snapshot.WarResolution?.PendingConquestRefusal?.Defender
                    ?? _snapshot.WarResolution?.PendingCasualty?.AffectedFaction
                    ?? _snapshot.WarResolution?.ConquestWinner
                    ?? _snapshot.State.ActivePlayer;
                StatusBanner = $"AI Thinking... ({aiFaction} — {SelectedDifficulty})";
                try
                {
                    var beforeSnap = _snapshot;
                    string aiActionJson = await activeBridge.ComputeAiMoveJsonAsync(diff);
                    if (myGeneration != _sessionGeneration || !ReferenceEquals(_bridge, activeBridge))
                        break;
                    var aiAction = JsonSerializer.Deserialize<ActionDto>(aiActionJson, JsonOpts);
                    string nextJson = activeBridge.ApplyActionJson(aiActionJson);
                    var nextSnap = JsonSerializer.Deserialize<UiStateSnapshotDto>(nextJson, JsonOpts);
                    var animStep = nextSnap?.LastAnimatedStep;

                    bool playAnimated = !IsAiSpeedInstant() && animStep is { IsVisualStep: true };
                    if (!playAnimated)
                    {
                        if (aiAction is not null)
                            RecordEventIfPlayed(aiAction, aiFaction, isAiPlay: true, showFloatingToast: true);
                        ApplySnapshot(nextJson);
                        if (aiAction is not null)
                        {
                            LogAiActionSanitized(aiFaction, aiAction, beforeSnap, _snapshot);
                            LogNewlyRevealedMinistries(beforeSnap, _snapshot);
                        }
                    }
                    else
                    {
                        bool moved = await PlayAnimatedAiStepAsync(
                            animStep!,
                            aiAction,
                            aiFaction,
                            beforeSnap,
                            nextJson,
                            myGeneration);
                        if (moved)
                            cameraMovedByAi = true;
                    }
                }
                finally
                {
                    IsAiThinking = false;
                }
            }

            if (_snapshot.State.Phase == "GameOver" && myGeneration == _sessionGeneration)
            {
                StatusBanner = $"GAME OVER — Winner: {_snapshot.State.Winner} (Final VP: {_snapshot.State.Vp})";
            }
        }
        finally
        {
            ClearAiPlaybackOverlays();
            if (cameraMovedByAi && savedPlayerCamera is not null && myGeneration == _sessionGeneration)
            {
                int restoreMs = GetRestoreCameraMs();
                if (restoreMs > 0 && RestoreBoardCameraAsyncFunc is not null)
                {
                    await RestoreBoardCameraAsyncFunc(savedPlayerCamera, TimeSpan.FromMilliseconds(restoreMs), CancellationToken.None);
                }
                else if (RestoreBoardCameraAsyncFunc is not null)
                {
                    await RestoreBoardCameraAsyncFunc(savedPlayerCamera, TimeSpan.Zero, CancellationToken.None);
                }
            }
            _isAdvancingEngine = false;
        }
    }

    private bool IsAiSpeedInstant() =>
        string.Equals(_selectedAiSpeed, "Instant", StringComparison.OrdinalIgnoreCase);

    private bool IsAiSpeedFast() =>
        string.Equals(_selectedAiSpeed, "Fast", StringComparison.OrdinalIgnoreCase);

    private int GetBeat1HoldMs() => IsAiSpeedInstant() ? 0 : IsAiSpeedFast() ? 1150 : 3500;
    private int GetBeat2PanMs() => IsAiSpeedInstant() ? 0 : IsAiSpeedFast() ? 320 : 580;
    private int GetBeat2HoldMs() => IsAiSpeedInstant() ? 0 : IsAiSpeedFast() ? 780 : 2450;
    private int GetNarrationOnlyHoldMs() => IsAiSpeedInstant() ? 0 : IsAiSpeedFast() ? 650 : 2300;
    private int GetRestoreCameraMs() => IsAiSpeedInstant() ? 0 : IsAiSpeedFast() ? 280 : 520;

    private void AdvanceAiPlaybackBeat()
    {
        var cts = _beatAdvanceCts;
        if (cts is not null)
        {
            try { cts.Cancel(); } catch { }
        }
    }

    private async Task<bool> DelayOrSkipBeatAsync(int durationMs, int myGeneration)
    {
        if (durationMs <= 0 || IsAiSpeedInstant() || myGeneration != _sessionGeneration)
            return true;

        var cts = new CancellationTokenSource();
        _beatAdvanceCts = cts;
        try
        {
            await Task.Delay(durationMs, cts.Token);
            return false; // completed naturally
        }
        catch (OperationCanceledException)
        {
            return true; // user clicked banner or switched to Instant
        }
        finally
        {
            if (ReferenceEquals(_beatAdvanceCts, cts))
                _beatAdvanceCts = null;
            cts.Dispose();
        }
    }

    private void ClearAiTargetHighlights()
    {
        foreach (var sp in BoardSpaces)
        {
            if (sp.IsAiTargetHighlighted)
                sp.IsAiTargetHighlighted = false;
        }
    }

    private void ClearAiPlaybackOverlays()
    {
        AdvanceAiPlaybackBeat();
        IsAiSpotlightVisible = false;
        IsAiNarrationVisible = false;
        ClearAiTargetHighlights();
    }

    /// <summary>
    /// Executes the Two-Beat AI Move Visual Playback sequence:
    /// - Beat 1: Centered Card/Tile Spotlight Fly-In (~2.5s Normal) + high-contrast narration banner.
    /// - Beat 2: Smooth map camera pan &amp; zoom (~1.45x) onto target spaces BEFORE applying the counter
    ///   change, then applies the counter change with a glowing pulsating gold highlight ring (~2.0s Normal).
    /// Returns <c>true</c> if the board camera was moved so the caller knows to restore it afterwards.
    /// </summary>
    private async Task<bool> PlayAnimatedAiStepAsync(
        AiAnimatedStepDto step,
        ActionDto? aiAction,
        string aiFaction,
        UiStateSnapshotDto beforeSnap,
        string nextJson,
        int myGeneration)
    {
        bool movedCamera = false;
        bool snapshotApplied = false;

        void ApplyStateNow()
        {
            if (snapshotApplied)
                return;
            snapshotApplied = true;
            if (aiAction is not null)
                RecordEventIfPlayed(aiAction, aiFaction, isAiPlay: true, showFloatingToast: false);
            ApplySnapshot(nextJson);
            if (aiAction is not null)
            {
                LogAiActionSanitized(aiFaction, aiAction, beforeSnap, _snapshot);
                LogNewlyRevealedMinistries(beforeSnap, _snapshot);
            }
        }

        string displayActor = string.IsNullOrWhiteSpace(step.Actor) ? aiFaction : step.Actor;
        AiNarrationFaction = displayActor;
        AiNarrationText = step.NarrationText;
        IsAiNarrationVisible = true;

        var targetSpaces = new List<BoardSpaceViewModel>();
        if (step.TargetSpaceIds.Count > 0)
        {
            var idSet = new HashSet<string>(step.TargetSpaceIds, StringComparer.OrdinalIgnoreCase);
            foreach (var sp in BoardSpaces)
            {
                if (idSet.Contains(sp.Id))
                    targetSpaces.Add(sp);
            }
        }

        bool hasSpotlight = !string.IsNullOrWhiteSpace(step.CardOrTileAsset);

        // --- BEAT 1: Card / Tile Spotlight Fly-In ---
        if (hasSpotlight && !IsAiSpeedInstant() && myGeneration == _sessionGeneration)
        {
            // If there are no board target spaces (e.g., DraftInvestmentTile or Debt Advantage),
            // apply state immediately so the HUD updates while the spotlight flies in.
            if (targetSpaces.Count == 0)
                ApplyStateNow();

            AiSpotlightTitle = step.CardTitle ?? string.Empty;
            AiSpotlightSubtitle = step.CardSubtitle ?? $"{displayActor.ToUpperInvariant()} ACTION";
            AiSpotlightImage = AssetImageLoader.TryLoad(step.CardOrTileAsset);
            IsAiSpotlightVisible = true;

            bool skipped = await DelayOrSkipBeatAsync(GetBeat1HoldMs(), myGeneration);
            IsAiSpotlightVisible = false;
            if (!skipped && !IsAiSpeedInstant() && myGeneration == _sessionGeneration)
                await DelayOrSkipBeatAsync(160, myGeneration);
        }

        if (myGeneration != _sessionGeneration)
            return movedCamera;

        // --- BEAT 2: Smooth Map Pan & Zoom + Counter Action ---
        if (targetSpaces.Count > 0 && !IsAiSpeedInstant())
        {
            int panMs = GetBeat2PanMs();
            if (AnimateBoardFocusAsyncFunc is not null && panMs > 0)
            {
                var panCts = new CancellationTokenSource();
                _beatAdvanceCts = panCts;
                try
                {
                    await AnimateBoardFocusAsyncFunc(targetSpaces, TimeSpan.FromMilliseconds(panMs), panCts.Token);
                    movedCamera = true;
                }
                catch (OperationCanceledException)
                {
                    movedCamera = true;
                }
                finally
                {
                    if (ReferenceEquals(_beatAdvanceCts, panCts))
                        _beatAdvanceCts = null;
                    panCts.Dispose();
                }
            }

            if (myGeneration != _sessionGeneration)
                return movedCamera;

            // Apply counter change right after camera arrives on target, framed by glowing gold highlight ring!
            ApplyStateNow();
            foreach (var sp in targetSpaces)
                sp.IsAiTargetHighlighted = true;

            await DelayOrSkipBeatAsync(GetBeat2HoldMs(), myGeneration);
            ClearAiTargetHighlights();
        }
        else if (!hasSpotlight && !IsAiSpeedInstant())
        {
            // Narration-only step (e.g., Construct Squadron, Reduce Debt, Take Debt, Bonus War Tile)
            ApplyStateNow();
            await DelayOrSkipBeatAsync(GetNarrationOnlyHoldMs(), myGeneration);
        }
        else
        {
            ApplyStateNow();
        }

        return movedCamera;
    }

    private void RecordEventIfPlayed(ActionDto act, string playedByFaction, bool isAiPlay, bool showFloatingToast = true)
    {
        if (_catalog is null)
            return;
        if (act.Type == "PlayEventCard" && act.CardIdx is int ci && ci >= 0 && ci < _catalog.Cards.EventCards.Count)
        {
            var c = _catalog.Cards.EventCards[ci];
            var img = AssetImageLoader.TryLoad(c.ImageFile);
            LastPlayedEventHeader = $"{c.Id} {c.Title} • Played by {playedByFaction}";
            LastPlayedEventSummary = $"{c.Id} {c.Title} ({playedByFaction}): {c.RulesText}";
            _lastPlayedEventImageFile = c.ImageFile;
            LastPlayedEventImage = img;

            if (isAiPlay && showFloatingToast)
                TriggerAiEventPreview(c, playedByFaction, img, durationMs: 3500);
        }
    }

    /// <summary>
    /// Displays a clean, non-blocking floating card preview near the upper-left corner of the map
    /// for 3.5 seconds whenever the AI plays an Event Card, highlighting which faction half triggered.
    /// </summary>
    internal void TriggerAiEventPreview(EventCardMetaDto card, string aiFaction, BitmapImage? image, int durationMs = 3500)
    {
        CancelAiEventPreview();

        bool hasSplit = !string.IsNullOrWhiteSpace(card.BritainEffect) || !string.IsNullOrWhiteSpace(card.FranceEffect);
        string halfEffect = aiFaction == "Britain"
            ? (!string.IsNullOrWhiteSpace(card.BritainEffect) ? card.BritainEffect : card.RulesText)
            : (!string.IsNullOrWhiteSpace(card.FranceEffect) ? card.FranceEffect : card.RulesText);

        AiEventPreviewTitle = $"{card.Id} — {card.Title}";
        AiEventPreviewFaction = aiFaction;
        AiEventPreviewFactionBadge = hasSplit
            ? $"AI PLAYED EVENT • {aiFaction.ToUpperInvariant()} HALF TRIGGERED"
            : $"AI PLAYED EVENT • NEUTRAL ({aiFaction.ToUpperInvariant()})";
        AiEventPreviewHalfText = halfEffect;
        AiEventPreviewImage = image ?? AssetImageLoader.TryLoad(card.ImageFile);
        IsAiEventPreviewVisible = true;

        var cts = new CancellationTokenSource();
        _aiEventPreviewCts = cts;
        _ = DismissAiEventPreviewAfterDelayAsync(cts, durationMs);
    }

    private async Task DismissAiEventPreviewAfterDelayAsync(CancellationTokenSource cts, int durationMs)
    {
        try
        {
            await Task.Delay(durationMs, cts.Token);
            if (!cts.IsCancellationRequested && ReferenceEquals(_aiEventPreviewCts, cts))
                IsAiEventPreviewVisible = false;
        }
        catch (OperationCanceledException)
        {
            // Replaced by a newer AI Event preview or cancelled on New Game / Dispose.
        }
    }

    private void CancelAiEventPreview()
    {
        if (_aiEventPreviewCts is not null)
        {
            try { _aiEventPreviewCts.Cancel(); } catch { }
            _aiEventPreviewCts.Dispose();
            _aiEventPreviewCts = null;
        }
        IsAiEventPreviewVisible = false;
    }

    private void ApplySnapshot(string json)
    {
        if (_catalog is null)
            return;
        var snap = JsonSerializer.Deserialize<UiStateSnapshotDto>(json, JsonOpts)
            ?? throw new InvalidOperationException("Failed to deserialize Rust UI state JSON.");
        _snapshot = snap;
        var st = snap.State;

        Vp = st.Vp;
        Turn = st.Turn;
        Era = st.Era;
        Phase = st.Phase;
        PendingWar = st.PendingWar;
        Initiative = st.Initiative;
        ActivePlayer = st.ActivePlayer;
        ActionRound = st.ActionRound;
        Winner = st.Winner;

        DipAp = st.DipAp;
        MilAp = st.MilAp;
        EconAp = st.EconAp;
        UpdateApPoolBreakdownDisplay(st);
        GlobalDemandText = st.GlobalDemand.Count > 0 ? string.Join(" • ", st.GlobalDemand) : "-";
        ActiveGlobalDemandTiles.Clear();
        for (int gdIdx = 0; gdIdx < st.GlobalDemand.Count; gdIdx++)
        {
            string comm = st.GlobalDemand[gdIdx];
            var gdMeta = _catalog.Tiles.GlobalDemandTiles.FirstOrDefault(g =>
                string.Equals(g.Commodity, comm, StringComparison.OrdinalIgnoreCase));
            AddGlobalDemandTile(
                comm,
                gdIdx,
                st.Era,
                gdMeta?.Id ?? $"GD_{comm}",
                gdMeta?.ImageFile);
        }
        DrawDeckCount = st.DrawDeckOrder.Count;

        if (st.Factions.Count >= 2)
        {
            var br = st.Factions[0];
            var fr = st.Factions[1];
            _brTp = br.TreatyPoints; _brDebt = br.Debt; _brDebtLimit = br.DebtLimit;
            _brNavyBox = br.NavyBoxSquadrons; _brBonusWarTiles = br.BonusWarTilesAssigned;
            _frTp = fr.TreatyPoints; _frDebt = fr.Debt; _frDebtLimit = fr.DebtLimit;
            _frNavyBox = fr.NavyBoxSquadrons; _frBonusWarTiles = fr.BonusWarTilesAssigned;
            OnPropertyChanged(nameof(BritainSummary));
            OnPropertyChanged(nameof(FranceSummary));
            OnPropertyChanged(nameof(HumanTreatyPoints));
        }

        // Index legal actions for human turn highlighting
        _legalSpaceActions.Clear();
        _legalAdvantageActions.Clear();
        var legalTileIds = new HashSet<int>();
        var legalEventPlay = new Dictionary<int, bool>();
        var legalEventDiscard = new HashSet<int>();
        var legalMinistryIds = new HashSet<int>();

        bool isHumanTurn = st.ActivePlayer == _selectedHumanFaction;
        UpdateEligibleDebtButtons(snap, isHumanTurn);
        UpdateEligibleTpButtons(snap, isHumanTurn);
        UpdateBuildSquadronToolTip(st);
        if (isHumanTurn)
        {
            foreach (var act in snap.LegalActions)
            {
                if (act.SpaceIdx is int sIdx)
                {
                    if (!_legalSpaceActions.TryGetValue(sIdx, out var list))
                    {
                        list = new List<ActionDto>();
                        _legalSpaceActions[sIdx] = list;
                    }
                    list.Add(act);
                }
                else if (act.AdvantageIdx is int aIdx)
                {
                    _legalAdvantageActions[aIdx] = act;
                }
                else if (act.Type == "DraftInvestmentTile" && act.TileIdx is int tIdx)
                {
                    legalTileIds.Add(tIdx);
                }
                else if (act.Type == "PlayEventCard" && act.CardIdx is int cIdx)
                {
                    legalEventPlay[cIdx] = act.PayTp ?? false;
                }
                else if (act.Type == "DiscardEventCard" && act.CardIdx is int dIdx)
                {
                    legalEventDiscard.Add(dIdx);
                }
                else if (act.Type == "SelectMinistry" && act.MinistryIdx is int mIdx)
                {
                    legalMinistryIds.Add(mIdx);
                }
            }
        }

        // Resolve reusable counter BitmapImages once from cached AssetImageLoader
        BitmapImage? flagBr = LoadCounter("control_britain");
        BitmapImage? flagFr = LoadCounter("control_france");
        BitmapImage? flagSp = LoadCounter("control_spain");
        BitmapImage? flagUsa = LoadCounter("control_usa");
        BitmapImage? fortDmg = LoadCounter("fort_damaged");
        BitmapImage? sqBr = LoadCounter("squadron_britain");
        BitmapImage? sqFr = LoadCounter("squadron_france");
        BitmapImage? conflictImg = LoadCounter("conflict");

        // Update BoardSpaceViewModels in-place (preserves XAML visual tree & smooth transitions)
        foreach (var vm in BoardSpaces)
        {
            if (vm.SpaceIndex is int sIdx && sIdx < st.Spaces.Count)
            {
                // Track spaces (General Records, Turn Track, Initiative Box) render dedicated track markers instead of faction control flags
                if (vm.IsTrack)
                {
                    vm.Alignment = "Neutral";
                    vm.ControlFlagImage = null;
                    vm.FortImage = null;
                    vm.SquadronImage = null;
                    vm.ConflictImage = null;
                    vm.IsLegalTarget = false;
                    vm.IsConquestEligible = false;
                    vm.LegalActionHint = string.Empty;
                    vm.MultiRegionSurchargeNote = string.Empty;
                    vm.StatusBadge = string.Empty;
                    continue;
                }

                var ss = st.Spaces[sIdx];
                vm.Alignment = ss.Alignment;
                vm.IsExhausted = ss.Exhausted;
                vm.IsFortDamaged = ss.FortDamaged;
                vm.ConflictMarkers = ss.ConflictMarkers;
                vm.ConflictSource = ss.ConflictMarkers > 0 ? ss.ConflictSource : null;
                vm.SquadronOwner = ss.Squadron;

                vm.ControlFlagImage = ss.Alignment switch
                {
                    "Britain" => flagBr,
                    "France" => flagFr,
                    "Spain" => flagSp,
                    "Usa" => flagUsa,
                    _ => null
                };
                vm.FortImage = (vm.IsFort && ss.FortDamaged) ? fortDmg : null;
                vm.SquadronImage = ss.Squadron switch
                {
                    "Britain" => sqBr,
                    "France" => sqFr,
                    _ => null
                };
                if (ss.ConflictMarkers > 0)
                {
                    string conflictPath = AssetImageLoader.ResolveConflictCounterPath(ss.ConflictSource);
                    vm.ConflictImage = AssetImageLoader.TryLoad(conflictPath)
                        ?? conflictImg
                        ?? AssetImageLoader.TryLoad("Assets/Counters/Markers_Conflict.png");
                }
                else
                {
                    vm.ConflictImage = null;
                }

                bool legal = _legalSpaceActions.TryGetValue(sIdx, out var acts) && acts.Count > 0;
                bool isConquest = legal && acts!.Any(a => a.Type == "SpendWarConquestPoint");
                bool isCasualty = legal && acts!.Any(a => a.Type == "SelectWarTileCasualty");
                vm.IsLegalTarget = legal;
                vm.IsConquestEligible = isConquest || isCasualty;
                if (isCasualty && snap.WarResolution?.PendingCasualty is { } pcas)
                {
                    var opt = pcas.Options.FirstOrDefault(o => o.SpaceIdx == sIdx);
                    vm.LegalActionHint = opt is not null ? opt.ActionLabel : "Select War Tile Casualty";
                }
                else if (isConquest && snap.WarResolution is { } wr)
                {
                    var ct = wr.EligibleConquestTargets.FirstOrDefault(t => t.SpaceIdx == sIdx);
                    vm.LegalActionHint = ct is not null ? ct.ActionLabel : "Conquer Territory (CP)";
                }
                else if (legal && snap.SpaceActionHints.TryGetValue(sIdx, out string? rustHint) && !string.IsNullOrWhiteSpace(rustHint))
                {
                    vm.LegalActionHint = rustHint;
                }
                else
                {
                    vm.LegalActionHint = legal ? string.Join(" / ", acts!.Select(a => a.Type)) : string.Empty;
                }
                vm.MultiRegionSurchargeNote = ComputeMultiRegionSurchargeNote(vm, st, isHumanTurn);
                // Only show text badge when counter art isn't loaded or for multi-conflict count
                vm.StatusBadge = (vm.HasControlFlagImage || vm.HasSquadronImage)
                    ? (ss.ConflictMarkers > 1 ? $"!{ss.ConflictMarkers}" : string.Empty)
                    : BuildSpaceBadge(ss, vm.IsFort);
            }
            else if (vm.AdvantageIndex is int aIdx && aIdx < st.Advantages.Count)
            {
                var ast = st.Advantages[aIdx];
                vm.Alignment = ast.Owner ?? "Neutral";
                vm.IsExhausted = ast.IsExhausted;
                vm.IsAdvantageFaceUp = ast.IsFaceUp;
                vm.IsAdvantageAcquiredThisTurn = ast.AcquiredThisTurn;
                // Once earned onto a player's 2x6 mat (is_face_up == true), remove the tile from its board pentagon.
                // If unowned on its board pentagon while still exhausted (lost mid-turn), render it in grayscale until Reset Phase.
                if (ast.IsFaceUp)
                {
                    vm.AdvantageImage = null;
                    vm.IsLegalTarget = false;
                    vm.IsConquestEligible = false;
                    vm.LegalActionHint = string.Empty;
                    vm.StatusBadge = string.Empty;
                }
                else
                {
                    // Unowned on board pentagon -> face-down artwork (without "b"), grayscaled if exhausted mid-turn
                    vm.AdvantageImage = ast.IsExhausted
                        ? AssetImageLoader.TryLoadGrayscale(vm.AdvantageFaceDownImageFile)
                        : AssetImageLoader.TryLoad(vm.AdvantageFaceDownImageFile);
                    vm.IsLegalTarget = false;
                    vm.IsConquestEligible = false;
                    vm.LegalActionHint = string.Empty;
                    vm.StatusBadge = ast.IsExhausted && !vm.HasAdvantageImage ? "EXH" : string.Empty;
                }
            }
            else if (vm.IsNavyBox)
            {
                vm.IsLegalTarget = isHumanTurn && HasLegalAction("ConstructSquadron");
                vm.IsConquestEligible = false;
                vm.LegalActionHint = vm.IsLegalTarget ? "Construct Squadron" : string.Empty;
                // Only show text fallback badge if Squadron artwork failed to load
                vm.StatusBadge = (sqBr is not null && sqFr is not null) ? string.Empty : $"BR:{_brNavyBox}  FR:{_frNavyBox}";
            }
        }

        // Rebuild 2 x 6 (12-slot) Advantage Tile Trays for Human (Left Sidebar) and AI Opponent (Right Sidebar)
        RebuildAdvantageTrays(st);

        // Update live markers on General Records (0-30), Turn Track, Initiative Box, Navy Box, Regional Awards, Pending War Box, and AI AP Audit Ledger
        UpdateGeneralRecordsTrackMarkers();
        UpdateTurnInitiativeAndNavyMarkers();
        UpdateRegionalAwardTiles(st);
        RebuildPendingWarTheaters(st);
        RebuildPendingBasicWarSetupModal(snap);
        RebuildPendingBonusWarTileModal(snap, isHumanTurn);
        RebuildPendingOpponentWarTileRemovalModal(snap);
        RebuildWarResolutionModal(snap);
        RebuildScoringModal(snap);
        RebuildAiApAuditRounds();

        // Rebuild Investment Tiles lists (unified fixed-order 3x3 grid + legacy 5+4 / Available / Used collections)
        AvailableTiles.Clear();
        UsedTiles.Clear();
        TurnTilesAll.Clear();
        TurnTilesTopRow.Clear();
        TurnTilesBottomRow.Clear();

        if (st.TurnTiles.Count > 0)
        {
            for (int i = 0; i < st.TurnTiles.Count; i++)
            {
                var slot = st.TurnTiles[i];
                bool isDraftable = slot.Status == "Available" && legalTileIds.Contains(slot.TileIdx);
                var vmTile = CreateTileVm(
                    slot.TileIdx,
                    isAvailable: isDraftable,
                    isSelected: slot.Status == "Active",
                    isUsed: slot.Status is "UsedByBritain" or "UsedByFrance",
                    tileStatus: slot.Status,
                    draftedBy: slot.DraftedBy,
                    draftOrder: slot.DraftOrder);

                TurnTilesAll.Add(vmTile);
                if (i < 5) TurnTilesTopRow.Add(vmTile);
                else TurnTilesBottomRow.Add(vmTile);

                if (slot.Status == "Available") AvailableTiles.Add(vmTile);
                else UsedTiles.Add(vmTile);
            }
        }
        else
        {
            // Fallback if running against a legacy snapshot without turn_tiles
            var allFallback = new List<TileViewModel>();
            foreach (int tIdx in st.AvailableTiles)
            {
                var vmTile = CreateTileVm(tIdx, isAvailable: legalTileIds.Contains(tIdx), isSelected: false, isUsed: false);
                AvailableTiles.Add(vmTile);
                allFallback.Add(vmTile);
            }
            if (st.SelectedTile is int selT)
            {
                var vmTile = CreateTileVm(selT, isAvailable: false, isSelected: true, isUsed: false, tileStatus: "Active");
                UsedTiles.Add(vmTile);
                allFallback.Add(vmTile);
            }
            foreach (int tIdx in st.DiscardedTiles)
            {
                var vmTile = CreateTileVm(tIdx, isAvailable: false, isSelected: false, isUsed: true);
                UsedTiles.Add(vmTile);
                allFallback.Add(vmTile);
            }
            for (int i = 0; i < allFallback.Count; i++)
            {
                TurnTilesAll.Add(allFallback[i]);
                if (i < 5) TurnTilesTopRow.Add(allFallback[i]);
                else TurnTilesBottomRow.Add(allFallback[i]);
            }
        }

        // Rebuild Event Card Zones (Hand, Discard, Removed, Opponent Hand Count)
        string humanHandZone = _selectedHumanFaction == "Britain" ? "InBritainHand" : "InFranceHand";
        string oppHandZone = _selectedHumanFaction == "Britain" ? "InFranceHand" : "InBritainHand";

        PlayerHand.Clear();
        DiscardPileCards.Clear();
        RemovedPileCards.Clear();
        int oppCount = 0;

        // Index human player's active Ministry keywords (e.g., Finance -> ["Bank of England"])
        // so keyword-matching Event Cards in hand display a crisp "Ministry Bonus Match" badge/tooltip.
        int humanFacIdx = _selectedHumanFaction == "Britain" ? 0 : 1;
        int oppFacIdx = 1 - humanFacIdx;
        var humanMinistryKeywords = new Dictionary<string, List<string>>(StringComparer.OrdinalIgnoreCase);
        bool hasBoeOverrideReady = false;
        bool hasCondorcetOverrideReady = false;
        if (humanFacIdx < st.Factions.Count)
        {
            foreach (var mSlot in st.Factions[humanFacIdx].ActiveMinistries)
            {
                if (mSlot is null || mSlot.MinistryIdx < 0 || mSlot.MinistryIdx >= _catalog.Cards.MinistryCards.Count)
                    continue;
                var mDef = _catalog.Cards.MinistryCards[mSlot.MinistryIdx];
                if (mDef.Id == "M-8" && !st.TurnM8EconEventUsed)
                    hasBoeOverrideReady = true;
                if (mDef.Id == "M-25" && !st.TurnM25EventUsed)
                    hasCondorcetOverrideReady = true;
                foreach (string kw in mDef.Keywords)
                {
                    if (string.IsNullOrWhiteSpace(kw)) continue;
                    if (!humanMinistryKeywords.TryGetValue(kw, out var list))
                    {
                        list = new List<string>();
                        humanMinistryKeywords[kw] = list;
                    }
                    if (!list.Contains(mDef.Title))
                        list.Add(mDef.Title);
                }
            }
        }
        bool showPlayEventBonusBadges = isHumanTurn && st.Phase == "ActionRoundPlayEvent";

        for (int i = 0; i < st.CardZones.Count && i < _catalog.Cards.EventCards.Count; i++)
        {
            string zone = st.CardZones[i];
            if (zone == humanHandZone)
            {
                bool playable = legalEventPlay.TryGetValue(i, out bool payTp);
                bool discardable = legalEventDiscard.Contains(i);
                var cardVm = CreateEventCardVm(
                    i,
                    zone,
                    playable,
                    payTp,
                    humanMinistryKeywords,
                    showPlayEventBonusBadges,
                    st,
                    hasBoeOverrideReady,
                    hasCondorcetOverrideReady,
                    isDiscardable: discardable);
                cardVm.IsFirstInHand = PlayerHand.Count == 0;
                PlayerHand.Add(cardVm);
            }
            else if (zone == oppHandZone)
            {
                oppCount++;
            }
            else if (zone == "InDiscardPile")
            {
                DiscardPileCards.Add(CreateEventCardVm(i, zone, false, false));
            }
            else if (zone == "RemovedFromGame")
            {
                RemovedPileCards.Add(CreateEventCardVm(i, zone, false, false));
            }
        }
        OpponentHandCount = oppCount;
        DiscardPileCount = DiscardPileCards.Count;
        RemovedPileCount = RemovedPileCards.Count;

        // Rebuild Active Ministries (strictly 2 slots for Human in Left Sidebar, strictly 2 slots for AI in Right Sidebar)
        var legalActivateMinistrySlots = new HashSet<int>();
        if (isHumanTurn)
        {
            foreach (var act in snap.LegalActions)
            {
                if (act.Type == "ActivateMinistry" && act.SlotIdx is int msIdx)
                    legalActivateMinistrySlots.Add(msIdx);
            }
        }

        RebuildActiveMinistrySlots(
            ActiveMinistries,
            humanFacIdx < st.Factions.Count ? st.Factions[humanFacIdx].ActiveMinistries : null,
            humanFacIdx < st.Factions.Count ? st.Factions[humanFacIdx].MinistryUsedThisTurn : null,
            legalActivateMinistrySlots,
            st,
            isHumanTurn,
            isOpponent: false);
        RebuildActiveMinistrySlots(
            OpponentActiveMinistries,
            oppFacIdx < st.Factions.Count ? st.Factions[oppFacIdx].ActiveMinistries : null,
            oppFacIdx < st.Factions.Count ? st.Factions[oppFacIdx].MinistryUsedThisTurn : null,
            null,
            st,
            isHumanTurn: false,
            isOpponent: true);

        int humanChosenCount = humanFacIdx < st.Factions.Count
            ? st.Factions[humanFacIdx].ActiveMinistries.Count(s => s is not null)
            : 0;

        bool hasFinishMinistry = isHumanTurn && snap.LegalActions.Any(a => a.Type == "FinishMinistryPhase");
        _isMinistryExchangeStep = hasFinishMinistry;
        _exchangeableMinistrySlots.Clear();
        SelectableMinistries.Clear();

        if (hasFinishMinistry && humanFacIdx < st.Factions.Count)
        {
            var humanSlots = st.Factions[humanFacIdx].ActiveMinistries;
            var exchangeCandidateIds = new HashSet<int>();
            foreach (var act in snap.LegalActions)
            {
                if (act.Type == "ExchangeMinistry" && act.MinistryIdx is int emIdx)
                    exchangeCandidateIds.Add(emIdx);
            }
            for (int sIdx = 0; sIdx < humanSlots.Count && sIdx < 2; sIdx++)
            {
                var slot = humanSlots[sIdx];
                if (slot is not null && !slot.IsRevealed &&
                    snap.LegalActions.Any(a => a.Type == "ExchangeMinistry" && a.SlotIdx == sIdx))
                {
                    _exchangeableMinistrySlots.Add((sIdx, slot.MinistryIdx));
                    var curVm = CreateMinistryCardVm(slot.MinistryIdx, selectable: true, isRevealed: false, isOpponent: false);
                    curVm.IsSelectedInModal = true;
                    SelectableMinistries.Add(curVm);
                }
            }
            foreach (int mIdx in exchangeCandidateIds.OrderBy(x => x))
            {
                if (!SelectableMinistries.Any(c => c.Index == mIdx))
                    SelectableMinistries.Add(CreateMinistryCardVm(mIdx, selectable: true, isRevealed: false, isOpponent: false));
            }
            RequiredMinistrySelections = _exchangeableMinistrySlots.Count;
        }
        else
        {
            RequiredMinistrySelections = Math.Max(0, 2 - humanChosenCount);
            foreach (int mIdx in legalMinistryIds.OrderBy(x => x))
                SelectableMinistries.Add(CreateMinistryCardVm(mIdx, selectable: true, isRevealed: false, isOpponent: false));
        }

        RaiseMinistrySelectionState();
        RaiseCommandStates();
    }

    private void AddGlobalDemandTile(string commodity, int slotIdx, string era, string id, string? imageFile)
    {
        Point center = slotIdx < _globalDemandSlotCenters.Count
            ? _globalDemandSlotCenters[slotIdx]
            : new Point(2391.0 + slotIdx * 155.5, 228.0);

        ActiveGlobalDemandTiles.Add(new TileViewModel
        {
            TileIndex = slotIdx,
            Id = id,
            Name = commodity,
            ImageFile = imageFile ?? string.Empty,
            TileImage = AssetImageLoader.TryLoad(imageFile),
            Left = center.X - GlobalDemandTileSize / 2.0,
            Top = center.Y - GlobalDemandTileSize / 2.0,
            Width = GlobalDemandTileSize,
            Height = GlobalDemandTileSize,
            ToolTipText = FormatGlobalDemandToolTip(commodity, slotIdx + 1, era)
        });
    }

    private static string FormatGlobalDemandToolTip(string commodity, int slotNumber, string era)
    {
        (int vp, int tp, int debt) = (commodity.Trim().ToLowerInvariant(), era.Trim().ToLowerInvariant()) switch
        {
            ("furs" or "fur", "succession") => (2, 1, 0),
            ("furs" or "fur", "empire") => (2, 1, 0),
            ("furs" or "fur", "revolution") => (1, 0, 0),

            ("spice", "succession") => (1, 0, 1),
            ("spice", "empire") => (2, 0, 1),
            ("spice", "revolution") => (3, 0, 1),

            ("fish", "succession") => (2, 0, 1),
            ("fish", "empire") => (2, 0, 0),
            ("fish", "revolution") => (2, 0, 0),

            ("tobacco", "succession") => (3, 0, 1),
            ("tobacco", "empire") => (2, 1, 0),
            ("tobacco", "revolution") => (1, 1, 0),

            ("sugar", "succession") => (2, 0, 0),
            ("sugar", "empire") => (3, 1, 0),
            ("sugar", "revolution") => (3, 0, 0),

            ("cotton", "succession") => (2, 1, 0),
            ("cotton", "empire") => (2, 1, 0),
            ("cotton", "revolution") => (3, 0, 0),

            _ => (0, 0, 0)
        };

        var rewards = new List<string>();
        if (vp > 0) rewards.Add($"+{vp} VP");
        if (tp > 0) rewards.Add($"+{tp} TP");
        if (debt > 0) rewards.Add($"-{debt} Debt");
        string bonusText = rewards.Count > 0 ? string.Join(", ", rewards) : "Scored during Peace Turn";
        return $"Global Demand {slotNumber}: {commodity}\n{era} Era Bonus: {bonusText}";
    }

    private const int AdvantageTraySlotCount = 12;

    public static string GetOfficialAdvantageRules(string advantageName) => advantageName.Trim() switch
    {
        "German Diplomacy" => "Pay 1 DP to unflag Russia, Sweden, or Bavaria.",
        "Silesia Negotiations" or "Silesian Negotiations" => "Pay 1 DP to unflag a space in Prussia or the German States.",
        "Italy Influence" => "Pay 1 DP to unflag a space in Spain or Austria.",
        "Mediterranean Intrigue" => "Place a Conflict marker in Spain, Sardinia, or Austria.",
        "Baltic Trade" => "Reduce Debt by 2.",
        "Central Europe Conflict" => "Place a Conflict marker in any Alliance space in Europe.",
        "Naval Bastion" => "Pay 1 MP to move an opposing Squadron from anywhere to the Navy Box.",
        "Fruit" => "Pay 1 less EP to unflag a Market in the Caribbean.",
        "Rum" => "Pay 1 less EP to unflag a Market in the Caribbean.",
        "Letters of Marque" => "Place a Conflict marker in an unprotected Market in the Caribbean.",
        "Pirate Havens" => "Place a Conflict marker in an unprotected Market in the Caribbean.",
        "Slaving Contracts" => "Pay 2 MP to construct a new Squadron.",
        "Separatist Wars" => "Place a Conflict marker in a Cotton Market.",
        "Raids & Incursions" or "Raids and Incursions" => "Place a Conflict marker in a Market in India.",
        "Power Struggle" => "Place a Conflict marker in a Carnatic Coast Market.",
        "Silk" => "Pay 1 less EP to unflag a Market in India.",
        "Textiles" => "Pay 1 less EP to unflag a Market in India.",
        "Fur Trade" => "Pay 1 EP to unflag a Market in North America.",
        "Iroquois Raids" => "Place a Conflict marker in a Fur Market.",
        "Algonquin Raids" => "Place a Conflict marker in a Fur Market.",
        "Patriot Agitation" => "Place a Conflict marker in North America.",
        "Wheat" => "Pay 1 less EP to unflag a Market in North America.",
        _ => string.Empty
    };

    private static void PopulateDesignAdvantageTray(
        ObservableCollection<AdvantageTileViewModel> target,
        bool isOpponent,
        params (int Index, string Id, string Name, string Region, string ImageFile, bool AcquiredThisTurn, bool IsExhausted, bool CanActivate)[] items)
    {
        target.Clear();
        foreach (var item in items)
        {
            target.Add(new AdvantageTileViewModel
            {
                AdvantageIndex = item.Index,
                Id = item.Id,
                Name = item.Name,
                Region = item.Region,
                RulesText = GetOfficialAdvantageRules(item.Name),
                ImageFile = item.ImageFile,
                IsFaceUp = true,
                AcquiredThisTurn = item.AcquiredThisTurn,
                IsExhausted = item.IsExhausted,
                IsOpponentTile = isOpponent,
                CanActivate = item.CanActivate,
                TileImage = item.IsExhausted
                    ? AssetImageLoader.TryLoadGrayscale(item.ImageFile)
                    : AssetImageLoader.TryLoad(item.ImageFile)
            });
        }
        while (target.Count < AdvantageTraySlotCount)
            target.Add(new AdvantageTileViewModel { IsEmptySlot = true, IsOpponentTile = isOpponent });
    }

    private void RebuildAiApAuditRounds()
    {
        if (IsInDesignMode)
            return;

        AiApAuditRounds.Clear();
        var src = _snapshot.ApAuditRounds;
        if (src is not null)
        {
            // Display newest Action Round at top for quick live inspection
            for (int i = src.Count - 1; i >= 0; i--)
            {
                var r = src[i];
                if (!ShowAllFactionsInApAudit && r.Faction != OpponentFaction)
                    continue;

                var steps = new ObservableCollection<AiApAuditStepViewModel>();
                foreach (var s in r.Steps)
                {
                    steps.Add(new AiApAuditStepViewModel
                    {
                        StepNo = s.StepNo,
                        ActionLabel = s.ActionLabel,
                        CostBreakdown = s.CostBreakdown,
                        DeltaDip = s.DeltaDip,
                        DeltaMil = s.DeltaMil,
                        DeltaEcon = s.DeltaEcon,
                        RemDip = s.RemDip,
                        RemMil = s.RemMil,
                        RemEcon = s.RemEcon
                    });
                }

                AiApAuditRounds.Add(new AiApAuditRoundViewModel
                {
                    Turn = r.Turn,
                    ActionRound = r.ActionRound,
                    Faction = r.Faction,
                    TileSummary = r.TileSummary,
                    AccruedSummary = r.AccruedSummary,
                    StartDip = r.StartDip,
                    StartMil = r.StartMil,
                    StartEcon = r.StartEcon,
                    Steps = steps
                });
            }
        }

        OnPropertyChanged(nameof(AiApAuditCountSummary));
        OnPropertyChanged(nameof(HasNoAiApAuditRounds));
    }

    private void RebuildAdvantageTrays(GameStateDto st)
    {
        HumanAdvantages.Clear();
        OpponentAdvantages.Clear();
        if (_catalog is null)
            return;

        var advSpaces = BoardSpaces
            .Where(s => s.AdvantageIndex.HasValue)
            .OrderBy(s => s.AdvantageIndex!.Value)
            .ToList();

        foreach (var spaceVm in advSpaces)
        {
            int aIdx = spaceVm.AdvantageIndex!.Value;
            if (aIdx >= st.Advantages.Count)
                continue;

            var ast = st.Advantages[aIdx];
            if (!ast.IsFaceUp || string.IsNullOrEmpty(ast.Owner))
                continue;

            bool isHumanOwner = ast.Owner == _selectedHumanFaction;
            var targetTray = isHumanOwner ? HumanAdvantages : OpponentAdvantages;
            if (targetTray.Count >= AdvantageTraySlotCount)
                continue;

            bool isSuspended = IsAdvantageSuspendedInSnapshot(aIdx, st);

            bool canActivate = isHumanOwner
                && !ast.AcquiredThisTurn
                && !ast.IsExhausted
                && !isSuspended
                && _legalAdvantageActions.ContainsKey(aIdx)
                && !_isAiThinking;

            int capturedIdx = aIdx;
            string? faceUpPath = spaceVm.AdvantageFaceUpImageFile
                ?? AssetImageLoader.ResolveFaceUpAdvantagePath(spaceVm.AdvantageFaceDownImageFile);
            BitmapSource? img = ast.IsExhausted
                ? AssetImageLoader.TryLoadGrayscale(faceUpPath)
                : AssetImageLoader.TryLoad(faceUpPath);

            targetTray.Add(new AdvantageTileViewModel
            {
                AdvantageIndex = aIdx,
                Id = spaceVm.Id,
                Name = spaceVm.Name,
                Region = spaceVm.Region,
                RulesText = !string.IsNullOrWhiteSpace(spaceVm.AdvantageRulesText)
                    ? spaceVm.AdvantageRulesText
                    : GetOfficialAdvantageRules(spaceVm.Name),
                ImageFile = faceUpPath ?? string.Empty,
                IsFaceUp = ast.IsFaceUp,
                AcquiredThisTurn = ast.AcquiredThisTurn,
                IsExhausted = ast.IsExhausted,
                IsSuspended = isSuspended,
                IsOpponentTile = !isHumanOwner,
                CanActivate = canActivate,
                TileImage = img,
                ActivateCommand = isHumanOwner
                    ? new AsyncRelayCommand(() => OnSpaceClickedAsync(null, capturedIdx), () => canActivate && !_isAiThinking)
                    : null
            });
        }

        while (HumanAdvantages.Count < AdvantageTraySlotCount)
            HumanAdvantages.Add(new AdvantageTileViewModel { IsEmptySlot = true, IsOpponentTile = false });
        while (OpponentAdvantages.Count < AdvantageTraySlotCount)
            OpponentAdvantages.Add(new AdvantageTileViewModel { IsEmptySlot = true, IsOpponentTile = true });
    }

    private void UpdateGeneralRecordsTrackMarkers()
    {
        var byValue = new Dictionary<int, List<(string Label, BitmapImage? Image)>>();

        void Place(int rawVal, string label, string counterKey)
        {
            int v = Math.Clamp(rawVal, 0, 30);
            if (!byValue.TryGetValue(v, out var list))
            {
                list = new List<(string, BitmapImage?)>();
                byValue[v] = list;
            }
            list.Add((label, LoadCounter(counterKey)));
        }

        Place(Vp, $"Victory Points ({Vp})", "vp");
        Place(_brDebt, $"Britain Debt ({_brDebt})", "debt_britain");
        Place(_brDebtLimit, $"Britain Debt Limit ({_brDebtLimit})", "debt_limit_britain");
        Place(_frDebt, $"France Debt ({_frDebt})", "debt_france");
        Place(_frDebtLimit, $"France Debt Limit ({_frDebtLimit})", "debt_limit_france");
        Place(_brTp, $"Britain Treaty Points ({_brTp})", "tp_britain");
        Place(_frTp, $"France Treaty Points ({_frTp})", "tp_france");

        foreach (var space in BoardSpaces)
        {
            if (space.GeneralRecordsValue is int grVal)
            {
                if (byValue.TryGetValue(grVal, out var markers))
                    space.SetTrackMarkers(markers);
                else
                    space.SetTrackMarkers(Array.Empty<(string, BitmapImage?)>());
            }
        }
    }

    private void UpdateTurnInitiativeAndNavyMarkers()
    {
        bool isWarTurn = Phase == "WarResolution" || !string.IsNullOrWhiteSpace(PendingWar);
        string activeWarKey = NormalizeWarCode(PendingWar, Turn);

        BitmapImage? gameTurnImg = LoadCounter("game_turn");
        BitmapImage? initImg = Initiative == "Britain"
            ? LoadCounter("initiative_britain")
            : LoadCounter("initiative_france");
        BitmapImage? sqBr = LoadCounter("squadron_britain");
        BitmapImage? sqFr = LoadCounter("squadron_france");

        foreach (var space in BoardSpaces)
        {
            if (space.PeaceTurnNumber is int ptNum)
            {
                if (!isWarTurn && ptNum == Turn)
                    space.SetSingleBoxMarker($"Turn {Turn} – Peace", gameTurnImg, size: 90.0);
                else
                    space.SetSingleBoxMarker(null, null, size: 90.0);
            }
            else if (!string.IsNullOrEmpty(space.WarTurnCode))
            {
                if (isWarTurn && string.Equals(space.WarTurnCode, activeWarKey, StringComparison.OrdinalIgnoreCase))
                    space.SetSingleBoxMarker(TurnPhaseScriptLabel, gameTurnImg, size: 84.0, leftOverride: 10.0);
                else
                    space.SetSingleBoxMarker(null, null, size: 84.0);
            }
            else if (space.IsInitiativeBox)
            {
                space.SetSingleBoxMarker($"{Initiative} holds Initiative", initImg, size: 128.0);
            }
            else if (space.IsNavyBox)
            {
                space.SetNavyBoxSquadrons(_brNavyBox, sqBr, _frNavyBox, sqFr);
                space.StatusBadge = (sqBr is not null && sqFr is not null) ? string.Empty : $"BR:{_brNavyBox}  FR:{_frNavyBox}";
            }
        }

        if (!IsInDesignMode)
        {
            UpdateTurnTrackJacobiteMarkers(
                _snapshot.State.JacobiteVictoryMarkers,
                _snapshot.State.JacobiteDefeated);
        }
    }

    private void UpdateTurnTrackJacobiteMarkers(int jacobiteVictories, bool jacobiteDefeated)
    {
        TurnTrackJacobiteMarkers.Clear();

        int clampedVictories = Math.Clamp(jacobiteVictories, 0, 2);
        if (clampedVictories <= 0 && !jacobiteDefeated)
        {
            OnPropertyChanged(nameof(HasTurnTrackJacobiteMarkers));
            return;
        }

        BitmapImage? victoryImg = AssetImageLoader.TryLoad("Assets/Counters/Markers_Jacobite Victory.png")
            ?? AssetImageLoader.TryLoad("Assets/Counters/Markers_JacobiteVictory.png");
        BitmapImage? defeatImg = AssetImageLoader.TryLoad("Assets/Counters/Markers_Jacobite Defeat.png")
            ?? AssetImageLoader.TryLoad("Assets/Counters/Markers_JacobiteDefeat.png");

        // Anchored cleanly along the lower-right edge of WSS (Space_150: left=100, top=3000, w=140, h=182)
        // and WAS (Space_151: left=100, top=2682, w=142, h=176) War Turn boxes without obscuring Turn Track text.
        const double markerSize = 84.0;
        const double wssLeft = 152.0;
        const double wssTop = 3122.0;
        const double wasLeft = 152.0;
        const double wasTop = 2806.0;
        const double gapLeft = 152.0;
        const double gapTop = 2898.0;

        if (clampedVictories >= 1)
        {
            TurnTrackJacobiteMarkers.Add(new TileViewModel
            {
                Id = "Jacobite_Victory_1",
                Name = "Jacobite Victory",
                TileImage = victoryImg,
                Left = wssLeft,
                Top = wssTop,
                Width = markerSize,
                Height = markerSize,
                ToolTipText = $"Jacobite Victory Marker (1/{clampedVictories})\nEarned by France in Jacobite Rebellion.\nAdds +1 VP each time France activates Jacobite Uprisings (M-4) for 3 Military AP (1 VP per Jacobite Victory marker + 1 VP per un-conflicted French flag in Scotland & Ireland, max 4 VP)."
            });
        }

        if (clampedVictories >= 2)
        {
            TurnTrackJacobiteMarkers.Add(new TileViewModel
            {
                Id = "Jacobite_Victory_2",
                Name = "Jacobite Victory #2",
                TileImage = victoryImg,
                Left = wasLeft,
                Top = wasTop,
                Width = markerSize,
                Height = markerSize,
                ToolTipText = "Jacobite Victory Marker (2/2)\nEarned by France in WAS Jacobite Rebellion.\nAdds +1 VP (now +2 VP total from markers) when France activates Jacobite Uprisings (M-4) for 3 Military AP (max 4 VP)."
            });
        }

        if (jacobiteDefeated)
        {
            // Place at WAS bottom edge unless occupied by Victory #2, in which case sit cleanly in the parchment gap below WAS.
            double defLeft = clampedVictories >= 2 ? gapLeft : wasLeft;
            double defTop = clampedVictories >= 2 ? gapTop : wasTop;
            TurnTrackJacobiteMarkers.Add(new TileViewModel
            {
                Id = "Jacobite_Defeat",
                Name = "Jacobite Defeat",
                TileImage = defeatImg,
                Left = defLeft,
                Top = defTop,
                Width = markerSize,
                Height = markerSize,
                ToolTipText = "Jacobite Defeat Marker\nEarned by Britain (WAS4 2+ margin or Papacy-Hanover Negotiations).\nJacobite Uprisings (M-4) is permanently removed from France's active slots and Ministry pool."
            });
        }

        OnPropertyChanged(nameof(HasTurnTrackJacobiteMarkers));
    }

    private void UpdateRegionalAwardTiles(GameStateDto st)
    {
        BitmapImage? awardBack = AssetImageLoader.TryLoad(
            _catalog?.Tiles.AwardBackImage ?? "Assets/Counters/Award_Back.png");

        foreach (var space in BoardSpaces)
        {
            if (!space.IsAwardBox)
                continue;

            int regionIdx = space.Region switch
            {
                "North_America" or "North America" => 0,
                "Europe" => 1,
                "Caribbean" => 2,
                "India" => 3,
                _ => -1
            };

            if (regionIdx < 0 || regionIdx >= st.RegionAwards.Count)
            {
                space.SetRegionalAwardTiles(null, string.Empty, null, string.Empty);
                continue;
            }

            var box = st.RegionAwards[regionIdx];
            BitmapImage? topImg = null;
            string topTip = "Top Regional Award — Scored & Removed";
            if (box.Top is not null)
            {
                (topImg, topTip) = ResolveAwardTileVisual(box.Top.Tile, box.Top.IsRevealed, isTopSlot: true, space.Name, awardBack);
            }

            BitmapImage? botImg = null;
            string botTip = string.Empty;
            if (box.Bottom is not null)
            {
                (botImg, botTip) = ResolveAwardTileVisual(box.Bottom.Tile, box.Bottom.IsRevealed, isTopSlot: false, space.Name, awardBack);
            }

            space.SetRegionalAwardTiles(topImg, topTip, botImg, botTip);
        }
    }

    private (BitmapImage? Image, string ToolTip) ResolveAwardTileVisual(
        string tileKind,
        bool isRevealed,
        bool isTopSlot,
        string boxName,
        BitmapImage? awardBack)
    {
        string slotLabel = isTopSlot ? "Top Award" : "Bottom Award";
        if (!isRevealed)
        {
            return (awardBack, $"{boxName} — {slotLabel} (Face-Down)\nRevealed on the next Peace Turn of this Era.");
        }

        string awardId = tileKind switch
        {
            "Award3" or "AWARD_3" => "AWARD_3",
            "Award2" or "AWARD_2" => "AWARD_2",
            "Award1" or "AWARD_1" => "AWARD_1",
            "Award1Trp" or "AWARD_1_TRP" => "AWARD_1_TRP",
            "Award0Trp" or "AWARD_0_TRP" => "AWARD_0_TRP",
            _ => "AWARD_1"
        };

        var meta = _catalog?.Tiles.AwardTiles.FirstOrDefault(a =>
            string.Equals(a.Id, awardId, StringComparison.OrdinalIgnoreCase));

        (string name, string fallbackPath, string rules) = awardId switch
        {
            "AWARD_3" => ("3 VP Award", "Assets/Counters/Award_3.png", "+3 VP if leading this region by +2 or more flags."),
            "AWARD_2" => ("2 VP Award", "Assets/Counters/Award_2.png", "+2 VP if leading this region by +2 or more flags."),
            "AWARD_1" => ("1 VP Award", "Assets/Counters/Award_1(x2).png", "+1 VP for controlling a simple majority (+1 or more flags) in this region."),
            "AWARD_1_TRP" => ("1 VP + 1 TP Award", "Assets/Counters/Award_1 TRP(x2).png", "+1 VP and +1 Treaty Point for controlling a simple majority (+1 or more flags) in this region."),
            _ => ("1 TP Award", "Assets/Counters/Award_0 TRP(x2).png", "+1 Treaty Point (0 VP) for controlling a simple majority (+1 or more flags) in this region.")
        };

        string finalName = !string.IsNullOrWhiteSpace(meta?.Name) ? meta!.Name : name;
        string finalRules = !string.IsNullOrWhiteSpace(meta?.RulesText) ? meta!.RulesText : rules;
        string imgPath = !string.IsNullOrWhiteSpace(meta?.ImageFile) ? meta!.ImageFile! : fallbackPath;

        return (AssetImageLoader.TryLoad(imgPath), $"{boxName} — {slotLabel}: {finalName}\n{finalRules}");
    }

    private static string NormalizeWarCode(string? pendingWar, int turn)
    {
        if (!string.IsNullOrWhiteSpace(pendingWar))
        {
            return pendingWar.Trim().ToUpperInvariant() switch
            {
                "WSS" => "WSS",
                "WAS" => "WAS",
                "SEVENYEARS" or "7YW" => "SEVENYEARS",
                "AWI" => "AWI",
                _ => pendingWar.Trim().ToUpperInvariant()
            };
        }
        return turn switch
        {
            <= 1 => "WSS",
            2 or 3 => "WAS",
            4 or 5 => "SEVENYEARS",
            _ => "AWI"
        };
    }

    private BitmapImage? LoadCounter(string key)
    {
        if (_catalog is not null && _catalog.Spaces.CounterImages.TryGetValue(key, out string? relPath))
            return AssetImageLoader.TryLoad(relPath);

        // Design-mode / fallback asset paths when _catalog is not loaded from disk
        string? fallbackPath = key switch
        {
            "vp" => "Assets/Counters/Markers_VictoryPoints.png",
            "debt_britain" => "Assets/Counters/Debt_Britain.png",
            "debt_limit_britain" => "Assets/Counters/DebtLimit_Britain.png",
            "debt_france" => "Assets/Counters/Debt_France.png",
            "debt_limit_france" => "Assets/Counters/DebtLimit_France.png",
            "tp_britain" => "Assets/Counters/TP_Britain.png",
            "tp_france" => "Assets/Counters/TP_France.png",
            "game_turn" => "Assets/Counters/GameTurn.png",
            "initiative_britain" => "Assets/Counters/Initiative_Britain.png",
            "initiative_france" => "Assets/Counters/Initiative_France.png",
            "squadron_britain" => "Assets/Counters/Squadron_Britain.png",
            "squadron_france" => "Assets/Counters/Squadron_France.png",
            "control_usa" => "Assets/Counters/Control_USA.png",
            _ => null
        };
        return AssetImageLoader.TryLoad(fallbackPath);
    }

    private TileViewModel CreateTileVm(
        int tileIdx,
        bool isAvailable,
        bool isSelected,
        bool isUsed,
        string tileStatus = "Available",
        string? draftedBy = null,
        int? draftOrder = null)
    {
        var t = _catalog!.Tiles.InvestmentTiles[tileIdx];
        return new TileViewModel
        {
            TileIndex = tileIdx,
            Id = t.Id,
            Name = t.Name,
            MajorAction = t.MajorActionType,
            MinorAction = t.MinorActionType,
            DiplomacyAp = t.DiplomacyAp,
            MilitaryAp = t.MilitaryAp,
            EconomicAp = t.EconomicAp,
            HasEventIcon = t.MajorEvent,
            HasMilUpgradeIcon = t.AllowsMilitaryUpgrade,
            ImageFile = t.ImageFile ?? string.Empty,
            TileImage = AssetImageLoader.TryLoad(t.ImageFile),
            IsAvailable = isAvailable,
            IsSelected = isSelected,
            IsUsed = isUsed,
            TileStatus = tileStatus,
            DraftedBy = draftedBy,
            DraftOrder = draftOrder,
            DraftCommand = new AsyncRelayCommand(
                () => ExecuteHumanActionAsync(new ActionDto { Type = "DraftInvestmentTile", TileIdx = tileIdx }),
                () => isAvailable && tileStatus == "Available" && !_isAiThinking)
        };
    }

    private CardViewModel CreateEventCardVm(
        int cardIdx,
        string zone,
        bool isPlayable,
        bool requiresTp,
        Dictionary<string, List<string>>? activeMinistryKeywords = null,
        bool showBonusMatchBadge = false,
        GameStateDto? stateDto = null,
        bool hasBoeOverrideReady = false,
        bool hasCondorcetOverrideReady = false,
        bool isDiscardable = false)
    {
        var c = _catalog!.Cards.EventCards[cardIdx];
        bool keywordMatches = false;
        string matchLabel = string.Empty;
        string matchTip = string.Empty;
        if (activeMinistryKeywords is not null && !string.IsNullOrWhiteSpace(c.BonusCondition))
        {
            string bonusCond = c.BonusCondition.Trim();
            if (activeMinistryKeywords.TryGetValue(bonusCond, out var matchingMinistries) && matchingMinistries.Count > 0)
            {
                keywordMatches = true;
                string ministriesStr = string.Join(" / ", matchingMinistries);
                matchLabel = $"★ {bonusCond.ToUpperInvariant()} BONUS";
                matchTip = $"★ Ministry Bonus Match: {bonusCond} ({ministriesStr}) — Playing this Event triggers its Bonus effect!";
            }
        }

        // Detect once-per-turn Event Override applicability (M-8 Bank of England / M-25 Marquis de Condorcet)
        bool hasOverride = false;
        string overrideLabel = string.Empty;
        string overrideTip = string.Empty;
        if (showBonusMatchBadge && isPlayable && !requiresTp && stateDto is not null)
        {
            bool isEconIcon = string.Equals(c.TileMatchIcon, "Economic", StringComparison.OrdinalIgnoreCase);
            bool majorIsEcon = string.Equals(stateDto.ActiveMajorAction, "Economic", StringComparison.OrdinalIgnoreCase);
            bool iconMatchesMajor = string.IsNullOrWhiteSpace(c.TileMatchIcon)
                || string.Equals(c.TileMatchIcon, stateDto.ActiveMajorAction, StringComparison.OrdinalIgnoreCase);

            if (hasBoeOverrideReady && stateDto.CanPlayEvent && isEconIcon && !majorIsEcon)
            {
                hasOverride = true;
                overrideLabel = "★ Bank of England Override";
                overrideTip = "★ Bank of England (M-8) Override: Playable on a non-Economic Event tile once per turn!";
            }
            else if (hasCondorcetOverrideReady && !stateDto.CanPlayEvent && iconMatchesMajor)
            {
                hasOverride = true;
                overrideLabel = "★ Condorcet Override";
                overrideTip = "★ Marquis de Condorcet (M-25) Override: Playable even without an Event symbol on your tile once per turn!";
            }
        }

        return new CardViewModel
        {
            Index = cardIdx,
            Id = c.Id,
            Title = c.Title,
            CardType = "Event",
            Era = c.Era,
            Faction = c.Faction,
            TileMatchIcon = c.TileMatchIcon ?? string.Empty,
            BonusCondition = c.BonusCondition ?? string.Empty,
            RulesText = c.RulesText,
            ImageFile = c.ImageFile ?? string.Empty,
            CardImage = AssetImageLoader.TryLoad(c.ImageFile),
            Zone = zone,
            IsPlayable = isPlayable,
            IsDiscardable = isDiscardable,
            RequiresTp = requiresTp,
            HasMinistryBonusMatch = keywordMatches && showBonusMatchBadge,
            MinistryBonusMatchLabel = matchLabel,
            MinistryBonusMatchToolTip = matchTip,
            HasMinistryEventOverride = hasOverride,
            MinistryEventOverrideLabel = overrideLabel,
            MinistryEventOverrideToolTip = overrideTip,
            PlayCommand = isDiscardable
                ? new AsyncRelayCommand(
                    () => ExecuteHumanActionAsync(new ActionDto { Type = "DiscardEventCard", CardIdx = cardIdx }),
                    () => isDiscardable && !_isAiThinking)
                : new AsyncRelayCommand(
                    () => OnHumanPlayEventClickedAsync(cardIdx, requiresTp),
                    () => isPlayable && !_isAiThinking)
        };
    }

    private async Task OnHumanPlayEventClickedAsync(int cardIdx, bool requiresTp)
    {
        if (_catalog is null || _isAiThinking)
            return;

        if (_snapshot.EventCardTargets.TryGetValue(cardIdx, out var targets) && targets.Count >= 2)
        {
            var c = _catalog.Cards.EventCards[cardIdx];
            EventTargetModalTitle = $"{c.Id} — {c.Title}";
            EventTargetModalSubtitle = $"Select a target board space for {c.Title}:";
            EventTargetChoices.Clear();
            foreach (int sIdx in targets)
            {
                if (sIdx < 0 || sIdx >= _catalog.Spaces.Spaces.Count)
                    continue;
                var meta = _catalog.Spaces.Spaces[sIdx];
                string control = sIdx < _snapshot.State.Spaces.Count ? _snapshot.State.Spaces[sIdx].Alignment : "Neutral";
                string comm = !string.IsNullOrWhiteSpace(meta.Commodity) ? $" • {meta.Commodity}" : string.Empty;
                int capturedTarget = sIdx;
                EventTargetChoices.Add(new EventTargetChoiceViewModel
                {
                    SpaceIndex = sIdx,
                    SpaceName = meta.Name,
                    Detail = $"{meta.Region.Replace('_', ' ')} • {meta.SubCategory.Replace('_', ' ')}{comm} • Control: {control}",
                    SelectCommand = new AsyncRelayCommand(async () =>
                    {
                        IsEventTargetModalOpen = false;
                        await ExecuteHumanActionAsync(new ActionDto
                        {
                            Type = "PlayEventCard",
                            CardIdx = cardIdx,
                            PayTp = requiresTp,
                            TargetSpaceIdx = capturedTarget
                        });
                    })
                });
            }
            IsEventTargetModalOpen = true;
            return;
        }

        int? singleTarget = (_snapshot.EventCardTargets.TryGetValue(cardIdx, out var single) && single.Count == 1)
            ? single[0]
            : null;
        await ExecuteHumanActionAsync(new ActionDto
        {
            Type = "PlayEventCard",
            CardIdx = cardIdx,
            PayTp = requiresTp,
            TargetSpaceIdx = singleTarget
        });
    }

    private static (bool HasActive, string ShortLabel) GetMinistryAbilityMeta(string ministryId) => ministryId switch
    {
        "M-1" => (true, "+Dip AP (1/Turn)"),
        "M-4" => (true, "3 MP → +VP (1/Turn)"),
        "M-5" => (true, "Draw/Discard (1/Turn)"),
        "M-8" => (true, "Debt Limit +1 (1/Turn)"),
        "M-9" => (true, "Place Huguenots (1/Turn)"),
        "M-10" => (true, "Discard → +1 TP (1/Turn)"),
        "M-11" => (true, "+1 Mil AP (1/Turn)"),
        "M-15" => (true, "+1 Dip AP (1/Turn)"),
        "M-16" => (true, "-1 DP Unflag (1/Turn)"),
        "M-20" => (true, "+2 DP Scot/Ire (1/Turn)"),
        "M-21" => (true, "Mark GD Comm (1/Turn)"),
        "M-22" => (true, "+DP / Ireland (1/Turn)"),
        _ => (false, string.Empty)
    };

    private static string GetMinistryMissingPrerequisiteText(string ministryId) => ministryId switch
    {
        "M-1" => "Requires a Diplomatic Action tile and French control of Savoy, Sardinia, or a Spain/Austria Prestige space.",
        "M-4" => "Requires 3 Military AP and at least 1 French Scotland/Ireland space or Jacobite Victory marker.",
        "M-5" => "Requires at least 1 Event card remaining in the Draw Deck or Discard Pile.",
        "M-8" => "Debt Limit is already at maximum (30).",
        "M-9" => "Requires a French-controlled Territory in North America or the Caribbean without a Huguenots marker.",
        "M-10" => "Requires a British Squadron in Europe and at least 1 Event card in hand.",
        "M-11" => "Requires a drafted Investment Tile with a Military Action.",
        "M-15" => "Requires a drafted Investment Tile with a Diplomatic Action.",
        "M-16" => "Discount is already active for this Action Round.",
        "M-20" => "Requires a Diplomatic Action tile and a non-British space in Scotland or Ireland.",
        "M-21" => "Requires active Global Demand commodities this Turn.",
        "M-22" => "Requires a Diplomatic Major Action tile and at least 1 British-controlled space in Ireland.",
        _ => "Prerequisites for this Ministry ability are not currently met."
    };

    private void RebuildActiveMinistrySlots(
        ObservableCollection<CardViewModel> target,
        List<ActiveMinistrySlotDto?>? slots,
        List<bool>? usedThisTurn,
        HashSet<int>? legalActivateSlots,
        GameStateDto st,
        bool isHumanTurn,
        bool isOpponent)
    {
        target.Clear();
        for (int slotIdx = 0; slotIdx < 2; slotIdx++)
        {
            var slot = (slots is not null && slotIdx < slots.Count) ? slots[slotIdx] : null;
            if (slot is not null && slot.MinistryIdx >= 0 && _catalog is not null && slot.MinistryIdx < _catalog.Cards.MinistryCards.Count)
            {
                var mDef = _catalog.Cards.MinistryCards[slot.MinistryIdx];
                var (hasActive, shortLabel) = GetMinistryAbilityMeta(mDef.Id);
                bool isUsed = usedThisTurn is not null && slotIdx < usedThisTurn.Count && usedThisTurn[slotIdx];
                bool canActivate = !isOpponent && hasActive && !isUsed
                    && legalActivateSlots is not null && legalActivateSlots.Contains(slotIdx);
                int capturedSlot = slotIdx;

                string btnText = isUsed ? "Used this Turn" : shortLabel;
                string btnTip;
                if (isUsed)
                {
                    btnTip = $"{mDef.Title} ({mDef.Id}): Already used this Turn (refreshes during Reset Phase).\n{mDef.RulesText}";
                }
                else if (canActivate)
                {
                    btnTip = $"{mDef.Title} ({mDef.Id}): Ready — click to activate once-per-turn ability.\n{mDef.RulesText}";
                }
                else if (!isHumanTurn || st.Phase != "ActionRoundSpendAp")
                {
                    btnTip = $"{mDef.Title} ({mDef.Id}): Available during your Action Round (Spend AP phase).\n{mDef.RulesText}";
                }
                else
                {
                    btnTip = $"{mDef.Title} ({mDef.Id}): {GetMinistryMissingPrerequisiteText(mDef.Id)}\n{mDef.RulesText}";
                }

                bool hasSecondary = false;
                bool secondaryReady = false;
                string secondaryLabel = string.Empty;
                string secondaryTip = string.Empty;
                if (!isOpponent && mDef.Id == "M-8")
                {
                    hasSecondary = true;
                    secondaryReady = !st.TurnM8EconEventUsed;
                    secondaryLabel = secondaryReady
                        ? "Econ Event Override: Ready (1/Turn)"
                        : "Econ Event Override: Used this Turn";
                    secondaryTip = secondaryReady
                        ? "Bank of England (M-8) Clause 2 — Ready:\nOnce per turn, you may play any Economic Event Card from hand on a non-Economic Event tile (tile must still have the Event symbol). Click PLAY EVENT on an Economic card in hand during ActionRoundPlayEvent to use."
                        : "Bank of England (M-8) Clause 2 — Used this Turn:\nAlready used this Turn to play an Economic Event on a non-Economic Event tile (refreshes during Reset Phase).";
                }
                else if (!isOpponent && mDef.Id == "M-25")
                {
                    hasSecondary = true;
                    secondaryReady = !st.TurnM25EventUsed;
                    secondaryLabel = secondaryReady
                        ? "Event Override: Ready (1/Turn)"
                        : "Event Override: Used this Turn";
                    secondaryTip = secondaryReady
                        ? "Marquis de Condorcet (M-25) — Ready:\nOnce per turn, you may play an Event Card matching your drafted Investment Tile's Major Action even if the tile lacks the Event symbol. Click PLAY EVENT in hand during ActionRoundPlayEvent to use."
                        : "Marquis de Condorcet (M-25) — Used this Turn:\nAlready used this Turn to play an Event without an Event symbol (refreshes during Reset Phase).";
                }

                var baseVm = CreateMinistryCardVm(
                    slot.MinistryIdx,
                    selectable: false,
                    isRevealed: slot.IsRevealed,
                    isOpponent: isOpponent);

                target.Add(new CardViewModel
                {
                    Index = baseVm.Index,
                    Id = baseVm.Id,
                    Title = baseVm.Title,
                    CardType = baseVm.CardType,
                    Era = baseVm.Era,
                    Faction = baseVm.Faction,
                    KeywordsText = baseVm.KeywordsText,
                    RulesText = baseVm.RulesText,
                    ImageFile = baseVm.ImageFile,
                    CardImage = baseVm.CardImage,
                    CardBackImage = baseVm.CardBackImage,
                    IsOpponentCard = baseVm.IsOpponentCard,
                    IsRevealed = baseVm.IsRevealed,
                    MinistrySlotIndex = slotIdx,
                    HasActiveMinistryAbility = hasActive,
                    CanActivateMinistryAbility = canActivate,
                    IsMinistryAbilityUsedThisTurn = isUsed,
                    MinistryAbilityButtonText = btnText,
                    MinistryAbilityToolTip = btnTip,
                    HasSecondaryMinistryAbility = hasSecondary,
                    IsSecondaryMinistryAbilityReady = secondaryReady,
                    SecondaryMinistryAbilityLabel = secondaryLabel,
                    SecondaryMinistryAbilityToolTip = secondaryTip,
                    ActivateMinistryCommand = hasActive && !isOpponent
                        ? new AsyncRelayCommand(() => ActivateMinistrySlotAsync(capturedSlot), () => canActivate && !IsAiThinking)
                        : null
                });
            }
            else
            {
                target.Add(new CardViewModel
                {
                    Index = -1,
                    Id = $"SLOT_{slotIdx + 1}",
                    Title = $"Ministry Slot {slotIdx + 1}",
                    CardType = "Ministry",
                    IsOpponentCard = isOpponent,
                    IsEmptySlot = true,
                    MinistrySlotIndex = slotIdx,
                    CardBackImage = CardBackImage
                });
            }
        }
    }

    private void ToggleModalMinistrySelection(CardViewModel card)
    {
        if (card.IsSelectedInModal)
        {
            card.IsSelectedInModal = false;
        }
        else if (SelectedModalMinistryCount < RequiredMinistrySelections)
        {
            card.IsSelectedInModal = true;
        }
        RaiseMinistrySelectionState();
    }

    public async Task ConfirmMinistrySelectionAsync()
    {
        if (_bridge is null || _isAiThinking || !CanConfirmMinistrySelection)
            return;

        var chosen = SelectableMinistries
            .Where(c => c.IsSelectedInModal)
            .Select(c => c.Index)
            .ToList();

        if (chosen.Count != RequiredMinistrySelections)
            return;

        try
        {
            string? lastJson = null;
            if (_isMinistryExchangeStep)
            {
                var chosenSet = new HashSet<int>(chosen);
                var replacements = chosen
                    .Where(idx => !_exchangeableMinistrySlots.Any(s => s.CurrentMinistryIdx == idx))
                    .ToList();
                int repCursor = 0;
                foreach (var (slotIdx, curIdx) in _exchangeableMinistrySlots)
                {
                    if (!chosenSet.Contains(curIdx) && repCursor < replacements.Count)
                    {
                        var swapAct = new ActionDto
                        {
                            Type = "ExchangeMinistry",
                            SlotIdx = slotIdx,
                            MinistryIdx = replacements[repCursor++]
                        };
                        lastJson = _bridge.ApplyActionJson(JsonSerializer.Serialize(swapAct, JsonOpts));
                        AddLog($"{SelectedHumanFaction}: {DescribeAction(swapAct)}");
                    }
                }
                // Check if player still needs FinishMinistryPhase (e.g., kept 1+ face-down Ministries)
                if (lastJson is not null)
                    ApplySnapshot(lastJson);
                if (IsMinistrySelectionPhase && _snapshot.LegalActions.Any(a => a.Type == "FinishMinistryPhase"))
                {
                    var finishAct = new ActionDto { Type = "FinishMinistryPhase" };
                    lastJson = _bridge.ApplyActionJson(JsonSerializer.Serialize(finishAct, JsonOpts));
                    AddLog($"{SelectedHumanFaction}: {DescribeAction(finishAct)}");
                    ApplySnapshot(lastJson);
                }
            }
            else
            {
                foreach (int mIdx in chosen)
                {
                    var act = new ActionDto { Type = "SelectMinistry", MinistryIdx = mIdx };
                    string actionJson = JsonSerializer.Serialize(act, JsonOpts);
                    lastJson = _bridge.ApplyActionJson(actionJson);
                    AddLog($"{SelectedHumanFaction}: {DescribeAction(act)}");
                }
                if (lastJson is not null)
                    ApplySnapshot(lastJson);
            }
            await AdvanceEngineAndAiTurnsAsync();
        }
        catch (Exception ex)
        {
            StatusBanner = $"Ministry selection failed: {ex.Message}";
        }
    }

    private void RaiseMinistrySelectionState()
    {
        if (!IsMinistrySelectionPhase && _isMinistryModalMinimized)
            _isMinistryModalMinimized = false;
        OnPropertyChanged(nameof(IsMinistryModalVisible));
        OnPropertyChanged(nameof(IsMinistryModalMinimizedBannerVisible));
        OnPropertyChanged(nameof(HasPlayerHandCards));
        OnPropertyChanged(nameof(SelectedModalMinistryCount));
        OnPropertyChanged(nameof(MinistrySelectionCounterText));
        OnPropertyChanged(nameof(MinistrySelectionSubtitle));
        OnPropertyChanged(nameof(CanConfirmMinistrySelection));
        ConfirmMinistrySelectionCommand.RaiseCanExecuteChanged();
    }

    private CardViewModel CreateMinistryCardVm(int minIdx, bool selectable, bool isRevealed, bool isOpponent)
    {
        var m = _catalog!.Cards.MinistryCards[minIdx];
        string synergyLabel = string.Empty;
        string synergyTip = string.Empty;
        if (selectable && !isOpponent && m.Keywords.Count > 0 && _snapshot.State.CardZones.Count == _catalog.Cards.EventCards.Count)
        {
            string humanZone = _selectedHumanFaction == "Britain" ? "InBritainHand" : "InFranceHand";
            var matchedKw = new List<string>();
            var matchedCards = new List<string>();
            for (int cIdx = 0; cIdx < _catalog.Cards.EventCards.Count; cIdx++)
            {
                if (_snapshot.State.CardZones[cIdx] != humanZone)
                    continue;
                var ec = _catalog.Cards.EventCards[cIdx];
                string bonusCond = ec.BonusCondition ?? string.Empty;
                foreach (var kw in m.Keywords)
                {
                    if (!string.IsNullOrWhiteSpace(kw) && bonusCond.Contains(kw, StringComparison.OrdinalIgnoreCase))
                    {
                        if (!matchedKw.Contains(kw, StringComparer.OrdinalIgnoreCase))
                            matchedKw.Add(kw);
                        if (!matchedCards.Contains(ec.Title, StringComparer.OrdinalIgnoreCase))
                            matchedCards.Add(ec.Title);
                    }
                }
            }
            if (matchedKw.Count > 0)
            {
                synergyLabel = $"★ Hand Match: {string.Join(", ", matchedKw)}";
                synergyTip = $"Matches Event Card(s) in your hand: {string.Join(", ", matchedCards)}";
            }
        }

        CardViewModel? cardVm = null;
        cardVm = new CardViewModel
        {
            Index = minIdx,
            Id = m.Id,
            Title = m.Title,
            CardType = "Ministry",
            Era = m.Era,
            Faction = m.Faction,
            KeywordsText = m.Keywords.Count > 0 ? string.Join(" • ", m.Keywords) : "None",
            RulesText = m.RulesText,
            ImageFile = m.ImageFile ?? string.Empty,
            CardImage = AssetImageLoader.TryLoad(m.ImageFile),
            CardBackImage = CardBackImage,
            IsOpponentCard = isOpponent,
            IsRevealed = isRevealed,
            IsPlayable = selectable,
            HandSynergyLabel = synergyLabel,
            HandSynergyToolTip = synergyTip,
            PlayCommand = new AsyncRelayCommand(
                () => ExecuteHumanActionAsync(new ActionDto { Type = "SelectMinistry", MinistryIdx = minIdx }),
                () => selectable && !_isAiThinking),
            ToggleSelectCommand = new RelayCommand(
                () => { if (cardVm is not null) ToggleModalMinistrySelection(cardVm); },
                () => selectable && !_isAiThinking)
        };
        return cardVm;
    }

    private static string BuildSpaceBadge(SpaceStateDto ss, bool isFort)
    {
        var parts = new List<string>();
        if (ss.Alignment is "Britain" or "France" or "Spain")
            parts.Add(ss.Alignment[..2].ToUpperInvariant());
        if (isFort && ss.FortDamaged)
            parts.Add("DMG");
        if (!string.IsNullOrEmpty(ss.Squadron))
            parts.Add($"SQ:{ss.Squadron[..2].ToUpperInvariant()}");
        if (ss.ConflictMarkers > 0)
            parts.Add($"!{ss.ConflictMarkers}");
        return string.Join(" ", parts);
    }

    private string BuildHumanPromptBanner()
    {
        if (IsScoringModalOpen)
            return $"{ScoringModalTitle} — Review Steps 1–3 and click '{ScoringContinueButtonText}'.";

        if (HasActiveWarResolution)
            return WarResPhaseStatus;

        if (IsBasicWarTileSetupOpen)
            return BasicWarSetupIsComplete
                ? $"Rule 7.6 — Review your privately revealed {BasicWarSetupTitle} tiles and click Continue."
                : $"Rule 7.6 — {BasicWarSetupProgressText}";

        if (IsBonusWarTilePlacementOpen)
            return IsBonusWarTileUnpicked
                ? $"Rule 5.6.1 — Click a face-down {PendingWarAbbreviation} Bonus War Tile to draw and inspect it privately."
                : $"Rule 5.6.1 — Assign your drawn Bonus War Tile into a {PendingWarAbbreviation} theater.";

        if (IsOpponentWarTileRemovalOpen)
            return OpponentWarTileRemovalPrompt;

        return _phase switch
        {
            "EventHandDiscard" => $"Turn {Turn} ({Era}) — Hand has {PlayerHand.Count} Event Cards (max 3). Click '✕ DISCARD' on an excess card below.",
            "MinistrySelection" => $"Turn {Turn} ({Era}) — Select 2 Ministry Cards in the Ministry Selection popup.",
            "ActionRoundSelectTile" => $"AR {ActionRound}/8 — Draft an Investment Tile from the left sidebar.",
            "ActionRoundPlayEvent" => $"AR {ActionRound}/8 — Play a highlighted Event Card from your hand or click Skip Event.",
            "ActionRoundSpendAp" => $"AR {ActionRound}/8 — Spend AP (DIP {DipAp} / ECO {EconAp} / MIL {MilAp}) on highlighted board spaces, or End Action Round.",
            _ => $"Turn {Turn} ({Era}) — {Phase}"
        };
    }

    private void LogHumanAction(ActionDto act, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        if (act.Type is "ResolveScoring" or "ResolveNextWarTheater" or "SpendWarConquestPoint" or "FinishWarConquest" or "SelectWarTileCasualty" or "AdvanceWarTheater" or "ResolveWar")
        {
            AppendEnginePublicLogDelta(beforeSnap, afterSnap);
            return;
        }
        if (act.Type == "PickBasicWarTile")
        {
            int pos = afterSnap.PendingBasicWarSetup?.PlacedCount ?? 1;
            AddLog($"{SelectedHumanFaction} draws a Basic War Tile into Theater {pos}");
            return;
        }
        if (act.Type == "ConfirmBasicWarSetup")
        {
            return;
        }
        if (act.Type == "BuyBonusWarTile")
        {
            AddLog($"{SelectedHumanFaction} draws 1 Bonus War Tile");
            return;
        }
        if (act.Type == "PickBonusWarTile")
        {
            // Strict Fog of War: never log drawn Bonus War Tile name or strength;
            // theater assignment is logged cleanly upon PlaceBonusWarTile.
            return;
        }
        if (act.Type == "PlaceBonusWarTile")
        {
            LogHumanPlacedBonusWarTile(act, beforeSnap, afterSnap);
            return;
        }
        if (act.Type == "DiscardEventCard")
        {
            string? discLine = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} discards ", beforeSnap, afterSnap);
            AddLog(discLine ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            return;
        }
        if (act.Type == "PlayEventCard")
        {
            string? eventLine = ExtractEngineEventLogLine(SelectedHumanFaction, beforeSnap, afterSnap);
            AddLog(eventLine ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            LogWarTilePlacement(SelectedHumanFaction, revealDetails: true, beforeSnap, afterSnap);
            return;
        }
        if (act.Type == "ActivateAdvantage")
        {
            string? advLine = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} activates ", beforeSnap, afterSnap);
            AddLog(advLine ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            return;
        }
        if (act.Type == "ShiftSpace")
        {
            string? shiftLine = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} unflags ", beforeSnap, afterSnap)
                ?? ExtractEnginePrefixLogLine($"{SelectedHumanFaction} flags ", beforeSnap, afterSnap);
            AddLog(shiftLine ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            if (afterSnap.State.LastDiscardedMinorAp > 0)
            {
                string mShort = FormatApShort(afterSnap.State.LastDiscardedMinorApType);
                AddLog($"{SelectedHumanFaction}: Rule 5.3.2 discarded {afterSnap.State.LastDiscardedMinorAp} unspent Minor {mShort} remainder");
            }
            return;
        }
        if (act.Type == "BuildOrRepairFort")
        {
            string? line = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} builds Fort ", beforeSnap, afterSnap)
                ?? ExtractEnginePrefixLogLine($"{SelectedHumanFaction} repairs friendly Fort ", beforeSnap, afterSnap)
                ?? ExtractEnginePrefixLogLine($"{SelectedHumanFaction} captures & repairs damaged Fort ", beforeSnap, afterSnap);
            AddLog(line ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            if (afterSnap.State.LastDiscardedMinorAp > 0)
            {
                string mShort = FormatApShort(afterSnap.State.LastDiscardedMinorApType);
                AddLog($"{SelectedHumanFaction}: Rule 5.3.2 discarded {afterSnap.State.LastDiscardedMinorAp} unspent Minor {mShort} remainder");
            }
            return;
        }
        if (act.Type == "DeploySquadron")
        {
            string? line = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} deploys Squadron ", beforeSnap, afterSnap)
                ?? ExtractEnginePrefixLogLine($"{SelectedHumanFaction} relocates Squadron ", beforeSnap, afterSnap);
            AddLog(line ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            if (afterSnap.State.LastDiscardedMinorAp > 0)
            {
                string mShort = FormatApShort(afterSnap.State.LastDiscardedMinorApType);
                AddLog($"{SelectedHumanFaction}: Rule 5.3.2 discarded {afterSnap.State.LastDiscardedMinorAp} unspent Minor {mShort} remainder");
            }
            return;
        }
        if (act.Type == "RemoveConflict")
        {
            string? line = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} removes Conflict marker ", beforeSnap, afterSnap);
            AddLog(line ?? $"{SelectedHumanFaction}: {DescribeAction(act)}");
            if (afterSnap.State.LastDiscardedMinorAp > 0)
            {
                string mShort = FormatApShort(afterSnap.State.LastDiscardedMinorApType);
                AddLog($"{SelectedHumanFaction}: Rule 5.3.2 discarded {afterSnap.State.LastDiscardedMinorAp} unspent Minor {mShort} remainder");
            }
            return;
        }
        if (act.Type == "ActivateMinistry")
        {
            string? minLine = ExtractEnginePrefixLogLine($"{SelectedHumanFaction} activates Ministry ", beforeSnap, afterSnap);
            AddLog(minLine ?? $"{SelectedHumanFaction}: Activated Ministry ability");
            return;
        }
        if (act.Type == "SpendTreatyPointForAp")
        {
            AddLog($"{SelectedHumanFaction}: Spent 1 TP -> +1 {act.ApType} AP (Rule 9.1)");
            return;
        }
        AddLog($"{SelectedHumanFaction}: {DescribeAction(act)}");
        if (afterSnap.State.LastDiscardedMinorAp > 0)
        {
            string mShort = FormatApShort(afterSnap.State.LastDiscardedMinorApType);
            AddLog($"{SelectedHumanFaction}: Rule 5.3.2 discarded {afterSnap.State.LastDiscardedMinorAp} unspent Minor {mShort} remainder");
        }
        // Also log any Event-granted War Tile placement with full human tile details
        LogWarTilePlacement(SelectedHumanFaction, revealDetails: true, beforeSnap, afterSnap);
    }

    private void OpenSquadronDeploySourceModal(int targetSpaceIdx, List<ActionDto> deployActs)
    {
        if (_catalog is null || targetSpaceIdx < 0 || targetSpaceIdx >= _catalog.Spaces.Spaces.Count)
            return;

        var targetMeta = _catalog.Spaces.Spaces[targetSpaceIdx];
        bool isEnemy = targetSpaceIdx < _snapshot.State.Spaces.Count
            && !string.IsNullOrEmpty(_snapshot.State.Spaces[targetSpaceIdx].Squadron)
            && !string.Equals(_snapshot.State.Spaces[targetSpaceIdx].Squadron, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);

        int mrSurcharge = 0;
        if (_snapshot.State.ArVisitedRegionsByAp.Count >= 3)
        {
            int regBit = targetMeta.Region switch
            {
                "North_America" or "North America" => 1 << 0,
                "Europe" => 1 << 1,
                "Caribbean" => 1 << 2,
                "India" => 1 << 3,
                _ => 0
            };
            int mpMask = _snapshot.State.ArVisitedRegionsByAp[1];
            if (regBit != 0 && mpMask != 0 && (mpMask & regBit) == 0)
                mrSurcharge = 1;
        }
        string mrNote = mrSurcharge > 0 ? " + 1 MP Multi-Region (Rule 5.3.4)" : string.Empty;

        EventTargetModalTitle = $"Deploy Squadron → {targetMeta.Name}";
        EventTargetModalSubtitle = isEnemy
            ? $"Rule 5.6.6 — Choose Squadron source to displace enemy Squadron at {targetMeta.Name} (3 MP from Navy Box, or 2 MP relocating on-map):"
            : $"Rule 5.6.6 — Choose Squadron source to deploy into empty {targetMeta.Name} (1 MP):";

        EventTargetChoices.Clear();
        foreach (var act in deployActs)
        {
            var capturedAct = act;
            if (act.FromSpaceIdx is null)
            {
                int baseCost = isEnemy ? 3 : 1;
                string desc = isEnemy
                    ? $"{baseCost} MP (From Navy Box vs Enemy Squadron){mrNote}"
                    : $"{baseCost} MP (From Navy Box → Empty Naval){mrNote}";
                EventTargetChoices.Add(new EventTargetChoiceViewModel
                {
                    SpaceIndex = targetSpaceIdx,
                    SpaceName = "Deploy from Navy Box",
                    Detail = desc,
                    SelectCommand = new AsyncRelayCommand(async () =>
                    {
                        IsEventTargetModalOpen = false;
                        await ExecuteHumanActionAsync(capturedAct);
                    })
                });
            }
            else if (act.FromSpaceIdx is int srcIdx && srcIdx >= 0 && srcIdx < _catalog.Spaces.Spaces.Count)
            {
                var srcMeta = _catalog.Spaces.Spaces[srcIdx];
                int baseCost = isEnemy ? 2 : 1;
                string desc = isEnemy
                    ? $"{baseCost} MP (Relocate On-Map vs Enemy Squadron){mrNote} • Vacates {srcMeta.Name}"
                    : $"{baseCost} MP (Relocate On-Map → Empty Naval){mrNote} • Vacates {srcMeta.Name}";
                EventTargetChoices.Add(new EventTargetChoiceViewModel
                {
                    SpaceIndex = srcIdx,
                    SpaceName = $"Relocate from {srcMeta.Name}",
                    Detail = desc,
                    SelectCommand = new AsyncRelayCommand(async () =>
                    {
                        IsEventTargetModalOpen = false;
                        await ExecuteHumanActionAsync(capturedAct);
                    })
                });
            }
        }
        IsEventTargetModalOpen = true;
    }

    private string ExplainInvalidNavalClick(SpaceMetaDto meta, SpaceStateDto ss)
    {
        bool isEnemy = !string.IsNullOrEmpty(ss.Squadron)
            && !string.Equals(ss.Squadron, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);
        int boxSq = _selectedHumanFaction == "Britain" ? _brNavyBox : _frNavyBox;
        bool hasOnMapSq = _snapshot.State.Spaces.Any(s =>
            string.Equals(s.Squadron, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase));

        if (boxSq <= 0 && !hasOnMapSq)
            return $"{meta.Name}: No Squadrons available in Navy Box or on map (click Build Squadron first, 4 MP base).";

        return isEnemy
            ? $"{meta.Name}: Rule 5.6.6 — Displacing enemy Squadron costs 3 MP (From Navy Box) or 2 MP (Relocate On-Map), plus any Rule 5.3.4 surcharge (have {MilAp} MP)."
            : $"{meta.Name}: Rule 5.6.6 — Deploying into empty Naval space costs 1 MP (plus any Rule 5.3.4 surcharge; have {MilAp} MP).";
    }

    private string ExplainInvalidFortClick(SpaceMetaDto meta, SpaceStateDto ss, bool isOwned)
    {
        int printed = Math.Max(1, meta.ControlCost ?? 3);
        if (isOwned && !ss.FortDamaged)
            return $"{meta.Name}: Fort is already built and undamaged.";

        if (!isOwned && !string.Equals(ss.Alignment, "Neutral", StringComparison.OrdinalIgnoreCase) && !ss.FortDamaged)
            return $"{meta.Name}: Undamaged opposing Fort cannot be taken during a Peace Turn (Rule 5.6.3).";

        if (isOwned && ss.FortDamaged)
        {
            int repairCost = Math.Max(1, printed - 1);
            return $"{meta.Name}: Repairing friendly damaged Fort costs {repairCost} MP (Printed {printed} - 1, Rule 5.6.4, plus any Rule 5.3.4 surcharge; have {MilAp} MP).";
        }

        if (!isOwned && ss.FortDamaged)
        {
            int captureCost = printed + 1;
            return $"{meta.Name}: Capturing & repairing opposing damaged Fort requires a connected un-conflicted {_selectedHumanFaction} Squadron or Market and {captureCost} MP (Printed {printed} + 1, Rule 5.6.4; have {MilAp} MP).";
        }

        // Neutral Fort (Rule 5.6.3)
        return MilAp < printed
            ? $"{meta.Name}: Building Fort costs {printed} MP (plus any Rule 5.3.4 surcharge; have {MilAp} MP) and requires a connected Market, Naval space, or Territory controlled at start of Action Round (Rule 5.6.3)."
            : $"{meta.Name}: Requires connected Market, Naval space, or Territory controlled at start of Action Round (Rule 5.6.3).";
    }

    private static string FormatApShort(string? apType) => apType switch
    {
        "Diplomacy" => "DP",
        "Economic" => "EP",
        "Military" => "MP",
        _ => "AP"
    };

    /// <summary>
    /// Computes a concise Rule 5.3.4 tooltip note when hovering a map space in a 2nd/3rd/4th
    /// distinct top-level Region for the matching AP type during the human player's Action Round.
    /// </summary>
    private static string ComputeMultiRegionSurchargeNote(BoardSpaceViewModel vm, GameStateDto st, bool isHumanTurn)
    {
        if (!isHumanTurn || st.Phase != "ActionRoundSpendAp" || st.ArVisitedRegionsByAp.Count < 3)
            return string.Empty;

        int regionBit = vm.Region switch
        {
            "North_America" or "North America" => 1 << 0,
            "Europe" => 1 << 1,
            "Caribbean" => 1 << 2,
            "India" => 1 << 3,
            _ => 0
        };
        if (regionBit == 0)
            return string.Empty;

        string prettyRegion = vm.Region.Replace('_', ' ');
        var notes = new List<string>();

        (int ApIdx, string ApShort)? primary = vm.Category switch
        {
            "Political" => (0, "DP"),
            "Market" => (2, "EP"),
            "Fort" or "Naval" => (1, "MP"),
            _ => null
        };
        if (primary is { } p)
        {
            int mask = st.ArVisitedRegionsByAp[p.ApIdx];
            if (mask != 0 && (mask & regionBit) == 0)
                notes.Add($"+1 {p.ApShort} to enter {prettyRegion}");
        }
        if (vm.IsConflicted && primary?.ApIdx != 1)
        {
            int mpMask = st.ArVisitedRegionsByAp[1];
            if (mpMask != 0 && (mpMask & regionBit) == 0)
                notes.Add($"+1 MP to clear Conflict in {prettyRegion}");
        }

        return notes.Count > 0
            ? $"Rule 5.3.4 Multi-Region Surcharge: {string.Join(" • ", notes)}"
            : string.Empty;
    }

    private void UpdateApPoolBreakdownDisplay(GameStateDto st)
    {
        bool hasPools = !string.IsNullOrEmpty(st.MajorApType) || !string.IsNullOrEmpty(st.MinorApType);
        HasActiveApPools = hasPools;

        if (!hasPools)
        {
            MajorApBadgeText = string.Empty;
            MinorApBadgeText = string.Empty;
            IsMinorApUsed = false;
            HasBonusAp = false;
            BonusApBadgeText = string.Empty;
            DipApRoleLabel = string.Empty;
            EconApRoleLabel = string.Empty;
            MilApRoleLabel = string.Empty;
            return;
        }

        string majShort = FormatApShort(st.MajorApType);
        string minShort = FormatApShort(st.MinorApType);

        MajorApBadgeText = !string.IsNullOrEmpty(st.MajorApType)
            ? $"MAJOR: {st.MajorApRemaining} {majShort} (Splittable)"
            : "MAJOR: —";
        IsMinorApUsed = st.MinorApUsed;
        MinorApBadgeText = !string.IsNullOrEmpty(st.MinorApType)
            ? (st.MinorApUsed
                ? $"MINOR ({minShort}): Used"
                : $"MINOR: {st.MinorApRemaining} {minShort} (1 Action)")
            : "MINOR: —";

        var bonusParts = new List<string>();
        if (st.BonusDiplomacy > 0) bonusParts.Add($"+{st.BonusDiplomacy} DP");
        if (st.BonusEconomic > 0) bonusParts.Add($"+{st.BonusEconomic} EP");
        if (st.BonusMilitary > 0) bonusParts.Add($"+{st.BonusMilitary} MP");
        HasBonusAp = bonusParts.Count > 0;
        BonusApBadgeText = HasBonusAp ? $"EVENT/BONUS: {string.Join(" • ", bonusParts)}" : string.Empty;

        string RoleFor(string apType, int bonusAmt)
        {
            bool isMaj = string.Equals(st.MajorApType, apType, StringComparison.OrdinalIgnoreCase);
            bool isMin = string.Equals(st.MinorApType, apType, StringComparison.OrdinalIgnoreCase);
            if (isMaj && isMin) return st.MinorApUsed ? "MAJOR" : "MAJ + MIN";
            if (isMaj) return bonusAmt > 0 ? "MAJOR + BON" : "MAJOR";
            if (isMin) return st.MinorApUsed ? (bonusAmt > 0 ? "BONUS" : "USED") : "MINOR • 1 ACT";
            return bonusAmt > 0 ? "BONUS" : string.Empty;
        }

        DipApRoleLabel = RoleFor("Diplomacy", st.BonusDiplomacy);
        EconApRoleLabel = RoleFor("Economic", st.BonusEconomic);
        MilApRoleLabel = RoleFor("Military", st.BonusMilitary);
    }

    private void LogHumanPlacedBonusWarTile(ActionDto act, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        var uw = afterSnap.State.UpcomingWar;
        int theaterPos = (act.TheaterIdx ?? 0) + 1;
        string tName = (uw is not null && act.TheaterIdx is int ti && ti >= 0 && ti < uw.Theaters.Count)
            ? uw.Theaters[ti].Name
            : "War Theater";
        // Strict Fog of War: NEVER log any War Tile name or strength value in the Action Log!
        if (act.BumpTileIdx.HasValue && act.RelocateTheaterIdx is int dIdx && uw is not null && dIdx >= 0 && dIdx < uw.Theaters.Count)
        {
            AddLog($"{SelectedHumanFaction} assigns 1 Bonus War Tile to Theater {theaterPos} ({tName}) (relocating 1 Bonus War Tile to Theater {dIdx + 1} ({uw.Theaters[dIdx].Name}))");
        }
        else
        {
            AddLog($"{SelectedHumanFaction} assigns 1 Bonus War Tile to Theater {theaterPos} ({tName})");
        }
    }

    private static string? ExtractEngineEventLogLine(string faction, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
        => ExtractEnginePrefixLogLine($"{faction} plays ", beforeSnap, afterSnap);

    private static string? ExtractEnginePrefixLogLine(string prefix, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        int start = Math.Min(beforeSnap.PublicLog.Count, afterSnap.PublicLog.Count);
        for (int i = start; i < afterSnap.PublicLog.Count; i++)
        {
            string entry = afterSnap.PublicLog[i];
            if (entry.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                return entry;
        }
        return null;
    }

    /// <summary>
    /// Logs an AI (opponent) action while strictly masking all private hidden information:
    /// unrevealed Ministries, private Event Card draws/trims, and hidden War Tile identities.
    /// </summary>
    private void LogAiActionSanitized(string aiFaction, ActionDto act, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        switch (act.Type)
        {
            case "SelectMinistry":
            {
                int fIdx = aiFaction == "Britain" ? 0 : 1;
                int beforeCnt = fIdx < beforeSnap.State.Factions.Count
                    ? beforeSnap.State.Factions[fIdx].ActiveMinistries.Count(s => s is not null)
                    : 0;
                int afterCnt = fIdx < afterSnap.State.Factions.Count
                    ? afterSnap.State.Factions[fIdx].ActiveMinistries.Count(s => s is not null)
                    : 0;
                if (beforeCnt < 2 && afterCnt == 2)
                    AddLog($"{aiFaction} selects 2 hidden Ministry cards");
                return;
            }
            case "ExchangeMinistry":
                AddLog($"{aiFaction} exchanges a hidden Ministry card");
                return;
            case "FinishMinistryPhase":
                AddLog($"{aiFaction} keeps its face-down Ministry cards");
                return;
            case "BuyBonusWarTile":
                AddLog($"{aiFaction} draws a hidden Bonus War Tile");
                return;
            case "PlaceBonusWarTile":
            {
                var uw = afterSnap.State.UpcomingWar;
                string tName = (uw is not null && act.TheaterIdx is int ti && ti >= 0 && ti < uw.Theaters.Count)
                    ? uw.Theaters[ti].Name
                    : "War Theater";
                if (act.RelocateTheaterIdx is int di && uw is not null && di >= 0 && di < uw.Theaters.Count)
                    AddLog($"{aiFaction} places a hidden War Tile in {tName} (relocating 1 hidden tile to {uw.Theaters[di].Name})");
                else
                    AddLog($"{aiFaction} places a hidden War Tile in {tName}");
                return;
            }
            case "DiscardEventCard":
            {
                string? discLine = ExtractEnginePrefixLogLine($"{aiFaction} discards ", beforeSnap, afterSnap);
                AddLog(discLine ?? $"{aiFaction}: {DescribeAction(act)}");
                return;
            }
            case "PlayEventCard":
            {
                string? eventLine = ExtractEngineEventLogLine(aiFaction, beforeSnap, afterSnap);
                AddLog(eventLine ?? $"{aiFaction}: {DescribeAction(act)}");
                break;
            }
            case "ActivateAdvantage":
            {
                string? advLine = ExtractEnginePrefixLogLine($"{aiFaction} activates ", beforeSnap, afterSnap);
                AddLog(advLine ?? $"{aiFaction}: {DescribeAction(act)}");
                break;
            }
            case "ShiftSpace":
            {
                string? shiftLine = ExtractEnginePrefixLogLine($"{aiFaction} unflags ", beforeSnap, afterSnap)
                    ?? ExtractEnginePrefixLogLine($"{aiFaction} flags ", beforeSnap, afterSnap);
                AddLog(shiftLine ?? $"{aiFaction}: {DescribeAction(act)}");
                break;
            }
            case "ActivateMinistry":
            {
                string? minLine = ExtractEnginePrefixLogLine($"{aiFaction} activates Ministry ", beforeSnap, afterSnap);
                AddLog(minLine ?? $"{aiFaction}: Activated Ministry ability");
                break;
            }
            case "SpendTreatyPointForAp":
                AddLog($"{aiFaction}: Spent 1 TP -> +1 {act.ApType} AP (Rule 9.1)");
                return;
            case "SpendWarConquestPoint":
            case "FinishWarConquest":
            case "SelectWarTileCasualty":
            case "ResolveNextWarTheater":
            case "AdvanceWarTheater":
                AppendEnginePublicLogDelta(beforeSnap, afterSnap);
                return;
            default:
                AddLog($"{aiFaction}: {DescribeAction(act)}");
                break;
        }

        // If an Event Card caused the AI to draw Event cards or place a hidden War Tile, log counts/theater only
        string aiHandZone = aiFaction == "Britain" ? "InBritainHand" : "InFranceHand";
        int beforeHand = beforeSnap.State.CardZones.Count(z => z == aiHandZone);
        int afterHand = afterSnap.State.CardZones.Count(z => z == aiHandZone);
        int netDrawn = afterHand - beforeHand + (act.Type == "PlayEventCard" ? 1 : 0);
        if (netDrawn > 0)
            AddLog($"{aiFaction} draws {netDrawn} Event card{(netDrawn == 1 ? "" : "s")}");

        if (afterSnap.State.LastDiscardedMinorAp > 0)
        {
            string mShort = FormatApShort(afterSnap.State.LastDiscardedMinorApType);
            AddLog($"{aiFaction}: Rule 5.3.2 discarded {afterSnap.State.LastDiscardedMinorAp} unspent Minor {mShort} remainder");
        }

        LogWarTilePlacement(aiFaction, revealDetails: false, beforeSnap, afterSnap);
    }

    private void LogEngineTransition(string stepType, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        if (stepType == "SetupTurn")
        {
            AddLog($"Turn {afterSnap.State.Turn} ({afterSnap.State.Era}) Setup — Global Demand: {GlobalDemandText}");
            foreach (string faction in new[] { "Britain", "France" })
            {
                string zone = faction == "Britain" ? "InBritainHand" : "InFranceHand";
                int beforeHand = beforeSnap.State.CardZones.Count(z => z == zone);
                int afterHand = afterSnap.State.CardZones.Count(z => z == zone);
                AddLog($"{faction} draws 3 Event cards");
                int trimmed = Math.Max(0, beforeHand + 3 - afterHand);
                if (trimmed > 0)
                    AddLog($"{faction} discards {trimmed} excess Event card{(trimmed == 1 ? "" : "s")} down to 3");
            }
            return;
        }

        if (stepType == "ResolveScoring")
        {
            AddLog($"End-of-Turn {beforeSnap.State.Turn} Scoring resolved (VP: {afterSnap.State.Vp})");
            return;
        }

        if (stepType == "ResolveWar")
        {
            if (AppendEnginePublicLogDelta(beforeSnap, afterSnap) == 0)
            {
                int net = afterSnap.State.Vp - beforeSnap.State.Vp;
                string swingStr = net >= 0 ? $"+{net}" : net.ToString();
                string abbr = beforeSnap.State.UpcomingWar?.Abbreviation ?? "War";
                AddLog($"{abbr} complete — VP: {beforeSnap.State.Vp} → {afterSnap.State.Vp} ({swingStr})");
            }
        }
    }

    private int AppendEnginePublicLogDelta(UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        int startIdx = beforeSnap.PublicLog.Count;
        int added = 0;
        for (int i = startIdx; i < afterSnap.PublicLog.Count; i++)
        {
            string line = afterSnap.PublicLog[i];
            if (!string.IsNullOrWhiteSpace(line))
            {
                AddLog(line);
                added++;
            }
        }
        return added;
    }

    private void LogWarTilePlacement(string faction, bool revealDetails, UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        var buw = beforeSnap.State.UpcomingWar;
        var auw = afterSnap.State.UpcomingWar;
        if (buw is null || auw is null || buw.WarCode != auw.WarCode)
            return;

        bool isBritain = faction == "Britain";
        for (int i = 0; i < auw.Theaters.Count && i < buw.Theaters.Count; i++)
        {
            var bth = buw.Theaters[i];
            var ath = auw.Theaters[i];
            if (!ath.IsUsed) continue;

            var bList = isBritain ? bth.BritainTiles : bth.FranceTiles;
            var aList = isBritain ? ath.BritainTiles : ath.FranceTiles;
            if (aList.Count <= bList.Count) continue;

            for (int k = bList.Count; k < aList.Count; k++)
            {
                // Strict Fog of War: NEVER log drawn/placed War Tile names or strength values!
                AddLog($"{faction} assigns 1 hidden War Tile to Theater {i + 1} ({ath.Name})");
            }
        }
    }

    private void LogNewlyRevealedMinistries(UiStateSnapshotDto beforeSnap, UiStateSnapshotDto afterSnap)
    {
        if (_catalog is null)
            return;
        for (int fIdx = 0; fIdx < 2 && fIdx < beforeSnap.State.Factions.Count && fIdx < afterSnap.State.Factions.Count; fIdx++)
        {
            string factionName = fIdx == 0 ? "Britain" : "France";
            var bSlots = beforeSnap.State.Factions[fIdx].ActiveMinistries;
            var aSlots = afterSnap.State.Factions[fIdx].ActiveMinistries;
            for (int s = 0; s < aSlots.Count && s < 2; s++)
            {
                var aSlot = aSlots[s];
                if (aSlot is null || !aSlot.IsRevealed) continue;
                bool wasRevealed = s < bSlots.Count && bSlots[s] is { } bs && bs.MinistryIdx == aSlot.MinistryIdx && bs.IsRevealed;
                if (!wasRevealed && aSlot.MinistryIdx >= 0 && aSlot.MinistryIdx < _catalog.Cards.MinistryCards.Count)
                {
                    string title = _catalog.Cards.MinistryCards[aSlot.MinistryIdx].Title;
                    AddLog($"{factionName} reveals Ministry [{title}]");
                }
            }
        }
    }

    private string DescribeAction(ActionDto act)
    {
        if (_catalog is null)
            return act.Type;
        return act.Type switch
        {
            "SelectMinistry" when act.MinistryIdx is int mi && mi < _catalog.Cards.MinistryCards.Count
                => $"Selected Ministry [{_catalog.Cards.MinistryCards[mi].Title}] (hidden from AI)",
            "ExchangeMinistry" when act.MinistryIdx is int mi && mi < _catalog.Cards.MinistryCards.Count
                => $"Exchanged hidden Ministry -> [{_catalog.Cards.MinistryCards[mi].Title}]",
            "FinishMinistryPhase"
                => "Kept face-down Ministries (Step 7b)",
            "DraftInvestmentTile" when act.TileIdx is int ti && ti < _catalog.Tiles.InvestmentTiles.Count
                => $"Drafted Tile [{_catalog.Tiles.InvestmentTiles[ti].Name}]",
            "DiscardEventCard" when act.CardIdx is int dci && dci < _catalog.Cards.EventCards.Count
                => $"Discarded Event [{_catalog.Cards.EventCards[dci].Title}]",
            "PlayEventCard" when act.CardIdx is int ci && ci < _catalog.Cards.EventCards.Count
                => $"Played Event [{_catalog.Cards.EventCards[ci].Title}]",
            "ShiftSpace" when act.SpaceIdx is int si && si < _catalog.Spaces.Spaces.Count
                => $"Shifted {_catalog.Spaces.Spaces[si].Name} ({act.ApType})",
            "BuildOrRepairFort" when act.SpaceIdx is int si && si < _catalog.Spaces.Spaces.Count
                => $"Built/Repaired Fort at {_catalog.Spaces.Spaces[si].Name}",
            "DeploySquadron" when act.SpaceIdx is int si && si < _catalog.Spaces.Spaces.Count
                => $"Deployed Squadron to {_catalog.Spaces.Spaces[si].Name}",
            "RemoveConflict" when act.SpaceIdx is int si && si < _catalog.Spaces.Spaces.Count
                => $"Removed Conflict at {_catalog.Spaces.Spaces[si].Name}",
            "ActivateAdvantage" when act.AdvantageIdx is int ai
                => $"Activated Advantage [{(ai < BoardSpaces.Count ? BoardSpaces.FirstOrDefault(b => b.AdvantageIndex == ai)?.Name ?? $"#{ai + 1}" : $"#{ai + 1}")}]",
            _ => act.Type
        };
    }

    private void OpenPileModal(string title, ObservableCollection<CardViewModel> source)
    {
        PileModalTitle = $"{title} ({source.Count})";
        PileModalCards.Clear();
        foreach (var c in source)
            PileModalCards.Add(c);
        IsPileModalOpen = true;
    }

    private void RebuildPendingWarTheaters(GameStateDto st)
    {
        PendingWarTheaters.Clear();
        var uw = st.UpcomingWar;
        if (uw is null || uw.Theaters.Count == 0)
        {
            HasPendingWarBox = false;
            PendingWarAbbreviation = string.Empty;
            PendingWarFullName = string.Empty;
            return;
        }

        HasPendingWarBox = true;
        PendingWarAbbreviation = uw.Abbreviation;
        PendingWarFullName = uw.FullName;

        bool humanIsBritain = _selectedHumanFaction == "Britain";
        foreach (var th in uw.Theaters)
        {
            var humanIndices = humanIsBritain ? th.BritainTiles : th.FranceTiles;
            var humanVisuals = new List<WarTileVisualViewModel>();
            if (th.IsUsed && _catalog is not null)
            {
                foreach (int wtIdx in humanIndices)
                {
                    if (wtIdx >= 0 && wtIdx < _catalog.Tiles.WarTiles.Count)
                    {
                        var meta = _catalog.Tiles.WarTiles[wtIdx];
                        humanVisuals.Add(new WarTileVisualViewModel
                        {
                            Id = meta.Id,
                            Name = meta.Name,
                            TileClass = meta.TileClass,
                            Strength = meta.Strength,
                            EffectText = meta.BonusEffects.Count > 0 ? string.Join("; ", meta.BonusEffects) : string.Empty,
                            ImageFile = meta.ImageFile ?? string.Empty,
                            TileImage = AssetImageLoader.TryLoad(meta.ImageFile)
                        });
                    }
                }
            }

            bool brClick = th.IsUsed && humanIsBritain && th.BritainTileCount > 0;
            bool frClick = th.IsUsed && !humanIsBritain && th.FranceTileCount > 0;
            string brTip = !th.IsUsed
                ? "Not Used in AWI"
                : brClick
                    ? $"Click to inspect your British War Tiles in {th.Name} ({th.BritainTileCount})"
                    : $"Britain has {th.BritainTileCount} hidden War Tile(s) in {th.Name}";
            string frTip = !th.IsUsed
                ? "Not Used in AWI"
                : frClick
                    ? $"Click to inspect your French War Tiles in {th.Name} ({th.FranceTileCount})"
                    : $"France has {th.FranceTileCount} hidden War Tile(s) in {th.Name}";

            string capturedName = th.Name;
            int capturedPos = th.Position;
            string capturedWarAbbr = uw.Abbreviation;
            string capturedWarFull = uw.FullName;
            PendingWarTheaters.Add(new WarTheaterSlotViewModel
            {
                Position = th.Position,
                Name = th.Name,
                IsUsed = th.IsUsed,
                BritainTileCount = th.BritainTileCount,
                FranceTileCount = th.FranceTileCount,
                IsBritainClickable = brClick,
                IsFranceClickable = frClick,
                BritainSquareToolTip = brTip,
                FranceSquareToolTip = frTip,
                HumanTiles = humanVisuals,
                InspectBritainCommand = brClick
                    ? new RelayCommand(() => OpenWarTileModal(capturedName, "Britain", humanVisuals))
                    : null,
                InspectFranceCommand = frClick
                    ? new RelayCommand(() => OpenWarTileModal(capturedName, "France", humanVisuals))
                    : null,
                InspectTheaterDetailCommand = th.IsUsed
                    ? new RelayCommand(() => OpenTheaterDetail(capturedWarAbbr, capturedWarFull, capturedPos, capturedName))
                    : null
            });
        }
    }

    private void OpenTheaterDetail(string warAbbreviation, string warFullName, int position, string fallbackName)
    {
        var card = _catalog?.FindTheaterCard(warAbbreviation, position);
        if (card is not null)
        {
            SelectedTheaterDetail = new TheaterDetailViewModel
            {
                WarAbbreviation = warAbbreviation,
                WarFullName = warFullName,
                Position = card.Position,
                Tag = card.Tag,
                TheaterName = card.Name,
                Region = card.Region,
                BonusAlliances = string.IsNullOrWhiteSpace(card.BonusAlliances) ? "None" : card.BonusAlliances,
                BonusForts = string.IsNullOrWhiteSpace(card.BonusForts) ? "None" : card.BonusForts,
                BonusSquadrons = string.IsNullOrWhiteSpace(card.BonusSquadrons) ? "None" : card.BonusSquadrons,
                BonusOther = card.BonusOther,
                Tiers = card.Tiers.Select(t => new TheaterMarginTierViewModel
                {
                    Margin = t.Margin,
                    WinnerGets = t.WinnerGets,
                    LoserGets = t.LoserGets
                }).ToList(),
                AdditionalTerritories = card.AdditionalTerritories,
                Special = card.Special
            };
        }
        else
        {
            SelectedTheaterDetail = new TheaterDetailViewModel
            {
                WarAbbreviation = warAbbreviation,
                WarFullName = warFullName,
                Position = position,
                Tag = $"{warAbbreviation}{position}",
                TheaterName = fallbackName,
                Region = "—",
                BonusAlliances = "See War Display sheet",
                BonusForts = "None",
                BonusSquadrons = "None"
            };
        }

        IsTheaterDetailOpen = true;
    }

    private void OpenWarTileModal(string theaterName, string faction, IReadOnlyList<WarTileVisualViewModel> tiles)
    {
        WarTileModalTitle = $"{PendingWarAbbreviation} — {theaterName} ({faction})";
        WarTileModalSubtitle = $"{tiles.Count} War Tile(s) allocated • Face-up to you only (hidden from AI until War Resolution)";
        WarTileModalItems.Clear();
        foreach (var t in tiles)
            WarTileModalItems.Add(t);
        IsWarTileModalOpen = true;
    }

    private void AddLog(string message)
    {
        ActionLog.Insert(0, $"[T{Turn} AR{ActionRound}] {message}");
        while (ActionLog.Count > 120)
            ActionLog.RemoveAt(ActionLog.Count - 1);
    }

    private void RaiseCommandStates()
    {
        OnPropertyChanged(nameof(CanSaveGame));
        OnPropertyChanged(nameof(CanLoadGame));
        OnPropertyChanged(nameof(CanResumeAutosave));
        OnPropertyChanged(nameof(CanEndActionRound));
        OnPropertyChanged(nameof(CanSkipEvent));
        OnPropertyChanged(nameof(CanConstructSquadron));
        OnPropertyChanged(nameof(CanBuyBonusWarTile));
        OnPropertyChanged(nameof(CanReduceDebt));
        OnPropertyChanged(nameof(CanTakeDebt));
        OnPropertyChanged(nameof(CanTakeDebtDip));
        OnPropertyChanged(nameof(CanTakeDebtEcon));
        OnPropertyChanged(nameof(CanTakeDebtMil));
        OnPropertyChanged(nameof(HasEligibleDebtOptions));
        OnPropertyChanged(nameof(CanSpendTpDip));
        OnPropertyChanged(nameof(CanSpendTpEcon));
        OnPropertyChanged(nameof(CanSpendTpMil));
        OnPropertyChanged(nameof(HasEligibleTpOptions));
        OnPropertyChanged(nameof(HumanTreatyPoints));
        OnPropertyChanged(nameof(IsMinistrySelectionPhase));
        OnPropertyChanged(nameof(IsEventHandDiscardPhase));
        OnPropertyChanged(nameof(EventHandDiscardBannerText));
        if (IsEventHandDiscardPhase && IsHandDocked && !IsHandDrawerOpen)
            IsHandDrawerOpen = true;
        OnPropertyChanged(nameof(IsPlayEventPhase));
        OnPropertyChanged(nameof(IsSpendApPhase));

        SaveGameCommand.RaiseCanExecuteChanged();
        LoadGameCommand.RaiseCanExecuteChanged();
        ResumeAutosaveCommand.RaiseCanExecuteChanged();
        ReturnToTitleScreenCommand.RaiseCanExecuteChanged();
        EndActionRoundCommand.RaiseCanExecuteChanged();
        SkipEventCommand.RaiseCanExecuteChanged();
        ConstructSquadronCommand.RaiseCanExecuteChanged();
        BuyBonusWarTileCommand.RaiseCanExecuteChanged();
        ReduceDebtCommand.RaiseCanExecuteChanged();
        TakeDebtCommand.RaiseCanExecuteChanged();
        TakeDebtDipCommand.RaiseCanExecuteChanged();
        TakeDebtEconCommand.RaiseCanExecuteChanged();
        TakeDebtMilCommand.RaiseCanExecuteChanged();
        TakeDebtMajorApCommand.RaiseCanExecuteChanged();
        TakeDebtMinorApCommand.RaiseCanExecuteChanged();
        OnPropertyChanged(nameof(CanTakeDebtMajorAp));
        OnPropertyChanged(nameof(CanTakeDebtMinorAp));
        SpendTpDipCommand.RaiseCanExecuteChanged();
        SpendTpEconCommand.RaiseCanExecuteChanged();
        SpendTpMilCommand.RaiseCanExecuteChanged();
        ConfirmBasicWarTileSetupCommand.RaiseCanExecuteChanged();
        ConfirmBumpPlacementCommand.RaiseCanExecuteChanged();
        AdvanceWarTheaterCommand.RaiseCanExecuteChanged();
        FinishWarConquestCommand.RaiseCanExecuteChanged();
        RefuseWarConquestCommand.RaiseCanExecuteChanged();
        CedeWarConquestCommand.RaiseCanExecuteChanged();
        ConfirmScoringCommand.RaiseCanExecuteChanged();
        RaiseMinistrySelectionState();
    }

    private void RebuildScoringModal(UiStateSnapshotDto snap)
    {
        static string FormatAuditLine(string faction, List<string> names) =>
            names.Count > 0
                ? $"{faction} ({names.Count}): {string.Join(", ", names)}"
                : $"{faction} (0): None";

        var sc = snap.ScoringSummary;

        // Always update the live Right Pane Peace Time Scoring Status Box whenever scoring_summary is present
        LiveScoringRegionalAwards.Clear();
        LiveScoringGlobalDemands.Clear();
        if (sc is not null)
        {
            foreach (var ra in sc.RegionalAwards)
            {
                LiveScoringRegionalAwards.Add(new RegionalAwardScoreItemViewModel
                {
                    RegionName = ra.RegionName,
                    AwardName = ra.AwardName,
                    AwardImage = AssetImageLoader.TryLoad(ra.AwardImagePath),
                    MinMargin = ra.MinMargin,
                    BritainCount = ra.BritainCount,
                    FranceCount = ra.FranceCount,
                    VpAwarded = ra.VpAwarded,
                    TrpAwarded = ra.TrpAwarded,
                    Winner = ra.Winner,
                    OutcomeText = ra.OutcomeText,
                    NotesText = string.Join("  •  ", ra.Notes),
                    BritainAuditListText = FormatAuditLine("Britain", ra.BritainCountedNames),
                    FranceAuditListText = FormatAuditLine("France", ra.FranceCountedNames)
                });
            }

            foreach (var gd in sc.GlobalDemand)
            {
                LiveScoringGlobalDemands.Add(new GlobalDemandScoreItemViewModel
                {
                    SlotNumber = gd.SlotNumber,
                    CommodityName = gd.CommodityName,
                    TileImage = AssetImageLoader.TryLoad(gd.ImagePath),
                    RewardText = gd.RewardText,
                    BritainMarkets = gd.BritainMarkets,
                    FranceMarkets = gd.FranceMarkets,
                    VpAwarded = gd.VpAwarded,
                    TrpAwarded = gd.TrpAwarded,
                    DebtDelta = gd.DebtDelta,
                    Winner = gd.Winner,
                    OutcomeText = gd.OutcomeText,
                    NotesText = string.Join("  •  ", gd.Notes),
                    BritainAuditListText = FormatAuditLine("Britain", gd.BritainCountedNames),
                    FranceAuditListText = FormatAuditLine("France", gd.FranceCountedNames)
                });
            }

            LivePrestigeLabel = sc.Prestige.UsaIncluded ? "Prestige + USA" : "Prestige";
            LivePrestigeBritainCount = sc.Prestige.BritainCount;
            LivePrestigeFranceCount = sc.Prestige.FranceCount;
            _livePrestigeWinner = sc.Prestige.Winner;
            LivePrestigeWinnerBadgeText = IsLivePrestigeBritainWinner
                ? $"BR +{sc.Prestige.VpAwarded} VP"
                : IsLivePrestigeFranceWinner
                    ? $"FR +{sc.Prestige.VpAwarded} VP"
                    : "Tie";
            LivePrestigeToolTip =
                $"{LivePrestigeLabel} (Un-conflicted Europe{(sc.Prestige.UsaIncluded ? " + post-AWI USA" : "")})\n" +
                $"{FormatAuditLine("Britain", sc.Prestige.BritainCountedNames)}\n" +
                $"{FormatAuditLine("France", sc.Prestige.FranceCountedNames)}\n" +
                $"Projected: {sc.Prestige.OutcomeText}";
            OnPropertyChanged(nameof(IsLivePrestigeBritainWinner));
            OnPropertyChanged(nameof(IsLivePrestigeFranceWinner));

            _liveScoringNetVpDelta = sc.NetVpDelta;
            LiveScoringProjectedNetText = sc.NetVpDelta < 0
                ? $"BR +{-sc.NetVpDelta} VP"
                : sc.NetVpDelta > 0
                    ? $"FR +{sc.NetVpDelta} VP"
                    : "Even";
            OnPropertyChanged(nameof(IsLiveScoringNetBritain));
            OnPropertyChanged(nameof(IsLiveScoringNetFrance));
            HasLiveScoringStatus = LiveScoringRegionalAwards.Count > 0;
        }
        else
        {
            HasLiveScoringStatus = false;
        }

        if (sc is null || snap.State.Phase != "Scoring")
        {
            HasActiveScoringModal = false;
            IsScoringModalMinimized = false;
            ScoringRegionalAwards.Clear();
            ScoringGlobalDemands.Clear();
            ScoringPostNotes.Clear();
            OnPropertyChanged(nameof(HasScoringPostNotes));
            return;
        }

        ScoringModalTitle = $"Peace Turn {sc.Turn} ({sc.Era} Era) Scoring — Rule 4.1.12";
        string deltaStr = sc.NetVpDelta > 0
            ? $"+{sc.NetVpDelta} toward France"
            : sc.NetVpDelta < 0
                ? $"{sc.NetVpDelta} toward Britain"
                : "0";
        ScoringModalVpSummary = $"VP: {sc.VpBefore} → {sc.VpAfter} ({deltaStr})";
        ScoringModalTrackSummary =
            $"Britain TRP {sc.BritainTpBefore}→{sc.BritainTpAfter} • Debt {sc.BritainDebtBefore}→{sc.BritainDebtAfter}   |   " +
            $"France TRP {sc.FranceTpBefore}→{sc.FranceTpAfter} • Debt {sc.FranceDebtBefore}→{sc.FranceDebtAfter}";

        ScoringPrestigeHeader = sc.Prestige.UsaIncluded
            ? "STEP 2 — PRESTIGE SCORING (EUROPE + POST-AWI USA, UN-CONFLICTED)"
            : "STEP 2 — PRESTIGE SCORING (EUROPE, UN-CONFLICTED)";
        ScoringPrestigeOutcome = sc.Prestige.OutcomeText;
        ScoringPrestigeBritainAuditText = FormatAuditLine("Britain", sc.Prestige.BritainCountedNames);
        ScoringPrestigeFranceAuditText = FormatAuditLine("France", sc.Prestige.FranceCountedNames);
        _scoringPrestigeWinner = sc.Prestige.Winner;
        OnPropertyChanged(nameof(IsScoringPrestigeBritainWinner));
        OnPropertyChanged(nameof(IsScoringPrestigeFranceWinner));

        ScoringContinueButtonText = sc.ContinueButtonLabel;

        ScoringRegionalAwards.Clear();
        foreach (var ra in sc.RegionalAwards)
        {
            ScoringRegionalAwards.Add(new RegionalAwardScoreItemViewModel
            {
                RegionName = ra.RegionName,
                AwardName = ra.AwardName,
                AwardImage = AssetImageLoader.TryLoad(ra.AwardImagePath),
                MinMargin = ra.MinMargin,
                BritainCount = ra.BritainCount,
                FranceCount = ra.FranceCount,
                Winner = ra.Winner,
                OutcomeText = ra.OutcomeText,
                NotesText = string.Join("  •  ", ra.Notes),
                BritainAuditListText = FormatAuditLine("Britain", ra.BritainCountedNames),
                FranceAuditListText = FormatAuditLine("France", ra.FranceCountedNames)
            });
        }

        ScoringGlobalDemands.Clear();
        foreach (var gd in sc.GlobalDemand)
        {
            ScoringGlobalDemands.Add(new GlobalDemandScoreItemViewModel
            {
                SlotNumber = gd.SlotNumber,
                CommodityName = gd.CommodityName,
                TileImage = AssetImageLoader.TryLoad(gd.ImagePath),
                RewardText = gd.RewardText,
                BritainMarkets = gd.BritainMarkets,
                FranceMarkets = gd.FranceMarkets,
                Winner = gd.Winner,
                OutcomeText = gd.OutcomeText,
                NotesText = string.Join("  •  ", gd.Notes),
                BritainAuditListText = FormatAuditLine("Britain", gd.BritainCountedNames),
                FranceAuditListText = FormatAuditLine("France", gd.FranceCountedNames)
            });
        }

        ScoringPostNotes.Clear();
        foreach (var note in sc.PostScoringNotes)
            ScoringPostNotes.Add(note);
        OnPropertyChanged(nameof(HasScoringPostNotes));

        HasActiveScoringModal = true;
    }

    private void RebuildWarResolutionModal(UiStateSnapshotDto snap)
    {
        var wr = snap.WarResolution;
        if (wr is null || snap.State.Phase != "WarResolution")
        {
            HasActiveWarResolution = false;
            IsWarModalMinimized = false;
            IsWarConquestActive = false;
            IsWarCasualtyChoiceActive = false;
            IsWarAwiRewardActive = false;
            IsWarConquestRefusalActive = false;
            CanAdvanceWarTheater = false;
            WarResolutionTheaters.Clear();
            WarConquestTargets.Clear();
            WarCasualtyOptions.Clear();
            WarAwiTerritoryOptions.Clear();
            WarAwiFortOptions.Clear();
            OnPropertyChanged(nameof(HasWarAwiTerritoryOptions));
            OnPropertyChanged(nameof(HasWarAwiFortOptions));
            return;
        }

        WarResTitle = $"{wr.FullName} ({wr.Abbreviation})";
        string netStr = wr.NetVpSwing > 0
            ? $"+{wr.NetVpSwing} toward France"
            : wr.NetVpSwing < 0
                ? $"{wr.NetVpSwing} toward Britain"
                : "0";
        WarResVpSummary = $"VP: {wr.WarStartVp} → {wr.CurrentVp} ({netStr})";

        bool humanCasualty = wr.PhaseStep == "SelectingWarTileCasualty"
            && wr.PendingCasualty is not null
            && string.Equals(wr.PendingCasualty.AffectedFaction, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);
        bool humanAwiReward = wr.PhaseStep == "SelectingAwiSpecialReward"
            && wr.PendingAwiReward is not null
            && string.Equals("France", _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);
        bool humanRefusal = wr.PhaseStep == "RespondingToConquestRefusal"
            && wr.PendingConquestRefusal is not null
            && string.Equals(wr.PendingConquestRefusal.Defender, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);
        bool humanConquest = wr.PhaseStep == "SpendingConquestPoints"
            && string.Equals(wr.ConquestWinner, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase);
        bool canAdvance = wr.PhaseStep is "ShowingTheaterResult" or "WarSummary";

        IsWarCasualtyChoiceActive = humanCasualty;
        IsWarAwiRewardActive = humanAwiReward;
        IsWarConquestRefusalActive = humanRefusal;
        IsWarConquestActive = humanConquest;
        CanAdvanceWarTheater = canAdvance;
        AdvanceWarTheaterButtonText = wr.PhaseStep == "WarSummary" || wr.IsFinalTheater
            ? "Finish War & Advance Turn ✓"
            : "Continue to Next Theater ▶";

        if (humanCasualty && wr.PendingCasualty is { } pc)
        {
            WarCasualtyHeader = $"CHOOSE CASUALTY — {pc.TheaterName.ToUpperInvariant()} ({pc.SourceFaction.ToUpperInvariant()} WAR TILE)";
            WarCasualtyPrompt = pc.Prompt;
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = pc.Prompt;
        }
        else if (humanAwiReward && wr.PendingAwiReward is { } awi)
        {
            WarAwiRewardHeader = awi.IncludeCanadaReward
                ? "SECTION 7.3 — AWI SPECIAL REWARD: USA INDEPENDENCE & CANADA"
                : "SECTION 7.3 — AWI SPECIAL REWARD: USA INDEPENDENCE";
            WarAwiRewardPrompt = awi.Prompt;
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = awi.Prompt;
        }
        else if (wr.PhaseStep == "SelectingAwiSpecialReward")
        {
            WarAwiRewardHeader = string.Empty;
            WarAwiRewardPrompt = string.Empty;
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = "France is resolving Section 7.3 AWI Special Rewards (USA Flags & Fort removals)...";
        }
        else if (humanRefusal && wr.PendingConquestRefusal is { } pcr)
        {
            string useOrd = pcr.UsesSoFar == 0 ? "1ST USE IN WAR" : "2ND / FINAL USE IN WAR";
            WarConquestRefusalHeader = $"SECTION 7.2.2 — DEFEND {pcr.SpaceName.ToUpperInvariant()} ({useOrd})";
            WarConquestRefusalPrompt = pcr.Prompt;
            WarConquestRefuseButtonText = $"Refuse Conquest (Pay {pcr.RefusalVpCost} VP to {pcr.Attacker})";
            WarConquestCedeButtonText = $"Cede {pcr.SpaceName} to {pcr.Attacker}";
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = pcr.Prompt;
        }
        else if (wr.PhaseStep == "RespondingToConquestRefusal" && wr.PendingConquestRefusal is { } aiPcr)
        {
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = $"{aiPcr.Defender} is deciding whether to Cede or Refuse Conquest of {aiPcr.SpaceName} ({aiPcr.RefusalVpCost} VP)...";
        }
        else if (wr.PhaseStep == "SelectingWarTileCasualty" && wr.PendingCasualty is { } aiPc)
        {
            WarCasualtyHeader = string.Empty;
            WarCasualtyPrompt = string.Empty;
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = $"{aiPc.AffectedFaction} is choosing a War Tile casualty in {aiPc.TheaterName}...";
        }
        else if (humanConquest)
        {
            WarConquestHeader = $"{wr.ConquestWinner?.ToUpperInvariant()} CONQUEST POINTS: {wr.ConquestCpRemaining} CP REMAINING — {wr.ConquestTheaterName.ToUpperInvariant()}";
            WarResPhaseStatus = $"Theater {wr.CurrentTheaterIdx + 1} [{wr.ConquestTheaterName}]: Spend {wr.ConquestCpRemaining} CP on an eligible Territory below (or click Peek Map to click pulsing Territories).";
        }
        else if (wr.PhaseStep == "SpendingConquestPoints")
        {
            WarConquestHeader = $"{wr.ConquestWinner?.ToUpperInvariant()} SPENDING {wr.ConquestCpRemaining} CP — {wr.ConquestTheaterName.ToUpperInvariant()}";
            WarResPhaseStatus = $"Theater {wr.CurrentTheaterIdx + 1} [{wr.ConquestTheaterName}]: {wr.ConquestWinner} is spending {wr.ConquestCpRemaining} Conquest Point(s)...";
        }
        else if (wr.PhaseStep == "WarSummary")
        {
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = $"All {wr.Abbreviation} theaters resolved ({WarResVpSummary}). Review results and click Finish War.";
        }
        else
        {
            WarConquestHeader = string.Empty;
            WarResPhaseStatus = $"Theater {wr.CurrentTheaterIdx + 1} [{wr.ConquestTheaterName}] resolved. Review revealed War Tiles and click Continue to Next Theater.";
        }

        WarResolutionTheaters.Clear();
        foreach (var th in wr.Theaters)
        {
            var brTiles = th.BritainTiles.Select(t => new WarTileVisualViewModel
            {
                Id = t.TileId,
                Name = t.Name,
                TileClass = t.IsBasic ? "Basic" : "Bonus",
                Strength = t.Strength,
                EffectText = t.Effect,
                ImageFile = t.ImagePath,
                TileImage = AssetImageLoader.TryLoad(t.ImagePath)
            }).ToList();

            var frTiles = th.FranceTiles.Select(t => new WarTileVisualViewModel
            {
                Id = t.TileId,
                Name = t.Name,
                TileClass = t.IsBasic ? "Basic" : "Bonus",
                Strength = t.Strength,
                EffectText = t.Effect,
                ImageFile = t.ImagePath,
                TileImage = AssetImageLoader.TryLoad(t.ImagePath)
            }).ToList();

            var details = new List<string>();
            details.AddRange(th.CpSpentLog);
            details.AddRange(th.SpecialNotes);

            WarResolutionTheaters.Add(new WarTheaterResolutionItemViewModel
            {
                TheaterIndex = th.TheaterIdx,
                Position = th.Position,
                Tag = th.Tag,
                Name = th.Name,
                IsUsed = th.IsUsed,
                IsResolved = th.IsResolved,
                IsCurrent = th.IsCurrent,
                BritainTileCount = th.BritainTileCount,
                FranceTileCount = th.FranceTileCount,
                BritainBoardBonus = th.BritainBoardBonus,
                FranceBoardBonus = th.FranceBoardBonus,
                BritainTileStrength = th.BritainTileStrength,
                FranceTileStrength = th.FranceTileStrength,
                BritainTotal = th.BritainTotal,
                FranceTotal = th.FranceTotal,
                Winner = th.Winner,
                Margin = th.Margin,
                OutcomeSummary = th.OutcomeSummary,
                DetailsSummary = string.Join("  •  ", details),
                BritainBonusBreakdownText = th.BritainBonusBreakdown.Count > 0
                    ? string.Join("\n", th.BritainBonusBreakdown)
                    : (th.IsResolved ? "No Map/Ministry Bonus Strength (+0)" : string.Empty),
                FranceBonusBreakdownText = th.FranceBonusBreakdown.Count > 0
                    ? string.Join("\n", th.FranceBonusBreakdown)
                    : (th.IsResolved ? "No Map/Ministry Bonus Strength (+0)" : string.Empty),
                BritainTiles = brTiles,
                FranceTiles = frTiles
            });
        }

        WarCasualtyOptions.Clear();
        if (humanCasualty && wr.PendingCasualty is { } hpc)
        {
            foreach (var opt in hpc.Options)
            {
                int capturedIdx = opt.SpaceIdx;
                WarCasualtyOptions.Add(new WarTileCasualtyOptionItemViewModel
                {
                    SpaceIndex = opt.SpaceIdx,
                    SpaceId = opt.SpaceId,
                    Name = opt.Name,
                    IsSquadron = opt.IsSquadron,
                    ActionLabel = opt.ActionLabel,
                    SelectCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                    {
                        Type = "SelectWarTileCasualty",
                        SpaceIdx = capturedIdx
                    }))
                });
            }
        }

        WarAwiTerritoryOptions.Clear();
        WarAwiFortOptions.Clear();
        if (humanAwiReward && wr.PendingAwiReward is { } hawi)
        {
            foreach (var opt in hawi.TerritoryOptions)
            {
                int capturedIdx = opt.SpaceIdx;
                WarAwiTerritoryOptions.Add(new WarAwiOptionItemViewModel
                {
                    SpaceIndex = opt.SpaceIdx,
                    SpaceId = opt.SpaceId,
                    Name = opt.Name,
                    CurrentAlignment = opt.CurrentAlignment,
                    IsFortRemoval = false,
                    ActionLabel = opt.ActionLabel,
                    SelectCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                    {
                        Type = "ApplyAwiUsaFlag",
                        SpaceIdx = capturedIdx
                    }))
                });
            }
            foreach (var opt in hawi.FortOptions)
            {
                int capturedIdx = opt.SpaceIdx;
                WarAwiFortOptions.Add(new WarAwiOptionItemViewModel
                {
                    SpaceIndex = opt.SpaceIdx,
                    SpaceId = opt.SpaceId,
                    Name = opt.Name,
                    CurrentAlignment = opt.CurrentAlignment,
                    IsFortRemoval = true,
                    ActionLabel = opt.ActionLabel,
                    SelectCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                    {
                        Type = "RemoveAwiFortFlag",
                        SpaceIdx = capturedIdx
                    }))
                });
            }
        }
        OnPropertyChanged(nameof(HasWarAwiTerritoryOptions));
        OnPropertyChanged(nameof(HasWarAwiFortOptions));

        WarConquestTargets.Clear();
        if (humanConquest)
        {
            foreach (var target in wr.EligibleConquestTargets)
            {
                int capturedIdx = target.SpaceIdx;
                WarConquestTargets.Add(new WarConquestTargetItemViewModel
                {
                    SpaceIndex = target.SpaceIdx,
                    SpaceId = target.SpaceId,
                    Name = target.Name,
                    SubCategory = target.SubCategory,
                    CurrentAlignment = target.CurrentAlignment,
                    CpCost = target.CpCost,
                    ActionLabel = target.ActionLabel,
                    ConquerCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                    {
                        Type = "SpendWarConquestPoint",
                        SpaceIdx = capturedIdx
                    }))
                });
            }
        }

        HasActiveWarResolution = true;
    }

    private void RebuildPendingBasicWarSetupModal(UiStateSnapshotDto snap)
    {
        var pb = snap.PendingBasicWarSetup;
        if (pb is null || pb.Faction != _selectedHumanFaction)
        {
            IsBasicWarTileSetupOpen = false;
            BasicWarSetupIsComplete = false;
            BasicWarSetupFaceDownTiles.Clear();
            BasicWarSetupTheaters.Clear();
            return;
        }

        string backPath = AssetImageLoader.ResolveWarTileBackPath(pb.WarCode, pb.Faction, isBonus: false);
        var backImg = AssetImageLoader.TryLoad(backPath);

        BasicWarSetupTitle = $"{pb.Abbreviation} Basic War Tile Setup ({pb.FullName})";
        BasicWarSetupIsComplete = pb.IsComplete;

        if (pb.IsComplete)
        {
            BasicWarSetupSubtitle = "All Basic War Tiles have been placed blindly! Review your privately revealed Basic War Tiles below, then click Continue.";
            BasicWarSetupProgressText = $"Complete: {pb.PlacedCount} / {pb.RequiredCount} Basic War Tiles Placed";
        }
        else
        {
            int nextPos = pb.PlacedCount + 1;
            string nextName = (pb.PlacedCount >= 0 && pb.PlacedCount < pb.TheaterNames.Count)
                ? pb.TheaterNames[pb.PlacedCount]
                : $"Theater {nextPos}";
            BasicWarSetupSubtitle = $"Rule 7.6 — Click a face-down Basic War Tile below to assign it blindly to Theater {nextPos} ({nextName}). Tiles stay hidden until all {pb.RequiredCount} are placed.";
            BasicWarSetupProgressText = $"Pick {nextPos} of {pb.RequiredCount} → Assigning to Theater {nextPos}: {nextName}";
        }

        BasicWarSetupTheaters.Clear();
        for (int i = 0; i < pb.RequiredCount; i++)
        {
            string tName = i < pb.TheaterNames.Count ? pb.TheaterNames[i] : $"Theater {i + 1}";
            bool isPlaced = i < pb.PlacedCount;
            bool isNext = !pb.IsComplete && i == pb.PlacedCount;
            WarTileVisualViewModel? revealedVm = null;
            if (pb.IsComplete && i < pb.RevealedPlacedTiles.Count)
            {
                var rt = pb.RevealedPlacedTiles[i];
                revealedVm = new WarTileVisualViewModel
                {
                    Id = rt.TileId,
                    Name = rt.Name,
                    TileClass = "Basic",
                    Strength = rt.Strength,
                    EffectText = rt.Effect,
                    ImageFile = rt.ImagePath,
                    TileImage = AssetImageLoader.TryLoad(rt.ImagePath)
                };
            }

            BasicWarSetupTheaters.Add(new BasicWarTheaterProgressViewModel
            {
                Position = i + 1,
                TheaterName = tName,
                IsPlaced = isPlaced,
                IsNextTarget = isNext,
                IsRevealed = revealedVm is not null,
                BackImage = backImg,
                RevealedTile = revealedVm
            });
        }

        BasicWarSetupFaceDownTiles.Clear();
        if (!pb.IsComplete)
        {
            for (int slot = 0; slot < pb.FaceDownCount; slot++)
            {
                int capturedSlot = slot;
                int nextPos = pb.PlacedCount + 1;
                string nextName = (pb.PlacedCount >= 0 && pb.PlacedCount < pb.TheaterNames.Count)
                    ? pb.TheaterNames[pb.PlacedCount]
                    : $"Theater {nextPos}";
                BasicWarSetupFaceDownTiles.Add(new FaceDownWarTileSlotViewModel
                {
                    SlotIndex = slot,
                    BackImage = backImg,
                    ToolTipText = $"Click to blindly place face-down Basic War Tile #{slot + 1} into Theater {nextPos} ({nextName})",
                    PickCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                    {
                        Type = "PickBasicWarTile",
                        PoolSlotIdx = capturedSlot
                    }))
                });
            }
        }

        IsBasicWarTileSetupOpen = true;
        ConfirmBasicWarTileSetupCommand.RaiseCanExecuteChanged();
    }

    private void RebuildPendingOpponentWarTileRemovalModal(UiStateSnapshotDto snap)
    {
        var rem = snap.PendingOpponentWarTileRemoval;
        if (rem is null || !string.Equals(rem.ChoosingFaction, _selectedHumanFaction, StringComparison.OrdinalIgnoreCase))
        {
            IsOpponentWarTileRemovalOpen = false;
            OpponentWarTileRemovalOptions.Clear();
            return;
        }

        OpponentWarTileRemovalTitle = $"{rem.SourceName} — Remove {rem.OpponentFaction} Bonus War Tile ({rem.WarAbbreviation})";
        OpponentWarTileRemovalPrompt = rem.Prompt;
        OpponentWarTileRemovalOptions.Clear();

        foreach (var opt in rem.Options)
        {
            int capturedTheaterIdx = opt.TheaterIdx;
            int capturedSlotIdx = opt.TileSlotIdx;
            var backImg = AssetImageLoader.TryLoad(opt.BackImagePath);
            OpponentWarTileRemovalOptions.Add(new OpponentBonusWarTileOptionViewModel
            {
                TheaterIndex = opt.TheaterIdx,
                Position = opt.Position,
                TheaterName = opt.TheaterName,
                TileSlotIndex = opt.TileSlotIdx,
                Label = opt.Label,
                TheaterCountBadge = $"{opt.OpponentBonusTilesInTheater} Bonus • {opt.OpponentTotalTilesInTheater} Total {rem.OpponentFaction} Tile{(opt.OpponentTotalTilesInTheater == 1 ? "" : "s")}",
                BackImage = backImg,
                ToolTipText = $"Remove this hidden {rem.OpponentFaction} Bonus War Tile from Theater {opt.Position} ({opt.TheaterName}) and return it face-down to {rem.OpponentFaction}'s pool.",
                SelectCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                {
                    Type = "SelectOpponentBonusWarTileToRemove",
                    TheaterIdx = capturedTheaterIdx,
                    TileSlotIdx = capturedSlotIdx
                }))
            });
        }

        IsOpponentWarTileRemovalOpen = OpponentWarTileRemovalOptions.Count > 0;
    }

    private void RebuildPendingBonusWarTileModal(UiStateSnapshotDto snap, bool isHumanTurn)
    {
        var pending = snap.PendingBonusWarTile;
        var uw = snap.State.UpcomingWar;
        if (pending is null || pending.Faction != _selectedHumanFaction || uw is null || _catalog is null)
        {
            IsBonusWarTilePlacementOpen = false;
            IsBonusWarTilePicked = true;
            BonusWarFaceDownPool.Clear();
            ClearBumpSelection();
            BonusWarTheaterOptions.Clear();
            return;
        }

        IsBonusWarTilePicked = pending.IsPicked;
        BonusWarFaceDownPool.Clear();

        if (!pending.IsPicked)
        {
            string backPath = AssetImageLoader.ResolveWarTileBackPath(pending.WarCode, pending.Faction, isBonus: true);
            var backImg = AssetImageLoader.TryLoad(backPath);

            PendingBonusWarTileTitle = $"Draw Bonus War Tile — {uw.Abbreviation} ({uw.FullName})";
            PendingBonusWarTileSubtitle = pending.RemainingDrawsAfter > 0
                ? $"Rule 5.6.1 — Click 1 face-down Bonus War Tile below to inspect it privately (your pick is final) • +{pending.RemainingDrawsAfter} more draw(s) queued"
                : $"Rule 5.6.1 — Click 1 of the {pending.FaceDownCount} remaining face-down Bonus War Tiles below to inspect it privately (your pick is final)";
            PendingBonusWarTileName = string.Empty;
            PendingBonusWarTileStrengthText = string.Empty;
            PendingBonusWarTileEffectText = string.Empty;
            PendingBonusWarTileImage = null;
            ClearBumpSelection();
            BonusWarTheaterOptions.Clear();

            for (int slot = 0; slot < pending.FaceDownCount; slot++)
            {
                int capturedSlot = slot;
                BonusWarFaceDownPool.Add(new FaceDownWarTileSlotViewModel
                {
                    SlotIndex = slot,
                    BackImage = backImg,
                    ToolTipText = $"Click to draw face-down {uw.Abbreviation} Bonus War Tile #{slot + 1} (final pick — flips face-up privately)",
                    PickCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto
                    {
                        Type = "PickBonusWarTile",
                        PoolSlotIdx = capturedSlot
                    }))
                });
            }

            IsBonusWarTilePlacementOpen = true;
            return;
        }

        string strText = pending.Strength > 0 ? $"+{pending.Strength}" : pending.Strength.ToString();
        PendingBonusWarTileTitle = $"Place Bonus War Tile — {uw.Abbreviation} ({uw.FullName})";
        PendingBonusWarTileSubtitle = pending.RemainingDrawsAfter > 0
            ? $"Choose a theater (max 2 Bonus War Tiles per theater) • +{pending.RemainingDrawsAfter} more tile(s) queued after this"
            : "Choose a regional conflict theater (max 2 Bonus War Tiles per theater)";
        PendingBonusWarTileName = pending.Name;
        PendingBonusWarTileStrengthText = strText;
        PendingBonusWarTileEffectText = pending.Effect;
        PendingBonusWarTileImage = AssetImageLoader.TryLoad(pending.ImagePath);

        // Identify which theaters have legal direct or bump placements in snap.LegalActions
        var legalTheaters = new HashSet<int>();
        foreach (var act in snap.LegalActions)
        {
            if (act.Type == "PlaceBonusWarTile" && act.TheaterIdx is int ti)
                legalTheaters.Add(ti);
        }

        bool isBritain = _selectedHumanFaction == "Britain";
        BonusWarTheaterOptions.Clear();
        ClearBumpSelection();

        for (int i = 0; i < uw.Theaters.Count; i++)
        {
            var th = uw.Theaters[i];
            if (!th.IsUsed)
                continue;

            var factionTiles = isBritain ? th.BritainTiles : th.FranceTiles;
            var bonusTiles = factionTiles
                .Where(tid => tid >= 0 && tid < _catalog.Tiles.WarTiles.Count && _catalog.Tiles.WarTiles[tid].TileClass != "Basic")
                .ToList();

            string summary = bonusTiles.Count == 0
                ? "Incumbent Bonus: None"
                : "Incumbent Bonus: " + string.Join(", ", bonusTiles.Select(tid =>
                {
                    var wt = _catalog.Tiles.WarTiles[tid];
                    string s = wt.Strength > 0 ? $"+{wt.Strength}" : wt.Strength.ToString();
                    return $"{wt.Name} ({s})";
                }));

            int capturedIdx = i;
            bool isFull = bonusTiles.Count >= 2;
            bool canSelect = legalTheaters.Contains(i);

            BonusWarTheaterOptions.Add(new BonusWarTheaterOptionViewModel
            {
                TheaterIndex = i,
                Position = th.Position,
                Name = th.Name,
                BonusCount = bonusTiles.Count,
                CanSelect = canSelect,
                IncumbentSummary = summary,
                SelectCommand = new AsyncRelayCommand(async () =>
                {
                    if (!canSelect) return;
                    if (!isFull)
                    {
                        await ExecuteHumanActionAsync(new ActionDto
                        {
                            Type = "PlaceBonusWarTile",
                            TheaterIdx = capturedIdx
                        });
                    }
                    else
                    {
                        BeginBumpSelection(capturedIdx, th.Name, bonusTiles, uw, isBritain);
                    }
                })
            });
        }

        IsBonusWarTilePlacementOpen = true;
    }

    private void BeginBumpSelection(
        int sourceTheaterIdx,
        string sourceTheaterName,
        List<int> incumbentBonusTileIds,
        UpcomingWarStateDto uw,
        bool isBritain)
    {
        if (_catalog is null)
            return;

        _selectedBumpSourceTheaterIdx = sourceTheaterIdx;
        _selectedBumpTileIdx = null;
        _selectedBumpRelocateTheaterIdx = null;
        BumpSourceTheaterName = sourceTheaterName;

        foreach (var opt in BonusWarTheaterOptions)
            opt.IsSelectedForBump = opt.TheaterIndex == sourceTheaterIdx;

        BumpIncumbentTiles.Clear();
        foreach (int tid in incumbentBonusTileIds)
        {
            if (tid < 0 || tid >= _catalog.Tiles.WarTiles.Count)
                continue;
            var wt = _catalog.Tiles.WarTiles[tid];
            string strTxt = wt.Strength > 0 ? $"+{wt.Strength}" : wt.Strength.ToString();
            int capturedTid = tid;
            BumpIncumbentTiles.Add(new BumpIncumbentTileOptionViewModel
            {
                TileIndex = tid,
                Name = wt.Name,
                StrengthText = strTxt,
                EffectText = wt.BonusEffects.Count > 0 ? string.Join(" • ", wt.BonusEffects) : string.Empty,
                TileImage = AssetImageLoader.TryLoad(wt.ImageFile),
                SelectCommand = new RelayCommand(() =>
                {
                    _selectedBumpTileIdx = capturedTid;
                    foreach (var item in BumpIncumbentTiles)
                        item.IsSelected = item.TileIndex == capturedTid;
                    OnPropertyChanged(nameof(CanConfirmBumpPlacement));
                    ConfirmBumpPlacementCommand.RaiseCanExecuteChanged();
                })
            });
        }

        BumpRelocateDestinations.Clear();
        for (int i = 0; i < uw.Theaters.Count; i++)
        {
            var th = uw.Theaters[i];
            if (!th.IsUsed || i == sourceTheaterIdx)
                continue;
            var factionTiles = isBritain ? th.BritainTiles : th.FranceTiles;
            int bonusCnt = factionTiles.Count(tid =>
                tid >= 0 && tid < _catalog.Tiles.WarTiles.Count && _catalog.Tiles.WarTiles[tid].TileClass != "Basic");
            if (bonusCnt >= 2)
                continue;

            int capturedDest = i;
            BumpRelocateDestinations.Add(new RelocateDestinationOptionViewModel
            {
                TheaterIndex = i,
                Name = $"{th.Position}. {th.Name}",
                CountBadgeText = $"{bonusCnt}/2 Bonus",
                SelectCommand = new RelayCommand(() =>
                {
                    _selectedBumpRelocateTheaterIdx = capturedDest;
                    foreach (var d in BumpRelocateDestinations)
                        d.IsSelected = d.TheaterIndex == capturedDest;
                    OnPropertyChanged(nameof(CanConfirmBumpPlacement));
                    ConfirmBumpPlacementCommand.RaiseCanExecuteChanged();
                })
            });
        }

        if (BumpRelocateDestinations.Count == 1)
            BumpRelocateDestinations[0].SelectCommand?.Execute(null);

        IsBumpStepActive = true;
        OnPropertyChanged(nameof(CanConfirmBumpPlacement));
        ConfirmBumpPlacementCommand.RaiseCanExecuteChanged();
    }

    private void ClearBumpSelection()
    {
        _selectedBumpSourceTheaterIdx = null;
        _selectedBumpTileIdx = null;
        _selectedBumpRelocateTheaterIdx = null;
        BumpSourceTheaterName = string.Empty;
        BumpIncumbentTiles.Clear();
        BumpRelocateDestinations.Clear();
        foreach (var opt in BonusWarTheaterOptions)
            opt.IsSelectedForBump = false;
        IsBumpStepActive = false;
        OnPropertyChanged(nameof(CanConfirmBumpPlacement));
        ConfirmBumpPlacementCommand.RaiseCanExecuteChanged();
    }

    private async Task ConfirmBumpPlacementAsync()
    {
        if (!CanConfirmBumpPlacement)
            return;

        await ExecuteHumanActionAsync(new ActionDto
        {
            Type = "PlaceBonusWarTile",
            TheaterIdx = _selectedBumpSourceTheaterIdx!.Value,
            BumpTileIdx = _selectedBumpTileIdx!.Value,
            RelocateTheaterIdx = _selectedBumpRelocateTheaterIdx!.Value
        });
    }

    private void UpdateEligibleDebtButtons(UiStateSnapshotDto snap, bool isHumanTurn)
    {
        var st = snap.State;
        int humanDebt = _selectedHumanFaction == "Britain" ? _brDebt : _frDebt;
        int humanDebtLimit = _selectedHumanFaction == "Britain" ? _brDebtLimit : _frDebtLimit;
        bool atLimit = humanDebt >= humanDebtLimit;
        bool maxPerAr = st.DebtTakenThisAr >= 2;
        bool waitingEvent = st.Phase == "ActionRoundPlayEvent";
        var eventTypes = new HashSet<string>(st.ArEventApTypes, StringComparer.OrdinalIgnoreCase);

        // Update Left Sidebar Action Points & Reserves Take Debt -> +1 Major / +1 Minor buttons
        string? majType = !string.IsNullOrEmpty(st.MajorApType) ? st.MajorApType : st.ActiveMajorAction;
        string? minType = !string.IsNullOrEmpty(st.MinorApType) ? st.MinorApType : null;
        if (string.IsNullOrEmpty(minType) && st.SelectedTile is int selTileIdx && _catalog is not null && selTileIdx >= 0 && selTileIdx < _catalog.Tiles.InvestmentTiles.Count)
        {
            var tMeta = _catalog.Tiles.InvestmentTiles[selTileIdx];
            majType ??= tMeta.MajorActionType;
            minType = tMeta.MinorActionType;
        }
        bool hasActiveTileForHuman = isHumanTurn
            && st.Phase is "ActionRoundPlayEvent" or "ActionRoundSpendAp"
            && !string.IsNullOrEmpty(majType);
        _activeMajorApType = hasActiveTileForHuman ? majType : null;
        _activeMinorApType = hasActiveTileForHuman ? minType : null;

        string majShort = FormatApShort(_activeMajorApType);
        string minShort = FormatApShort(_activeMinorApType);
        TakeDebtMajorButtonText = !string.IsNullOrEmpty(majShort) ? $"Debt: +1 {majShort}" : "Debt: +1 Major";
        TakeDebtMinorButtonText = !string.IsNullOrEmpty(minShort) ? $"Debt: +1 {minShort}" : "Debt: +1 Minor";

        string BuildPoolDebtToolTip(string? apType, string shortCode, string roleLabel)
        {
            if (string.IsNullOrEmpty(apType))
                return $"Rule 6.1 / 6.3: Draft an Investment Tile during your Action Round to take +1 Debt for +1 {roleLabel} AP";
            if (atLimit)
                return $"Rule 6.3 Hard Cap: At Debt Limit ({humanDebt}/{humanDebtLimit}) — cannot take Debt into {shortCode}";
            if (maxPerAr)
                return $"Rule 6.1: Already took 2 Debt this Action Round (max 2/AR) — cannot take more {shortCode}";
            if (waitingEvent)
                return $"Rule 6.1 ({roleLabel} AP): Play or Skip Event first, then take +1 Debt -> +1 {shortCode}";
            return $"Rule 6.1 / 6.3 ({roleLabel} AP): Take +1 Debt ({humanDebt}/{humanDebtLimit}) -> +1 {shortCode}";
        }

        TakeDebtMajorToolTip = BuildPoolDebtToolTip(_activeMajorApType, majShort, "Tile Major");
        TakeDebtMinorToolTip = BuildPoolDebtToolTip(_activeMinorApType, minShort, "Tile Minor");

        bool showDebtChoices = isHumanTurn
            && st.Phase == "ActionRoundSpendAp"
            && snap.EligibleDebtApTypes.Count > 0;

        if (!showDebtChoices)
        {
            IsDebtDipEligible = false;
            IsDebtEconEligible = false;
            IsDebtMilEligible = false;
            return;
        }

        var eligible = new HashSet<string>(snap.EligibleDebtApTypes, StringComparer.OrdinalIgnoreCase);
        IsDebtDipEligible = eligible.Contains("Diplomacy");
        IsDebtEconEligible = eligible.Contains("Economic");
        IsDebtMilEligible = eligible.Contains("Military");

        string BuildToolTip(string apType, string shortCode)
        {
            string source = eventTypes.Contains(apType)
                ? "Event AP / Tile"
                : string.Equals(st.ActiveMajorAction, apType, StringComparison.OrdinalIgnoreCase)
                    ? "Tile Major AP"
                    : "Tile Minor AP";
            if (atLimit)
                return $"At Debt Limit ({humanDebt}/{humanDebtLimit}) — cannot take Debt into {shortCode}";
            if (maxPerAr)
                return $"Already took 2 Debt this Action Round (Rule 6.1 max) — cannot take more {shortCode}";
            if (waitingEvent)
                return $"Rule 6.1 ({source}): Play or Skip Event first, then take +1 Debt -> +1 {shortCode}";
            return $"Rule 6.1 ({source}): Take +1 Debt ({humanDebt}/{humanDebtLimit}) -> +1 {shortCode}";
        }

        TakeDebtDipToolTip = BuildToolTip("Diplomacy", "DP");
        TakeDebtEconToolTip = BuildToolTip("Economic", "EP");
        TakeDebtMilToolTip = BuildToolTip("Military", "MP");
    }

    private void UpdateEligibleTpButtons(UiStateSnapshotDto snap, bool isHumanTurn)
    {
        var st = snap.State;
        bool showTpChoices = isHumanTurn
            && st.Phase == "ActionRoundSpendAp"
            && snap.EligibleTpApTypes.Count > 0;

        if (!showTpChoices)
        {
            IsTpDipEligible = false;
            IsTpEconEligible = false;
            IsTpMilEligible = false;
            return;
        }

        var eligible = new HashSet<string>(snap.EligibleTpApTypes, StringComparer.OrdinalIgnoreCase);
        IsTpDipEligible = eligible.Contains("Diplomacy");
        IsTpEconEligible = eligible.Contains("Economic");
        IsTpMilEligible = eligible.Contains("Military");

        int tp = HumanTreatyPoints;
        string BuildTpToolTip(string apType, string shortCode)
        {
            string slot = string.Equals(st.ActiveMajorAction, apType, StringComparison.OrdinalIgnoreCase)
                ? "Tile Major AP"
                : "Tile Minor AP";
            if (tp <= 0)
                return $"Rule 9.1 ({slot}): 0 Treaty Points available — cannot convert to {shortCode}";
            return $"Rule 9.1 ({slot}): Spend 1 Treaty Point ({tp} TP) -> +1 {shortCode} (no Debt added)";
        }

        SpendTpDipToolTip = BuildTpToolTip("Diplomacy", "DP");
        SpendTpEconToolTip = BuildTpToolTip("Economic", "EP");
        SpendTpMilToolTip = BuildTpToolTip("Military", "MP");
    }

    private void UpdateBuildSquadronToolTip(GameStateDto st)
    {
        int discount = st.ArSquadronCostDiscount;
        bool hasMinistryDiscount = false;
        if (_catalog is not null && st.Factions.Count >= 2)
        {
            int fIdx = _selectedHumanFaction == "Britain" ? 0 : 1;
            foreach (var slot in st.Factions[fIdx].ActiveMinistries)
            {
                if (slot is null || slot.MinistryIdx < 0 || slot.MinistryIdx >= _catalog.Cards.MinistryCards.Count)
                    continue;
                string mid = _catalog.Cards.MinistryCards[slot.MinistryIdx].Id;
                if ((_selectedHumanFaction == "Britain" && (mid == "M-10" || mid == "M-15"))
                    || (_selectedHumanFaction == "France" && mid == "M-11"))
                {
                    hasMinistryDiscount = true;
                }
            }
        }
        int baseCost = hasMinistryDiscount ? 2 : 4;
        int effectiveCost = Math.Max(0, baseCost - discount);
        BuildSquadronToolTip = discount > 0
            ? $"Construct a new Squadron into Navy Box: {effectiveCost} MP (Base {baseCost} MP - {discount} MP EV_04 discount; also applies to deploying a Squadron)"
            : $"Construct a new Squadron into Navy Box ({effectiveCost} MP)";
    }

    public void Dispose()
    {
        _sessionGeneration++;
        ClearAiPlaybackOverlays();
        CancelAiEventPreview();
        _bridge?.Dispose();
        _bridge = null;
    }
}

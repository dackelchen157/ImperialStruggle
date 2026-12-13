using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Threading;
using ImperialStruggle.UI.Interop;
using ImperialStruggle.UI.Models;

namespace ImperialStruggle.UI.ViewModels;

public sealed class MainWindowViewModel : ViewModelBase, IDisposable
{
    private static readonly JsonSerializerOptions JsonOpts = new()
    {
        PropertyNameCaseInsensitive = true
    };

    private readonly string _dataDir;
    private readonly StaticGameCatalog _catalog;
    private RustEngineBridge? _bridge;
    private UiStateSnapshotDto _snapshot = new();
    private readonly Dictionary<int, List<ActionDto>> _legalSpaceActions = new();
    private readonly Dictionary<int, ActionDto> _legalAdvantageActions = new();

    private string _selectedHumanFaction = "Britain";
    private string _selectedDifficulty = "Normal";
    private bool _isAiThinking;
    private string _statusBanner = "Ready. Choose your faction and click New Game.";

    private int _vp = 15;
    private int _turn = 1;
    private string _era = "Succession";
    private string _phase = "TurnSetup";
    private string _initiative = "France";
    private string _activePlayer = "France";
    private int _actionRound;
    private string? _winner;

    private int _dipAp;
    private int _milAp;
    private int _econAp;
    private string _globalDemandText = "-";
    private int _drawDeckCount;
    private int _discardPileCount;
    private int _removedPileCount;
    private int _opponentHandCount;
    private string _lastPlayedEventSummary = "None yet";

    private int _brTp, _brDebt, _brDebtLimit = 6, _brNavyBox = 2, _brBonusWarTiles;
    private int _frTp, _frDebt, _frDebtLimit = 6, _frNavyBox = 1, _frBonusWarTiles;

    private bool _isPileModalOpen;
    private string _pileModalTitle = string.Empty;

    public MainWindowViewModel() : this(ResolveDataDir())
    {
    }

    public MainWindowViewModel(string dataDir)
    {
        _dataDir = dataDir;
        _catalog = StaticGameCatalog.Load(_dataDir);

        FactionOptions = new[] { "Britain", "France" };
        DifficultyOptions = new[] { "Easy", "Normal", "Hard" };

        NewGameCommand = new AsyncRelayCommand(() => StartNewGameAsync());
        EndActionRoundCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "EndActionRound" }), () => CanEndActionRound);
        SkipEventCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "SkipEvent" }), () => CanSkipEvent);
        ConstructSquadronCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "ConstructSquadron" }), () => CanConstructSquadron);
        BuyBonusWarTileCommand = new AsyncRelayCommand(() => ExecuteHumanActionAsync(new ActionDto { Type = "BuyBonusWarTile" }), () => CanBuyBonusWarTile);
        ReduceDebtCommand = new AsyncRelayCommand(ReduceDebtAsync, () => CanReduceDebt);
        TakeDebtCommand = new AsyncRelayCommand(TakeDebtAsync, () => CanTakeDebt);

        OpenDiscardPileCommand = new RelayCommand(() => OpenPileModal("Event Discard Pile", DiscardPileCards));
        OpenRemovedPileCommand = new RelayCommand(() => OpenPileModal("Removed From Game", RemovedPileCards));
        ClosePileModalCommand = new RelayCommand(() => IsPileModalOpen = false);

        InitializeBoardHitboxes();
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

    public string SelectedHumanFaction
    {
        get => _selectedHumanFaction;
        set => SetProperty(ref _selectedHumanFaction, value);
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
    public string VpSummary => $"VP: {Vp} / 30  (0 = FR Win, 30 = BR Win)";
    public int Turn { get => _turn; private set => SetProperty(ref _turn, value); }
    public string Era { get => _era; private set => SetProperty(ref _era, value); }
    public string Phase { get => _phase; private set { if (SetProperty(ref _phase, value)) { OnPropertyChanged(nameof(IsMinistrySelectionPhase)); OnPropertyChanged(nameof(IsPlayEventPhase)); OnPropertyChanged(nameof(IsSpendApPhase)); } } }
    public string Initiative { get => _initiative; private set => SetProperty(ref _initiative, value); }
    public string ActivePlayer { get => _activePlayer; private set => SetProperty(ref _activePlayer, value); }
    public int ActionRound { get => _actionRound; private set => SetProperty(ref _actionRound, value); }
    public string? Winner { get => _winner; private set => SetProperty(ref _winner, value); }

    public bool IsMinistrySelectionPhase => _phase == "MinistrySelection" && _activePlayer == _selectedHumanFaction && !_isAiThinking;
    public bool IsPlayEventPhase => _phase == "ActionRoundPlayEvent" && _activePlayer == _selectedHumanFaction && !_isAiThinking;
    public bool IsSpendApPhase => _phase == "ActionRoundSpendAp" && _activePlayer == _selectedHumanFaction && !_isAiThinking;

    public int DipAp { get => _dipAp; private set => SetProperty(ref _dipAp, value); }
    public int MilAp { get => _milAp; private set => SetProperty(ref _milAp, value); }
    public int EconAp { get => _econAp; private set => SetProperty(ref _econAp, value); }
    public string GlobalDemandText { get => _globalDemandText; private set => SetProperty(ref _globalDemandText, value); }

    public int DrawDeckCount { get => _drawDeckCount; private set => SetProperty(ref _drawDeckCount, value); }
    public int DiscardPileCount { get => _discardPileCount; private set => SetProperty(ref _discardPileCount, value); }
    public int RemovedPileCount { get => _removedPileCount; private set => SetProperty(ref _removedPileCount, value); }
    public int OpponentHandCount { get => _opponentHandCount; private set => SetProperty(ref _opponentHandCount, value); }
    public string LastPlayedEventSummary { get => _lastPlayedEventSummary; private set => SetProperty(ref _lastPlayedEventSummary, value); }

    public string BritainSummary => $"BR  TP:{_brTp}  Debt:{_brDebt}/{_brDebtLimit}  Navy:{_brNavyBox}  WarT:{_brBonusWarTiles}";
    public string FranceSummary => $"FR  TP:{_frTp}  Debt:{_frDebt}/{_frDebtLimit}  Navy:{_frNavyBox}  WarT:{_frBonusWarTiles}";

    public bool IsPileModalOpen { get => _isPileModalOpen; set => SetProperty(ref _isPileModalOpen, value); }
    public string PileModalTitle { get => _pileModalTitle; private set => SetProperty(ref _pileModalTitle, value); }

    // --- Observable Collections for 3-Pane Views ---
    public ObservableCollection<BoardSpaceViewModel> BoardSpaces { get; } = new();
    public ObservableCollection<CardViewModel> PlayerHand { get; } = new();
    public ObservableCollection<CardViewModel> ActiveMinistries { get; } = new();
    public ObservableCollection<CardViewModel> SelectableMinistries { get; } = new();
    public ObservableCollection<TileViewModel> AvailableTiles { get; } = new();
    public ObservableCollection<TileViewModel> UsedTiles { get; } = new();
    public ObservableCollection<CardViewModel> DiscardPileCards { get; } = new();
    public ObservableCollection<CardViewModel> RemovedPileCards { get; } = new();
    public ObservableCollection<CardViewModel> PileModalCards { get; } = new();
    public ObservableCollection<string> ActionLog { get; } = new();

    // --- Commands ---
    public AsyncRelayCommand NewGameCommand { get; }
    public AsyncRelayCommand EndActionRoundCommand { get; }
    public AsyncRelayCommand SkipEventCommand { get; }
    public AsyncRelayCommand ConstructSquadronCommand { get; }
    public AsyncRelayCommand BuyBonusWarTileCommand { get; }
    public AsyncRelayCommand ReduceDebtCommand { get; }
    public AsyncRelayCommand TakeDebtCommand { get; }
    public RelayCommand OpenDiscardPileCommand { get; }
    public RelayCommand OpenRemovedPileCommand { get; }
    public RelayCommand ClosePileModalCommand { get; }

    public bool CanEndActionRound => !_isAiThinking && HasLegalAction("EndActionRound");
    public bool CanSkipEvent => !_isAiThinking && HasLegalAction("SkipEvent");
    public bool CanConstructSquadron => !_isAiThinking && HasLegalAction("ConstructSquadron");
    public bool CanBuyBonusWarTile => !_isAiThinking && HasLegalAction("BuyBonusWarTile");
    public bool CanReduceDebt => !_isAiThinking && HasLegalAction("ReduceDebt");
    public bool CanTakeDebt => !_isAiThinking && HasLegalAction("TakeDebtForAp");

    private bool HasLegalAction(string type)
        => _activePlayer == _selectedHumanFaction && _snapshot.LegalActions.Any(a => a.Type == type);

    // -----------------------------------------------------------------------
    // Board Hitbox Construction (172 board spaces + Navy Box + 22 Advantages + 4 Awards)
    // -----------------------------------------------------------------------

    private void InitializeBoardHitboxes()
    {
        BoardSpaces.Clear();

        // 1. All 172 detected spaces from data/spaces.json
        for (int i = 0; i < _catalog.Spaces.Spaces.Count; i++)
        {
            var meta = _catalog.Spaces.Spaces[i];
            int capturedIdx = i;
            var pts = new List<Point>();
            if (meta.PolygonPointsLocal is not null)
            {
                foreach (var pair in meta.PolygonPointsLocal)
                {
                    if (pair.Count >= 2)
                        pts.Add(new Point(pair[0], pair[1]));
                }
            }

            BoardSpaces.Add(new BoardSpaceViewModel
            {
                Id = meta.Id,
                SpaceIndex = capturedIdx,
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

        // 2. Missing Vassal spaces: Navy Box, 22 Advantage Pentagons, 4 Region Award Boxes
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
                BoardSpaces.Add(new BoardSpaceViewModel
                {
                    Id = $"Adv_{capturedAdv + 1:00}",
                    AdvantageIndex = capturedAdv,
                    Name = mv.Name.Replace(" (Advantage)", "").Trim(),
                    Region = mv.Region,
                    Category = "Advantage",
                    SubCategory = "Advantage",
                    Shape = "Pentagon",
                    Left = mv.Center.X - w / 2.0,
                    Top = mv.Center.Y - h / 2.0,
                    Width = w,
                    Height = h,
                    PolygonPoints = pentPts,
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

    private static List<Point> BuildRegularPentagonLocal(double radius, out double width, out double height)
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
        return raw.Select(p => new Point(p.X - minX, p.Y - minY)).ToList();
    }

    // -----------------------------------------------------------------------
    // Game Loop & Async AI Orchestration
    // -----------------------------------------------------------------------

    public async Task StartNewGameAsync(ulong? seedOverride = null)
    {
        _bridge?.Dispose();
        ulong seed = seedOverride ?? (ulong)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        _bridge = new RustEngineBridge(_dataDir, seed);

        ActionLog.Clear();
        LastPlayedEventSummary = "None yet";
        AddLog($"New game started: Human = {SelectedHumanFaction}, AI = {OpponentFaction} ({SelectedDifficulty})");

        string json = _bridge.GetUiStateJson();
        ApplySnapshot(json);
        await AdvanceEngineAndAiTurnsAsync();
    }

    public string OpponentFaction => SelectedHumanFaction == "Britain" ? "France" : "Britain";

    public async Task ExecuteHumanActionAsync(ActionDto action)
    {
        if (_bridge is null || _isAiThinking)
            return;

        try
        {
            string actionJson = JsonSerializer.Serialize(action, JsonOpts);
            string nextJson = _bridge.ApplyActionJson(actionJson);
            AddLog($"{SelectedHumanFaction}: {DescribeAction(action)}");
            RecordEventIfPlayed(action);
            ApplySnapshot(nextJson);
            await AdvanceEngineAndAiTurnsAsync();
        }
        catch (Exception ex)
        {
            StatusBanner = $"Action failed: {ex.Message}";
        }
    }

    private async Task OnSpaceClickedAsync(int? spaceIdx, int? advantageIdx)
    {
        if (_isAiThinking || _activePlayer != _selectedHumanFaction)
            return;

        if (advantageIdx.HasValue && _legalAdvantageActions.TryGetValue(advantageIdx.Value, out var advAction))
        {
            await ExecuteHumanActionAsync(advAction);
            return;
        }

        if (spaceIdx.HasValue && _legalSpaceActions.TryGetValue(spaceIdx.Value, out var list) && list.Count > 0)
        {
            // Prioritize ShiftSpace / BuildOrRepairFort / DeploySquadron / RemoveConflict
            var preferred = list.FirstOrDefault(a => a.Type == "ShiftSpace")
                ?? list.FirstOrDefault(a => a.Type == "BuildOrRepairFort")
                ?? list.FirstOrDefault(a => a.Type == "DeploySquadron")
                ?? list[0];
            await ExecuteHumanActionAsync(preferred);
        }
    }

    private async Task ReduceDebtAsync()
    {
        var act = _snapshot.LegalActions.FirstOrDefault(a => a.Type == "ReduceDebt");
        if (act is not null)
            await ExecuteHumanActionAsync(act);
    }

    private async Task TakeDebtAsync()
    {
        var act = _snapshot.LegalActions.FirstOrDefault(a => a.Type == "TakeDebtForAp");
        if (act is not null)
            await ExecuteHumanActionAsync(act);
    }

    /// <summary>
    /// Automatically steps forced engine transitions (TurnSetup, Scoring, WarResolution)
    /// and asynchronously runs Rust IS-MCTS turns on a background thread whenever it is the AI's turn.
    /// </summary>
    public async Task AdvanceEngineAndAiTurnsAsync(uint? difficultyOverride = null)
    {
        if (_bridge is null)
            return;

        uint diff = difficultyOverride ?? DifficultyLevel;

        while (_snapshot.State.Phase != "GameOver")
        {
            var phase = _snapshot.State.Phase;
            if (phase is "TurnSetup" or "Scoring" or "WarResolution")
            {
                string stepType = phase switch
                {
                    "TurnSetup" => "SetupTurn",
                    "Scoring" => "ResolveScoring",
                    _ => "ResolveWar"
                };
                string nextJson = _bridge.ApplyActionJson(JsonSerializer.Serialize(new ActionDto { Type = stepType }, JsonOpts));
                AddLog($"Engine: {stepType} (Turn {_snapshot.State.Turn})");
                ApplySnapshot(nextJson);
                continue;
            }

            if (_snapshot.State.ActivePlayer == _selectedHumanFaction)
            {
                StatusBanner = BuildHumanPromptBanner();
                break;
            }

            // AI's turn -> execute IS-MCTS asynchronously off the UI thread
            IsAiThinking = true;
            StatusBanner = $"AI Thinking... ({_snapshot.State.ActivePlayer} — {SelectedDifficulty})";
            try
            {
                string aiActionJson = await Task.Run(() => _bridge.ComputeAiMoveJson(diff));
                var aiAction = JsonSerializer.Deserialize<ActionDto>(aiActionJson, JsonOpts);
                string nextJson = _bridge.ApplyActionJson(aiActionJson);
                if (aiAction is not null)
                {
                    AddLog($"AI ({_snapshot.State.ActivePlayer}): {DescribeAction(aiAction)}");
                    RecordEventIfPlayed(aiAction);
                }
                ApplySnapshot(nextJson);
            }
            finally
            {
                IsAiThinking = false;
            }
        }

        if (_snapshot.State.Phase == "GameOver")
        {
            StatusBanner = $"GAME OVER — Winner: {_snapshot.State.Winner} (Final VP: {_snapshot.State.Vp})";
        }
    }

    private void RecordEventIfPlayed(ActionDto act)
    {
        if (act.Type == "PlayEventCard" && act.CardIdx is int ci && ci >= 0 && ci < _catalog.Cards.EventCards.Count)
        {
            var c = _catalog.Cards.EventCards[ci];
            LastPlayedEventSummary = $"{c.Id} {c.Title}: {c.RulesText}";
        }
    }

    private void ApplySnapshot(string json)
    {
        var snap = JsonSerializer.Deserialize<UiStateSnapshotDto>(json, JsonOpts)
            ?? throw new InvalidOperationException("Failed to deserialize Rust UI state JSON.");
        _snapshot = snap;
        var st = snap.State;

        Vp = st.Vp;
        Turn = st.Turn;
        Era = st.Era;
        Phase = st.Phase;
        Initiative = st.Initiative;
        ActivePlayer = st.ActivePlayer;
        ActionRound = st.ActionRound;
        Winner = st.Winner;

        DipAp = st.DipAp;
        MilAp = st.MilAp;
        EconAp = st.EconAp;
        GlobalDemandText = st.GlobalDemand.Count > 0 ? string.Join(" • ", st.GlobalDemand) : "-";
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
        }

        // Index legal actions for human turn highlighting
        _legalSpaceActions.Clear();
        _legalAdvantageActions.Clear();
        var legalTileIds = new HashSet<int>();
        var legalEventPlay = new Dictionary<int, bool>();
        var legalMinistryIds = new HashSet<int>();

        bool isHumanTurn = st.ActivePlayer == _selectedHumanFaction;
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
                else if (act.Type == "SelectMinistry" && act.MinistryIdx is int mIdx)
                {
                    legalMinistryIds.Add(mIdx);
                }
            }
        }

        // Update BoardSpaceViewModels in-place (preserves XAML visual tree & smooth transitions!)
        foreach (var vm in BoardSpaces)
        {
            if (vm.SpaceIndex is int sIdx && sIdx < st.Spaces.Count)
            {
                var ss = st.Spaces[sIdx];
                vm.Alignment = ss.Alignment;
                vm.IsExhausted = ss.Exhausted;
                vm.IsFortDamaged = ss.FortDamaged;
                vm.ConflictMarkers = ss.ConflictMarkers;
                vm.SquadronOwner = ss.Squadron;

                bool legal = _legalSpaceActions.TryGetValue(sIdx, out var acts) && acts.Count > 0;
                vm.IsLegalTarget = legal;
                vm.LegalActionHint = legal ? string.Join(" / ", acts!.Select(a => a.Type)) : string.Empty;
                vm.StatusBadge = BuildSpaceBadge(ss, vm.IsFort);
            }
            else if (vm.AdvantageIndex is int aIdx && aIdx < st.Advantages.Count)
            {
                var ast = st.Advantages[aIdx];
                vm.Alignment = ast.Owner ?? "Neutral";
                vm.IsExhausted = ast.Exhausted;
                vm.IsLegalTarget = _legalAdvantageActions.ContainsKey(aIdx);
                vm.LegalActionHint = vm.IsLegalTarget ? "Activate Advantage" : string.Empty;
                vm.StatusBadge = ast.Owner is not null ? (ast.Exhausted ? "EXH" : ast.Owner[..2].ToUpperInvariant()) : string.Empty;
            }
            else if (vm.IsNavyBox)
            {
                vm.IsLegalTarget = isHumanTurn && HasLegalAction("ConstructSquadron");
                vm.LegalActionHint = vm.IsLegalTarget ? "Construct Squadron" : string.Empty;
                vm.StatusBadge = $"BR:{_brNavyBox}  FR:{_frNavyBox}";
            }
        }

        // Rebuild Investment Tiles lists
        AvailableTiles.Clear();
        foreach (int tIdx in st.AvailableTiles)
            AvailableTiles.Add(CreateTileVm(tIdx, isAvailable: legalTileIds.Contains(tIdx), isSelected: false, isUsed: false));

        UsedTiles.Clear();
        if (st.SelectedTile is int selT)
            UsedTiles.Add(CreateTileVm(selT, isAvailable: false, isSelected: true, isUsed: false));
        foreach (int tIdx in st.DiscardedTiles)
            UsedTiles.Add(CreateTileVm(tIdx, isAvailable: false, isSelected: false, isUsed: true));

        // Rebuild Event Card Zones (Hand, Discard, Removed, Opponent Hand Count)
        string humanHandZone = _selectedHumanFaction == "Britain" ? "InBritainHand" : "InFranceHand";
        string oppHandZone = _selectedHumanFaction == "Britain" ? "InFranceHand" : "InBritainHand";

        PlayerHand.Clear();
        DiscardPileCards.Clear();
        RemovedPileCards.Clear();
        int oppCount = 0;

        for (int i = 0; i < st.CardZones.Count && i < _catalog.Cards.EventCards.Count; i++)
        {
            string zone = st.CardZones[i];
            if (zone == humanHandZone)
            {
                bool playable = legalEventPlay.TryGetValue(i, out bool payTp);
                PlayerHand.Add(CreateEventCardVm(i, zone, playable, payTp));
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

        // Rebuild Active & Selectable Ministry Cards
        ActiveMinistries.Clear();
        int humanFacIdx = _selectedHumanFaction == "Britain" ? 0 : 1;
        if (humanFacIdx < st.Factions.Count)
        {
            foreach (var mIdxOpt in st.Factions[humanFacIdx].ActiveMinistries)
            {
                if (mIdxOpt is int mIdx && mIdx >= 0 && mIdx < _catalog.Cards.MinistryCards.Count)
                    ActiveMinistries.Add(CreateMinistryCardVm(mIdx, selectable: false));
            }
        }

        SelectableMinistries.Clear();
        foreach (int mIdx in legalMinistryIds.OrderBy(x => x))
            SelectableMinistries.Add(CreateMinistryCardVm(mIdx, selectable: true));

        RaiseCommandStates();
    }

    private TileViewModel CreateTileVm(int tileIdx, bool isAvailable, bool isSelected, bool isUsed)
    {
        var t = _catalog.Tiles.InvestmentTiles[tileIdx];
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
            IsAvailable = isAvailable,
            IsSelected = isSelected,
            IsUsed = isUsed,
            DraftCommand = new AsyncRelayCommand(
                () => ExecuteHumanActionAsync(new ActionDto { Type = "DraftInvestmentTile", TileIdx = tileIdx }),
                () => isAvailable && !_isAiThinking)
        };
    }

    private CardViewModel CreateEventCardVm(int cardIdx, string zone, bool isPlayable, bool requiresTp)
    {
        var c = _catalog.Cards.EventCards[cardIdx];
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
            Zone = zone,
            IsPlayable = isPlayable,
            RequiresTp = requiresTp,
            PlayCommand = new AsyncRelayCommand(
                () => ExecuteHumanActionAsync(new ActionDto { Type = "PlayEventCard", CardIdx = cardIdx, PayTp = requiresTp }),
                () => isPlayable && !_isAiThinking)
        };
    }

    private CardViewModel CreateMinistryCardVm(int minIdx, bool selectable)
    {
        var m = _catalog.Cards.MinistryCards[minIdx];
        return new CardViewModel
        {
            Index = minIdx,
            Id = m.Id,
            Title = m.Title,
            CardType = "Ministry",
            Era = m.Era,
            Faction = m.Faction,
            KeywordsText = m.Keywords.Count > 0 ? string.Join(" • ", m.Keywords) : "None",
            RulesText = m.RulesText,
            IsPlayable = selectable,
            PlayCommand = new AsyncRelayCommand(
                () => ExecuteHumanActionAsync(new ActionDto { Type = "SelectMinistry", MinistryIdx = minIdx }),
                () => selectable && !_isAiThinking)
        };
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

    private string BuildHumanPromptBanner() => _phase switch
    {
        "MinistrySelection" => $"Turn {Turn} ({Era}) — Select 2 Ministry Cards in the left sidebar.",
        "ActionRoundSelectTile" => $"AR {ActionRound}/8 — Draft an Investment Tile from the left sidebar.",
        "ActionRoundPlayEvent" => $"AR {ActionRound}/8 — Play a highlighted Event Card from your hand or click Skip Event.",
        "ActionRoundSpendAp" => $"AR {ActionRound}/8 — Spend AP (DIP {DipAp} / ECO {EconAp} / MIL {MilAp}) on highlighted board spaces, or End Action Round.",
        _ => $"Turn {Turn} ({Era}) — {Phase}"
    };

    private string DescribeAction(ActionDto act) => act.Type switch
    {
        "SelectMinistry" when act.MinistryIdx is int mi && mi < _catalog.Cards.MinistryCards.Count
            => $"Selected Ministry [{_catalog.Cards.MinistryCards[mi].Title}]",
        "DraftInvestmentTile" when act.TileIdx is int ti && ti < _catalog.Tiles.InvestmentTiles.Count
            => $"Drafted Tile [{_catalog.Tiles.InvestmentTiles[ti].Name}]",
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
            => $"Activated Advantage #{ai + 1}",
        _ => act.Type
    };

    private void OpenPileModal(string title, ObservableCollection<CardViewModel> source)
    {
        PileModalTitle = $"{title} ({source.Count})";
        PileModalCards.Clear();
        foreach (var c in source)
            PileModalCards.Add(c);
        IsPileModalOpen = true;
    }

    private void AddLog(string message)
    {
        ActionLog.Insert(0, $"[T{Turn} AR{ActionRound}] {message}");
        while (ActionLog.Count > 120)
            ActionLog.RemoveAt(ActionLog.Count - 1);
    }

    private void RaiseCommandStates()
    {
        OnPropertyChanged(nameof(CanEndActionRound));
        OnPropertyChanged(nameof(CanSkipEvent));
        OnPropertyChanged(nameof(CanConstructSquadron));
        OnPropertyChanged(nameof(CanBuyBonusWarTile));
        OnPropertyChanged(nameof(CanReduceDebt));
        OnPropertyChanged(nameof(CanTakeDebt));
        OnPropertyChanged(nameof(IsMinistrySelectionPhase));
        OnPropertyChanged(nameof(IsPlayEventPhase));
        OnPropertyChanged(nameof(IsSpendApPhase));

        EndActionRoundCommand.RaiseCanExecuteChanged();
        SkipEventCommand.RaiseCanExecuteChanged();
        ConstructSquadronCommand.RaiseCanExecuteChanged();
        BuyBonusWarTileCommand.RaiseCanExecuteChanged();
        ReduceDebtCommand.RaiseCanExecuteChanged();
        TakeDebtCommand.RaiseCanExecuteChanged();
    }

    public void Dispose()
    {
        _bridge?.Dispose();
        _bridge = null;
    }
}

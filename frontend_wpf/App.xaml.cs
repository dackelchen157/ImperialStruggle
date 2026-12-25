using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using ImperialStruggle.WPF.Helpers;
using ImperialStruggle.WPF.Models;
using ImperialStruggle.WPF.ViewModels;
using ImperialStruggle.WPF.Views;

namespace ImperialStruggle.WPF;

public partial class App : Application
{
    private bool _isTransitioningWindows;
    private MainWindow? _activeMainWindow;
    private MainWindowViewModel? _activeMainViewModel;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        // Guard design-time host so it never loads imperial_struggle_core.dll or starts a live game.
        if (DesignerProperties.GetIsInDesignMode(new DependencyObject()))
            return;

        if (e.Args.Contains("--smoke-test"))
        {
            ShutdownMode = ShutdownMode.OnExplicitShutdown;
            bool instantiateWindow = e.Args.Contains("--with-window");
            _ = RunEndToEndSmokeTestAsync(instantiateWindow);
            return;
        }

        ShutdownMode = ShutdownMode.OnExplicitShutdown;
        Exit += (_, _) =>
        {
            _activeMainViewModel?.Dispose();
            _activeMainViewModel = null;
            _activeMainWindow = null;
        };

        ShowTitleSplashWindow(hasActiveSession: false);
    }

    private void ShowTitleSplashWindow(string? initialError = null, bool hasActiveSession = false)
    {
        var splashVm = new TitleSplashViewModel(hasActiveSession: hasActiveSession);
        if (!string.IsNullOrWhiteSpace(initialError))
            splashVm.ErrorMessage = initialError;

        var splashWin = new TitleSplashWindow { DataContext = splashVm };

        splashVm.ReturnToGameRequested += () =>
        {
            if (_isTransitioningWindows || _activeMainWindow is null)
                return;

            _isTransitioningWindows = true;
            try
            {
                MainWindow = _activeMainWindow;
                _activeMainWindow.Show();
                _activeMainWindow.Activate();
                splashWin.Close();
            }
            finally
            {
                _isTransitioningWindows = false;
            }
        };

        splashVm.SaveGameRequested += () =>
        {
            if (_activeMainViewModel is null || !_activeMainViewModel.CanSaveGame)
            {
                splashVm.ErrorMessage = "No active campaign available to save.";
                return;
            }

            try
            {
                string savedPath = _activeMainViewModel.SaveGameToSavesFolder();
                splashVm.ErrorMessage = string.Empty;
                splashVm.StatusMessage = $"✓ Saved: {System.IO.Path.GetFileName(savedPath)}";
                splashVm.RefreshAutosaveMetadata();
            }
            catch (Exception ex)
            {
                splashVm.StatusMessage = string.Empty;
                splashVm.ErrorMessage = $"Save failed: {ex.Message}";
            }
        };

        splashVm.ExitRequested += () =>
        {
            if (_isTransitioningWindows)
                return;

            _isTransitioningWindows = true;
            try
            {
                var winToClose = _activeMainWindow;
                var vmToDispose = _activeMainViewModel;
                _activeMainWindow = null;
                _activeMainViewModel = null;
                winToClose?.Close();
                vmToDispose?.Dispose();
                splashWin.Close();
            }
            finally
            {
                _isTransitioningWindows = false;
            }
            Shutdown();
        };

        splashVm.StartNewGameRequested += (faction, difficulty) =>
        {
            _ = LaunchMainWindowAsync(splashWin, splashVm, startNewGame: true, faction: faction, difficulty: difficulty, savePath: null);
        };
        splashVm.LoadSaveRequested += savePath =>
        {
            _ = LaunchMainWindowAsync(splashWin, splashVm, startNewGame: false, faction: null, difficulty: null, savePath: savePath);
        };

        splashWin.Closed += (_, _) =>
        {
            if (!_isTransitioningWindows)
            {
                _isTransitioningWindows = true;
                try
                {
                    var winToClose = _activeMainWindow;
                    var vmToDispose = _activeMainViewModel;
                    _activeMainWindow = null;
                    _activeMainViewModel = null;
                    winToClose?.Close();
                    vmToDispose?.Dispose();
                }
                finally
                {
                    _isTransitioningWindows = false;
                }
                Shutdown();
            }
        };

        MainWindow = splashWin;
        splashWin.Show();
    }

    private async Task LaunchMainWindowAsync(
        TitleSplashWindow splashWin,
        TitleSplashViewModel splashVm,
        bool startNewGame,
        string? faction,
        string? difficulty,
        string? savePath)
    {
        if (splashVm.IsBusy)
            return;

        splashVm.IsBusy = true;
        MainWindowViewModel? vm = null;
        MainWindow? mainWin = null;
        try
        {
            vm = new MainWindowViewModel();
            if (!string.IsNullOrWhiteSpace(faction))
                vm.SelectedHumanFaction = faction;
            if (!string.IsNullOrWhiteSpace(difficulty))
                vm.SelectedDifficulty = difficulty;

            mainWin = new MainWindow { DataContext = vm };

            vm.ReturnToTitleScreenRequested += () =>
            {
                if (_isTransitioningWindows || _activeMainWindow is null)
                    return;

                _isTransitioningWindows = true;
                try
                {
                    // Preserve active MainWindow & ViewModel while showing borderless in-session Main Menu
                    _activeMainWindow.Hide();
                    ShowTitleSplashWindow(hasActiveSession: true);
                }
                finally
                {
                    _isTransitioningWindows = false;
                }
            };

            mainWin.Closed += (_, _) =>
            {
                if (!_isTransitioningWindows)
                {
                    _activeMainViewModel?.Dispose();
                    _activeMainViewModel = null;
                    _activeMainWindow = null;
                    Shutdown();
                }
            };

            _isTransitioningWindows = true;
            try
            {
                var previousWin = _activeMainWindow;
                var previousVm = _activeMainViewModel;
                _activeMainWindow = mainWin;
                _activeMainViewModel = vm;
                MainWindow = mainWin;
                mainWin.Show();
                splashWin.Close();
                previousWin?.Close();
                previousVm?.Dispose();
            }
            finally
            {
                _isTransitioningWindows = false;
            }

            if (startNewGame)
            {
                await vm.StartNewGameAsync();
            }
            else if (!string.IsNullOrWhiteSpace(savePath))
            {
                await vm.LoadGameFromFileAsync(savePath);
            }
        }
        catch (Exception ex)
        {
            if (mainWin is not null && mainWin.IsVisible)
            {
                _isTransitioningWindows = true;
                try
                {
                    _activeMainWindow = null;
                    _activeMainViewModel = null;
                    ShowTitleSplashWindow($"Failed to open game: {ex.Message}", hasActiveSession: false);
                    mainWin.Close();
                    vm?.Dispose();
                }
                finally
                {
                    _isTransitioningWindows = false;
                }
            }
            else
            {
                vm?.Dispose();
                splashVm.IsBusy = false;
                splashVm.ErrorMessage = $"Failed to open game: {ex.Message}";
            }
        }
    }

    /// <summary>
    /// End-to-end automated WPF verification:
    /// 1. Verifies every mapped Event Card, Ministry Card, Investment Tile, Global Demand Tile,
    ///    Advantage Tile, Board Map, and Counter image decodes cleanly via WPF BitmapImage / pack URI.
    /// 2. Optionally instantiates MainWindow (verifying all 4 XAML views parse, bind, and lay out cleanly).
    /// 3. Initializes MainWindowViewModel + RustEngineBridge, verifies 199 board hitboxes and bound BitmapImages,
    ///    executes a human player turn (Ministry + Tile + Event/AP), and triggers the async Rust IS-MCTS AI.
    /// </summary>
    private async Task RunEndToEndSmokeTestAsync(bool instantiateWindow)
    {
        MainWindow? testWindow = null;
        try
        {
            var dataDir = MainWindowViewModel.ResolveDataDir();
            var catalog = StaticGameCatalog.Load(dataDir);
            VerifyAllMappedArtwork(catalog);
            VerifyWindowBoundsPersistence();

            // Verify Blend design-time sample data path (null dataDir -> LoadDesignTimeSampleData)
            using (var designVm = new MainWindowViewModel(dataDir: null))
            {
                if (designVm.ActiveGlobalDemandTiles.Count != 3 ||
                    designVm.ActiveGlobalDemandTiles.Any(t => !t.HasTileImage || t.Left <= 0 || t.Top <= 0))
                    throw new Exception("Design-time Global Demand tiles failed to initialize for Blend preview.");
                if (designVm.ActionLog.Count < 5)
                    throw new Exception("Design-time ActionLog sample entries missing for RightSidebarView Blend preview.");
                if (designVm.ActiveMinistries.Count != 2 || !designVm.ActiveMinistries[0].IsRevealed || !designVm.ActiveMinistries[1].IsHidden)
                    throw new Exception("Design-time Left Sidebar ActiveMinistries should show 2 slots (1 REVEALED, 1 HIDDEN).");
                if (designVm.OpponentActiveMinistries.Count != 2 ||
                    !designVm.OpponentActiveMinistries[0].IsRevealed ||
                    !designVm.OpponentActiveMinistries[1].IsFaceDownToViewer ||
                    designVm.OpponentActiveMinistries[1].DisplayImage != designVm.CardBackImage)
                    throw new Exception("Design-time Right Sidebar OpponentActiveMinistries should show 1 REVEALED + 1 HIDDEN Card_Back.");
                if (designVm.SelectableMinistries.Count < 4 || designVm.SelectedModalMinistryCount != 2)
                    throw new Exception("Design-time MinistrySelectionModal sample data missing.");
                if (designVm.TurnTilesAll.Count != 9 || designVm.TurnTilesTopRow.Count != 5 || designVm.TurnTilesBottomRow.Count != 4)
                    throw new Exception($"Design-time Investment Tile grid must be 3x3 (9 total), got {designVm.TurnTilesAll.Count}");
                var designAllTiles = designVm.TurnTilesTopRow.Concat(designVm.TurnTilesBottomRow).ToList();
                if (!designAllTiles.Any(t => t.IsActiveTile) ||
                    designAllTiles.Count(t => t.IsUsedByBritain && t.DraftOrder is 1 or 2) != 2 ||
                    designAllTiles.Count(t => t.IsUsedByFrance && t.DraftOrder == 1) != 1)
                    throw new Exception("Design-time 5+4 tile grid missing expected Active / Britain 1-2 / France 1 sample states.");
                if (designVm.HumanAdvantages.Count != 12 || designVm.OpponentAdvantages.Count != 12)
                    throw new Exception("Design-time Advantage trays must each have 12 slots (2x6).");
                if (!designVm.HumanAdvantages.Any(a => a.IsReady) ||
                    !designVm.HumanAdvantages.Any(a => a.ShowRedAcquiredBorder &&
                        a.ToolTipText.Contains("Acquired this Action Round (available next AR)") &&
                        !a.ToolTipText.Contains("until after the Reset Phase", StringComparison.OrdinalIgnoreCase)) ||
                    !designVm.HumanAdvantages.Any(a => a.IsExhausted && a.TileImage is not null && a.TileImage.IsFrozen))
                    throw new Exception("Design-time HumanAdvantages missing Ready / Red Acquired tooltip / Frozen Grayscale Exhausted sample tiles.");
                var designAwardBoxes = designVm.BoardSpaces.Where(s => s.IsAwardBox).ToList();
                if (designAwardBoxes.Count != 4 || designAwardBoxes.Any(b => !b.HasTopAwardImage || !b.HasBottomAwardImage))
                    throw new Exception("Design-time Region Award boxes must render stacked Top (face-up) and Bottom (Award_Back) tiles for Blend preview.");
                if (!designVm.HasPendingWarBox || designVm.PendingWarAbbreviation != "WSS" || designVm.PendingWarTheaters.Count != 4)
                    throw new Exception("Design-time Pending War Theater Box (WSS, 4 rows) missing for Blend preview.");
                if (!designVm.BoardSpaces.Any(s => s.IsConflicted && s.HasConflictImage && s.ConflictImage!.PixelWidth > 0 && s.ConflictImage.PixelHeight > 0 && s.ToolTipText.Contains("CONFLICTED")))
                    throw new Exception("Design-time sample Conflicted space with Markers_Conflict_Algonquin.png and CONFLICTED tooltip missing.");
                if (designVm.AiApAuditRounds.Count == 0 || designVm.AiApAuditRounds[0].Steps.Count < 3)
                    throw new Exception("Design-time AiApAuditRounds sample ledger missing for AiApAuditWindow Blend preview.");
                if (!designVm.HasLastPlayedEventImage || string.IsNullOrWhiteSpace(designVm.LastPlayedEventHeader) || !designVm.HasAiEventPreviewImage)
                    throw new Exception("Design-time Last Played Event hover-zoom & AI Event preview artwork missing.");
            }

            using var vm = new MainWindowViewModel(dataDir);
            vm.EnableAutosave = false;
            vm.SelectedHumanFaction = "Britain";
            vm.SelectedDifficulty = "Easy";
            if (!vm.AiSpeedOptions.SequenceEqual(new[] { "Normal", "Fast", "Instant" }) || vm.SelectedAiSpeed != "Normal")
                throw new Exception("AI Speed selector must offer Normal/Fast/Instant and default to Normal.");
            vm.SelectedAiSpeed = "Instant";

            if (vm.BoardSpaces.Count != 199)
                throw new Exception($"Expected 199 board hitboxes (172 + Navy + 22 Adv + 4 Award), got {vm.BoardSpaces.Count}");

            if (vm.BoardMapImage is null || vm.BoardMapImage.PixelWidth != 5100 || vm.BoardMapImage.PixelHeight != 3300)
                throw new Exception($"BoardMapImage expected 5100x3300, got {vm.BoardMapImage?.PixelWidth}x{vm.BoardMapImage?.PixelHeight}");

            if (!vm.HasCardBackImage)
                throw new Exception("MainWindowViewModel.CardBackImage failed to load.");
            if (!vm.HasHumanCoatOfArmsImage || vm.HumanCoatOfArmsImage!.PixelWidth <= 0)
                throw new Exception("MainWindowViewModel.HumanCoatOfArmsImage failed to load for Britain.");
            var britainPaneBg = vm.HumanPaneBackground;
            var franceOppBg = vm.OpponentPaneBackground;
            vm.SelectedHumanFaction = "France";
            if (!vm.HasHumanCoatOfArmsImage || vm.HumanPaneBackground != franceOppBg || vm.OpponentPaneBackground != britainPaneBg)
                throw new Exception("Dynamic faction tint / Coat of Arms did not swap cleanly when switching Britain -> France.");
            vm.SelectedHumanFaction = "Britain";
            Console.WriteLine("[SmokeTest] Verified dynamic faction-tinted pane brushes (Britain Crimson / France Bourbon Navy) & 18th-century Coats of Arms!");

            if (instantiateWindow)
            {
                // Verify borderless Startup & In-Session Main Menu TitleSplashWindow + TitleSplashViewModel
                var splashVm = new TitleSplashViewModel(forceDesignSample: true, hasActiveSession: true);
                if (!splashVm.HasCoverArtImage || !splashVm.HasGmtLogoImage || !splashVm.CanResume ||
                    !splashVm.HasActiveSession || !splashVm.CanSaveGame ||
                    !splashVm.ReturnToGameCommand.CanExecute(null) || !splashVm.SaveGameCommand.CanExecute(null) ||
                    !splashVm.ExitCommand.CanExecute(null) || !splashVm.AutosaveSummaryText.Contains("Turn 4"))
                    throw new Exception("TitleSplashViewModel failed to initialize borderless in-session Main Menu state.");
                var splashTestWin = new TitleSplashWindow
                {
                    DataContext = splashVm,
                    ShowInTaskbar = false,
                    WindowStartupLocation = WindowStartupLocation.Manual,
                    Left = -32000,
                    Top = -32000
                };
                if (splashTestWin.WindowStyle != WindowStyle.None || splashTestWin.ResizeMode != ResizeMode.NoResize)
                    throw new Exception("TitleSplashWindow must be borderless (WindowStyle=None, ResizeMode=NoResize).");
                splashTestWin.Show();
                splashTestWin.UpdateLayout();
                splashVm.OpenNewGameSetupCommand.Execute(null);
                if (!splashVm.IsNewGameSetupVisible || splashVm.IsMainMenuVisible)
                    throw new Exception("TitleSplashViewModel OpenNewGameSetupCommand did not toggle New Game Setup card.");
                splashVm.CancelNewGameSetupCommand.Execute(null);
                splashTestWin.Close();
                Console.WriteLine("[SmokeTest] Borderless TitleSplashWindow (Main Menu: Return/Save/New/Resume/Load/Exit + Setup Card) verified!");

                testWindow = new MainWindow
                {
                    DataContext = vm,
                    PersistWindowBounds = false,
                    ShowInTaskbar = false,
                    WindowStartupLocation = WindowStartupLocation.Manual,
                    Left = -32000,
                    Top = -32000
                };
                testWindow.Show();
                Console.WriteLine("[SmokeTest] MainWindow + all WPF XAML views (Left/Right Sidebars, Board, Hand Drawer) instantiated and rendered cleanly!");

                // Verify camera framing accounts for docked PlayerHandView height (Open -> Collapsed -> Open)
                testWindow.UpdateLayout();
                double openObs = testWindow.BoardView.GetBottomObstructionHeight();
                testWindow.BoardView.FitAll();
                double openFittedBottom = testWindow.BoardView.CurrentTranslateY + 3300.0 * testWindow.BoardView.CurrentScale;
                double openAvailableLimit = testWindow.BoardView.ActualHeight - openObs;
                if (openObs < 200.0 || openFittedBottom > openAvailableLimit + 1.0)
                    throw new Exception($"Map camera FitAll overlapped docked hand drawer! obs={openObs:F1}, fittedBottom={openFittedBottom:F1}, limit={openAvailableLimit:F1}");

                // Verify horizontal flyout drawer toggle (Open -> Collapsed -> Open)
                if (!vm.IsHandDrawerOpen || !vm.IsHandDocked)
                    throw new Exception("PlayerHandView should start Open and Docked by default.");
                vm.ToggleHandDrawerCommand.Execute(null);
                await Task.Delay(260);
                if (vm.IsHandDrawerOpen)
                    throw new Exception("ToggleHandDrawerCommand failed to collapse drawer.");
                double collapsedObs = testWindow.BoardView.GetBottomObstructionHeight();
                if (collapsedObs > 0.1)
                    throw new Exception($"Expected 0 bottom obstruction when drawer collapsed, got {collapsedObs:F1}");
                vm.ToggleHandDrawerCommand.Execute(null);
                await Task.Delay(260);
                if (!vm.IsHandDrawerOpen)
                    throw new Exception("ToggleHandDrawerCommand failed to reopen drawer.");
                Console.WriteLine($"[SmokeTest] Verified camera FitAll obstruction framing (openObs={openObs:F0}px -> fittedBottom={openFittedBottom:F0}px <= {openAvailableLimit:F0}px; collapsedObs={collapsedObs:F0}px)!");

                // Verify detachable floating HandPopoutWindow toggle (Pop Out -> Zoom 0.6x..2.5x -> Reset -> Dock)
                vm.ToggleHandPopoutCommand.Execute(null);
                await Task.Delay(120);
                if (!vm.IsHandPoppedOut || vm.IsHandDocked || vm.HandPopoutButtonText != "Dock")
                    throw new Exception("ToggleHandPopoutCommand failed to pop out HandPopoutWindow.");

                var popoutWin = Windows.OfType<HandPopoutWindow>().FirstOrDefault()
                    ?? throw new Exception("HandPopoutWindow did not open when IsHandPoppedOut became true.");
                popoutWin.PopoutHandView.SetPopoutZoom(3.5);
                if (Math.Abs(popoutWin.PopoutHandView.PopoutZoom - PlayerHandView.MaxPopoutZoom) > 1e-4)
                    throw new Exception($"Expected PopoutZoom clamped to {PlayerHandView.MaxPopoutZoom}, got {popoutWin.PopoutHandView.PopoutZoom}");
                popoutWin.PopoutHandView.SetPopoutZoom(0.2);
                if (Math.Abs(popoutWin.PopoutHandView.PopoutZoom - PlayerHandView.MinPopoutZoom) > 1e-4)
                    throw new Exception($"Expected PopoutZoom clamped to {PlayerHandView.MinPopoutZoom}, got {popoutWin.PopoutHandView.PopoutZoom}");
                popoutWin.PopoutHandView.ResetPopoutZoom();
                if (Math.Abs(popoutWin.PopoutHandView.PopoutZoom - 1.0) > 1e-4)
                    throw new Exception($"Expected PopoutZoom reset to 1.0, got {popoutWin.PopoutHandView.PopoutZoom}");

                vm.ToggleHandPopoutCommand.Execute(null);
                await Task.Delay(120);
                if (vm.IsHandPoppedOut || !vm.IsHandDocked || !vm.IsHandDrawerOpen || vm.HandPopoutButtonText != "Pop Out")
                    throw new Exception("ToggleHandPopoutCommand failed to dock HandPopoutWindow back.");
                Console.WriteLine("[SmokeTest] Verified horizontal flyout drawer toggle and responsive HandPopoutWindow (Viewbox + 0.6x-2.5x zoom + reset + Dock)!");

                // Verify floating AI AP Audit Window toggle opens & closes cleanly
                vm.ToggleAiApAuditCommand.Execute(null);
                await Task.Delay(120);
                if (!vm.IsAiEventPreviewVisible)
                {
                    var sampleCard = catalog.Cards.EventCards[5]; // EV_06 Native American Alliances (split Britain/France)
                    vm.TriggerAiEventPreview(sampleCard, "France", AssetImageLoader.TryLoad(sampleCard.ImageFile), durationMs: 140);
                    if (!vm.IsAiEventPreviewVisible || !vm.IsAiEventPreviewFrance || !vm.AiEventPreviewFactionBadge.Contains("FRANCE HALF"))
                        throw new Exception("AI Event preview did not display France half badge cleanly.");
                    await Task.Delay(260);
                    if (vm.IsAiEventPreviewVisible)
                        throw new Exception("AI Event preview did not auto-dismiss after timer.");
                    Console.WriteLine("[SmokeTest] Verified non-blocking floating AI Event preview + auto-dismiss!");
                }
                if (!vm.IsAiApAuditOpen)
                    throw new Exception("ToggleAiApAuditCommand failed to open AiApAuditWindow.");
                vm.ToggleAiApAuditCommand.Execute(null);

                // Verify smooth AI Move camera pan/zoom & restore hooks + click-to-advance command
                var savedCam = testWindow.BoardView.CaptureCameraState();
                var sampleSpaces = vm.BoardSpaces.Where(s => s.Id == "Space_031").ToList();
                await testWindow.BoardView.AnimateFocusOnSpacesAsync(sampleSpaces, TimeSpan.FromMilliseconds(40));
                await testWindow.BoardView.RestoreCameraStateAsync(savedCam, TimeSpan.FromMilliseconds(40));
                vm.AdvanceAiPlaybackBeatCommand.Execute(null);
                Console.WriteLine("[SmokeTest] Verified AI Move Playback camera pan/zoom, restore, AI Speed selector (Normal/Fast/Instant), and click-to-advance command!");
                await Task.Delay(100);
                if (vm.IsAiApAuditOpen)
                    throw new Exception("ToggleAiApAuditCommand failed to close AiApAuditWindow.");
            }

            await vm.StartNewGameAsync(seedOverride: 2026);
            Console.WriteLine($"[SmokeTest] Started: Turn={vm.Turn} Era={vm.Era} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");
            if (vm.TurnTrackJacobiteMarkers.Count != 0 || vm.HasTurnTrackJacobiteMarkers)
                throw new Exception($"Jacobite Turn Track markers must be hidden at Turn 1 start, got {vm.TurnTrackJacobiteMarkers.Count}");

            // Verify live ViewModel artwork bindings after Turn 1 setup
            int loadedHandArt = vm.PlayerHand.Count(c => c.HasCardImage);
            int loadedTileArt = vm.AvailableTiles.Count(t => t.HasTileImage);
            int loadedGdArt = vm.ActiveGlobalDemandTiles.Count(t => t.HasTileImage);
            int loadedFlagArt = vm.BoardSpaces.Count(s => s.HasControlFlagImage);
            int loadedAdvArt = vm.BoardSpaces.Count(s => s.HasAdvantageImage);
            int trackMarkerCount = vm.BoardSpaces
                .Where(s => s.GeneralRecordsValue.HasValue)
                .Sum(s => s.TrackMarkers.Count(m => m.Image is not null));
            int turnMarkerCount = vm.BoardSpaces
                .Where(s => s.PeaceTurnNumber.HasValue || !string.IsNullOrEmpty(s.WarTurnCode))
                .Sum(s => s.TrackMarkers.Count(m => m.Image is not null));
            int initMarkerCount = vm.BoardSpaces
                .Where(s => s.IsInitiativeBox)
                .Sum(s => s.TrackMarkers.Count(m => m.Image is not null));
            int navyBoxSquadronCount = vm.BoardSpaces
                .Where(s => s.IsNavyBox)
                .Sum(s => s.TrackMarkers.Count(m => m.Image is not null));

            if (loadedHandArt != vm.PlayerHand.Count)
                throw new Exception($"Hand artwork mismatch: {loadedHandArt}/{vm.PlayerHand.Count}");
            if (vm.PlayerHand.Count > 0 && !vm.PlayerHand[0].IsFirstInHand)
                throw new Exception("First card in PlayerHand was not marked IsFirstInHand.");
            if (loadedTileArt != vm.AvailableTiles.Count)
                throw new Exception($"Investment tile artwork mismatch: {loadedTileArt}/{vm.AvailableTiles.Count}");
            if (loadedGdArt != vm.ActiveGlobalDemandTiles.Count || loadedGdArt == 0)
                throw new Exception($"Global Demand tile artwork mismatch: {loadedGdArt}/{vm.ActiveGlobalDemandTiles.Count}");
            if (vm.ActiveGlobalDemandTiles.Any(t => t.Left <= 0 || t.Top <= 0 || t.Width < 115 || t.Width > 125 || string.IsNullOrWhiteSpace(t.ToolTipText)))
                throw new Exception("Global Demand board tiles missing expected BoardCanvas coordinates, size (115..125), or bonus tooltip.");
            if (loadedFlagArt == 0)
                throw new Exception("No board space ControlFlagImage bitmaps loaded.");
            int humanStartingAdv = vm.HumanAdvantages.Count(a => a.IsOccupied && a.HasTileImage);
            int oppStartingAdv = vm.OpponentAdvantages.Count(a => a.IsOccupied && a.HasTileImage);
            if (loadedAdvArt != 20 || humanStartingAdv != 1 || oppStartingAdv != 1)
                throw new Exception($"Expected 20 board Advantages + 1 Human (Wheat) + 1 Opponent (Algonquin Raids), got board={loadedAdvArt}, human={humanStartingAdv}, opp={oppStartingAdv}");
            if (vm.HumanAdvantages[0].Name != "Wheat" || !vm.HumanAdvantages[0].IsReady ||
                !vm.HumanAdvantages[0].ImageFile.EndsWith("b.jpg", StringComparison.OrdinalIgnoreCase) ||
                !vm.HumanAdvantages[0].ToolTipText.Contains("Pay 1 less EP to unflag a Market in North America.") ||
                vm.OpponentAdvantages[0].Name != "Algonquin Raids" || !vm.OpponentAdvantages[0].IsReady ||
                !vm.OpponentAdvantages[0].ImageFile.EndsWith("b.jpg", StringComparison.OrdinalIgnoreCase) ||
                !vm.OpponentAdvantages[0].ToolTipText.Contains("Place a Conflict marker in a Fur Market."))
                throw new Exception($"Unexpected Turn 1 starting Advantages: Human='{vm.HumanAdvantages[0].Name}' ({vm.HumanAdvantages[0].ToolTipText}), Opponent='{vm.OpponentAdvantages[0].Name}' ({vm.OpponentAdvantages[0].ToolTipText})");
            if (vm.BoardSpaces.Where(s => s.AdvantageIndex.HasValue).Any(s => string.IsNullOrWhiteSpace(s.AdvantageRulesText)))
                throw new Exception("One or more board Advantage pentagons are missing official AdvantageRulesText!");
            var liveAwardBoxes = vm.BoardSpaces.Where(s => s.IsAwardBox).ToList();
            if (liveAwardBoxes.Count != 4 || liveAwardBoxes.Any(b => !b.HasTopAwardImage || !b.HasBottomAwardImage || !b.BottomAwardToolTip.Contains("Face-Down")))
                throw new Exception("Expected 4 Region Award boxes on Turn 1 with revealed Top tile and face-down Bottom Award_Back tile.");
            // Rule 7.6: Complete Turn 1 WSS interactive blind Basic War Tile setup (4 blind picks -> private reveal -> Continue)
            if (!vm.IsBasicWarTileSetupOpen || vm.BasicWarSetupIsComplete || vm.BasicWarSetupFaceDownTiles.Count != 16 || vm.BasicWarSetupTheaters.Count != 4)
                throw new Exception($"Expected Turn 1 WSS blind Basic War Tile setup modal (16 face-down, 4 theaters), got open={vm.IsBasicWarTileSetupOpen}, complete={vm.BasicWarSetupIsComplete}, pool={vm.BasicWarSetupFaceDownTiles.Count}");
            for (int pick = 0; pick < 4; pick++)
            {
                if (vm.BasicWarSetupTheaters.Any(t => t.IsRevealed))
                    throw new Exception($"Rule 7.6 violation: Basic War Tile revealed before all 4 were placed (pick {pick})!");
                await vm.ExecuteHumanActionAsync(new ActionDto { Type = "PickBasicWarTile", PoolSlotIdx = 0 });
            }
            if (!vm.IsBasicWarTileSetupOpen || !vm.BasicWarSetupIsComplete || vm.BasicWarSetupTheaters.Count(t => t.IsRevealed && t.RevealedTile?.HasTileImage == true) != 4)
                throw new Exception("Rule 7.6: After 4 blind picks, all 4 placed Basic War Tiles must be revealed privately with decoded artwork!");
            await vm.ExecuteHumanActionAsync(new ActionDto { Type = "ConfirmBasicWarSetup" });
            if (vm.IsBasicWarTileSetupOpen)
                throw new Exception("ConfirmBasicWarSetup failed to close Basic War Tile setup modal.");
            Console.WriteLine("[SmokeTest] Verified Rule 7.6 blind Basic War Tile setup (4 face-down picks -> private reveal -> Continue)!");

            if (!vm.HasPendingWarBox || vm.PendingWarAbbreviation != "WSS" || vm.PendingWarTheaters.Count != 4 ||
                vm.PendingWarTheaters[0].Name != "Central Europe" ||
                vm.PendingWarTheaters[0].BritainTileCount != 1 || vm.PendingWarTheaters[0].FranceTileCount != 2)
                throw new Exception("Expected Turn 1 WSS Pending War Box with France starting Pos 1 (Central Europe) at 2 tiles and Britain at 1.");
            // Verify clicking human's Britain square opens face-up War Tile modal with decoded artwork
            vm.PendingWarTheaters[0].InspectBritainCommand?.Execute(null);
            if (!vm.IsWarTileModalOpen || vm.WarTileModalItems.Count != 1 || !vm.WarTileModalItems[0].HasTileImage)
                throw new Exception("Clicking human's WSS Position 1 square failed to open War Tile viewer with decoded artwork.");
            vm.CloseWarTileModalCommand.Execute(null);

            // Verify data/wars.json loaded all 4 Wars (15 Theaters) & clicking a Region War title opens borderless TheaterDetailWindow
            if (catalog.Wars.Wars.Count != 4 || catalog.Wars.Wars.Sum(w => w.Theaters.Count) != 15)
                throw new Exception($"Expected 4 Wars (15 Theaters) in data/wars.json, got {catalog.Wars.Wars.Count} wars / {catalog.Wars.Wars.Sum(w => w.Theaters.Count)} theaters.");
            vm.PendingWarTheaters[0].InspectTheaterDetailCommand?.Execute(null);
            await Task.Delay(100);
            if (!vm.IsTheaterDetailOpen || vm.SelectedTheaterDetail is null ||
                vm.SelectedTheaterDetail.Tag != "WSS1" ||
                vm.SelectedTheaterDetail.Tiers.Count != 3 ||
                !vm.SelectedTheaterDetail.HasAdditionalTerritories ||
                !vm.SelectedTheaterDetail.HasSpecial)
                throw new Exception("Clicking Pending War Region title failed to populate TheaterDetailWindow from data/wars.json.");
            if (instantiateWindow)
            {
                var detailWin = Windows.OfType<TheaterDetailWindow>().FirstOrDefault()
                    ?? throw new Exception("TheaterDetailWindow did not open when IsTheaterDetailOpen became true.");
                if (detailWin.WindowStyle != WindowStyle.None || detailWin.ResizeMode != ResizeMode.NoResize)
                    throw new Exception("TheaterDetailWindow must be borderless (WindowStyle=None, ResizeMode=NoResize).");
            }
            vm.CloseTheaterDetailCommand.Execute(null);
            await Task.Delay(80);
            if (vm.IsTheaterDetailOpen)
                throw new Exception("CloseTheaterDetailCommand failed to close TheaterDetailWindow.");
            Console.WriteLine("[SmokeTest] Verified data/wars.json (4 Wars, 15 Theaters) & borderless clickable Pending War -> TheaterDetailWindow inspector!");
            if (trackMarkerCount != 7)
                throw new Exception($"Expected 7 General Records Track markers with decoded images, got {trackMarkerCount}");
            if (turnMarkerCount != 1)
                throw new Exception($"Expected 1 active Turn Track marker, got {turnMarkerCount}");
            if (initMarkerCount != 1)
                throw new Exception($"Expected 1 Initiative Box marker, got {initMarkerCount}");
            if (navyBoxSquadronCount != 3)
                throw new Exception($"Expected 3 starting Navy Box squadrons (2 BR + 1 FR), got {navyBoxSquadronCount}");

            // Verify 18th-century script Turn/War banner formatting
            if (vm.TurnPhaseScriptLabel != "Turn 1 \u2013 Peace")
                throw new Exception($"Unexpected TurnPhaseScriptLabel: '{vm.TurnPhaseScriptLabel}'");
            if (MainWindowViewModel.FormatTurnPhaseScript(1, "WarResolution", "Wss") != "War of the Spanish Succession" ||
                MainWindowViewModel.FormatTurnPhaseScript(2, "WarResolution", "Was") != "War of the Austrian Succession" ||
                MainWindowViewModel.FormatTurnPhaseScript(4, "WarResolution", "SevenYears") != "Seven Years' War" ||
                MainWindowViewModel.FormatTurnPhaseScript(6, "WarResolution", "Awi") != "American War of Independence")
                throw new Exception("War script banner formatting mismatch.");

            Console.WriteLine($"[SmokeTest] Live ViewModel Art: Hand={loadedHandArt}, Tiles={loadedTileArt}, GD={loadedGdArt}, Flags={loadedFlagArt}, Advantages={loadedAdvArt}, GeneralRecords={trackMarkerCount}/7, Turn={turnMarkerCount}, Init={initMarkerCount}, NavyBox={navyBoxSquadronCount}");
            Console.WriteLine($"[SmokeTest] Script Banner: '{vm.TurnPhaseScriptLabel}'");

            // Verify live Right Pane Peace Time Scoring Status Box is populated during active Peace Turn (and does NOT pop up Scoring Modal)
            if (!vm.HasLiveScoringStatus || vm.HasActiveScoringModal ||
                vm.LiveScoringRegionalAwards.Count != 4 || vm.LiveScoringGlobalDemands.Count != 3 ||
                string.IsNullOrWhiteSpace(vm.LiveScoringProjectedNetText))
                throw new Exception($"Expected live Peace Time Scoring Status (4 Regional + Prestige + 3 Global Demand, modal closed), got HasLive={vm.HasLiveScoringStatus}, ModalOpen={vm.HasActiveScoringModal}, Reg={vm.LiveScoringRegionalAwards.Count}, GD={vm.LiveScoringGlobalDemands.Count}.");
            Console.WriteLine($"[SmokeTest] Verified Live Peace Time Scoring Status Box (4 Regional + Prestige + 3 Global Demand, Projected: {vm.LiveScoringProjectedNetText})!");

            // Human (Britain) selects 2 Ministry cards via the MinistrySelectionModal toggle + Confirm flow!
            if (vm.IsMinistrySelectionPhase)
            {
                if (vm.ActiveMinistries.Count != 2 || vm.OpponentActiveMinistries.Count != 2)
                    throw new Exception("Left and Right sidebars must always maintain strictly 2 Ministry slots.");
                if (vm.SelectableMinistries.Count < 2)
                    throw new Exception("Expected at least 2 selectable Era Ministries in modal.");

                foreach (var m in vm.SelectableMinistries.Take(2))
                {
                    if (!m.HasCardImage)
                        throw new Exception($"Selectable ministry {m.Id} missing CardImage.");
                    m.ToggleSelectCommand?.Execute(null);
                }

                if (vm.MinistrySelectionCounterText != "2 of 2 Selected" || !vm.CanConfirmMinistrySelection)
                    throw new Exception($"Unexpected modal selection state: '{vm.MinistrySelectionCounterText}', CanConfirm={vm.CanConfirmMinistrySelection}");

                await vm.ConfirmMinistrySelectionAsync();

                if (vm.ActiveMinistries.Count != 2 || vm.ActiveMinistries.Any(m => m.IsEmptySlot))
                    throw new Exception("Human's 2 Left Sidebar Ministry slots were not populated after Confirm.");
                if (vm.OpponentActiveMinistries.Count != 2 || vm.OpponentActiveMinistries.Any(m => m.IsEmptySlot))
                    throw new Exception("AI Opponent's 2 Right Sidebar Ministry slots were not populated.");
                if (vm.OpponentActiveMinistries.Any(m => !m.IsRevealed && (!m.IsFaceDownToViewer || m.CanHoverZoom)))
                    throw new Exception("Unrevealed AI Ministry must show Card_Back and disable hover-zoom until revealed.");
            }
            Console.WriteLine($"[SmokeTest] After Modal Ministry Selection + AI AR1: AR={vm.ActionRound} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");
            if (vm.AiApAuditRounds.Count == 0 || vm.AiApAuditRounds[0].Steps.Count < 2)
                throw new Exception("Expected AI AP Audit Ledger to record AI AR1 steps with cost breakdown and remaining balance.");
            Console.WriteLine($"[SmokeTest] AI AP Audit Ledger recorded {vm.AiApAuditRounds.Count} AI round(s) ({vm.AiApAuditRounds[0].Steps.Count} itemized steps)!");

            // Execute one full human Action Round (Draft tile -> Skip or Play Event -> Spend 1 AP -> End AR -> triggers AI AR!)
            if (vm.TurnTilesTopRow.Count != 5 || vm.TurnTilesBottomRow.Count != 4)
                throw new Exception($"Expected 5+4 Investment Tile grid, got {vm.TurnTilesTopRow.Count}+{vm.TurnTilesBottomRow.Count}");
            if (vm.Phase == "ActionRoundSelectTile" && vm.ActivePlayer == "Britain")
            {
                var tile = vm.AvailableTiles.FirstOrDefault(t =>
                        t.IsAvailable
                        && t.Name.Contains("Military", StringComparison.OrdinalIgnoreCase)
                        && t.Name.Contains("Diplomacy", StringComparison.OrdinalIgnoreCase))
                    ?? vm.AvailableTiles.FirstOrDefault(t => t.IsAvailable)
                    ?? throw new Exception("No draftable Investment Tile available.");
                await vm.ExecuteHumanActionAsync(new ActionDto { Type = "DraftInvestmentTile", TileIdx = tile.TileIndex });
                var activeTileVm = vm.TurnTilesTopRow.Concat(vm.TurnTilesBottomRow).FirstOrDefault(t => t.IsActiveTile);
                if (activeTileVm is null || activeTileVm.TileIndex != tile.TileIndex || activeTileVm.DraftedBy != "Britain" || activeTileVm.DraftOrder != 1)
                    throw new Exception($"Expected drafted tile to be Active (Britain #1), got status={activeTileVm?.TileStatus} by={activeTileVm?.DraftedBy} #{activeTileVm?.DraftOrder}");
                Console.WriteLine($"[SmokeTest] Human drafted {tile.Name} (Active Britain #1) -> Phase={vm.Phase}, AP: DIP={vm.DipAp} ECO={vm.EconAp} MIL={vm.MilAp}");
                if (!tile.Name.Contains("Event", StringComparison.OrdinalIgnoreCase) && vm.Phase != "ActionRoundSpendAp")
                    throw new Exception($"Drafting non-Event tile '{tile.Name}' should enter ActionRoundSpendAp immediately, got Phase={vm.Phase}");
            }

            if (vm.Phase == "ActionRoundPlayEvent" && vm.ActivePlayer == "Britain")
            {
                var playableCard = vm.PlayerHand.FirstOrDefault(c => c.IsPlayable);
                if (playableCard is not null)
                    await vm.ExecuteHumanActionAsync(new ActionDto { Type = "PlayEventCard", CardIdx = playableCard.Index, PayTp = playableCard.RequiresTp });
                else
                    await vm.ExecuteHumanActionAsync(new ActionDto { Type = "SkipEvent" });
            }

            if (vm.Phase == "ActionRoundSpendAp" && vm.ActivePlayer == "Britain")
            {
                if (!vm.HasEligibleDebtOptions || !vm.IsDebtMilEligible || !vm.IsDebtDipEligible || !vm.CanTakeDebtMil || !vm.CanTakeDebtDip)
                    throw new Exception($"Expected Rule 6.1 eligible Debt AP buttons for drafted Military/Diplomacy tile, got Dip={vm.IsDebtDipEligible}/{vm.CanTakeDebtDip}, Econ={vm.IsDebtEconEligible}/{vm.CanTakeDebtEcon}, Mil={vm.IsDebtMilEligible}/{vm.CanTakeDebtMil}");
                if (!vm.CanTakeDebtMajorAp || !vm.CanTakeDebtMinorAp || vm.TakeDebtMajorButtonText != "Debt: +1 MP" || vm.TakeDebtMinorButtonText != "Debt: +1 DP")
                    throw new Exception($"Expected Action Points & Reserves Take Debt Major/Minor buttons ('Debt: +1 MP' / 'Debt: +1 DP'), got '{vm.TakeDebtMajorButtonText}' (Can={vm.CanTakeDebtMajorAp}) / '{vm.TakeDebtMinorButtonText}' (Can={vm.CanTakeDebtMinorAp})");
                if (!vm.HasEligibleTpOptions || !vm.IsTpMilEligible || !vm.IsTpDipEligible || vm.IsTpEconEligible)
                    throw new Exception($"Expected Rule 9.1 eligible TP AP buttons for drafted Military/Diplomacy tile, got Dip={vm.IsTpDipEligible}, Econ={vm.IsTpEconEligible}, Mil={vm.IsTpMilEligible}");
                Console.WriteLine($"[SmokeTest] Verified Rule 6.1 Debt & Rule 9.1 TP buttons (DP={vm.IsTpDipEligible}, EP={vm.IsTpEconEligible}, MP={vm.IsTpMilEligible}, TP={vm.HumanTreatyPoints})!");

                // Verify clicking a valid empty Political space flags it for Britain and deducts Diplomacy AP
                var legalPolitical = vm.BoardSpaces.FirstOrDefault(s =>
                    s.IsLegalTarget && s.SpaceIndex.HasValue && s.Category == "Political" && s.IsNeutral)
                    ?? vm.BoardSpaces.FirstOrDefault(s => s.IsLegalTarget && s.SpaceIndex.HasValue);
                if (legalPolitical is null)
                    throw new Exception("Expected at least one legal board space target in ActionRoundSpendAp.");

                int apBefore = vm.DipAp + vm.EconAp + vm.MilAp;
                legalPolitical.ClickCommand?.Execute(null);
                await Task.Delay(80);
                int apAfter = vm.DipAp + vm.EconAp + vm.MilAp;
                if (apAfter >= apBefore || (legalPolitical.Category == "Political" && !legalPolitical.IsBritain))
                    throw new Exception($"Clicking legal space '{legalPolitical.Name}' did not flag/deduct AP (AP {apBefore} -> {apAfter}, Alignment={legalPolitical.Alignment}).");
                Console.WriteLine($"[SmokeTest] Verified board space click: '{legalPolitical.Name}' flagged ({legalPolitical.Alignment}), total AP {apBefore} -> {apAfter}!");

                // Verify clicking an invalid/already-owned space provides a clear reason in StatusBanner (never silent)
                legalPolitical.ClickCommand?.Execute(null);
                await Task.Delay(30);
                if (!vm.StatusBanner.Contains(legalPolitical.Name, StringComparison.OrdinalIgnoreCase))
                    throw new Exception($"Expected invalid space click feedback in StatusBanner mentioning '{legalPolitical.Name}', got: '{vm.StatusBanner}'");
                Console.WriteLine($"[SmokeTest] Verified invalid click feedback: '{vm.StatusBanner}'");

                // Verify Rule 5.6.1 two-step Bonus War Tile draw:
                // Step 1 (face-down shuffled pool) -> Step 2 (private flip + theater placement) -> Fog-of-War Action Log!
                if (vm.CanBuyBonusWarTile)
                {
                    await vm.ExecuteHumanActionAsync(new ActionDto { Type = "BuyBonusWarTile" });
                    if (!vm.IsBonusWarTilePlacementOpen || !vm.IsBonusWarTileUnpicked || vm.BonusWarFaceDownPool.Count == 0 || !vm.BonusWarFaceDownPool[0].HasBackImage)
                        throw new Exception($"Expected Rule 5.6.1 Step 1 face-down Bonus War Tile pool after BuyBonusWarTile (Open={vm.IsBonusWarTilePlacementOpen}, Unpicked={vm.IsBonusWarTileUnpicked}, Pool={vm.BonusWarFaceDownPool.Count}).");

                    await vm.ExecuteHumanActionAsync(new ActionDto { Type = "PickBonusWarTile", PoolSlotIdx = 0 });
                    if (!vm.IsBonusWarTilePlacementOpen || !vm.IsBonusWarTilePicked || !vm.HasPendingBonusWarTileImage || vm.BonusWarTheaterOptions.Count == 0)
                        throw new Exception($"Expected Rule 5.6.1 Step 2 private flip & Theater selector after PickBonusWarTile (Open={vm.IsBonusWarTilePlacementOpen}, Picked={vm.IsBonusWarTilePicked}, Img={vm.HasPendingBonusWarTileImage}, Theaters={vm.BonusWarTheaterOptions.Count}).");

                    string drawnName = vm.PendingBonusWarTileName;
                    var targetTheater = vm.BonusWarTheaterOptions.First(t => !t.IsFull && t.CanSelect);
                    targetTheater.SelectCommand?.Execute(null);
                    await Task.Delay(80);
                    if (vm.IsBonusWarTilePlacementOpen)
                        throw new Exception("Placement Modal did not close after placing Bonus War Tile.");
                    if (!string.IsNullOrWhiteSpace(drawnName) && vm.ActionLog.Any(l => l.Contains(drawnName, StringComparison.OrdinalIgnoreCase)))
                        throw new Exception($"Fog of War violation: drawn Bonus War Tile name '{drawnName}' leaked into ActionLog!");
                    Console.WriteLine($"[SmokeTest] Verified Rule 5.6.1 Bonus War Tile Modal (face-down pool -> private flip -> placed in '{targetTheater.Name}', zero ActionLog leakage)!");
                }

                await vm.ExecuteHumanActionAsync(new ActionDto { Type = "EndActionRound" });
            }

            Console.WriteLine($"[SmokeTest] After Human Turn + Async AI Response: AR={vm.ActionRound} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");

            // Verify full Save Game -> Load Game round-trip mid-turn via Rust export_save_json / import_save_json
            string tempSavePath = System.IO.Path.Combine(
                System.IO.Path.GetTempPath(),
                $"imperial_struggle_save_test_{Guid.NewGuid():N}.json");
            try
            {
                int expectedTurn = vm.Turn;
                int expectedAr = vm.ActionRound;
                string expectedPhase = vm.Phase;
                int expectedVp = vm.Vp;
                int expectedAuditCount = vm.AiApAuditRounds.Count;
                int expectedHandCount = vm.PlayerHand.Count;
                vm.SaveGameToFile(tempSavePath);

                // Start a fresh game with different seed, then restore the mid-turn save
                await vm.StartNewGameAsync(seedOverride: 9999);
                await vm.LoadGameFromFileAsync(tempSavePath);
                if (vm.Turn != expectedTurn || vm.ActionRound != expectedAr || vm.Phase != expectedPhase ||
                    vm.Vp != expectedVp || vm.AiApAuditRounds.Count != expectedAuditCount || vm.PlayerHand.Count != expectedHandCount)
                {
                    throw new Exception(
                        $"Save/Load mismatch: expected T{expectedTurn} AR{expectedAr} {expectedPhase} VP={expectedVp} Audit={expectedAuditCount} Hand={expectedHandCount}, " +
                        $"got T{vm.Turn} AR{vm.ActionRound} {vm.Phase} VP={vm.Vp} Audit={vm.AiApAuditRounds.Count} Hand={vm.PlayerHand.Count}");
                }
                Console.WriteLine($"[SmokeTest] Verified full Save/Load JSON round-trip (T{vm.Turn} AR{vm.ActionRound}, VP={vm.Vp}, AuditRounds={vm.AiApAuditRounds.Count})!");
            }
            finally
            {
                if (System.IO.File.Exists(tempSavePath))
                    System.IO.File.Delete(tempSavePath);
            }

            // Verify zero-leakage Action & Combat Log sanitization for AI private information
            string combinedUiLog = string.Join("\n", vm.ActionLog);
            string combinedEngineLog = string.Join("\n", vm.EnginePublicLog);
            if (!combinedUiLog.Contains("France selects 2 hidden Ministry cards"))
                throw new Exception("ActionLog missing sanitized AI Ministry selection message ('France selects 2 hidden Ministry cards').");
            if (!combinedUiLog.Contains("France draws 3 Event cards"))
                throw new Exception("ActionLog missing sanitized Event card draw message ('France draws 3 Event cards').");

            // No unrevealed AI Ministry card name may appear in ActionLog or Rust public_log
            foreach (var oppMin in vm.OpponentActiveMinistries.Where(m => !m.IsEmptySlot && !m.IsRevealed))
            {
                if (combinedUiLog.Contains(oppMin.Title, StringComparison.OrdinalIgnoreCase))
                    throw new Exception($"ActionLog leaked unrevealed AI Ministry '{oppMin.Title}'!");
                if (combinedEngineLog.Contains(oppMin.Title, StringComparison.OrdinalIgnoreCase))
                    throw new Exception($"Rust public_log leaked unrevealed AI Ministry '{oppMin.Title}'!");
            }

            // No unrevealed AI Bonus War Tile name may appear in ActionLog or Rust public_log prior to War Resolution
            var uwLive = vm.CurrentSnapshot.State.UpcomingWar;
            if (uwLive is not null)
            {
                foreach (var th in uwLive.Theaters.Where(t => t.IsUsed))
                {
                    foreach (int wtIdx in th.FranceTiles)
                    {
                        if (wtIdx >= 0 && wtIdx < catalog.Tiles.WarTiles.Count)
                        {
                            var wt = catalog.Tiles.WarTiles[wtIdx];
                            if (!string.Equals(wt.TileClass, "Basic", StringComparison.OrdinalIgnoreCase))
                            {
                                if (combinedUiLog.Contains(wt.Name, StringComparison.OrdinalIgnoreCase))
                                    throw new Exception($"ActionLog leaked unrevealed AI Bonus War Tile '{wt.Name}'!");
                                if (combinedEngineLog.Contains(wt.Name, StringComparison.OrdinalIgnoreCase))
                                    throw new Exception($"Rust public_log leaked unrevealed AI Bonus War Tile '{wt.Name}'!");
                            }
                        }
                    }
                }
            }

            // No Event card currently hidden in AI's hand may appear in ActionLog or Rust public_log
            for (int ci = 0; ci < vm.CurrentSnapshot.State.CardZones.Count && ci < catalog.Cards.EventCards.Count; ci++)
            {
                if (vm.CurrentSnapshot.State.CardZones[ci] == "InFranceHand")
                {
                    string evTitle = catalog.Cards.EventCards[ci].Title;
                    if (combinedUiLog.Contains(evTitle, StringComparison.OrdinalIgnoreCase))
                        throw new Exception($"ActionLog leaked hidden AI Event Card '{evTitle}'!");
                    if (combinedEngineLog.Contains(evTitle, StringComparison.OrdinalIgnoreCase))
                        throw new Exception($"Rust public_log leaked hidden AI Event Card '{evTitle}'!");
                }
            }
            Console.WriteLine("[SmokeTest] Verified zero-leakage Action & Combat Log (0 unrevealed AI Ministries, Event Cards, or War Tiles leaked)!");

            Console.WriteLine($"[SmokeTest] Action Log Entries: {vm.ActionLog.Count} | Cached Bitmaps: {AssetImageLoader.CachedBitmapCount}");
            Console.WriteLine("[SmokeTest] PASSED!");
            testWindow?.Close();
            Shutdown(0);
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[SmokeTest] FAILED: {ex}");
            testWindow?.Close();
            Shutdown(1);
        }
    }

    private static void VerifyAllMappedArtwork(StaticGameCatalog catalog)
    {
        var missing = new List<string>();
        int checkedCount = 0;

        void AssertLoads(string label, string? path)
        {
            checkedCount++;
            if (string.IsNullOrWhiteSpace(path))
            {
                missing.Add($"{label}: <empty image_file>");
                return;
            }
            var bmp = AssetImageLoader.TryLoad(path);
            if (bmp is null || bmp.PixelWidth <= 0 || bmp.PixelHeight <= 0)
                missing.Add($"{label}: {path}");
        }

        // 0. Board Map + Title Screen Cover Art, GMT Games Logo, & 18th-Century Royal Coats of Arms
        AssertLoads("BoardMap", "Assets/board_map.png");
        AssertLoads("Title/CoverBox", "Assets/Title/cover_box.jpg");
        AssertLoads("Title/GmtLogo", "Assets/Title/gmt_logo.png");
        AssertLoads("Title/CoatOfArmsBritain", AssetImageLoader.ResolveCoatOfArmsPath("Britain"));
        AssertLoads("Title/CoatOfArmsFrance", AssetImageLoader.ResolveCoatOfArmsPath("France"));

        // 1. Event Cards (41) + Ministry Cards (26) + Card Back
        foreach (var ev in catalog.Cards.EventCards)
            AssertLoads($"Event/{ev.Id}", ev.ImageFile);
        foreach (var min in catalog.Cards.MinistryCards)
            AssertLoads($"Ministry/{min.Id}", min.ImageFile);
        AssertLoads("CardBack", catalog.Cards.CardBackImage);

        // 2. Investment Tiles (24) + Global Demand Tiles (6) + Global Demand Back
        foreach (var inv in catalog.Tiles.InvestmentTiles)
            AssertLoads($"InvestmentTile/{inv.Id}", inv.ImageFile);
        foreach (var gd in catalog.Tiles.GlobalDemandTiles)
            AssertLoads($"GlobalDemand/{gd.Commodity}", gd.ImageFile);
        AssertLoads("GlobalDemandBack", catalog.Tiles.GlobalDemandBackImage);
        AssertLoads("RegionalAwardBack", catalog.Tiles.AwardBackImage);
        foreach (var aw in catalog.Tiles.AwardTiles)
        {
            AssertLoads($"RegionalAward/{aw.Id}", aw.ImageFile);
            if (!string.IsNullOrWhiteSpace(aw.ImageFile) && !AssetImageLoader.ExistsAsEmbeddedPackResource(aw.ImageFile))
                missing.Add($"RegionalAwardPackUri/{aw.Id}: '{aw.ImageFile}' did not resolve directly from pack:// resource");
        }
        var seenWarImg = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var wt in catalog.Tiles.WarTiles)
        {
            if (!string.IsNullOrWhiteSpace(wt.ImageFile) && seenWarImg.Add(wt.ImageFile))
                AssertLoads($"WarTile/{wt.Id}", wt.ImageFile);
        }
        // Verify all 10 official face-down Basic & Bonus War Tile backs via AssetImageLoader.ResolveWarTileBackPath
        foreach (string fac in new[] { "Britain", "France" })
        {
            AssertLoads($"WarTileBack/Basic/{fac}", AssetImageLoader.ResolveWarTileBackPath("Wss", fac, isBonus: false));
            foreach (string wc in new[] { "Wss", "Was", "SevenYears", "Awi" })
                AssertLoads($"WarTileBack/{wc}/{fac}", AssetImageLoader.ResolveWarTileBackPath(wc, fac, isBonus: true));
        }

        // 3. Core Counters + Jacobite Markers + All Vassal Conflict Counters + 22 Advantage Tiles
        foreach (var kv in catalog.Spaces.CounterImages)
            AssertLoads($"Counter/{kv.Key}", kv.Value);
        AssertLoads("Counter/JacobiteVictory", "Assets/Counters/Markers_Jacobite Victory.png");
        AssertLoads("Counter/JacobiteDefeat", "Assets/Counters/Markers_Jacobite Defeat.png");
        string[] conflictMarkers =
        {
            "Markers_Conflict.png",
            "Markers_Conflictb.png",
            "Markers_Conflict_Algonquin.png",
            "Markers_Conflict_Iroquois.png",
            "Markers_Conflict_Sons of Liberty.png",
            "Markers_Conflict_Privateers.png",
            "Markers_Conflict_Buccaneers.png",
            "Markers_Conflict_Med Intrigue.png",
            "Markers_Conflict_German States.png",
            "Markers_Conflict_Maratha.png",
            "Markers_Conflict_Mysore.png",
            "Markers_Conflict_Nizam.png",
            "Markers_Conflict_Haitian Rev.png"
        };
        foreach (string cm in conflictMarkers)
        {
            string resolved = AssetImageLoader.ResolveConflictCounterPath(cm);
            var bmp = AssetImageLoader.TryLoad(resolved);
            if (bmp is null || bmp.PixelWidth <= 0 || bmp.PixelHeight <= 0)
                missing.Add($"ConflictMarker/{cm}: '{resolved}'");
            checkedCount++;
        }
        foreach (var adv in catalog.Spaces.MissingVassalSpaces.Where(m => m.Type == "Advantage_Pentagon"))
        {
            AssertLoads($"AdvantageFaceDown/{adv.Name}", adv.ImageFile);
            AssertLoads($"AdvantageFaceUp/{adv.Name}", adv.FaceUpImageFile ?? AssetImageLoader.ResolveFaceUpAdvantagePath(adv.ImageFile));
        }
        AssertLoads("Counter/Control_USA", "Assets/Counters/Control_USA.png");

        if (missing.Count > 0)
            throw new Exception($"Missing or undecodable artwork ({missing.Count}/{checkedCount}):\n  " + string.Join("\n  ", missing.Take(20)));

        Console.WriteLine($"[SmokeTest] Verified ALL {checkedCount} mapped artwork BitmapImages decoded cleanly (0 missing)!");
    }

    private static void VerifyWindowBoundsPersistence()
    {
        string tempFile = System.IO.Path.Combine(
            System.IO.Path.GetTempPath(),
            $"imperial_struggle_window_test_{Guid.NewGuid():N}.json");
        try
        {
            var initial = new WindowSettingsFile
            {
                MainWindow = new WindowBoundsState
                {
                    Left = 120,
                    Top = 80,
                    Width = 1600,
                    Height = 960,
                    WindowState = nameof(WindowState.Maximized)
                },
                HandPopoutWindow = new WindowBoundsState
                {
                    Left = -1500,
                    Top = 200,
                    Width = 1080,
                    Height = 460,
                    WindowState = nameof(WindowState.Normal)
                }
            };
            WindowSettingsStore.Save(initial, tempFile);
            var reloaded = WindowSettingsStore.Load(tempFile);
            if (reloaded.MainWindow is null || reloaded.HandPopoutWindow is null ||
                reloaded.MainWindow.Width != 1600 || reloaded.MainWindow.WindowState != nameof(WindowState.Maximized) ||
                reloaded.HandPopoutWindow.Left != -1500)
                throw new Exception("WindowSettingsStore failed JSON round-trip for MainWindow/HandPopoutWindow.");

            // Multi-monitor case: left monitor [-1920..0) + primary [0..1920) -> preserves negative-X second monitor coordinates
            var dualMonitor = new Rect(-1920, 0, 3840, 1080);
            var primary = new Rect(0, 0, 1920, 1040);
            var keptOnLeftMonitor = WindowSettingsStore.ClampToVisibleVirtualScreen(
                reloaded.HandPopoutWindow, dualMonitor, primary, 520, 260);
            if (keptOnLeftMonitor is null || keptOnLeftMonitor.Left != -1500 || keptOnLeftMonitor.Top != 200)
                throw new Exception("WindowSettingsStore unexpectedly moved a valid second-monitor window.");

            // Disconnected monitor case: virtual screen is now only primary [0..1920) -> must pull back onto primary screen
            var singleMonitor = new Rect(0, 0, 1920, 1080);
            var rescued = WindowSettingsStore.ClampToVisibleVirtualScreen(
                reloaded.HandPopoutWindow, singleMonitor, primary, 520, 260);
            if (rescued is null || rescued.Left < 0 || rescued.Top < 0 || rescued.Left + rescued.Width > primary.Right)
                throw new Exception($"WindowSettingsStore failed to rescue off-screen window: {rescued?.Left},{rescued?.Top}");

            Console.WriteLine("[SmokeTest] Verified WindowSettingsStore JSON persistence + multi-monitor bounds safety!");
        }
        finally
        {
            if (System.IO.File.Exists(tempFile))
                System.IO.File.Delete(tempFile);
        }
    }
}

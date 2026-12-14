using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using ImperialStruggle.UI.Helpers;
using ImperialStruggle.UI.Models;
using ImperialStruggle.UI.ViewModels;

namespace ImperialStruggle.UI;

internal sealed class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Contains("--smoke-test"))
        {
            return RunEndToEndSmokeTest().GetAwaiter().GetResult();
        }

        BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
        return 0;
    }

    public static AppBuilder BuildAvaloniaApp()
        => AppBuilder.Configure<App>()
            .UsePlatformDetect()
            .WithInterFont()
            .LogToTrace();

    /// <summary>
    /// End-to-end automated verification:
    /// 1. Initializes Avalonia platform/Skia imaging (headless) and verifies every mapped Event Card,
    ///    Ministry Card, Investment Tile, Global Demand Tile, Advantage Tile, and Counter image loads cleanly.
    /// 2. Initializes MainWindowViewModel + RustEngineBridge, verifies 199 board hitboxes and bound Bitmaps,
    ///    executes a human player turn (Ministry + Tile + Event/AP), and triggers the async Rust IS-MCTS AI.
    /// </summary>
    private static async Task<int> RunEndToEndSmokeTest()
    {
        try
        {
            // Initialize Avalonia's AssetLoader + Skia Bitmap decoder without opening a desktop window.
            // Clear the UI SynchronizationContext afterward because we are not running a Dispatcher message loop.
            BuildAvaloniaApp().SetupWithoutStarting();
            SynchronizationContext.SetSynchronizationContext(null);

            var dataDir = MainWindowViewModel.ResolveDataDir();
            var catalog = StaticGameCatalog.Load(dataDir);
            VerifyAllMappedArtwork(catalog);

            using var vm = new MainWindowViewModel(dataDir);
            vm.SelectedHumanFaction = "Britain";
            vm.SelectedDifficulty = "Easy";

            if (vm.BoardSpaces.Count != 199)
                throw new Exception($"Expected 199 board hitboxes (172 + Navy + 22 Adv + 4 Award), got {vm.BoardSpaces.Count}");

            if (!vm.HasCardBackImage)
                throw new Exception("MainWindowViewModel.CardBackImage failed to load.");

            await vm.StartNewGameAsync(seedOverride: 2026);
            Console.WriteLine($"[SmokeTest] Started: Turn={vm.Turn} Era={vm.Era} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");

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
            if (loadedTileArt != vm.AvailableTiles.Count)
                throw new Exception($"Investment tile artwork mismatch: {loadedTileArt}/{vm.AvailableTiles.Count}");
            if (loadedGdArt != vm.ActiveGlobalDemandTiles.Count || loadedGdArt == 0)
                throw new Exception($"Global Demand tile artwork mismatch: {loadedGdArt}/{vm.ActiveGlobalDemandTiles.Count}");
            if (loadedFlagArt == 0)
                throw new Exception("No board space ControlFlagImage bitmaps loaded.");
            if (loadedAdvArt != 22)
                throw new Exception($"Expected 22 Advantage pentagon bitmaps, got {loadedAdvArt}");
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

            // Human (Britain) selects 2 Ministry cards (France AI already selected its 2 automatically!)
            int safety = 0;
            while (vm.Phase == "MinistrySelection" && vm.ActivePlayer == "Britain" && safety++ < 4)
            {
                var min = vm.SelectableMinistries.FirstOrDefault()
                    ?? throw new Exception("No selectable Ministry cards for human player.");
                if (!min.HasCardImage)
                    throw new Exception($"Selectable ministry {min.Id} missing CardImage.");
                await vm.ExecuteHumanActionAsync(new ActionDto { Type = "SelectMinistry", MinistryIdx = min.Index });
            }
            Console.WriteLine($"[SmokeTest] After Ministry Selection + AI AR1: AR={vm.ActionRound} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");

            // Execute one full human Action Round (Draft tile -> Skip or Play Event -> Spend 1 AP -> End AR -> triggers AI AR!)
            if (vm.Phase == "ActionRoundSelectTile" && vm.ActivePlayer == "Britain")
            {
                var tile = vm.AvailableTiles.FirstOrDefault(t => t.IsAvailable)
                    ?? throw new Exception("No draftable Investment Tile available.");
                await vm.ExecuteHumanActionAsync(new ActionDto { Type = "DraftInvestmentTile", TileIdx = tile.TileIndex });
                Console.WriteLine($"[SmokeTest] Human drafted {tile.Name} -> AP: DIP={vm.DipAp} ECO={vm.EconAp} MIL={vm.MilAp}");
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
                var legalSpace = vm.BoardSpaces.FirstOrDefault(s => s.IsLegalTarget && s.SpaceIndex.HasValue);
                if (legalSpace is not null)
                {
                    legalSpace.ClickCommand?.Execute(null);
                    await Task.Delay(50);
                }
                await vm.ExecuteHumanActionAsync(new ActionDto { Type = "EndActionRound" });
            }

            Console.WriteLine($"[SmokeTest] After Human Turn + Async AI Response: AR={vm.ActionRound} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");
            Console.WriteLine($"[SmokeTest] Action Log Entries: {vm.ActionLog.Count} | Cached Bitmaps: {AssetImageLoader.CachedBitmapCount}");
            Console.WriteLine("[SmokeTest] PASSED!");
            return 0;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[SmokeTest] FAILED: {ex}");
            return 1;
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
            if (bmp is null || bmp.PixelSize.Width <= 0 || bmp.PixelSize.Height <= 0)
                missing.Add($"{label}: {path}");
        }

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

        // 3. Core Counters + 22 Advantage Tiles (Active + Exhausted)
        foreach (var kv in catalog.Spaces.CounterImages)
            AssertLoads($"Counter/{kv.Key}", kv.Value);
        foreach (var adv in catalog.Spaces.MissingVassalSpaces.Where(m => m.Type == "Advantage_Pentagon"))
        {
            AssertLoads($"AdvantageActive/{adv.Name}", adv.ImageFile);
            AssertLoads($"AdvantageExhausted/{adv.Name}", adv.ExhaustedImageFile);
        }

        if (missing.Count > 0)
            throw new Exception($"Missing or undecodable artwork ({missing.Count}/{checkedCount}):\n  " + string.Join("\n  ", missing.Take(20)));

        Console.WriteLine($"[SmokeTest] Verified ALL {checkedCount} mapped artwork bitmaps decoded cleanly (0 missing)!");
    }
}

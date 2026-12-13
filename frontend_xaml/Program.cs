using System;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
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
    /// End-to-end automated verification: initializes MainWindowViewModel + RustEngineBridge,
    /// verifies 199 board hitboxes, executes a human player turn (Ministry + Tile + Event/AP),
    /// triggers the real async Rust IS-MCTS AI response, and verifies zero errors.
    /// </summary>
    private static async Task<int> RunEndToEndSmokeTest()
    {
        try
        {
            using var vm = new MainWindowViewModel();
            vm.SelectedHumanFaction = "Britain";
            vm.SelectedDifficulty = "Easy";

            if (vm.BoardSpaces.Count != 199)
                throw new Exception($"Expected 199 board hitboxes (172 + Navy + 22 Adv + 4 Award), got {vm.BoardSpaces.Count}");

            await vm.StartNewGameAsync(seedOverride: 2026);
            Console.WriteLine($"[SmokeTest] Started: Turn={vm.Turn} Era={vm.Era} Phase={vm.Phase} Active={vm.ActivePlayer} VP={vm.Vp}");

            // Human (Britain) selects 2 Ministry cards (France AI already selected its 2 automatically!)
            int safety = 0;
            while (vm.Phase == "MinistrySelection" && vm.ActivePlayer == "Britain" && safety++ < 4)
            {
                var min = vm.SelectableMinistries.FirstOrDefault()
                    ?? throw new Exception("No selectable Ministry cards for human player.");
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
            Console.WriteLine($"[SmokeTest] Action Log Entries: {vm.ActionLog.Count} | Latest: {vm.ActionLog.FirstOrDefault()}");
            Console.WriteLine("[SmokeTest] PASSED!");
            return 0;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[SmokeTest] FAILED: {ex}");
            return 1;
        }
    }
}

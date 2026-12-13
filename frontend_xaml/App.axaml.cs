using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using ImperialStruggle.UI.ViewModels;
using ImperialStruggle.UI.Views;

namespace ImperialStruggle.UI;

public partial class App : Application
{
    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            var vm = new MainWindowViewModel();
            var win = new MainWindow { DataContext = vm };
            desktop.MainWindow = win;
            desktop.Exit += (_, _) => vm.Dispose();
            _ = vm.StartNewGameAsync();
        }
        base.OnFrameworkInitializationCompleted();
    }
}

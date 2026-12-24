using System.Windows;
using System.Windows.Input;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

public partial class TitleSplashWindow : Window
{
    public TitleSplashWindow()
    {
        InitializeComponent();
        MouseLeftButtonDown += OnWindowMouseLeftButtonDown;
        KeyDown += OnWindowKeyDown;
    }

    private void OnWindowMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Left && e.ButtonState == MouseButtonState.Pressed)
        {
            try
            {
                DragMove();
            }
            catch
            {
                // Ignore transient DragMove failures if mouse button was released during transition.
            }
        }
    }

    private void OnWindowKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key != Key.Escape || DataContext is not TitleSplashViewModel vm)
            return;

        if (vm.IsNewGameSetupVisible && vm.CancelNewGameSetupCommand.CanExecute(null))
        {
            vm.CancelNewGameSetupCommand.Execute(null);
            e.Handled = true;
        }
        else if (vm.HasActiveSession && vm.ReturnToGameCommand.CanExecute(null))
        {
            vm.ReturnToGameCommand.Execute(null);
            e.Handled = true;
        }
    }
}

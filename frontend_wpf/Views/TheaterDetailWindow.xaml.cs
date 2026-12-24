using System.Windows;
using System.Windows.Input;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

public partial class TheaterDetailWindow : Window
{
    public TheaterDetailWindow()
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
        if (e.Key == Key.Escape && DataContext is MainWindowViewModel vm)
        {
            vm.CloseTheaterDetailCommand.Execute(null);
            e.Handled = true;
        }
    }
}

using System;
using System.ComponentModel;
using System.Windows;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

public partial class MainWindow : Window
{
    private MainWindowViewModel? _boundViewModel;
    private HandPopoutWindow? _handPopoutWindow;
    private bool _isClosingPopoutProgrammatically;

    public MainWindow()
    {
        InitializeComponent();
        DataContextChanged += OnMainWindowDataContextChanged;
        Closed += OnMainWindowClosed;
    }

    private void OnMainWindowDataContextChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_boundViewModel is not null)
            _boundViewModel.PropertyChanged -= OnViewModelPropertyChanged;

        _boundViewModel = e.NewValue as MainWindowViewModel;
        if (_boundViewModel is not null)
        {
            _boundViewModel.PropertyChanged += OnViewModelPropertyChanged;
            if (!DesignerProperties.GetIsInDesignMode(this))
                SyncHandPopoutWindow(_boundViewModel.IsHandPoppedOut);
        }
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainWindowViewModel.IsHandPoppedOut) &&
            _boundViewModel is not null &&
            !DesignerProperties.GetIsInDesignMode(this))
        {
            Dispatcher.BeginInvoke(() => SyncHandPopoutWindow(_boundViewModel.IsHandPoppedOut));
        }
    }

    private void SyncHandPopoutWindow(bool shouldPopOut)
    {
        if (shouldPopOut)
        {
            if (_handPopoutWindow is not null)
            {
                _handPopoutWindow.Activate();
                return;
            }

            if (_boundViewModel is null)
                return;

            var popout = new HandPopoutWindow
            {
                DataContext = _boundViewModel
            };

            if (IsLoaded && IsVisible)
                popout.Owner = this;

            // Keep test/offscreen smoke-test windows offscreen if MainWindow is intentionally offscreen
            if (Left <= -10000 || Top <= -10000)
            {
                popout.ShowInTaskbar = false;
                popout.WindowStartupLocation = WindowStartupLocation.Manual;
                popout.Left = -32000;
                popout.Top = -32000;
            }

            popout.Closed += OnHandPopoutWindowClosed;
            _handPopoutWindow = popout;
            popout.Show();
        }
        else if (_handPopoutWindow is not null)
        {
            _isClosingPopoutProgrammatically = true;
            try
            {
                _handPopoutWindow.Close();
            }
            finally
            {
                _handPopoutWindow = null;
                _isClosingPopoutProgrammatically = false;
            }
        }
    }

    private void OnHandPopoutWindowClosed(object? sender, EventArgs e)
    {
        if (_handPopoutWindow is not null)
        {
            _handPopoutWindow.Closed -= OnHandPopoutWindowClosed;
            _handPopoutWindow = null;
        }

        if (!_isClosingPopoutProgrammatically && _boundViewModel is not null && _boundViewModel.IsHandPoppedOut)
        {
            _boundViewModel.IsHandPoppedOut = false;
        }
    }

    private void OnMainWindowClosed(object? sender, EventArgs e)
    {
        if (_boundViewModel is not null)
            _boundViewModel.PropertyChanged -= OnViewModelPropertyChanged;

        if (_handPopoutWindow is not null)
        {
            _isClosingPopoutProgrammatically = true;
            try
            {
                _handPopoutWindow.Close();
            }
            finally
            {
                _handPopoutWindow = null;
                _isClosingPopoutProgrammatically = false;
            }
        }
    }
}

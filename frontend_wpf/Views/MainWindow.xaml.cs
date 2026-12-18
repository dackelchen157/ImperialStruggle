using System;
using System.ComponentModel;
using System.Windows;
using ImperialStruggle.WPF.Helpers;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

public partial class MainWindow : Window
{
    private MainWindowViewModel? _boundViewModel;
    private HandPopoutWindow? _handPopoutWindow;
    private bool _isClosingPopoutProgrammatically;
    private AiApAuditWindow? _aiApAuditWindow;
    private bool _isClosingAuditProgrammatically;

    /// <summary>
    /// Disabled for off-screen automated smoke tests so test runs never overwrite user settings.
    /// </summary>
    internal bool PersistWindowBounds { get; set; } = true;

    public MainWindow()
    {
        InitializeComponent();
        DataContextChanged += OnMainWindowDataContextChanged;
        Closed += OnMainWindowClosed;
    }

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);

        if (!DesignerProperties.GetIsInDesignMode(this) && PersistWindowBounds)
            WindowSettingsStore.RestoreMainWindow(this);
    }

    protected override void OnClosing(CancelEventArgs e)
    {
        base.OnClosing(e);

        if (!e.Cancel && !DesignerProperties.GetIsInDesignMode(this) && PersistWindowBounds)
            WindowSettingsStore.SaveMainWindow(this);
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
            {
                SyncHandPopoutWindow(_boundViewModel.IsHandPoppedOut);
                SyncAiApAuditWindow(_boundViewModel.IsAiApAuditOpen);
            }
        }
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (_boundViewModel is null || DesignerProperties.GetIsInDesignMode(this))
            return;

        if (e.PropertyName == nameof(MainWindowViewModel.IsHandPoppedOut))
        {
            Dispatcher.BeginInvoke(() => SyncHandPopoutWindow(_boundViewModel.IsHandPoppedOut));
        }
        else if (e.PropertyName == nameof(MainWindowViewModel.IsAiApAuditOpen))
        {
            Dispatcher.BeginInvoke(() => SyncAiApAuditWindow(_boundViewModel.IsAiApAuditOpen));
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
            if (!PersistWindowBounds || Left <= -10000 || Top <= -10000)
            {
                popout.PersistWindowBounds = false;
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

    private void SyncAiApAuditWindow(bool shouldOpen)
    {
        if (shouldOpen)
        {
            if (_aiApAuditWindow is not null)
            {
                _aiApAuditWindow.Activate();
                return;
            }

            if (_boundViewModel is null)
                return;

            var auditWin = new AiApAuditWindow
            {
                DataContext = _boundViewModel
            };

            if (IsLoaded && IsVisible)
                auditWin.Owner = this;

            if (!PersistWindowBounds || Left <= -10000 || Top <= -10000)
            {
                auditWin.ShowInTaskbar = false;
                auditWin.WindowStartupLocation = WindowStartupLocation.Manual;
                auditWin.Left = -32000;
                auditWin.Top = -32000;
            }

            auditWin.Closed += OnAiApAuditWindowClosed;
            _aiApAuditWindow = auditWin;
            auditWin.Show();
        }
        else if (_aiApAuditWindow is not null)
        {
            _isClosingAuditProgrammatically = true;
            try
            {
                _aiApAuditWindow.Close();
            }
            finally
            {
                _aiApAuditWindow = null;
                _isClosingAuditProgrammatically = false;
            }
        }
    }

    private void OnAiApAuditWindowClosed(object? sender, EventArgs e)
    {
        if (_aiApAuditWindow is not null)
        {
            _aiApAuditWindow.Closed -= OnAiApAuditWindowClosed;
            _aiApAuditWindow = null;
        }

        if (!_isClosingAuditProgrammatically && _boundViewModel is not null && _boundViewModel.IsAiApAuditOpen)
        {
            _boundViewModel.IsAiApAuditOpen = false;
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

        if (_aiApAuditWindow is not null)
        {
            _isClosingAuditProgrammatically = true;
            try
            {
                _aiApAuditWindow.Close();
            }
            finally
            {
                _aiApAuditWindow = null;
                _isClosingAuditProgrammatically = false;
            }
        }
    }
}

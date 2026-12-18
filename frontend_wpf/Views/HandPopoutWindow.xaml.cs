using System;
using System.ComponentModel;
using System.Windows;
using ImperialStruggle.WPF.Helpers;

namespace ImperialStruggle.WPF.Views;

public partial class HandPopoutWindow : Window
{
    /// <summary>
    /// Disabled for off-screen automated smoke tests so test runs never overwrite user settings.
    /// </summary>
    internal bool PersistWindowBounds { get; set; } = true;

    public HandPopoutWindow()
    {
        InitializeComponent();
    }

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);

        if (!DesignerProperties.GetIsInDesignMode(this) && PersistWindowBounds)
            WindowSettingsStore.RestoreHandPopoutWindow(this);
    }

    protected override void OnClosing(CancelEventArgs e)
    {
        base.OnClosing(e);

        if (!e.Cancel && !DesignerProperties.GetIsInDesignMode(this) && PersistWindowBounds)
            WindowSettingsStore.SaveHandPopoutWindow(this);
    }
}

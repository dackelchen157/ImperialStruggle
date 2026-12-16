using System;
using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

/// <summary>
/// Event Hand tray supporting both a docked horizontal collapsible flyout drawer (retracting
/// cleanly toward the Left Sidebar behind a 20px vector-triangle toggle strip) and a detached
/// floating window (<see cref="HandPopoutWindow"/>) when <see cref="IsInPopoutWindow"/> is true.
/// </summary>
public partial class PlayerHandView : UserControl
{
    public static readonly DependencyProperty IsInPopoutWindowProperty =
        DependencyProperty.Register(
            nameof(IsInPopoutWindow),
            typeof(bool),
            typeof(PlayerHandView),
            new PropertyMetadata(false, OnIsInPopoutWindowChanged));

    public bool IsInPopoutWindow
    {
        get => (bool)GetValue(IsInPopoutWindowProperty);
        set => SetValue(IsInPopoutWindowProperty, value);
    }

    private MainWindowViewModel? _boundViewModel;

    public PlayerHandView()
    {
        InitializeComponent();
        DataContextChanged += OnHandViewDataContextChanged;
        Unloaded += OnHandViewUnloaded;
        Loaded += (_, _) => ApplyDrawerState(animate: false);
    }

    private static void OnIsInPopoutWindowChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is PlayerHandView view)
            view.ApplyDrawerState(animate: false);
    }

    private void OnHandViewDataContextChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_boundViewModel is not null)
            _boundViewModel.PropertyChanged -= OnViewModelPropertyChanged;

        _boundViewModel = e.NewValue as MainWindowViewModel;
        if (_boundViewModel is not null)
            _boundViewModel.PropertyChanged += OnViewModelPropertyChanged;

        ApplyDrawerState(animate: false);
    }

    private void OnHandViewUnloaded(object sender, RoutedEventArgs e)
    {
        if (_boundViewModel is not null)
            _boundViewModel.PropertyChanged -= OnViewModelPropertyChanged;
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainWindowViewModel.IsHandDrawerOpen))
        {
            Dispatcher.BeginInvoke(() => ApplyDrawerState(animate: true));
        }
    }

    private void ApplyDrawerState(bool animate)
    {
        if (IsInPopoutWindow)
        {
            ToggleStripButton.Visibility = Visibility.Collapsed;
            DrawerContentHost.Visibility = Visibility.Visible;
            DrawerContentHost.Opacity = 1.0;
            DrawerSlideTransform.BeginAnimation(TranslateTransform.XProperty, null);
            DrawerSlideTransform.X = 0;
            DrawerClipContainer.Clip = null;
            return;
        }

        ToggleStripButton.Visibility = Visibility.Visible;
        bool isOpen = _boundViewModel?.IsHandDrawerOpen ?? true;

        // Design mode or initial layout: snap cleanly without animation
        if (!animate || DesignerProperties.GetIsInDesignMode(this) || !IsLoaded)
        {
            ToggleTriangleRotate.BeginAnimation(RotateTransform.AngleProperty, null);
            ToggleTriangleRotate.Angle = isOpen ? 0.0 : 180.0;

            DrawerSlideTransform.BeginAnimation(TranslateTransform.XProperty, null);
            DrawerContentHost.BeginAnimation(OpacityProperty, null);

            if (isOpen)
            {
                DrawerContentHost.Visibility = Visibility.Visible;
                DrawerContentHost.Opacity = 1.0;
                DrawerSlideTransform.X = 0.0;
                DrawerClipContainer.Clip = null;
            }
            else
            {
                DrawerContentHost.Visibility = Visibility.Collapsed;
                DrawerContentHost.Opacity = 0.0;
                DrawerSlideTransform.X = -(DrawerClipContainer.ActualWidth > 0 ? DrawerClipContainer.ActualWidth : 800.0);
            }
            return;
        }

        double slideDist = DrawerClipContainer.ActualWidth > 10 ? DrawerClipContainer.ActualWidth : 800.0;
        double clipH = (DrawerClipContainer.ActualHeight > 10 ? DrawerClipContainer.ActualHeight : 230.0) + 400.0;
        var duration = TimeSpan.FromMilliseconds(220);
        var ease = new CubicEase { EasingMode = isOpen ? EasingMode.EaseOut : EasingMode.EaseInOut };

        // Rotate crisp vector triangle: 0° = ◀ (retract left when open), 180° = ▶ (expand right when collapsed)
        var triAnim = new DoubleAnimation(isOpen ? 0.0 : 180.0, TimeSpan.FromMilliseconds(200))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseInOut }
        };
        ToggleTriangleRotate.BeginAnimation(RotateTransform.AngleProperty, triAnim);

        // Clip strictly at the left edge (X=0) while leaving 400px unclipped headroom above for cards
        DrawerClipContainer.Clip = new RectangleGeometry(new Rect(0, -400, slideDist, clipH));

        if (isOpen)
        {
            DrawerContentHost.Visibility = Visibility.Visible;

            var slideIn = new DoubleAnimation(-slideDist, 0.0, duration) { EasingFunction = ease };
            var fadeIn = new DoubleAnimation(0.25, 1.0, TimeSpan.FromMilliseconds(180));
            slideIn.Completed += (_, _) =>
            {
                if (_boundViewModel?.IsHandDrawerOpen != false)
                {
                    DrawerSlideTransform.BeginAnimation(TranslateTransform.XProperty, null);
                    DrawerSlideTransform.X = 0.0;
                    DrawerClipContainer.Clip = null;
                }
            };
            DrawerSlideTransform.BeginAnimation(TranslateTransform.XProperty, slideIn);
            DrawerContentHost.BeginAnimation(OpacityProperty, fadeIn);
        }
        else
        {
            var slideOut = new DoubleAnimation(DrawerSlideTransform.X, -slideDist, duration) { EasingFunction = ease };
            var fadeOut = new DoubleAnimation(DrawerContentHost.Opacity, 0.0, TimeSpan.FromMilliseconds(180));
            slideOut.Completed += (_, _) =>
            {
                if (_boundViewModel?.IsHandDrawerOpen == false)
                {
                    DrawerContentHost.Visibility = Visibility.Collapsed;
                    DrawerClipContainer.Clip = null;
                }
            };
            DrawerSlideTransform.BeginAnimation(TranslateTransform.XProperty, slideOut);
            DrawerContentHost.BeginAnimation(OpacityProperty, fadeOut);
        }
    }
}

using System;
using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

/// <summary>
/// Event Hand view supporting two modes:
/// 1. Docked horizontal collapsible flyout drawer (<see cref="IsInPopoutWindow"/> = false), retracting
///    cleanly toward the Left Sidebar behind a 20px vector-triangle toggle strip with 1.75x upward hover-lift.
/// 2. Detached responsive card viewer (<see cref="IsInPopoutWindow"/> = true), centered in a proportional
///    <see cref="Viewbox"/> with smooth mouse-wheel zoom (0.6x–2.5x) inside a <see cref="ScrollViewer"/>
///    and click/double-click reset to 1.0x.
/// </summary>
public partial class PlayerHandView : UserControl
{
    public const double MinPopoutZoom = 0.60;
    public const double MaxPopoutZoom = 2.50;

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
    private double _popoutZoom = 1.0;

    public double PopoutZoom => _popoutZoom;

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

    public void SetPopoutZoom(double targetZoom)
    {
        double clamped = Math.Clamp(targetZoom, MinPopoutZoom, MaxPopoutZoom);
        if (Math.Abs(clamped - 1.0) < 0.03)
            clamped = 1.0;

        double oldZoom = _popoutZoom;
        if (Math.Abs(clamped - oldZoom) < 1e-4)
            return;

        // Preserve relative scroll viewport center while zooming
        double centerXFrac = PopoutScrollViewer.ExtentWidth > 0
            ? (PopoutScrollViewer.HorizontalOffset + PopoutScrollViewer.ViewportWidth / 2.0) / PopoutScrollViewer.ExtentWidth
            : 0.5;
        double centerYFrac = PopoutScrollViewer.ExtentHeight > 0
            ? (PopoutScrollViewer.VerticalOffset + PopoutScrollViewer.ViewportHeight / 2.0) / PopoutScrollViewer.ExtentHeight
            : 0.5;

        _popoutZoom = clamped;
        PopoutZoomTransform.ScaleX = clamped;
        PopoutZoomTransform.ScaleY = clamped;
        ZoomBadgeText.Text = $"{Math.Round(clamped * 100)}%";

        PopoutScrollViewer.UpdateLayout();
        if (PopoutScrollViewer.ScrollableWidth > 0)
        {
            double targetH = centerXFrac * PopoutScrollViewer.ExtentWidth - PopoutScrollViewer.ViewportWidth / 2.0;
            PopoutScrollViewer.ScrollToHorizontalOffset(Math.Clamp(targetH, 0, PopoutScrollViewer.ScrollableWidth));
        }
        if (PopoutScrollViewer.ScrollableHeight > 0)
        {
            double targetV = centerYFrac * PopoutScrollViewer.ExtentHeight - PopoutScrollViewer.ViewportHeight / 2.0;
            PopoutScrollViewer.ScrollToVerticalOffset(Math.Clamp(targetV, 0, PopoutScrollViewer.ScrollableHeight));
        }
    }

    public void ResetPopoutZoom()
    {
        _popoutZoom = 1.0;
        PopoutZoomTransform.ScaleX = 1.0;
        PopoutZoomTransform.ScaleY = 1.0;
        ZoomBadgeText.Text = "100%";
        PopoutScrollViewer.ScrollToHorizontalOffset(0);
        PopoutScrollViewer.ScrollToVerticalOffset(0);
    }

    private void OnPopoutPreviewMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (!IsInPopoutWindow)
            return;

        double factor = e.Delta > 0 ? 1.12 : 1.0 / 1.12;
        SetPopoutZoom(_popoutZoom * factor);
        e.Handled = true;
    }

    private void OnPopoutMouseDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (!IsInPopoutWindow)
            return;

        // Ignore double-clicks on Playable Action buttons inside cards
        if (e.OriginalSource is DependencyObject src && FindAncestor<Button>(src) is not null)
            return;

        ResetPopoutZoom();
        e.Handled = true;
    }

    private void OnResetZoomClick(object sender, RoutedEventArgs e)
    {
        ResetPopoutZoom();
    }

    private static T? FindAncestor<T>(DependencyObject? current) where T : DependencyObject
    {
        while (current is not null)
        {
            if (current is T match)
                return match;
            current = VisualTreeHelper.GetParent(current);
        }
        return null;
    }

    private void ApplyDrawerState(bool animate)
    {
        if (IsInPopoutWindow)
        {
            DockedDrawerRoot.Visibility = Visibility.Collapsed;
            PopoutViewerRoot.Visibility = Visibility.Visible;
            ToggleStripButton.Visibility = Visibility.Collapsed;
            DrawerClipContainer.Clip = null;
            return;
        }

        PopoutViewerRoot.Visibility = Visibility.Collapsed;
        DockedDrawerRoot.Visibility = Visibility.Visible;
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

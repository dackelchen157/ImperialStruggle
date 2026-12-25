using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

/// <summary>
/// Immutable snapshot of the board camera's zoom and pan transform so the AI Move Playback
/// controller can smoothly return the map to the player's prior view after an AI turn.
/// </summary>
public readonly record struct CameraSnapshot(double Scale, double TranslateX, double TranslateY);

/// <summary>
/// Pure view-layer zoom/pan camera controller for the 5100 x 3300 Imperial Struggle BoardCanvas.
/// Accounts for the visible height of the docked <see cref="PlayerHandView"/> drawer at the bottom
/// of the center column so Fit All and region quick-focus buttons frame cleanly in the unobstructed
/// upper viewport.
/// </summary>
public partial class GameBoardView : UserControl
{
    private const double BoardW = 5100.0;
    private const double BoardH = 3300.0;
    private const double MinZoom = 0.12;
    private const double MaxZoom = 2.00;
    private const double TopViewportMargin = 38.0;
    private const double BottomViewportMargin = 14.0;
    private const double SideViewportMargin = 14.0;

    private readonly ScaleTransform _boardScale = new(0.22, 0.22);
    private readonly TranslateTransform _boardTranslate = new(0, 0);
    private bool _isPanning;
    private Point _panStartViewport;
    private double _panStartTx;
    private double _panStartTy;
    private bool _hasInitialFit;
    private bool _hasUserAdjustedCamera;
    private bool _isAiCameraAnimating;

    public double CurrentScale => _boardScale.ScaleX;
    public double CurrentTranslateX => _boardTranslate.X;
    public double CurrentTranslateY => _boardTranslate.Y;
    public bool HasUserAdjustedCamera => _hasUserAdjustedCamera;

    public GameBoardView()
    {
        InitializeComponent();
        var group = new TransformGroup();
        group.Children.Add(_boardScale);
        group.Children.Add(_boardTranslate);
        BoardCanvas.RenderTransform = group;
        Loaded += OnBoardLoaded;
    }

    private void OnBoardLoaded(object sender, RoutedEventArgs e)
    {
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ApplyInitialFitIfUnadjusted());
    }

    /// <summary>
    /// Frames the entire 5100 x 3300 map in Fit All mode whenever the viewport has non-zero
    /// layout dimensions and the user has not manually zoomed/panned away.
    /// </summary>
    public void ApplyInitialFitIfUnadjusted()
    {
        if (_hasUserAdjustedCamera || _isAiCameraAnimating)
            return;
        if (ViewportHost.ActualWidth > 50 && ViewportHost.ActualHeight > 50)
        {
            _hasInitialFit = true;
            FocusBoardRect(0, 0, BoardW, BoardH);
        }
    }

    /// <summary>
    /// Queries the actual visible height of the docked <see cref="PlayerHandView"/> drawer in the
    /// same center-column container (returns 0 when the drawer is collapsed or popped out).
    /// </summary>
    public double GetBottomObstructionHeight()
    {
        if (DataContext is MainWindowViewModel vm && (!vm.IsHandDocked || !vm.IsHandDrawerOpen))
            return 0.0;

        if (VisualTreeHelper.GetParent(this) is Panel parentPanel)
        {
            foreach (UIElement child in parentPanel.Children)
            {
                if (child is PlayerHandView handView)
                {
                    if (handView.Visibility != Visibility.Visible || handView.IsInPopoutWindow)
                        return 0.0;

                    double h = handView.ActualHeight;
                    if (h <= 10.0 && !double.IsNaN(handView.Height))
                        h = handView.Height;
                    return Math.Max(0.0, h);
                }
            }
        }

        return 0.0;
    }

    private void OnViewportSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (!_hasUserAdjustedCamera && !_isAiCameraAnimating && e.NewSize.Width > 50 && e.NewSize.Height > 50)
        {
            _hasInitialFit = true;
            FocusBoardRect(0, 0, BoardW, BoardH);
        }
    }

    private void OnSpaceMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: BoardSpaceViewModel vm } && vm.ClickCommand?.CanExecute(null) == true)
        {
            vm.ClickCommand.Execute(null);
            e.Handled = true;
        }
    }

    private void OnViewportMouseWheel(object sender, MouseWheelEventArgs e)
    {
        CancelActiveCameraAnimation();
        _hasUserAdjustedCamera = true;
        double oldScale = _boardScale.ScaleX;
        double factor = e.Delta > 0 ? 1.16 : 1.0 / 1.16;
        double newScale = Math.Clamp(oldScale * factor, MinZoom, MaxZoom);
        if (Math.Abs(newScale - oldScale) < 1e-6)
            return;

        // Zoom cleanly around the cursor position
        Point cursor = e.GetPosition(ViewportHost);
        double mapX = (cursor.X - _boardTranslate.X) / oldScale;
        double mapY = (cursor.Y - _boardTranslate.Y) / oldScale;

        _boardScale.ScaleX = newScale;
        _boardScale.ScaleY = newScale;
        _boardTranslate.X = cursor.X - mapX * newScale;
        _boardTranslate.Y = cursor.Y - mapY * newScale;
        e.Handled = true;
    }

    private void OnViewportPreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Right || e.ChangedButton == MouseButton.Middle)
        {
            CancelActiveCameraAnimation();
            _hasUserAdjustedCamera = true;
            _isPanning = true;
            _panStartViewport = e.GetPosition(ViewportHost);
            _panStartTx = _boardTranslate.X;
            _panStartTy = _boardTranslate.Y;
            ViewportHost.CaptureMouse();
            e.Handled = true;
        }
    }

    private void OnViewportMouseMove(object sender, MouseEventArgs e)
    {
        if (!_isPanning)
            return;

        Point cur = e.GetPosition(ViewportHost);
        _boardTranslate.X = _panStartTx + (cur.X - _panStartViewport.X);
        _boardTranslate.Y = _panStartTy + (cur.Y - _panStartViewport.Y);
        e.Handled = true;
    }

    private void OnViewportPreviewMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (_isPanning && (e.ChangedButton == MouseButton.Right || e.ChangedButton == MouseButton.Middle))
        {
            _isPanning = false;
            ViewportHost.ReleaseMouseCapture();
            e.Handled = true;
        }
    }

    private void OnViewportLostMouseCapture(object sender, MouseEventArgs e)
    {
        _isPanning = false;
    }

    public void FocusBoardRect(double rx, double ry, double rw, double rh)
    {
        CancelActiveCameraAnimation();
        double vw = ViewportHost.ActualWidth;
        double totalVh = ViewportHost.ActualHeight;
        if (vw <= 10 || totalVh <= 10)
            return;

        double bottomObstruction = GetBottomObstructionHeight();
        double usableW = Math.Max(80.0, vw - 2.0 * SideViewportMargin);
        double usableH = Math.Max(80.0, totalVh - bottomObstruction - TopViewportMargin - BottomViewportMargin);

        double scale = Math.Clamp(Math.Min(usableW / rw, usableH / rh), MinZoom, MaxZoom);
        _boardScale.ScaleX = scale;
        _boardScale.ScaleY = scale;

        double cx = rx + rw / 2.0;
        double cy = ry + rh / 2.0;
        double viewCenterX = vw / 2.0;
        double viewCenterY = TopViewportMargin + usableH / 2.0;

        _boardTranslate.X = viewCenterX - cx * scale;
        _boardTranslate.Y = viewCenterY - cy * scale;
    }

    public CameraSnapshot CaptureCameraState()
    {
        if (!_hasUserAdjustedCamera && !_hasInitialFit && ViewportHost.ActualWidth > 50 && ViewportHost.ActualHeight > 50)
            ApplyInitialFitIfUnadjusted();
        return new(_boardScale.ScaleX, _boardTranslate.X, _boardTranslate.Y);
    }

    private void CancelActiveCameraAnimation()
    {
        double sx = _boardScale.ScaleX;
        double sy = _boardScale.ScaleY;
        double tx = _boardTranslate.X;
        double ty = _boardTranslate.Y;
        _boardScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        _boardScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        _boardTranslate.BeginAnimation(TranslateTransform.XProperty, null);
        _boardTranslate.BeginAnimation(TranslateTransform.YProperty, null);
        _boardScale.ScaleX = sx;
        _boardScale.ScaleY = sy;
        _boardTranslate.X = tx;
        _boardTranslate.Y = ty;
    }

    /// <summary>
    /// Smoothly animates the board camera to (<paramref name="targetScale"/>, <paramref name="targetTx"/>,
    /// <paramref name="targetTy"/>) using cubic ease-in-out, detaching animation clocks cleanly on completion
    /// so manual zoom/pan remains immediately responsive.
    /// </summary>
    public async Task AnimateCameraToAsync(
        double targetScale,
        double targetTx,
        double targetTy,
        TimeSpan duration,
        CancellationToken ct = default)
    {
        targetScale = Math.Clamp(targetScale, MinZoom, MaxZoom);

        if (duration <= TimeSpan.Zero || !IsLoaded || ViewportHost.ActualWidth <= 10 || ViewportHost.ActualHeight <= 10)
        {
            CancelActiveCameraAnimation();
            _boardScale.ScaleX = targetScale;
            _boardScale.ScaleY = targetScale;
            _boardTranslate.X = targetTx;
            _boardTranslate.Y = targetTy;
            return;
        }

        double startScale = _boardScale.ScaleX;
        double startTx = _boardTranslate.X;
        double startTy = _boardTranslate.Y;

        if (Math.Abs(startScale - targetScale) < 1e-4
            && Math.Abs(startTx - targetTx) < 0.5
            && Math.Abs(startTy - targetTy) < 0.5)
        {
            return;
        }

        // Set final base values first and animate From->To with FillBehavior.Stop so the camera
        // lands exactly on target with zero lingering animation lock on user mouse-wheel/drag.
        CancelActiveCameraAnimation();
        _boardScale.ScaleX = targetScale;
        _boardScale.ScaleY = targetScale;
        _boardTranslate.X = targetTx;
        _boardTranslate.Y = targetTy;

        var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
        var tcs = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

        var animSx = new DoubleAnimation(startScale, targetScale, duration) { EasingFunction = ease, FillBehavior = FillBehavior.Stop };
        var animSy = new DoubleAnimation(startScale, targetScale, duration) { EasingFunction = ease, FillBehavior = FillBehavior.Stop };
        var animTx = new DoubleAnimation(startTx, targetTx, duration) { EasingFunction = ease, FillBehavior = FillBehavior.Stop };
        var animTy = new DoubleAnimation(startTy, targetTy, duration) { EasingFunction = ease, FillBehavior = FillBehavior.Stop };

        animSx.Completed += (_, _) => tcs.TrySetResult(true);

        _isAiCameraAnimating = true;
        try
        {
            _boardScale.BeginAnimation(ScaleTransform.ScaleXProperty, animSx);
            _boardScale.BeginAnimation(ScaleTransform.ScaleYProperty, animSy);
            _boardTranslate.BeginAnimation(TranslateTransform.XProperty, animTx);
            _boardTranslate.BeginAnimation(TranslateTransform.YProperty, animTy);

            using var reg = ct.Register(() =>
            {
                Dispatcher.BeginInvoke(() =>
                {
                    _boardScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
                    _boardScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                    _boardTranslate.BeginAnimation(TranslateTransform.XProperty, null);
                    _boardTranslate.BeginAnimation(TranslateTransform.YProperty, null);
                    _boardScale.ScaleX = targetScale;
                    _boardScale.ScaleY = targetScale;
                    _boardTranslate.X = targetTx;
                    _boardTranslate.Y = targetTy;
                    tcs.TrySetResult(true);
                });
            });

            await tcs.Task;
        }
        finally
        {
            _isAiCameraAnimating = false;
        }
    }

    /// <summary>
    /// Smoothly pans and zooms (~1.45x over Fit-All, or wider if multiple spaces span a broad area)
    /// to frame <paramref name="targets"/> cleanly in the unobstructed center viewport.
    /// </summary>
    public Task AnimateFocusOnSpacesAsync(
        IReadOnlyList<BoardSpaceViewModel> targets,
        TimeSpan duration,
        CancellationToken ct = default)
    {
        double vw = ViewportHost.ActualWidth;
        double totalVh = ViewportHost.ActualHeight;
        if (targets.Count == 0 || vw <= 10 || totalVh <= 10)
            return Task.CompletedTask;

        double minX = double.MaxValue, minY = double.MaxValue;
        double maxX = double.MinValue, maxY = double.MinValue;
        foreach (var sp in targets)
        {
            minX = Math.Min(minX, sp.Left);
            minY = Math.Min(minY, sp.Top);
            maxX = Math.Max(maxX, sp.Left + Math.Max(sp.Width, 90.0));
            maxY = Math.Max(maxY, sp.Top + Math.Max(sp.Height, 90.0));
        }

        double bottomObstruction = GetBottomObstructionHeight();
        // Frame the zoomed target space in the upper ~58% above the 42%-from-bottom Narrative Banner
        // so the popping counter sits directly above the banner in the same glance with zero overlap.
        double bannerAndHandClearance = Math.Max(bottomObstruction, totalVh * 0.42 + 16.0);
        double usableW = Math.Max(120.0, vw - 2.0 * SideViewportMargin);
        double usableH = Math.Max(120.0, totalVh - bannerAndHandClearance - TopViewportMargin);

        double fitAllScale = Math.Min(usableW / BoardW, Math.Max(120.0, totalVh - bottomObstruction - TopViewportMargin - BottomViewportMargin) / BoardH);
        // Zoom cleanly to ~1.45x-1.85x of Fit-All for clear regional focus without losing geographic context
        double targetScale = Math.Clamp(Math.Max(fitAllScale * 1.45, Math.Min(0.42, fitAllScale * 1.85)), MinZoom, MaxZoom);

        // If multiple targets span wider than the zoomed viewport, ease zoom out so every target is visible
        double boxW = Math.Max(220.0, (maxX - minX) + 340.0);
        double boxH = Math.Max(220.0, (maxY - minY) + 340.0);
        double fitBoxScale = Math.Min((usableW * 0.86) / boxW, (usableH * 0.80) / boxH);
        targetScale = Math.Clamp(Math.Min(targetScale, fitBoxScale), MinZoom, MaxZoom);

        double cx = (minX + maxX) / 2.0;
        double cy = (minY + maxY) / 2.0;
        double viewCenterX = vw / 2.0;
        double viewCenterY = TopViewportMargin + usableH / 2.0;

        double targetTx = viewCenterX - cx * targetScale;
        double targetTy = viewCenterY - cy * targetScale;

        // Soft-clamp board edges so focusing near map corners doesn't pan unnecessarily into empty margin
        double scaledW = BoardW * targetScale;
        double scaledH = BoardH * targetScale;
        if (scaledW > vw)
            targetTx = Math.Clamp(targetTx, vw - scaledW - SideViewportMargin, SideViewportMargin);
        if (scaledH > (totalVh - bottomObstruction))
            targetTy = Math.Clamp(targetTy, (totalVh - bottomObstruction) - scaledH - BottomViewportMargin, TopViewportMargin);

        return AnimateCameraToAsync(targetScale, targetTx, targetTy, duration, ct);
    }

    public Task RestoreCameraStateAsync(CameraSnapshot snap, TimeSpan duration, CancellationToken ct = default) =>
        AnimateCameraToAsync(snap.Scale, snap.TranslateX, snap.TranslateY, duration, ct);

    public void FitAll()
    {
        _hasInitialFit = true;
        FocusBoardRect(0, 0, BoardW, BoardH);
    }

    private void OnFocusFitAll(object sender, RoutedEventArgs e)
    {
        _hasUserAdjustedCamera = false;
        FitAll();
    }

    private void OnFocusNorthAmerica(object sender, RoutedEventArgs e)
    {
        _hasUserAdjustedCamera = true;
        FocusBoardRect(0, 0, 2600, 1950);
    }

    private void OnFocusEurope(object sender, RoutedEventArgs e)
    {
        _hasUserAdjustedCamera = true;
        FocusBoardRect(2450, 0, 2650, 1850);
    }

    private void OnFocusCaribbean(object sender, RoutedEventArgs e)
    {
        _hasUserAdjustedCamera = true;
        FocusBoardRect(450, 1300, 2250, 2000);
    }

    private void OnFocusIndia(object sender, RoutedEventArgs e)
    {
        _hasUserAdjustedCamera = true;
        FocusBoardRect(2500, 1400, 2400, 1900);
    }
}

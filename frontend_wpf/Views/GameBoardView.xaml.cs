using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using ImperialStruggle.WPF.ViewModels;

namespace ImperialStruggle.WPF.Views;

/// <summary>
/// Pure view-layer zoom/pan camera controller for the 5100 x 3300 Imperial Struggle BoardCanvas.
/// Contains zero game logic — space clicks simply forward to <see cref="BoardSpaceViewModel.ClickCommand"/>.
/// </summary>
public partial class GameBoardView : UserControl
{
    private const double BoardW = 5100.0;
    private const double BoardH = 3300.0;
    private const double MinZoom = 0.14;
    private const double MaxZoom = 2.00;

    private readonly ScaleTransform _boardScale = new(0.22, 0.22);
    private readonly TranslateTransform _boardTranslate = new(0, 0);
    private bool _isPanning;
    private Point _panStartViewport;
    private double _panStartTx;
    private double _panStartTy;
    private bool _hasInitialFit;

    public GameBoardView()
    {
        InitializeComponent();
        var group = new TransformGroup();
        group.Children.Add(_boardScale);
        group.Children.Add(_boardTranslate);
        BoardCanvas.RenderTransform = group;
    }

    private void OnViewportSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (!_hasInitialFit && e.NewSize.Width > 50 && e.NewSize.Height > 50)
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

    private void FocusBoardRect(double rx, double ry, double rw, double rh)
    {
        double vw = ViewportHost.ActualWidth;
        double vh = ViewportHost.ActualHeight;
        if (vw <= 10 || vh <= 10)
            return;

        double scale = Math.Clamp(Math.Min(vw / rw, vh / rh) * 0.96, MinZoom, MaxZoom);
        _boardScale.ScaleX = scale;
        _boardScale.ScaleY = scale;

        double cx = rx + rw / 2.0;
        double cy = ry + rh / 2.0;
        _boardTranslate.X = vw / 2.0 - cx * scale;
        _boardTranslate.Y = vh / 2.0 - cy * scale;
    }

    private void OnFocusFitAll(object sender, RoutedEventArgs e) => FocusBoardRect(0, 0, BoardW, BoardH);
    private void OnFocusNorthAmerica(object sender, RoutedEventArgs e) => FocusBoardRect(0, 0, 2600, 1950);
    private void OnFocusEurope(object sender, RoutedEventArgs e) => FocusBoardRect(2450, 0, 2650, 1850);
    private void OnFocusCaribbean(object sender, RoutedEventArgs e) => FocusBoardRect(450, 1300, 2250, 2000);
    private void OnFocusIndia(object sender, RoutedEventArgs e) => FocusBoardRect(2500, 1400, 2400, 1900);
}

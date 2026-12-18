using System;
using System.IO;
using System.Text.Json;
using System.Windows;

namespace ImperialStruggle.WPF.Helpers;

public sealed class WindowBoundsState
{
    public double Left { get; set; }
    public double Top { get; set; }
    public double Width { get; set; }
    public double Height { get; set; }
    public string WindowState { get; set; } = nameof(System.Windows.WindowState.Normal);
}

public sealed class WindowSettingsFile
{
    public WindowBoundsState? MainWindow { get; set; }
    public WindowBoundsState? HandPopoutWindow { get; set; }
}

/// <summary>
/// Persists and restores MainWindow and HandPopoutWindow bounds across sessions in
/// %LocalAppData%\ImperialStruggle\window_settings.json with multi-monitor safety checks.
/// </summary>
public static class WindowSettingsStore
{
    private const double MinVisibleHorizontalOverlap = 120.0;
    private const double MinVisibleVerticalOverlap = 48.0;

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true
    };

    public static string DefaultSettingsFilePath =>
        Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "ImperialStruggle",
            "window_settings.json");

    public static WindowSettingsFile Load(string? filePath = null)
    {
        string path = filePath ?? DefaultSettingsFilePath;
        try
        {
            if (!File.Exists(path))
                return new WindowSettingsFile();

            string json = File.ReadAllText(path);
            return JsonSerializer.Deserialize<WindowSettingsFile>(json) ?? new WindowSettingsFile();
        }
        catch
        {
            return new WindowSettingsFile();
        }
    }

    public static void Save(WindowSettingsFile settings, string? filePath = null)
    {
        string path = filePath ?? DefaultSettingsFilePath;
        try
        {
            string? dir = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(dir))
                Directory.CreateDirectory(dir);

            string json = JsonSerializer.Serialize(settings, JsonOptions);
            File.WriteAllText(path, json);
        }
        catch
        {
            // Never interrupt window shutdown if user profile storage is unavailable.
        }
    }

    public static void SaveMainWindow(Window window, string? filePath = null)
    {
        var bounds = CaptureBounds(window);
        if (bounds is null)
            return;

        var settings = Load(filePath);
        settings.MainWindow = bounds;
        Save(settings, filePath);
    }

    public static void SaveHandPopoutWindow(Window window, string? filePath = null)
    {
        var bounds = CaptureBounds(window);
        if (bounds is null)
            return;

        var settings = Load(filePath);
        settings.HandPopoutWindow = bounds;
        Save(settings, filePath);
    }

    public static bool RestoreMainWindow(Window window, string? filePath = null)
    {
        var settings = Load(filePath);
        return ApplyBounds(window, settings.MainWindow);
    }

    public static bool RestoreHandPopoutWindow(Window window, string? filePath = null)
    {
        var settings = Load(filePath);
        return ApplyBounds(window, settings.HandPopoutWindow);
    }

    /// <summary>
    /// Captures the window's normal/restored bounds and WindowState.
    /// Uses RestoreBounds when Maximized or Minimized, and never persists Minimized.
    /// </summary>
    public static WindowBoundsState? CaptureBounds(Window window)
    {
        Rect rect;
        if (window.WindowState == WindowState.Normal)
        {
            double width = double.IsFinite(window.Width) && window.Width > 0 ? window.Width : window.ActualWidth;
            double height = double.IsFinite(window.Height) && window.Height > 0 ? window.Height : window.ActualHeight;
            rect = new Rect(window.Left, window.Top, width, height);
        }
        else
        {
            rect = window.RestoreBounds;
            if (rect.IsEmpty || !double.IsFinite(rect.Width) || rect.Width <= 0 || !double.IsFinite(rect.Height) || rect.Height <= 0)
            {
                double width = double.IsFinite(window.ActualWidth) && window.ActualWidth > 0 ? window.ActualWidth : window.Width;
                double height = double.IsFinite(window.ActualHeight) && window.ActualHeight > 0 ? window.ActualHeight : window.Height;
                rect = new Rect(window.Left, window.Top, width, height);
            }
        }

        if (!double.IsFinite(rect.Left) || !double.IsFinite(rect.Top) ||
            !double.IsFinite(rect.Width) || !double.IsFinite(rect.Height) ||
            rect.Width < 100 || rect.Height < 100)
        {
            return null;
        }

        // Persist Maximized or Normal; avoid reopening minimized off-screen.
        WindowState stateToSave = window.WindowState == WindowState.Maximized
            ? WindowState.Maximized
            : WindowState.Normal;

        return new WindowBoundsState
        {
            Left = Math.Round(rect.Left, 1),
            Top = Math.Round(rect.Top, 1),
            Width = Math.Round(rect.Width, 1),
            Height = Math.Round(rect.Height, 1),
            WindowState = stateToSave.ToString()
        };
    }

    /// <summary>
    /// Applies saved bounds to the window with multi-monitor virtual screen safety validation.
    /// Call from OnSourceInitialized so placement occurs cleanly before the window displays.
    /// </summary>
    public static bool ApplyBounds(Window window, WindowBoundsState? saved)
    {
        if (saved is null)
            return false;

        var virtualScreen = new Rect(
            SystemParameters.VirtualScreenLeft,
            SystemParameters.VirtualScreenTop,
            SystemParameters.VirtualScreenWidth,
            SystemParameters.VirtualScreenHeight);

        var primaryWorkArea = SystemParameters.WorkArea;
        if (primaryWorkArea.IsEmpty || primaryWorkArea.Width <= 0 || primaryWorkArea.Height <= 0)
            primaryWorkArea = virtualScreen;

        double minW = double.IsFinite(window.MinWidth) && window.MinWidth > 0 ? window.MinWidth : 200;
        double minH = double.IsFinite(window.MinHeight) && window.MinHeight > 0 ? window.MinHeight : 150;

        var safe = ClampToVisibleVirtualScreen(saved, virtualScreen, primaryWorkArea, minW, minH);
        if (safe is null)
            return false;

        window.WindowStartupLocation = WindowStartupLocation.Manual;
        window.Width = safe.Width;
        window.Height = safe.Height;
        window.Left = safe.Left;
        window.Top = safe.Top;

        if (Enum.TryParse<WindowState>(safe.WindowState, ignoreCase: true, out var parsedState) &&
            parsedState == WindowState.Maximized)
        {
            window.WindowState = WindowState.Maximized;
        }
        else
        {
            window.WindowState = WindowState.Normal;
        }

        return true;
    }

    /// <summary>
    /// Ensures saved coordinates remain reachable inside the current multi-monitor virtual desktop.
    /// If a secondary monitor was disconnected or resolution changed, clamps/recenters safely onto the primary work area.
    /// </summary>
    public static WindowBoundsState? ClampToVisibleVirtualScreen(
        WindowBoundsState saved,
        Rect virtualScreen,
        Rect primaryWorkArea,
        double minWidth,
        double minHeight)
    {
        if (!double.IsFinite(saved.Left) || !double.IsFinite(saved.Top) ||
            !double.IsFinite(saved.Width) || !double.IsFinite(saved.Height) ||
            saved.Width <= 0 || saved.Height <= 0)
        {
            return null;
        }

        double maxW = virtualScreen.Width > 0 ? Math.Max(minWidth, virtualScreen.Width) : saved.Width;
        double maxH = virtualScreen.Height > 0 ? Math.Max(minHeight, virtualScreen.Height) : saved.Height;

        double width = Math.Clamp(saved.Width, minWidth, maxW);
        double height = Math.Clamp(saved.Height, minHeight, maxH);
        double left = saved.Left;
        double top = saved.Top;

        if (virtualScreen.Width > 0 && virtualScreen.Height > 0)
        {
            double vLeft = virtualScreen.Left;
            double vTop = virtualScreen.Top;
            double vRight = virtualScreen.Right;
            double vBottom = virtualScreen.Bottom;

            double visibleWidth = Math.Min(left + width, vRight) - Math.Max(left, vLeft);
            double visibleHeight = Math.Min(top + height, vBottom) - Math.Max(top, vTop);

            bool titleBarOffTop = top < vTop || top > vBottom - MinVisibleVerticalOverlap;
            bool insufficientOverlap =
                visibleWidth < Math.Min(MinVisibleHorizontalOverlap, width) ||
                visibleHeight < Math.Min(MinVisibleVerticalOverlap, height);

            if (titleBarOffTop || insufficientOverlap)
            {
                // Window would be off-screen (e.g., monitor disconnected); place cleanly inside primary work area.
                double targetMaxW = primaryWorkArea.Width > 0 ? primaryWorkArea.Width : virtualScreen.Width;
                double targetMaxH = primaryWorkArea.Height > 0 ? primaryWorkArea.Height : virtualScreen.Height;
                width = Math.Min(width, Math.Max(minWidth, targetMaxW));
                height = Math.Min(height, Math.Max(minHeight, targetMaxH));

                if (visibleWidth <= 0 || visibleHeight <= 0)
                {
                    left = primaryWorkArea.Left + Math.Max(0, (primaryWorkArea.Width - width) / 2.0);
                    top = primaryWorkArea.Top + Math.Max(0, (primaryWorkArea.Height - height) / 2.0);
                }
                else
                {
                    left = Math.Clamp(left, vLeft, Math.Max(vLeft, vRight - width));
                    top = Math.Clamp(top, vTop, Math.Max(vTop, vBottom - height));
                }
            }
        }

        return new WindowBoundsState
        {
            Left = Math.Round(left, 1),
            Top = Math.Round(top, 1),
            Width = Math.Round(width, 1),
            Height = Math.Round(height, 1),
            WindowState = string.Equals(saved.WindowState, nameof(WindowState.Maximized), StringComparison.OrdinalIgnoreCase)
                ? nameof(WindowState.Maximized)
                : nameof(WindowState.Normal)
        };
    }
}

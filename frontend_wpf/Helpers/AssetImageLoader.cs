using System;
using System.Collections.Concurrent;
using System.IO;
using System.IO.Packaging;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace ImperialStruggle.WPF.Helpers;

/// <summary>
/// Thread-safe, cached WPF <see cref="BitmapImage"/> loader for game artwork under
/// <c>Assets/Cards/</c>, <c>Assets/Tiles/</c>, <c>Assets/Counters/</c>, and <c>Assets/board_map.png</c>.
/// Checks embedded WPF <c>pack://application:,,,/</c> resources first (for both runtime and
/// Blend for Visual Studio), then falls back to local disk paths, and returns <c>null</c> cleanly
/// if copyrighted assets are absent.
/// </summary>
public static class AssetImageLoader
{
    private const string ComponentPackPrefix = "pack://application:,,,/ImperialStruggle.WPF;component/";
    private const string AppPackPrefix = "pack://application:,,,/";
    private static readonly ConcurrentDictionary<string, BitmapImage?> Cache = new(StringComparer.OrdinalIgnoreCase);
    private static readonly ConcurrentDictionary<string, BitmapSource?> GrayscaleCache = new(StringComparer.OrdinalIgnoreCase);

    static AssetImageLoader()
    {
        // Ensure the WPF pack:// URI scheme is registered even before Application startup.
        _ = PackUriHelper.UriSchemePack;
    }

    /// <summary>
    /// Converts a face-down Advantage asset path (e.g. <c>Assets/Counters/Adv_Wheat.jpg</c>)
    /// into its face-up "b" variant (<c>Assets/Counters/Adv_Wheatb.jpg</c>).
    /// </summary>
    public static string? ResolveFaceUpAdvantagePath(string? assetPath)
    {
        if (string.IsNullOrWhiteSpace(assetPath))
            return null;

        string ext = Path.GetExtension(assetPath);
        string stem = assetPath[..^ext.Length];
        if (stem.EndsWith("_Exhausted", StringComparison.OrdinalIgnoreCase))
            stem = stem[..^"_Exhausted".Length];
        if (stem.EndsWith("b", StringComparison.OrdinalIgnoreCase))
            return stem + ext;
        return stem + "b" + ext;
    }

    public static BitmapImage? TryLoad(string? relativeAssetPath)
    {
        if (string.IsNullOrWhiteSpace(relativeAssetPath))
            return null;

        string normalized = relativeAssetPath.Replace('\\', '/').TrimStart('/');
        return Cache.GetOrAdd(normalized, LoadUncached);
    }

    /// <summary>
    /// Returns a cached, frozen <see cref="FormatConvertedBitmap"/> (<see cref="PixelFormats.Gray8"/>)
    /// grayscale version of the requested artwork (used for exhausted Advantage tiles).
    /// </summary>
    public static BitmapSource? TryLoadGrayscale(string? relativeAssetPath)
    {
        if (string.IsNullOrWhiteSpace(relativeAssetPath))
            return null;

        string normalized = relativeAssetPath.Replace('\\', '/').TrimStart('/');
        return GrayscaleCache.GetOrAdd(normalized, path =>
        {
            var colorBmp = TryLoad(path);
            if (colorBmp is null)
                return null;

            try
            {
                var gray = new FormatConvertedBitmap(colorBmp, PixelFormats.Gray8, null, 0.0);
                gray.Freeze();
                return gray;
            }
            catch
            {
                return colorBmp;
            }
        });
    }

    private static BitmapImage? LoadUncached(string normalizedPath)
    {
        // 1. Embedded WPF Resource via explicit assembly component pack URI (works in Runtime AND Blend for Visual Studio)
        if (TryLoadFromPackUri(ComponentPackPrefix + normalizedPath) is { } componentBmp)
            return componentBmp;

        // 2. Embedded WPF Resource via default application pack URI
        if (TryLoadFromPackUri(AppPackPrefix + normalizedPath) is { } appBmp)
            return appBmp;

        // 3. Local disk fallback (next to executable or repo frontend_wpf/ folder)
        try
        {
            string osRel = normalizedPath.Replace('/', Path.DirectorySeparatorChar);
            string[] candidates =
            {
                Path.Combine(AppContext.BaseDirectory, osRel),
                Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", osRel)),
                Path.Combine(Directory.GetCurrentDirectory(), osRel),
            };
            foreach (string path in candidates)
            {
                if (File.Exists(path))
                {
                    using FileStream fs = File.OpenRead(path);
                    var bmp = new BitmapImage();
                    bmp.BeginInit();
                    bmp.CacheOption = BitmapCacheOption.OnLoad;
                    bmp.StreamSource = fs;
                    bmp.EndInit();
                    bmp.Freeze();
                    return bmp;
                }
            }
        }
        catch
        {
            // Never crash UI or Blend XAML Designer on missing/corrupt optional artwork
        }

        return null;
    }

    private static BitmapImage? TryLoadFromPackUri(string uriString)
    {
        try
        {
            var uri = new Uri(uriString, UriKind.Absolute);
            var bmp = new BitmapImage();
            bmp.BeginInit();
            bmp.CacheOption = BitmapCacheOption.OnLoad;
            bmp.UriSource = uri;
            bmp.EndInit();
            bmp.Freeze();
            return bmp;
        }
        catch
        {
            return null;
        }
    }

    public static int CachedBitmapCount
    {
        get
        {
            int count = 0;
            foreach (var kv in Cache)
            {
                if (kv.Value is not null)
                    count++;
            }
            return count;
        }
    }
}

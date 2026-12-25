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

    /// <summary>
    /// Returns <c>true</c> ONLY when <paramref name="conflictSource"/> is an explicit <c>+1 MP</c>
    /// Conflict marker (Rule 5.6.2: <c>Markers_Conflictb.png</c> or Event cards such as Haitian Revolution).
    /// Advantage Tiles (e.g., Algonquin Raids) place Standard Conflict markers (<c>false</c>).
    /// </summary>
    public static bool IsPlusOneConflictSource(string? conflictSource)
    {
        if (string.IsNullOrWhiteSpace(conflictSource))
            return false;

        return conflictSource.Contains("Conflictb", StringComparison.OrdinalIgnoreCase)
            || conflictSource.Contains("Haitian", StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// Resolves a Rust <c>conflict_source</c> to the authentic physical counter artwork:
    /// <c>Assets/Counters/Markers_Conflictb.png</c> (+1 MP markup) ONLY for explicit +1 MP Events
    /// (such as Haitian Revolution), and <c>Assets/Counters/Markers_Conflict.png</c> for all
    /// Standard Conflict markers (including Advantage Tiles like Algonquin Raids).
    /// </summary>
    public static string ResolveConflictCounterPath(string? conflictSource)
    {
        return IsPlusOneConflictSource(conflictSource)
            ? "Assets/Counters/Markers_Conflictb.png"
            : "Assets/Counters/Markers_Conflict.png";
    }

    /// <summary>
    /// Resolves the authentic Vassal face-down War Tile back counter image path in <c>Assets/Counters/</c>:
    /// - Basic War Tiles (shared across all 4 Wars): <c>Assets/Counters/WarTile_Basic_{BR|FR}-Back.png</c>
    /// - Bonus War Tiles (per War × Faction): <c>Assets/Counters/WarTile_{WSS|WAS|7YW|AWI}_{BR|FR}-Bonus-Back.png</c>
    /// </summary>
    public static string ResolveWarTileBackPath(string? warCodeOrEra, string? faction, bool isBonus)
    {
        string fac = string.Equals(faction, "France", StringComparison.OrdinalIgnoreCase)
            || string.Equals(faction, "FR", StringComparison.OrdinalIgnoreCase)
            ? "FR"
            : "BR";

        if (!isBonus)
            return $"Assets/Counters/WarTile_Basic_{fac}-Back.png";

        string normalizedWar = (warCodeOrEra ?? string.Empty).Trim().ToUpperInvariant() switch
        {
            "WSS" => "WSS",
            "WAS" => "WAS",
            "SEVENYEARS" or "SYW" or "7YW" => "7YW",
            "AWI" => "AWI",
            _ => "WSS"
        };

        return $"Assets/Counters/WarTile_{normalizedWar}_{fac}-Bonus-Back.png";
    }

    public static BitmapImage? TryLoad(string? relativeAssetPath)
    {
        if (string.IsNullOrWhiteSpace(relativeAssetPath))
            return null;

        string normalized = relativeAssetPath.Replace('\\', '/').TrimStart('/');
        return Cache.GetOrAdd(normalized, LoadUncached);
    }

    /// <summary>
    /// Resolves the period-authentic 18th-century Royal Coat of Arms watermark asset path
    /// for Britain or France under <c>Assets/Title/</c>.
    /// </summary>
    public static string ResolveCoatOfArmsPath(string? faction)
    {
        return string.Equals(faction, "France", StringComparison.OrdinalIgnoreCase)
            ? "Assets/Title/coat_of_arms_france.png"
            : "Assets/Title/coat_of_arms_britain.png";
    }

    public static BitmapImage? TryLoadCoatOfArms(string? faction) =>
        TryLoad(ResolveCoatOfArmsPath(faction));

    /// <summary>
    /// Returns a cached, frozen, standalone grayscale <see cref="BitmapSource"/> (<see cref="PixelFormats.Bgra32"/>)
    /// converted safely in managed memory (used for exhausted Advantage tiles).
    /// Copies pixels out of the source decoder rather than retaining a live WIC <see cref="FormatConvertedBitmap"/>
    /// COM pipeline, preventing cross-thread WIC memory corruption while preserving alpha transparency.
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
                BitmapSource bgraSource = colorBmp.Format == PixelFormats.Bgra32
                    ? colorBmp
                    : new FormatConvertedBitmap(colorBmp, PixelFormats.Bgra32, null, 0.0);

                int width = bgraSource.PixelWidth;
                int height = bgraSource.PixelHeight;
                if (width <= 0 || height <= 0)
                    return colorBmp;

                int stride = width * 4;
                byte[] pixels = new byte[stride * height];
                bgraSource.CopyPixels(pixels, stride, 0);

                // In-place ITU-R BT.601 luminance conversion on Bgra32 (preserves alpha in pixels[i + 3])
                for (int i = 0; i < pixels.Length; i += 4)
                {
                    byte b = pixels[i];
                    byte g = pixels[i + 1];
                    byte r = pixels[i + 2];
                    byte lum = (byte)((r * 77 + g * 150 + b * 29) >> 8);
                    pixels[i] = lum;
                    pixels[i + 1] = lum;
                    pixels[i + 2] = lum;
                }

                double dpiX = colorBmp.DpiX > 0 ? colorBmp.DpiX : 96.0;
                double dpiY = colorBmp.DpiY > 0 ? colorBmp.DpiY : 96.0;
                var grayBmp = BitmapSource.Create(
                    width,
                    height,
                    dpiX,
                    dpiY,
                    PixelFormats.Bgra32,
                    null,
                    pixels,
                    stride);
                grayBmp.Freeze();
                return grayBmp;
            }
            catch
            {
                return colorBmp;
            }
        });
    }

    private static string EscapePackPath(string normalizedPath)
    {
        // MSBuild's WPF .g.resources compiler encodes spaces as %20 while keeping parentheses '(' and ')'
        // literal (e.g. "assets/counters/award_1%20trp(x2).png"). Uri.EscapeDataString encodes '(' / ')'
        // into %28 / %29, which triggers first-chance IOExceptions on startup.
        return normalizedPath
            .Replace("%", "%25")
            .Replace(" ", "%20")
            .Replace("#", "%23");
    }

    /// <summary>
    /// Verifies that <paramref name="relativeAssetPath"/> resolves directly from the embedded WPF
    /// <c>pack://application:,,,/ImperialStruggle.WPF;component/...</c> resource stream without throwing.
    /// </summary>
    public static bool ExistsAsEmbeddedPackResource(string relativeAssetPath)
    {
        if (string.IsNullOrWhiteSpace(relativeAssetPath))
            return false;
        string normalized = relativeAssetPath.Replace('\\', '/').TrimStart('/');
        string escaped = EscapePackPath(normalized);
        return TryLoadFromPackUri(ComponentPackPrefix + escaped) is not null;
    }

    private static BitmapImage? LoadUncached(string normalizedPath)
    {
        string escapedPath = EscapePackPath(normalizedPath);

        // 1. Embedded WPF Resource via explicit assembly component pack URI (works in Runtime AND Blend for Visual Studio)
        if (TryLoadFromPackUri(ComponentPackPrefix + escapedPath) is { } componentBmp)
            return componentBmp;

        // 2. Embedded WPF Resource via default application pack URI
        if (TryLoadFromPackUri(AppPackPrefix + escapedPath) is { } appBmp)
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
                    if (bmp.PixelWidth > 0 && bmp.PixelHeight > 0)
                    {
                        bmp.Freeze();
                        return bmp;
                    }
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
            if (bmp.PixelWidth <= 0 || bmp.PixelHeight <= 0)
                return null;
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

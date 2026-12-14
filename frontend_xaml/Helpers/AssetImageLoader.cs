using System;
using System.Collections.Concurrent;
using System.IO;
using Avalonia.Media.Imaging;
using Avalonia.Platform;

namespace ImperialStruggle.UI.Helpers;

/// <summary>
/// Thread-safe, cached Avalonia <see cref="Bitmap"/> loader for game artwork under
/// <c>Assets/Cards/</c>, <c>Assets/Tiles/</c>, and <c>Assets/Counters/</c>.
/// Safely checks embedded <c>avares://</c> resources first (for both runtime and Visual Studio
/// XAML Previewer), then falls back to local disk paths, and returns <c>null</c> cleanly if
/// copyrighted assets are absent or the platform imaging service is unavailable.
/// </summary>
public static class AssetImageLoader
{
    private const string AssemblyPrefix = "avares://ImperialStruggle.UI/";
    private static readonly ConcurrentDictionary<string, Bitmap?> Cache = new(StringComparer.OrdinalIgnoreCase);

    public static Bitmap? TryLoad(string? relativeAssetPath)
    {
        if (string.IsNullOrWhiteSpace(relativeAssetPath))
            return null;

        string normalized = relativeAssetPath.Replace('\\', '/').TrimStart('/');
        return Cache.GetOrAdd(normalized, LoadUncached);
    }

    private static Bitmap? LoadUncached(string normalizedPath)
    {
        // 1. Embedded AvaloniaResource (works in runtime AND Visual Studio XAML Previewer)
        try
        {
            var uri = new Uri(AssemblyPrefix + normalizedPath);
            if (AssetLoader.Exists(uri))
            {
                using Stream stream = AssetLoader.Open(uri);
                return new Bitmap(stream);
            }
        }
        catch
        {
            // Fall through to disk fallback / graceful null
        }

        // 2. Local disk fallback (next to executable or repo frontend_xaml/ folder)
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
                    return new Bitmap(fs);
                }
            }
        }
        catch
        {
            // Never crash UI or Visual Studio Previewer on missing/corrupt optional artwork
        }

        return null;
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

using System;
using System.Runtime.InteropServices;

namespace ImperialStruggle.UI.Interop;

/// <summary>
/// Thread-safe P/Invoke bridge to the native Rust rules &amp; IS-MCTS library
/// (<c>imperial_struggle_core.dll</c>). Every UTF-8 string allocated by Rust is
/// deterministically marshaled and freed via <c>free_string</c>.
/// </summary>
public sealed class RustEngineBridge : IDisposable
{
    private const string DllName = "imperial_struggle_core";

    private readonly object _syncLock = new();
    private IntPtr _handle;
    private bool _disposed;

    public bool IsInitialized
    {
        get
        {
            lock (_syncLock)
            {
                return !_disposed && _handle != IntPtr.Zero;
            }
        }
    }

    public RustEngineBridge(string dataDirPath, ulong seed)
    {
        if (string.IsNullOrWhiteSpace(dataDirPath))
            throw new ArgumentException("Data directory path cannot be empty.", nameof(dataDirPath));

        _handle = NativeMethods.init_game(dataDirPath, seed);
        if (_handle == IntPtr.Zero)
        {
            throw new InvalidOperationException(
                $"Rust init_game failed for data directory '{dataDirPath}'. Ensure spaces.json, tiles.json, and cards.json exist.");
        }
    }

    /// <summary>
    /// Returns the full JSON snapshot containing <c>state</c> and <c>legal_actions</c>.
    /// </summary>
    public string GetUiStateJson()
    {
        lock (_syncLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.get_ui_state_json(_handle);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, nameof(GetUiStateJson));
        }
    }

    /// <summary>
    /// Applies a JSON-serialized <c>Action</c> and returns the updated UI state snapshot JSON.
    /// </summary>
    public string ApplyActionJson(string actionJson)
    {
        if (string.IsNullOrWhiteSpace(actionJson))
            throw new ArgumentException("Action JSON cannot be empty.", nameof(actionJson));

        lock (_syncLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.apply_action_json(_handle, actionJson);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, $"{nameof(ApplyActionJson)}({actionJson})");
        }
    }

    /// <summary>
    /// Computes the AI's move using a difficulty preset (0 = Easy, 1 = Normal, 2 = Hard).
    /// Safe to invoke inside <c>Task.Run</c> on a background thread.
    /// </summary>
    public string ComputeAiMoveJson(uint difficultyLevel)
    {
        lock (_syncLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.compute_ai_move_json(_handle, difficultyLevel);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, $"{nameof(ComputeAiMoveJson)}(difficulty={difficultyLevel})");
        }
    }

    /// <summary>
    /// Computes the AI's move using an explicit millisecond time budget.
    /// </summary>
    public string ComputeAiMoveMsJson(ulong timeBudgetMs)
    {
        lock (_syncLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.compute_ai_move_ms_json(_handle, timeBudgetMs);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, $"{nameof(ComputeAiMoveMsJson)}(ms={timeBudgetMs})");
        }
    }

    /// <summary>
    /// Exports the complete Rust engine session (GameState, sanitized public log, and AP Audit ledger) as JSON.
    /// </summary>
    public string ExportSaveJson()
    {
        lock (_syncLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.export_save_json(_handle);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, nameof(ExportSaveJson));
        }
    }

    /// <summary>
    /// Imports a previously exported Rust save JSON payload into this engine handle.
    /// </summary>
    public void ImportSaveJson(string saveJson)
    {
        if (string.IsNullOrWhiteSpace(saveJson))
            throw new ArgumentException("Save JSON cannot be empty.", nameof(saveJson));

        lock (_syncLock)
        {
            ThrowIfDisposed();
            int rc = NativeMethods.import_save_json(_handle, saveJson);
            GC.KeepAlive(this);
            if (rc != 0)
            {
                throw new InvalidOperationException(
                    $"Rust import_save_json failed with error code {rc}. The save file may be corrupt or incompatible.");
            }
        }
    }

    private static string MarshalAndFree(IntPtr ptr, string operation)
    {
        if (ptr == IntPtr.Zero)
        {
            string? detail = ReadLastEngineError();
            string msg = string.IsNullOrWhiteSpace(detail)
                ? $"Rust engine returned null pointer for {operation}."
                : $"Rust engine returned null pointer for {operation}. Rust detail: {detail}";
            throw new InvalidOperationException(msg);
        }

        try
        {
            return Marshal.PtrToStringUTF8(ptr)
                ?? throw new InvalidOperationException($"Failed to decode UTF-8 string for {operation}.");
        }
        finally
        {
            NativeMethods.free_string(ptr);
        }
    }

    private static string? ReadLastEngineError()
    {
        try
        {
            IntPtr errPtr = NativeMethods.get_last_engine_error();
            if (errPtr == IntPtr.Zero)
                return null;
            try
            {
                return Marshal.PtrToStringUTF8(errPtr);
            }
            finally
            {
                NativeMethods.free_string(errPtr);
            }
        }
        catch
        {
            return null;
        }
    }

    private void ThrowIfDisposed()
    {
        if (_disposed || _handle == IntPtr.Zero)
            throw new ObjectDisposedException(nameof(RustEngineBridge));
    }

    public void Dispose()
    {
        lock (_syncLock)
        {
            if (_disposed)
                return;

            if (_handle != IntPtr.Zero)
            {
                NativeMethods.free_game(_handle);
                _handle = IntPtr.Zero;
            }
            _disposed = true;
        }
        GC.SuppressFinalize(this);
    }

    ~RustEngineBridge()
    {
        Dispose();
    }

    private static class NativeMethods
    {
        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr init_game(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string dataDirPath,
            ulong seed);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr get_ui_state_json(IntPtr handle);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr apply_action_json(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string actionJson);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr compute_ai_move_json(IntPtr handle, uint difficultyLevel);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr compute_ai_move_ms_json(IntPtr handle, ulong timeBudgetMs);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr export_save_json(IntPtr handle);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int import_save_json(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonPtr);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern void free_game(IntPtr handle);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr get_last_engine_error();

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern void free_string(IntPtr ptr);
    }
}

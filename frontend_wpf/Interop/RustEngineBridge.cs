using System;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Win32.SafeHandles;

namespace ImperialStruggle.UI.Interop;

/// <summary>
/// Thread-safe, SafeHandle-backed P/Invoke bridge to the native Rust rules &amp; IS-MCTS library
/// (<c>imperial_struggle_core.dll</c>). Serializes all native calls via a global FFI lock so
/// handle ownership, finalization, and native heap allocations can never race or double-free.
/// </summary>
public sealed class RustEngineBridge : IDisposable
{
    private const string DllName = "imperial_struggle_core";
    private const int WorkerThreadStackBytes = 4 * 1024 * 1024; // 4 MB stack for deep MCTS/JSON calls

    private static readonly object GlobalFfiLock = new();
    private readonly SafeEngineHandle _handle;
    private bool _disposed;

    public bool IsInitialized
    {
        get
        {
            lock (GlobalFfiLock)
            {
                return !_disposed && !_handle.IsInvalid && !_handle.IsClosed;
            }
        }
    }

    public RustEngineBridge(string dataDirPath, ulong seed)
    {
        if (string.IsNullOrWhiteSpace(dataDirPath))
            throw new ArgumentException("Data directory path cannot be empty.", nameof(dataDirPath));

        lock (GlobalFfiLock)
        {
            IntPtr raw = NativeMethods.init_game(dataDirPath, seed);
            if (raw == IntPtr.Zero)
            {
                string? detail = ReadLastEngineError();
                string msg = string.IsNullOrWhiteSpace(detail)
                    ? $"Rust init_game failed for data directory '{dataDirPath}'. Ensure spaces.json, tiles.json, and cards.json exist."
                    : $"Rust init_game failed for data directory '{dataDirPath}'. Rust detail: {detail}";
                throw new InvalidOperationException(msg);
            }
            _handle = new SafeEngineHandle(raw);
        }
    }

    /// <summary>
    /// Configures which faction (<c>"Britain"</c> or <c>"France"</c>) uses interactive Rule 7.6
    /// blind Basic War Tile setup.
    /// </summary>
    public void SetHumanFaction(string faction)
    {
        uint factionIdx = string.Equals(faction, "France", StringComparison.OrdinalIgnoreCase) ? 1u : 0u;
        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            _ = NativeMethods.set_human_faction(_handle.DangerousGetHandle(), factionIdx);
            GC.KeepAlive(this);
        }
    }

    /// <summary>
    /// Returns the full JSON snapshot containing <c>state</c> and <c>legal_actions</c>.
    /// </summary>
    public string GetUiStateJson()
    {
        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.get_ui_state_json(_handle.DangerousGetHandle());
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

        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.apply_action_json(_handle.DangerousGetHandle(), actionJson);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, $"{nameof(ApplyActionJson)}({actionJson})");
        }
    }

    /// <summary>
    /// Computes the AI's move using a difficulty preset (0 = Easy, 1 = Normal, 2 = Hard).
    /// </summary>
    public string ComputeAiMoveJson(uint difficultyLevel)
    {
        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.compute_ai_move_json(_handle.DangerousGetHandle(), difficultyLevel);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, $"{nameof(ComputeAiMoveJson)}(difficulty={difficultyLevel})");
        }
    }

    /// <summary>
    /// Executes <see cref="ComputeAiMoveJson"/> asynchronously on a dedicated 4 MB-stack background
    /// worker thread (avoiding the 1 MB default .NET ThreadPool stack limit on Windows).
    /// </summary>
    public Task<string> ComputeAiMoveJsonAsync(uint difficultyLevel)
    {
        var tcs = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
        var worker = new Thread(() =>
        {
            try
            {
                tcs.TrySetResult(ComputeAiMoveJson(difficultyLevel));
            }
            catch (Exception ex)
            {
                tcs.TrySetException(ex);
            }
        }, WorkerThreadStackBytes)
        {
            IsBackground = true,
            Name = "ImperialStruggle.RustMctsWorker"
        };
        worker.Start();
        return tcs.Task;
    }

    /// <summary>
    /// Computes the AI's move using an explicit millisecond time budget.
    /// </summary>
    public string ComputeAiMoveMsJson(ulong timeBudgetMs)
    {
        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.compute_ai_move_ms_json(_handle.DangerousGetHandle(), timeBudgetMs);
            GC.KeepAlive(this);
            return MarshalAndFree(ptr, $"{nameof(ComputeAiMoveMsJson)}(ms={timeBudgetMs})");
        }
    }

    /// <summary>
    /// Exports the complete Rust engine session (GameState, sanitized public log, and AP Audit ledger) as JSON.
    /// </summary>
    public string ExportSaveJson()
    {
        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            IntPtr ptr = NativeMethods.export_save_json(_handle.DangerousGetHandle());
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

        lock (GlobalFfiLock)
        {
            ThrowIfDisposed();
            int rc = NativeMethods.import_save_json(_handle.DangerousGetHandle(), saveJson);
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
        if (_disposed || _handle.IsInvalid || _handle.IsClosed)
            throw new ObjectDisposedException(nameof(RustEngineBridge));
    }

    public void Dispose()
    {
        lock (GlobalFfiLock)
        {
            if (_disposed)
                return;

            _disposed = true;
            _handle.Dispose();
        }
        GC.SuppressFinalize(this);
    }

    private sealed class SafeEngineHandle : SafeHandleZeroOrMinusOneIsInvalid
    {
        internal SafeEngineHandle(IntPtr rawHandle) : base(ownsHandle: true)
        {
            SetHandle(rawHandle);
        }

        protected override bool ReleaseHandle()
        {
            lock (GlobalFfiLock)
            {
                if (handle != IntPtr.Zero)
                {
                    NativeMethods.free_game(handle);
                    handle = IntPtr.Zero;
                }
            }
            return true;
        }
    }

    private static class NativeMethods
    {
        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr init_game(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string dataDirPath,
            ulong seed);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int set_human_faction(IntPtr handle, uint factionIdx);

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

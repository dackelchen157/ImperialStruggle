using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Windows;
using System.Windows.Media.Imaging;
using ImperialStruggle.WPF.Helpers;

namespace ImperialStruggle.WPF.ViewModels;

/// <summary>
/// ViewModel for the borderless Royal Purple &amp; Gold Startup Splash / In-Session Main Menu
/// (<see cref="Views.TitleSplashWindow"/>).
/// Supports Return to Game (when an active session exists), Save Game (directly to Saves folder),
/// Resume (most recent autosave with Turn/Era/Faction metadata), Load Game (file browser),
/// inline New Game Setup (Faction + AI Difficulty -> Start Campaign), and Exit.
/// </summary>
public sealed class TitleSplashViewModel : ViewModelBase
{
    private readonly bool _hasActiveSession;
    private bool _isNewGameSetupVisible;
    private bool _hasAutosave;
    private string _latestAutosavePath = string.Empty;
    private string _autosaveSummaryText = string.Empty;
    private string _autosaveToolTip = "No autosave available yet";
    private string _selectedFaction = "Britain";
    private string _selectedDifficulty = "Normal";
    private string _statusMessage = string.Empty;
    private string _errorMessage = string.Empty;
    private bool _isBusy;

    public TitleSplashViewModel(bool forceDesignSample = false, bool hasActiveSession = false)
    {
        _hasActiveSession = hasActiveSession;
        CoverArtImage = AssetImageLoader.TryLoad("Assets/Title/cover_box.jpg");
        GmtLogoImage = AssetImageLoader.TryLoad("Assets/Title/gmt_logo.png");

        ReturnToGameCommand = new RelayCommand(() =>
        {
            if (!HasActiveSession)
                return;
            ErrorMessage = string.Empty;
            StatusMessage = string.Empty;
            ReturnToGameRequested?.Invoke();
        }, () => HasActiveSession && !IsBusy);

        SaveGameCommand = new RelayCommand(() =>
        {
            if (!CanSaveGame)
                return;
            ErrorMessage = string.Empty;
            SaveGameRequested?.Invoke();
        }, () => CanSaveGame && !IsBusy);

        ExitCommand = new RelayCommand(() =>
        {
            ExitRequested?.Invoke();
        }, () => !IsBusy);

        OpenNewGameSetupCommand = new RelayCommand(() =>
        {
            ErrorMessage = string.Empty;
            StatusMessage = string.Empty;
            IsNewGameSetupVisible = true;
        }, () => !IsBusy);

        CancelNewGameSetupCommand = new RelayCommand(() =>
        {
            ErrorMessage = string.Empty;
            IsNewGameSetupVisible = false;
        }, () => !IsBusy);

        SelectBritainCommand = new RelayCommand(() => SelectedFaction = "Britain", () => !IsBusy);
        SelectFranceCommand = new RelayCommand(() => SelectedFaction = "France", () => !IsBusy);

        StartCampaignCommand = new RelayCommand(() =>
        {
            ErrorMessage = string.Empty;
            StatusMessage = string.Empty;
            StartNewGameRequested?.Invoke(SelectedFaction, SelectedDifficulty);
        }, () => !IsBusy);

        ResumeCommand = new RelayCommand(() =>
        {
            if (!CanResume)
                return;
            ErrorMessage = string.Empty;
            StatusMessage = string.Empty;
            LoadSaveRequested?.Invoke(_latestAutosavePath);
        }, () => CanResume && !IsBusy);

        LoadGameCommand = new RelayCommand(BrowseAndLoadSave, () => !IsBusy);

        bool isDesign = forceDesignSample || DesignerProperties.GetIsInDesignMode(new DependencyObject());
        if (isDesign)
        {
            HasAutosave = true;
            _latestAutosavePath = MainWindowViewModel.AutosaveFilePath;
            AutosaveSummaryText = "Turn 4 — Empire (Britain)";
            AutosaveToolTip = "Resume Turn 4 — Empire (Britain, AR 3)";
        }
        else
        {
            RefreshAutosaveMetadata();
        }
    }

    public event Action? ReturnToGameRequested;
    public event Action? SaveGameRequested;
    public event Action? ExitRequested;
    public event Action<string, string>? StartNewGameRequested;
    public event Action<string>? LoadSaveRequested;

    public bool HasActiveSession => _hasActiveSession;
    public bool CanSaveGame => _hasActiveSession;
    public string SaveGameToolTip => _hasActiveSession
        ? $"Save active game directly to {MainWindowViewModel.SavesDirectoryPath}"
        : "Start or load a campaign before saving";

    public BitmapImage? CoverArtImage { get; }
    public bool HasCoverArtImage => CoverArtImage is not null;

    public BitmapImage? GmtLogoImage { get; }
    public bool HasGmtLogoImage => GmtLogoImage is not null;

    public IReadOnlyList<string> FactionOptions { get; } = new[] { "Britain", "France" };
    public IReadOnlyList<string> DifficultyOptions { get; } = new[] { "Easy", "Normal", "Hard" };

    public bool IsNewGameSetupVisible
    {
        get => _isNewGameSetupVisible;
        set
        {
            if (SetProperty(ref _isNewGameSetupVisible, value))
                OnPropertyChanged(nameof(IsMainMenuVisible));
        }
    }

    public bool IsMainMenuVisible => !IsNewGameSetupVisible;

    public bool HasAutosave
    {
        get => _hasAutosave;
        private set
        {
            if (SetProperty(ref _hasAutosave, value))
            {
                OnPropertyChanged(nameof(CanResume));
                ResumeCommand.RaiseCanExecuteChanged();
            }
        }
    }

    public bool CanResume => HasAutosave && !string.IsNullOrWhiteSpace(_latestAutosavePath);

    public string LatestAutosavePath => _latestAutosavePath;

    public string AutosaveSummaryText
    {
        get => _autosaveSummaryText;
        private set
        {
            if (SetProperty(ref _autosaveSummaryText, value))
                OnPropertyChanged(nameof(HasAutosaveSummary));
        }
    }

    public bool HasAutosaveSummary => !string.IsNullOrWhiteSpace(_autosaveSummaryText);

    public string AutosaveToolTip
    {
        get => _autosaveToolTip;
        private set => SetProperty(ref _autosaveToolTip, value);
    }

    public string SelectedFaction
    {
        get => _selectedFaction;
        set
        {
            if (SetProperty(ref _selectedFaction, value))
            {
                OnPropertyChanged(nameof(IsBritainSelected));
                OnPropertyChanged(nameof(IsFranceSelected));
            }
        }
    }

    public bool IsBritainSelected => string.Equals(_selectedFaction, "Britain", StringComparison.OrdinalIgnoreCase);
    public bool IsFranceSelected => string.Equals(_selectedFaction, "France", StringComparison.OrdinalIgnoreCase);

    public string SelectedDifficulty
    {
        get => _selectedDifficulty;
        set => SetProperty(ref _selectedDifficulty, value);
    }

    public string StatusMessage
    {
        get => _statusMessage;
        set
        {
            if (SetProperty(ref _statusMessage, value))
                OnPropertyChanged(nameof(HasStatusMessage));
        }
    }

    public bool HasStatusMessage => !string.IsNullOrWhiteSpace(_statusMessage);

    public string ErrorMessage
    {
        get => _errorMessage;
        set
        {
            if (SetProperty(ref _errorMessage, value))
                OnPropertyChanged(nameof(HasErrorMessage));
        }
    }

    public bool HasErrorMessage => !string.IsNullOrWhiteSpace(_errorMessage);

    public bool IsBusy
    {
        get => _isBusy;
        set
        {
            if (SetProperty(ref _isBusy, value))
            {
                ReturnToGameCommand.RaiseCanExecuteChanged();
                SaveGameCommand.RaiseCanExecuteChanged();
                ExitCommand.RaiseCanExecuteChanged();
                OpenNewGameSetupCommand.RaiseCanExecuteChanged();
                CancelNewGameSetupCommand.RaiseCanExecuteChanged();
                SelectBritainCommand.RaiseCanExecuteChanged();
                SelectFranceCommand.RaiseCanExecuteChanged();
                StartCampaignCommand.RaiseCanExecuteChanged();
                ResumeCommand.RaiseCanExecuteChanged();
                LoadGameCommand.RaiseCanExecuteChanged();
            }
        }
    }

    public RelayCommand ReturnToGameCommand { get; }
    public RelayCommand SaveGameCommand { get; }
    public RelayCommand ExitCommand { get; }
    public RelayCommand OpenNewGameSetupCommand { get; }
    public RelayCommand CancelNewGameSetupCommand { get; }
    public RelayCommand SelectBritainCommand { get; }
    public RelayCommand SelectFranceCommand { get; }
    public RelayCommand StartCampaignCommand { get; }
    public RelayCommand ResumeCommand { get; }
    public RelayCommand LoadGameCommand { get; }

    /// <summary>
    /// Scans <see cref="MainWindowViewModel.SavesDirectoryPath"/> for the most recent autosave file
    /// and extracts its Turn, Era, Action Round, and Human Faction metadata without loading the Rust DLL.
    /// </summary>
    public void RefreshAutosaveMetadata()
    {
        try
        {
            string? bestPath = null;
            string savesDir = MainWindowViewModel.SavesDirectoryPath;
            if (File.Exists(MainWindowViewModel.AutosaveFilePath))
            {
                bestPath = MainWindowViewModel.AutosaveFilePath;
            }
            else if (Directory.Exists(savesDir))
            {
                bestPath = Directory
                    .EnumerateFiles(savesDir, "autosave*.json", SearchOption.TopDirectoryOnly)
                    .OrderByDescending(File.GetLastWriteTimeUtc)
                    .FirstOrDefault();
            }

            if (string.IsNullOrWhiteSpace(bestPath) || !File.Exists(bestPath))
            {
                _latestAutosavePath = string.Empty;
                HasAutosave = false;
                AutosaveSummaryText = string.Empty;
                AutosaveToolTip = "No autosave available yet — start a New Game first.";
                return;
            }

            _latestAutosavePath = bestPath;
            var info = ParseSavePreview(bestPath);
            var ts = File.GetLastWriteTime(bestPath);

            if (info.Turn.HasValue && !string.IsNullOrWhiteSpace(info.Era))
            {
                string facPart = !string.IsNullOrWhiteSpace(info.HumanFaction) ? $" ({info.HumanFaction})" : string.Empty;
                AutosaveSummaryText = $"Turn {info.Turn.Value} — {info.Era}{facPart}";
                string arPart = info.ActionRound is > 0 ? $", AR {info.ActionRound.Value}" : string.Empty;
                AutosaveToolTip = $"Resume {AutosaveSummaryText}{arPart} • Saved {ts:yyyy-MM-dd HH:mm}";
            }
            else
            {
                AutosaveSummaryText = $"Saved {ts:MMM d, HH:mm}";
                AutosaveToolTip = $"Resume latest autosave (saved {ts:yyyy-MM-dd HH:mm:ss})";
            }

            HasAutosave = true;
        }
        catch
        {
            _latestAutosavePath = string.Empty;
            HasAutosave = false;
            AutosaveSummaryText = string.Empty;
            AutosaveToolTip = "No autosave available yet.";
        }
    }

    private void BrowseAndLoadSave()
    {
        try
        {
            ErrorMessage = string.Empty;
            Directory.CreateDirectory(MainWindowViewModel.SavesDirectoryPath);
            var dlg = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Load Imperial Struggle Save",
                InitialDirectory = MainWindowViewModel.SavesDirectoryPath,
                Filter = "Imperial Struggle Save (*.json)|*.json|All Files (*.*)|*.*",
                DefaultExt = ".json"
            };
            if (dlg.ShowDialog() == true)
            {
                LoadSaveRequested?.Invoke(dlg.FileName);
            }
        }
        catch (Exception ex)
        {
            ErrorMessage = $"Could not open Load dialog: {ex.Message}";
        }
    }

    private static (int? Turn, string? Era, int? ActionRound, string? HumanFaction) ParseSavePreview(string filePath)
    {
        try
        {
            using var stream = File.OpenRead(filePath);
            using var doc = JsonDocument.Parse(stream);
            var root = doc.RootElement;

            string? faction = null;
            if (root.TryGetProperty("human_faction", out var hfProp) && hfProp.ValueKind == JsonValueKind.String)
                faction = hfProp.GetString();

            JsonElement stateEl = default;
            bool hasState = false;
            if (root.TryGetProperty("engine_save", out var es)
                && es.ValueKind == JsonValueKind.Object
                && es.TryGetProperty("state", out var st1)
                && st1.ValueKind == JsonValueKind.Object)
            {
                stateEl = st1;
                hasState = true;
            }
            else if (root.TryGetProperty("state", out var st2) && st2.ValueKind == JsonValueKind.Object)
            {
                stateEl = st2;
                hasState = true;
            }

            if (!hasState)
                return (null, null, null, faction);

            int? turn = stateEl.TryGetProperty("turn", out var tProp) && tProp.TryGetInt32(out int tv) ? tv : null;
            string? era = stateEl.TryGetProperty("era", out var eProp) && eProp.ValueKind == JsonValueKind.String ? eProp.GetString() : null;
            int? ar = stateEl.TryGetProperty("action_round", out var aProp) && aProp.TryGetInt32(out int av) ? av : null;
            return (turn, era, ar, faction);
        }
        catch
        {
            return (null, null, null, null);
        }
    }
}

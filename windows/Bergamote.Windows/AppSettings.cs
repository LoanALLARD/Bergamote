using System.Text.Json;
using System.Text.Json.Serialization;
using Bergamote.Core;
using Microsoft.Win32;

namespace Bergamote.Desktop;

/// <summary>Réglages, enregistrés dans %APPDATA%\Bergamote\settings.json.</summary>
internal sealed class AppSettings : IUpdateMemory
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string RunValue = "Bergamote";

    public bool Enabled { get; set; } = true;
    public WheelModifier ConversionKey { get; set; } = WheelModifier.Shift;
    public WheelModifier ToolsKey { get; set; } = WheelModifier.Control;
    public bool Sound { get; set; } = true;
    /// <summary>system, fr ou en.</summary>
    public string Language { get; set; } = AppLanguage.SystemPreference;

    /// <summary>Vérifier les mises à jour une fois par jour.</summary>
    public bool CheckUpdates { get; set; } = true;
    public long LastUpdateCheck { get; set; }
    public AppUpdate? OfferedUpdate { get; set; }

    /// <summary>Vrai au tout premier lancement (pas encore de fichier de réglages).</summary>
    [JsonIgnore]
    public bool IsFirstLaunch { get; private set; }

    public event Action? Changed;

    private static string FilePath =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Bergamote", "settings.json");

    /// <summary>En cas de conflit, la conversion l'emporte.</summary>
    public IReadOnlyDictionary<WheelModifier, WheelKind> Bindings() => new Dictionary<WheelModifier, WheelKind>
    {
        [ToolsKey] = WheelKind.Tools,
        [ConversionKey] = WheelKind.Conversion,
    };

    public static AppSettings Load()
    {
        try
        {
            if (File.Exists(FilePath))
            {
                return JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(FilePath)) ?? new AppSettings();
            }
        }
        catch (Exception error) when (error is IOException or JsonException or UnauthorizedAccessException)
        {
            ErrorLog.Write(error);
        }
        var settings = new AppSettings { IsFirstLaunch = true };
        settings.Save();
        return settings;
    }

    public void Save()
    {
        Remember();
        Changed?.Invoke();
    }

    /// <summary>Enregistre sans rien signaler : ce que la vérification des mises à jour retient n'est pas un réglage.</summary>
    public void Remember()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(FilePath)!);
            File.WriteAllText(FilePath, JsonSerializer.Serialize(this, new JsonSerializerOptions { WriteIndented = true }));
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            ErrorLog.Write(error);
        }
    }

    /// <summary>Lancement à l'ouverture de session (clé Run de l'utilisateur).</summary>
    public static bool LaunchAtLogin
    {
        get
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKey);
            return key?.GetValue(RunValue) is string;
        }
        set
        {
            using var key = Registry.CurrentUser.CreateSubKey(RunKey);
            if (value) key.SetValue(RunValue, $"\"{Environment.ProcessPath}\"");
            else key.DeleteValue(RunValue, throwOnMissingValue: false);
        }
    }
}

/// <summary>Journal des erreurs : %LOCALAPPDATA%\Bergamote\bergamote.log.</summary>
internal static class ErrorLog
{
    private static readonly object Gate = new();

    public static string FilePath =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Bergamote", "bergamote.log");

    public static void Write(Exception error) => Write(error.ToString());

    public static void Write(string message)
    {
        try
        {
            lock (Gate)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(FilePath)!);
                File.AppendAllText(FilePath, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss} {message}{Environment.NewLine}");
            }
        }
        catch (IOException)
        {
            // Pas de journal : on n'interrompt pas l'app pour autant.
        }
    }
}

/// <summary>
/// Journal de diagnostic, écrit seulement si la variable BERGAMOTE_DEBUG est définie :
/// %LOCALAPPDATA%\Bergamote\debug.log. Sert au test de démarrage (windows/scripts/smoke-test.ps1).
/// </summary>
internal static class DebugLog
{
    private static readonly bool Enabled = !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("BERGAMOTE_DEBUG"));

    public static void Write(string message)
    {
        if (!Enabled) return;
        try
        {
            var path = Path.Combine(Path.GetDirectoryName(ErrorLog.FilePath)!, "debug.log");
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.AppendAllText(path, message + Environment.NewLine);
        }
        catch (IOException)
        {
            // Diagnostic seulement.
        }
    }
}

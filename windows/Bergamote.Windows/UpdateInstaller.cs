using System.Diagnostics;
using System.Net.Http;
using Bergamote.Core;

namespace Bergamote.Desktop;

/// <summary>
/// Met à jour l'app en un clic quand elle a été posée par son programme d'installation : celui de la
/// nouvelle version est téléchargé, vérifié, lancé sans question, puis il relance l'app. La version
/// portable, elle, passe par le navigateur.
/// </summary>
internal sealed class UpdateInstaller(Func<bool> isConverting, Action quit) : IUpdateInstaller
{
    /// <summary>Argument reçu par l'app quand une mise à jour vient de la relancer (windows/installer/Bergamote.iss).</summary>
    public const string UpdatedArgument = "--updated";

    private static string Folder => Path.Combine(Path.GetDirectoryName(ErrorLog.FilePath)!, "updates");

    public bool CanInstall(AppUpdate update) =>
        UpdateSource.Package == "windows-setup" && update.Sha256 is not null && update.Url.EndsWith("-setup.exe", StringComparison.Ordinal);

    public Task<string> Download(AppUpdate update, IProgress<int> progress) => Task.Run(async () =>
    {
        // Le test de l'installeur remplace l'adresse par la sienne ; l'empreinte est vérifiée de toute façon.
        var address = Environment.GetEnvironmentVariable("BERGAMOTE_UPDATE_DOWNLOAD") is { Length: > 0 } other ? other : update.Url;
        using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(30) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd("Bergamote");
        using var response = await client.GetAsync(address, HttpCompletionOption.ResponseHeadersRead);
        response.EnsureSuccessStatusCode();
        await using var content = await response.Content.ReadAsStreamAsync();
        return await UpdateFile.Save(content, update, Folder, progress);
    });

    public async Task Run(string installer)
    {
        // Une conversion en cours se termine avant que l'app se ferme.
        while (isConverting()) await Task.Delay(300);
        DebugLog.Write($"update: running {Path.GetFileName(installer)}");
        // /SILENT : aucune question, juste une barre de progression, puisque l'icône disparaît le
        // temps de l'installation. /RELAUNCH=1 : l'installeur relance l'app à la fin.
        var start = new ProcessStartInfo(installer) { UseShellExecute = false, WorkingDirectory = Path.GetTempPath() };
        foreach (var argument in new[] { "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1" }) start.ArgumentList.Add(argument);
        using var process = Process.Start(start) ?? throw new InvalidOperationException("The installer did not start.");
        quit();
    }

    /// <summary>
    /// Supprime les installeurs qui ont servi avant ce lancement, une fois celui qui vient de relancer
    /// l'app terminé.
    /// </summary>
    public static async Task CleanUp(TimeSpan delay)
    {
        var launched = DateTime.UtcNow;
        await Task.Delay(delay);
        UpdateFile.DiscardOlderThan(Folder, launched);
    }

    /// <summary>Vidéos à moitié encodées, laissées par un arrêt brutal. À appeler au lancement, avant toute compression.</summary>
    public static void DiscardUnfinishedVideos() => Delete(Path.Combine(Path.GetDirectoryName(ErrorLog.FilePath)!, "videos"));

    private static void Delete(string folder)
    {
        try
        {
            if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            // Encore utilisé : ce sera pour le prochain lancement.
        }
    }
}

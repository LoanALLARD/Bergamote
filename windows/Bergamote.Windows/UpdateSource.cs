using System.Diagnostics;
using System.Net.Http;
using System.Reflection;
using Bergamote.Core;

namespace Bergamote.Desktop;

/// <summary>
/// Demande à GitHub le numéro de la dernière version. Rien n'est envoyé sur l'utilisateur ni sur ses
/// fichiers. L'app ne se connecte autrement que pour télécharger une mise à jour, sur un clic
/// (<see cref="UpdateInstaller"/>).
/// </summary>
internal static class UpdateSource
{
    /// <summary>Une réponse de GitHub pèse quelques dizaines de Ko ; au-delà d'1 Mo, on ne la lit pas.</summary>
    private const int MaximumSize = 1 << 20;

    /// <summary>Le test de bout en bout remplace l'adresse par la sienne.</summary>
    private static string Endpoint =>
        Environment.GetEnvironmentVariable("BERGAMOTE_UPDATE_URL") is { Length: > 0 } address ? address : AppUpdate.Endpoint;

    public static string CurrentVersion => Assembly.GetExecutingAssembly().GetName().Version?.ToString(3) ?? "";

    /// <summary>
    /// Installée par le programme d'installation (qui laisse son désinstalleur à côté de l'app), ou
    /// version portable.
    /// </summary>
    public static string Package =>
        File.Exists(Path.Combine(Path.GetDirectoryName(Environment.ProcessPath) ?? "", "unins000.exe")) ? "windows-setup" : "windows-portable";

    /// <summary>La réponse de GitHub, ou null s'il ne répond pas.</summary>
    public static async Task<string?> Fetch()
    {
        try
        {
            using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(15), MaxResponseContentBufferSize = MaximumSize };
            client.DefaultRequestHeaders.UserAgent.ParseAdd("Bergamote");
            client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
            using var response = await client.GetAsync(Endpoint);
            return await response.Content.ReadAsStringAsync();
        }
        catch (Exception error) when (error is HttpRequestException or TaskCanceledException or InvalidOperationException or UriFormatException)
        {
            // Pas de réseau : rien d'anormal, on réessaiera.
            DebugLog.Write($"update: no answer ({error.GetType().Name})");
            return null;
        }
    }

    /// <summary>Ouvre le téléchargement dans le navigateur, après une dernière vérification de l'adresse.</summary>
    public static void Open(UpdateChecker updates)
    {
        if (updates.Available is not { } update || !update.IsOffered(updates.CurrentVersion)) return;
        DebugLog.Write($"update: opening {update.Url}");
        try
        {
            Process.Start(new ProcessStartInfo(update.Url) { UseShellExecute = true })?.Dispose();
        }
        catch (System.ComponentModel.Win32Exception error)
        {
            ErrorLog.Write(error);   // aucun navigateur par défaut
        }
    }
}

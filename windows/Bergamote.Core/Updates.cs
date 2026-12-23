using System.Runtime.InteropServices;
using System.Text.Json;

namespace Bergamote.Core;

/// <summary>
/// Une version publiée et l'adresse où la télécharger. <c>Sha256</c> et <c>Size</c> (en octets) sont
/// connus quand cette adresse est celle d'un fichier, et non d'une page.
/// </summary>
public sealed record AppUpdate(string Version, string Url, string? Sha256 = null, long Size = 0)
{
    /// <summary>Plus récente que <paramref name="current"/>, à une adresse de Bergamote : le cœur en décide.</summary>
    public bool IsOffered(string current) => NativeMethods.bgm_update_offered(Version, Url, current);

    /// <summary>
    /// Lit la réponse de GitHub. <paramref name="package"/> : windows-setup ou windows-portable, le
    /// fichier qui convient à l'installation en place. Null si la réponse est illisible.
    /// </summary>
    public static AppUpdate? Read(string answer, string package)
    {
        var json = NativeMethods.Take(NativeMethods.bgm_update_read(answer, package));
        return json is null ? null : JsonSerializer.Deserialize<AppUpdate>(json, FileActionCatalog.Json);
    }

    /// <summary>Adresse à interroger pour connaître la dernière version.</summary>
    public static string Endpoint => Marshal.PtrToStringUTF8(NativeMethods.bgm_update_endpoint()) ?? "";
}

/// <summary>Ce que l'app retient d'un lancement à l'autre, avec ses réglages.</summary>
public interface IUpdateMemory
{
    /// <summary>Le réglage « vérifier une fois par jour ».</summary>
    bool CheckUpdates { get; }
    /// <summary>Dernière réponse reçue, en secondes depuis 1970 ; 0 si aucune.</summary>
    long LastUpdateCheck { get; set; }
    /// <summary>La version à proposer, jusqu'à ce qu'elle soit installée.</summary>
    AppUpdate? OfferedUpdate { get; set; }
    void Remember();
}

public enum UpdateStatus { Idle, Checking, UpToDate, Failed, Downloading, Installing, InstallFailed }

/// <summary>
/// Vérifie une fois par jour s'il existe une version plus récente, et la propose dans le menu de
/// l'icône et dans les réglages. Rien ne s'installe tout seul : « Mettre à jour » l'installe si
/// <paramref name="installer"/> le peut, et ouvre sinon le téléchargement dans le navigateur.
/// <paramref name="fetch"/> renvoie la réponse de GitHub, ou null s'il ne répond pas.
/// </summary>
public sealed class UpdateChecker(
    IUpdateMemory memory, string currentVersion, string package, Func<Task<string?>> fetch, IUpdateInstaller? installer = null)
{
    /// <summary>Une installation a échoué : on s'en remet au navigateur jusqu'à la prochaine vérification.</summary>
    private bool installationFailed;

    public string CurrentVersion { get; } = currentVersion;
    public UpdateStatus Status { get; private set; } = UpdateStatus.Idle;
    public AppUpdate? Available { get; private set; } = memory.OfferedUpdate is { } update && update.IsOffered(currentVersion) ? update : null;

    /// <summary>Avancement du téléchargement, de 0 à 100.</summary>
    public int Percent { get; private set; }

    /// <summary>Raison du dernier échec d'installation, pour le journal.</summary>
    public Exception? Failure { get; private set; }

    /// <summary>Une vérification, un téléchargement ou une installation est en cours.</summary>
    public bool IsBusy => Status is UpdateStatus.Checking or UpdateStatus.Downloading or UpdateStatus.Installing;

    /// <summary>« Mettre à jour » peut installer la version proposée sans passer par le navigateur.</summary>
    public bool CanInstall => !installationFailed && Available is { } update && installer?.CanInstall(update) == true;

    /// <summary>L'état ou la version proposée ont changé.</summary>
    public event Action? Changed;

    /// <summary>
    /// À appeler au lancement puis d'heure en heure : la requête elle-même ne part qu'une fois par
    /// jour, ou à l'heure suivante si le réseau manquait.
    /// </summary>
    public async Task CheckIfDue(DateTimeOffset now)
    {
        if (!memory.CheckUpdates || !NativeMethods.bgm_update_due(now.ToUnixTimeSeconds(), memory.LastUpdateCheck)) return;
        await Check(now);
        // Un échec ne s'affiche que si l'on a demandé la vérification : on réessaiera tout seul.
        if (Status == UpdateStatus.Failed) Set(UpdateStatus.Idle);
    }

    public async Task Check(DateTimeOffset now)
    {
        if (IsBusy) return;
        Set(UpdateStatus.Checking);
        var answer = await fetch();
        var latest = answer is null ? null : AppUpdate.Read(answer, package);
        if (latest is not null)
        {
            Available = latest.IsOffered(CurrentVersion) ? latest : null;
            memory.OfferedUpdate = Available;
            installationFailed = false;
        }
        if (answer is not null)
        {
            memory.LastUpdateCheck = now.ToUnixTimeSeconds();
            memory.Remember();
        }
        Set(latest is null ? UpdateStatus.Failed : UpdateStatus.UpToDate);
    }

    /// <summary>
    /// Télécharge et installe la version proposée. L'app se ferme pour lui laisser la place ; si
    /// quelque chose échoue avant, elle continue comme si de rien n'était.
    /// </summary>
    public async Task Install()
    {
        if (IsBusy || !CanInstall || Available is not { } update || !update.IsOffered(CurrentVersion)) return;
        Percent = 0;
        Set(UpdateStatus.Downloading);
        try
        {
            var path = await installer!.Download(update, new Progress<int>(percent =>
            {
                // Les rapports arrivent en différé : le dernier peut suivre la fin du téléchargement.
                if (Status != UpdateStatus.Downloading) return;
                Percent = percent;
                Changed?.Invoke();
            }));
            Set(UpdateStatus.Installing);
            await installer.Run(path);
        }
        catch (Exception error)
        {
            (Failure, installationFailed) = (error, true);
            Set(UpdateStatus.InstallFailed);
        }
    }

    private void Set(UpdateStatus status)
    {
        Status = status;
        Changed?.Invoke();
    }

    /// <summary>Ligne d'état des réglages.</summary>
    public string StatusText => Status switch
    {
        UpdateStatus.Checking => AppLanguage.Text("update.checking"),
        UpdateStatus.Failed => AppLanguage.Text("update.failed"),
        UpdateStatus.Downloading => AppLanguage.Text("update.downloading", ("version", Available?.Version ?? ""), ("percent", Percent.ToString())),
        UpdateStatus.Installing => AppLanguage.Text("update.installing", ("version", Available?.Version ?? "")),
        UpdateStatus.InstallFailed => AppLanguage.Text("update.download_failed"),
        UpdateStatus.UpToDate when Available is null => AppLanguage.Text("update.up_to_date", ("version", CurrentVersion)),
        _ => AppLanguage.Text("update.current", ("version", CurrentVersion)),
    };
}

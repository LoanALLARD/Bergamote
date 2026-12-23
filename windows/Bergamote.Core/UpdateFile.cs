using System.Security.Cryptography;

namespace Bergamote.Core;

/// <summary>Installe une version depuis l'app, quand le système et l'installation en place s'y prêtent.</summary>
public interface IUpdateInstaller
{
    bool CanInstall(AppUpdate update);
    /// <summary>Télécharge le programme d'installation et renvoie son chemin, une fois son empreinte vérifiée.</summary>
    Task<string> Download(AppUpdate update, IProgress<int> progress);
    /// <summary>Lance l'installation : l'app se ferme, puis revient dans sa nouvelle version.</summary>
    Task Run(string installer);
}

/// <summary>Le fichier d'une mise à jour, enregistré seulement s'il est exactement celui qui a été publié.</summary>
public static class UpdateFile
{
    /// <summary>L'installeur pèse environ 75 Mo ; bien au-delà, ce n'est pas lui.</summary>
    public const long MaximumSize = 512L << 20;

    /// <summary>Sans un octet pendant ce temps, le téléchargement est abandonné.</summary>
    public static readonly TimeSpan Patience = TimeSpan.FromSeconds(60);

    /// <summary>
    /// Copie <paramref name="content"/> dans <paramref name="folder"/> en calculant son empreinte.
    /// Le fichier ne prend son nom définitif, exécutable, que si elle correspond à celle que GitHub
    /// annonce ; sinon il est supprimé et l'opération échoue.
    /// </summary>
    public static async Task<string> Save(Stream content, AppUpdate update, string folder, IProgress<int>? progress = null, TimeSpan? patience = null)
    {
        if (update.Sha256 is not { Length: 64 } expected) throw new InvalidDataException("No fingerprint to check the download against.");
        Directory.CreateDirectory(folder);
        var path = Path.Combine(folder, $"Bergamote-{update.Version}-setup.exe");
        var partial = path + ".part";
        try
        {
            using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            using var stalled = new CancellationTokenSource();
            await using (var file = new FileStream(partial, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                var buffer = new byte[128 * 1024];
                var (total, percent) = (0L, -1);
                while (true)
                {
                    stalled.CancelAfter(patience ?? Patience);
                    var read = await content.ReadAsync(buffer, stalled.Token);
                    if (read == 0) break;
                    total += read;
                    if (total > MaximumSize || (update.Size > 0 && total > update.Size)) throw new InvalidDataException("The download is larger than announced.");
                    hash.AppendData(buffer, 0, read);
                    await file.WriteAsync(buffer.AsMemory(0, read), stalled.Token);
                    var reached = update.Size > 0 ? (int)(total * 100 / update.Size) : 0;
                    if (reached == percent) continue;
                    percent = reached;
                    progress?.Report(percent);
                }
            }
            var actual = Convert.ToHexString(hash.GetHashAndReset());
            if (!actual.Equals(expected, StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException("The download does not match its fingerprint.");
            File.Move(partial, path, overwrite: true);
            return path;
        }
        catch
        {
            Discard(partial);
            throw;
        }
    }

    /// <summary>
    /// Efface les fichiers de <paramref name="folder"/> écrits avant <paramref name="limit"/> (UTC) : les
    /// installeurs qui ont déjà servi, jamais celui qu'on est en train de télécharger. Le dossier reste :
    /// un téléchargement peut s'y ouvrir à tout moment.
    /// </summary>
    public static void DiscardOlderThan(string folder, DateTime limit)
    {
        if (!Directory.Exists(folder)) return;
        foreach (var file in Directory.GetFiles(folder))
        {
            if (File.GetLastWriteTimeUtc(file) < limit) Discard(file);
        }
    }

    private static void Discard(string file)
    {
        try
        {
            File.Delete(file);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            // Encore utilisé, ou déjà parti : ce sera pour le prochain lancement.
        }
    }
}

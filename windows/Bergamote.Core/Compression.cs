namespace Bergamote.Core;

/// <summary>
/// Vidéo à produire : dimensions et débits (bits par seconde ; pas de son si <c>AudioBitrate</c> est
/// nul). Le calcul vient du cœur partagé (core/src/video.rs).
/// </summary>
public readonly record struct VideoPlan(int Width, int Height, int VideoBitrate, int AudioBitrate)
{
    /// <summary>
    /// Pour une image à l'endroit de <paramref name="width"/> × <paramref name="height"/> ; null s'il
    /// n'y a rien à gagner. Cadence, durée (secondes) et taille (octets) : 0 si elles sont inconnues.
    /// </summary>
    public static VideoPlan? For(int width, int height, double frameRate, double duration, long size, bool hasAudio, string level)
    {
        Span<uint> plan = stackalloc uint[4];
        return NativeMethods.bgm_video_plan((uint)Math.Max(width, 0), (uint)Math.Max(height, 0), frameRate, duration, (ulong)Math.Max(size, 0), hasAudio, level, plan)
            ? new VideoPlan((int)plan[0], (int)plan[1], (int)plan[2], (int)plan[3])
            : null;
    }

    /// <summary>Durée, en secondes, au-delà de laquelle l'encodeur de Windows tient le débit demandé.</summary>
    public const double SettlingTime = 15;

    /// <summary>
    /// Débit d'image à redemander quand le fichier obtenu (<paramref name="bytes"/>, pour
    /// <paramref name="duration"/> secondes) dépasse nettement ce plan, ou null s'il convient. Sur
    /// quelques secondes, l'encodeur de Windows n'a pas le temps de se régler et peut doubler le débit
    /// demandé, <paramref name="asked"/> ; au-delà de <see cref="SettlingTime"/>, il le tient.
    /// </summary>
    public int? Corrected(int asked, long bytes, double duration)
    {
        if (duration is <= 0 or >= SettlingTime) return null;
        var wanted = (double)VideoBitrate + AudioBitrate;
        var obtained = bytes * 8 / duration;
        return obtained <= wanted * 1.15 ? null : Math.Max(100_000, (int)(asked * wanted / obtained));
    }

    /// <summary>La vidéo produite est-elle à garder ? Au moins un dixième de moins que l'original (tailles en octets).</summary>
    public static bool IsWorthwhile(long before, long after) => NativeMethods.bgm_video_worthwhile((ulong)Math.Max(before, 0), (ulong)Math.Max(after, 0));
}

/// <summary>Avancement d'une compression : fichier en cours, à partir de 0, et part accomplie de l'ensemble.</summary>
public readonly record struct CompressionProgress(int Index, double Fraction)
{
    /// <summary>« 42 % · encore 2 min »</summary>
    public string Text(TimeSpan elapsed) => NativeMethods.Take(NativeMethods.bgm_progress_text(Fraction, elapsed.TotalSeconds)) ?? "";
}

/// <summary>Ce qu'une compression a produit, et le poids des fichiers avant et après.</summary>
public sealed record CompressionReport(IReadOnlyList<string> Outputs, long Before, long After)
{
    /// <summary>« 184 Mo → 41 Mo », ou null si rien n'a été produit.</summary>
    public string? Saving => Outputs.Count == 0
        ? null
        : NativeMethods.Take(NativeMethods.bgm_saving_text((ulong)Math.Max(Before, 0), (ulong)Math.Max(After, 0)));
}

/// <summary>
/// Compresse des fichiers l'un après l'autre en rendant compte de l'avancement, chacun comptant selon
/// son poids. Annulée, elle abandonne le fichier en cours ; ceux déjà créés restent.
/// </summary>
public static class CompressionQueue
{
    /// <param name="compress">Compresse un fichier et renvoie le résultat, ou null s'il n'y a rien à gagner.</param>
    public static async Task<CompressionReport> Run(
        IReadOnlyList<string> paths, Func<string, Action<double>, CancellationToken, Task<string?>> compress,
        Action<CompressionProgress> progress, CancellationToken cancellation)
    {
        var sizes = paths.Select(path => Math.Max(new FileInfo(path) is { Exists: true } file ? file.Length : 0, 1)).ToList();
        var total = (double)sizes.Sum();
        var (done, before, after) = (0.0, 0L, 0L);
        var outputs = new List<string>();
        for (var index = 0; index < paths.Count; index++)
        {
            cancellation.ThrowIfCancellationRequested();
            var (current, start, weight) = (index, done / total, sizes[index] / total);
            progress(new CompressionProgress(current, start));
            var output = await compress(paths[index], fraction => progress(new CompressionProgress(current, start + weight * Math.Clamp(fraction, 0, 1))), cancellation);
            if (output is not null)
            {
                outputs.Add(output);
                before += sizes[index];
                after += new FileInfo(output).Length;
            }
            done += sizes[index];
        }
        return new CompressionReport(outputs, before, after);
    }
}

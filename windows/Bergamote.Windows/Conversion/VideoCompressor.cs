using System.Runtime.InteropServices;
using Bergamote.Core;
using Windows.Media.Editing;
using Windows.Media.MediaProperties;
using Windows.Media.Transcoding;
using Windows.Storage;

namespace Bergamote.Desktop.Conversion;

/// <summary>
/// Compresse une vidéo avec les encodeurs livrés avec Windows : image à l'endroit, réduite,
/// réencodée en H.264 et AAC dans un fichier MP4. La taille et les débits viennent du cœur partagé.
/// Les métadonnées de l'original (lieu, appareil) ne sont pas recopiées.
/// </summary>
internal static class VideoCompressor
{
    /// <summary>Formats que Windows ouvre sans extension. WebM et AV1 dépendent du Microsoft Store.</summary>
    public static readonly IReadOnlyList<string> Formats = ["mp4", "mov", "avi", "wmv", "mkv", "3gp", "mpeg", "mts"];

    // Propriétés de l'Explorateur : l'image telle qu'elle est enregistrée, et la rotation à lui appliquer.
    private const string FrameWidth = "System.Video.FrameWidth";
    private const string FrameHeight = "System.Video.FrameHeight";
    private const string FrameRate = "System.Video.FrameRate";
    private const string Orientation = "System.Video.Orientation";

    /// <summary>
    /// Écrit la vidéo compressée dans <paramref name="output"/>. Faux, sans rien écrire, s'il n'y a
    /// rien à gagner. <paramref name="progress"/> reçoit la part accomplie, de 0 à 1.
    /// </summary>
    public static async Task<bool> Compress(string path, string output, string level, Action<double> progress, CancellationToken cancellation)
    {
        MediaClip clip;
        IDictionary<string, object> properties;
        try
        {
            var source = await StorageFile.GetFileFromPathAsync(path);
            properties = await source.Properties.RetrievePropertiesAsync([FrameWidth, FrameHeight, FrameRate, Orientation]);
            clip = await MediaClip.CreateFromFileAsync(source);
        }
        catch (Exception error) when (error is COMException or IOException or ArgumentException or InvalidOperationException or UnauthorizedAccessException)
        {
            ErrorLog.Write(error);
            throw Unreadable(path);
        }

        int Number(string name) => properties.TryGetValue(name, out var value) && value is uint number ? (int)number : 0;
        var encoded = clip.GetVideoEncodingProperties();
        var (width, height) = (Number(FrameWidth), Number(FrameHeight));
        if (width == 0 || height == 0) (width, height) = ((int)encoded.Width, (int)encoded.Height);
        // Un téléphone filme souvent couché, avec une rotation d'un quart de tour.
        if (Number(Orientation) is 90 or 270) (width, height) = (height, width);
        // La propriété est en images par millier de secondes.
        var rate = Number(FrameRate) / 1000.0;
        if (rate <= 0 && encoded.FrameRate.Denominator > 0) rate = (double)encoded.FrameRate.Numerator / encoded.FrameRate.Denominator;

        var plan = VideoPlan.For(width, height, rate, clip.OriginalDuration.TotalSeconds, new FileInfo(path).Length, clip.EmbeddedAudioTracks.Count > 0, level);
        if (plan is not { } target) return false;

        try
        {
            // Un clip très court peut demander un second essai, à un débit corrigé : il est vite refait.
            var asked = target.VideoBitrate;
            // Un second essai ne fait pas reculer l'avancement déjà annoncé.
            var furthest = 0.0;
            void Forward(double fraction)
            {
                if (fraction <= furthest) return;
                furthest = fraction;
                progress(fraction);
            }
            for (var attempt = 1; ; attempt++)
            {
                await Encode(path, output, target, asked, rate > 0 ? rate : 30, Forward, cancellation);
                var bytes = new FileInfo(output).Length;
                DebugLog.Write($"video: attempt {attempt}, asked {asked / 1000} kbit/s, got {bytes} bytes for {clip.OriginalDuration.TotalSeconds:F1} s");
                if (attempt == 3 || target.Corrected(asked, bytes, clip.OriginalDuration.TotalSeconds) is not { } corrected) return true;
                asked = corrected;
            }
        }
        catch (COMException error)
        {
            ErrorLog.Write(error);
            throw Unreadable(path);
        }
    }

    /// <summary>
    /// Encode la vidéo à ce débit d'image. Tout est recréé à chaque appel : une composition déjà
    /// encodée ignore un profil modifié et redonne le même fichier.
    /// </summary>
    private static async Task Encode(string path, string output, VideoPlan target, int bitrate, double rate, Action<double> progress, CancellationToken cancellation)
    {
        var profile = MediaEncodingProfile.CreateMp4(VideoEncodingQuality.HD720p);
        profile.Video.Width = (uint)target.Width;
        profile.Video.Height = (uint)target.Height;
        profile.Video.Bitrate = (uint)bitrate;
        profile.Video.ProfileId = H264ProfileIds.High;
        profile.Video.FrameRate.Numerator = (uint)Math.Round(rate * 1000);
        profile.Video.FrameRate.Denominator = 1000;
        profile.Audio = target.AudioBitrate > 0 ? AudioEncodingProperties.CreateAac(48_000, 2, (uint)target.AudioBitrate) : null;

        // Une composition d'un seul plan : Windows y applique la rotation, la mise à l'échelle et les couleurs.
        var composition = new MediaComposition();
        composition.Clips.Add(await MediaClip.CreateFromFileAsync(await StorageFile.GetFileFromPathAsync(path)));
        var folder = await StorageFolder.GetFolderFromPathAsync(Path.GetDirectoryName(output)!);
        var destination = await folder.CreateFileAsync(Path.GetFileName(output), CreationCollisionOption.ReplaceExisting);
        var reason = await composition.RenderToFileAsync(destination, MediaTrimmingPreference.Precise, profile)
            .AsTask(cancellation, new Reports(percent => progress(percent / 100)));
        cancellation.ThrowIfCancellationRequested();
        if (reason == TranscodeFailureReason.None) return;
        ErrorLog.Write($"Video: {reason} for {Path.GetExtension(path)}");
        throw reason == TranscodeFailureReason.CodecNotFound
            ? Unreadable(path)
            : new ConversionException(AppLanguage.Text("error.write_failed", ("name", Path.GetFileName(path))));
    }

    private static ConversionException Unreadable(string path) =>
        new(AppLanguage.Text("error.video_unreadable", ("system", "Windows"), ("name", Path.GetFileName(path))));

    /// <summary>Transmet chaque rapport aussitôt, sur le fil qui l'émet.</summary>
    private sealed class Reports(Action<double> report) : IProgress<double>
    {
        public void Report(double value) => report(value);
    }
}

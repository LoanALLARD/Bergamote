using System.Runtime.InteropServices.WindowsRuntime;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Bergamote.Core;
using Bergamote.Desktop;
using Bergamote.Desktop.Conversion;
using Windows.Graphics.Imaging;
using Windows.Media.Editing;
using Windows.Storage;

namespace Bergamote.Windows.Tests;

/// <summary>
/// Compression de vidéos sur tests/media/portrait.mov, commune aux trois systèmes : 1,5 s filmée « au
/// téléphone », 1280 × 720 avec une rotation, donc 720 × 1280 à l'endroit ; haut rouge, bas bleu, du
/// son, et un lieu dans ses métadonnées.
/// </summary>
public sealed class VideoTests : IDisposable
{
    private readonly string folder = Directory.CreateTempSubdirectory("bergamote-video-").FullName;
    private readonly string video;
    private readonly WindowsFileConverter converter = new();

    public VideoTests()
    {
        AppLanguage.Apply("fr");
        video = Path.Combine(folder, "vacances.mov");
        File.Copy(Path.Combine(AppContext.BaseDirectory, "media", "portrait.mov"), video);
    }

    public void Dispose() => Directory.Delete(folder, recursive: true);

    private static FileChoice Level(string id)
    {
        var actions = FileActionCatalog.Actions(WheelKind.Tools, [FileActionCatalog.InputForPath("film.mov")], WindowsFileConverter.Abilities);
        return Assert.Single(actions).Options!.Single(option => option.Id == id);
    }

    /// <summary>Couleur (r, v, b) d'un point, en fractions de l'image telle qu'un lecteur l'affiche.</summary>
    private static async Task<(int R, int G, int B)> Color(MediaClip clip, int width, int height, double x, double y)
    {
        var composition = new MediaComposition();
        composition.Clips.Add(clip);
        using var image = await composition.GetThumbnailAsync(TimeSpan.FromSeconds(0.5), width, height, VideoFramePrecision.NearestFrame);
        var decoder = await BitmapDecoder.CreateAsync(image);
        var data = (await decoder.GetPixelDataAsync(
            BitmapPixelFormat.Rgba8, BitmapAlphaMode.Ignore, new BitmapTransform(), ExifOrientationMode.IgnoreExifOrientation, ColorManagementMode.DoNotColorManage)).DetachPixelData();
        var offset = ((int)(decoder.PixelHeight * y) * (int)decoder.PixelWidth + (int)(decoder.PixelWidth * x)) * 4;
        return (data[offset], data[offset + 1], data[offset + 2]);
    }

    [Fact]
    public async Task TheCompressedVideoIsSmallerUprightAndClean()
    {
        var seen = new List<double>();
        var report = await converter.Compress([video], Level("strong"), progress => { lock (seen) seen.Add(progress.Fraction); }, CancellationToken.None);
        var output = Assert.Single(report.Outputs);
        Assert.Equal(Path.Combine(folder, "vacances (compressé).mp4"), output);
        // Même sur 1,5 s, où l'encodeur dépasse d'abord le débit demandé (1,08 Mbit/s, soit 200 Ko).
        Assert.InRange(report.After, 50_000, 270_000);

        var file = await StorageFile.GetFileFromPathAsync(output);
        var clip = await MediaClip.CreateFromFileAsync(file);
        var encoded = clip.GetVideoEncodingProperties();
        Assert.Equal((480u, 854u, "H264"), (encoded.Width, encoded.Height, encoded.Subtype));
        Assert.InRange((double)encoded.FrameRate.Numerator / encoded.FrameRate.Denominator, 29, 31);
        Assert.InRange(clip.OriginalDuration.TotalSeconds, 1.3, 1.8);
        Assert.Single(clip.EmbeddedAudioTracks);

        var top = await Color(clip.Clone(), 480, 854, 0.1, 0.1);
        var bottom = await Color(clip.Clone(), 480, 854, 0.1, 0.95);
        Assert.True(top is { R: > 180, B: < 80 }, $"haut rouge : {top}");
        Assert.True(bottom is { B: > 180, R: < 80 }, $"bas bleu : {bottom}");
        // L'image occupe tout le cadre : pas de bandes noires sur les côtés.
        var edge = await Color(clip.Clone(), 480, 854, 0.01, 0.1);
        Assert.True(edge.R > 180, $"bord gauche : {edge}");

        // Le lieu de tournage n'est pas recopié.
        static bool Mentions(string path) => System.Text.Encoding.Latin1.GetString(File.ReadAllBytes(path)).Contains("+48.8584");
        Assert.True(Mentions(video) && !Mentions(output));

        Assert.True(seen.Count >= 2 && seen.SequenceEqual(seen.Order()), string.Join(" ", seen));
        // Déjà compressée : rien à gagner, aucun fichier.
        Assert.Empty((await converter.Compress([output], Level("strong"), _ => { }, CancellationToken.None)).Outputs);
        Assert.Equal(2, Directory.GetFiles(folder).Length);
    }

    [Fact]
    public async Task TheDefaultLevelLightensEvenAShortClip()
    {
        var report = await converter.Compress([video], Level("medium"), _ => { }, CancellationToken.None);
        Assert.Single(report.Outputs);
        // Sur 1,5 s, l'encodeur ne descend pas sous 3,5 Mbit/s environ, quel que soit le débit demandé :
        // 950 Ko au premier essai, autour de 700 une fois le débit corrigé, pour 984 au départ.
        Assert.InRange(report.After, 200_000, 780_000);
    }

    [Fact]
    public async Task CancellingLeavesNothingBehind()
    {
        using var cancellation = new CancellationTokenSource();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => converter.Compress([video], Level("light"), progress =>
        {
            if (progress.Fraction >= 0) cancellation.CancelAfter(30);
        }, cancellation.Token));
        Assert.Equal([video], Directory.GetFiles(folder));
    }

    [Fact]
    public async Task ABrokenVideoSaysSo()
    {
        var broken = Path.Combine(folder, "abîmée.mp4");
        File.WriteAllText(broken, "pas une vidéo");
        var error = await Assert.ThrowsAsync<ConversionException>(() => converter.Compress([broken], Level("medium"), _ => { }, CancellationToken.None));
        Assert.Equal("Windows ne sait pas lire la vidéo « abîmée.mp4 »", error.Message);
    }

    [Fact]
    public async Task TheWindowShowsProgressThenTheResult()
    {
        var failure = await StaTask.Run(() =>
        {
            AppLanguage.Apply("fr");
            try
            {
                var window = new CompressionWindow([@"C:\films\a.mov", @"C:\films\b.mov"]);
                window.Show();
                window.UpdateLayout();
                static IEnumerable<T> Inside<T>(DependencyObject parent) where T : DependencyObject =>
                    LogicalTreeHelper.GetChildren(parent).OfType<DependencyObject>().SelectMany(child => (child is T match ? new[] { match } : []).Concat(Inside<T>(child)));
                var detail = Inside<TextBlock>(window).Single(text => AutomationProperties.GetAutomationId(text) == "detail");
                var bar = Inside<ProgressBar>(window).Single();
                Assert.Equal(("Compresser 2 fichiers", "Préparation…"), (window.Title, detail.Text));
                window.Update(new CompressionProgress(1, 0.6));
                Assert.StartsWith("Fichier 2 sur 2 · 60", detail.Text);
                // Un rapport en retard ne fait pas reculer la barre.
                window.Update(new CompressionProgress(0, 0.2));
                Assert.Equal(0.6, bar.Value);
                Assert.True(window.Left > SystemParameters.WorkArea.Width / 2 && window.Top > SystemParameters.WorkArea.Height / 2, "en bas à droite");
                return (Exception?)null;
            }
            catch (Exception error)
            {
                return error;
            }
            finally
            {
                // La fenêtre encore ouverte est détruite avec son fil : sinon Windows lui envoie des
                // messages après la fin du test, et fait tomber les suivants.
                System.Windows.Threading.Dispatcher.CurrentDispatcher.InvokeShutdown();
            }
        });
        if (failure is not null) throw new Xunit.Sdk.XunitException(failure.ToString());
    }
}

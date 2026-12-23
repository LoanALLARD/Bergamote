using System.Text;
using Bergamote.Core;
using PdfSharp.Drawing;
using PdfSharp.Pdf.IO;
using SharpPdf = PdfSharp.Pdf.PdfDocument;

namespace Bergamote.Desktop.Conversion;

public sealed class ConversionException(string message) : Exception(message);

/// <summary>
/// Les opérations du camembert sous Windows. Les originaux ne sont jamais modifiés : chaque
/// résultat est un nouveau fichier, posé à côté de l'original (ou dans <see cref="OutputDirectory"/>),
/// sans jamais écraser un fichier existant. Mêmes réglages que l'app Mac.
/// </summary>
public sealed class WindowsFileConverter
{
    /// <summary>
    /// Ce que l'app sait faire, déclaré au cœur : il ne propose que ces parts. Les formats écrits
    /// sont ceux des encodeurs livrés avec Windows ; HEIC, WEBP et AVIF restent lisibles si leurs
    /// extensions d'images sont installées.
    /// </summary>
    public static readonly PlatformAbilities Abilities = new(
        ["png", "jpeg", "tiff", "gif", "bmp"],
        ["convert_images", "render_pages", "extract_text", "ocr", "compress", "compress_video", "resize", "strip_metadata", "merge_pdf"],
        VideoCompressor.Formats);

    public string? OutputDirectory { get; init; }
    public double ImageQuality { get; init; } = 0.85;
    public double CompressionQuality { get; init; } = 0.6;
    public int CompressionMaxPixelSize { get; init; } = 2560;
    public double RenderDpi { get; init; } = 150;

    /// <summary>
    /// Exécute l'action et renvoie les fichiers créés. <paramref name="choice"/> est le choix du
    /// sous-anneau (niveau de compression) ; sans lui, celui par défaut de l'action.
    /// <paramref name="edit"/> : les réglages de l'écran « Redimensionner ». Une compression qui ne
    /// gagne rien ne produit rien, pas plus qu'une image que les réglages laisseraient telle quelle.
    /// </summary>
    public IReadOnlyList<string> Perform(FileAction action, IReadOnlyList<string> paths, FileChoice? choice = null, ImageEdit? edit = null)
    {
        if (OutputDirectory is not null) Directory.CreateDirectory(OutputDirectory);
        choice ??= action.Choice(null);
        return action.Operation switch
        {
            FileOperation.ConvertImages => paths.Select(path => ConvertImage(path, FormatOf(action))).ToList(),
            FileOperation.RenderPages => paths.SelectMany(path => RenderPages(path, FormatOf(action))).ToList(),
            FileOperation.ExtractText => paths.Select(ExtractText).ToList(),
            FileOperation.Compress => paths.Select(path => Compress(path, choice)).OfType<string>().ToList(),
            FileOperation.Resize => paths.Select(path => Resize(path, edit ?? ImageEdit.None)).OfType<string>().ToList(),
            FileOperation.StripMetadata => paths.Select(StripMetadata).ToList(),
            FileOperation.MergePdf => [MergeIntoPdf(paths)],
            _ => throw Unavailable(action.Title),
        };
    }

    private static string FormatOf(FileAction action) => action.Format ?? throw Unavailable(action.Title);

    private static ConversionException Unavailable(string title) =>
        new(AppLanguage.Text("error.unavailable", ("title", title), ("system", "Windows")));

    private string Output(string source, string suffix, string extension) =>
        OutputPath.Unique(source, suffix, extension, OutputDirectory);

    // MARK: Images

    public string ConvertImage(string path, string format)
    {
        var image = ImageCodec.Load(path);
        var output = Output(path, "", format);
        ImageCodec.Save(image, output, format, ImageQuality);
        return output;
    }

    /// <summary>
    /// Recadre l'image sur le cadre choisi puis la ramène à la taille saisie, sans jamais
    /// l'agrandir, dans son format d'origine. L'orientation est appliquée aux pixels.
    /// </summary>
    public string? Resize(string path, ImageEdit edit)
    {
        var image = ImageCodec.Load(path);
        var plan = edit.Plan(image.PixelWidth, image.PixelHeight);
        if (!plan.Changes) return null;
        var kept = ImageCodec.Crop(image, plan.X, plan.Y, plan.CropWidth, plan.CropHeight);
        var result = (plan.Width, plan.Height) == (plan.CropWidth, plan.CropHeight) ? kept : ImageCodec.Scale(kept, plan.Width, plan.Height);
        return SaveLikeSource(result, path, plan.Suffix);
    }

    /// <summary>
    /// Écrit l'image dans le format de l'original quand Windows sait l'écrire, avec la même
    /// extension (« .jpg », « .tif ») ; sinon en PNG s'il y a de la transparence, en JPEG autrement.
    /// </summary>
    private string SaveLikeSource(System.Windows.Media.Imaging.BitmapSource image, string path, string suffix)
    {
        var original = FileActionCatalog.InputForPath(path).Format;
        var kept = Abilities.Writable.Contains(original);
        var format = kept ? original : ImageCodec.HasAlpha(image) ? "png" : "jpeg";
        var output = Output(path, suffix, kept ? Path.GetExtension(path).TrimStart('.') : format);
        ImageCodec.Save(image, output, format, ImageQuality);
        return output;
    }

    /// <summary>
    /// Compresse des vidéos (et des images, au même niveau) en rendant compte de l'avancement.
    /// Annulable : le fichier en cours est abandonné, ceux déjà créés restent.
    /// </summary>
    public Task<CompressionReport> Compress(
        IReadOnlyList<string> paths, FileChoice? choice, Action<CompressionProgress> progress, CancellationToken cancellation) =>
        CompressionQueue.Run(paths, async (path, report, token) => FileActionCatalog.InputForPath(path).Category == FileCategory.Video
            ? await CompressVideo(path, choice, report, token)
            : await StaTask.Run(() => Compress(path, choice)), progress, cancellation);

    /// <summary>
    /// La vidéo est encodée à l'écart, puis posée à côté de l'original une fois complète : on ne voit
    /// jamais un fichier à moitié écrit. Null si la compression ne gagne rien.
    /// </summary>
    private async Task<string?> CompressVideo(string path, FileChoice? choice, Action<double> progress, CancellationToken cancellation)
    {
        // Pas le dossier temporaire du système : son chemin abrégé (« NOM~1 ») gêne les API de Windows.
        var workshop = Path.Combine(Path.GetDirectoryName(ErrorLog.FilePath)!, "videos");
        Directory.CreateDirectory(workshop);
        var temporary = Path.Combine(workshop, $"{Guid.NewGuid():N}.mp4");
        try
        {
            if (!await VideoCompressor.Compress(path, temporary, choice?.Id ?? "medium", progress, cancellation)
                || !VideoPlan.IsWorthwhile(new FileInfo(path).Length, new FileInfo(temporary).Length))
            {
                return null;
            }
            var output = Output(path, choice?.Suffix ?? AppLanguage.Text("suffix.compressed"), "mp4");
            File.Move(temporary, output);
            return output;
        }
        finally
        {
            try { File.Delete(temporary); }
            catch (IOException) { }   // encore tenu par l'encodeur annulé : effacé au prochain lancement
            catch (UnauthorizedAccessException) { }
        }
    }

    /// <summary>
    /// Réduit à 2560 px au plus et réencode (JPEG, ou PNG s'il y a de la transparence) ; un niveau
    /// de compression choisi dans le sous-anneau fixe une autre taille et une autre qualité.
    /// </summary>
    public string? Compress(string path, FileChoice? choice = null)
    {
        if (FileActionCatalog.InputForPath(path).Category == FileCategory.Pdf)
        {
            throw Unavailable(AppLanguage.Text("action.compress"));
        }
        var image = ImageCodec.Resize(ImageCodec.Load(path), choice?.MaxSide ?? CompressionMaxPixelSize);
        var format = ImageCodec.HasAlpha(image) ? "png" : "jpeg";
        var output = Output(path, choice?.Suffix ?? AppLanguage.Text("suffix.compressed"), format);
        ImageCodec.Save(image, output, format, choice?.Quality / 100.0 ?? CompressionQuality);
        if (new FileInfo(output).Length >= new FileInfo(path).Length)
        {
            File.Delete(output);
            return null;
        }
        return output;
    }

    /// <summary>
    /// Retire EXIF, GPS, IPTC et XMP en réécrivant l'image ; l'orientation est appliquée aux
    /// pixels pour que la photo reste à l'endroit. Pour un PDF : auteur, titre, métadonnées XMP.
    /// </summary>
    public string StripMetadata(string path)
    {
        var input = FileActionCatalog.InputForPath(path);
        if (input.Category == FileCategory.Pdf)
        {
            var output = Output(path, AppLanguage.Text("suffix.no_metadata"), "pdf");
            using var document = PdfFiles.Open(path, PdfDocumentOpenMode.Modify);
            document.Info.Elements.Clear();
            document.Internals.Catalog.Elements.Remove("/Metadata");
            document.Save(output);
            return output;
        }
        var image = ImageCodec.Load(path);
        var format = Abilities.Writable.Contains(input.Format) ? input.Format : ImageCodec.HasAlpha(image) ? "png" : "jpeg";
        var result = Output(path, AppLanguage.Text("suffix.no_metadata"), format);
        ImageCodec.Save(image, result, format, quality: 0.95);
        return result;
    }

    // MARK: PDF

    /// <summary>PDF et images assemblés dans l'ordre du glisser, une page par image.</summary>
    public string MergeIntoPdf(IReadOnlyList<string> paths)
    {
        if (paths.Count == 0) throw new ConversionException(AppLanguage.Text("error.nothing_to_merge"));
        using var merged = new SharpPdf();
        foreach (var path in paths)
        {
            switch (FileActionCatalog.InputForPath(path).Category)
            {
                case FileCategory.Pdf:
                    using (var source = PdfFiles.Open(path, PdfDocumentOpenMode.Import))
                    {
                        foreach (var page in source.Pages) merged.AddPage(page);
                    }
                    break;
                case FileCategory.Image:
                    AddImagePage(merged, path);
                    break;
                default:
                    throw new ConversionException(AppLanguage.Text("error.merge_unsupported", ("name", Path.GetFileName(path))));
            }
        }
        var output = Output(paths[0], paths.Count > 1 ? AppLanguage.Text("suffix.merged") : "", "pdf");
        merged.Save(output);
        return output;
    }

    private void AddImagePage(SharpPdf document, string path)
    {
        // Image redressée et réencodée par WPF : tous les formats lisibles par Windows passent.
        var image = ImageCodec.Load(path);
        using var stream = new MemoryStream();
        ImageCodec.Write(image, stream, ImageCodec.HasAlpha(image) ? "png" : "jpeg", ImageQuality);
        stream.Position = 0;
        using var picture = XImage.FromStream(stream);
        var page = document.AddPage();
        page.Width = XUnit.FromPoint(picture.PointWidth);
        page.Height = XUnit.FromPoint(picture.PointHeight);
        using var graphics = XGraphics.FromPdfPage(page);
        graphics.DrawImage(picture, 0, 0, picture.PointWidth, picture.PointHeight);
    }

    /// <summary>Chaque page en image, 150 ppp ; « -p2 », « -p3 »… quand il y a plusieurs pages.</summary>
    public IReadOnlyList<string> RenderPages(string path, string format)
    {
        var document = PdfRendering.Open(path);
        var outputs = new List<string>();
        for (uint index = 0; index < document.PageCount; index++)
        {
            var image = PdfRendering.Render(document, index, RenderDpi);
            var output = Output(path, document.PageCount > 1 ? $"-p{index + 1}" : "", format);
            ImageCodec.Save(image, output, format, ImageQuality);
            outputs.Add(output);
        }
        return outputs;
    }

    // MARK: Texte

    public string ExtractText(string path)
    {
        var text = TextExtraction.Text(path);
        var output = Output(path, "", "txt");
        File.WriteAllText(output, text, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        return output;
    }
}

internal static class PdfFiles
{
    public static SharpPdf Open(string path, PdfDocumentOpenMode mode)
    {
        try
        {
            return PdfReader.Open(path, mode);
        }
        catch (Exception error) when (error is not ConversionException)
        {
            throw new ConversionException(AppLanguage.Text("error.open_failed", ("name", Path.GetFileName(path)), ("reason", error.Message)));
        }
    }
}

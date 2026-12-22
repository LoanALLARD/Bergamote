using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Bergamote.Core;

namespace Bergamote.Desktop.Conversion;

/// <summary>Lecture et écriture d'images avec WIC (via WPF), sans dépendance externe.</summary>
internal static class ImageCodec
{
    /// <summary>Première image du fichier, redressée selon son orientation EXIF.</summary>
    public static BitmapSource Load(string path)
    {
        try
        {
            using var stream = File.OpenRead(path);
            var decoder = BitmapDecoder.Create(stream, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad);
            var image = Oriented(decoder.Frames[0]);
            image.Freeze();
            return image;
        }
        catch (Exception error) when (error is NotSupportedException or FileFormatException or ArgumentException
                                          or System.Runtime.InteropServices.COMException)
        {
            var extension = Path.GetExtension(path).TrimStart('.').ToLowerInvariant();
            // Noms des extensions tels qu'ils apparaissent dans le Microsoft Store.
            var missing = extension switch
            {
                "heic" or "heif" => "HEIF Image Extensions",
                "avif" => "AV1 Video Extension",
                "webp" => "WebP Image Extensions",
                _ => null,
            };
            var name = Path.GetFileName(path);
            throw new ConversionException(missing is null
                ? AppLanguage.Text("error.unreadable", ("name", name))
                : AppLanguage.Text("error.install_extension", ("name", name), ("extension", missing)));
        }
    }

    public static void Save(BitmapSource image, string path, string format, double quality)
    {
        try
        {
            using var stream = new FileStream(path, FileMode.CreateNew, FileAccess.Write);
            Write(image, stream, format, quality);
        }
        catch
        {
            TryDelete(path);
            throw;
        }
    }

    /// <summary>JPEG et BMP n'ont pas de transparence : on aplatit sur du blanc plutôt que sur du noir.</summary>
    public static void Write(BitmapSource image, Stream stream, string format, double quality)
    {
        if (format is "jpeg" or "bmp" && HasAlpha(image)) image = FlattenOnWhite(image);
        BitmapEncoder encoder = format switch
        {
            "png" => new PngBitmapEncoder(),
            "jpeg" => new JpegBitmapEncoder { QualityLevel = Math.Clamp((int)Math.Round(quality * 100), 1, 100) },
            "tiff" => new TiffBitmapEncoder { Compression = TiffCompressOption.Lzw },
            "gif" => new GifBitmapEncoder(),
            "bmp" => new BmpBitmapEncoder(),
            _ => throw new ConversionException(AppLanguage.Text("error.unsupported_output", ("system", "Windows"), ("format", format.ToUpperInvariant()))),
        };
        encoder.Frames.Add(BitmapFrame.Create(image));
        encoder.Save(stream);
    }

    public static bool HasAlpha(BitmapSource image)
    {
        var format = image.Format;
        if (format == PixelFormats.Bgra32 || format == PixelFormats.Pbgra32 || format == PixelFormats.Rgba64
            || format == PixelFormats.Prgba64 || format == PixelFormats.Rgba128Float || format == PixelFormats.Prgba128Float)
        {
            return true;
        }
        return image.Palette?.Colors.Any(color => color.A < 0xFF) == true;
    }

    /// <summary>Réduction de qualité (bicubique) pour que le plus grand côté tienne dans <paramref name="maxPixelSize"/>.</summary>
    public static BitmapSource Resize(BitmapSource image, int maxPixelSize)
    {
        var largest = Math.Max(image.PixelWidth, image.PixelHeight);
        if (largest <= maxPixelSize) return image;
        var scale = (double)maxPixelSize / largest;
        var width = Math.Max(1, (int)Math.Round(image.PixelWidth * scale));
        var height = Math.Max(1, (int)Math.Round(image.PixelHeight * scale));
        // Le rendu a toujours une couche alpha : une image opaque doit le rester (JPEG, pas PNG).
        return HasAlpha(image) ? Draw(image, width, height, background: null) : Opaque(Draw(image, width, height, Brushes.White));
    }

    /// <summary>Image redessinée à la taille donnée (bicubique), opaque si elle l'était.</summary>
    public static BitmapSource Scale(BitmapSource image, int width, int height) =>
        HasAlpha(image) ? Draw(image, width, height, background: null) : Opaque(Draw(image, width, height, Brushes.White));

    /// <summary>La zone donnée de l'image, en pixels.</summary>
    public static BitmapSource Crop(BitmapSource image, int x, int y, int width, int height)
    {
        var cropped = new CroppedBitmap(image, new Int32Rect(x, y, width, height));
        cropped.Freeze();
        return cropped;
    }

    private static BitmapSource FlattenOnWhite(BitmapSource image) =>
        Opaque(Draw(image, image.PixelWidth, image.PixelHeight, Brushes.White));

    private static BitmapSource Opaque(BitmapSource image)
    {
        var opaque = new FormatConvertedBitmap(image, PixelFormats.Bgr24, null, 0);
        opaque.Freeze();
        return opaque;
    }

    private static BitmapSource Draw(BitmapSource image, int width, int height, Brush? background)
    {
        var visual = new DrawingVisual();
        RenderOptions.SetBitmapScalingMode(visual, BitmapScalingMode.HighQuality);
        using (var context = visual.RenderOpen())
        {
            var area = new Rect(0, 0, width, height);
            if (background is not null) context.DrawRectangle(background, null, area);
            context.DrawImage(image, area);
        }
        var target = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
        target.Render(visual);
        target.Freeze();
        return target;
    }

    /// <summary>Applique l'orientation EXIF (1 à 8) aux pixels.</summary>
    private static BitmapSource Oriented(BitmapFrame frame)
    {
        var orientation = 1;
        try
        {
            if (frame.Metadata is BitmapMetadata metadata && metadata.GetQuery("System.Photo.Orientation") is ushort value)
            {
                orientation = value;
            }
        }
        catch (Exception error) when (error is NotSupportedException or InvalidOperationException or ArgumentException)
        {
            // Format sans métadonnées lisibles : image telle quelle.
        }
        var (angle, mirror) = orientation switch
        {
            2 => (0, true),
            3 => (180, false),
            4 => (180, true),
            5 => (90, true),
            6 => (90, false),
            7 => (270, true),
            8 => (270, false),
            _ => (0, false),
        };
        if (angle == 0 && !mirror) return frame;
        var transform = new TransformGroup();
        if (mirror) transform.Children.Add(new ScaleTransform(-1, 1));
        if (angle != 0) transform.Children.Add(new RotateTransform(angle));
        return new TransformedBitmap(frame, transform);
    }

    private static void TryDelete(string path)
    {
        try { File.Delete(path); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}

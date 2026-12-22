using System.Text.Json;

namespace Bergamote.Core;

/// <summary>Cadre de recadrage, en fractions de l'image à l'endroit (0 à 1, origine en haut à gauche).</summary>
public readonly record struct ImageFrame(double X, double Y, double Width, double Height)
{
    /// <summary>L'image entière.</summary>
    public static readonly ImageFrame Full = new(0, 0, 1, 1);

    internal double[] Values => [X, Y, Width, Height];

    internal static ImageFrame From(ReadOnlySpan<double> values) => new(values[0], values[1], values[2], values[3]);
}

/// <summary>Proportions imposées au cadre, grand côté d'abord : 16:9.</summary>
public readonly record struct ImageRatio(int Width, int Height)
{
    public override string ToString() => $"{Width}:{Height}";
}

/// <summary>Le côté que l'utilisateur a saisi ; l'autre suit les proportions du cadre.</summary>
public enum EditSide : byte { Width = 0, Height = 1 }

/// <summary>Ce que l'on attrape dans le cadre : l'intérieur (déplacer), un coin ou un bord.</summary>
public enum FrameHandle { Move = 0, TopLeft, Top, TopRight, Right, BottomRight, Bottom, BottomLeft, Left }

/// <summary>
/// Ce qu'il faut faire d'une image : garder la zone (X, Y, CropWidth, CropHeight), en pixels, puis
/// la ramener à Width × Height. <c>Changes</c> est faux quand l'image sortirait telle quelle.
/// </summary>
public readonly record struct EditPlan(int X, int Y, int CropWidth, int CropHeight, int Width, int Height, bool Changes)
{
    /// <summary>Ajouté au nom du fichier produit : « photo (1920x1080).jpg ».</summary>
    public string Suffix => ImageEdit.Suffix(Width, Height);
}

/// <summary>
/// Les réglages de l'écran « Redimensionner » : un cadre tiré sur l'image pour la recadrer, et une
/// taille finale saisie en pixels (<c>Value</c> pour <c>Side</c> ; 0 : la taille du cadre). Tout le
/// calcul vient du cœur partagé (core/src/sizing.rs) : même résultat, au pixel près, sur les trois
/// systèmes.
/// </summary>
public sealed record ImageEdit(ImageFrame Frame, ImageRatio? Ratio = null, EditSide Side = EditSide.Width, int Value = 0)
{
    /// <summary>Rien n'est changé : l'image entière, à sa taille.</summary>
    public static readonly ImageEdit None = new(ImageFrame.Full);

    /// <summary>Proportions proposées pour le cadre : 1:1, 4:3, 3:2, 16:9.</summary>
    public static IReadOnlyList<ImageRatio> Ratios { get; } = LoadRatios();

    /// <summary>
    /// Zone gardée et taille finale pour une image de cette taille. On n'agrandit jamais : la taille
    /// saisie est ramenée à celle de la zone.
    /// </summary>
    public EditPlan Plan(int width, int height)
    {
        Span<uint> plan = stackalloc uint[6];
        var (ratioWidth, ratioHeight) = Pair(Ratio);
        var changes = NativeMethods.bgm_edit_plan(Unsigned(width), Unsigned(height), Frame.Values, ratioWidth, ratioHeight, (byte)Side, Unsigned(Value), plan);
        return new EditPlan((int)plan[0], (int)plan[1], (int)plan[2], (int)plan[3], (int)plan[4], (int)plan[5], changes);
    }

    /// <summary>Le plus grand cadre centré aux proportions données ; l'image entière sans proportions.</summary>
    public static ImageFrame RatioFrame(int width, int height, ImageRatio? ratio)
    {
        Span<double> frame = stackalloc double[4];
        var (ratioWidth, ratioHeight) = Pair(ratio);
        NativeMethods.bgm_ratio_frame(Unsigned(width), Unsigned(height), ratioWidth, ratioHeight, frame);
        return ImageFrame.From(frame);
    }

    /// <summary>
    /// Ce qui se trouve sous le pointeur (en fractions de l'image) : une poignée, l'intérieur du
    /// cadre, ou rien. Les tolérances sont la distance à laquelle un bord s'attrape.
    /// </summary>
    public static FrameHandle? HandleAt(ImageFrame frame, double x, double y, double toleranceX, double toleranceY)
    {
        var code = NativeMethods.bgm_frame_handle_at(frame.Values, x, y, toleranceX, toleranceY);
        return code is >= 0 and <= (int)FrameHandle.Left ? (FrameHandle)code : null;
    }

    /// <summary>
    /// Le cadre après avoir tiré <paramref name="handle"/> de (dx, dy), en fractions de l'image,
    /// depuis <paramref name="start"/>, le cadre au début du geste.
    /// </summary>
    public static ImageFrame Drag(int width, int height, ImageFrame start, FrameHandle handle, double dx, double dy, ImageRatio? ratio)
    {
        Span<double> frame = stackalloc double[4];
        var (ratioWidth, ratioHeight) = Pair(ratio);
        return NativeMethods.bgm_frame_drag(Unsigned(width), Unsigned(height), start.Values, (int)handle, dx, dy, ratioWidth, ratioHeight, frame)
            ? ImageFrame.From(frame)
            : start;
    }

    public static string Suffix(int width, int height) =>
        NativeMethods.Take(NativeMethods.bgm_size_suffix(Unsigned(width), Unsigned(height))) ?? "";

    private static uint Unsigned(int value) => (uint)Math.Max(value, 0);

    private static (uint Width, uint Height) Pair(ImageRatio? ratio) =>
        ratio is { } given ? (Unsigned(given.Width), Unsigned(given.Height)) : (0, 0);

    private static IReadOnlyList<ImageRatio> LoadRatios()
    {
        var json = NativeMethods.Take(NativeMethods.bgm_frame_ratios());
        var pairs = json is null ? null : JsonSerializer.Deserialize<List<int[]>>(json);
        return pairs?.Where(pair => pair.Length == 2).Select(pair => new ImageRatio(pair[0], pair[1])).ToList() ?? [];
    }
}

/// <summary>
/// L'état de l'écran « Redimensionner » pendant qu'on le règle, pour une image de l'aperçu de
/// Width × Height pixels : la fenêtre ne fait que l'afficher et lui transmettre la souris et le
/// clavier.
/// </summary>
public sealed class ResizeSession(int width, int height)
{
    public int Width { get; } = width;
    public int Height { get; } = height;
    public ImageEdit Edit { get; private set; } = ImageEdit.None;

    /// <summary>Zone gardée et taille finale de l'image de l'aperçu.</summary>
    public EditPlan Plan => Edit.Plan(Width, Height);

    /// <summary>
    /// Impose des proportions au cadre (le plus grand cadre centré), ou le libère en le laissant où
    /// il est.
    /// </summary>
    public void SelectRatio(ImageRatio? ratio) =>
        Edit = Edit with { Ratio = ratio, Frame = ratio is null ? Edit.Frame : ImageEdit.RatioFrame(Width, Height, ratio) };

    public void Drag(FrameHandle handle, double dx, double dy, ImageFrame start) =>
        Edit = Edit with { Frame = ImageEdit.Drag(Width, Height, start, handle, dx, dy, Edit.Ratio) };

    public void SetSize(EditSide side, int value) => Edit = Edit with { Side = side, Value = Math.Max(value, 0) };

    public void Reset() => Edit = ImageEdit.None;
}

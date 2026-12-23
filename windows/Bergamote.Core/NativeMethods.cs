using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace Bergamote.Core;

/// <summary>Interface C du cœur (core/include/bergamote_core.h).</summary>
internal static partial class NativeMethods
{
    private const string Library = "bergamote_core";

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_core_version();

    [LibraryImport(Library)]
    internal static partial void bgm_string_free(IntPtr text);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_set_language(string code);

    /// <summary>Chaîne statique : à ne pas libérer.</summary>
    [LibraryImport(Library)]
    internal static partial IntPtr bgm_language();

    /// <summary>Chaîne statique : à ne pas libérer.</summary>
    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_resolve_language(string preference, string systemLocale);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_text(string key);

    [LibraryImport(Library)]
    internal static partial DetectorHandle bgm_detector_new();

    [LibraryImport(Library)]
    internal static partial void bgm_detector_free(IntPtr detector);

    [LibraryImport(Library)]
    internal static partial void bgm_detector_clear_bindings(DetectorHandle detector);

    [LibraryImport(Library)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_detector_set_binding(DetectorHandle detector, uint modifiers, byte kind);

    [LibraryImport(Library)]
    internal static partial int bgm_detector_update(
        DetectorHandle detector, [MarshalAs(UnmanagedType.U1)] bool isMouseDown, long dragGeneration, uint modifiers);

    [LibraryImport(Library)]
    internal static partial byte bgm_detector_visible(DetectorHandle detector);

    [LibraryImport(Library)]
    internal static partial void bgm_detector_dismiss(DetectorHandle detector);

    [LibraryImport(Library)]
    internal static partial int bgm_slice_at(double x, double y, int count, double innerRadius, double outerRadius);

    [LibraryImport(Library)]
    internal static partial double bgm_center_angle(int index, int count);

    [LibraryImport(Library)]
    internal static partial int bgm_wheel_hit(
        double x, double y, int count, double innerRadius, double outerRadius, double subOuterRadius, int expanded, int optionCount);

    [LibraryImport(Library)]
    internal static partial double bgm_option_width(int count, int optionCount);

    [LibraryImport(Library)]
    internal static partial double bgm_option_center_angle(int parent, int count, int option, int optionCount);

    // Écran « Redimensionner » : un cadre est un tableau de quatre réels (x, y, largeur, hauteur).

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_frame_ratios();

    [LibraryImport(Library)]
    internal static partial void bgm_ratio_frame(uint width, uint height, uint ratioWidth, uint ratioHeight, Span<double> outFrame);

    [LibraryImport(Library)]
    internal static partial int bgm_frame_handle_at(ReadOnlySpan<double> frame, double x, double y, double toleranceX, double toleranceY);

    [LibraryImport(Library)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_frame_drag(
        uint width, uint height, ReadOnlySpan<double> frame, int handle, double dx, double dy, uint ratioWidth, uint ratioHeight, Span<double> outFrame);

    /// <summary>Écrit six entiers : la zone gardée (x, y, largeur, hauteur) puis la taille finale.</summary>
    [LibraryImport(Library)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_edit_plan(
        uint width, uint height, ReadOnlySpan<double> frame, uint ratioWidth, uint ratioHeight, byte side, uint value, Span<uint> plan);

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_size_suffix(uint width, uint height);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_catalog(string requestJson);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_input_for_extension(string extension);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_unique_output_path(string source, string suffix, string extension, string? outputDirectory);

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_created_summary(uint count);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_files_summary(string extensionsJson, long totalBytes);

    /// <summary>Écrit quatre entiers : largeur, hauteur, débit de l'image et débit du son.</summary>
    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_video_plan(
        uint width, uint height, double frameRate, double duration, ulong size, [MarshalAs(UnmanagedType.U1)] bool hasAudio, string level, Span<uint> plan);

    [LibraryImport(Library)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_video_worthwhile(ulong before, ulong after);

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_progress_text(double fraction, double elapsed);

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_saving_text(ulong before, ulong after);

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_update_endpoint();

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial IntPtr bgm_update_read(string answer, string package);

    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_update_offered(string version, string url, string current);

    [LibraryImport(Library)]
    [return: MarshalAs(UnmanagedType.U1)]
    internal static partial bool bgm_update_due(long now, long lastCheck);

    [LibraryImport(Library)]
    internal static partial IntPtr bgm_click_wav(out nuint length);

    [LibraryImport(Library)]
    internal static partial void bgm_bytes_free(IntPtr bytes, nuint length);

    /// <summary>Copie une chaîne renvoyée par le cœur, puis la libère.</summary>
    internal static string? Take(IntPtr text)
    {
        if (text == IntPtr.Zero) return null;
        try { return Marshal.PtrToStringUTF8(text); }
        finally { bgm_string_free(text); }
    }
}

/// <summary>Détecteur du cœur, libéré avec son enveloppe.</summary>
internal sealed class DetectorHandle : SafeHandleZeroOrMinusOneIsInvalid
{
    public DetectorHandle() : base(ownsHandle: true) { }

    protected override bool ReleaseHandle()
    {
        NativeMethods.bgm_detector_free(handle);
        return true;
    }
}

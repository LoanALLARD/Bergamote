using Bergamote.Core;

// La langue est un état global du cœur : les tests ne tournent pas en parallèle.
[assembly: CollectionBehavior(DisableTestParallelization = true)]

namespace Bergamote.Core.Tests;

/// <summary>Le cœur vu depuis .NET : mêmes réponses que pour l'app Mac.</summary>
public class GestureTests
{
    [Fact]
    public void TapDuringDragOpensTheBoundWheel()
    {
        using var detector = new WheelDetector();
        Assert.Equal(WheelDecision.None, detector.Update(false, 0, WheelModifier.None));
        Assert.Equal(WheelDecision.None, detector.Update(true, 0, WheelModifier.None));
        Assert.Equal(WheelDecision.None, detector.Update(true, 1, WheelModifier.None)); // le glisser commence
        Assert.Equal(WheelDecision.ShowConversion, detector.Update(true, 1, WheelModifier.Shift));
        Assert.Equal(WheelKind.Conversion, detector.Visible);
        Assert.Equal(WheelDecision.None, detector.Update(true, 1, WheelModifier.None));
        Assert.Equal(WheelDecision.ShowTools, detector.Update(true, 1, WheelModifier.Control));
        Assert.Equal(WheelDecision.Hide, detector.Update(false, 1, WheelModifier.None));
        Assert.Null(detector.Visible);
    }

    [Fact]
    public void HeldKeyOpensWhenTheDragStarts()
    {
        using var detector = new WheelDetector();
        detector.Update(false, 4, WheelModifier.None);
        Assert.Equal(WheelDecision.None, detector.Update(true, 4, WheelModifier.Shift));
        Assert.Equal(WheelDecision.ShowConversion, detector.Update(true, 5, WheelModifier.Shift));
    }

    [Fact]
    public void KeysWithoutADragDoNothing()
    {
        using var detector = new WheelDetector();
        detector.Update(false, 0, WheelModifier.None);
        Assert.Equal(WheelDecision.None, detector.Update(true, 0, WheelModifier.Shift));
        Assert.Equal(WheelDecision.None, detector.Update(false, 0, WheelModifier.Shift));
    }

    [Fact]
    public void BindingsCanBeChanged()
    {
        using var detector = new WheelDetector(new Dictionary<WheelModifier, WheelKind> { [WheelModifier.Alt] = WheelKind.Tools });
        detector.Update(false, 0, WheelModifier.None);
        detector.Update(true, 1, WheelModifier.None);
        Assert.Equal(WheelDecision.None, detector.Update(true, 1, WheelModifier.Shift));
        Assert.Equal(WheelDecision.ShowTools, detector.Update(true, 1, WheelModifier.Alt));
    }

    [Fact]
    public void SlicesStartAtTheTopAndGoClockwise()
    {
        Assert.Equal(0, WheelGeometry.SliceAt(0, 100, 4, 60, 160));
        Assert.Equal(1, WheelGeometry.SliceAt(100, 0, 4, 60, 160));
        Assert.Equal(2, WheelGeometry.SliceAt(0, -100, 4, 60, 160));
        Assert.Null(WheelGeometry.SliceAt(10, 10, 4, 60, 160));   // trou central
        Assert.Null(WheelGeometry.SliceAt(0, 300, 4, 60, 160));   // hors du disque
        Assert.Equal(Math.PI / 2, WheelGeometry.CenterAngle(1, 4), 6);
    }

    [Fact]
    public void ASliceCanOpenARingOfChoices()
    {
        static WheelHit Hit(double x, double y, int? expanded, int options) => WheelGeometry.Hit(x, y, 4, 60, 160, 220, expanded, options);
        Assert.Equal(new WheelHit(0, null), Hit(0, 100, null, 0));
        Assert.Equal(new WheelHit(null, null), Hit(0, 190, null, 0));      // pas de sous-anneau ouvert
        Assert.Equal(new WheelHit(0, 1), Hit(0, 190, 0, 3));               // le choix du milieu
        Assert.Equal(new WheelHit(0, 0), Hit(-95, 165, 0, 3));
        Assert.Equal(new WheelHit(null, null), Hit(190, 0, 0, 3));         // hors de l'arc des choix
        Assert.Equal(new WheelHit(1, null), Hit(100, 0, 0, 3));            // une autre part
        Assert.Equal(Math.PI / 6, WheelGeometry.OptionWidth(8, 5), 6);
        Assert.Equal(Math.PI / 2, WheelGeometry.OptionCenterAngle(1, 4, 1, 3), 6);
    }

    [Fact]
    public void TheResizeScreenIsComputedByTheCore()
    {
        Assert.Equal([new ImageRatio(1, 1), new ImageRatio(4, 3), new ImageRatio(3, 2), new ImageRatio(16, 9)], ImageEdit.Ratios);
        Assert.Equal("16:9", ImageEdit.Ratios[3].ToString());
        var square = ImageEdit.RatioFrame(4000, 3000, new ImageRatio(1, 1));
        Assert.Equal(new ImageFrame(0.125, 0, 0.75, 1), square);
        Assert.Equal(ImageFrame.Full, ImageEdit.RatioFrame(4000, 3000, null));

        Assert.Equal(FrameHandle.Move, ImageEdit.HandleAt(square, 0.5, 0.5, 0.02, 0.02));
        Assert.Equal(FrameHandle.BottomRight, ImageEdit.HandleAt(square, 0.875, 1, 0.02, 0.02));
        Assert.Equal(FrameHandle.Left, ImageEdit.HandleAt(square, 0.13, 0.5, 0.02, 0.02));
        Assert.Null(ImageEdit.HandleAt(square, 0.05, 0.5, 0.02, 0.02));

        // Le coin en bas à droite tiré vers le haut : le carré rétrécit depuis son coin opposé.
        Assert.Equal(new ImageFrame(0.125, 0, 0.375, 0.5), ImageEdit.Drag(4000, 3000, square, FrameHandle.BottomRight, 0, -0.5, new ImageRatio(1, 1)));
        // Cadre libre : un bord seul, arrêté au bord de l'image.
        Assert.Equal(new ImageFrame(0, 0, 0.875, 1), ImageEdit.Drag(4000, 3000, square, FrameHandle.Left, -1, 0, null));

        var plan = new ImageEdit(square, new ImageRatio(1, 1), EditSide.Height, 1000).Plan(4000, 3000);
        Assert.Equal(new EditPlan(500, 0, 3000, 3000, 1000, 1000, true), plan);
        Assert.Equal(" (1000x1000)", plan.Suffix);
        // Les mêmes réglages sur une photo en hauteur : toujours un carré.
        Assert.Equal(new EditPlan(0, 500, 3000, 3000, 1000, 1000, true), new ImageEdit(square, new ImageRatio(1, 1), EditSide.Height, 1000).Plan(3000, 4000));
        // Rien de changé, ou une taille plus grande que l'image : rien à créer (on n'agrandit jamais).
        Assert.False(ImageEdit.None.Plan(4000, 3000).Changes);
        Assert.Equal(new EditPlan(0, 0, 4000, 3000, 4000, 3000, false), (ImageEdit.None with { Value = 9000 }).Plan(4000, 3000));
    }

    [Fact]
    public void TheResizeScreenKeepsItsSettings()
    {
        var session = new ResizeSession(4000, 2500);
        Assert.Equal(ImageEdit.None, session.Edit);
        Assert.False(session.Plan.Changes);

        session.SelectRatio(new ImageRatio(1, 1));
        Assert.Equal((750, 0, 2500, 2500), (session.Plan.X, session.Plan.Y, session.Plan.CropWidth, session.Plan.CropHeight));
        session.Drag(FrameHandle.BottomRight, -0.2, 0, session.Edit.Frame);
        session.Drag(FrameHandle.Move, -0.1, 0.1, session.Edit.Frame);
        Assert.Equal((350, 250, 1700, 1700), (session.Plan.X, session.Plan.Y, session.Plan.CropWidth, session.Plan.CropHeight));

        // La largeur saisie : la hauteur suit ; trop grande, elle revient à celle du cadre.
        session.SetSize(EditSide.Width, 1080);
        Assert.Equal((1080, 1080, " (1080x1080)"), (session.Plan.Width, session.Plan.Height, session.Plan.Suffix));
        session.SetSize(EditSide.Width, 5000);
        Assert.Equal((1700, 1700), (session.Plan.Width, session.Plan.Height));

        // Cadre libre : il reste où il est, et se tire bord par bord.
        session.SelectRatio(null);
        session.Drag(FrameHandle.Right, 1, 0, session.Edit.Frame);
        session.SetSize(EditSide.Height, 850);
        Assert.Equal((350, 250, 3650, 1700, 1825, 850), (session.Plan.X, session.Plan.Y, session.Plan.CropWidth, session.Plan.CropHeight, session.Plan.Width, session.Plan.Height));

        session.Reset();
        Assert.Equal(ImageEdit.None, session.Edit);
    }
}

/// <summary>La vérification des mises à jour, avec des réponses préparées : rien ne part sur le réseau.</summary>
public class UpdateTests
{
    private const string Page = "https://github.com/LoanALLARD/Bergamote/releases/";

    private sealed class Memory : IUpdateMemory
    {
        public bool CheckUpdates { get; set; } = true;
        public long LastUpdateCheck { get; set; }
        public AppUpdate? OfferedUpdate { get; set; }
        public void Remember() => Saved++;
        public int Saved { get; private set; }
    }

    private static string Answer(string version, string address = Page) =>
        $$"""{"tag_name":"v{{version}}","assets":[{"name":"Bergamote-{{version}}-windows-x64-setup.exe","browser_download_url":"{{address}}download/v{{version}}/Bergamote-{{version}}-windows-x64-setup.exe"}]}""";

    [Fact]
    public async Task ANewerVersionIsOfferedUntilItIsInstalled()
    {
        var memory = new Memory();
        var checker = new UpdateChecker(memory, "0.1.0", "windows-setup", () => Task.FromResult<string?>(Answer("0.2.0")));
        var changes = 0;
        checker.Changed += () => changes++;
        Assert.Null(checker.Available);
        await checker.CheckIfDue(DateTimeOffset.UnixEpoch.AddYears(60));
        Assert.Equal(new AppUpdate("0.2.0", Page + "download/v0.2.0/Bergamote-0.2.0-windows-x64-setup.exe"), checker.Available);
        Assert.Equal((2, 1), (changes, memory.Saved));

        // La version portable n'a pas de fichier dans cette réponse : la page de la dernière version.
        Assert.Equal(Page + "latest", AppUpdate.Read(Answer("0.2.0"), "windows-portable")!.Url);

        // Relancée, l'app la propose toujours ; une fois installée, plus rien.
        Assert.NotNull(new UpdateChecker(memory, "0.1.0", "windows-setup", () => Task.FromResult<string?>(null)).Available);
        Assert.Null(new UpdateChecker(memory, "0.2.0", "windows-setup", () => Task.FromResult<string?>(null)).Available);
    }

    [Fact]
    public async Task OneRequestADayAndNoneWhenTurnedOff()
    {
        var (memory, requests) = (new Memory(), 0);
        var checker = new UpdateChecker(memory, "0.1.0", "windows-setup", () =>
        {
            requests++;
            return Task.FromResult<string?>(Answer("0.1.0"));
        });
        var start = DateTimeOffset.FromUnixTimeSeconds(1_800_000_000);
        await checker.CheckIfDue(start);
        await checker.CheckIfDue(start.AddHours(23));
        Assert.Equal((1, UpdateStatus.UpToDate), (requests, checker.Status));
        Assert.Null(checker.Available);
        await checker.CheckIfDue(start.AddHours(25));
        Assert.Equal(2, requests);

        memory.CheckUpdates = false;
        await checker.CheckIfDue(start.AddHours(100));
        Assert.Equal(2, requests);
        // « Vérifier », dans les réglages, marche quand même.
        await checker.Check(start.AddHours(100));
        Assert.Equal(3, requests);
    }

    [Fact]
    public async Task AFailureIsQuietUnlessAsked()
    {
        var (memory, requests) = (new Memory(), 0);
        var checker = new UpdateChecker(memory, "0.1.0", "windows-setup", () =>
        {
            requests++;
            return Task.FromResult<string?>(null);
        });
        await checker.CheckIfDue(DateTimeOffset.Now);
        Assert.Equal(UpdateStatus.Idle, checker.Status);
        // Sans réponse, la vérification du jour reste à faire.
        await checker.CheckIfDue(DateTimeOffset.Now);
        Assert.Equal((2, 0L), (requests, memory.LastUpdateCheck));
        await checker.Check(DateTimeOffset.Now);
        Assert.Equal(UpdateStatus.Failed, checker.Status);
    }

    /// <summary>Un installeur de test, qui retient ce qu'on lui demande.</summary>
    private sealed class Installer(Func<AppUpdate, IProgress<int>, Task<string>> download) : IUpdateInstaller
    {
        public string? Launched { get; private set; }
        public bool CanInstall(AppUpdate update) => update.Sha256 is not null;
        public Task<string> Download(AppUpdate update, IProgress<int> progress) => download(update, progress);
        public Task Run(string installer)
        {
            Launched = installer;
            return Task.CompletedTask;
        }
    }

    private static readonly byte[] Setup = Enumerable.Range(0, 300_000).Select(i => (byte)(i * 7)).ToArray();

    private static AppUpdate Published(byte[] content) => new(
        "0.3.0", Page + "download/v0.3.0/Bergamote-0.3.0-windows-x64-setup.exe",
        Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(content)).ToLowerInvariant(), content.Length);

    [Fact]
    public async Task OneClickDownloadsThenInstalls()
    {
        var folder = Directory.CreateTempSubdirectory("bergamote-update-").FullName;
        try
        {
            var installer = new Installer((update, progress) => UpdateFile.Save(new MemoryStream(Setup), update, folder, progress));
            var checker = new UpdateChecker(new Memory { OfferedUpdate = Published(Setup) }, "0.2.0", "windows-setup", () => Task.FromResult<string?>(null), installer);
            Assert.True(checker.CanInstall);
            var seen = new List<UpdateStatus>();
            checker.Changed += () => seen.Add(checker.Status);
            await checker.Install();
            Assert.Equal([UpdateStatus.Downloading, UpdateStatus.Installing], seen.Distinct());
            Assert.Equal(Path.Combine(folder, "Bergamote-0.3.0-setup.exe"), installer.Launched);
            Assert.Equal(Setup, File.ReadAllBytes(installer.Launched!));
            // En cours d'installation, plus rien d'autre ne démarre.
            Assert.True(checker.IsBusy);
            await checker.Check(DateTimeOffset.Now);
            Assert.Equal(UpdateStatus.Installing, checker.Status);
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public async Task ADownloadThatDoesNotMatchIsNeverRun()
    {
        var folder = Directory.CreateTempSubdirectory("bergamote-update-").FullName;
        try
        {
            var altered = (byte[])Setup.Clone();
            altered[^1] ^= 1;
            var installer = new Installer((update, progress) => UpdateFile.Save(new MemoryStream(altered), update, folder, progress));
            var checker = new UpdateChecker(new Memory { OfferedUpdate = Published(Setup) }, "0.2.0", "windows-setup", () => Task.FromResult<string?>(null), installer);
            await checker.Install();
            Assert.Null(installer.Launched);
            Assert.Equal(UpdateStatus.InstallFailed, checker.Status);
            Assert.IsType<InvalidDataException>(checker.Failure);
            Assert.Empty(Directory.GetFiles(folder));
            // La version reste proposée, par le navigateur cette fois.
            Assert.NotNull(checker.Available);
            Assert.False(checker.CanInstall);

            // Plus long qu'annoncé, tronqué, ou sans empreinte à vérifier : refusé aussi.
            await Assert.ThrowsAsync<InvalidDataException>(() => UpdateFile.Save(new MemoryStream([.. Setup, 0]), Published(Setup), folder));
            await Assert.ThrowsAsync<InvalidDataException>(() => UpdateFile.Save(new MemoryStream(Setup[..^1]), Published(Setup), folder));
            await Assert.ThrowsAsync<InvalidDataException>(() => UpdateFile.Save(new MemoryStream(Setup), Published(Setup) with { Sha256 = null }, folder));
            Assert.Empty(Directory.GetFiles(folder));
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public async Task TidyingUpSparesTheDownloadInProgress()
    {
        var folder = Directory.CreateTempSubdirectory("bergamote-update-").FullName;
        try
        {
            var used = Path.Combine(folder, "Bergamote-0.2.0-setup.exe");
            File.WriteAllText(used, "ancien");
            File.SetLastWriteTimeUtc(used, DateTime.UtcNow.AddMinutes(-5));
            var launched = DateTime.UtcNow.AddSeconds(-1);
            // Le ménage tombe au pire moment : pendant le téléchargement, puis juste avant de lancer l'installeur.
            var path = await UpdateFile.Save(new Interrupted(Setup, () => UpdateFile.DiscardOlderThan(folder, launched)), Published(Setup), folder);
            UpdateFile.DiscardOlderThan(folder, launched);
            Assert.Equal([path], Directory.GetFiles(folder));
            Assert.Equal(Setup, File.ReadAllBytes(path));
            UpdateFile.DiscardOlderThan(Path.Combine(folder, "absent"), launched);
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }

    /// <summary>Un téléchargement pendant lequel il se passe autre chose, à chaque lecture.</summary>
    private sealed class Interrupted(byte[] content, Action meanwhile) : MemoryStream(content)
    {
        public override ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellation = default)
        {
            meanwhile();
            return base.ReadAsync(buffer, cancellation);
        }
    }

    /// <summary>Un serveur qui se tait.</summary>
    private sealed class Silence : MemoryStream
    {
        public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellation = default)
        {
            await Task.Delay(Timeout.Infinite, cancellation);
            return 0;
        }
    }

    [Fact]
    public async Task ADownloadThatStallsGivesUp()
    {
        var folder = Directory.CreateTempSubdirectory("bergamote-update-").FullName;
        try
        {
            await Assert.ThrowsAnyAsync<OperationCanceledException>(
                () => UpdateFile.Save(new Silence(), Published(Setup), folder, patience: TimeSpan.FromMilliseconds(50)));
            Assert.Empty(Directory.GetFiles(folder));
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public void WithoutAFingerprintTheBrowserDoesIt()
    {
        var installer = new Installer((_, _) => throw new InvalidOperationException());
        var update = new AppUpdate("0.3.0", Page + "latest");
        Assert.False(new UpdateChecker(new Memory { OfferedUpdate = update }, "0.2.0", "windows-setup", () => Task.FromResult<string?>(null), installer).CanInstall);
        Assert.False(new UpdateChecker(new Memory { OfferedUpdate = Published(Setup) }, "0.2.0", "windows-portable", () => Task.FromResult<string?>(null)).CanInstall);
    }

    [Fact]
    public void AnAddressFromElsewhereIsNeverOffered()
    {
        Assert.Equal(Page + "latest", AppUpdate.Read(Answer("9.0.0", "https://example.com/"), "windows-setup")!.Url);
        var memory = new Memory { OfferedUpdate = new AppUpdate("9.0.0", "https://example.com/setup.exe") };
        Assert.Null(new UpdateChecker(memory, "0.1.0", "windows-setup", () => Task.FromResult<string?>(null)).Available);
        Assert.Null(AppUpdate.Read("{", "windows-setup"));
        Assert.StartsWith("https://api.github.com/", AppUpdate.Endpoint);
    }
}

/// <summary>Compression de vidéos : le calcul du cœur et l'enchaînement des fichiers. L'encodage est testé sous Windows.</summary>
public class CompressionTests
{
    [Fact]
    public void TheCoreChoosesSizeAndBitrates()
    {
        Assert.Equal(new VideoPlan(480, 854, 983_808, 96_000), VideoPlan.For(1080, 1920, 30, 10, 20_000_000, true, "strong"));
        Assert.Equal(0, VideoPlan.For(1920, 1080, 30, 10, 20_000_000, false, "medium")!.Value.AudioBitrate);
        Assert.Null(VideoPlan.For(1080, 1920, 30, 10, 20_000, true, "strong"));   // rien à gagner
        // Un clip très court dépasse : on redemande moins, en proportion. Une vidéo plus longue tient son débit.
        var plan = new VideoPlan(720, 1280, 2_400_000, 100_000);
        Assert.Equal(1_200_000, plan.Corrected(2_400_000, 1_250_000, 2));
        Assert.Null(plan.Corrected(2_400_000, 650_000, 2));
        Assert.Null(plan.Corrected(2_400_000, 100_000_000, 60));
        Assert.Null(plan.Corrected(2_400_000, 1_250_000, 0));
        Assert.True(VideoPlan.IsWorthwhile(1000, 900));
        Assert.False(VideoPlan.IsWorthwhile(1000, 950));
        Assert.StartsWith("50", new CompressionProgress(0, 0.5).Text(TimeSpan.FromSeconds(42)));
        Assert.Contains("encore 45 s", new CompressionProgress(0, 0.5).Text(TimeSpan.FromSeconds(42)));
    }

    [Fact]
    public async Task FilesFollowEachOther()
    {
        var folder = Directory.CreateTempSubdirectory("bergamote-queue-").FullName;
        try
        {
            string Make(string name, int size)
            {
                var path = Path.Combine(folder, name);
                File.WriteAllBytes(path, new byte[size]);
                return path;
            }
            var (large, small, useless) = (Make("a.mp4", 3000), Make("b.mp4", 1000), Make("c.mp4", 1000));
            var seen = new List<CompressionProgress>();
            var report = await CompressionQueue.Run([large, small, useless], (path, progress, _) =>
            {
                progress(0.5);
                return Task.FromResult<string?>(path == useless ? null : Make(Path.GetFileName(path) + ".out", 100));
            }, seen.Add, CancellationToken.None);
            Assert.Equal(2, report.Outputs.Count);
            Assert.Equal((4000L, 200L), (report.Before, report.After));
            Assert.Equal("4 Ko → 200 octets", report.Saving);
            // Chaque fichier compte selon son poids.
            Assert.Equal([0, 0.3, 0.6, 0.7, 0.8, 0.9], seen.Select(progress => Math.Round(progress.Fraction, 6)));
            Assert.Equal([0, 0, 1, 1, 2, 2], seen.Select(progress => progress.Index));

            using var cancellation = new CancellationTokenSource();
            var started = 0;
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => CompressionQueue.Run([large, small], (path, _, _) =>
            {
                started++;
                cancellation.Cancel();
                return Task.FromResult<string?>(null);
            }, _ => { }, cancellation.Token));
            Assert.Equal(1, started);
            Assert.Null(new CompressionReport([], 0, 0).Saving);
        }
        finally
        {
            Directory.Delete(folder, recursive: true);
        }
    }
}

public class CatalogTests
{
    private static readonly PlatformAbilities Windows = new(
        ["png", "jpeg", "tiff", "gif", "bmp"],
        ["convert_images", "render_pages", "extract_text", "ocr", "compress", "resize", "strip_metadata", "merge_pdf"]);

    private static FileInput Image(string format) => new(FileCategory.Image, format);

    [Fact]
    public void ConversionWheelSkipsTheSourceFormat()
    {
        var actions = FileActionCatalog.Actions(WheelKind.Conversion, [Image("jpeg"), Image("jpeg")], Windows);
        Assert.Equal(["PNG", "TIFF", "GIF", "BMP", "PDF"], actions.Select(a => a.Title));
        Assert.Equal("convert_images:png", actions[0].Id);
        Assert.Equal(FileOperation.ConvertImages, actions[0].Operation);
        Assert.Equal("png", actions[0].Format);
        Assert.Equal(FileOperation.MergePdf, actions[^1].Operation);
    }

    [Fact]
    public void ToolsWheelHidesWhatWindowsCannotDo()
    {
        var images = FileActionCatalog.Actions(WheelKind.Tools, [Image("png"), Image("png")], Windows);
        Assert.Equal(["Compresser", "Redimensionner", "Anonymiser", "Fusionner", "Texte"], images.Select(a => a.Title));
        var pdf = FileActionCatalog.Actions(WheelKind.Tools, [new FileInput(FileCategory.Pdf, "pdf")], Windows);
        Assert.Equal(["Anonymiser", "Texte"], pdf.Select(a => a.Title));
    }

    [Fact]
    public void VideosAreCompressed()
    {
        var able = Windows with { Capabilities = [.. Windows.Capabilities!, "compress_video"], Videos = ["mp4", "mov"] };
        var action = Assert.Single(FileActionCatalog.Actions(WheelKind.Tools, [FileActionCatalog.InputForPath(@"C:\Films\vacances.MOV")], able));
        Assert.Equal((FileOperation.Compress, "medium"), (action.Operation, action.Choice(null)!.Id));
        Assert.Empty(FileActionCatalog.Actions(WheelKind.Tools, [FileActionCatalog.InputForPath("film.webm")], able));
        Assert.Empty(FileActionCatalog.Actions(WheelKind.Tools, [FileActionCatalog.InputForPath("film.mp4")], Windows));
        Assert.Empty(FileActionCatalog.Actions(WheelKind.Conversion, [FileActionCatalog.InputForPath("film.mp4")], able));
    }

    [Fact]
    public void SomeSlicesOfferChoices()
    {
        var tools = FileActionCatalog.Actions(WheelKind.Tools, [Image("jpeg")], Windows);
        var compress = tools.Single(a => a.Operation == FileOperation.Compress);
        Assert.Equal(["light", "medium", "strong"], compress.Options!.Select(o => o.Id));
        Assert.Equal(("medium", 60, 2560), (compress.Choice(null)!.Id, compress.Choice(null)!.Quality, compress.Choice(null)!.MaxSide));
        Assert.Equal(" (compressé)", compress.Choice(2)!.Suffix);
        Assert.Null(compress.Choice(9));
        // « Redimensionner » n'a pas de choix tout faits : la part ouvre un écran.
        Assert.Null(tools.Single(a => a.Operation == FileOperation.Resize).Choice(null));
        // Une part sans choix n'a pas de sous-anneau.
        Assert.Null(tools.Single(a => a.Operation == FileOperation.StripMetadata).Choice(null));
    }

    [Fact]
    public void PdfPagesBecomeImages()
    {
        var actions = FileActionCatalog.Actions(WheelKind.Conversion, [new FileInput(FileCategory.Pdf, "pdf")], Windows);
        Assert.Equal(["render_pages:png", "render_pages:jpeg", "extract_text"], actions.Select(a => a.Id));
    }

    [Fact]
    public void UnknownFilesGetNoWheel()
    {
        Assert.Empty(FileActionCatalog.Actions(WheelKind.Conversion, [FileActionCatalog.InputForPath(@"C:\Musique\titre.mp3")], Windows));
        Assert.Empty(FileActionCatalog.Actions(WheelKind.Conversion, [], Windows));
    }

    [Fact]
    public void CommonActionsWhenFilesAreNotKnownYet()
    {
        var actions = FileActionCatalog.CommonActions(WheelKind.Conversion, Windows);
        Assert.Equal(["PDF", "PNG", "JPEG", "TXT"], actions.Select(a => a.Title));
    }

    [Fact]
    public void ExtensionsMapToFormats()
    {
        Assert.Equal(Image("jpeg"), FileActionCatalog.InputForExtension(".JPG"));
        Assert.Equal(Image("tiff"), FileActionCatalog.InputForPath("scan.tif"));
        Assert.Equal(new FileInput(FileCategory.Pdf, "pdf"), FileActionCatalog.InputForPath("contrat.pdf"));
        Assert.Equal(FileCategory.Text, FileActionCatalog.InputForPath("notes.docx").Category);
        Assert.Equal(FileCategory.Other, FileActionCatalog.InputForPath("titre.mp3").Category);
    }
}

public class TextAndFileTests
{
    [Fact]
    public void CentreTexts()
    {
        Assert.Equal("Rien à faire : les fichiers conviennent déjà", WheelTexts.Created(0));
        Assert.Equal("1 fichier créé à côté de l'original", WheelTexts.Created(1));
        Assert.Equal("3 fichiers créés à côté des originaux", WheelTexts.Created(3));
        Assert.Equal("3 PNG · 39,7 Mo", WheelTexts.Files(["a.png", "b.PNG", "c.png"], 39_700_000));
        Assert.Equal("2 fichiers", WheelTexts.Files(["a.png", "b.pdf"], null));
    }

    [Fact]
    public void OutputNeverOverwrites()
    {
        var folder = Directory.CreateTempSubdirectory("bergamote-");
        try
        {
            var source = Path.Combine(folder.FullName, "logo.png");
            var first = OutputPath.Unique(source, "", "jpeg");
            Assert.Equal(Path.Combine(folder.FullName, "logo.jpeg"), first);
            File.WriteAllText(first, "x");
            Assert.Equal(Path.Combine(folder.FullName, "logo 2.jpeg"), OutputPath.Unique(source, "", "jpeg"));
            Assert.Equal(Path.Combine(folder.FullName, "logo (compressé).jpeg"), OutputPath.Unique(source, " (compressé)", "jpeg"));
        }
        finally
        {
            folder.Delete(recursive: true);
        }
    }

    [Fact]
    public void ClickIsAShortWav()
    {
        var wav = ClickSound.Wav();
        Assert.Equal(2_690, wav.Length); // 44 octets d'en-tête + 30 ms à 44,1 kHz en 16 bits
        Assert.Equal("RIFF"u8.ToArray(), wav[..4]);
        Assert.Equal("WAVEfmt "u8.ToArray(), wav[8..16]);
    }

    [Fact]
    public void VersionIsReported() => Assert.Matches(@"^\d+\.\d+\.\d+$", CoreLibrary.Version);
}

public class LanguageTests
{
    [Fact]
    public void PreferenceAndSystemLocaleResolveToALanguage()
    {
        Assert.Equal("fr", AppLanguage.Resolve("system", "fr-CA"));
        Assert.Equal("en", AppLanguage.Resolve("system", "de-DE"));
        Assert.Equal("en", AppLanguage.Resolve("en", "fr-FR"));
    }

    [Fact]
    public void TextsAndSlicesFollowTheLanguage()
    {
        try
        {
            AppLanguage.Apply("en");
            Assert.Equal("en", AppLanguage.Current);
            Assert.Equal("Quit", AppLanguage.Text("menu.quit"));
            Assert.Equal("Cannot read “a.png”", AppLanguage.Text("error.unreadable", ("name", "a.png")));
            Assert.Equal("Tools", WheelKind.Tools.Title());
            Assert.Equal("2 files created next to the originals", WheelTexts.Created(2));
            Assert.Equal("3 PNG · 39.7 MB", WheelTexts.Files(["a.png", "b.png", "c.png"], 39_700_000));
            var tools = FileActionCatalog.Actions(WheelKind.Tools, [new FileInput(FileCategory.Pdf, "pdf")], new PlatformAbilities([], null));
            Assert.Equal(["Compress", "Anonymize", "Searchable", "Text"], tools.Select(a => a.Title));
            Assert.Equal("compress", tools[0].Id);
        }
        finally
        {
            AppLanguage.Apply("fr");
        }
        Assert.Equal("Quitter", AppLanguage.Text("menu.quit"));
        Assert.Equal("clé.inconnue", AppLanguage.Text("clé.inconnue"));
    }
}

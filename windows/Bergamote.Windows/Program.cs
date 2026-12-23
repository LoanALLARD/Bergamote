using System.Windows;
using System.Windows.Threading;
using Bergamote.Core;

namespace Bergamote.Desktop;

public static class Program
{
    [STAThread]
    public static void Main()
    {
        // Une seule instance par session. Relancer l'app pendant qu'elle tourne ouvre ses réglages :
        // c'est le moyen de la retrouver si l'icône de la zone de notification est masquée.
        using var instance = new Mutex(initiallyOwned: true, @"Local\Bergamote.Desktop", out var isFirst);
        using var showSettings = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\Bergamote.Desktop.ShowSettings");
        if (!isFirst)
        {
            showSettings.Set();
            return;
        }
        System.Windows.Forms.Application.EnableVisualStyles();
        new BergamoteApp(showSettings).Run();
    }
}

/// <summary>Pas de fenêtre principale : l'app vit dans la zone de notification.</summary>
internal sealed class BergamoteApp(EventWaitHandle showSettings) : Application
{
    private AppSettings settings = null!;
    private WheelController controller = null!;
    private TrayIcon tray = null!;
    private UpdateChecker updates = null!;
    private DispatcherTimer updateTimer = null!;
    private SettingsWindow? settingsWindow;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        ShutdownMode = ShutdownMode.OnExplicitShutdown;
        DispatcherUnhandledException += OnUnhandledException;

        settings = AppSettings.Load();
        // Avant tout affichage, et avant les autres abonnés : les textes viennent du cœur, dans
        // la langue choisie.
        AppLanguage.Apply(settings.Language);
        settings.Changed += () => AppLanguage.Apply(settings.Language);
        UpdateInstaller.DiscardUnfinishedVideos();
        controller = new WheelController(settings);
        updates = new UpdateChecker(
            settings, UpdateSource.CurrentVersion, UpdateSource.Package, UpdateSource.Fetch,
            new UpdateInstaller(() => controller.IsConverting, Shutdown));
        var logged = UpdateStatus.Idle;
        updates.Changed += () =>
        {
            // Une ligne par état, pas une par pour cent téléchargé.
            if (updates.Status == logged) return;
            logged = updates.Status;
            DebugLog.Write($"update: {logged}; offered: {updates.Available?.Version ?? "none"}");
        };
        tray = new TrayIcon(settings, controller, updates, Update, OpenSettings, Shutdown);
        controller.Start();
        // D'heure en heure ; la requête elle-même ne part qu'une fois par jour.
        updateTimer = new DispatcherTimer { Interval = TimeSpan.FromHours(1) };
        updateTimer.Tick += (_, _) => CheckUpdates();
        updateTimer.Start();
        CheckUpdates();
        if (settings.IsFirstLaunch) tray.ShowWelcome();
        if (e.Args.Contains(UpdateInstaller.UpdatedArgument))
        {
            DebugLog.Write($"update: now running {updates.CurrentVersion}");
            tray.Notify(AppLanguage.Text("update.done"), AppLanguage.Text("update.done_body", ("version", updates.CurrentVersion)));
        }
        _ = UpdateInstaller.CleanUp(TimeSpan.FromSeconds(20));

        // Une relance de l'app signale cet événement : on ouvre les réglages.
        new Thread(() =>
        {
            while (showSettings.WaitOne()) Dispatcher.BeginInvoke(OpenSettings);
        })
        { IsBackground = true, Name = "Bergamote relaunch" }.Start();
    }

    private async void CheckUpdates() => await updates.CheckIfDue(DateTimeOffset.Now);

    /// <summary>« Mettre à jour » : installe la version proposée si possible, sinon ouvre son téléchargement.</summary>
    private async void Update()
    {
        if (updates.Available is not { } update) return;
        if (!updates.CanInstall)
        {
            UpdateSource.Open(updates);
            return;
        }
        // Depuis le menu, qui s'est refermé, rien d'autre ne dirait que ça commence.
        tray.Notify(AppLanguage.Text("update.action", ("version", update.Version)), AppLanguage.Text("update.help_install"));
        await updates.Install();
        if (updates.Status != UpdateStatus.InstallFailed) return;
        if (updates.Failure is { } failure) ErrorLog.Write(failure);
        tray.Notify("Bergamote", updates.StatusText);
    }

    private void OpenSettings()
    {
        if (settingsWindow is null)
        {
            settingsWindow = new SettingsWindow(settings, updates, Update);
            settingsWindow.Closed += (_, _) => settingsWindow = null;
            // La fenêtre est reconstruite dans la nouvelle langue.
            settingsWindow.LanguageChanged += () => Dispatcher.BeginInvoke(() =>
            {
                settingsWindow?.Close();
                OpenSettings();
            });
            settingsWindow.Show();
        }
        settingsWindow.Activate();
    }

    /// <summary>Une erreur inattendue est journalisée ; l'app reste dans la zone de notification.</summary>
    private static void OnUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        ErrorLog.Write(e.Exception);
        e.Handled = true;
    }

    protected override void OnExit(ExitEventArgs e)
    {
        updateTimer.Stop();
        tray.Dispose();
        controller.Dispose();
        base.OnExit(e);
    }
}

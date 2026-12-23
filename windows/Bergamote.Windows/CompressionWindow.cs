using System.ComponentModel;
using System.Diagnostics;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using Bergamote.Core;

namespace Bergamote.Desktop;

/// <summary>
/// Une vidéo prend du temps : le camembert s'efface et cette petite fenêtre, au-dessus de la zone de
/// notification, montre où en est la compression. Elle ne prend pas le clavier : on continue à
/// travailler pendant ce temps. La fermer annule.
/// </summary>
internal sealed class CompressionWindow : Window
{
    private static readonly List<CompressionWindow> Open = [];

    private readonly int count;
    private readonly ProgressBar bar = new() { Height = 8, Maximum = 1 };
    private readonly TextBlock detail = new() { Foreground = Brushes.DimGray, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
    private readonly Button button = new() { Padding = new Thickness(14, 3, 14, 3), VerticalAlignment = VerticalAlignment.Top };
    private readonly Stopwatch elapsed = Stopwatch.StartNew();
    private readonly CancellationTokenSource cancellation = new();
    private bool finished;

    public CompressionWindow(IReadOnlyList<string> files)
    {
        count = files.Count;
        Title = count == 1
            ? AppLanguage.Text("progress.title_one", ("name", Path.GetFileName(files[0])))
            : AppLanguage.Text("progress.title_many", ("count", count.ToString()));
        Width = 380;
        SizeToContent = SizeToContent.Height;
        ResizeMode = ResizeMode.NoResize;
        WindowStyle = WindowStyle.ToolWindow;
        ShowActivated = false;
        ShowInTaskbar = false;
        Topmost = true;
        FontSize = 13;

        detail.Text = AppLanguage.Text("progress.preparing");
        AutomationProperties.SetAutomationId(detail, "detail");
        button.Content = AppLanguage.Text("progress.cancel");
        AutomationProperties.SetAutomationId(button, "cancel");
        button.Click += (_, _) => Close();
        var row = new DockPanel { Margin = new Thickness(0, 12, 0, 0) };
        DockPanel.SetDock(button, Dock.Right);
        row.Children.Add(button);
        row.Children.Add(detail);
        var panel = new StackPanel { Margin = new Thickness(16) };
        panel.Children.Add(bar);
        panel.Children.Add(row);
        Content = panel;
        SourceInitialized += (_, _) => Place();
        SizeChanged += (_, _) => Place();
        Open.Add(this);
    }

    /// <summary>En bas à droite, au-dessus des compressions déjà en cours.</summary>
    private void Place()
    {
        var area = SystemParameters.WorkArea;
        var below = Open.TakeWhile(window => window != this).Sum(window => window.ActualHeight + 8);
        Left = area.Right - ActualWidth - 12;
        Top = Math.Max(area.Top, area.Bottom - ActualHeight - 12 - below);
    }

    /// <summary>
    /// Mène <paramref name="work"/> à bien et affiche son résultat ; renvoie le message à garder pour
    /// le menu, ou null si la compression a été annulée.
    /// </summary>
    public async Task<string?> Run(Func<Action<CompressionProgress>, CancellationToken, Task<CompressionReport>> work)
    {
        Show();
        try
        {
            // Les rapports viennent d'un autre fil.
            var report = await Task.Run(() => work(progress => Dispatcher.BeginInvoke(() => Update(progress)), cancellation.Token));
            var message = string.Join(" · ", new[] { WheelTexts.Created(report.Outputs.Count), report.Saving }.OfType<string>());
            Finish(message, Palette.Success, TimeSpan.FromSeconds(5));
            return message;
        }
        catch (OperationCanceledException)
        {
            Finish(AppLanguage.Text("progress.cancelled"), Brushes.DimGray, TimeSpan.FromSeconds(1.5));
            return null;
        }
        catch (Exception error)
        {
            ErrorLog.Write(error);
            var message = error is Conversion.ConversionException ? error.Message : AppLanguage.Text("error.failed", ("reason", error.Message));
            // Une erreur reste affichée jusqu'à ce qu'on l'ait lue.
            Finish(message, Brushes.Firebrick, delay: null);
            return message;
        }
    }

    internal void Update(CompressionProgress progress)
    {
        // Le dernier rapport peut suivre la fin.
        if (finished || progress.Fraction < bar.Value) return;
        bar.Value = progress.Fraction;
        var step = count > 1 ? AppLanguage.Text("progress.step", ("index", (progress.Index + 1).ToString()), ("count", count.ToString())) : null;
        var text = progress.Fraction > 0 ? progress.Text(elapsed.Elapsed) : AppLanguage.Text("progress.preparing");
        detail.Text = step is null ? text : $"{step} · {text}";
    }

    private async void Finish(string message, Brush color, TimeSpan? delay)
    {
        finished = true;
        bar.Visibility = Visibility.Collapsed;
        detail.Text = message;
        detail.Foreground = color;
        button.Content = AppLanguage.Text("settings.close");
        if (delay is not { } wait) return;
        await Task.Delay(wait);
        Close();
    }

    protected override void OnClosing(CancelEventArgs e)
    {
        base.OnClosing(e);
        // Fermée pendant le travail : on annule, et la fenêtre reste le temps de le dire.
        if (finished) return;
        e.Cancel = true;
        button.IsEnabled = false;
        cancellation.Cancel();
    }

    protected override void OnClosed(EventArgs e)
    {
        base.OnClosed(e);
        Open.Remove(this);
    }
}

using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Bergamote.Core;

namespace Bergamote.Desktop;

/// <summary>
/// L'écran qui s'ouvre quand des images sont lâchées sur « Redimensionner » : un aperçu avec un
/// cadre à tirer pour recadrer, et la largeur et la hauteur finales, liées entre elles. Il se
/// referme une fois les fichiers créés.
/// </summary>
internal sealed class ResizeWindow : Window
{
    private readonly ResizeSession session;
    private readonly Func<ImageEdit, EditPlan, Task<(bool Created, string Message)>> perform;
    private readonly FramePreview preview;
    private readonly TextBox width;
    private readonly TextBox height;
    private readonly TextBlock status;
    private readonly Button create;
    private readonly Button reset;
    private readonly List<(ImageRatio? Ratio, RadioButton Button)> ratios = [];
    /// <summary>Ce qui se fige pendant que les fichiers sont créés.</summary>
    private readonly UIElement[] inputs;
    /// <summary>Vrai pendant que la fenêtre écrit elle-même dans les champs.</summary>
    private bool refreshing;

    /// <param name="files">Les images déposées ; l'aperçu montre la première.</param>
    /// <param name="image">La première image, à l'endroit, réduite pour l'affichage.</param>
    /// <param name="imageWidth">Largeur réelle de cette image, en pixels.</param>
    /// <param name="imageHeight">Hauteur réelle de cette image, en pixels.</param>
    /// <param name="perform">Exécute les réglages et renvoie le message à afficher.</param>
    public ResizeWindow(
        IReadOnlyList<string> files, BitmapSource image, int imageWidth, int imageHeight,
        Func<ImageEdit, EditPlan, Task<(bool Created, string Message)>> perform)
    {
        this.perform = perform;
        session = new ResizeSession(imageWidth, imageHeight);
        Title = files.Count == 1
            ? AppLanguage.Text("editor.title_one", ("name", Path.GetFileName(files[0])))
            : AppLanguage.Text("editor.title_many", ("count", files.Count.ToString()));
        SizeToContent = SizeToContent.WidthAndHeight;
        ResizeMode = ResizeMode.NoResize;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        FontSize = 13;

        var panel = new StackPanel { Margin = new Thickness(20), Width = 560 };

        preview = new FramePreview(session, image) { Height = 360 };
        preview.FrameChanged += Refresh;
        panel.Children.Add(preview);

        panel.Children.Add(new TextBlock
        {
            Text = files.Count > 1 ? AppLanguage.Text("editor.batch", ("count", files.Count.ToString())) : AppLanguage.Text("editor.hint"),
            Foreground = Brushes.DimGray,
            TextWrapping = TextWrapping.Wrap,
            Margin = new Thickness(0, 12, 0, 12),
        });

        // Proportions du cadre : libre, puis celles du cœur.
        var ratioRow = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 10) };
        ratioRow.Children.Add(Label(AppLanguage.Text("editor.frame")));
        var choices = new List<(ImageRatio? Ratio, string Title)> { (null, AppLanguage.Text("editor.free")) };
        choices.AddRange(ImageEdit.Ratios.Select(ratio => ((ImageRatio?)ratio, ratio.ToString())));
        foreach (var (ratio, title) in choices)
        {
            var button = new RadioButton
            {
                Content = title,
                GroupName = "ratio",
                // L'allure d'un bouton à deux états plutôt que d'une puce.
                Style = (Style)FindResource(typeof(ToggleButton)),
                Padding = new Thickness(12, 3, 12, 3),
                Margin = new Thickness(0, 0, 4, 0),
                IsChecked = ratio is null,
            };
            button.Checked += (_, _) =>
            {
                if (refreshing) return;
                session.SelectRatio(ratio);
                Refresh();
            };
            ratios.Add((ratio, button));
            ratioRow.Children.Add(button);
        }
        panel.Children.Add(ratioRow);

        var sizeRow = new DockPanel { Margin = new Thickness(0, 0, 0, 14) };
        reset = new Button { Content = AppLanguage.Text("editor.reset"), Padding = new Thickness(12, 2, 12, 2) };
        reset.Click += (_, _) =>
        {
            session.Reset();
            Keyboard.ClearFocus();
            Refresh();
        };
        DockPanel.SetDock(reset, Dock.Right);
        sizeRow.Children.Add(reset);
        var sizes = new StackPanel { Orientation = Orientation.Horizontal };
        width = SizeBox(EditSide.Width, AppLanguage.Text("editor.width"));
        height = SizeBox(EditSide.Height, AppLanguage.Text("editor.height"));
        sizes.Children.Add(Label(AppLanguage.Text("editor.width")));
        sizes.Children.Add(width);
        sizes.Children.Add(new TextBlock
        {
            Text = "",   // maillon : les deux côtés sont liés
            FontFamily = Icons.Font,
            Foreground = Brushes.Gray,
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(10, 0, 10, 0),
        });
        sizes.Children.Add(new TextBlock { Text = AppLanguage.Text("editor.height"), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 10, 0) });
        sizes.Children.Add(height);
        sizes.Children.Add(new TextBlock { Text = "px", Foreground = Brushes.DimGray, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8, 0, 0, 0) });
        sizeRow.Children.Add(sizes);
        panel.Children.Add(sizeRow);
        inputs = [preview, ratioRow, sizeRow];

        panel.Children.Add(new Separator { Margin = new Thickness(0, 0, 0, 14) });

        var bottom = new DockPanel();
        create = new Button { Content = AppLanguage.Text("editor.create"), IsDefault = true, Padding = new Thickness(18, 3, 18, 3), Margin = new Thickness(8, 0, 0, 0) };
        create.Click += (_, _) => Create();
        var cancel = new Button { Content = AppLanguage.Text("editor.cancel"), IsCancel = true, Padding = new Thickness(18, 3, 18, 3) };
        cancel.Click += (_, _) => Close();
        DockPanel.SetDock(create, Dock.Right);
        DockPanel.SetDock(cancel, Dock.Right);
        bottom.Children.Add(create);
        bottom.Children.Add(cancel);
        status = new TextBlock
        {
            Text = AppLanguage.Text("editor.original", ("width", imageWidth.ToString()), ("height", imageHeight.ToString())),
            Foreground = Brushes.DimGray,
            VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        AutomationProperties.SetAutomationId(status, "status");
        bottom.Children.Add(status);
        panel.Children.Add(bottom);

        Content = panel;
        Refresh();
        // Le champ de largeur est prêt à recevoir une taille dès l'ouverture.
        Loaded += (_, _) => width.Focus();
    }

    private static TextBlock Label(string text) =>
        new() { Text = text, Width = 70, VerticalAlignment = VerticalAlignment.Center };

    /// <summary>
    /// Un champ de taille : ce que l'on y tape fixe ce côté, et l'autre champ suit ; en le quittant,
    /// il affiche la taille finale, ramenée à celle du cadre si elle la dépassait.
    /// </summary>
    private TextBox SizeBox(EditSide side, string name)
    {
        var box = new TextBox { Width = 72, TextAlignment = TextAlignment.Right, Padding = new Thickness(4, 2, 4, 2), MaxLength = 6 };
        AutomationProperties.SetName(box, name);
        AutomationProperties.SetAutomationId(box, side == EditSide.Width ? "width" : "height");
        box.PreviewTextInput += (_, e) => e.Handled = !e.Text.All(char.IsAsciiDigit);
        box.TextChanged += (_, _) =>
        {
            if (refreshing) return;
            var digits = new string(box.Text.Where(char.IsAsciiDigit).ToArray());
            session.SetSize(side, int.TryParse(digits, out var value) ? value : 0);
            Refresh(editing: box);
        };
        box.LostKeyboardFocus += (_, _) => Refresh();
        box.GotKeyboardFocus += (_, _) => box.SelectAll();
        return box;
    }

    /// <summary>Remet les champs, les proportions et l'aperçu d'accord avec les réglages.</summary>
    private void Refresh() => Refresh(editing: null);

    private void Refresh(TextBox? editing)
    {
        refreshing = true;
        try
        {
            var plan = session.Plan;
            foreach (var (box, value) in new[] { (width, plan.Width), (height, plan.Height) })
            {
                if (box == editing || box.Text == value.ToString()) continue;
                box.Text = value.ToString();
                // Le champ qui a le clavier : la prochaine frappe remplace la valeur.
                if (box.IsKeyboardFocused) box.SelectAll();
            }
            foreach (var (ratio, button) in ratios) button.IsChecked = ratio == session.Edit.Ratio;
            reset.IsEnabled = session.Edit != ImageEdit.None;
            preview.InvalidateVisual();
        }
        finally
        {
            refreshing = false;
        }
    }

    private async void Create()
    {
        if (!create.IsEnabled) return;
        SetBusy(true);
        var (created, message) = await perform(session.Edit, session.Plan);
        status.Text = message;
        status.Foreground = created ? Palette.Success : Brushes.Firebrick;
        if (!created)
        {
            SetBusy(false);
            return;
        }
        await Task.Delay(1200);
        Close();
    }

    private void SetBusy(bool busy)
    {
        create.IsEnabled = !busy;
        foreach (var input in inputs) input.IsEnabled = !busy;
    }
}

/// <summary>
/// L'aperçu et son cadre. Ce qui est hors du cadre est assombri ; les huit poignées et l'intérieur
/// se tirent à la souris. Où tombe le pointeur et ce que devient le cadre sont décidés par le cœur
/// partagé.
/// </summary>
internal sealed class FramePreview : FrameworkElement
{
    /// <summary>Marge autour de l'image, pour que les poignées des bords restent visibles.</summary>
    private const double Inset = 12;
    /// <summary>Distance à laquelle une poignée s'attrape.</summary>
    private const double Grip = 10;

    private static readonly Brush Backdrop = Frozen(new SolidColorBrush(Color.FromArgb(0x14, 0x00, 0x00, 0x00)));
    private static readonly Brush Shade = Frozen(new SolidColorBrush(Color.FromArgb(0x8C, 0x00, 0x00, 0x00)));
    private static readonly Pen Border = Frozen(new Pen(Brushes.White, 1.5));
    private static readonly Pen Outline = Frozen(new Pen(new SolidColorBrush(Color.FromArgb(0x80, 0x00, 0x00, 0x00)), 1));
    private static readonly Pen Thirds = Frozen(new Pen(new SolidColorBrush(Color.FromArgb(0x59, 0xFF, 0xFF, 0xFF)), 0.5));

    private readonly ResizeSession session;
    private readonly BitmapSource image;
    private (FrameHandle Handle, ImageFrame Start, Point Origin)? drag;

    /// <summary>Le cadre vient d'être tiré.</summary>
    public event Action? FrameChanged;

    public FramePreview(ResizeSession session, BitmapSource image)
    {
        this.session = session;
        this.image = image;
        RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.HighQuality);
    }

    private static T Frozen<T>(T value) where T : Freezable
    {
        value.Freeze();
        return value;
    }

    /// <summary>Place de l'image dans l'aperçu : entière et centrée.</summary>
    private Rect ImageArea()
    {
        var room = new Size(Math.Max(ActualWidth - Inset * 2, 1), Math.Max(ActualHeight - Inset * 2, 1));
        var scale = Math.Min(room.Width / Math.Max(session.Width, 1), room.Height / Math.Max(session.Height, 1));
        var fitted = new Size(session.Width * scale, session.Height * scale);
        return new Rect((ActualWidth - fitted.Width) / 2, (ActualHeight - fitted.Height) / 2, fitted.Width, fitted.Height);
    }

    protected override void OnRender(DrawingContext context)
    {
        // Le fond couvre tout l'aperçu : la souris y est reçue partout.
        context.DrawRoundedRectangle(Backdrop, null, new Rect(0, 0, ActualWidth, ActualHeight), 8, 8);
        var area = ImageArea();
        context.DrawImage(image, area);

        var frame = session.Edit.Frame;
        var kept = new Rect(area.X + frame.X * area.Width, area.Y + frame.Y * area.Height, frame.Width * area.Width, frame.Height * area.Height);
        var outside = new CombinedGeometry(GeometryCombineMode.Exclude, new RectangleGeometry(area), new RectangleGeometry(kept));
        context.DrawGeometry(Shade, null, outside);

        // Tiers, pour composer.
        foreach (var step in new[] { 1.0 / 3, 2.0 / 3 })
        {
            context.DrawLine(Thirds, new Point(kept.X + kept.Width * step, kept.Top), new Point(kept.X + kept.Width * step, kept.Bottom));
            context.DrawLine(Thirds, new Point(kept.Left, kept.Y + kept.Height * step), new Point(kept.Right, kept.Y + kept.Height * step));
        }
        context.DrawRectangle(null, Outline, Rect.Inflate(kept, 1, 1));
        context.DrawRectangle(null, Border, kept);

        var middle = new Point(kept.X + kept.Width / 2, kept.Y + kept.Height / 2);
        foreach (var x in new[] { kept.Left, middle.X, kept.Right })
        {
            foreach (var y in new[] { kept.Top, middle.Y, kept.Bottom })
            {
                if (x == middle.X && y == middle.Y) continue;
                context.DrawEllipse(Brushes.White, Outline, new Point(x, y), 5, 5);
            }
        }
    }

    private FrameHandle? HandleAt(Point point)
    {
        var area = ImageArea();
        return ImageEdit.HandleAt(
            session.Edit.Frame, (point.X - area.X) / area.Width, (point.Y - area.Y) / area.Height, Grip / area.Width, Grip / area.Height);
    }

    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e)
    {
        var point = e.GetPosition(this);
        if (HandleAt(point) is not { } handle) return;
        drag = (handle, session.Edit.Frame, point);
        CaptureMouse();
        e.Handled = true;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        var point = e.GetPosition(this);
        if (drag is not { } current)
        {
            Cursor = HandleAt(point) switch
            {
                FrameHandle.Move => Cursors.SizeAll,
                FrameHandle.TopLeft or FrameHandle.BottomRight => Cursors.SizeNWSE,
                FrameHandle.TopRight or FrameHandle.BottomLeft => Cursors.SizeNESW,
                FrameHandle.Top or FrameHandle.Bottom => Cursors.SizeNS,
                FrameHandle.Left or FrameHandle.Right => Cursors.SizeWE,
                _ => Cursors.Arrow,
            };
            return;
        }
        var area = ImageArea();
        session.Drag(current.Handle, (point.X - current.Origin.X) / area.Width, (point.Y - current.Origin.Y) / area.Height, current.Start);
        FrameChanged?.Invoke();
    }

    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        if (drag is null) return;
        drag = null;
        ReleaseMouseCapture();
    }
}

using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Bergamote.Core;
using Bergamote.Desktop;

namespace Bergamote.Windows.Tests;

/// <summary>L'écran « Redimensionner » : construit, affiché et réglé comme le ferait une personne.</summary>
public sealed class ResizeWindowTests
{
    private static IEnumerable<T> Inside<T>(DependencyObject parent) where T : DependencyObject
    {
        foreach (var child in LogicalTreeHelper.GetChildren(parent).OfType<DependencyObject>())
        {
            if (child is T match) yield return match;
            foreach (var deeper in Inside<T>(child)) yield return deeper;
        }
    }

    [Fact]
    public async Task TheScreenFollowsWhatIsChosenAndTyped()
    {
        var failure = await StaTask.Run(() =>
        {
            AppLanguage.Apply("fr");
            // Une image blanche de 4000 × 2500, dont l'aperçu fait 400 × 250.
            var pixels = Enumerable.Repeat((byte)255, 400 * 250 * 4).ToArray();
            var image = BitmapSource.Create(400, 250, 96, 96, PixelFormats.Bgr32, null, pixels, 400 * 4);
            image.Freeze();
            (ImageEdit Edit, EditPlan Plan)? performed = null;
            var window = new ResizeWindow([@"C:\photos\vacances.jpg"], image, 4000, 2500, (edit, plan) =>
            {
                performed = (edit, plan);
                return Task.FromResult((false, "Impossible d'écrire « vacances.jpg »"));
            });
            try
            {
                window.Show();
                window.UpdateLayout();
                Assert.Equal("Redimensionner « vacances.jpg »", window.Title);

                var boxes = Inside<TextBox>(window).ToDictionary(AutomationProperties.GetAutomationId);
                var (width, height) = (boxes["width"], boxes["height"]);
                Assert.Equal(("4000", "2500"), (width.Text, height.Text));

                // La largeur tapée : la hauteur suit, sans que le champ tapé soit réécrit.
                width.Text = "1000";
                Assert.Equal(("1000", "625"), (width.Text, height.Text));
                // Plus grande que l'image : la hauteur reste celle de l'image.
                width.Text = "9000";
                Assert.Equal("2500", height.Text);

                // Clarté d'un point de l'aperçu. WPF redessine à la prochaine mise en page : on la
                // provoque, sinon on photographierait l'état précédent.
                var preview = Inside<FramePreview>(window).Single();
                byte Brightness(double x, double y)
                {
                    window.UpdateLayout();
                    var rendered = new RenderTargetBitmap((int)preview.ActualWidth, (int)preview.ActualHeight, 96, 96, PixelFormats.Pbgra32);
                    rendered.Render(preview);
                    var pixel = new byte[4];
                    rendered.CopyPixels(new Int32Rect((int)(preview.ActualWidth * x), (int)(preview.ActualHeight * y), 1, 1), pixel, 4, 0);
                    return pixel[1];
                }
                Assert.True(Brightness(0.1, 0.4) > 230, "au départ, le cadre couvre toute l'image");

                // Un cadre carré : le plus grand, centré ; la taille saisie y est ramenée.
                var ratios = Inside<RadioButton>(window).ToList();
                Assert.Equal(["Libre", "1:1", "4:3", "3:2", "16:9"], ratios.Select(button => (string)button.Content));
                ratios[1].IsChecked = true;
                Assert.Equal(("2500", "2500"), (width.Text, height.Text));
                height.Text = "800";
                Assert.Equal("800", width.Text);

                // L'aperçu, redessiné : clair dans le cadre, assombri autour.
                Assert.True(Brightness(0.5, 0.4) > 230, "l'intérieur du cadre montre l'image");
                Assert.InRange(Brightness(0.1, 0.4), 60, 160);

                // « Créer » transmet les réglages ; un échec s'affiche et laisse l'écran ouvert.
                var create = Inside<Button>(window).Single(button => button.IsDefault);
                create.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
                Assert.NotNull(performed);
                Assert.Equal(new ImageRatio(1, 1), performed.Value.Edit.Ratio);
                Assert.Equal(new EditPlan(750, 0, 2500, 2500, 800, 800, true), performed.Value.Plan);
                var status = Inside<TextBlock>(window).Single(text => AutomationProperties.GetAutomationId(text) == "status");
                Assert.Equal("Impossible d'écrire « vacances.jpg »", status.Text);
                Assert.True(create.IsEnabled && window.IsVisible);

                // « Réinitialiser » revient à l'image entière.
                var reset = Inside<Button>(window).Single(button => (string)button.Content == "Réinitialiser");
                reset.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
                Assert.Equal(("4000", "2500"), (width.Text, height.Text));
                Assert.True(ratios[0].IsChecked);
                return (Exception?)null;
            }
            catch (Exception error)
            {
                return error;
            }
            finally
            {
                window.Close();
                System.Windows.Threading.Dispatcher.CurrentDispatcher.InvokeShutdown();
            }
        });
        if (failure is not null) throw new Xunit.Sdk.XunitException(failure.ToString());
    }
}

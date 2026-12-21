using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Media.Imaging;

namespace BingWallpaper.Desktop;

internal sealed class PhotoTile : Button
{
    protected override Type StyleKeyOverride => typeof(Button);
    public event Action? SelectionChanged;
    private static readonly IBrush Accent = Brush.Parse("#FF945C");
    private readonly Image image = new() { Stretch = Stretch.UniformToFill };
    private readonly Border frame = new()
    {
        BorderThickness = new Thickness(2), Padding = new Thickness(3), CornerRadius = new CornerRadius(12)
    };
    private readonly Border tick = new()
    {
        HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top,
        Margin = new Thickness(5), Height = 17, Width = 17, CornerRadius = new CornerRadius(9),
        Background = Accent,
        Child = new Avalonia.Controls.Shapes.Path
        {
            Data = Geometry.Parse("M4,8.5 L7,11.5 13,5.5"), Stroke = Brush.Parse("#21150C"),
            StrokeThickness = 1.8, StrokeLineCap = PenLineCap.Round, StrokeJoin = PenLineJoin.Round
        }
    };

    public Wallpaper Photo { get; }
    public Bitmap? Preview { get; private set; }
    public bool PreviewLoaded { get; private set; }
    public bool Selected
    {
        get => tick.Child!.IsVisible;
        set
        {
            tick.Child!.IsVisible = value;
            tick.Background = value ? Accent : Brush.Parse("#66000000");
            tick.BorderBrush = Brushes.White;
            tick.BorderThickness = new Thickness(value ? 0 : 1.5);
        }
    }

    public PhotoTile(Wallpaper photo, int index)
    {
        Photo = photo;
        Classes.Add("thumb");
        AutomationProperties.SetName(this, photo.Primary.TitleOrIdentifier);
        ToolTip.SetTip(this, photo.Primary.TitleOrIdentifier);
        tick.PointerPressed += (_, e) =>
        {
            if (!e.GetCurrentPoint(tick).Properties.IsLeftButtonPressed) return;
            e.Handled = true;
            Selected = !Selected;
            SelectionChanged?.Invoke();
        };
        frame.Child = new Border
        {
            Background = Brush.Parse("#343740"), CornerRadius = new CornerRadius(7), ClipToBounds = true,
            Child = new Grid
            {
                Children =
                {
                    new TextBlock { Text = (index + 1).ToString(), HorizontalAlignment = HorizontalAlignment.Center,
                        VerticalAlignment = VerticalAlignment.Center },
                    image, tick
                }
            }
        };
        Content = frame;
    }

    public void Highlight(bool active)
    {
        frame.BorderBrush = active ? Accent : Brushes.Transparent;
        if (active) this.BringIntoView();
    }

    public void SetPreview(Bitmap? bitmap)
    {
        PreviewLoaded = true;
        Preview = bitmap;
        image.Source = bitmap;
    }

    public void ClearPreview()
    {
        image.Source = null;
        Preview?.Dispose();
        Preview = null;
    }
}

using Avalonia.Controls;
using Avalonia.Interactivity;

namespace BingWallpaper.Desktop;

public partial class DailyWindow : Window
{
    private readonly DailySettings? previous = DailyService.Load();
    private readonly DailySettings current;
    private DailySettings draft;

    public DailyWindow() : this(new DownloadOptions().OutputDirectory, "4k") { }

    internal DailyWindow(string folder, string quality)
    {
        InitializeComponent();
        if (Screens.Primary is { } screen)
            Height = Math.Min(Height, screen.WorkingArea.Height / screen.Scaling - 56);
        current = new DailySettings(true, folder, quality, DateOnly.FromDateTime(DateTime.Today));
        draft = previous ?? current;
        EnabledSwitch.IsChecked = previous is not null;
        Policy.SelectedIndex = draft.DeleteAfterDays.HasValue ? 1 : 0;
        Days.Value = draft.DeleteAfterDays ?? 30;
        SetDesktop.IsChecked = draft.SetDesktop;
        RotateToday.IsChecked = draft.RotationMinutes.HasValue;
        Minutes.Value = draft.RotationMinutes ?? 60;
        SetDesktop.IsCheckedChanged += (_, _) => Update();
        RotateToday.IsCheckedChanged += (_, _) => Update();
        EnabledSwitch.IsCheckedChanged += (_, _) => Update();
        Policy.SelectionChanged += (_, _) => Update();
        Update();
    }

    private void UseCurrentClick(object? sender, RoutedEventArgs e)
    {
        draft = current;
        Update();
    }

    private void Update()
    {
        var enabled = EnabledSwitch.IsChecked == true;
        var delete = Policy.SelectedIndex == 1;
        Retention.IsEnabled = DesktopOptions.IsEnabled = enabled;
        var setDesktop = SetDesktop.IsChecked == true;
        var rotate = setDesktop && RotateToday.IsChecked == true;
        RotateToday.IsEnabled = setDesktop;
        Minutes.IsEnabled = rotate;
        DesktopHint.Text = !setDesktop ? "Save photos without changing your desktop."
            : rotate ? "Only today’s photos rotate. If there’s just one, it stays on screen."
            : "Use the first available photo each day and keep it until the next day.";
        UseCurrent.IsVisible = draft.Folder != current.Folder || draft.Quality != current.Quality;
        Destination.Text = draft.Folder;
        ToolTip.SetTip(Destination, draft.Folder);
        Resolution.Text = MainWindow.SizeText(draft.Quality);
        Age.IsVisible = delete;
        RetentionHint.Text = delete
            ? "Permanently deletes unchanged daily photos in this folder after this many days from download, including earlier daily downloads."
            : "No files will be deleted. Manual downloads and other files are always left alone.";
        RetentionHint.Foreground = Avalonia.Media.Brush.Parse(delete ? "#FFAF84" : "#BEC3CF");
        Status.Text = !enabled ? "Off · No background activity or automatic changes."
            : previous is null ? "Starts when you save. Choose the folder and size in the main window."
            : "Last check · " + DailyService.LastCheck();
        Save.Content = !enabled && previous != null ? "Turn off" : delete && enabled ? "Save and allow deletion" : "Save changes";
    }

    private void CancelClick(object? sender, RoutedEventArgs e) => Close(false);

    private void SaveClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            DailySettings? plan = null;
            if (EnabledSwitch.IsChecked == true)
            {
                int? days = null;
                if (Policy.SelectedIndex == 1)
                {
                    if (Days.Value is not (>= 1 and <= 3650) || Days.Value != decimal.Truncate(Days.Value.Value))
                        throw new ArgumentException("Choose a whole number of days from 1 to 3650.");
                    days = (int)Days.Value.Value;
                }
                var setDesktop = SetDesktop.IsChecked == true;
                int? minutes = null;
                if (setDesktop && RotateToday.IsChecked == true)
                {
                    if (Minutes.Value is not (>= 1 and <= 1440) || Minutes.Value != decimal.Truncate(Minutes.Value.Value))
                        throw new ArgumentException("Choose a whole number of minutes from 1 to 1440.");
                    minutes = (int)Minutes.Value.Value;
                }
                plan = draft with { DeleteAfterDays = days, SetDesktop = setDesktop, RotationMinutes = minutes };
            }
            DailyService.Apply(plan);
            Close(true);
        }
        catch (Exception ex)
        {
            Error.Text = ex.Message;
            Error.IsVisible = true;
        }
    }
}

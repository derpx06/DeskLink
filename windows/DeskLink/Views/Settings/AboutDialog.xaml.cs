using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Settings;

/// <summary>Which DeskLink this is, what is new in it, where to go with a problem, and whose work comes with it.</summary>
public sealed partial class AboutDialog : ContentDialog
{
    AboutDialog(AboutWords about)
    {
        InitializeComponent();
        Version.Text = $"Version {about.Version}";
        (Maker.Content, Maker.NavigateUri) = ($"Made by {about.By}", new(about.Profile));
        (Site.NavigateUri, Star.NavigateUri, Help.NavigateUri, Issues.NavigateUri, Private.NavigateUri) = (new(about.Website), new(about.Repo), new(about.Contribute), new(about.Issues), new(about.Privacy));
        (Lead.Text, News.ItemsSource) = (about.News.Lead, about.News.Lines);
        Details.Text = about.Details.Trim();
        (Mine.Text, Notices.ItemsSource) = (about.Copyright, about.Notices);
    }

    public static async Task Open(XamlRoot root) => await Dialogs.Show(new AboutDialog(Desk.Ask<AboutWords>("about")!) { XamlRoot = root });

    void Copy(object sender, RoutedEventArgs e)
    {
        if (After.Copy(Details.Text)) CopyIt.Content = "Copied";
    }
}

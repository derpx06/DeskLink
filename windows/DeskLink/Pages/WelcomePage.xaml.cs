using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Animation;

namespace DeskLink.Pages;

public sealed partial class WelcomePage : Page
{
    public WelcomePage()
    {
        InitializeComponent();
        Loaded += (_, _) => Start.Focus(FocusState.Programmatic);
    }

    void Pair(object sender, RoutedEventArgs e) =>
        Frame.Navigate(typeof(PairPage), null, new SlideNavigationTransitionInfo { Effect = SlideNavigationTransitionEffect.FromRight });

    async void GetApp(object sender, RoutedEventArgs e) =>
        await Windows.System.Launcher.LaunchUriAsync(new("https://github.com/derpx06/DeskLink/releases"));
}

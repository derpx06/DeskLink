using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Theme;

/// <summary>Words a screen reader says whenever they change. Windows only marks such words (LiveSetting); that they changed, the
/// app has to tell.</summary>
public static class Live
{
    public static readonly DependencyProperty SaysProperty =
        DependencyProperty.RegisterAttached("Says", typeof(AutomationLiveSetting), typeof(Live), new(AutomationLiveSetting.Off, Marked));

    public static AutomationLiveSetting GetSays(DependencyObject of) => (AutomationLiveSetting)of.GetValue(SaysProperty);
    public static void SetSays(DependencyObject of, AutomationLiveSetting how) => of.SetValue(SaysProperty, how);

    static void Marked(DependencyObject of, DependencyPropertyChangedEventArgs e)
    {
        AutomationProperties.SetLiveSetting(of, (AutomationLiveSetting)e.NewValue);
        of.RegisterPropertyChangedCallback(TextBlock.TextProperty, (changed, _) => Say((TextBlock)changed));
    }

    public static void Say(TextBlock words)
    {
        if (words.Text.Length == 0 || !AutomationPeer.ListenerExists(AutomationEvents.LiveRegionChanged)) return;
        // Most are shown right after their words were set, and hidden ones are not read.
        words.DispatcherQueue.TryEnqueue(() =>
            (FrameworkElementAutomationPeer.FromElement(words) ?? FrameworkElementAutomationPeer.CreatePeerForElement(words))
                ?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged));
    }
}

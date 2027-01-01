using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace DeskLink.Views.Find;

/// <summary>
/// "Find anything": the results under the title bar's box. The box keeps the keys all the time, so typing goes on while
/// the arrows move in the list; a screen reader is told what they come to.
/// </summary>
public sealed partial class FindPanel : UserControl
{
    const int Screenful = 6;
    const double Widest = 640, Edge = 16;

    readonly List<FindRow> made = [];
    TextBox box = null!;
    Control? before;
    long opening;
    int shown, chosen;
    bool reading, again, enter;

    public FindPanel()
    {
        InitializeComponent();
        SizeChanged += (_, _) => Place();
    }

    /// <summary>Under the middle of the box, as far as the window has room.</summary>
    void Place()
    {
        if (box is null || ActualWidth <= 2 * Edge) return;
        Card.Width = Math.Min(Widest, ActualWidth - 2 * Edge);
        var middle = box.TransformToVisual(this).TransformPoint(new(box.ActualWidth / 2, 0)).X;
        Card.Margin = new(Math.Clamp(middle - Card.Width / 2, Edge, ActualWidth - Edge - Card.Width), 2, 0, 24);
    }

    public bool IsOpen => Visibility == Visibility.Visible;

    /// <summary>Follows what is typed in <paramref name="box"/>.</summary>
    public void Attach(TextBox box)
    {
        this.box = box;
        box.TextChanged += (_, _) =>
        {
            if (IsOpen) Fill();
            else if (box.Text.Length > 0) Open();
        };
        // A click in the box opens it; coming to it with Tab does not, or it would open on the way past.
        box.Tapped += (_, _) => Open();
        box.PreviewKeyDown += Key;
        box.LostFocus += (_, _) => { if (IsOpen && FocusManager.GetFocusedElement(XamlRoot) is not null) Shut(back: false); };
    }

    /// <summary>Opens the list, or closes it when it is open.</summary>
    public void Toggle()
    {
        if (IsOpen) { Shut(back: true); return; }
        before = FocusManager.GetFocusedElement(XamlRoot) as Control;
        box.Focus(FocusState.Keyboard);
        Open();
    }

    void Open()
    {
        if (IsOpen) return;
        try { Desk.Call("find_open", Desk.Current?.Id); }
        catch (Exception reason) when (reason is EngineException or DllNotFoundException) { App.Main.Say(reason.Message); return; }
        // Those of the last time, until the new ones are there.
        Rows.Children.Clear();
        shown = 0;
        Visibility = Visibility.Visible;
        Place();
        Fill();
        Appear();
    }

    void Appear()
    {
        Veil.Opacity = .35;
        if (!new Windows.UI.ViewManagement.UISettings().AnimationsEnabled) return;
        var with = Microsoft.UI.Xaml.Media.CompositionTarget.GetCompositorForCurrentThread();
        var ease = with.CreateCubicBezierEasingFunction(new(.1f, .9f), new(.2f, 1));
        var fade = with.CreateScalarKeyFrameAnimation();
        fade.InsertKeyFrame(0, 0);
        fade.InsertKeyFrame(1, 1, ease);
        fade.Duration = TimeSpan.FromMilliseconds(140);
        fade.Target = "Opacity";
        var drop = with.CreateVector3KeyFrameAnimation();
        drop.InsertKeyFrame(0, new(0, -10, 48));
        drop.InsertKeyFrame(1, new(0, 0, 48), ease);
        drop.Duration = TimeSpan.FromMilliseconds(180);
        drop.Target = "Translation";
        // Asked of the card, not of its visual, which does not always have a translation yet when the card has just come up.
        Card.StartAnimation(fade);
        Card.StartAnimation(drop);
    }

    /// <summary>Leaves it. The keys go <paramref name="back"/> to where they were.</summary>
    void Shut(bool back)
    {
        Hide(back);
        Desk.Call("find_close");
    }

    void Hide(bool back)
    {
        Visibility = Visibility.Collapsed;
        Veil.Opacity = 0;
        box.Text = "";
        if (back && !(before is { IsLoaded: true } && before.Focus(FocusState.Programmatic))) App.Main.FocusPage();
        before = null;
    }

    void Leave(object sender, PointerRoutedEventArgs e)
    {
        e.Handled = true;
        Shut(back: true);
    }

    /// <summary>Searches away from this thread; of what is typed meanwhile only the last is searched for, and drawn.</summary>
    async void Fill()
    {
        again = true;
        if (reading) return;
        reading = true;
        try
        {
            while (again && IsOpen)
            {
                again = false;
                var words = box.Text;
                var found = await Task.Run(() => Desk.Ask<Found>("find", words));
                if (!again && IsOpen) Draw(found!);
            }
        }
        catch (EngineException e) { enter = false; App.Main.Say(e.Message, InfoBarSeverity.Error); }
        finally { reading = false; }
        // Enter was pressed before its rows were there.
        if (enter && IsOpen && shown > 0) Choose(made[chosen]);
        enter = false;
    }

    void Draw(Found found)
    {
        opening = found.Opening;
        Scope.Text = found.Scope;
        Count.Text = found.Count;
        Rows.Children.Clear();
        shown = 0;
        foreach (var group in found.Groups)
        {
            Rows.Children.Add(new TextBlock
            {
                Text = group.Title, Margin = new(9, shown == 0 ? 6 : 14, 9, 4), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                Style = (Style)Application.Current.Resources["DlSmall"],
            });
            foreach (var row in group.Rows)
            {
                if (shown == made.Count) Make();
                made[shown].Say(row, ActualTheme);
                Rows.Children.Add(made[shown++]);
            }
        }
        if (found.Nothing is [var title, var words]) None.Say(title, words);
        None.Visibility = Show.If(found.Nothing is not null);
        Scroll.Visibility = Show.If(found.Nothing is null);
        Scroll.ChangeView(null, 0, null, true);
        Move(0, $"{found.Count}. ");
    }

    void Make()
    {
        var row = new FindRow();
        row.Click += (_, _) => Choose(row);
        made.Add(row);
    }

    void Move(int to, string first = "")
    {
        chosen = Math.Clamp(to, 0, Math.Max(shown - 1, 0));
        for (var at = 0; at < shown; at++) made[at].Mark(at == chosen, ActualTheme);
        var said = shown == 0 ? first : first + made[chosen].Said;
        FrameworkElementAutomationPeer.FromElement(box)?.RaiseNotificationEvent(
            AutomationNotificationKind.Other, AutomationNotificationProcessing.ImportantMostRecent, said, "find");
        if (shown == 0 || first.Length > 0) return;
        // The group's name comes into view with its first row.
        made[chosen].StartBringIntoView(new() { AnimationDesired = false, TargetRect = new(0, chosen == 0 ? -40 : 0, 1, made[chosen].ActualHeight + 8) });
    }

    void Key(object sender, KeyRoutedEventArgs e)
    {
        if (!IsOpen)
        {
            if (e.Key != VirtualKey.Down) return;
            e.Handled = true;
            Open();
            return;
        }
        switch (e.Key)
        {
            case VirtualKey.Down: Move(chosen + 1); break;
            case VirtualKey.Up: Move(chosen - 1); break;
            case VirtualKey.PageDown: Move(chosen + Screenful); break;
            case VirtualKey.PageUp: Move(chosen - Screenful); break;
            case VirtualKey.Enter when reading: enter = true; break;
            case VirtualKey.Enter when shown > 0: Choose(made[chosen]); break;
            case VirtualKey.Escape: Shut(back: true); break;
            default: return;
        }
        e.Handled = true;
    }

    void Choose(FindRow row)
    {
        // Hidden first: what it opens takes the keys, and they stay there. The engine needs its list until it has chosen.
        Hide(back: true);
        After.Do("find_choose", new JsonArray(opening, row.At));
        Desk.Call("find_close");
    }
}

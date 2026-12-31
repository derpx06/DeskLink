using System.Numerics;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;

namespace DeskLink.Views;

/// <summary>The welcome's picture. It comes together once: the phone slides in, then the file crosses over.</summary>
public sealed partial class LinkScene : UserControl
{
    public LinkScene()
    {
        InitializeComponent();
        Loaded += (_, _) =>
        {
            if (!new Windows.UI.ViewManagement.UISettings().AnimationsEnabled) return;
            Come(Phone, new(-60, 40, 0), 0);
            Come(File, new(-90, 30, 24), 350);
        };
    }

    static void Come(Microsoft.UI.Xaml.UIElement what, Vector3 from, int after)
    {
        var compositor = ElementCompositionPreview.GetElementVisual(what).Compositor;
        var ease = compositor.CreateCubicBezierEasingFunction(new(.16f, 1), new(.3f, 1));
        var move = compositor.CreateVector3KeyFrameAnimation();
        move.Target = "Translation";
        move.InsertKeyFrame(0, from);
        move.InsertKeyFrame(1, new(0, 0, from.Z), ease);
        var show = compositor.CreateScalarKeyFrameAnimation();
        show.Target = "Opacity";
        show.InsertKeyFrame(0, 0);
        show.InsertKeyFrame(1, 1, ease);
        move.Duration = show.Duration = TimeSpan.FromMilliseconds(900);
        move.DelayTime = show.DelayTime = TimeSpan.FromMilliseconds(after);
        move.DelayBehavior = show.DelayBehavior = Microsoft.UI.Composition.AnimationDelayBehavior.SetInitialValueBeforeDelay;
        what.StartAnimation(move);
        what.StartAnimation(show);
    }
}

using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.Numerics;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media.Animation;

namespace DeskLink.Theme;

/// <summary>The small motions every page shares, so they all have one pace: a press gives a little, what comes settles in, a bar
/// glides. None of it when Windows has its animations off.</summary>
public static class Motion
{
    static readonly TimeSpan Quick = TimeSpan.FromMilliseconds(120), Calm = TimeSpan.FromMilliseconds(200);
    static readonly Windows.UI.ViewManagement.UISettings system = new();

    public static bool On => system.AnimationsEnabled;

    // ── A press gives a little ──────────────────────────────────────────────
    public static readonly DependencyProperty PressProperty =
        DependencyProperty.RegisterAttached("Press", typeof(bool), typeof(Motion), new(false, Pressing));

    public static bool GetPress(DependencyObject of) => (bool)of.GetValue(PressProperty);
    public static void SetPress(DependencyObject of, bool how) => of.SetValue(PressProperty, how);

    static void Pressing(DependencyObject of, DependencyPropertyChangedEventArgs e)
    {
        if (of is not ButtonBase button || e.NewValue is not true) return;
        // The button's own state, so the keyboard gives as the pointer does and a finger that slides off lets go.
        button.RegisterPropertyChangedCallback(ButtonBase.IsPressedProperty, (_, _) =>
        {
            if (button.IsPressed && !On) return;
            button.ScaleTransition ??= new() { Duration = Quick };
            button.CenterPoint = new((float)button.ActualWidth / 2, (float)button.ActualHeight / 2, 0);
            button.Scale = button.IsPressed ? new Vector3(.975f, .975f, 1) : Vector3.One;
        });
    }

    // ── What is shown rises in, what is hidden fades ────────────────────────
    public static readonly DependencyProperty AppearProperty =
        DependencyProperty.RegisterAttached("Appear", typeof(bool), typeof(Motion), new(false, Appearing));

    public static bool GetAppear(DependencyObject of) => (bool)of.GetValue(AppearProperty);
    public static void SetAppear(DependencyObject of, bool how) => of.SetValue(AppearProperty, how);

    static void Appearing(DependencyObject of, DependencyPropertyChangedEventArgs e)
    {
        if (of is not UIElement element || e.NewValue is not true || !On) return;
        ElementCompositionPreview.SetIsTranslationEnabled(element, true);
        var by = ElementCompositionPreview.GetElementVisual(element).Compositor;
        var show = by.CreateAnimationGroup();
        show.Add(Fade(by));
        show.Add(Rise(by, 10));
        ElementCompositionPreview.SetImplicitShowAnimation(element, show);
        var hide = by.CreateScalarKeyFrameAnimation();
        hide.InsertKeyFrame(1, 0);
        (hide.Duration, hide.Target) = (Quick, "Opacity");
        ElementCompositionPreview.SetImplicitHideAnimation(element, hide);
    }

    /// <summary>Lets <paramref name="element"/>, which has just come, settle into its place.</summary>
    public static void Settle(UIElement element)
    {
        if (!On) return;
        ElementCompositionPreview.SetIsTranslationEnabled(element, true);
        var visual = ElementCompositionPreview.GetElementVisual(element);
        visual.StartAnimation("Opacity", Fade(visual.Compositor));
        visual.StartAnimation("Translation", Rise(visual.Compositor, -8));
    }

    /// <summary>Rows that join a list already on show settle in. Its first rows are simply there.</summary>
    public static void Settles<T>(ItemsRepeater list, ObservableCollection<T> rows)
    {
        var came = new HashSet<object>();
        // A row further down than the window is not drawn yet, and must not settle when it is scrolled to: one layout, then forgotten.
        void Forget(object? sender, object e)
        {
            list.LayoutUpdated -= Forget;
            came.Clear();
        }
        rows.CollectionChanged += (_, e) =>
        {
            if (e.Action != NotifyCollectionChangedAction.Add || !On || !list.IsLoaded || rows.Count == 1) return;
            if (came.Count == 0) list.LayoutUpdated += Forget;
            came.Add(e.NewItems![0]!);
        };
        list.ElementPrepared += (_, e) =>
        {
            if (e.Index < rows.Count && came.Remove(rows[e.Index]!)) Settle(e.Element);
        };
    }

    /// <summary>A number that changed: one small beat.</summary>
    public static void Beat(FrameworkElement element)
    {
        if (!On || !element.IsLoaded) return;
        var visual = ElementCompositionPreview.GetElementVisual(element);
        visual.CenterPoint = new((float)element.ActualWidth / 2, (float)element.ActualHeight / 2, 0);
        var beat = visual.Compositor.CreateVector3KeyFrameAnimation();
        beat.InsertKeyFrame(.4f, new(1.18f, 1.18f, 1));
        beat.InsertKeyFrame(1, Vector3.One);
        beat.Duration = Calm;
        visual.StartAnimation("Scale", beat);
    }

    /// <summary>Moves a bar forward smoothly. Back (it began again), hidden or without animations, at once.</summary>
    public static void Glide(ProgressBar bar, double to)
    {
        if (to == bar.Value) return;
        if (!On || !bar.IsLoaded || to < bar.Value)
        {
            bar.Value = to;
            return;
        }
        var glide = new DoubleAnimation { From = bar.Value, To = to, Duration = Calm, EnableDependentAnimation = true };
        Storyboard.SetTarget(glide, bar);
        Storyboard.SetTargetProperty(glide, "Value");
        // The value itself is set too, so it is right the moment anything asks (a screen reader, the next look).
        glide.FillBehavior = FillBehavior.Stop;
        bar.Value = to;
        new Storyboard { Children = { glide } }.Begin();
    }

    static ScalarKeyFrameAnimation Fade(Compositor by)
    {
        var fade = by.CreateScalarKeyFrameAnimation();
        fade.InsertKeyFrame(0, 0);
        fade.InsertKeyFrame(1, 1);
        (fade.Duration, fade.Target) = (Calm, "Opacity");
        return fade;
    }

    static Vector3KeyFrameAnimation Rise(Compositor by, float from)
    {
        var rise = by.CreateVector3KeyFrameAnimation();
        rise.InsertKeyFrame(0, new(0, from, 0));
        rise.InsertKeyFrame(1, Vector3.Zero, by.CreateCubicBezierEasingFunction(new(.1f, .9f), new(.2f, 1)));
        (rise.Duration, rise.Target) = (Calm, "Translation");
        return rise;
    }
}

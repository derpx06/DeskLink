using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Views.Terminals;

/// <summary>One shared terminal in the list: what it is, who has it open, and its last lines. The whole card opens it.</summary>
public sealed partial class TerminalCard : UserControl
{
    TerminalSession? drawn;

    public TerminalCard() => InitializeComponent();

    public event Action<string>? Opened;

    public string Id => drawn?.Id ?? "";

    public void Draw(TerminalSession session)
    {
        AutomationProperties.SetName(Whole, session.Label);
        (Heading.Text, Origin.Text, State.Text) = (session.Title, session.Origin, session.State);
        Dot.Fill = Show.Tone(session.Tone, ActualTheme);
        var (soft, ink) = session.Tint switch
        {
            "pink" => ("DlBadSoftBrush", "DlBadBrush"),
            "amber" => ("DlWarnSoftBrush", "DlWarnBrush"),
            "blue" => ("DlAccentSoftBrush", "DlAccentBrush"),
            "green" => ("DlGoodSoftBrush", "DlGoodBrush"),
            _ => ("DlRaisedBrush", "DlHintBrush"),
        };
        (Tile.Background, Glyph.Foreground) = (Show.Brush(soft, ActualTheme), Show.Brush(ink, ActualTheme));
        Lines.Opacity = session.Running ? 1 : .6;
        if (drawn is null || !Same(drawn.Lines, session.Lines) || drawn.Running != session.Running) Fill(session);
        drawn = session;
    }

    static bool Same(TerminalSpan[][] one, TerminalSpan[][] other) =>
        one.Length == other.Length && one.Zip(other).All(pair => pair.First.SequenceEqual(pair.Second));

    void Fill(TerminalSession session)
    {
        Lines.Inlines.Clear();
        if (session.Lines.Length == 0) Lines.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = "No output yet", Foreground = new SolidColorBrush(Ink.Of("#8B9099")) });
        foreach (var line in session.Lines)
        {
            if (Lines.Inlines.Count > 0) Lines.Inlines.Add(new LineBreak());
            foreach (var span in line)
            {
                var ink = span.Color is { } colour ? Ink.Of(colour) : Ink.Text;
                Lines.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run
                {
                    Text = span.Text,
                    Foreground = new SolidColorBrush(ink) { Opacity = span.Dim ? .65 : 1 },
                    FontWeight = span.Bold ? FontWeights.Bold : FontWeights.Normal,
                    FontStyle = span.Italic ? Windows.UI.Text.FontStyle.Italic : Windows.UI.Text.FontStyle.Normal,
                    TextDecorations = span.Underline ? Windows.UI.Text.TextDecorations.Underline : Windows.UI.Text.TextDecorations.None,
                });
            }
        }
        if (session.Running && session.Lines.Length > 0) Lines.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = " \u2588", Foreground = new SolidColorBrush(Ink.Of("#86D3A8")) });
    }

    void Press(object sender, RoutedEventArgs e) => Opened?.Invoke(Id);
}

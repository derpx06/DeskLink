using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

public sealed partial class FirewallCard : UserControl
{
    /// <summary>The need whose button has Windows ask; the other one opens Windows' own page.</summary>
    const string Asks = "firewall";

    Need? need;

    public FirewallCard()
    {
        InitializeComponent();
        Loaded += (_, _) => { Desk.Changed += Draw; Desk.Happened += Answered; Draw(); };
        Unloaded += (_, _) => { Desk.Changed -= Draw; Desk.Happened -= Answered; };
    }

    /// <summary>Only while the device shown is not connected: one that is has found its way.</summary>
    public bool WhenAway { get; set; }

    void Draw()
    {
        need = Desk.State.Needs.FirstOrDefault(one => one.Id is Asks or "firewall-blocks-all");
        Visibility = Show.If(need is not null && !(WhenAway && Desk.Current is { FeatureTransportReady: true }));
        if (need is null) { Let.IsEnabled = true; return; }
        (Title.Text, Words.Text, Let.Content) = (need.Title, need.Detail, need.Button);
    }

    /// <summary>Windows asks now; the button is back when the answer was no.</summary>
    void LetIn(object sender, RoutedEventArgs e)
    {
        Let.IsEnabled = false;
        if (!Explain.Fix(need!, null) || need?.Id != Asks) Let.IsEnabled = true;
    }

    void Answered(string what, JsonNode? with)
    {
        if (what == "error") Let.IsEnabled = true;
    }
}

using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Settings;

/// <summary>Asks for the session password, twice.</summary>
public sealed partial class PasswordDialog : ContentDialog
{
    bool done;

    PasswordDialog()
    {
        InitializeComponent();
        Look();
    }

    /// <summary>True: there is a new one.</summary>
    public static async Task<bool> Ask(XamlRoot root)
    {
        var dialog = new PasswordDialog { XamlRoot = root };
        await Dialogs.Show(dialog);
        return dialog.done;
    }

    JsonArray Both => new(One.Password, Two.Password);

    void Look(object sender, RoutedEventArgs e) => Look();

    void Look()
    {
        var words = Desk.Ask<PasswordWords>("password_words", Both)!;
        (Title, Words.Text, Problem.Text, IsPrimaryButtonEnabled) = (words.Title, words.Words, words.Problem ?? "", words.Ready);
    }

    void Set(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        try { Desk.Call("set_password", Both); done = true; }
        catch (EngineException e) { Problem.Text = e.Message; args.Cancel = true; }
    }
}

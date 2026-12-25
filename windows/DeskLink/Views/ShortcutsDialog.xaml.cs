using DeskLink.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

public sealed record KeyGroup(string Title, KeyRow[] Keys);

public sealed record KeyRow(string Does, string Keys);

/// <summary>The keys of this window. They are Windows' own way to write and press them, so they are kept here.</summary>
public sealed partial class ShortcutsDialog : ContentDialog
{
    static readonly KeyGroup[] all =
    [
        new("Everywhere",
        [
            new("Find anything", "Ctrl+K"), new("Send files", "Ctrl+O"), new("Home, Files, Notes, Notifications, Terminals, Contacts", "Ctrl+1 to 6"),
            new("Settings", "Ctrl+,"), new("Dial a number", "Ctrl+Shift+D"), new("Connection history", "Ctrl+H"), new("This list", "F1"),
        ]),
        new("Notes",
        [
            new("New note", "Ctrl+N"), new("Insert a link", "Ctrl+K"), new("Find in the open note", "Ctrl+F"), new("Pin the open note", "Ctrl+Shift+P"),
            new("Find anything, while writing", "Ctrl+Shift+K"),
        ]),
        new("Terminals",
        [
            new("Copy", "Ctrl+Shift+C"), new("Paste", "Ctrl+V"), new("Select everything", "Ctrl+Shift+A"), new("Look back", "Shift+Page Up"),
            new("Bigger, smaller, usual size", "Ctrl + \u2212 0"), new("Find anything", "Ctrl+Shift+K"), new("Out of the terminal", "Ctrl+Tab"),
        ]),
        new("A device's screen", [new("Full screen", "F11"), new("Out of full screen", "Esc"), new("Out of the picture", "Ctrl+Tab")]),
    ];

    ShortcutsDialog()
    {
        InitializeComponent();
        Groups.ItemsSource = all;
    }

    public static async Task Open(XamlRoot root) => await Dialogs.Show(new ShortcutsDialog { XamlRoot = root });
}

using System.Text.Json.Nodes;
using DeskLink.Shell;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Notes;

/// <summary>When to be reminded of a note, or its meeting.</summary>
public sealed partial class ReminderDialog : ContentDialog
{
    readonly string note;
    readonly ReminderForm form;
    bool changed;

    ReminderDialog(string note, ReminderForm form)
    {
        InitializeComponent();
        (this.note, this.form) = (note, form);
        var now = form.Reminder;
        Often.ItemsSource = form.Repeats;
        Often.SelectedItem = form.Repeats.First(choice => choice.Key == now.Repeat);
        Leads.ItemsSource = form.Leads;
        foreach (var lead in form.Leads.Where(lead => now.Lead.Contains(lead.Minutes))) Leads.SelectedItems.Add(lead);
        var lengths = form.Lengths.Select(length => new Lead(length, length == 0 ? "No end" : $"{length} minutes")).ToArray();
        Long.ItemsSource = lengths;
        Long.SelectedItem = lengths.FirstOrDefault(length => length.Minutes == (now.Minutes ?? 0)) ?? lengths[0];
        (About.Text, Place.Text) = (now.Text, now.Place);
        Kind.SelectedItem = Kind.Items[now.Kind == "meeting" ? 1 : 0];
        var start = DateTimeOffset.FromUnixTimeSeconds(now.At).LocalDateTime;
        // A repeating one may have started before today: its first day stays, or saving would move it.
        Day.MinDate = form.IsSet && start < DateTime.Today ? start.Date : DateTime.Today;
        Put(start);
        var today = DateTime.Now;
        Offer("In an hour", today.AddHours(1));
        if (today.Hour < 17) Offer("This evening", today.Date.AddHours(18));
        if (form.Tomorrow is { } tomorrow) Offer("Tomorrow", DateTimeOffset.FromUnixTimeSeconds(tomorrow).LocalDateTime);
        if (!form.IsSet) return;
        (Title, PrimaryButtonText, SecondaryButtonText) = ("Reminder", "Save", "Remove");
        SecondaryButtonClick += (_, _) => changed = NoteDoing.Do("forget", note) is not null;
    }

    /// <summary>Asks; true: the reminder is another one now.</summary>
    public static async Task<bool> Ask(XamlRoot root, string note)
    {
        var dialog = new ReminderDialog(note, Desk.Ask<ReminderForm>("note_reminder", note)!) { XamlRoot = root };
        await Dialogs.Show(dialog);
        if (dialog.changed) Desk.Call("look");
        return dialog.changed;
    }

    void Offer(string words, DateTime at)
    {
        var button = new Button { Content = words };
        button.Click += (_, _) => Put(at);
        Quick.Children.Add(button);
    }

    void Put(DateTime at)
    {
        Day.Date = at.Date;
        Hour.Time = new(at.Hour, at.Minute, 0);
    }

    void PickKind(SelectorBar sender, SelectorBarSelectionChangedEventArgs args) => Meeting.Visibility = Show.If(sender.SelectedItem == sender.Items[1]);

    void PickLeads(object sender, SelectionChangedEventArgs e)
    {
        // The oldest choice makes room for a third.
        if (Leads.SelectedItems.Count > 2) Leads.SelectedItems.RemoveAt(0);
    }

    void Set(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        // It stays open, with the reason, when the engine refuses it.
        args.Cancel = true;
        if (Day.Date is not { } day) { Refuse("Choose a day."); return; }
        var meeting = Meeting.Visibility == Visibility.Visible;
        var at = new DateTimeOffset(DateTime.SpecifyKind(day.Date + Hour.Time, DateTimeKind.Local));
        var reminder = new JsonObject
        {
            ["kind"] = meeting ? "meeting" : "reminder",
            ["text"] = About.Text.Trim(),
            ["at"] = at.ToUnixTimeSeconds(),
            ["repeat"] = ((Choice)Often.SelectedItem).Key,
            ["lead"] = new JsonArray(meeting ? [.. Leads.SelectedItems.Cast<Lead>().Select(lead => (JsonNode)lead.Minutes)] : []),
            ["minutes"] = meeting && ((Lead)Long.SelectedItem).Minutes is > 0 and var length ? length : null,
            ["place"] = meeting ? Place.Text.Trim() : "",
            ["notified"] = 0,
            ["snooze"] = null,
        };
        try { Desk.Call("note_do", new JsonObject { ["remind"] = new JsonArray(note, reminder) }); }
        catch (EngineException e) { Refuse(e.Message); return; }
        changed = true;
        args.Cancel = false;
    }

    void Refuse(string why)
    {
        Problem.Text = why;
        Problem.Visibility = Visibility.Visible;
    }
}

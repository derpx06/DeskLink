using System.Collections.ObjectModel;
using System.ComponentModel;

namespace DeskLink.Model;

/// <summary>A row of a list that stays the same row while what it shows changes, so focus, an open menu and typed words stay.</summary>
public abstract class Entry<T>(string key, T value) : INotifyPropertyChanged
{
    T value = value;

    public string Key { get; } = key;

    public T Value
    {
        get => value;
        set
        {
            if (Equals(this.value, value)) return;
            this.value = value;
            PropertyChanged?.Invoke(this, new(nameof(Value)));
        }
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>What a screen reader says of the row.</summary>
    public override string ToString() => $"{value}";
}

static class Entries
{
    /// <summary>Makes <paramref name="list"/> show <paramref name="now"/>, touching only the rows that came, went, moved or changed.</summary>
    public static void Follow<E, T>(this ObservableCollection<E> list, IReadOnlyList<T> now, Func<T, string> key, Func<string, T, E> make) where E : Entry<T> =>
        list.Follow<E, T, T>(now, key, make, one => one);

    /// <summary>The same, for rows that show <paramref name="shown"/> of each thing.</summary>
    public static void Follow<E, T, V>(this ObservableCollection<E> list, IReadOnlyList<T> now, Func<T, string> key, Func<string, T, E> make, Func<T, V> shown) where E : Entry<V>
    {
        for (var at = 0; at < now.Count; at++)
        {
            var id = key(now[at]);
            var from = at;
            while (from < list.Count && list[from].Key != id) from++;
            if (from == list.Count) list.Insert(at, make(id, now[at]));
            else
            {
                if (from != at) list.Move(from, at);
                list[at].Value = shown(now[at]);
            }
        }
        while (list.Count > now.Count) list.RemoveAt(list.Count - 1);
    }
}

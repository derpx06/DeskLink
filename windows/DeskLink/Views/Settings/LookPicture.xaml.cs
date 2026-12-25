using DeskLink.Model;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Settings;

public sealed partial class LookPicture : UserControl
{
    LookColours? colours;

    public LookPicture() => InitializeComponent();

    public LookColours? Colours
    {
        get => colours;
        set { if (colours != value) { colours = value; Bindings.Update(); } }
    }
}

using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

/// <summary>A device's screen. The engine draws straight into the panel's swap chain; no frame passes through C#.</summary>
public sealed unsafe partial class DevicePicture : SwapChainPanel
{
    static readonly Guid PanelNative = new("63aad0b8-7c24-40ff-85a8-640d944cc325");
    static readonly Guid SwapChain2 = new("a8be2ac4-199f-4946-b331-79599fb98de7");
    string? device;
    nint chain;

    public DevicePicture()
    {
        SizeChanged += (_, _) => Fit();
        CompositionScaleChanged += (_, _) => Fit();
        Unloaded += (_, _) => Show(null);
    }

    /// <summary>Whether there is a picture now.</summary>
    public bool Live => chain != 0;

    /// <summary>Shows <paramref name="id"/>'s screen; null, or a device with no picture, shows nothing.</summary>
    public void Show(string? id)
    {
        device = id;
        nint next = id is null ? 0 : (nint)(Desk.Call("picture", id)?.GetValue<long>() ?? 0);
        // The engine gives a reference with it, so a share that ends right now cannot pull it away. The panel takes its own.
        try { Put(next); }
        finally { if (next != 0) Marshal.Release(next); }
    }

    void Put(nint next)
    {
        if (next == chain) return;
        var self = ((WinRT.IWinRTObject)this).NativeObject.ThisPtr;
        Marshal.ThrowExceptionForHR(Marshal.QueryInterface(self, in PanelNative, out var panel));
        // ISwapChainPanelNative.SetSwapChain, the first after IUnknown's three. It takes its own reference.
        var result = ((delegate* unmanaged[Stdcall]<nint, nint, int>)(*(void***)panel)[3])(panel, next);
        Marshal.Release(panel);
        Marshal.ThrowExceptionForHR(result);
        chain = next;
        Fit();
    }

    /// <summary>The swap chain gets the panel's real pixels, drawn back at the screen's scale so nothing is blurred.</summary>
    void Fit()
    {
        if (chain == 0 || device is null || ActualWidth < 1 || ActualHeight < 1) return;
        var (x, y) = (CompositionScaleX, CompositionScaleY);
        Desk.Call("picture_size", new JsonArray(device, (uint)Math.Round(ActualWidth * x), (uint)Math.Round(ActualHeight * y)));
        if (Marshal.QueryInterface(chain, in SwapChain2, out var second) != 0) return;
        // DXGI_MATRIX_3X2_F; IDXGISwapChain2.SetMatrixTransform is its 35th function.
        var matrix = stackalloc float[6] { 1 / x, 0, 0, 1 / y, 0, 0 };
        _ = ((delegate* unmanaged[Stdcall]<nint, float*, int>)(*(void***)second)[34])(second, matrix);
        Marshal.Release(second);
    }
}

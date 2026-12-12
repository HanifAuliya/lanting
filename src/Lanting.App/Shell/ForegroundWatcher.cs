using System.Runtime.InteropServices;
using System.Text;
using Microsoft.UI.Xaml;
using WinUIEx.Messaging;
using static Lanting.App.Shell.NativeMethods;

namespace Lanting.App.Shell;

/// <summary>
/// Mengamati window aktif di monitor island: apakah sedang di-maximize atau layar penuh
/// (game, video, presentasi, browser F11). Tanpa polling, pemicunya:
/// <list type="bullet">
/// <item>window aktif berganti (EVENT_SYSTEM_FOREGROUND);</item>
/// <item>window aktif berubah posisi/ukuran, misalnya tombol maximize ditekan (EVENT_OBJECT_LOCATIONCHANGE,
/// hanya untuk proses window aktif supaya tidak menerima kejadian dari seluruh sistem);</item>
/// <item>pesan appbar ABN_FULLSCREENAPP dari Windows (sama seperti taskbar).</item>
/// </list>
/// Pada tiap pemicu, keadaannya dicek ulang sendiri.
/// </summary>
internal sealed class ForegroundWatcher : IDisposable
{
    private const uint ABM_NEW = 0;
    private const uint ABM_REMOVE = 1;
    private const int ABN_FULLSCREENAPP = 2;
    private const uint CallbackMessage = 0x8000 + 0x4C; // WM_APP + 'L'

    // SHQueryUserNotificationState: game Direct3D layar penuh, mode presentasi, atau aplikasi layar penuh lain.
    private const int QUNS_BUSY = 2;
    private const int QUNS_RUNNING_D3D_FULL_SCREEN = 3;
    private const int QUNS_PRESENTATION_MODE = 4;

    private const uint EVENT_SYSTEM_FOREGROUND = 0x0003;
    private const uint EVENT_OBJECT_LOCATIONCHANGE = 0x800B;
    private const uint WINEVENT_OUTOFCONTEXT = 0x0000;
    private const uint WINEVENT_SKIPOWNPROCESS = 0x0002;
    private const int OBJID_WINDOW = 0;
    private const uint MONITOR_DEFAULTTONEAREST = 2;

    private readonly IntPtr _hwnd;
    private readonly WindowMessageMonitor _monitor;
    private readonly WinEventProc _callback; // disimpan di field agar tidak dibersihkan GC selama hook aktif
    private IntPtr _foregroundHook;
    private IntPtr _locationHook;
    private IntPtr _foreground;
    private bool _registered;

    public ForegroundWatcher(Window window, IntPtr hwnd)
    {
        _hwnd = hwnd;
        _monitor = new WindowMessageMonitor(window);
        _monitor.WindowMessageReceived += OnMessage;

        var data = AppBarData();
        _registered = SHAppBarMessage(ABM_NEW, ref data) != 0;
        if (!_registered)
        {
            StartupLog.Write("Deteksi layar penuh: gagal mendaftar appbar, hanya memakai pergantian window.");
        }

        _callback = OnWinEvent;
        _foregroundHook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, IntPtr.Zero, _callback,
            0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);

        Follow(GetForegroundWindow());
        (IsFullscreen, IsMaximized) = Inspect();
    }

    /// <summary><see cref="IsFullscreen"/> atau <see cref="IsMaximized"/> berubah. Dipicu di thread UI.</summary>
    public event EventHandler? Changed;

    /// <summary>Ada aplikasi layar penuh di monitor island.</summary>
    public bool IsFullscreen { get; private set; }

    /// <summary>Window aktif di monitor island sedang di-maximize (dan tidak layar penuh).</summary>
    public bool IsMaximized { get; private set; }

    public void Dispose()
    {
        Unhook(ref _locationHook);
        Unhook(ref _foregroundHook);

        _monitor.WindowMessageReceived -= OnMessage;
        _monitor.Dispose();
        if (_registered)
        {
            var data = AppBarData();
            _ = SHAppBarMessage(ABM_REMOVE, ref data);
            _registered = false;
        }
    }

    private void OnMessage(object? sender, WindowMessageEventArgs e)
    {
        if (e.Message.MessageId == CallbackMessage && (int)e.Message.WParam == ABN_FULLSCREENAPP)
        {
            Recheck();
        }
    }

    private void OnWinEvent(IntPtr hook, uint eventType, IntPtr hwnd, int idObject, int idChild, uint thread, uint time)
    {
        if (eventType == EVENT_SYSTEM_FOREGROUND)
        {
            Follow(hwnd);
            Recheck();
        }
        else if (hwnd == _foreground && idObject == OBJID_WINDOW && idChild == 0)
        {
            Recheck();
        }
    }

    /// <summary>Pindahkan hook ukuran window ke proses window aktif yang baru.</summary>
    private void Follow(IntPtr foreground)
    {
        _foreground = foreground;
        Unhook(ref _locationHook);
        if (foreground == IntPtr.Zero || GetWindowThreadProcessId(foreground, out var processId) == 0)
        {
            return;
        }

        _locationHook = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, IntPtr.Zero, _callback,
            processId, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    }

    private void Recheck()
    {
        var (fullscreen, maximized) = Inspect();
        if (fullscreen == IsFullscreen && maximized == IsMaximized)
        {
            return;
        }

        if (fullscreen != IsFullscreen)
        {
            StartupLog.Write(fullscreen ? "Aplikasi layar penuh terdeteksi." : "Layar penuh selesai.");
        }

        IsFullscreen = fullscreen;
        IsMaximized = maximized;
        Changed?.Invoke(this, EventArgs.Empty);
    }

    private (bool Fullscreen, bool Maximized) Inspect()
    {
        var shell = ShellSaysFullscreen();
        var foreground = GetForegroundWindow();

        // Window Lanting sendiri (island, pengaturan) aktif: keadaan terakhir dipertahankan.
        if (foreground != IntPtr.Zero && GetWindowThreadProcessId(foreground, out var processId) != 0
            && processId == Environment.ProcessId)
        {
            return (IsFullscreen, IsMaximized);
        }

        if (foreground == IntPtr.Zero || foreground == GetShellWindow() || IsDesktop(foreground) || IsIconic(foreground))
        {
            return (shell, false);
        }

        var monitor = MonitorFromWindow(_hwnd, MONITOR_DEFAULTTONEAREST);
        if (MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST) != monitor)
        {
            return (shell, false);
        }

        var info = new MONITORINFO { cbSize = (uint)Marshal.SizeOf<MONITORINFO>() };
        if (!GetMonitorInfo(monitor, ref info) || !GetWindowRect(foreground, out var window))
        {
            return (shell, false);
        }

        var screen = info.rcMonitor;
        var coversScreen = window.Left <= screen.Left && window.Top <= screen.Top
            && window.Right >= screen.Right && window.Bottom >= screen.Bottom;

        // Window yang di-maximize juga bisa menutupi seluruh layar bila taskbar disembunyikan otomatis.
        // Bedanya, window layar penuh membuang bingkai judulnya (WS_CAPTION).
        var zoomed = IsZoomed(foreground);
        var hasCaption = ((long)GetWindowLongPtr(foreground, GWL_STYLE) & WS_CAPTION) == WS_CAPTION;
        var fullscreen = shell || (coversScreen && !(zoomed && hasCaption));
        return (fullscreen, zoomed && !fullscreen);
    }

    /// <summary>Game D3D eksklusif dan mode presentasi: Windows yang paling tahu.</summary>
    private static bool ShellSaysFullscreen() =>
        SHQueryUserNotificationState(out var state) == 0
        && state is QUNS_BUSY or QUNS_RUNNING_D3D_FULL_SCREEN or QUNS_PRESENTATION_MODE;

    /// <summary>Wallpaper desktop juga seukuran layar, jadi jangan dihitung layar penuh.</summary>
    private static bool IsDesktop(IntPtr hwnd)
    {
        var name = new StringBuilder(32);
        _ = GetClassName(hwnd, name, name.Capacity);
        return name.ToString() is "Progman" or "WorkerW";
    }

    private static void Unhook(ref IntPtr hook)
    {
        if (hook != IntPtr.Zero)
        {
            _ = UnhookWinEvent(hook);
            hook = IntPtr.Zero;
        }
    }

    private APPBARDATA AppBarData() => new()
    {
        cbSize = (uint)Marshal.SizeOf<APPBARDATA>(),
        hWnd = _hwnd,
        uCallbackMessage = CallbackMessage,
    };

    private delegate void WinEventProc(IntPtr hook, uint eventType, IntPtr hwnd, int idObject, int idChild, uint thread, uint time);

    [DllImport("shell32.dll")]
    private static extern UIntPtr SHAppBarMessage(uint message, ref APPBARDATA data);

    [DllImport("shell32.dll")]
    private static extern int SHQueryUserNotificationState(out int state);

    [DllImport("user32.dll")]
    private static extern IntPtr SetWinEventHook(uint eventMin, uint eventMax, IntPtr module, WinEventProc callback,
        uint processId, uint threadId, uint flags);

    [DllImport("user32.dll")]
    private static extern bool UnhookWinEvent(IntPtr hook);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint processId);

    [DllImport("user32.dll")]
    private static extern IntPtr GetShellWindow();

    [DllImport("user32.dll")]
    private static extern bool IsZoomed(IntPtr hwnd);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(IntPtr hwnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassName(IntPtr hwnd, StringBuilder name, int maxCount);

    [DllImport("user32.dll")]
    private static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint flags);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool GetMonitorInfo(IntPtr monitor, ref MONITORINFO info);

    [StructLayout(LayoutKind.Sequential)]
    private struct APPBARDATA
    {
        public uint cbSize;
        public IntPtr hWnd;
        public uint uCallbackMessage;
        public uint uEdge;
        public RECT rc;
        public IntPtr lParam;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MONITORINFO
    {
        public uint cbSize;
        public RECT rcMonitor;
        public RECT rcWork;
        public uint dwFlags;
    }
}

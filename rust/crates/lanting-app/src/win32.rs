//! Bagian yang butuh API Windows langsung: gaya window, daerah klik, dan deteksi layar penuh / maximize.

use std::cell::RefCell;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateRectRgn, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    SetWindowRgn,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetShellWindow, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsZoomed, OBJID_WINDOW, SM_CXSCREEN,
    SW_HIDE, SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// HWND window Slint.
pub fn hwnd(window: &slint::Window) -> Option<HWND> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

pub fn screen_width() -> i32 {
    // SAFETY: hanya membaca angka dari sistem.
    unsafe { GetSystemMetrics(SM_CXSCREEN) }
}

/// Jangan tampil di taskbar dan Alt+Tab, dan jangan mencuri fokus saat diklik.
pub fn make_tool_window(hwnd: HWND) {
    // SAFETY: hwnd milik window kita sendiri yang masih hidup.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let style =
            (style | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize) & !(WS_EX_APPWINDOW as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
        // Taskbar baru melupakan window setelah disembunyikan lalu ditampilkan lagi.
        ShowWindow(hwnd, SW_HIDE);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// Batasi bagian window yang terlihat dan menerima mouse ke kotak ini (piksel layar, relatif ke window).
/// Kotak kosong membuat window sama sekali tidak menangkap mouse.
pub fn set_region(hwnd: HWND, left: i32, top: i32, right: i32, bottom: i32) {
    // SAFETY: setelah SetWindowRgn berhasil, Windows yang memiliki region-nya.
    unsafe {
        let region = CreateRectRgn(left, top, right.max(left), bottom.max(top));
        SetWindowRgn(hwnd, region, 1);
    }
}

/// Kursor ada di dalam kotak ini (piksel layar, relatif ke pojok kiri atas window).
pub fn cursor_in(hwnd: HWND, left: i32, top: i32, right: i32, bottom: i32) -> bool {
    // SAFETY: hanya membaca posisi kursor dan window ke variabel lokal.
    unsafe {
        let mut cursor = POINT { x: 0, y: 0 };
        let mut window: RECT = std::mem::zeroed();
        if GetCursorPos(&mut cursor) == 0 || GetWindowRect(hwnd, &mut window) == 0 {
            return false;
        }
        let (x, y) = (cursor.x - window.left, cursor.y - window.top);
        x >= left && x < right && y >= top && y < bottom
    }
}

/// Keadaan window aktif di monitor island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Foreground {
    /// Ada aplikasi layar penuh (game, video, presentasi, browser F11).
    pub fullscreen: bool,
    /// Window aktif di-maximize (dan tidak layar penuh).
    pub maximized: bool,
}

struct Watch {
    island: HWND,
    last: Foreground,
    location_hook: HWINEVENTHOOK,
    on_change: Box<dyn FnMut(Foreground)>,
}

thread_local! {
    // Callback hook Windows tidak membawa konteks, jadi keadaannya disimpan di sini (thread UI).
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Mengamati window aktif tanpa polling: Windows memanggil kita saat window aktif berganti
/// atau saat window aktif berubah posisi/ukuran (misalnya tombol maximize ditekan).
/// Harus dipanggil di thread UI, yang menjalankan antrean pesan Windows.
pub fn watch_foreground(island: HWND, on_change: impl FnMut(Foreground) + 'static) -> Foreground {
    let last = inspect(island, Foreground::default());
    WATCH.with(|w| {
        *w.borrow_mut() = Some(Watch {
            island,
            last,
            location_hook: std::ptr::null_mut(),
            on_change: Box::new(on_change),
        })
    });
    // SAFETY: callback berupa fungsi statis; hook hidup selama aplikasi berjalan.
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        follow(GetForegroundWindow());
    }
    last
}

/// Pindahkan hook posisi/ukuran ke proses window aktif yang baru, supaya tidak menerima kejadian seluruh sistem.
unsafe fn follow(foreground: HWND) {
    WATCH.with(|w| {
        let mut watch = w.borrow_mut();
        let Some(watch) = watch.as_mut() else { return };
        // SAFETY: hook lama milik kita; proses baru dibaca dari HWND yang diberikan Windows.
        unsafe {
            if !watch.location_hook.is_null() {
                UnhookWinEvent(watch.location_hook);
                watch.location_hook = std::ptr::null_mut();
            }
            let mut process = 0;
            if !foreground.is_null() && GetWindowThreadProcessId(foreground, &mut process) != 0 {
                watch.location_hook = SetWinEventHook(
                    EVENT_OBJECT_LOCATIONCHANGE,
                    EVENT_OBJECT_LOCATIONCHANGE,
                    std::ptr::null_mut(),
                    Some(on_win_event),
                    process,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
            }
        }
    });
}

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        // SAFETY: dipanggil Windows di thread UI.
        unsafe { follow(hwnd) };
    } else if id_object != OBJID_WINDOW || id_child != 0 {
        return;
    }

    // Ambil callback keluar dulu, supaya callback boleh memakai Slint tanpa bentrok dengan pinjaman WATCH.
    let changed = WATCH.with(|w| {
        let mut watch = w.borrow_mut();
        let watch = watch.as_mut()?;
        let next = inspect(watch.island, watch.last);
        (next != watch.last).then(|| {
            watch.last = next;
            next
        })
    });
    if let Some(next) = changed {
        let callback = WATCH.with(|w| {
            w.borrow_mut()
                .as_mut()
                .map(|watch| std::mem::replace(&mut watch.on_change, Box::new(|_| {})))
        });
        if let Some(mut callback) = callback {
            callback(next);
            WATCH.with(|w| {
                if let Some(watch) = w.borrow_mut().as_mut() {
                    watch.on_change = callback;
                }
            });
        }
    }
}

/// Periksa window aktif. `last` dipakai bila window Lanting sendiri yang aktif.
fn inspect(island: HWND, last: Foreground) -> Foreground {
    // SAFETY: semua panggilan hanya membaca keadaan window dengan HWND dari Windows.
    unsafe {
        let shell = shell_says_fullscreen();
        let foreground = GetForegroundWindow();

        let mut process = 0;
        if !foreground.is_null()
            && GetWindowThreadProcessId(foreground, &mut process) != 0
            && process == std::process::id()
        {
            return last;
        }

        let plain = Foreground {
            fullscreen: shell,
            maximized: false,
        };
        if foreground.is_null()
            || foreground == GetShellWindow()
            || is_desktop(foreground)
            || IsIconic(foreground) != 0
        {
            return plain;
        }

        let monitor = MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST);
        if MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST) != monitor {
            return plain;
        }

        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let mut rect: RECT = std::mem::zeroed();
        if GetMonitorInfoW(monitor, &mut info) == 0 || GetWindowRect(foreground, &mut rect) == 0 {
            return plain;
        }

        let screen = info.rcMonitor;
        let covers = rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom;

        // Window yang di-maximize juga bisa menutupi seluruh layar bila taskbar disembunyikan otomatis.
        // Bedanya, window layar penuh membuang bingkai judulnya (WS_CAPTION).
        let zoomed = IsZoomed(foreground) != 0;
        let caption =
            GetWindowLongPtrW(foreground, GWL_STYLE) & WS_CAPTION as isize == WS_CAPTION as isize;
        let fullscreen = shell || (covers && !(zoomed && caption));
        Foreground {
            fullscreen,
            maximized: zoomed && !fullscreen,
        }
    }
}

/// Game D3D eksklusif dan mode presentasi: Windows yang paling tahu.
fn shell_says_fullscreen() -> bool {
    let mut state = 0;
    // SAFETY: hanya menulis ke variabel lokal.
    let ok = unsafe { SHQueryUserNotificationState(&mut state) } == 0;
    ok && matches!(
        state,
        QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
    )
}

/// Wallpaper desktop juga seukuran layar, jadi jangan dihitung layar penuh.
fn is_desktop(hwnd: HWND) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: buffer lokal dengan panjang yang benar.
    let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    let name = String::from_utf16_lossy(&name[..len.max(0) as usize]);
    name == "Progman" || name == "WorkerW"
}

/// Tema Windows untuk aplikasi: gelap atau terang, dan warna aksen (RGB).
pub fn theme() -> (bool, [u8; 3]) {
    let light = read_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    );
    // AccentColor disimpan sebagai 0xAABBGGRR.
    let accent = read_dword(r"Software\Microsoft\Windows\DWM", "AccentColor")
        .map(|c| {
            [
                (c & 0xFF) as u8,
                ((c >> 8) & 0xFF) as u8,
                ((c >> 16) & 0xFF) as u8,
            ]
        })
        .unwrap_or([0x00, 0x78, 0xD4]);
    (light != Some(1), accent)
}

fn read_dword(key: &str, value: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(key), wide(value));
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: buffer lokal dengan ukuran yang benar; string diakhiri nol.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(data)
}

/// Baterai laptop (persen, atau `None` bila tidak ada baterai) dan apakah charger tersambung.
pub fn power() -> (Option<u8>, bool) {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    // SAFETY: struct lokal yang diisi oleh Windows.
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return (None, false);
    }
    // BatteryFlag 128 = tidak ada baterai, 255 = tidak diketahui; persen 255 = tidak diketahui.
    let has_battery = status.BatteryFlag & 128 == 0
        && status.BatteryFlag != 255
        && status.BatteryLifePercent <= 100;
    (
        has_battery.then_some(status.BatteryLifePercent),
        status.ACLineStatus == 1,
    )
}

/// Lama sejak sentuhan keyboard/mouse terakhir.
pub fn idle_time() -> std::time::Duration {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: struct lokal dengan cbSize yang benar.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return std::time::Duration::ZERO;
    }
    let now = unsafe { GetTickCount() };
    std::time::Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime)))
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Lanting";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// "Mulai bersama Windows": ada nilai `Lanting` di kunci Run milik pengguna (sama dengan yang ditulis installer).
pub fn autostart_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let mut size = 0u32;
    // SAFETY: hanya menanyakan ukuran; string diakhiri nol.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    status == 0
}

pub fn set_autostart(enable: bool) {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    if enable {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let data = wide(&format!("\"{}\"", exe.display()));
        // SAFETY: data adalah string UTF-16 diakhiri nol dengan ukuran dalam byte.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            );
        }
    } else {
        // SAFETY: string diakhiri nol.
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr());
        }
    }
}

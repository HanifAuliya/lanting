//! Ikon Lanting di tray (pojok kanan bawah taskbar) dengan menu: mulai bersama Windows, dan keluar.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::win32;

pub struct Tray {
    _icon: TrayIcon,
}

/// Membuat ikon tray. Menu ditangani di thread UI lewat `invoke_from_event_loop`.
pub fn create() -> Option<Tray> {
    let menu = Menu::new();
    let title = MenuItem::new(
        format!("Lanting {}", env!("CARGO_PKG_VERSION")),
        false,
        None,
    );
    let autostart = CheckMenuItem::new(
        "Mulai bersama Windows",
        true,
        win32::autostart_enabled(),
        None,
    );
    let quit = MenuItem::new("Keluar", true, None);
    menu.append_items(&[
        &title,
        &PredefinedMenuItem::separator(),
        &autostart,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .ok()?;

    let (autostart_id, quit_id) = (autostart.id().clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        if event.id == quit_id {
            let _ = slint::invoke_from_event_loop(|| {
                let _ = slint::quit_event_loop();
            });
        } else if event.id == autostart_id {
            // Menu sudah membalik centangnya sendiri; ikuti dengan kunci Run.
            let enable = !win32::autostart_enabled();
            win32::set_autostart(enable);
        }
    })));

    let icon = TrayIconBuilder::new()
        .with_tooltip("Lanting")
        .with_icon(pill_icon())
        .with_menu(Box::new(menu))
        .build()
        .ok()?;
    Some(Tray { _icon: icon })
}

/// Ikon 32x32 digambar langsung: pil gelap bergaris tipis dengan dua mata, terbaca di taskbar terang maupun gelap.
fn pill_icon() -> Icon {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let (cx, cy, half_w, half_h) = (15.5f32, 15.5f32, 14.5f32, 8.5f32);
    let radius = half_h;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (px, py) = (x as f32, y as f32);
            // Jarak ke tepi pil (rounded rectangle), negatif di dalam.
            let dx = ((px - cx).abs() - (half_w - radius)).max(0.0);
            let dy = (py - cy).abs();
            let edge = (dx * dx + dy * dy).sqrt() - radius;
            let i = ((y * SIZE + x) * 4) as usize;
            let alpha = (0.5 - edge).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let border = edge > -1.5;
            let eye = ((px - 11.0).powi(2) / 4.0 + (py - cy).powi(2) / 12.0 <= 1.0)
                || ((px - 20.0).powi(2) / 4.0 + (py - cy).powi(2) / 12.0 <= 1.0);
            let shade = if eye {
                255
            } else if border {
                120
            } else {
                24
            };
            rgba[i..i + 4].copy_from_slice(&[
                shade,
                shade,
                shade.saturating_add(4),
                (alpha * 255.0) as u8,
            ]);
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).expect("ukuran ikon benar")
}

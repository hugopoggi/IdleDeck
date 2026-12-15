use crate::{emit_ui_state, mute_all_internal, AppState};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, UserAttentionType,
};

pub fn build_alert_badge_icon(size: usize) -> tauri::image::Image<'static> {
    let mut rgba = vec![0u8; size * size * 4];
    let center = (size as f32 - 1.0) / 2.0;
    let r_inner = size as f32 * 0.35;
    let r_outer = size as f32 * 0.45;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * size + x) * 4;

            if dist <= r_inner {
                rgba[idx] = 239;
                rgba[idx + 1] = 68;
                rgba[idx + 2] = 68;
                rgba[idx + 3] = 255;
            } else if dist <= r_outer {
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 240;
            }
        }
    }

    tauri::image::Image::new_owned(rgba, size as u32, size as u32)
}

pub fn toggle_window_visibility(app: &AppHandle) {
    if let Some(window) = app.get_window("main") {
        let visible = window.is_visible().unwrap_or(true);
        let minimized = window.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
}

pub fn sync_taskbar_and_tray_alert(app: &AppHandle, has_any_alert: bool, flash: bool) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        if has_any_alert {
            let _ = tray.set_icon(Some(build_alert_badge_icon(32)));
            let _ = tray.set_tooltip(Some("IdleDeck — Novo alerta pendente"));
        } else {
            if let Some(default_icon) = app.default_window_icon() {
                let _ = tray.set_icon(Some(default_icon.clone()));
            }
            let _ = tray.set_tooltip(Some("IdleDeck — Rodando em segundo plano"));
        }
    }

    let Some(window) = app.get_window("main") else {
        return;
    };

    #[cfg(target_os = "windows")]
    {
        if has_any_alert {
            let _ = window.set_overlay_icon(Some(build_alert_badge_icon(16)));
        } else {
            let _ = window.set_overlay_icon(None);
        }
    }

    if has_any_alert && flash {
        let is_focused = window.is_focused().unwrap_or(false);
        let is_minimized = window.is_minimized().unwrap_or(false);
        let is_visible = window.is_visible().unwrap_or(true);
        if !is_focused || is_minimized || !is_visible {
            let _ = window.request_user_attention(Some(UserAttentionType::Critical));
        }
    } else if !has_any_alert {
        let _ = window.request_user_attention(None);
    }
}

pub fn setup_tray(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let item_toggle = MenuItemBuilder::with_id("tray_toggle", "Mostrar / Ocultar").build(app)?;
    let item_mute = MenuItemBuilder::with_id("tray_mute", "Mutar / Desmutar tudo").build(app)?;
    let item_alerts =
        MenuItemBuilder::with_id("tray_alerts", "Pausar / Retomar alertas").build(app)?;
    let item_quit = MenuItemBuilder::with_id("tray_quit", "Sair").build(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[&item_toggle, &item_mute, &item_alerts, &item_quit])
        .build()?;

    let mut tray_builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("IdleDeck — Rodando em segundo plano")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray_toggle" => toggle_window_visibility(app),
            "tray_mute" => {
                let st = app.state::<AppState>();
                let any_unmuted = st.0.lock().unwrap().tabs.iter().any(|t| !t.muted);
                mute_all_internal(app, &st, any_unmuted);
            }
            "tray_alerts" => {
                let st = app.state::<AppState>();
                {
                    let mut guard = st.0.lock().unwrap();
                    guard.alerts_enabled = !guard.alerts_enabled;
                }
                emit_ui_state(app, &st);
            }
            "tray_quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_window_visibility(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    let _ = tray_builder.build(app)?;
    Ok(())
}

mod config;
mod credentials;
mod monitor;
mod tray;
mod win_desktop;

use config::{
    init_config_dir, load_config, now_millis, resolve_dump_path, sanitize_id, save_config,
    AlertsConfig, AppConfig, InitialTabConfig, TabMonitorConfig, TabPreset,
};
use credentials::{
    delete_credential, has_credential, hosts_match, read_credential, save_credential,
};
use monitor::{
    build_element_picker_script, build_monitor_script, build_screen_dump_script,
    build_stop_picker_script,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{fs, sync::Mutex, thread, time::Duration};
use tauri::{
    webview::{Color, NewWindowResponse, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Position, Rect, RunEvent, Size,
    State, Url, WebviewUrl, WindowEvent,
};
use tray::{setup_tray, sync_taskbar_and_tray_alert};
use win_desktop::{
    get_system_memory, get_total_memory_mb, move_main_window_to_desktop, open_url_in_browser,
    set_keep_awake, turn_off_monitor,
};

const TOPBAR_HEIGHT: f64 = 72.0;
const COMPACT_TOPBAR_HEIGHT: f64 = 36.0;

const BROWSER_ARGS: &str = concat!(
    "--disable-background-timer-throttling ",
    "--disable-renderer-backgrounding ",
    "--disable-backgrounding-occluded-windows ",
    "--disable-features=CalculateNativeWinOcclusion,msWebOOUI,msPdfOOUI,msSmartScreenProtection ",
    "--js-flags=--max-old-space-size=192 ",
    "--disk-cache-size=52428800 ",
    "--media-cache-size=10485760"
);

#[derive(Debug, Clone)]
pub(crate) struct TabRecord {
    pub id: String,
    pub name: String,
    pub url: String,
    pub muted: bool,
    pub zoom: f64,
    pub alerts_enabled: bool,
    pub has_alert: bool,
    pub last_alert_text: Option<String>,
    pub live_metric: Option<i64>,
    pub monitor: TabMonitorConfig,
    pub saved_username: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TabDto {
    id: String,
    name: String,
    url: String,
    muted: bool,
    zoom: f64,
    active: bool,
    in_split: bool,
    alerts_enabled: bool,
    has_alert: bool,
    last_alert_text: Option<String>,
    live_metric: Option<i64>,
    monitor: TabMonitorConfig,
    has_credentials: bool,
    saved_username: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AlertHistoryItem {
    timestamp_ms: u64,
    tab_id: Option<String>,
    tab_name: String,
    title: String,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiStateDto {
    app_version: String,
    tabs: Vec<TabDto>,
    active_tab_id: Option<String>,
    split_tab_id: Option<String>,
    presets: Vec<TabPreset>,
    alerts_enabled: bool,
    on_second_desktop: bool,
    compact_mode: bool,
    can_reopen_tab: bool,
    alerts_config: AlertsConfig,
    alert_history: Vec<AlertHistoryItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeDumpPayload {
    tab_name: String,
    full_text: String,
    #[serde(default)]
    numeric_elements: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeAlertPayload {
    #[serde(default)]
    tab_id: Option<String>,
    tab_name: String,
    title: String,
    message: String,
    #[serde(default)]
    force: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeMetricPayload {
    tab_id: String,
    value: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgePickedPayload {
    tab_id: String,
    selector: String,
    sample_text: String,
    #[serde(default)]
    numeric_value: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgePickCancelPayload {
    #[allow(dead_code)]
    tab_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveSettingsPayload {
    alerts: AlertsConfig,
    #[serde(default)]
    presets: Vec<TabPreset>,
    tabs: Vec<TabSettingsUpdate>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TabSettingsUpdate {
    id: String,
    name: String,
    url: String,
    monitor: TabMonitorConfig,
}

pub(crate) struct InnerState {
    pub config: AppConfig,
    pub tabs: Vec<TabRecord>,
    pub active_tab_id: Option<String>,
    pub split_tab_id: Option<String>,
    pub alerts_enabled: bool,
    pub blackout: bool,
    pub panel_open: bool,
    pub drawer_width: f64,
    pub on_second_desktop: bool,
    pub compact_mode: bool,
    pub closed_tabs: Vec<InitialTabConfig>,
    pub dump_buffer: String,
    pub alert_history: Vec<AlertHistoryItem>,
    pub http_client: reqwest::Client,
}

fn sync_config_tabs(guard: &mut InnerState) {
    guard.config.tabs = guard
        .tabs
        .iter()
        .map(|t| InitialTabConfig {
            id: t.id.clone(),
            name: t.name.clone(),
            url: t.url.clone(),
            zoom: t.zoom,
            monitor: t.monitor.clone(),
        })
        .collect();
}

fn apply_tab_mute_js(app: &AppHandle, tab_id: &str, muted: bool) {
    if let Some(wv) = app.get_webview(tab_id) {
        let _ = wv.eval(&format!(
            "if (window.__idleDeckSetMuted) {{ window.__idleDeckSetMuted({0}); }} else {{ document.querySelectorAll('audio,video').forEach(e => e.muted = {0}); }}",
            muted
        ));
    }
}

fn emit_toast(app: &AppHandle, message: &str, kind: &str) {
    if let Some(main_wv) = app.get_webview("main") {
        let _ = main_wv.emit("toast", json!({ "message": message, "kind": kind }));
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ShortcutAction {
    SelectTabIndex(usize),
    CycleTab(i32),
    ReloadActive,
    ToggleMuteActive,
    ToggleSplit,
    AdjustZoom(f64),
    ResetZoom,
    OpenNewTab,
    ReopenClosedTab,
    ToggleConfig,
    FillLogin,
}

fn map_accelerator_shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<ShortcutAction> {
    if !ctrl || alt {
        return None;
    }

    match vk {
        0x31..=0x39 if !shift => Some(ShortcutAction::SelectTabIndex((vk - 0x31) as usize)),
        0x61..=0x69 if !shift => Some(ShortcutAction::SelectTabIndex((vk - 0x61) as usize)),
        0x09 => Some(ShortcutAction::CycleTab(if shift { -1 } else { 1 })),
        0x52 if !shift => Some(ShortcutAction::ReloadActive),
        0x4D if !shift => Some(ShortcutAction::ToggleMuteActive),
        0xDC | 0xE2 if !shift => Some(ShortcutAction::ToggleSplit),
        0xBB | 0x6B => Some(ShortcutAction::AdjustZoom(0.1)),
        0xBD | 0x6D => Some(ShortcutAction::AdjustZoom(-0.1)),
        0x30 | 0x60 if !shift => Some(ShortcutAction::ResetZoom),
        0x54 if shift => Some(ShortcutAction::ReopenClosedTab),
        0x54 => Some(ShortcutAction::OpenNewTab),
        0xBC if !shift => Some(ShortcutAction::ToggleConfig),
        0x4C if !shift => Some(ShortcutAction::FillLogin),
        _ => None,
    }
}

fn allows_repeat(action: ShortcutAction) -> bool {
    matches!(
        action,
        ShortcutAction::CycleTab(_) | ShortcutAction::AdjustZoom(_)
    )
}

#[cfg(target_os = "windows")]
fn attach_shortcut_handler(app: AppHandle, webview: &tauri::Webview) {
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_PHYSICAL_KEY_STATUS,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };

    let _ = webview.with_webview(move |platform_wv| {
        let controller = platform_wv.controller();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            unsafe {
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                if args.KeyEventKind(&mut kind).is_err()
                    || kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                {
                    return Ok(());
                }

                let mut vk: u32 = 0;
                if args.VirtualKey(&mut vk).is_err() {
                    return Ok(());
                }

                let is_down = |key: i32| (GetAsyncKeyState(key) as u16 & 0x8000) != 0;
                let ctrl = is_down(VK_CONTROL.0 as i32);
                let shift = is_down(VK_SHIFT.0 as i32);
                let alt = is_down(VK_MENU.0 as i32);

                if let Some(action) = map_accelerator_shortcut(vk, ctrl, shift, alt) {
                    let _ = args.SetHandled(true);
                    let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    let was_down =
                        args.PhysicalKeyStatus(&mut status).is_ok() && status.WasKeyDown.as_bool();
                    if !was_down || allows_repeat(action) {
                        let app_handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            dispatch_shortcut_action(app_handle, action);
                        });
                    }
                }
            }
            Ok(())
        }));

        let mut token: i64 = 0;
        unsafe {
            let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn attach_shortcut_handler(_app: AppHandle, _webview: &tauri::Webview) {}

#[cfg(target_os = "windows")]
fn enable_webview_autofill(webview: &tauri::Webview) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings4;
    use windows_core::Interface;

    let _ = webview.with_webview(|platform_wv| unsafe {
        if let Ok(core) = platform_wv.controller().CoreWebView2() {
            if let Ok(settings) = core.Settings() {
                if let Ok(settings4) = settings.cast::<ICoreWebView2Settings4>() {
                    let _ = settings4.SetIsPasswordAutosaveEnabled(true);
                    let _ = settings4.SetIsGeneralAutofillEnabled(true);
                }
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn enable_webview_autofill(_webview: &tauri::Webview) {}

fn validate_external_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL vazia".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|_| "URL inválida".to_string())?;
    if matches!(parsed.scheme(), "http" | "https") {
        Ok(parsed.to_string())
    } else {
        Err("Apenas links http:// ou https:// são permitidos".to_string())
    }
}

fn select_tab_internal(app: &AppHandle, state: &State<AppState>, tab_id: String, focus_tab: bool) {
    let close_config = {
        let mut guard = state.0.lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.has_alert = false;
            tab.last_alert_text = None;
        } else {
            return;
        }
        if guard.split_tab_id.as_deref() == Some(&tab_id) {
            guard.split_tab_id = guard.active_tab_id.clone();
        }
        guard.active_tab_id = Some(tab_id.clone());
        if guard.panel_open && guard.drawer_width <= 0.0 {
            guard.panel_open = false;
            true
        } else {
            false
        }
    };

    if close_config {
        if let Some(main_wv) = app.get_webview("main") {
            let _ = main_wv.emit("shortcut-action", "close-panels");
        }
    }

    apply_layout(app, state);
    emit_ui_state(app, state);
    sync_taskbar_and_tray_alert(app, has_pending_alerts(state), false);

    if focus_tab {
        if let Some(wv) = app.get_webview(&tab_id) {
            let _ = wv.set_focus();
        }
    }
}

fn set_tab_zoom_internal(app: &AppHandle, state: &State<AppState>, tab_id: &str, zoom: f64) -> f64 {
    let clamped = (zoom.clamp(0.5, 1.5) * 20.0).round() / 20.0;
    let updated_cfg = {
        let mut guard = state.0.lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.zoom = clamped;
        }
        if let Some(cfg_tab) = guard
            .config
            .tabs
            .iter_mut()
            .find(|t| sanitize_id(&t.id) == tab_id)
        {
            cfg_tab.zoom = clamped;
        }
        guard.config.clone()
    };

    if let Some(wv) = app.get_webview(tab_id) {
        let _ = wv.set_zoom(clamped);
    }

    save_config(&updated_cfg);
    emit_ui_state(app, state);
    clamped
}

fn toggle_mute_active_internal(app: &AppHandle, state: &State<AppState>) -> Option<bool> {
    let target = {
        let mut guard = state.0.lock().unwrap();
        let act_id = guard.active_tab_id.clone();
        if let Some(ref id) = act_id {
            if let Some(tab) = guard.tabs.iter_mut().find(|t| &t.id == id) {
                tab.muted = !tab.muted;
                Some((id.clone(), tab.muted))
            } else {
                None
            }
        } else {
            None
        }
    };

    if let Some((id, muted)) = target {
        apply_tab_mute_js(app, &id, muted);
        emit_ui_state(app, state);
        return Some(muted);
    }
    None
}

fn toggle_split_internal(app: &AppHandle, state: &State<AppState>) {
    {
        let mut guard = state.0.lock().unwrap();
        if guard.split_tab_id.is_some() {
            guard.split_tab_id = None;
        } else {
            let active = guard.active_tab_id.clone();
            let second = guard
                .tabs
                .iter()
                .find(|t| Some(&t.id) != active.as_ref())
                .map(|t| t.id.clone());
            guard.split_tab_id = second;
        }
    }

    apply_layout(app, state);
    emit_ui_state(app, state);
}

fn reopen_closed_tab_internal(app: &AppHandle, state: &State<AppState>) -> Result<(), String> {
    let (item, cooldown, tab_id) = {
        let mut guard = state.0.lock().unwrap();
        let Some(item) = guard.closed_tabs.pop() else {
            return Err("Nenhuma aba fechada recentemente".to_string());
        };
        let id = if guard.tabs.iter().any(|t| t.id == item.id) {
            format!("tab-{}", now_millis())
        } else {
            item.id.clone()
        };
        (item, guard.config.alerts.cooldown_minutes, id)
    };

    let zoom = item.zoom.clamp(0.5, 1.5);
    spawn_tab_webview(
        app,
        &tab_id,
        &item.name,
        &item.url,
        zoom,
        &item.monitor,
        cooldown,
    )?;

    let updated_cfg = {
        let saved_username = has_credential(&tab_id);
        let mut guard = state.0.lock().unwrap();
        guard.tabs.push(TabRecord {
            id: tab_id.clone(),
            name: item.name,
            url: item.url,
            muted: false,
            zoom,
            alerts_enabled: true,
            has_alert: false,
            last_alert_text: None,
            live_metric: None,
            monitor: item.monitor,
            saved_username,
        });
        guard.active_tab_id = Some(tab_id);
        sync_config_tabs(&mut guard);
        guard.config.clone()
    };

    save_config(&updated_cfg);
    apply_layout(app, state);
    emit_ui_state(app, state);
    Ok(())
}

fn dispatch_shortcut_action(app: AppHandle, action: ShortcutAction) {
    let state = app.state::<AppState>();
    match action {
        ShortcutAction::SelectTabIndex(idx) => {
            let target_id = {
                let guard = state.0.lock().unwrap();
                guard.tabs.get(idx).map(|t| t.id.clone())
            };
            if let Some(id) = target_id {
                select_tab_internal(&app, &state, id, true);
            }
        }
        ShortcutAction::CycleTab(step) => {
            let target_id = {
                let guard = state.0.lock().unwrap();
                let len = guard.tabs.len();
                if len > 1 {
                    let cur = guard
                        .active_tab_id
                        .as_ref()
                        .and_then(|aid| guard.tabs.iter().position(|t| &t.id == aid))
                        .unwrap_or(0) as i32;
                    let next = (cur + step).rem_euclid(len as i32) as usize;
                    guard.tabs.get(next).map(|t| t.id.clone())
                } else {
                    None
                }
            };
            if let Some(id) = target_id {
                select_tab_internal(&app, &state, id, true);
            }
        }
        ShortcutAction::ReloadActive => {
            let active_id = state.0.lock().unwrap().active_tab_id.clone();
            if let Some(id) = active_id {
                if let Some(wv) = app.get_webview(&id) {
                    let _ = wv.reload();
                }
                emit_toast(&app, "Recarregando aba", "info");
            }
        }
        ShortcutAction::ToggleMuteActive => {
            if let Some(muted) = toggle_mute_active_internal(&app, &state) {
                emit_toast(
                    &app,
                    if muted {
                        "Aba mutada"
                    } else {
                        "Áudio da aba ativado"
                    },
                    "info",
                );
            }
        }
        ShortcutAction::ToggleSplit => {
            toggle_split_internal(&app, &state);
        }
        ShortcutAction::AdjustZoom(delta) => {
            let active = {
                let guard = state.0.lock().unwrap();
                guard.active_tab_id.as_ref().and_then(|aid| {
                    guard
                        .tabs
                        .iter()
                        .find(|t| &t.id == aid)
                        .map(|t| (t.id.clone(), t.zoom))
                })
            };
            if let Some((id, cur_zoom)) = active {
                let applied = set_tab_zoom_internal(&app, &state, &id, cur_zoom + delta);
                emit_toast(
                    &app,
                    &format!("Zoom: {}%", (applied * 100.0).round() as i32),
                    "info",
                );
            }
        }
        ShortcutAction::ResetZoom => {
            let active_id = state.0.lock().unwrap().active_tab_id.clone();
            if let Some(id) = active_id {
                let applied = set_tab_zoom_internal(&app, &state, &id, 1.0);
                emit_toast(
                    &app,
                    &format!("Zoom: {}%", (applied * 100.0).round() as i32),
                    "info",
                );
            }
        }
        ShortcutAction::OpenNewTab => {
            if let Some(main_wv) = app.get_webview("main") {
                let _ = main_wv.set_focus();
                let _ = main_wv.emit("shortcut-action", "new-tab");
            }
        }
        ShortcutAction::ReopenClosedTab => match reopen_closed_tab_internal(&app, &state) {
            Ok(()) => emit_toast(&app, "Aba reaberta", "success"),
            Err(err) => emit_toast(&app, &err, "error"),
        },
        ShortcutAction::ToggleConfig => {
            if let Some(main_wv) = app.get_webview("main") {
                let _ = main_wv.set_focus();
                let _ = main_wv.emit("shortcut-action", "toggle-config");
            }
        }
        ShortcutAction::FillLogin => {
            let active_id = state.0.lock().unwrap().active_tab_id.clone();
            if let Some(id) = active_id {
                match fill_login_internal(&app, &state, &id) {
                    Ok(()) => emit_toast(&app, "Login preenchido — pressione Enter", "success"),
                    Err(err) => emit_toast(&app, &err, "error"),
                }
            }
        }
    }
}

fn build_autofill_script(username: &str, password: &str) -> String {
    let user_json = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".to_string());
    let pass_json = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"
(function() {{
  function isVisible(el) {{
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    return (el.offsetParent !== null) || (r.width > 0 && r.height > 0);
  }}
  function setNativeValue(el, val) {{
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    if (setter && setter.set) {{
      setter.set.call(el, val);
    }} else {{
      el.value = val;
    }}
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }}
  const passInputs = Array.from(document.querySelectorAll('input[type="password"]')).filter(isVisible);
  const passEl = passInputs[0];
  if (!passEl) return;

  const scope = passEl.form || document;
  const candidates = Array.from(
    scope.querySelectorAll('input[type="text"], input[type="email"], input[type="tel"], input:not([type])')
  ).filter(isVisible);

  let userEl = null;
  for (const c of candidates) {{
    if (c.compareDocumentPosition(passEl) & Node.DOCUMENT_POSITION_FOLLOWING) {{
      userEl = c;
    }}
  }}
  if (!userEl && scope !== document) {{
    const docCandidates = Array.from(
      document.querySelectorAll('input[type="text"], input[type="email"], input[type="tel"], input:not([type])')
    ).filter(isVisible);
    for (const c of docCandidates) {{
      if (c.compareDocumentPosition(passEl) & Node.DOCUMENT_POSITION_FOLLOWING) {{
        userEl = c;
      }}
    }}
  }}

  if (userEl) setNativeValue(userEl, {user_json});
  setNativeValue(passEl, {pass_json});

  const submitBtn = passEl.form
    ? passEl.form.querySelector('button[type="submit"], input[type="submit"]')
    : null;
  if (submitBtn && isVisible(submitBtn)) {{
    submitBtn.focus();
  }} else {{
    passEl.focus();
  }}
}})();
"#,
        user_json = user_json,
        pass_json = pass_json
    )
}

fn fill_login_internal(
    app: &AppHandle,
    state: &State<AppState>,
    tab_id: &str,
) -> Result<(), String> {
    let configured_url = {
        let guard = state.0.lock().unwrap();
        let Some(tab) = guard.tabs.iter().find(|t| t.id == tab_id) else {
            return Err("Aba não encontrada".to_string());
        };
        tab.url.clone()
    };

    let Some(wv) = app.get_webview(tab_id) else {
        return Err("Webview da aba não encontrado".to_string());
    };

    let current_url = wv
        .url()
        .map_err(|e| format!("Não foi possível ler URL atual: {}", e))?
        .to_string();

    if !hosts_match(&configured_url, &current_url) {
        return Err("Domínio atual diferente do configurado nesta aba".to_string());
    }

    let Some(mut cred) = read_credential(tab_id)? else {
        return Err("Nenhuma credencial salva para esta aba".to_string());
    };

    let script = build_autofill_script(&cred.username, &cred.password);
    cred.password.clear();

    wv.eval(&script)
        .map_err(|e| format!("Erro ao preencher login: {}", e))?;
    let _ = wv.set_focus();
    Ok(())
}

pub(crate) struct AppState(pub Mutex<InnerState>);

fn has_pending_alerts(state: &State<AppState>) -> bool {
    state.0.lock().unwrap().tabs.iter().any(|t| t.has_alert)
}

fn trigger_alert_internal(
    app: &AppHandle,
    tab_id: Option<String>,
    tab_name: String,
    title: String,
    message: String,
    force: bool,
) {
    let state = app.state::<AppState>();
    let (should_fire, sound, discord_url, tg_token, tg_chat, client) = {
        let mut guard = state.0.lock().unwrap();
        let active_id = guard.active_tab_id.clone();

        let target_idx = if let Some(ref tid) = tab_id {
            guard.tabs.iter().position(|t| &t.id == tid)
        } else if force {
            active_id
                .as_ref()
                .and_then(|aid| guard.tabs.iter().position(|t| &t.id == aid))
        } else {
            guard.tabs.iter().position(|t| t.name == tab_name)
        };

        let tab_enabled = target_idx
            .map(|i| guard.tabs[i].alerts_enabled)
            .unwrap_or(true);

        let allowed = force || (guard.alerts_enabled && tab_enabled);

        if allowed {
            let resolved_tab_id = target_idx
                .map(|i| guard.tabs[i].id.clone())
                .or_else(|| tab_id.clone());
            if let Some(idx) = target_idx {
                guard.tabs[idx].has_alert = true;
                guard.tabs[idx].last_alert_text = Some(format!("{} — {}", title, message));
            }
            guard.alert_history.insert(
                0,
                AlertHistoryItem {
                    timestamp_ms: now_millis(),
                    tab_id: resolved_tab_id,
                    tab_name: tab_name.clone(),
                    title: title.clone(),
                    message: message.clone(),
                },
            );
            guard.alert_history.truncate(100);
        }

        (
            allowed,
            guard.config.alerts.sound,
            guard.config.alerts.discord_webhook_url.clone(),
            guard.config.alerts.telegram_bot_token.clone(),
            guard.config.alerts.telegram_chat_id.clone(),
            guard.http_client.clone(),
        )
    };

    if !should_fire {
        return;
    }

    emit_ui_state(app, &state);
    sync_taskbar_and_tray_alert(app, has_pending_alerts(&state), true);

    if sound {
        if let Some(main_wv) = app.get_webview("main") {
            let _ = main_wv.emit("play-alert-sound", ());
        }
    }

    let header = format!("[{}] {}", tab_name, title);

    if !discord_url.trim().is_empty() {
        let client_clone = client.clone();
        let body = json!({ "content": format!("**{}**\n{}", header, message) });
        tauri::async_runtime::spawn(async move {
            let _ = client_clone.post(&discord_url).json(&body).send().await;
        });
    }

    if !tg_token.trim().is_empty() && !tg_chat.trim().is_empty() {
        let tg_url = format!(
            "https://api.telegram.org/bot{}/sendMessage",
            tg_token.trim()
        );
        let body = json!({
            "chat_id": tg_chat.trim(),
            "text": format!("{}\n{}", header, message)
        });
        tauri::async_runtime::spawn(async move {
            let _ = client.post(&tg_url).json(&body).send().await;
        });
    }
}

fn save_screen_dump_internal(
    app: &AppHandle,
    tab_name: String,
    full_text: String,
    numeric_elements: Vec<String>,
) -> Result<String, String> {
    let path = resolve_dump_path();
    let mut output = String::new();
    output.push_str(&format!(
        "=== IDLEDECK - LEITURA DA ABA: {} ===\n\n",
        tab_name
    ));
    output
        .push_str("=== 1. ELEMENTOS COM NÚMEROS (TEXTO ---> SELETOR CSS PARA O config.json) ===\n");
    if numeric_elements.is_empty() {
        output.push_str("(Nenhum elemento numérico visível encontrado no HTML)\n");
    } else {
        for line in numeric_elements {
            output.push_str(&line);
            output.push('\n');
        }
    }
    output.push_str("\n=== 2. TEXTO COMPLETO VISÍVEL NA TELA (document.body.innerText) ===\n");
    output.push_str(&full_text);
    output.push('\n');

    fs::write(&path, output).map_err(|e| format!("Erro ao salvar arquivo: {}", e))?;

    let saved = path
        .canonicalize()
        .unwrap_or(path)
        .to_string_lossy()
        .replace(r"\\?\", "");

    if let Some(main_wv) = app.get_webview("main") {
        let _ = main_wv.emit("screen-dumped", saved.clone());
    }

    Ok(saved)
}

fn handle_title_ipc(app: &AppHandle, title: &str) {
    if let Some(json_str) = title.strip_prefix("__IDLEDECK_PICKED__") {
        if let Ok(payload) = serde_json::from_str::<BridgePickedPayload>(json_str) {
            let state = app.state::<AppState>();
            let update_info = {
                let mut guard = state.0.lock().unwrap();
                let cooldown = guard.config.alerts.cooldown_minutes;
                let mut found = None;
                if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == payload.tab_id) {
                    tab.monitor.numeric_selector = payload.selector.clone();
                    if let Some(val) = payload.numeric_value {
                        tab.live_metric = Some(val);
                    }
                    found = Some((tab.name.clone(), tab.monitor.clone(), cooldown));
                }
                if found.is_some() {
                    sync_config_tabs(&mut guard);
                    found.map(|(name, mon, cd)| (name, mon, cd, guard.config.clone()))
                } else {
                    None
                }
            };

            if let Some((tab_name, monitor, cooldown, updated_cfg)) = update_info {
                save_config(&updated_cfg);
                if let Some(wv) = app.get_webview(&payload.tab_id) {
                    let mon_json =
                        serde_json::to_string(&monitor).unwrap_or_else(|_| "{}".to_string());
                    let name_json =
                        serde_json::to_string(&tab_name).unwrap_or_else(|_| "\"Jogo\"".to_string());
                    let js = format!(
                        "window.__idleDeckMon = {}; window.__idleDeckTabName = {}; window.__idleDeckCooldownMin = {};",
                        mon_json, name_json, cooldown
                    );
                    let _ = wv.eval(&js);
                }
                emit_ui_state(app, &state);
            }

            if let Some(main_wv) = app.get_webview("main") {
                let _ = main_wv.emit(
                    "picker-result",
                    json!({
                        "tabId": payload.tab_id,
                        "selector": payload.selector,
                        "sampleText": payload.sample_text,
                        "numericValue": payload.numeric_value,
                    }),
                );
            }
        }
        return;
    }

    if let Some(json_str) = title.strip_prefix("__IDLEDECK_PICK_CANCEL__") {
        let _ = serde_json::from_str::<BridgePickCancelPayload>(json_str);
        if let Some(main_wv) = app.get_webview("main") {
            let _ = main_wv.emit("picker-cancelled", ());
        }
        return;
    }

    if let Some(json_str) = title.strip_prefix("__IDLEDECK_METRIC__") {
        if let Ok(payload) = serde_json::from_str::<BridgeMetricPayload>(json_str) {
            let state = app.state::<AppState>();
            let mut changed = false;
            {
                let mut guard = state.0.lock().unwrap();
                if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == payload.tab_id) {
                    if tab.live_metric != Some(payload.value) {
                        tab.live_metric = Some(payload.value);
                        changed = true;
                    }
                }
            }
            if changed {
                emit_ui_state(app, &state);
            }
        }
        return;
    }

    if let Some(json_str) = title.strip_prefix("__IDLEDECK_ALERT__") {
        if let Ok(payload) = serde_json::from_str::<BridgeAlertPayload>(json_str) {
            trigger_alert_internal(
                app,
                payload.tab_id,
                payload.tab_name,
                payload.title,
                payload.message,
                payload.force,
            );
        }
        return;
    }

    if title == "__IDLEDECK_DUMP_START__" {
        let state = app.state::<AppState>();
        state.0.lock().unwrap().dump_buffer.clear();
        return;
    }

    if let Some(chunk) = title.strip_prefix("__IDLEDECK_DUMP_CHUNK__") {
        let state = app.state::<AppState>();
        state.0.lock().unwrap().dump_buffer.push_str(chunk);
        return;
    }

    if title == "__IDLEDECK_DUMP_END__" {
        let raw = {
            let state = app.state::<AppState>();
            let mut guard = state.0.lock().unwrap();
            std::mem::take(&mut guard.dump_buffer)
        };
        if let Ok(payload) = serde_json::from_str::<BridgeDumpPayload>(&raw) {
            let _ = save_screen_dump_internal(
                app,
                payload.tab_name,
                payload.full_text,
                payload.numeric_elements,
            );
        }
    }
}

fn spawn_tab_webview(
    app: &AppHandle,
    tab_id: &str,
    tab_name: &str,
    url_str: &str,
    zoom: f64,
    monitor: &TabMonitorConfig,
    cooldown_min: u64,
) -> Result<(), String> {
    let window = app
        .get_window("main")
        .ok_or_else(|| "Janela principal não encontrada".to_string())?;

    let parsed_url = Url::parse(url_str).map_err(|e| format!("URL inválida: {}", e))?;

    let session_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("sessions")
        .join(tab_id);
    fs::create_dir_all(&session_dir).map_err(|e| e.to_string())?;

    let init_script = build_monitor_script(tab_id, tab_name, monitor, cooldown_min);

    let app_for_win = app.clone();
    let tab_name_for_win = tab_name.to_string();

    let builder = WebviewBuilder::new(tab_id, WebviewUrl::External(parsed_url))
        .data_directory(session_dir)
        .additional_browser_args(BROWSER_ARGS)
        .background_color(Color(12, 13, 16, 255))
        .disable_drag_drop_handler()
        .initialization_script(&init_script)
        .on_new_window(move |url, _features| {
            if matches!(url.scheme(), "http" | "https") {
                if let Some(main_wv) = app_for_win.get_webview("main") {
                    let _ = main_wv.emit(
                        "external-url",
                        json!({
                            "url": url.as_str(),
                            "tabName": tab_name_for_win,
                        }),
                    );
                }
            }
            NewWindowResponse::Deny
        })
        .on_document_title_changed(|webview, title| {
            if title.starts_with("__IDLEDECK_") {
                handle_title_ipc(webview.app_handle(), &title);
            }
        });

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(-10000.0, 0.0),
            LogicalSize::new(480.0, 360.0),
        )
        .map_err(|e| format!("Erro ao criar aba: {}", e))?;

    let _ = webview.set_zoom(zoom.clamp(0.5, 1.5));
    let _ = webview.show();
    attach_shortcut_handler(app.clone(), &webview);
    enable_webview_autofill(&webview);

    Ok(())
}

fn apply_layout(app: &AppHandle, state: &State<AppState>) {
    let Some(window) = app.get_window("main") else {
        return;
    };

    let scale = window.scale_factor().unwrap_or(1.0);
    let phys = match window.inner_size() {
        Ok(s) => s,
        Err(_) => return,
    };

    let width = phys.width as f64 / scale;
    let height = phys.height as f64 / scale;

    let (tab_ids, active_id, split_id, hide_games, drawer_w, compact_mode) = {
        let guard = state.0.lock().unwrap();
        let ids: Vec<String> = guard.tabs.iter().map(|t| t.id.clone()).collect();
        (
            ids,
            guard.active_tab_id.clone(),
            guard.split_tab_id.clone(),
            guard.blackout || (guard.panel_open && guard.drawer_width <= 0.0),
            if guard.panel_open && !guard.blackout {
                guard.drawer_width
            } else {
                0.0
            },
            guard.compact_mode,
        )
    };
    let topbar_h = if compact_mode {
        COMPACT_TOPBAR_HEIGHT
    } else {
        TOPBAR_HEIGHT
    };
    let game_height = (height - topbar_h).max(0.0);
    let avail_width = (width - drawer_w).max(0.0);

    for id in &tab_ids {
        if let Some(wv) = app.get_webview(id) {
            let _ = wv.show();
            let _ = wv.set_bounds(Rect {
                position: Position::Logical(LogicalPosition::new(-10000.0, 0.0)),
                size: Size::Logical(LogicalSize::new(480.0, 360.0)),
            });
        }
    }

    if hide_games {
        return;
    }

    let in_split = match (&active_id, &split_id) {
        (Some(a), Some(s)) => a != s && tab_ids.contains(s),
        _ => false,
    };

    if in_split {
        let half = (avail_width / 2.0).floor();
        if let Some(left_id) = &active_id {
            if let Some(wv) = app.get_webview(left_id) {
                let _ = wv.set_bounds(Rect {
                    position: Position::Logical(LogicalPosition::new(0.0, topbar_h)),
                    size: Size::Logical(LogicalSize::new(half, game_height)),
                });
            }
        }
        if let Some(right_id) = &split_id {
            if let Some(wv) = app.get_webview(right_id) {
                let _ = wv.set_bounds(Rect {
                    position: Position::Logical(LogicalPosition::new(half, topbar_h)),
                    size: Size::Logical(LogicalSize::new(
                        (avail_width - half).max(0.0),
                        game_height,
                    )),
                });
            }
        }
    } else if let Some(act_id) = &active_id {
        if let Some(wv) = app.get_webview(act_id) {
            let _ = wv.set_bounds(Rect {
                position: Position::Logical(LogicalPosition::new(0.0, topbar_h)),
                size: Size::Logical(LogicalSize::new(avail_width, game_height)),
            });
        }
    }
}

pub(crate) fn emit_ui_state(app: &AppHandle, state: &State<AppState>) {
    let payload = {
        let guard = state.0.lock().unwrap();
        let tabs_dto = guard
            .tabs
            .iter()
            .map(|t| TabDto {
                id: t.id.clone(),
                name: t.name.clone(),
                url: t.url.clone(),
                muted: t.muted,
                zoom: t.zoom,
                active: guard.active_tab_id.as_deref() == Some(&t.id),
                in_split: guard.split_tab_id.as_deref() == Some(&t.id),
                alerts_enabled: t.alerts_enabled,
                has_alert: t.has_alert,
                last_alert_text: t.last_alert_text.clone(),
                live_metric: t.live_metric,
                monitor: t.monitor.clone(),
                has_credentials: t.saved_username.is_some(),
                saved_username: t.saved_username.clone(),
            })
            .collect();

        UiStateDto {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            tabs: tabs_dto,
            active_tab_id: guard.active_tab_id.clone(),
            split_tab_id: guard.split_tab_id.clone(),
            presets: guard.config.presets.clone(),
            alerts_enabled: guard.alerts_enabled,
            on_second_desktop: guard.on_second_desktop,
            compact_mode: guard.compact_mode,
            can_reopen_tab: !guard.closed_tabs.is_empty(),
            alerts_config: guard.config.alerts.clone(),
            alert_history: guard.alert_history.clone(),
        }
    };

    if let Some(main_wv) = app.get_webview("main") {
        let _ = main_wv.emit("tabs-updated", payload);
    }
}

pub(crate) fn mute_all_internal(app: &AppHandle, state: &State<AppState>, mute: bool) {
    let ids: Vec<String> = {
        let mut guard = state.0.lock().unwrap();
        for tab in &mut guard.tabs {
            tab.muted = mute;
        }
        guard.tabs.iter().map(|t| t.id.clone()).collect()
    };

    for id in ids {
        apply_tab_mute_js(app, &id, mute);
    }

    emit_ui_state(app, state);
}

#[tauri::command]
async fn init_workspace(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let (already_loaded, initial_tabs, cooldown, open_second) = {
        let guard = state.0.lock().unwrap();
        let tabs_to_open = if guard.config.tabs.is_empty() {
            vec![InitialTabConfig {
                id: "tab-default".to_string(),
                name: "Início".to_string(),
                url: "https://example.com".to_string(),
                zoom: 1.0,
                monitor: TabMonitorConfig::default(),
            }]
        } else {
            guard.config.tabs.clone()
        };
        (
            !guard.tabs.is_empty(),
            tabs_to_open,
            guard.config.alerts.cooldown_minutes,
            guard.config.window.open_on_second_desktop,
        )
    };

    if already_loaded {
        apply_layout(&app, &state);
        emit_ui_state(&app, &state);
        return Ok(());
    }

    for (idx, item) in initial_tabs.into_iter().enumerate() {
        let raw_id = if item.id.is_empty() {
            format!("tab-init-{}", idx)
        } else {
            item.id
        };
        let tab_id = sanitize_id(&raw_id);
        let zoom = item.zoom.clamp(0.5, 1.5);

        spawn_tab_webview(
            &app,
            &tab_id,
            &item.name,
            &item.url,
            zoom,
            &item.monitor,
            cooldown,
        )?;

        let saved_username = has_credential(&tab_id);
        let mut guard = state.0.lock().unwrap();
        if guard.active_tab_id.is_none() {
            guard.active_tab_id = Some(tab_id.clone());
        }
        guard.tabs.push(TabRecord {
            id: tab_id,
            name: item.name,
            url: item.url,
            muted: false,
            zoom,
            alerts_enabled: true,
            has_alert: false,
            last_alert_text: None,
            live_metric: None,
            monitor: item.monitor,
            saved_username,
        });
    }

    apply_layout(&app, &state);
    emit_ui_state(&app, &state);

    if open_second {
        let app_clone = app.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(350));
            if move_main_window_to_desktop(&app_clone, 1).is_ok() {
                let st = app_clone.state::<AppState>();
                st.0.lock().unwrap().on_second_desktop = true;
                emit_ui_state(&app_clone, &st);
            }
        });
    }

    Ok(())
}

#[tauri::command]
async fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_window("main") {
        let _ = window.hide();
    }
    Ok(())
}

#[tauri::command]
async fn set_panel_open(
    app: AppHandle,
    state: State<'_, AppState>,
    open: bool,
    drawer_width: Option<f64>,
) -> Result<(), String> {
    {
        let mut guard = state.0.lock().unwrap();
        guard.panel_open = open;
        guard.drawer_width = if open {
            drawer_width.unwrap_or(0.0)
        } else {
            0.0
        };
    }
    apply_layout(&app, &state);
    Ok(())
}

#[tauri::command]
async fn clear_alert_history(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut guard = state.0.lock().unwrap();
        guard.alert_history.clear();
        for tab in &mut guard.tabs {
            tab.has_alert = false;
            tab.last_alert_text = None;
        }
    }
    emit_ui_state(&app, &state);
    sync_taskbar_and_tray_alert(&app, false, false);
    Ok(())
}

#[tauri::command]
async fn set_tab_zoom(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    zoom: f64,
) -> Result<(), String> {
    set_tab_zoom_internal(&app, &state, &tab_id, zoom);
    Ok(())
}

#[tauri::command]
async fn save_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: SaveSettingsPayload,
) -> Result<(), String> {
    let cooldown = payload.alerts.cooldown_minutes;
    let mut live_updates: Vec<(String, String, TabMonitorConfig)> = Vec::new();

    let updated_cfg = {
        let mut guard = state.0.lock().unwrap();
        guard.config.alerts = payload.alerts;
        guard.alerts_enabled = guard.config.alerts.enabled;
        guard.config.presets = payload
            .presets
            .into_iter()
            .filter_map(|p| {
                let mut url = p.url.trim().to_string();
                if url.is_empty() {
                    return None;
                }
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    url = format!("https://{}", url);
                }
                let name = if p.name.trim().is_empty() {
                    "Jogo".to_string()
                } else {
                    p.name.trim().to_string()
                };
                Some(TabPreset { name, url })
            })
            .collect();

        for upd in payload.tabs {
            if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == upd.id) {
                tab.name = upd.name.clone();
                tab.url = upd.url.clone();
                tab.monitor = upd.monitor.clone();
                live_updates.push((tab.id.clone(), tab.name.clone(), tab.monitor.clone()));
            }
        }

        sync_config_tabs(&mut guard);

        guard.config.clone()
    };

    save_config(&updated_cfg);

    for (tab_id, tab_name, monitor) in live_updates {
        if let Some(wv) = app.get_webview(&tab_id) {
            let mon_json = serde_json::to_string(&monitor).unwrap_or_else(|_| "{}".to_string());
            let name_json =
                serde_json::to_string(&tab_name).unwrap_or_else(|_| "\"Jogo\"".to_string());
            let js = format!(
                "window.__idleDeckMon = {}; window.__idleDeckTabName = {}; window.__idleDeckCooldownMin = {};",
                mon_json, name_json, cooldown
            );
            let _ = wv.eval(&js);
        }
    }

    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn toggle_second_desktop(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let currently_second = state.0.lock().unwrap().on_second_desktop;
    let target_index = if currently_second { 0 } else { 1 };

    let app_clone = app.clone();
    thread::spawn(move || {
        if let Err(err) = move_main_window_to_desktop(&app_clone, target_index) {
            eprintln!("Erro ao trocar área de trabalho: {}", err);
            emit_toast(&app_clone, &err, "error");
            return;
        }
        let st = app_clone.state::<AppState>();
        let updated_cfg = {
            let mut guard = st.0.lock().unwrap();
            let enabled = target_index == 1;
            guard.on_second_desktop = enabled;
            guard.config.window.open_on_second_desktop = enabled;
            guard.config.clone()
        };
        save_config(&updated_cfg);
        emit_ui_state(&app_clone, &st);
        let msg = if target_index == 1 {
            "Movido para a 2ª Área de Trabalho"
        } else {
            "Voltou para a 1ª Área de Trabalho"
        };
        emit_toast(&app_clone, msg, "info");
    });

    Ok(())
}

#[tauri::command]
async fn create_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    url: String,
) -> Result<(), String> {
    let mut final_url = url.trim().to_string();
    if final_url.is_empty() {
        return Err("URL vazia".to_string());
    }
    if !final_url.starts_with("http://") && !final_url.starts_with("https://") {
        final_url = format!("https://{}", final_url);
    }

    let tab_name = if name.trim().is_empty() {
        "Jogo".to_string()
    } else {
        name.trim().to_string()
    };

    let tab_id = format!("tab-{}", now_millis());
    let monitor = TabMonitorConfig::default();

    let cooldown = {
        let guard = state.0.lock().unwrap();
        guard.config.alerts.cooldown_minutes
    };

    spawn_tab_webview(
        &app, &tab_id, &tab_name, &final_url, 1.0, &monitor, cooldown,
    )?;

    let updated_cfg = {
        let saved_username = has_credential(&tab_id);
        let mut guard = state.0.lock().unwrap();
        guard.tabs.push(TabRecord {
            id: tab_id.clone(),
            name: tab_name,
            url: final_url,
            muted: false,
            zoom: 1.0,
            alerts_enabled: true,
            has_alert: false,
            last_alert_text: None,
            live_metric: None,
            monitor,
            saved_username,
        });
        guard.active_tab_id = Some(tab_id);
        sync_config_tabs(&mut guard);
        guard.config.clone()
    };

    save_config(&updated_cfg);
    apply_layout(&app, &state);
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn open_external_url(url: String) -> Result<(), String> {
    let valid = validate_external_url(&url)?;
    open_url_in_browser(&valid)
}

#[tauri::command]
async fn save_tab_credentials(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    username: String,
    password: String,
) -> Result<(), String> {
    let trimmed_user = username.trim().to_string();
    save_credential(&tab_id, &trimmed_user, &password)?;
    {
        let mut guard = state.0.lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.saved_username = Some(trimmed_user);
        }
    }
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn delete_tab_credentials(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    delete_credential(&tab_id)?;
    {
        let mut guard = state.0.lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.saved_username = None;
        }
    }
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn fill_tab_login(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: Option<String>,
) -> Result<(), String> {
    let target_id = match tab_id {
        Some(id) if !id.is_empty() => id,
        _ => state
            .0
            .lock()
            .unwrap()
            .active_tab_id
            .clone()
            .ok_or_else(|| "Nenhuma aba ativa".to_string())?,
    };
    fill_login_internal(&app, &state, &target_id)
}

#[tauri::command]
async fn select_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    select_tab_internal(&app, &state, tab_id, false);
    Ok(())
}

#[tauri::command]
async fn close_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    if let Some(wv) = app.get_webview(&tab_id) {
        let _ = wv.close();
    }

    let updated_cfg = {
        let mut guard = state.0.lock().unwrap();
        if let Some(tab) = guard.tabs.iter().find(|t| t.id == tab_id) {
            let snapshot = InitialTabConfig {
                id: tab.id.clone(),
                name: tab.name.clone(),
                url: tab.url.clone(),
                zoom: tab.zoom,
                monitor: tab.monitor.clone(),
            };
            guard.closed_tabs.push(snapshot);
            if guard.closed_tabs.len() > 10 {
                guard.closed_tabs.remove(0);
            }
        }
        guard.tabs.retain(|t| t.id != tab_id);
        if guard.split_tab_id.as_deref() == Some(&tab_id) {
            guard.split_tab_id = None;
        }
        if guard.active_tab_id.as_deref() == Some(&tab_id) {
            guard.active_tab_id = guard.tabs.last().map(|t| t.id.clone());
        }
        sync_config_tabs(&mut guard);
        guard.config.clone()
    };

    save_config(&updated_cfg);
    apply_layout(&app, &state);
    emit_ui_state(&app, &state);
    sync_taskbar_and_tray_alert(&app, has_pending_alerts(&state), false);
    Ok(())
}

#[tauri::command]
async fn navigate_active(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<(), String> {
    let mut final_url = url.trim().to_string();
    if final_url.is_empty() {
        return Ok(());
    }
    if !final_url.starts_with("http://") && !final_url.starts_with("https://") {
        final_url = format!("https://{}", final_url);
    }

    let parsed = Url::parse(&final_url).map_err(|e| format!("URL inválida: {}", e))?;

    let active_id = {
        let mut guard = state.0.lock().unwrap();
        let act = guard.active_tab_id.clone();
        if let Some(ref id) = act {
            if let Some(tab) = guard.tabs.iter_mut().find(|t| &t.id == id) {
                tab.url = final_url;
            }
        }
        act
    };

    if let Some(id) = active_id {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.navigate(parsed);
        }
    }

    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn reload_active(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active_id = state.0.lock().unwrap().active_tab_id.clone();
    if let Some(id) = active_id {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.reload();
        }
    }
    Ok(())
}

#[tauri::command]
async fn devtools_active(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active_id = state.0.lock().unwrap().active_tab_id.clone();
    if let Some(id) = active_id {
        if let Some(wv) = app.get_webview(&id) {
            wv.open_devtools();
        }
    }
    Ok(())
}

#[tauri::command]
async fn start_element_picker(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: Option<String>,
) -> Result<String, String> {
    let (target_id, tab_name) = {
        let guard = state.0.lock().unwrap();
        let id = match tab_id {
            Some(id) if !id.is_empty() => id,
            _ => guard
                .active_tab_id
                .clone()
                .ok_or_else(|| "Nenhuma aba ativa".to_string())?,
        };
        let name = guard
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.name.clone())
            .ok_or_else(|| "Aba não encontrada".to_string())?;
        (id, name)
    };

    select_tab_internal(&app, &state, target_id.clone(), true);

    let Some(wv) = app.get_webview(&target_id) else {
        return Err("Webview da aba não encontrado".to_string());
    };

    let script = build_element_picker_script(&target_id);
    wv.eval(&script)
        .map_err(|e| format!("Erro ao ativar seletor visual: {}", e))?;
    Ok(tab_name)
}

#[tauri::command]
async fn cancel_element_picker(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let ids: Vec<String> = state
        .0
        .lock()
        .unwrap()
        .tabs
        .iter()
        .map(|t| t.id.clone())
        .collect();
    let script = build_stop_picker_script();
    for id in ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.eval(script);
        }
    }
    Ok(())
}

#[tauri::command]
async fn dump_active_screen(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active = {
        let guard = state.0.lock().unwrap();
        guard.active_tab_id.as_ref().and_then(|id| {
            guard
                .tabs
                .iter()
                .find(|t| &t.id == id)
                .map(|t| (t.id.clone(), t.name.clone()))
        })
    };

    let Some((tab_id, tab_name)) = active else {
        return Err("Nenhuma aba ativa".to_string());
    };

    let Some(wv) = app.get_webview(&tab_id) else {
        return Err("Webview da aba não encontrado".to_string());
    };

    let script = build_screen_dump_script(&tab_name);
    wv.eval(&script)
        .map_err(|e| format!("Erro ao ler tela: {}", e))?;
    Ok(())
}

#[tauri::command]
async fn save_screen_dump(
    app: AppHandle,
    tab_name: String,
    full_text: String,
    numeric_elements: Vec<String>,
) -> Result<String, String> {
    save_screen_dump_internal(&app, tab_name, full_text, numeric_elements)
}

#[tauri::command]
async fn toggle_mute_active(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    toggle_mute_active_internal(&app, &state);
    Ok(())
}

#[tauri::command]
async fn rename_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    name: String,
) -> Result<(), String> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        return Err("Nome da aba não pode ser vazio".to_string());
    }

    let updated_cfg = {
        let mut guard = state.0.lock().unwrap();
        let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return Err("Aba não encontrada".to_string());
        };
        tab.name = trimmed.clone();
        sync_config_tabs(&mut guard);
        guard.config.clone()
    };

    if let Some(wv) = app.get_webview(&tab_id) {
        let name_json = serde_json::to_string(&trimmed).unwrap_or_else(|_| "\"Jogo\"".to_string());
        let _ = wv.eval(&format!("window.__idleDeckTabName = {};", name_json));
    }

    save_config(&updated_cfg);
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn reorder_tabs(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_ids: Vec<String>,
) -> Result<(), String> {
    let updated_cfg = {
        let mut guard = state.0.lock().unwrap();
        let mut remaining = std::mem::take(&mut guard.tabs);
        let mut ordered = Vec::with_capacity(remaining.len());

        for id in tab_ids {
            if let Some(pos) = remaining.iter().position(|t| t.id == id) {
                ordered.push(remaining.remove(pos));
            }
        }
        ordered.extend(remaining);
        guard.tabs = ordered;
        sync_config_tabs(&mut guard);
        guard.config.clone()
    };

    save_config(&updated_cfg);
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn set_split_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    {
        let mut guard = state.0.lock().unwrap();
        if !guard.tabs.iter().any(|t| t.id == tab_id) {
            return Ok(());
        }
        if guard.split_tab_id.as_deref() == Some(&tab_id) {
            guard.split_tab_id = None;
        } else if guard.active_tab_id.as_deref() != Some(&tab_id) {
            guard.split_tab_id = Some(tab_id);
        }
    }

    apply_layout(&app, &state);
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn reload_tab(app: AppHandle, tab_id: String) -> Result<(), String> {
    if let Some(wv) = app.get_webview(&tab_id) {
        let _ = wv.reload();
    }
    Ok(())
}

#[tauri::command]
async fn toggle_mute_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    let muted = {
        let mut guard = state.0.lock().unwrap();
        let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return Ok(());
        };
        tab.muted = !tab.muted;
        tab.muted
    };

    apply_tab_mute_js(&app, &tab_id, muted);
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn reopen_closed_tab(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    reopen_closed_tab_internal(&app, &state)
}

#[tauri::command]
async fn toggle_compact_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    active: Option<bool>,
) -> Result<(), String> {
    let updated_cfg = {
        let mut guard = state.0.lock().unwrap();
        let next = active.unwrap_or(!guard.compact_mode);
        guard.compact_mode = next;
        guard.config.window.compact_mode = next;
        guard.config.clone()
    };

    save_config(&updated_cfg);
    apply_layout(&app, &state);
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn toggle_mute_all(
    app: AppHandle,
    state: State<'_, AppState>,
    mute: bool,
) -> Result<(), String> {
    mute_all_internal(&app, &state, mute);
    Ok(())
}

#[tauri::command]
async fn toggle_split(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    toggle_split_internal(&app, &state);
    Ok(())
}

#[tauri::command]
async fn toggle_alerts(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    state.0.lock().unwrap().alerts_enabled = enabled;
    emit_ui_state(&app, &state);
    Ok(())
}

#[tauri::command]
async fn toggle_tab_alerts(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    {
        let mut guard = state.0.lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.alerts_enabled = !tab.alerts_enabled;
            if !tab.alerts_enabled {
                tab.has_alert = false;
                tab.last_alert_text = None;
            }
        }
    }
    emit_ui_state(&app, &state);
    sync_taskbar_and_tray_alert(&app, has_pending_alerts(&state), false);
    Ok(())
}

#[tauri::command]
async fn toggle_blackout(
    app: AppHandle,
    state: State<'_, AppState>,
    active: bool,
) -> Result<(), String> {
    state.0.lock().unwrap().blackout = active;
    if let Some(window) = app.get_window("main") {
        let _ = window.set_fullscreen(active);
    }
    apply_layout(&app, &state);
    Ok(())
}

#[tauri::command]
fn turn_off_screen() {
    turn_off_monitor();
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryUsageDto {
    app_mb: u64,
    system_used_mb: u64,
    system_total_mb: u64,
    system_percent: u32,
}

#[tauri::command]
fn get_memory_usage() -> MemoryUsageDto {
    let app_mb = get_total_memory_mb();
    let (system_used_mb, system_total_mb, system_percent) = get_system_memory();
    MemoryUsageDto {
        app_mb,
        system_used_mb,
        system_total_mb,
        system_percent,
    }
}

#[tauri::command]
async fn trigger_alert(
    app: AppHandle,
    tab_id: Option<String>,
    tab_name: String,
    title: String,
    message: String,
    force: bool,
) -> Result<(), String> {
    trigger_alert_internal(&app, tab_id, tab_name, title, message, force);
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfoDto {
    available: bool,
    version: Option<String>,
    body: Option<String>,
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<UpdateInfoDto, String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater()
        .map_err(|e| format!("Erro ao inicializar updater: {}", e))?;
    match updater
        .check()
        .await
        .map_err(|e| format!("Erro ao verificar atualização: {}", e))?
    {
        Some(update) => Ok(UpdateInfoDto {
            available: true,
            version: Some(update.version),
            body: update.body,
        }),
        None => Ok(UpdateInfoDto {
            available: false,
            version: None,
            body: None,
        }),
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater()
        .map_err(|e| format!("Erro ao inicializar updater: {}", e))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Erro ao verificar atualização: {}", e))?
    else {
        return Err("Nenhuma atualização disponível".to_string());
    };

    let app_for_chunk = app.clone();
    let app_for_finish = app.clone();
    let mut downloaded: u64 = 0;

    update
        .download_and_install(
            move |chunk_length, content_length| {
                downloaded = downloaded.saturating_add(chunk_length as u64);
                let percent = content_length
                    .filter(|&t| t > 0)
                    .map(|t| (downloaded.saturating_mul(100) / t).min(100));
                if let Some(main_wv) = app_for_chunk.get_webview("main") {
                    let _ = main_wv.emit(
                        "update-progress",
                        json!({
                            "stage": "downloading",
                            "downloaded": downloaded,
                            "total": content_length,
                            "percent": percent,
                        }),
                    );
                }
            },
            move || {
                if let Some(main_wv) = app_for_finish.get_webview("main") {
                    let _ = main_wv.emit(
                        "update-progress",
                        json!({
                            "stage": "installing",
                            "percent": 100,
                        }),
                    );
                }
            },
        )
        .await
        .map_err(|e| format!("Erro ao baixar/instalar atualização: {}", e))?;

    app.restart();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            if let Ok(dir) = app.path().app_config_dir() {
                init_config_dir(dir);
            }
            let config = load_config();
            let alerts_enabled = config.alerts.enabled;
            let compact_mode = config.window.compact_mode;
            let initial_state = AppState(Mutex::new(InnerState {
                config,
                tabs: Vec::new(),
                active_tab_id: None,
                split_tab_id: None,
                alerts_enabled,
                blackout: false,
                panel_open: false,
                drawer_width: 0.0,
                on_second_desktop: false,
                compact_mode,
                closed_tabs: Vec::new(),
                dump_buffer: String::new(),
                alert_history: Vec::new(),
                http_client: reqwest::Client::new(),
            }));
            app.manage(initial_state);
            if let Some(main_wv) = app.get_webview("main") {
                attach_shortcut_handler(app.handle().clone(), &main_wv);
            }
            set_keep_awake(true);
            setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                match event {
                    WindowEvent::Resized(_) => {
                        let app = window.app_handle();
                        let state = app.state::<AppState>();
                        apply_layout(app, &state);
                    }
                    WindowEvent::Focused(true) => {
                        let _ = window.request_user_attention(None);
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            init_workspace,
            hide_to_tray,
            set_panel_open,
            clear_alert_history,
            set_tab_zoom,
            save_app_settings,
            toggle_second_desktop,
            create_tab,
            select_tab,
            close_tab,
            rename_tab,
            reorder_tabs,
            set_split_tab,
            reload_tab,
            toggle_mute_tab,
            reopen_closed_tab,
            toggle_compact_mode,
            open_external_url,
            save_tab_credentials,
            delete_tab_credentials,
            fill_tab_login,
            navigate_active,
            reload_active,
            devtools_active,
            start_element_picker,
            cancel_element_picker,
            dump_active_screen,
            save_screen_dump,
            toggle_mute_active,
            toggle_mute_all,
            toggle_split,
            toggle_alerts,
            toggle_tab_alerts,
            toggle_blackout,
            turn_off_screen,
            get_memory_usage,
            trigger_alert,
            check_for_update,
            install_update
        ])
        .build(tauri::generate_context!())
        .expect("Erro ao iniciar IdleDeck");

    app.run(|_app_handle, event| {
        if let RunEvent::Exit = event {
            set_keep_awake(false);
        }
    });
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn maps_tab_selection_and_cycle_shortcuts() {
        assert_eq!(
            map_accelerator_shortcut(0x31, true, false, false),
            Some(ShortcutAction::SelectTabIndex(0))
        );
        assert_eq!(
            map_accelerator_shortcut(0x69, true, false, false),
            Some(ShortcutAction::SelectTabIndex(8))
        );
        assert_eq!(
            map_accelerator_shortcut(0x09, true, false, false),
            Some(ShortcutAction::CycleTab(1))
        );
        assert_eq!(
            map_accelerator_shortcut(0x09, true, true, false),
            Some(ShortcutAction::CycleTab(-1))
        );
    }

    #[test]
    fn maps_action_and_zoom_shortcuts_for_us_and_abnt2() {
        assert_eq!(
            map_accelerator_shortcut(0x52, true, false, false),
            Some(ShortcutAction::ReloadActive)
        );
        assert_eq!(
            map_accelerator_shortcut(0x4D, true, false, false),
            Some(ShortcutAction::ToggleMuteActive)
        );
        assert_eq!(
            map_accelerator_shortcut(0xDC, true, false, false),
            Some(ShortcutAction::ToggleSplit)
        );
        assert_eq!(
            map_accelerator_shortcut(0xE2, true, false, false),
            Some(ShortcutAction::ToggleSplit)
        );
        assert_eq!(
            map_accelerator_shortcut(0xBB, true, false, false),
            Some(ShortcutAction::AdjustZoom(0.1))
        );
        assert_eq!(
            map_accelerator_shortcut(0x6D, true, false, false),
            Some(ShortcutAction::AdjustZoom(-0.1))
        );
        assert_eq!(
            map_accelerator_shortcut(0x30, true, false, false),
            Some(ShortcutAction::ResetZoom)
        );
        assert_eq!(
            map_accelerator_shortcut(0x54, true, false, false),
            Some(ShortcutAction::OpenNewTab)
        );
        assert_eq!(
            map_accelerator_shortcut(0x54, true, true, false),
            Some(ShortcutAction::ReopenClosedTab)
        );
        assert_eq!(
            map_accelerator_shortcut(0xBC, true, false, false),
            Some(ShortcutAction::ToggleConfig)
        );
        assert_eq!(
            map_accelerator_shortcut(0x4C, true, false, false),
            Some(ShortcutAction::FillLogin)
        );
    }

    #[test]
    fn ignores_altgr_and_standard_editing_shortcuts() {
        assert_eq!(map_accelerator_shortcut(0x31, true, false, true), None);
        assert_eq!(map_accelerator_shortcut(0x43, true, false, false), None);
        assert_eq!(map_accelerator_shortcut(0x56, true, false, false), None);
        assert_eq!(map_accelerator_shortcut(0x52, false, false, false), None);
    }

    #[test]
    fn validates_external_url_schemes() {
        assert_eq!(
            validate_external_url("https://topidle.com/vote/123").ok(),
            Some("https://topidle.com/vote/123".to_string())
        );
        assert_eq!(
            validate_external_url("  http://example.com  ").ok(),
            Some("http://example.com/".to_string())
        );
        assert!(validate_external_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("ms-msdt:foo").is_err());
        assert!(validate_external_url("").is_err());
    }
}

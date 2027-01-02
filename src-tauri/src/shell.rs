//! Desktop shell: tray icon, global hotkey and the floating read-along window.
use crate::app::AppCtx;
use crate::commands::{nudge_track_offset_inner, set_mode_inner, toggle_hidden_inner, toggle_mode_inner, HIDDEN_TRACKS_EVENT};
use crate::settings::Mode;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show / Hide", true, None::<&str>)?;
    let focus = MenuItem::with_id(app, "mode-focus", "Focus", true, None::<&str>)?;
    let widget = MenuItem::with_id(app, "mode-widget", "Widget", true, None::<&str>)?;
    let modes = Submenu::with_items(app, "Overlay mode", true, &[&focus, &widget])?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit OpenMusix", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &modes, &sep, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("OpenMusix")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let ctx = app.state::<Arc<AppCtx>>();
            match ev.id().as_ref() {
                "show" => toggle_main(app),
                "mode-focus" => drop(set_mode_inner(&ctx, Mode::Focus)),
                "mode-widget" => drop(set_mode_inner(&ctx, Mode::Widget)),
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                toggle_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleMode,
    NudgeEarlier,
    NudgeLater,
    ToggleHidden,
}

/// Register first so a conflict leaves the old binding working. Empty means disabled.
fn replace_hotkey(
    previous: Option<&str>,
    accel: &str,
    is_registered: impl FnOnce(Shortcut) -> Result<bool, String>,
    register: impl FnOnce(Shortcut) -> Result<(), String>,
    mut unregister: impl FnMut(Shortcut) -> Result<(), String>,
) -> Result<(), String> {
    let next = if accel.is_empty() { None } else { Some(accel.parse::<Shortcut>().map_err(|e| e.to_string())?) };
    let old = previous.filter(|p| !p.is_empty()).and_then(|p| p.parse::<Shortcut>().ok());
    if old == next {
        if let Some(key) = next
            && !is_registered(key)? { register(key)?; }
        return Ok(());
    }
    if let Some(key) = next { register(key)?; }
    if let Some(key) = old
        && let Err(e) = unregister(key) {
            if let Some(key) = next { let _ = unregister(key); }
            return Err(e);
        }
    Ok(())
}

fn registered_for_action(registered: bool, owner: Option<HotkeyAction>, action: HotkeyAction) -> Result<bool, String> {
    if registered && owner != Some(action) {
        return Err("Shortcut is already assigned in OpenMusix.".into());
    }
    Ok(registered)
}

pub fn register_hotkey(app: &AppHandle, previous: Option<&str>, accel: &str, action: HotkeyAction) -> Result<(), String> {
    let gs = app.global_shortcut();
    app.manage(Mutex::<HashMap<u32, HotkeyAction>>::default());
    let owners = app.state::<Mutex<HashMap<u32, HotkeyAction>>>();
    replace_hotkey(previous, accel, |key| {
        registered_for_action(gs.is_registered(key), owners.lock().expect("hotkey owners").get(&key.id()).copied(), action)
    }, |key| {
        if gs.is_registered(key) {
            return Err("Shortcut is already assigned in OpenMusix.".into());
        }
        gs.on_shortcut(key, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let ctx = app.state::<Arc<AppCtx>>();
                let result = match action {
                    HotkeyAction::ToggleMode => toggle_mode_inner(&ctx).map(|_| ()),
                    // Positive offsets show lyrics earlier, matching the panel timing controls.
                    HotkeyAction::NudgeEarlier => nudge_track_offset_inner(&ctx, 100).map(|_| ()),
                    HotkeyAction::NudgeLater => nudge_track_offset_inner(&ctx, -100).map(|_| ()),
                    HotkeyAction::ToggleHidden => toggle_hidden_inner(&ctx).map(|list| {
                        if let Some(list) = list { let _ = app.emit(HIDDEN_TRACKS_EVENT, list); }
                    }),
                };
                if let Err(e) = result { tracing::warn!("hotkey action failed: {e}"); }
            }
        }).map_err(|e| e.to_string())?;
        owners.lock().expect("hotkey owners").insert(key.id(), action);
        Ok(())
    }, |key| {
        if gs.is_registered(key) { gs.unregister(key).map_err(|e| e.to_string())?; }
        owners.lock().expect("hotkey owners").remove(&key.id());
        Ok(())
    })
}

fn floating_url(mut url: url::Url, port: u16) -> url::Url {
    url.set_query(Some(&format!("float=1&port={port}")));
    url
}

/// Reconnect the existing window without queuing its destruction.
pub fn refresh_floating_window(app: &AppHandle, port: u16) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("float") {
        w.navigate(floating_url(w.url()?, port))?;
    }
    Ok(())
}

/// Show or close the always-on-top transparent read-along window.
pub fn floating_window(app: &AppHandle, on: bool, port: u16) -> tauri::Result<()> {
    let existing = app.get_webview_window("float");
    match (on, existing) {
        (true, Some(w)) => w.show(),
        (true, None) => {
            let url = WebviewUrl::App(format!("overlay.html?float=1&port={port}").into());
            WebviewWindowBuilder::new(app, "float", url)
                .title("OpenMusix Lyrics")
                .inner_size(520.0, 260.0)
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(true)
                .build()
                .map(|_| ())
        }
        (false, Some(w)) => {
            use tauri_plugin_window_state::{AppHandleExt, StateFlags};
            let _ = app.save_window_state(StateFlags::POSITION | StateFlags::SIZE);
            w.close()
        }
        (false, None) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test] fn floating_port_navigation_keeps_the_app_origin_and_path() {
        for current in [
            "http://tauri.localhost/overlay.html?float=1&port=7878",
            "tauri://localhost/overlay.html?float=1&port=7878",
            "http://localhost:1420/overlay.html?float=1&port=7878",
        ] {
            let old = url::Url::parse(current).unwrap();
            let next = floating_url(old.clone(), 9000);
            assert_eq!(&next[..url::Position::BeforePath], &old[..url::Position::BeforePath]);
            assert_eq!(next.path(), old.path());
            assert_eq!(next.query(), Some("float=1&port=9000"));
        }
    }

    #[test] fn recorder_arrow_and_numpad_strings_parse() {
        let keys = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].map(String::from)
            .into_iter().chain((0..=9).map(|n| format!("Numpad{n}")));
        for key in keys {
            let accel = format!("Ctrl+Alt+{key}");
            assert!(accel.parse::<Shortcut>().is_ok(), "{accel}");
        }
    }

    #[test] fn unchanged_unregistered_shortcut_retries_registration() {
        let mut registered = false;
        replace_hotkey(Some("Ctrl+Alt+F7"), "Ctrl+Alt+F7", |_| Ok(false),
            |_| { registered = true; Ok(()) }, |_| panic!("same binding must not be removed")).unwrap();
        assert!(registered);
    }

    #[test] fn unchanged_shortcut_must_belong_to_the_same_action() {
        for owner in [Some(HotkeyAction::NudgeLater), None] {
            let result = replace_hotkey(Some("Ctrl+Alt+F7"), "Ctrl+Alt+F7",
                |_| registered_for_action(true, owner, HotkeyAction::ToggleMode),
                |_| panic!("occupied key must not register"), |_| panic!("occupied key must not unregister"));
            assert_eq!(result, Err("Shortcut is already assigned in OpenMusix.".into()));
        }
        replace_hotkey(Some("Ctrl+Alt+F7"), "Ctrl+Alt+F7",
            |_| registered_for_action(true, Some(HotkeyAction::ToggleMode), HotkeyAction::ToggleMode),
            |_| panic!("owned key must not register"), |_| panic!("owned key must not unregister")).unwrap();
    }

    #[test] fn failed_registration_keeps_old_binding() {
        let removed = RefCell::new(Vec::new());
        let r = replace_hotkey(Some("Ctrl+Alt+L"), "Ctrl+Alt+F7", |_| Ok(true),
            |_| Err("already registered".into()), |key| { removed.borrow_mut().push(key); Ok(()) });
        assert_eq!(r, Err("already registered".into()));
        assert!(removed.borrow().is_empty());
    }
    #[test] fn replacement_registers_before_removing_and_can_disable() {
        let calls = RefCell::new(Vec::new());
        replace_hotkey(Some("Ctrl+Alt+L"), "Ctrl+Alt+F7", |_| Ok(true),
            |_| { calls.borrow_mut().push("register"); Ok(()) },
            |_| { calls.borrow_mut().push("unregister"); Ok(()) }).unwrap();
        assert_eq!(*calls.borrow(), ["register", "unregister"]);
        calls.borrow_mut().clear();
        replace_hotkey(Some("Ctrl+Alt+F7"), "", |_| Ok(true),
            |_| panic!("empty shortcuts must not register"),
            |_| { calls.borrow_mut().push("unregister"); Ok(()) }).unwrap();
        assert_eq!(*calls.borrow(), ["unregister"]);
    }
    #[test] fn equivalent_or_invalid_shortcuts_do_not_remove_old_binding() {
        replace_hotkey(Some("Ctrl+Alt+L"), "Control+Alt+KeyL", |_| Ok(true),
            |_| panic!("equivalent shortcut"), |_| panic!("equivalent shortcut")).unwrap();
        assert!(replace_hotkey(Some("Ctrl+Alt+L"), "not a shortcut", |_| Ok(true),
            |_| panic!("invalid shortcut"), |_| panic!("invalid shortcut")).is_err());
    }
    #[test] fn failed_removal_discards_new_binding() {
        let old = "Ctrl+Alt+L".parse::<Shortcut>().unwrap();
        let new = "Ctrl+Alt+F7".parse::<Shortcut>().unwrap();
        let removed = RefCell::new(Vec::new());
        assert!(replace_hotkey(Some("Ctrl+Alt+L"), "Ctrl+Alt+F7", |_| Ok(true), |_| Ok(()), |key| {
            removed.borrow_mut().push(key);
            if key == old { Err("cannot remove".into()) } else { Ok(()) }
        }).is_err());
        assert_eq!(*removed.borrow(), [old, new]);
    }
}

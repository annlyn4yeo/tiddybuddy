//! Running quietly without a window, for "Keep it tidy" (PLAN.md, phase 10).
//!
//! Three things live here: opening the window (again), the small icon by the
//! clock, and the silent notification whose click opens a folder's plan.
//! Nothing here moves a file: a notification only ever leads to the preview.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;

/// How Windows starts us at sign-in: run, but don't open a window.
pub const BACKGROUND_ARG: &str = "--background";

/// The window's name in tauri.conf.json (Tauri's default).
const MAIN_WINDOW: &str = "main";

/// Tells an open page that `folder_to_open` has something for it.
const OPEN_FOLDER_EVENT: &str = "open-folder";

/// The key a notification carries its folder under.
const FOLDER_KEY: &str = "folder";

#[derive(Default)]
pub struct Background {
    /// Stay alive after the window closes. Off means the app behaves as it always
    /// has: closing the window quits.
    keep_running: AtomicBool,
    /// The folder a clicked notification was about, until the page picks it up.
    folder_to_open: Mutex<Option<String>>,
}

impl Background {
    fn keeps_running(&self) -> bool {
        self.keep_running.load(Ordering::Relaxed)
    }
}

/// Was this copy started by Windows at sign-in?
fn started_quietly(args: &[String]) -> bool {
    args.iter().any(|arg| arg == BACKGROUND_ARG)
}

/// First start: the tray icon and click handling if we're staying around, then the
/// window (unless Windows started us).
pub fn start(app: &App) -> tauri::Result<()> {
    let background = app.state::<Background>();
    // Until folders can be kept tidy (step 3), only the test build stays in the background.
    background.keep_running.store(cfg!(feature = "proof"), Ordering::Relaxed);

    if background.keeps_running() {
        add_tray_icon(app)?;
        listen_for_clicks(app.handle());
    }

    let quiet = started_quietly(&std::env::args().collect::<Vec<_>>());
    if !quiet {
        open_window(app.handle())?;
    } else if !background.keeps_running() {
        app.handle().exit(0); // started for nothing: no folder is being kept tidy
    }
    Ok(())
}

/// Someone started tiddybuddy while it was already running: show the running one.
pub fn second_copy_started(app: &AppHandle, args: Vec<String>) {
    if !started_quietly(&args) {
        open_window_soon(app);
    }
}

/// With no window left, Tauri quits. Stay instead while there's something to watch.
/// `code` is only set when we asked to quit ourselves (the tray's Quit), so that always works.
pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    if let RunEvent::ExitRequested { code: None, api, .. } = event
        && app.state::<Background>().keeps_running()
    {
        api.prevent_exit();
    }
}

/// Bring the window to the front, making a new one if it was closed. (It really is
/// closed in the background, not hidden: the window is what uses the memory.)
fn open_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    // Starts hidden and is shown once drawn, by `on_page_load` in lib.rs.
    WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
    Ok(())
}

/// `open_window` for code running on the main thread. Building a window waits for the
/// main thread, so doing it there directly would wait for itself forever.
fn open_window_soon(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = open_window(&app) {
            eprintln!("couldn't open the window: {e}");
        }
    });
}

fn add_tray_icon(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open tiddybuddy", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open])?;
    #[cfg(feature = "proof")]
    proof::add_items(app, &menu)?;
    menu.append(&quit)?;

    let mut tray = TrayIconBuilder::new()
        .tooltip("tiddybuddy")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open_window_soon(app),
            "quit" => app.exit(0),
            #[cfg(feature = "proof")]
            other => proof::on_menu(app, other),
            #[cfg(not(feature = "proof"))]
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open_window_soon(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?; // Tauri keeps it alive from here on
    Ok(())
}

/// Silent (the plugin is, unless given a sound). Windows only reports a click while the
/// notification is on screen, not once it's in the notification centre, so the app must
/// never rely on it being clicked.
#[cfg_attr(not(feature = "proof"), allow(dead_code))] // the timer that calls it comes in step 3
fn notify(app: &AppHandle, title: &str, body: &str, folder: &str) -> Result<(), tauri_plugin_notification::Error> {
    app.notification().builder().title(title).body(body).extra(FOLDER_KEY, folder).show()
}

fn listen_for_clicks(app: &AppHandle) {
    let handle = app.clone();
    // Runs on a background thread, so opening the window directly is fine.
    let _ = app.notification().on_action(move |action| {
        let folder = action.notification().and_then(|n| n.extra().get(FOLDER_KEY)?.as_str().map(str::to_owned));
        *handle.state::<Background>().folder_to_open.lock().expect("folder mutex poisoned") = folder;
        if let Err(e) = open_window(&handle) {
            eprintln!("couldn't open the window: {e}");
        }
        // A page that's already open hears this; a new one asks when it's ready.
        let _ = handle.emit(OPEN_FOLDER_EVENT, ());
    });
}

/// The folder a clicked notification was about, once. The page then scans it like any
/// other folder, safety check included.
#[tauri::command]
pub fn folder_to_open(background: State<'_, Background>) -> Option<String> {
    background.folder_to_open.lock().expect("folder mutex poisoned").take()
}

/// Extra menu items for the step 1 test build (`--features proof`). Never in a release.
#[cfg(feature = "proof")]
mod proof {
    use tauri::menu::{CheckMenuItem, Menu, MenuItem};
    use tauri::{App, AppHandle, Wry};
    use tauri_plugin_autostart::ManagerExt;

    /// The copy of the test files that `npm run make-fixtures` writes outside the repo.
    const TEST_FOLDER: &str = r"C:\tiddybuddy-test-playground\Downloads";

    pub fn add_items(app: &App, menu: &Menu<Wry>) -> tauri::Result<()> {
        let on = app.autolaunch().is_enabled().unwrap_or(false);
        menu.append(&MenuItem::with_id(app, "test-notify", "Test: send a notification", true, None::<&str>)?)?;
        menu.append(&CheckMenuItem::with_id(app, "test-autostart", "Test: start with Windows", true, on, None::<&str>)?)
    }

    pub fn on_menu(app: &AppHandle, id: &str) {
        let result = match id {
            "test-notify" => super::notify(app, "Files to tidy in Downloads", "Click to see the plan. Nothing moves until you say so.", TEST_FOLDER)
                .map_err(|e| e.to_string()),
            "test-autostart" => {
                let start = app.autolaunch();
                match start.is_enabled() {
                    Ok(true) => start.disable(),
                    _ => start.enable(),
                }
                .map_err(|e| e.to_string())
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            eprintln!("{id}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_start_by_windows_is_quiet() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(started_quietly(&args(&["tiddybuddy.exe", "--background"])));
        assert!(!started_quietly(&args(&["tiddybuddy.exe"])));
        assert!(!started_quietly(&args(&["tiddybuddy.exe", r"C:\my--background"])));
    }
}

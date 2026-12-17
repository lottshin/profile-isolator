//! Native system tray / menu bar quick-launch integration.

use crate::engines;
use crate::profiles;
use std::fmt::Write as _;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

pub const TRAY_ID: &str = "main-tray";

const ID_SHOW: &str = "tray:show";
const ID_QUIT: &str = "tray:quit";
const ID_EMPTY: &str = "tray:empty";
const ID_LAUNCH_PREFIX: &str = "tray:launch:";

/// Encode UTF-8 text as lowercase hex for collision-free, delimiter-safe tray menu item IDs.
pub fn encode_hex(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Decode a hex string produced by [`encode_hex`] back into UTF-8.
pub fn decode_hex(s: &str) -> Option<String> {
    let (chunks, remainder) = s.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    let mut bytes = Vec::with_capacity(chunks.len());
    for &[hi_b, lo_b] in chunks {
        let hi = (hi_b as char).to_digit(16)? as u8;
        let lo = (lo_b as char).to_digit(16)? as u8;
        bytes.push((hi << 4) | lo);
    }
    String::from_utf8(bytes).ok()
}

fn parse_launch_menu_id(id: &str) -> Option<(String, String)> {
    let rest = id.strip_prefix(ID_LAUNCH_PREFIX)?;
    let (engine, hex_name) = rest.split_once(':')?;
    if engine.is_empty() || hex_name.is_empty() {
        return None;
    }
    let name = decode_hex(hex_name)?;
    Some((engine.to_string(), name))
}

/// Build the tray context menu listing all non-empty engines and their profiles for quick launch.
pub fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let show_item = MenuItem::with_id(app, ID_SHOW, "Open Profile Isolator", true, None::<&str>)?;
    menu.append(&show_item)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let mut total = 0usize;
    for engine in engines::engines() {
        let list = profiles::list_profiles(&engine.key).unwrap_or_default();
        if list.is_empty() {
            continue;
        }
        total += list.len();
        let sub = Submenu::new(app, format!("{} ({})", engine.label, list.len()), true)?;
        for profile in list {
            let item_id = format!(
                "{ID_LAUNCH_PREFIX}{}:{}",
                engine.key,
                encode_hex(&profile.name)
            );
            let item = MenuItem::with_id(app, item_id, &profile.name, true, None::<&str>)?;
            sub.append(&item)?;
        }
        menu.append(&sub)?;
    }

    if total == 0 {
        let empty = MenuItem::with_id(app, ID_EMPTY, "No profiles yet", false, None::<&str>)?;
        menu.append(&empty)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    let quit_item = MenuItem::with_id(app, ID_QUIT, "Quit Profile Isolator", true, None::<&str>)?;
    menu.append(&quit_item)?;
    Ok(menu)
}

/// Restore, unminimize, and focus the main application window if present.
pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[cfg(target_os = "linux")]
fn can_dlopen(name: &std::ffi::CStr) -> bool {
    use std::ffi::{c_char, c_int, c_void};

    const RTLD_LAZY: c_int = 1;
    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    // SAFETY: `name` is a valid NUL-terminated C string; non-null handles are closed immediately.
    let handle = unsafe { dlopen(name.as_ptr(), RTLD_LAZY) };
    if !handle.is_null() {
        unsafe {
            let _ = dlclose(handle);
        }
        return true;
    }
    false
}

/// Probe whether `libayatana-appindicator3.so.1` or `libappindicator3.so.1` can be loaded on Linux.
///
/// `libappindicator-sys 0.9` initializes a `Lazy<Library>` that calls `panic!()` (rather than
/// returning `Err`) when neither shared library is installed on minimal Linux desktops. Probing
/// `dlopen` up front lets us skip tray creation gracefully instead of aborting the app on startup.
#[cfg(target_os = "linux")]
fn linux_has_appindicator() -> bool {
    [c"libayatana-appindicator3.so.1", c"libappindicator3.so.1"]
        .into_iter()
        .any(can_dlopen)
}

/// Initialize the native tray icon and attach menu actions.
///
/// On Linux systems without an AppIndicator library or daemon, tray creation is skipped with a
/// stderr warning so the main window still opens normally.
pub fn init_tray(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    if !linux_has_appindicator() {
        eprintln!(
            "Warning: skipping system tray icon (neither libayatana-appindicator3.so.1 nor libappindicator3.so.1 is installed)"
        );
        return Ok(());
    }

    let menu = build_tray_menu(app)?;

    #[cfg(target_os = "macos")]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Profile Isolator")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            ID_SHOW => show_main_window(app),
            ID_QUIT => {
                app.exit(0);
            }
            other => {
                if let Some((engine, name)) = parse_launch_menu_id(other) {
                    std::thread::spawn(move || {
                        let _ = profiles::launch_profile(&engine, &name, None, true, vec![], None);
                    });
                }
            }
        });

    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);

    #[cfg(target_os = "linux")]
    if let Err(err) = builder.build(app) {
        eprintln!("Warning: failed to initialize system tray icon: {err}");
    }

    #[cfg(not(target_os = "linux"))]
    builder.build(app)?;

    Ok(())
}

/// Rebuild and swap the tray menu in place after profile additions, removals, renames, or reorders.
pub fn refresh_tray_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip_handles_ascii_spaces_colons_and_cjk() {
        for sample in [
            "work",
            "my profile 2",
            "org:team:prod",
            "团队-prod",
            "日本語 プロフィール",
            "mix: 中文 & emoji 🚀",
            "",
        ] {
            let encoded = encode_hex(sample);
            assert!(encoded.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(decode_hex(&encoded).as_deref(), Some(sample));
        }

        assert_eq!(decode_hex("abc"), None);
        assert_eq!(decode_hex("zzzz"), None);
        assert_eq!(decode_hex("fffe"), None);

        let id = format!("{ID_LAUNCH_PREFIX}codex:{}", encode_hex("团队:prod 1"));
        assert_eq!(
            parse_launch_menu_id(&id),
            Some(("codex".into(), "团队:prod 1".into()))
        );
        assert_eq!(parse_launch_menu_id("tray:show"), None);
        assert_eq!(parse_launch_menu_id("tray:launch:codex:"), None);
        assert_eq!(parse_launch_menu_id("tray:launch::abcd"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_dlopen_probe_distinguishes_present_and_absent_libraries() {
        assert!(can_dlopen(c"libc.so.6"));
        assert!(!can_dlopen(c"libnonexistent_profile_isolator_probe.so.999"));
        let _ = linux_has_appindicator();
    }
}

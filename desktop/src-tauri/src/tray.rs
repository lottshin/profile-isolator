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

/// Initialize the native tray icon and attach menu actions.
///
/// On headless Linux systems without an AppIndicator daemon, tray creation failure is logged
/// to stderr and ignored so the main window still opens normally.
pub fn init_tray(app: &AppHandle) -> tauri::Result<()> {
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
            ID_SHOW => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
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

    if let Err(err) = builder.build(app) {
        #[cfg(target_os = "linux")]
        {
            eprintln!("Warning: failed to initialize system tray icon: {err}");
            return Ok(());
        }
        #[cfg(not(target_os = "linux"))]
        {
            return Err(err);
        }
    }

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
}

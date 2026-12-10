#![windows_subsystem = "windows"]
//! SnazzAMP setup: one exe that installs the player for the current user
//! (no administrator rights needed) and, as "uninstall.exe --uninstall",
//! removes it again.
//!
//!   snazzamp-setup.exe              install, with questions
//!   snazzamp-setup.exe --silent     install without questions
//!   snazzamp-setup.exe --no-assoc   do not offer SnazzAMP for music files in Explorer
//!   snazzamp-setup.exe --update     what the player runs to update itself: no questions,
//!                                   waits for the player to close, then starts the new one
//!   uninstall.exe --uninstall [--silent]

use std::path::{Path, PathBuf};
use std::process::Command;

use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};
use winreg::RegKey;

const APP: &str = "SnazzAMP";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE: &[u8] = include_bytes!("../../target/release/snazzamp.exe");
/// the extra skins that come with the player
type SkinFiles = &'static [(&'static str, &'static [u8])];
const CARBON_RED: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Carbon Red/main.png")),
    ("colors.json", include_bytes!("../../skins/Carbon Red/colors.json")),
    ("eq.png", include_bytes!("../../skins/Carbon Red/eq.png")),
    ("pl.png", include_bytes!("../../skins/Carbon Red/pl.png")),
    ("radio.png", include_bytes!("../../skins/Carbon Red/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Carbon Red/handle_seek.png"),
    ),
    (
        "handle_vol.png",
        include_bytes!("../../skins/Carbon Red/handle_vol.png"),
    ),
    ("handle_eq.png", include_bytes!("../../skins/Carbon Red/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Carbon Red/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Carbon Red/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Carbon Red/rb_search.png")),
    (
        "rb_country.png",
        include_bytes!("../../skins/Carbon Red/rb_country.png"),
    ),
    ("rb_genre.png", include_bytes!("../../skins/Carbon Red/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Carbon Red/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Carbon Red/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Carbon Red/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Carbon Red/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Carbon Red/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Carbon Red/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Carbon Red/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Carbon Red/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Carbon Red/rb_radio_on.png"),
    ),
];
const NEON_GRID: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Neon Grid/main.png")),
    ("colors.json", include_bytes!("../../skins/Neon Grid/colors.json")),
    ("eq.png", include_bytes!("../../skins/Neon Grid/eq.png")),
    ("pl.png", include_bytes!("../../skins/Neon Grid/pl.png")),
    ("radio.png", include_bytes!("../../skins/Neon Grid/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Neon Grid/handle_seek.png"),
    ),
    ("handle_vol.png", include_bytes!("../../skins/Neon Grid/handle_vol.png")),
    ("handle_eq.png", include_bytes!("../../skins/Neon Grid/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Neon Grid/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Neon Grid/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Neon Grid/rb_search.png")),
    ("rb_country.png", include_bytes!("../../skins/Neon Grid/rb_country.png")),
    ("rb_genre.png", include_bytes!("../../skins/Neon Grid/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Neon Grid/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Neon Grid/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Neon Grid/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Neon Grid/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Neon Grid/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Neon Grid/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Neon Grid/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Neon Grid/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Neon Grid/rb_radio_on.png"),
    ),
];
const RETRO_HIFI: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Retro Hi-Fi/main.png")),
    ("colors.json", include_bytes!("../../skins/Retro Hi-Fi/colors.json")),
    ("eq.png", include_bytes!("../../skins/Retro Hi-Fi/eq.png")),
    ("pl.png", include_bytes!("../../skins/Retro Hi-Fi/pl.png")),
    ("radio.png", include_bytes!("../../skins/Retro Hi-Fi/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Retro Hi-Fi/handle_seek.png"),
    ),
    (
        "handle_vol.png",
        include_bytes!("../../skins/Retro Hi-Fi/handle_vol.png"),
    ),
    ("handle_eq.png", include_bytes!("../../skins/Retro Hi-Fi/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Retro Hi-Fi/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Retro Hi-Fi/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Retro Hi-Fi/rb_search.png")),
    (
        "rb_country.png",
        include_bytes!("../../skins/Retro Hi-Fi/rb_country.png"),
    ),
    ("rb_genre.png", include_bytes!("../../skins/Retro Hi-Fi/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Retro Hi-Fi/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Retro Hi-Fi/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Retro Hi-Fi/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Retro Hi-Fi/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Retro Hi-Fi/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Retro Hi-Fi/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Retro Hi-Fi/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Retro Hi-Fi/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Retro Hi-Fi/rb_radio_on.png"),
    ),
];
const CASSETTE: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Cassette/main.png")),
    ("colors.json", include_bytes!("../../skins/Cassette/colors.json")),
    ("eq.png", include_bytes!("../../skins/Cassette/eq.png")),
    ("pl.png", include_bytes!("../../skins/Cassette/pl.png")),
    ("radio.png", include_bytes!("../../skins/Cassette/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Cassette/handle_seek.png"),
    ),
    ("handle_vol.png", include_bytes!("../../skins/Cassette/handle_vol.png")),
    ("handle_eq.png", include_bytes!("../../skins/Cassette/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Cassette/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Cassette/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Cassette/rb_search.png")),
    ("rb_country.png", include_bytes!("../../skins/Cassette/rb_country.png")),
    ("rb_genre.png", include_bytes!("../../skins/Cassette/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Cassette/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Cassette/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Cassette/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Cassette/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Cassette/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Cassette/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Cassette/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Cassette/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Cassette/rb_radio_on.png"),
    ),
];
const TERMINAL: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Terminal/main.png")),
    ("colors.json", include_bytes!("../../skins/Terminal/colors.json")),
    ("eq.png", include_bytes!("../../skins/Terminal/eq.png")),
    ("pl.png", include_bytes!("../../skins/Terminal/pl.png")),
    ("radio.png", include_bytes!("../../skins/Terminal/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Terminal/handle_seek.png"),
    ),
    ("handle_vol.png", include_bytes!("../../skins/Terminal/handle_vol.png")),
    ("handle_eq.png", include_bytes!("../../skins/Terminal/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Terminal/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Terminal/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Terminal/rb_search.png")),
    ("rb_country.png", include_bytes!("../../skins/Terminal/rb_country.png")),
    ("rb_genre.png", include_bytes!("../../skins/Terminal/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Terminal/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Terminal/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Terminal/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Terminal/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Terminal/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Terminal/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Terminal/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Terminal/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Terminal/rb_radio_on.png"),
    ),
];

const BLOCK_WORLD: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Block World/main.png")),
    ("colors.json", include_bytes!("../../skins/Block World/colors.json")),
    ("eq.png", include_bytes!("../../skins/Block World/eq.png")),
    ("pl.png", include_bytes!("../../skins/Block World/pl.png")),
    ("radio.png", include_bytes!("../../skins/Block World/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Block World/handle_seek.png"),
    ),
    (
        "handle_vol.png",
        include_bytes!("../../skins/Block World/handle_vol.png"),
    ),
    ("handle_eq.png", include_bytes!("../../skins/Block World/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Block World/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Block World/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Block World/rb_search.png")),
    (
        "rb_country.png",
        include_bytes!("../../skins/Block World/rb_country.png"),
    ),
    ("rb_genre.png", include_bytes!("../../skins/Block World/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Block World/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Block World/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Block World/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Block World/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Block World/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Block World/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Block World/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Block World/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Block World/rb_radio_on.png"),
    ),
];

const VICE_SUNSET: SkinFiles = &[
    ("main.png", include_bytes!("../../skins/Vice Sunset/main.png")),
    ("colors.json", include_bytes!("../../skins/Vice Sunset/colors.json")),
    ("eq.png", include_bytes!("../../skins/Vice Sunset/eq.png")),
    ("pl.png", include_bytes!("../../skins/Vice Sunset/pl.png")),
    ("radio.png", include_bytes!("../../skins/Vice Sunset/radio.png")),
    (
        "handle_seek.png",
        include_bytes!("../../skins/Vice Sunset/handle_seek.png"),
    ),
    (
        "handle_vol.png",
        include_bytes!("../../skins/Vice Sunset/handle_vol.png"),
    ),
    ("handle_eq.png", include_bytes!("../../skins/Vice Sunset/handle_eq.png")),
    (
        "handle_scroll.png",
        include_bytes!("../../skins/Vice Sunset/handle_scroll.png"),
    ),
    ("icon.png", include_bytes!("../../skins/Vice Sunset/icon.png")),
    ("rb_search.png", include_bytes!("../../skins/Vice Sunset/rb_search.png")),
    (
        "rb_country.png",
        include_bytes!("../../skins/Vice Sunset/rb_country.png"),
    ),
    ("rb_genre.png", include_bytes!("../../skins/Vice Sunset/rb_genre.png")),
    (
        "rb_favorites.png",
        include_bytes!("../../skins/Vice Sunset/rb_favorites.png"),
    ),
    (
        "rb_favorites_down.png",
        include_bytes!("../../skins/Vice Sunset/rb_favorites_down.png"),
    ),
    ("rb_play.png", include_bytes!("../../skins/Vice Sunset/rb_play.png")),
    ("rb_add.png", include_bytes!("../../skins/Vice Sunset/rb_add.png")),
    ("rb_addall.png", include_bytes!("../../skins/Vice Sunset/rb_addall.png")),
    ("rb_menu.png", include_bytes!("../../skins/Vice Sunset/rb_menu.png")),
    ("rb_close.png", include_bytes!("../../skins/Vice Sunset/rb_close.png")),
    (
        "rb_radio_off.png",
        include_bytes!("../../skins/Vice Sunset/rb_radio_off.png"),
    ),
    (
        "rb_radio_on.png",
        include_bytes!("../../skins/Vice Sunset/rb_radio_on.png"),
    ),
];
const SKINS: &[(&str, SkinFiles)] = &[
    ("Carbon Red", CARBON_RED),
    ("Neon Grid", NEON_GRID),
    ("Retro Hi-Fi", RETRO_HIFI),
    ("Cassette", CASSETTE),
    ("Terminal", TERMINAL),
    ("Block World", BLOCK_WORLD),
    ("Vice Sunset", VICE_SUNSET),
];
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SnazzAMP";

const PROGID: &str = "SnazzAMP.File";
/// file types SnazzAMP is offered for
const TYPES: &[&str] = &[
    "mp3", "mp2", "wav", "flac", "ogg", "oga", "m4a", "m4b", "aac", "aif", "aiff", "mka", "mid", "midi", "m3u", "m3u8",
    "pls",
];
const ADD_VERB: &str = "SnazzAMP.Enqueue";
const PLAY_VERB: &str = "SnazzAMP.Play";

/// Offers SnazzAMP for music files: in "Open with", and as "Add to SnazzAMP
/// playlist" in the right-click menu.  Which program opens a type by default
/// stays the user's choice; Windows does not let a program take that.
fn associate(exe: &Path) -> Result<(), String> {
    let (classes, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Classes")
        .map_err(|e| e.to_string())?;
    let set = |path: &str, name: &str, value: &str| -> Result<(), String> {
        let (k, _) = classes.create_subkey(path).map_err(|e| e.to_string())?;
        k.set_value(name, &value).map_err(|e| e.to_string())
    };
    let exe = exe.display().to_string();
    let open = format!("\"{exe}\" \"%1\"");
    let add = format!("\"{exe}\" --enqueue \"%1\"");
    let icon = format!("\"{exe}\",0");
    let verb = |path: &str, label: &str, command: &str| -> Result<(), String> {
        set(path, "", label)?;
        set(path, "Icon", &icon)?;
        set(&format!(r"{path}\command"), "", command)
    };
    set(PROGID, "", "SnazzAMP music file")?;
    set(&format!(r"{PROGID}\DefaultIcon"), "", &icon)?;
    verb(&format!(r"{PROGID}\shell\open"), "Play in SnazzAMP", &open)?;
    let app = r"Applications\snazzamp.exe";
    set(app, "FriendlyAppName", APP)?;
    set(&format!(r"{app}\shell\open\command"), "", &open)?;
    for t in TYPES {
        set(&format!(r".{t}\OpenWithProgids"), PROGID, "")?;
        set(&format!(r"{app}\SupportedTypes"), &format!(".{t}"), "")?;
        let path = format!(r"SystemFileAssociations\.{t}\shell\{ADD_VERB}");
        verb(&path, "Add to SnazzAMP playlist", &add)?;
    }
    verb(&format!(r"Directory\shell\{PLAY_VERB}"), "Play in SnazzAMP", &open)?;
    verb(
        &format!(r"Directory\shell\{ADD_VERB}"),
        "Add to SnazzAMP playlist",
        &add,
    )
}

fn unassociate() {
    let Ok(classes) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Classes", KEY_ALL_ACCESS)
    else {
        return;
    };
    let _ = classes.delete_subkey_all(PROGID);
    let _ = classes.delete_subkey_all(r"Applications\snazzamp.exe");
    let _ = classes.delete_subkey_all(format!(r"Directory\shell\{PLAY_VERB}"));
    let _ = classes.delete_subkey_all(format!(r"Directory\shell\{ADD_VERB}"));
    for t in TYPES {
        let _ = classes.delete_subkey_all(format!(r"SystemFileAssociations\.{t}\shell\{ADD_VERB}"));
        if let Ok(k) = classes.open_subkey_with_flags(format!(r".{t}\OpenWithProgids"), KEY_ALL_ACCESS) {
            let _ = k.delete_value(PROGID);
        }
    }
}

fn env_dir(name: &str) -> Result<PathBuf, String> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .ok_or(format!("%{name}% is not set"))
}

fn install_dir() -> Result<PathBuf, String> {
    Ok(env_dir("LOCALAPPDATA")?.join("Programs").join(APP))
}

fn start_menu_link() -> Result<PathBuf, String> {
    Ok(env_dir("APPDATA")?
        .join(r"Microsoft\Windows\Start Menu\Programs")
        .join(format!("{APP}.lnk")))
}

/// The desktop may live in OneDrive; take the first folder that exists.
fn desktop_link() -> Option<PathBuf> {
    let home = env_dir("USERPROFILE").ok()?;
    let mut places = vec![home.join("Desktop")];
    if let Ok(one) = env_dir("OneDrive") {
        places.insert(0, one.join("Desktop"));
    }
    places
        .into_iter()
        .find(|p| p.is_dir())
        .map(|p| p.join(format!("{APP}.lnk")))
}

fn ask(text: &str, buttons: MessageButtons) -> MessageDialogResult {
    MessageDialog::new()
        .set_title(format!("{APP} Setup"))
        .set_description(text)
        .set_buttons(buttons)
        .show()
}

fn fail(silent: bool, text: &str) -> ! {
    if !silent {
        MessageDialog::new()
            .set_title(format!("{APP} Setup"))
            .set_level(MessageLevel::Error)
            .set_description(text)
            .show();
    }
    std::process::exit(1)
}

/// Writes the player; with `patient`, tries for a while, because the player
/// that asked for the update is still closing.
fn write_exe(exe: &Path, patient: bool) -> std::io::Result<()> {
    let tries = if patient { 60 } else { 1 };
    let mut last = Ok(());
    for k in 0..tries {
        if k > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        last = std::fs::write(exe, EXE);
        if last.is_ok() {
            break;
        }
    }
    last
}

/// Is SnazzAMP offered for music files in Explorer now?
fn associated() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(format!("Software\\Classes\\{PROGID}"))
        .is_ok()
}

fn install(assoc: bool, patient: bool) -> Result<PathBuf, String> {
    let dir = install_dir()?;
    let exe = dir.join("snazzamp.exe");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    write_exe(&exe, patient).map_err(|e| {
        format!(
            "Cannot write {}.\nIf SnazzAMP is running, close it and try again.\n\n{e}",
            exe.display()
        )
    })?;
    // a missing extra skin is not worth failing the installation
    for (name, files) in SKINS {
        let skin = dir.join("skins").join(name);
        if std::fs::create_dir_all(&skin).is_ok() {
            for (file, bytes) in *files {
                let _ = std::fs::write(skin.join(file), bytes);
            }
        }
    }
    // this very program is the uninstaller
    let uninstaller = dir.join("uninstall.exe");
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me != uninstaller {
        std::fs::copy(&me, &uninstaller).map_err(|e| format!("Cannot write {}: {e}", uninstaller.display()))?;
    }

    let link = |to: &Path| -> Result<(), String> {
        let sl = mslnk::ShellLink::new(&exe).map_err(|e| e.to_string())?;
        sl.create_lnk(to)
            .map_err(|e| format!("Cannot create {}: {e}", to.display()))
    };
    link(&start_menu_link()?)?;
    if let Some(d) = desktop_link() {
        // a missing desktop shortcut is not worth failing the installation
        let _ = link(&d);
    }

    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(UNINSTALL_KEY)
        .map_err(|e| e.to_string())?;
    let un = uninstaller.display().to_string();
    let set = |name: &str, value: &str| key.set_value(name, &value).map_err(|e| e.to_string());
    set("DisplayName", APP)?;
    set("DisplayVersion", VERSION)?;
    set("Publisher", "SnazzySoft")?;
    set("InstallLocation", &dir.display().to_string())?;
    set("DisplayIcon", &exe.display().to_string())?;
    set("UninstallString", &format!("\"{un}\" --uninstall"))?;
    set("QuietUninstallString", &format!("\"{un}\" --uninstall --silent"))?;
    let size_kb = ((EXE.len() as u64 * 2) / 1024) as u32;
    for (name, value) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size_kb)] {
        key.set_value(name, &value).map_err(|e| e.to_string())?;
    }
    if assoc {
        associate(&exe)?;
    }
    Ok(exe)
}

fn uninstall(silent: bool) -> Result<(), String> {
    let dir = install_dir()?;
    let _ = std::fs::remove_file(start_menu_link()?);
    if let Some(d) = desktop_link() {
        let _ = std::fs::remove_file(d);
    }
    let exe = dir.join("snazzamp.exe");
    if exe.exists() {
        std::fs::remove_file(&exe).map_err(|e| {
            format!(
                "Cannot remove {}.\nIf SnazzAMP is running, close it and try again.\n\n{e}",
                exe.display()
            )
        })?;
    }
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(UNINSTALL_KEY);
    unassociate();
    if !silent {
        let settings = env_dir("APPDATA")?.join(APP);
        if settings.exists()
            && ask(
                "Also remove your SnazzAMP settings and saved playlist?",
                MessageButtons::YesNo,
            ) == MessageDialogResult::Yes
        {
            let _ = std::fs::remove_dir_all(settings);
        }
    }
    // A running exe cannot delete itself: a hidden command does it a moment later.
    let script = format!("ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display());
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Command::new("cmd")
        .raw_arg("/c")
        .raw_arg(script)
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).map(|a| a.to_lowercase()).collect();
    let silent = args.iter().any(|a| a == "--silent" || a == "/s");
    if args.iter().any(|a| a == "--uninstall") {
        if !silent
            && ask(&format!("Remove {APP} from this computer?"), MessageButtons::OkCancel) != MessageDialogResult::Ok
        {
            return;
        }
        match uninstall(silent) {
            Ok(()) if silent => {}
            Ok(()) => {
                ask(&format!("{APP} was removed."), MessageButtons::Ok);
            }
            Err(e) => fail(silent, &e),
        }
        return;
    }

    // asked for by the player itself: no questions, the Explorer choice stays
    // as it is, and the new player starts when it is in place
    if args.iter().any(|a| a == "--update") {
        match install(associated(), true) {
            Ok(exe) => {
                let _ = Command::new(exe).spawn();
            }
            Err(e) => fail(false, &e),
        }
        return;
    }

    let dir = install_dir().unwrap_or_else(|e| fail(silent, &e));
    if !silent {
        let text = format!(
            "Install {APP} {VERSION}?\n\nIt goes to:\n{}\n\nOnly your own Windows account is changed; no administrator rights are needed.",
            dir.display()
        );
        if ask(&text, MessageButtons::OkCancel) != MessageDialogResult::Ok {
            return;
        }
    }
    let mut assoc = !args.iter().any(|a| a == "--no-assoc");
    if assoc && !silent {
        let text = "Offer SnazzAMP for music files in Explorer?\n\nThis adds SnazzAMP to \"Open with\" and puts \"Add to SnazzAMP playlist\" into the right-click menu of music files and folders. The program that opens your music by default is not changed.";
        assoc = ask(text, MessageButtons::YesNo) == MessageDialogResult::Yes;
    }
    match install(assoc, false) {
        Ok(_) if silent => {}
        Ok(exe) => {
            let text = format!("{APP} is installed.\nYou find it in the Start menu.\n\nStart it now?");
            if ask(&text, MessageButtons::YesNo) == MessageDialogResult::Yes {
                let _ = Command::new(exe).spawn();
            }
        }
        Err(e) => fail(silent, &e),
    }
}

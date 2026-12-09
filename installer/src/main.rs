#![windows_subsystem = "windows"]
//! SnazzAMP setup: one exe that installs the player for the current user
//! (no administrator rights needed) and, as "uninstall.exe --uninstall",
//! removes it again.
//!
//!   snazzamp-setup.exe              install, with questions
//!   snazzamp-setup.exe --silent     install without questions
//!   uninstall.exe --uninstall [--silent]

use std::path::{Path, PathBuf};
use std::process::Command;

use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const APP: &str = "SnazzAMP";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE: &[u8] = include_bytes!("../../target/release/snazzamp.exe");
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SnazzAMP";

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

fn install(silent: bool) -> Result<PathBuf, String> {
    let dir = install_dir()?;
    let exe = dir.join("snazzamp.exe");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    std::fs::write(&exe, EXE).map_err(|e| {
        format!(
            "Cannot write {}.\nIf SnazzAMP is running, close it and try again.\n\n{e}",
            exe.display()
        )
    })?;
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
    let _ = silent;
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
    match install(silent) {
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

//! Shortcuts to the app on the desktop and in the menu of programs.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{env, fs, io};

/// Where a shortcut can stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Desktop,
    /// The start menu of Windows, the menu of programs on Linux, the Applications folder of macOS.
    Menu,
}

impl Place {
    pub const ALL: [Place; 2] = [Place::Desktop, Place::Menu];

    pub fn from_name(name: &str) -> Option<Place> {
        match name {
            "desktop" => Some(Place::Desktop),
            "menu" => Some(Place::Menu),
            _ => None,
        }
    }
}

/// What a shortcut has to start.
pub struct Launcher {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Whether an installer has already put the app in the menu.
    pub in_menu: bool,
}

static LAUNCHER: OnceLock<Launcher> = OnceLock::new();

/// Says how the app was started, if that is not simply `owr app`. The first call counts.
pub fn set_launcher(launcher: Launcher) {
    let _ = LAUNCHER.set(launcher);
}

fn launcher() -> io::Result<&'static Launcher> {
    if LAUNCHER.get().is_none() {
        let args = vec!["app".into(), "--from-shortcut".into()];
        set_launcher(Launcher { program: env::current_exe()?, args, in_menu: false });
    }
    LAUNCHER.get().ok_or_else(|| io::Error::other("no program to start"))
}

/// The file of a shortcut, or `None` if this computer has no such place.
pub fn file(place: Place) -> Option<PathBuf> {
    match place {
        Place::Menu if launcher().ok()?.in_menu => None,
        Place::Menu => system::menu(),
        Place::Desktop => dirs::desktop_dir().filter(|d| d.is_dir()),
    }
    .map(|folder| folder.join(system::NAME))
}

pub fn exists(place: Place) -> Option<bool> {
    file(place).map(|f| fs::symlink_metadata(f).is_ok())
}

/// Puts a shortcut in its place, or renews it. `home` keeps the icon.
pub fn add(place: Place, home: &Path) -> io::Result<PathBuf> {
    let file = file(place).ok_or_else(|| io::Error::other("there is no such place on this computer"))?;
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    system::write(&file, launcher()?, home)?;
    Ok(file)
}

pub fn remove(place: Place) -> io::Result<Option<PathBuf>> {
    let Some(file) = file(place).filter(|f| fs::symlink_metadata(f).is_ok()) else { return Ok(None) };
    if file.is_dir() {
        fs::remove_dir_all(&file)?;
    } else {
        fs::remove_file(&file)?;
    }
    Ok(Some(file))
}

/// Lets the desktop show our name and icon for a window, which it knows by a name of its own.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn name_window(name: &str, home: &Path) -> io::Result<()> {
    let folder = system::menu().ok_or_else(|| io::Error::other("there is no menu"))?;
    fs::create_dir_all(&folder)?;
    let entry = system::entry(launcher()?, home)? + "NoDisplay=true\n";
    let file = folder.join(format!("{name}.desktop"));
    if fs::read_to_string(&file).is_ok_and(|kept| kept == entry) {
        return Ok(());
    }
    fs::write(file, entry)
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    pub const NAME: &str = "owrep.lnk";
    const NO_WINDOW: u32 = 0x0800_0000;
    // The values come in the environment, so nothing in a path can be taken for a command.
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
        $s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:OWREP_LINK); \
        $s.TargetPath = $env:OWREP_PROGRAM; $s.Arguments = $env:OWREP_ARGS; \
        $s.WorkingDirectory = $env:USERPROFILE; $s.IconLocation = $env:OWREP_ICON; \
        $s.Description = 'owrep'; $s.WindowStyle = 7; $s.Save()";

    pub fn menu() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"))
    }

    pub fn write(file: &Path, launcher: &Launcher, home: &Path) -> io::Result<()> {
        let icon = home.join("icon.ico");
        fs::create_dir_all(home)?;
        fs::write(&icon, include_bytes!("../../icons/icon.ico"))?;
        let args: Vec<_> = launcher.args.iter().map(|a| a.to_string_lossy()).collect();
        let done = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env("OWREP_LINK", file)
            .env("OWREP_PROGRAM", &launcher.program)
            .env("OWREP_ARGS", args.join(" "))
            .env("OWREP_ICON", icon)
            .creation_flags(NO_WINDOW)
            .output()?;
        match done.status.success() && file.is_file() {
            true => Ok(()),
            false => Err(io::Error::other(String::from_utf8_lossy(&done.stderr).trim().to_owned())),
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    pub const NAME: &str = "owrep.app";

    pub fn menu() -> Option<PathBuf> {
        dirs::home_dir().map(|d| d.join("Applications"))
    }

    /// A small program folder that starts ours.
    pub fn write(file: &Path, launcher: &Launcher, _home: &Path) -> io::Result<()> {
        let contents = file.join("Contents");
        fs::create_dir_all(contents.join("MacOS"))?;
        fs::create_dir_all(contents.join("Resources"))?;
        let quote = |s: &std::ffi::OsStr| format!("'{}'", s.to_string_lossy().replace('\'', r"'\''"));
        let words: Vec<String> = std::iter::once(quote(launcher.program.as_os_str()))
            .chain(launcher.args.iter().map(|a| quote(a)))
            .collect();
        let start = contents.join("MacOS/owrep");
        fs::write(&start, format!("#!/bin/sh\nexec {}\n", words.join(" ")))?;
        fs::set_permissions(&start, fs::Permissions::from_mode(0o755))?;
        fs::write(contents.join("Resources/icon.icns"), include_bytes!("../../icons/icon.icns"))?;
        let list = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>owrep</string>
<key>CFBundleIdentifier</key><string>com.openworldrepo.owrep.shortcut</string>
<key>CFBundleExecutable</key><string>owrep</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{}</string>
<key>LSArchitecturePriority</key><array><string>arm64</string><string>x86_64</string></array>
<key>LSUIElement</key><true/>
</dict></plist>
"#,
            env!("CARGO_PKG_VERSION")
        );
        fs::write(contents.join("Info.plist"), list)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    pub const NAME: &str = "owrep.desktop";

    pub fn menu() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("applications"))
    }

    /// A word of an Exec line, as the desktop entry specification wants it.
    fn quote(word: &std::ffi::OsStr) -> String {
        let mut out = String::from("\"");
        for c in word.to_string_lossy().chars() {
            match c {
                // The file itself takes one backslash of each pair away.
                '\\' => out.push_str(r"\\\\"),
                '"' | '`' | '$' => {
                    out.push_str(r"\\");
                    out.push(c);
                }
                '%' => out.push_str("%%"),
                _ => out.push(c),
            }
        }
        out + "\""
    }

    pub fn entry(launcher: &Launcher, home: &Path) -> io::Result<String> {
        let icon = home.join("icon.png");
        fs::create_dir_all(home)?;
        fs::write(&icon, include_bytes!("../../icons/icon.png"))?;
        let words: Vec<String> = std::iter::once(quote(launcher.program.as_os_str()))
            .chain(launcher.args.iter().map(|a| quote(a)))
            .collect();
        Ok(format!(
            "[Desktop Entry]\nType=Application\nVersion=1.0\nName=owrep\nGenericName=Digital library\n\
             GenericName[tr]=İslami kütüphane\nGenericName[ar]=مكتبة إسلامية\n\
             Comment=Search, read and export the written heritage of the world\n\
             Comment[tr]=İslami eserleri arayın, okuyun ve dışa aktarın\n\
             Exec={}\nIcon={}\nTerminal=false\nCategories=Education;Literature;\n\
             Keywords=islam;quran;hadith;kitap;library;\n",
            words.join(" "),
            icon.display()
        ))
    }

    pub fn write(file: &Path, launcher: &Launcher, home: &Path) -> io::Result<()> {
        let entry = entry(launcher, home)?;
        fs::write(file, entry)?;
        // File managers start a file on the desktop only if it may run; GNOME also wants it trusted.
        fs::set_permissions(file, fs::Permissions::from_mode(0o755))?;
        let quiet = |command: &mut Command| {
            let _ = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        };
        quiet(Command::new("gio").arg("set").arg(file).args(["metadata::trusted", "true"]));
        Ok(())
    }

    #[test]
    fn quotes_what_a_path_can_hold() {
        assert_eq!(quote("/home/a b/owr".as_ref()), "\"/home/a b/owr\"");
        assert_eq!(quote(r#"50% $x"y"#.as_ref()), r#""50%% \\$x\\"y""#);
    }
}

//! macOS: the always-on virtual display (ADR 0079). A Mac used only remotely without a
//! monitor gets its virtual display from a background process of the app, started by
//! launchd at login (a LaunchAgent), instead of from the sessions: it stays when the app is
//! closed, so the Mac always has a proper screen. The process keeps it at the size of the
//! preferences, also when it changes. A real display driver would need an Apple
//! entitlement (DriverKit), out of reach (ADR 0049 for Windows, whose driver is a real one).

use serde::Serialize;

/// The argument that makes the app this background process.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const ARG: &str = "--virtual-display";

#[derive(Debug, Clone, Serialize)]
pub struct AlwaysOn {
    /// Offered here: macOS, the full app, no built-in screen.
    pub supported: bool,
    /// The login item is there.
    pub installed: bool,
    /// The display exists now.
    pub running: bool,
}

#[cfg(target_os = "macos")]
pub use mac::{refresh, run, set, status};

#[cfg(not(target_os = "macos"))]
pub fn status() -> AlwaysOn {
    AlwaysOn {
        supported: false,
        installed: false,
        running: false,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set(_enabled: bool) -> Result<AlwaysOn, String> {
    Err("disponibile solo sul Mac".into())
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::Duration;

    use capture::virtual_display::{self, HEIGHT, SIZES, VirtualDisplay, WIDTH};

    use super::{ARG, AlwaysOn};
    use crate::store::Store;

    /// How often the process reads the preferences (a cached file check).
    const POLL: Duration = Duration::from_millis(400);

    fn identifier() -> String {
        crate::context().config().identifier.clone()
    }

    fn label() -> String {
        format!("{}.virtual-display", identifier())
    }

    fn plist_path() -> Option<PathBuf> {
        Some(
            dirs::home_dir()?
                .join("Library/LaunchAgents")
                .join(format!("{}.plist", label())),
        )
    }

    fn domain() -> String {
        // SAFETY: getuid has no preconditions.
        format!("gui/{}", unsafe { getuid() })
    }

    unsafe extern "C" {
        fn getuid() -> u32;
    }

    /// The login item for this app's executable and version: rewritten when either changes.
    fn plist() -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| format!("percorso dell'app: {e}"))?;
        let escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        Ok(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
    <string>{ARG}</string>
    <string>{version}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#,
            label = escape(&label()),
            exe = escape(&exe.to_string_lossy()),
            version = env!("CARGO_PKG_VERSION"),
        ))
    }

    fn launchctl(args: &[&str]) -> Result<(), String> {
        let out = Command::new("/bin/launchctl")
            .args(args)
            .output()
            .map_err(|e| format!("launchctl: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "launchctl {}: {}",
                args.first().unwrap_or(&""),
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }

    fn supported() -> bool {
        !crate::QUICK && !virtual_display::has_builtin()
    }

    pub fn status() -> AlwaysOn {
        AlwaysOn {
            supported: supported(),
            installed: plist_path().is_some_and(|p| p.exists()),
            running: virtual_display::always_on().is_some(),
        }
    }

    fn start(path: &std::path::Path) -> Result<(), String> {
        let domain = domain();
        // Gone first if it was loaded (an older version): bootstrap refuses a loaded label.
        let _ = launchctl(&["bootout", &format!("{domain}/{}", label())]);
        launchctl(&["bootstrap", &domain, &path.to_string_lossy()])
    }

    pub fn set(enabled: bool) -> Result<AlwaysOn, String> {
        let path = plist_path().ok_or("cartella utente non trovata")?;
        if enabled {
            if !supported() {
                return Err("serve un Mac senza schermo integrato".into());
            }
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&path, plist()?).map_err(|e| format!("{}: {e}", path.display()))?;
            start(&path)?;
            // The display shows up a moment later.
            for _ in 0..25 {
                if virtual_display::always_on().is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            tracing::info!("always-on virtual display installed");
        } else {
            let _ = launchctl(&["bootout", &format!("{}/{}", domain(), label())]);
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            tracing::info!("always-on virtual display removed");
        }
        Ok(status())
    }

    /// At app start: after an update (or a move of the app) the login item points at this
    /// executable and version again, and the process is started anew.
    pub fn refresh() {
        let Some(path) = plist_path().filter(|p| p.exists()) else {
            return;
        };
        let Ok(want) = plist() else { return };
        if std::fs::read_to_string(&path).is_ok_and(|have| have == want) {
            return;
        }
        let result = std::fs::write(&path, want)
            .map_err(|e| e.to_string())
            .and_then(|()| start(&path));
        match result {
            Ok(()) => tracing::info!("always-on virtual display updated"),
            Err(e) => tracing::warn!("always-on virtual display not updated: {e}"),
        }
    }

    fn data_dir() -> Option<PathBuf> {
        Some(dirs::data_dir()?.join(identifier()))
    }

    /// The background process: makes the display and keeps it as the preferences say until
    /// launchd stops it (the login item removed, or logout). Exit code 0 when there is
    /// nothing to do here (launchd does not start it again then).
    pub fn run() -> i32 {
        crate::init_logging_as(
            dirs::home_dir().map(|h| h.join("Library/Logs").join(identifier())),
            "kronos-virtual-display",
        );
        if crate::QUICK || virtual_display::has_builtin() {
            tracing::warn!("always-on virtual display not for a Mac with a built-in screen");
            return 0;
        }
        let store = Store::new(data_dir());
        let mut size = store
            .virtual_size()
            .filter(|s| SIZES.contains(s))
            .unwrap_or((WIDTH, HEIGHT));
        let screen = match VirtualDisplay::create_always_on(size) {
            Ok(screen) => screen,
            Err(e) => {
                tracing::error!("always-on virtual display not made: {e}");
                return 0;
            }
        };
        tracing::info!(id = screen.id(), ?size, "always-on virtual display ready");
        let mut main = false;
        loop {
            if !plist_path().is_some_and(|p| p.exists()) {
                tracing::info!("login item removed: always-on virtual display gone");
                return 0;
            }
            // A Mac used only remotely: the desktop lives on this display (ADR 0064). Tried
            // once (macOS undoes it only with the display).
            if !main && store.remote_only() {
                main = true;
                if let Err(e) = screen.take_over() {
                    tracing::warn!("always-on display not made the main one: {e}");
                }
            }
            // A size changed by a session comes back here when the session restores it
            // or the app quits: only the preferences change it for good.
            if let Some(want) = store.virtual_size().filter(|s| SIZES.contains(s))
                && want != size
            {
                match screen.set_size(want) {
                    Ok(()) => tracing::info!(?want, "always-on virtual display resized"),
                    Err(e) => tracing::warn!("always-on virtual display not resized: {e}"),
                }
                size = want;
            }
            std::thread::sleep(POLL);
        }
    }
}

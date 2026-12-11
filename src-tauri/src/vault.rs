//! Hands a saved file to Simple Vault, which adds it to a vault (unlocking it first if need be). A
//! running Simple Vault takes it over; otherwise one starts. The file itself is left as it is.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where Simple Vault is installed: a folder on PATH first (so that one can be chosen), then the usual places.
fn find() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "simple-vault.exe" } else { "simple-vault" };
    let var = |k| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
    let usual: Vec<PathBuf> = if cfg!(windows) {
        let local = var("LOCALAPPDATA");
        vec![
            local.join("Simple Vault").join(exe),
            local.join("Programs").join("Simple Vault").join(exe),
            var("ProgramFiles").join("Simple Vault").join(exe),
        ]
    } else if cfg!(target_os = "macos") {
        vec!["/Applications/Simple Vault.app/Contents/MacOS/simple-vault".into()]
    } else {
        vec!["/usr/bin/simple-vault".into(), "/usr/local/bin/simple-vault".into(), var("HOME").join(".local/bin/simple-vault")]
    };
    let on_path: Vec<PathBuf> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join(exe)).collect()).unwrap_or_default();
    on_path.into_iter().chain(usual).find(|p| p.is_absolute() && p.is_file())
}

/// Starts `program` on `file`, with `vars` (this app's environment) minus what belongs to this app's
/// AppImage: Simple Vault would take the AppImage for its own, and its libraries could break Simple Vault's.
fn command(program: &Path, file: &Path, vars: impl IntoIterator<Item = (OsString, OsString)>) -> Command {
    let mut command = Command::new(program);
    command.arg("--to-vault").arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let vars: Vec<_> = vars.into_iter().collect();
    let appdir = vars.iter().find(|(k, v)| k == "APPDIR" && !v.is_empty()).map(|(_, v)| v.to_string_lossy().into_owned());
    for (key, value) in vars {
        let inside = appdir.as_deref().is_some_and(|dir| value.to_string_lossy().contains(dir));
        if inside || ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "LD_LIBRARY_PATH", "LD_PRELOAD"].iter().any(|k| key == *k) {
            command.env_remove(key);
        }
    }
    command
}

pub fn send(file: &Path) -> Result<(), String> {
    let program = find()
        .ok_or("Simple Vault is not installed. Get it from github.com/fleetwoodjohnr/simple-vault/releases, or put it on your PATH.")?;
    let mut child = command(&program, file, std::env::vars_os()).spawn().map_err(|e| format!("Simple Vault did not start: {e}"))?;
    // It hands the file to a running copy and exits at once; collected so that it leaves no zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_it_with_the_file_and_without_this_apps_appimage() {
        let vars = [
            ("HOME", "/home/me"),
            ("APPDIR", "/tmp/.mount_x"),
            ("APPIMAGE", "/a.AppImage"),
            ("LD_LIBRARY_PATH", "/x"),
            ("GTK_PATH", "/tmp/.mount_x/lib"),
        ]
        .map(|(k, v)| (k.into(), v.into()));
        let c = command(Path::new("/usr/bin/simple-vault"), Path::new("/home/me/Downloads/IMG_0001.jpg"), vars);
        assert_eq!(c.get_args().collect::<Vec<_>>(), ["--to-vault", "/home/me/Downloads/IMG_0001.jpg"]);
        let removed: Vec<_> = c.get_envs().filter(|(_, v)| v.is_none()).map(|(k, _)| k.to_string_lossy().into_owned()).collect();
        assert_eq!(removed, ["APPDIR", "APPIMAGE", "GTK_PATH", "LD_LIBRARY_PATH"], "HOME is kept");
    }
}

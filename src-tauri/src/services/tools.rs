//! Finds the command-line programs the app relies on.

use std::env;
use std::path::PathBuf;

/// Hides the console window of started programs.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn on_path(file: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).map(|dir| dir.join(file)).find(|p| p.is_file())
}

fn under(var: &str, rest: &str) -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os(var)?).join(rest)).filter(|p| p.is_file())
}

pub fn has_npx() -> bool {
    on_path("npx.cmd").is_some()
}

pub fn vs_code() -> Option<PathBuf> {
    on_path("code.cmd")
        .or_else(|| under("LOCALAPPDATA", r"Programs\Microsoft VS Code\bin\code.cmd"))
        .or_else(|| under("ProgramFiles", r"Microsoft VS Code\bin\code.cmd"))
}

/// Git itself, or the copy that comes with GitHub Desktop.
pub fn git() -> Option<PathBuf> {
    on_path("git.exe").or_else(|| under("ProgramFiles", r"Git\cmd\git.exe")).or_else(github_desktop_git)
}

fn github_desktop_git() -> Option<PathBuf> {
    let root = PathBuf::from(env::var_os("LOCALAPPDATA")?).join("GitHubDesktop");
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("app-"))
        .map(|entry| entry.path().join(r"resources\app\git\cmd\git.exe"))
        .filter(|path| path.is_file())
        .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
}

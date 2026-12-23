use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use tokio::process::Command;

use crate::models::{ChangeMethod, Changes};
use crate::services::tools::{self, CREATE_NO_WINDOW};

const SKIP: [&str; 6] = ["node_modules", ".git", "dist", "out", ".wrangler", ".vite"];
/// Counting stops here; the interface shows it as "999+".
const LIMIT: usize = 999;
const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// Local changes that are not published yet. Git repositories with a commit ask git, other
/// folders count the files modified after `since`, the last publish.
pub async fn local_changes(folder: &Path, since: Option<DateTime<Utc>>) -> Changes {
    if let Some(git) = tools::git() {
        if let Some(count) = git_changes(&git, folder, since).await {
            return Changes { method: ChangeMethod::Git, count };
        }
    }
    let Some(since) = since else {
        return Changes { method: ChangeMethod::None, count: 0 };
    };
    let folder = folder.to_owned();
    let count = tokio::task::spawn_blocking(move || count_newer(&folder, since.into())).await;
    Changes { method: ChangeMethod::Mtime, count: count.unwrap_or(0) }
}

/// Uncommitted files plus files committed since the last publish. Files last modified before
/// that publish were already part of it. `None` when this is not a usable repository.
async fn git_changes(git: &Path, folder: &Path, since: Option<DateTime<Utc>>) -> Option<usize> {
    git_output(git, folder, &["rev-parse", "--verify", "HEAD"]).await?;
    let root = PathBuf::from(git_output(git, folder, &["rev-parse", "--show-toplevel"]).await?.trim());
    let status = git_output(git, folder, &["status", "--porcelain", "-z", "-uall", "--no-renames", "--", "."]).await?;
    let mut files: BTreeSet<String> =
        status.split('\0').filter_map(|entry| entry.get(3..)).map(str::to_owned).collect();
    let Some(since) = since else {
        return Some(files.len().min(LIMIT));
    };
    let after = format!("--since={}", since.to_rfc3339());
    let log = git_output(git, folder, &["log", &after, "--name-only", "--no-renames", "-z", "--pretty=format:", "--", "."]).await?;
    files.extend(log.split('\0').map(|name| name.trim_matches('\n').to_owned()).filter(|name| !name.is_empty()));
    let since = SystemTime::from(since);
    let changed = files.iter().filter(|name| is_newer(&root.join(name), since).unwrap_or(true));
    Some(changed.count().min(LIMIT))
}

async fn git_output(git: &Path, folder: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(git)
        .args(args)
        .current_dir(folder)
        // Never blocks other git programs working in the same folder.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(GIT_TIMEOUT, output).await.ok()?.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `None` when the file is gone.
fn is_newer(path: &Path, since: SystemTime) -> Option<bool> {
    Some(path.metadata().ok()?.modified().ok()? > since)
}

fn count_newer(folder: &Path, since: SystemTime) -> usize {
    let mut count = 0;
    let mut pending = vec![folder.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if !SKIP.iter().any(|skip| entry.file_name() == *skip) {
                    pending.push(entry.path());
                }
            } else if kind.is_file() && is_newer(&entry.path(), since) == Some(true) {
                count += 1;
                if count == LIMIT {
                    return count;
                }
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;
    use tempfile::tempdir;

    fn age(path: &Path, minutes: u64) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(minutes * 60)).unwrap();
    }

    #[tokio::test]
    async fn counts_newer_files_outside_git() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("old.txt"), "x").unwrap();
        age(&dir.path().join("old.txt"), 60);
        fs::write(dir.path().join("new.txt"), "x").unwrap();
        fs::create_dir(dir.path().join("node_modules")).unwrap();
        fs::write(dir.path().join("node_modules/n.js"), "x").unwrap();
        let since = Utc::now() - TimeDelta::minutes(10);
        let expected = Changes { method: ChangeMethod::Mtime, count: 1 };
        assert_eq!(local_changes(dir.path(), Some(since)).await, expected);
        assert_eq!(local_changes(dir.path(), None).await.method, ChangeMethod::None);
    }

    /// Skipped with a message when git is not installed.
    #[tokio::test]
    async fn counts_uncommitted_and_unpublished_commits() {
        let Some(git) = tools::git() else {
            eprintln!("git not found, test skipped");
            return;
        };
        let dir = tempdir().unwrap();
        let commit = ["-c", "user.name=t", "-c", "user.email=t@t.invalid", "commit", "-qm", "x"];
        git_output(&git, dir.path(), &["init", "-q"]).await.unwrap();
        for name in ["published.txt", "committed.txt"] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        age(&dir.path().join("published.txt"), 60);
        git_output(&git, dir.path(), &["add", "."]).await.unwrap();
        git_output(&git, dir.path(), &commit).await.unwrap();
        fs::write(dir.path().join("untracked file.txt"), "x").unwrap();

        let since = Utc::now() - TimeDelta::minutes(10);
        assert_eq!(git_changes(&git, dir.path(), Some(since)).await, Some(2));
        assert_eq!(git_changes(&git, dir.path(), None).await, Some(1));
    }
}

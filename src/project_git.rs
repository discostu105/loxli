//! A Lox Logic project in git: commit what a push, merge or save changed,
//! and push the commit. Shared by the CLI and the web UI.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use loxone_config::Project;

/// Run git in the project, output as it is.
pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "core.quotepath=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .output()
        .context("Cannot run git")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    String::from_utf8(out.stdout).context("git printed something other than text")
}

/// Commit what changed in the project, and files that may be `new`.
pub fn commit(root: &Path, new: &[PathBuf], message: &str) -> Result<()> {
    git(root, &["add", "--update", "--", "."])?;
    for path in new.iter().filter(|p| p.exists()) {
        // an ignored file is none of the repository's business
        let _ = git(root, &["add", "--", &path.to_string_lossy()]);
    }
    if git(root, &["diff", "--cached", "--quiet"]).is_ok() {
        return Ok(());
    }
    git(root, &["commit", "--quiet", "-m", message])?;
    Ok(())
}

/// Push the commit, when the branch has a remote.
#[cfg(feature = "web")]
pub fn publish(root: &Path) -> Result<()> {
    if git(root, &["rev-parse", "--abbrev-ref", "@{upstream}"]).is_err() {
        return Ok(());
    }
    git(root, &["push", "--quiet"]).context("The change is not on the git server yet")?;
    Ok(())
}

/// Stop unless `dir` is in a git repository: checked before a push or merge
/// that is to commit its result.
pub fn check_repository(dir: &Path) -> Result<()> {
    git(dir, &["rev-parse", "--git-dir"])
        .map(|_| ())
        .map_err(|_| anyhow::anyhow!("--commit: {} is not in a git repository.", dir.display()))
}

/// Commit what a verified push or a merge changed: the project's tracked
/// files, with the lock, lox.toml and the recorded rules' change time even
/// when they are new. The short hash of the commit, `None` when nothing
/// changed.
pub fn commit_project(
    project: &Project,
    project_file: &Path,
    message: &str,
) -> Result<Option<String>> {
    let root = &project.root;
    let head = || git(root, &["rev-parse", "--short", "HEAD"]).map(|h| h.trim().to_string());
    let before = head().ok();
    let new = [
        project.lock.clone(),
        project_file.to_path_buf(),
        root.join(crate::config_push::APP_CHANGES_FILE),
    ];
    commit(root, &new, message)?;
    let after = head()?;
    Ok((before.as_deref() != Some(after.as_str())).then_some(after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("lox.toml"),
            "base = \"backups/a.Loxone\"\nmodule = \"pages\"\nlock = \"p.lock.json\"\n",
        )
        .unwrap();
        fs::write(root.join(".gitignore"), "backups/\n").unwrap();
        fs::create_dir(root.join("pages")).unwrap();
        fs::write(root.join("pages/a.loxl"), "a\n").unwrap();
        git(root, &["init", "-q"]).unwrap();
        for (k, v) in [
            ("user.name", "Test"),
            ("user.email", "test@example.com"),
            ("core.autocrlf", "false"),
        ] {
            git(root, &["config", k, v]).unwrap();
        }
        git(root, &["add", "."]).unwrap();
        git(root, &["commit", "-q", "-m", "start"]).unwrap();
        dir
    }

    /// What a verified push leaves: a new base, a lock and the rules' change
    /// time written for the first time, a module edit that was pushed.
    #[test]
    fn a_push_is_committed_with_its_new_files() {
        let dir = repo();
        let root = dir.path();
        let file = root.join("lox.toml");
        fs::write(
            &file,
            "base = \"backups/b.Loxone\"\nmodule = \"pages\"\nlock = \"p.lock.json\"\n",
        )
        .unwrap();
        fs::write(root.join("p.lock.json"), "{}").unwrap();
        fs::write(root.join("autopilot.changed"), "1000\n").unwrap();
        fs::write(root.join("pages/a.loxl"), "b\n").unwrap();
        fs::create_dir(root.join("backups")).unwrap();
        fs::write(root.join("backups/b.Loxone"), "<C/>").unwrap();
        fs::write(root.join("notes.txt"), "not the project's").unwrap();
        let project = Project::load(&file).unwrap();

        let hash = commit_project(&project, &file, "Push verified").unwrap();

        let head = git(root, &["rev-parse", "--short", "HEAD"]).unwrap();
        assert_eq!(hash.as_deref(), Some(head.trim()));
        let files = git(root, &["show", "--name-only", "--format=%s", "HEAD"]).unwrap();
        assert_eq!(
            files.lines().collect::<Vec<_>>(),
            [
                "Push verified",
                "",
                "autopilot.changed",
                "lox.toml",
                "p.lock.json",
                "pages/a.loxl"
            ]
        );
        assert_eq!(commit_project(&project, &file, "again").unwrap(), None);
    }

    #[test]
    fn outside_a_repository_it_stops_first() {
        let dir = tempfile::tempdir().unwrap();
        let err = check_repository(dir.path()).unwrap_err();
        assert!(
            format!("{err}").contains("not in a git repository"),
            "{err}"
        );
        check_repository(repo().path()).unwrap();
    }
}

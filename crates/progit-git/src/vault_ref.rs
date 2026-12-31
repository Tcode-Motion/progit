//! Hidden Git ref storage (`refs/progit/vault`) for `.progit/` encrypted vaults.
//!
//! Stores encrypted `.progit/` snapshots on a dedicated orphan ref so:
//! - `main` (and any user branch) never contains `.progit/` files in its tree.
//! - User commit history on `main` stays completely clean.
//! - `refs/progit/vault` does not even appear in GitHub's normal Branches dropdown.
//!
//! Security note: hiding a ref is **usability only**, NOT a security boundary.
//! All vault contents remain encrypted client-side with `XChaCha20-Poly1305`.

use std::path::Path;
use std::process::Command;

use progit_core::{ProGitError, Result};

use crate::GitCli;

/// Default hidden Git ref storing encrypted `.progit/` vault snapshots.
pub const VAULT_GIT_REF: &str = "refs/progit/vault";

impl GitCli {
    /// Check (read-only) whether `remote` advertises `ref_name` (e.g. `refs/progit/vault`).
    pub fn remote_has_vault_ref(&self, remote_or_url: &str, ref_name: &str) -> bool {
        self.run(&["ls-remote", "--exit-code", remote_or_url, ref_name])
            .map(|o| o.success())
            .unwrap_or(false)
    }

    /// Commit ONLY the `.progit/` directory inside `repo_dir` onto the orphan Git ref
    /// `ref_name` using an isolated temporary index file (never touches `HEAD`, `main`,
    /// or the user's staging area), then non-force push `ref_name` to `remote`.
    ///
    /// Returns the created commit SHA.
    pub fn push_vault_ref(
        &self,
        repo_dir: &Path,
        remote: &str,
        ref_name: &str,
        commit_msg: &str,
    ) -> Result<String> {
        let vault_dir = repo_dir.join(".progit");
        if !vault_dir.is_dir() {
            return Err(ProGitError::Validation(
                "no .progit/ directory exists to commit".to_string(),
            ));
        }

        let resolved = self.discover()?;
        let tmp_index = tempfile::NamedTempFile::new()?;
        let tmp_index_path = tmp_index.path().to_path_buf();
        // Remove the empty placeholder file so `git` creates a valid binary index from scratch.
        let _ = std::fs::remove_file(&tmp_index_path);

        let clean_dir = progit_core::platform::clean_verbatim_path(repo_dir);
        let dir_s = clean_dir.to_string_lossy();

        // 1. Add `.progit` into the isolated temporary index (zero impact on real index, binary-safe).
        let add_out = Command::new(&resolved)
            .env("GIT_INDEX_FILE", &tmp_index_path)
            .args([
                "-c",
                "core.autocrlf=false",
                "-C",
                &dir_s,
                "add",
                "-f",
                "--",
                ".progit",
            ])
            .output()?;
        if !add_out.status.success() {
            return Err(ProGitError::Process(format!(
                "failed staging .progit/ into temp index: {}",
                String::from_utf8_lossy(&add_out.stderr).trim()
            )));
        }

        // 2. Write a tree object from the isolated index.
        let tree_out = Command::new(&resolved)
            .env("GIT_INDEX_FILE", &tmp_index_path)
            .args(["-C", &dir_s, "write-tree"])
            .output()?;
        if !tree_out.status.success() {
            return Err(ProGitError::Process(format!(
                "git write-tree failed: {}",
                String::from_utf8_lossy(&tree_out.stderr).trim()
            )));
        }
        let tree_sha = String::from_utf8_lossy(&tree_out.stdout).trim().to_string();

        // Clean up temp index file immediately.
        let _ = std::fs::remove_file(&tmp_index_path);

        // 3. Check if ref already exists to chain parent commit cleanly (enables non-force push).
        let parent_sha = self
            .run(&["-C", &dir_s, "rev-parse", "--verify", "--quiet", ref_name])
            .ok()
            .filter(|o| o.success())
            .map(|o| o.stdout.trim().to_string())
            .filter(|s| !s.is_empty());

        let mut commit_args = vec!["-C", &dir_s, "commit-tree", &tree_sha, "-m", commit_msg];
        if let Some(ref parent) = parent_sha {
            commit_args.push("-p");
            commit_args.push(parent);
        }
        let commit_out = self.run(&commit_args)?;
        if !commit_out.success() {
            return Err(ProGitError::Process(format!(
                "git commit-tree failed: {}",
                commit_out.combined_trimmed()
            )));
        }
        let commit_sha = commit_out.stdout.trim().to_string();

        // 4. Update local hidden ref `refs/progit/vault`.
        let upd_out = self.run(&["-C", &dir_s, "update-ref", ref_name, &commit_sha])?;
        if !upd_out.success() {
            return Err(ProGitError::Process(format!(
                "git update-ref failed: {}",
                upd_out.combined_trimmed()
            )));
        }

        // 5. Non-force push the hidden ref to `remote`.
        let refspec = format!("{commit_sha}:{ref_name}");
        let push_out = self.run(&["-C", &dir_s, "push", remote, &refspec])?;
        if !push_out.success() {
            return Err(ProGitError::Process(format!(
                "git push {remote} {ref_name} failed: {}",
                push_out.combined_trimmed()
            )));
        }

        Ok(commit_sha)
    }

    /// Fetch the hidden ref `ref_name` from `remote` and extract `.progit/` into `repo_dir`
    /// without modifying `HEAD`, `main`, or the user's staging area.
    pub fn fetch_vault_ref(&self, repo_dir: &Path, remote: &str, ref_name: &str) -> Result<bool> {
        let clean_dir = progit_core::platform::clean_verbatim_path(repo_dir);
        let dir_s = clean_dir.to_string_lossy();
        let refspec = format!("{ref_name}:{ref_name}");
        let fetch_out = self.run(&["-C", &dir_s, "fetch", remote, &refspec])?;
        if !fetch_out.success() {
            return Ok(false);
        }

        // Read tree from the hidden ref into an isolated index and check out `.progit/` only.
        let tmp_index = tempfile::NamedTempFile::new()?;
        let tmp_index_path = tmp_index.path().to_path_buf();
        let _ = std::fs::remove_file(&tmp_index_path);
        let resolved = self.discover()?;

        let read_out = Command::new(&resolved)
            .env("GIT_INDEX_FILE", &tmp_index_path)
            .args(["-C", &dir_s, "read-tree", ref_name])
            .output()?;
        if !read_out.status.success() {
            let _ = std::fs::remove_file(&tmp_index_path);
            return Err(ProGitError::Process(format!(
                "git read-tree {ref_name} failed: {}",
                String::from_utf8_lossy(&read_out.stderr).trim()
            )));
        }

        let co_out = Command::new(&resolved)
            .env("GIT_INDEX_FILE", &tmp_index_path)
            .args([
                "-c",
                "core.autocrlf=false",
                "-C",
                &dir_s,
                "checkout-index",
                "-a",
                "-f",
            ])
            .output()?;
        let _ = std::fs::remove_file(&tmp_index_path);
        if !co_out.status.success() {
            return Err(ProGitError::Process(format!(
                "git checkout-index failed: {}",
                String::from_utf8_lossy(&co_out.stderr).trim()
            )));
        }

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_vault_ref_keeps_main_clean_and_round_trips_on_fresh_clone() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("tempdir: {e}"),
        };
        let bare = dir.path().join("remote.git");
        let work = dir.path().join("work");
        let fresh = dir.path().join("fresh");
        assert!(std::fs::create_dir_all(&bare).is_ok());
        assert!(std::fs::create_dir_all(&work).is_ok());

        let git = GitCli::new("git");
        let bare_s = bare.to_string_lossy().into_owned();
        let work_s = work.to_string_lossy().into_owned();
        let fresh_s = fresh.to_string_lossy().into_owned();

        assert!(git.run(&["init", "--bare", "-b", "main", &bare_s]).is_ok());
        assert!(git.run(&["init", "-b", "main", &work_s]).is_ok());
        assert!(git
            .run(&["-C", &work_s, "config", "user.name", "Test"])
            .is_ok());
        assert!(git
            .run(&[
                "-C",
                &work_s,
                "config",
                "user.email",
                "test@example.invalid"
            ])
            .is_ok());
        assert!(git
            .run(&["-C", &work_s, "remote", "add", "origin", &bare_s])
            .is_ok());

        assert!(std::fs::write(work.join("main.rs"), "fn main() {}\n").is_ok());
        assert!(git.run(&["-C", &work_s, "add", "main.rs"]).is_ok());
        assert!(git.run(&["-C", &work_s, "commit", "-m", "initial"]).is_ok());
        assert!(git
            .run(&["-C", &work_s, "push", "-u", "origin", "main"])
            .is_ok());

        // Create a dummy encrypted `.progit/vault.json`.
        let vault_dir = work.join(".progit");
        assert!(std::fs::create_dir_all(&vault_dir).is_ok());
        assert!(std::fs::write(vault_dir.join("vault.json"), "{\"vault_id\":\"abc\"}\n").is_ok());

        assert!(!git.remote_has_vault_ref(&bare_s, VAULT_GIT_REF));
        let sha = match git.push_vault_ref(&work, "origin", VAULT_GIT_REF, "progit vault backup") {
            Ok(s) => s,
            Err(e) => panic!("push_vault_ref failed: {e}"),
        };
        assert!(!sha.is_empty());
        assert!(git.remote_has_vault_ref(&bare_s, VAULT_GIT_REF));

        // Confirm `main` still has only 1 commit and zero `.progit/` files.
        let count_out = git.run(&["-C", &work_s, "rev-list", "--count", "main"]);
        assert_eq!(
            count_out.ok().map(|o| o.stdout.trim().to_string()),
            Some("1".to_string())
        );
        let tree_out = git.run(&["-C", &work_s, "ls-tree", "-r", "--name-only", "main"]);
        assert_eq!(
            tree_out.ok().map(|o| o.stdout.trim().to_string()),
            Some("main.rs".to_string())
        );

        // Fresh clone has no `.progit/` until `fetch_vault_ref` restores it.
        assert!(git.run(&["clone", &bare_s, &fresh_s]).is_ok());
        assert!(!fresh.join(".progit/vault.json").exists());
        assert_eq!(
            git.fetch_vault_ref(&fresh, "origin", VAULT_GIT_REF).ok(),
            Some(true)
        );
        let fetched = std::fs::read_to_string(fresh.join(".progit/vault.json"));
        assert_eq!(fetched.ok().as_deref(), Some("{\"vault_id\":\"abc\"}\n"));
    }
}

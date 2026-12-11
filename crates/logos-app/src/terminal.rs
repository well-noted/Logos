//! Embedded terminal in the bottom panel.
//! Starts in the project folder with the user's shell, and passes the project's secrets in the
//! environment only when the user explicitly asks for them for that terminal.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use logos_project::{PROJECT_FILE, Project};
use serde::Serialize;

use crate::session::{AppError, AppResult};

const CWD_MARKER: &str = "__LOGOS_CWD__=";

#[derive(Default)]
pub struct Terminals {
    cwds: Mutex<HashMap<u64, PathBuf>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub cwd: PathBuf,
    pub shell: String,
    pub secret_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOutput {
    pub cwd: PathBuf,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub secrets_passed: Vec<String>,
}

pub fn default_shell() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "powershell.exe".into())
    } else {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/bin/sh".into())
    }
}

/// Names of secrets declared in `logos.toml` (required and optional) for `project_dir`.
pub fn declared_secret_names(project_dir: &Path) -> Vec<String> {
    if !project_dir.join(PROJECT_FILE).is_file() {
        return Vec::new();
    }
    let Ok(p) = Project::open(project_dir) else {
        return Vec::new();
    };
    let Ok(s) = p.secrets() else {
        return Vec::new();
    };
    let mut names = s.required;
    for opt in s.optional {
        if !names.contains(&opt) {
            names.push(opt);
        }
    }
    names
}

/// The project's declared secrets and the provider keys Logos knows (`ANTHROPIC_API_KEY` and
/// the like), which the app's own environment may hold.
fn secret_names(project_dir: &Path, provider_keys: &[String]) -> Vec<String> {
    let mut names = declared_secret_names(project_dir);
    for k in provider_keys {
        if !names.contains(k) {
            names.push(k.clone());
        }
    }
    names
}

/// Builds the environment overrides for a terminal command:
/// - When `with_secrets` is `false`, returns `(removed, added)` where `removed` lists every
///   declared project secret name (so even a secret present in the parent process's environment
///   is stripped) and `added` is empty.
/// - When `with_secrets` is `true`, resolves the project's declared secrets from the credential
///   store and returns them in `added`.
pub fn build_terminal_env(
    project_dir: &Path,
    provider_keys: &[String],
    passphrase: Option<&str>,
    with_secrets: bool,
) -> (Vec<String>, BTreeMap<String, String>) {
    let names = secret_names(project_dir, provider_keys);
    if !with_secrets {
        return (names, BTreeMap::new());
    }
    let project_id = Project::open(project_dir).ok().and_then(|p| p.id());
    let mut added = BTreeMap::new();
    // When the credential store can't be opened (locked, or no keyring), values from the
    // environment still count, as they do for runs.
    let store = crate::workspace::project::open_store(passphrase)
        .unwrap_or_else(|_| Box::new(logos_secrets::MemoryStore::default()));
    if let Ok(found) = logos_secrets::resolve(store.as_ref(), project_id.as_deref(), &names) {
        for (k, (v, _)) in found {
            added.insert(k, v.reveal().to_owned());
        }
    }
    (Vec::new(), added)
}

impl Terminals {
    pub fn info(
        &self,
        id: u64,
        model_path: &Path,
        provider_keys: &[String],
    ) -> AppResult<TerminalInfo> {
        let project_dir = model_path
            .parent()
            .ok_or_else(|| AppError::new("the model has no folder"))?
            .to_path_buf();
        let cwd = self
            .cwds
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| project_dir.clone());
        Ok(TerminalInfo {
            cwd,
            shell: default_shell(),
            secret_names: secret_names(&project_dir, provider_keys),
        })
    }

    pub fn run(
        &self,
        id: u64,
        model_path: &Path,
        command_line: &str,
        provider_keys: &[String],
        with_secrets: bool,
        passphrase: Option<&str>,
    ) -> AppResult<TerminalOutput> {
        let project_dir = model_path
            .parent()
            .ok_or_else(|| AppError::new("the model has no folder"))?
            .to_path_buf();
        let cwd = self
            .cwds
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| project_dir.clone());

        let (removed, added) =
            build_terminal_env(&project_dir, provider_keys, passphrase, with_secrets);
        let secrets_passed: Vec<String> = added.keys().cloned().collect();

        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("powershell.exe");
            let wrapped =
                format!("{command_line}; Write-Output (\"{CWD_MARKER}\" + (Get-Location).Path)");
            c.args(["-NoLogo", "-NoProfile", "-Command", &wrapped]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000);
            }
            c
        } else {
            let sh = default_shell();
            let mut c = Command::new(sh);
            let wrapped = format!(
                "{command_line}\n__logos_rc=$?\nprintf '\\n{CWD_MARKER}%s\\n' \"$(pwd)\"\nexit $__logos_rc"
            );
            c.args(["-c", &wrapped]);
            c
        };

        cmd.current_dir(&cwd);
        for k in &removed {
            cmd.env_remove(k);
        }
        for (k, v) in &added {
            cmd.env(k, v);
        }

        let out = cmd
            .output()
            .map_err(|e| AppError::new(format!("could not start shell: {e}")))?;

        let raw_stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let (clean_stdout, new_cwd) = extract_cwd(&raw_stdout, &cwd);
        self.cwds.lock().unwrap().insert(id, new_cwd.clone());

        Ok(TerminalOutput {
            cwd: new_cwd,
            stdout: clean_stdout,
            stderr,
            exit_code: out.status.code().unwrap_or(-1),
            secrets_passed,
        })
    }
}

fn extract_cwd(stdout: &str, fallback: &Path) -> (String, PathBuf) {
    let mut lines: Vec<&str> = stdout.lines().collect();
    let mut found = None;
    if let Some(pos) = lines.iter().rposition(|l| l.starts_with(CWD_MARKER)) {
        let dir_str = lines.remove(pos).trim_start_matches(CWD_MARKER).trim();
        let candidate = PathBuf::from(dir_str);
        if candidate.is_dir() {
            found = Some(candidate);
        }
    }
    let mut text = lines.join("\n");
    if !text.is_empty() && stdout.ends_with('\n') {
        text.push('\n');
    }
    (text, found.unwrap_or_else(|| fallback.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the user's request, no project secret is in the terminal's
    /// environment; when requested for that terminal, the project's secrets are passed.
    #[test]
    fn v2_terminal_secrets_excluded_by_default_and_included_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        std::fs::write(
            dir.path().join(PROJECT_FILE),
            "[project]\nmodel = \"m.nlogox\"\n\n[secrets]\nrequired = [\"LOGOS_V2_TEST_SECRET\"]\n",
        )
        .unwrap();

        let fake_val = "v2-super-secret-value-98765";
        // SAFETY: single-threaded test of environment variable filtering.
        unsafe {
            std::env::set_var("LOGOS_V2_TEST_SECRET", fake_val);
        }

        let terminals = Terminals::default();
        let cmd = if cfg!(windows) {
            "Write-Output $env:LOGOS_V2_TEST_SECRET"
        } else {
            "printf '%s' \"$LOGOS_V2_TEST_SECRET\""
        };

        // 1. Default (`with_secrets = false`): secret must NOT appear in the terminal's environment.
        let out_without = terminals.run(1, &model, cmd, &[], false, None).unwrap();
        assert!(
            !out_without.stdout.contains(fake_val),
            "secret leaked into terminal without user request: {:?}",
            out_without.stdout
        );
        assert!(out_without.secrets_passed.is_empty());

        // 2. Explicit opt-in (`with_secrets = true`): secret IS passed to that terminal.
        let out_with = terminals.run(1, &model, cmd, &[], true, None).unwrap();
        assert!(
            out_with.stdout.contains(fake_val),
            "secret was not passed when explicitly requested: {:?}",
            out_with.stdout
        );
        assert_eq!(out_with.secrets_passed, vec!["LOGOS_V2_TEST_SECRET"]);

        unsafe {
            std::env::remove_var("LOGOS_V2_TEST_SECRET");
        }
    }

    /// Provider keys in the app's own environment (here without a `logos.toml`) are held back
    /// too unless the user asks for them.
    #[test]
    fn provider_keys_are_held_back_unless_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        let fake_val = "provider-key-value-24680";
        // SAFETY: a variable only this test reads.
        unsafe {
            std::env::set_var("LOGOS_TEST_PROVIDER_KEY", fake_val);
        }
        let keys = vec!["LOGOS_TEST_PROVIDER_KEY".to_owned()];
        let cmd = if cfg!(windows) {
            "Write-Output $env:LOGOS_TEST_PROVIDER_KEY"
        } else {
            "printf '%s' \"$LOGOS_TEST_PROVIDER_KEY\""
        };
        let t = Terminals::default();
        let without = t.run(2, &model, cmd, &keys, false, None).unwrap();
        assert!(!without.stdout.contains(fake_val));
        let with = t.run(2, &model, cmd, &keys, true, None).unwrap();
        assert!(with.stdout.contains(fake_val));
        assert_eq!(with.secrets_passed, keys);
        assert_eq!(t.info(2, &model, &keys).unwrap().secret_names, keys);
        unsafe {
            std::env::remove_var("LOGOS_TEST_PROVIDER_KEY");
        }
    }
}

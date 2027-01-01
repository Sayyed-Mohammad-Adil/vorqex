//! Cross-platform `PATH` discovery and lightweight version probing utilities.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Searches the host `PATH` environment variable for `binary` without external crates.
///
/// On Windows, automatically checks `.exe`, `.cmd`, and `.bat` extensions when none is provided.
#[must_use]
pub fn find_in_path(binary: &str) -> Option<PathBuf> {
    let candidate_path = Path::new(binary);
    if candidate_path.is_absolute() && candidate_path.is_file() {
        return Some(candidate_path.to_path_buf());
    }

    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let direct = dir.join(binary);
        if direct.is_file() {
            return Some(direct);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{binary}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

/// Executes `binary` with `args` (typically `["--version"]`) and returns the first non-empty
/// line from stdout (falling back to stderr for tools like `java -version`).
#[must_use]
pub fn probe_version(binary: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(line) = first_non_empty_line(&stdout) {
        return Some(line);
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    first_non_empty_line(&stderr)
}

fn first_non_empty_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_standard_system_shell_in_path() {
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        assert!(find_in_path(shell).is_some());
    }
}

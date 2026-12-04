//! `.pneumo/config.toml`: the project's committed Pneumo settings.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    /// Commands (or `cmd *` patterns) that verify work: every ticket's
    /// `verify` and the spec's `verification`. Managers' shell allowlists
    /// include them.
    #[serde(default)]
    pub verify_commands: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Toml {
        path: PathBuf,
        source: toml::de::Error,
    },
}

impl ProjectConfig {
    pub fn path(root: &Path) -> PathBuf {
        root.join(".pneumo").join("config.toml")
    }

    /// The project's config; the defaults when the file doesn't exist.
    pub fn load(root: &Path) -> Result<ProjectConfig, Error> {
        let path = ProjectConfig::path(root);
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|source| Error::Toml { path, source }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ProjectConfig::default()),
            Err(source) => Err(Error::Io { path, source }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_config_is_default() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            ProjectConfig::load(root.path()).unwrap(),
            ProjectConfig::default()
        );
    }

    #[test]
    fn reads_verify_commands() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join(".pneumo")).unwrap();
        fs::write(
            ProjectConfig::path(root.path()),
            "verify_commands = [\"cargo test *\"]\n",
        )
        .unwrap();
        let config = ProjectConfig::load(root.path()).unwrap();
        assert_eq!(config.verify_commands, vec!["cargo test *"]);
    }
}

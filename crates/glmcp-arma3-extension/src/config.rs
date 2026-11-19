//! Opt-in configuration (`glmcp.toml`) and execution policy.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const CONFIG_FILE_NAME: &str = "glmcp.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub bind: IpAddr,
    pub client_port: u16,
    pub server_port: u16,
    pub token: Option<String>,
    /// Where the log file goes, as written in the file (see `resolved_log_dir`).
    /// `None` = no logging at all.
    pub log_dir: Option<PathBuf>,
    /// The folder holding the RPT, as written in the file (see `resolved_rpt_dir`).
    /// `None` = found from `-profiles=` or `%LOCALAPPDATA%`.
    pub rpt_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Parse(String),
    TokenRequired { bind: IpAddr },
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Parse(e) => write!(f, "invalid {CONFIG_FILE_NAME}: {e}"),
            ConfigError::TokenRequired { bind } => {
                write!(f, "bind {bind} is not loopback: a token is required")
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    bind: Option<IpAddr>,
    client_port: Option<u16>,
    server_port: Option<u16>,
    token: Option<String>,
    log_dir: Option<PathBuf>,
    rpt_dir: Option<PathBuf>,
}

impl Config {
    /// Parses and validates a config file. Missing fields take their defaults.
    pub fn from_toml(s: &str) -> Result<Config, ConfigError> {
        let raw: RawConfig = toml::from_str(s).map_err(|e| ConfigError::Parse(e.to_string()))?;
        let config = Config {
            bind: raw.bind.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)),
            client_port: raw.client_port.unwrap_or(9500),
            server_port: raw.server_port.unwrap_or(9501),
            token: raw.token.filter(|t| !t.is_empty()),
            log_dir: raw.log_dir.filter(|d| !d.as_os_str().is_empty()),
            rpt_dir: raw.rpt_dir.filter(|d| !d.as_os_str().is_empty()),
        };
        if !config.bind.is_loopback() && config.token.is_none() {
            return Err(ConfigError::TokenRequired { bind: config.bind });
        }
        Ok(config)
    }

    /// `log_dir` with a relative path resolved against the folder of `config_path`.
    pub fn resolved_log_dir(&self, config_path: &Path) -> Option<PathBuf> {
        self.log_dir.as_deref().map(|d| resolve(d, config_path))
    }

    /// `rpt_dir` with a relative path resolved against the folder of `config_path`.
    pub fn resolved_rpt_dir(&self, config_path: &Path) -> Option<PathBuf> {
        self.rpt_dir.as_deref().map(|d| resolve(d, config_path))
    }

    pub fn port_for(&self, is_dedicated: bool) -> u16 {
        if is_dedicated { self.server_port } else { self.client_port }
    }

    pub fn socket_addr(&self, is_dedicated: bool) -> SocketAddr {
        SocketAddr::new(self.bind, self.port_for(is_dedicated))
    }
}

/// `dir` resolved against the folder of `config_path`; `join` keeps an absolute `dir` as is.
fn resolve(dir: &Path, config_path: &Path) -> PathBuf {
    config_path.parent().map_or_else(|| dir.to_path_buf(), |p| p.join(dir))
}

/// Looks for the config next to the DLL first, then in the game's working directory.
pub fn find_config_path() -> Option<PathBuf> {
    let dll_dir = process_path::get_dylib_path().and_then(|p| p.parent().map(PathBuf::from));
    let cwd = std::env::current_dir().ok();
    [dll_dir, cwd].into_iter().flatten().map(|dir| dir.join(CONFIG_FILE_NAME)).find(|p| p.is_file())
}

/// Code is never executed on a client connected to someone else's server.
pub fn may_execute(is_multiplayer: bool, is_server: bool) -> bool {
    !(is_multiplayer && !is_server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn empty_toml_uses_defaults() {
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.bind, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(c.client_port, 9500);
        assert_eq!(c.server_port, 9501);
        assert_eq!(c.token, None);
    }

    #[test]
    fn non_loopback_without_token_is_rejected() {
        assert!(matches!(
            Config::from_toml("bind = \"0.0.0.0\""),
            Err(ConfigError::TokenRequired { .. })
        ));
    }

    #[test]
    fn non_loopback_with_token_ok() {
        let c = Config::from_toml("bind = \"100.64.0.5\"\ntoken = \"abc\"").unwrap();
        assert_eq!(c.token.as_deref(), Some("abc"));
    }

    #[test]
    fn invalid_toml_is_parse_error() {
        assert!(matches!(Config::from_toml("client_port = \"x\""), Err(ConfigError::Parse(_))));
    }

    #[test]
    fn port_for_selects_by_role() {
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.port_for(false), 9500);
        assert_eq!(c.port_for(true), 9501);
        assert_eq!(c.socket_addr(true).to_string(), "127.0.0.1:9501");
    }

    #[test]
    fn log_dir_absent_means_no_logging() {
        assert_eq!(Config::from_toml("").unwrap().log_dir, None);
    }

    #[test]
    fn log_dir_is_read_as_written() {
        let c = Config::from_toml("log_dir = \"logs\"").unwrap();
        assert_eq!(c.log_dir, Some(PathBuf::from("logs")));
        let c = Config::from_toml(r"log_dir = 'E:\Games\Arma 3\logs'").unwrap();
        assert_eq!(c.log_dir, Some(PathBuf::from(r"E:\Games\Arma 3\logs")));
    }

    #[test]
    fn rpt_dir_is_optional_and_resolved_against_the_config_folder() {
        let config_path = Path::new(r"E:\Games\Arma 3\@glmcp\glmcp.toml");
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.resolved_rpt_dir(config_path), None);
        let c = Config::from_toml(r"rpt_dir = '..\profiles'").unwrap();
        assert_eq!(
            c.resolved_rpt_dir(config_path),
            Some(PathBuf::from(r"E:\Games\Arma 3\@glmcp\..\profiles"))
        );
        let c = Config::from_toml(r"rpt_dir = 'D:\Server\profiles'").unwrap();
        assert_eq!(c.resolved_rpt_dir(config_path), Some(PathBuf::from(r"D:\Server\profiles")));
    }

    #[test]
    fn may_execute_rules() {
        assert!(may_execute(false, false));
        assert!(may_execute(true, true));
        assert!(!may_execute(true, false));
    }
}

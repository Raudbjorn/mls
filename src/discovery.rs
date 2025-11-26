use anyhow::{bail, Result};
use config::{Config, File};
use std::path::Path;
use std::process::Command;

/// Meilisearch configuration discovered from the system
#[derive(Debug, Clone)]
pub struct MeiliConfig {
    pub host: String,
    pub master_key: Option<String>,
    pub config_source: ConfigSource,
}

#[derive(Debug, Clone)]
pub enum ConfigSource {
    Environment,
    ConfigFile(String),
    Systemd,
    Docker(String), // Container name/ID
    Default,
    Manual,
}

impl std::fmt::Display for ConfigSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigSource::Environment => write!(f, "Environment Variables"),
            ConfigSource::ConfigFile(path) => write!(f, "Config File: {}", path),
            ConfigSource::Systemd => write!(f, "Systemd Service"),
            ConfigSource::Docker(container) => write!(f, "Docker Container: {}", container),
            ConfigSource::Default => write!(f, "Default (localhost:7700)"),
            ConfigSource::Manual => write!(f, "Manual Override"),
        }
    }
}

impl MeiliConfig {
    /// Discover Meilisearch configuration from various sources
    pub fn discover() -> Self {
        // 1. Check Environment Variables (Highest Priority)
        if let Ok(host) = std::env::var("MEILI_HTTP_ADDR") {
            let key = std::env::var("MEILI_MASTER_KEY").ok();
            return Self {
                host: Self::normalize_host(&host),
                master_key: key,
                config_source: ConfigSource::Environment,
            };
        }

        // 2. Check standard config locations
        let config_paths = [
            "/etc/meilisearch.conf", // Environment format config
            "/etc/meilisearch/config.toml",
            "/etc/meilisearch.toml",
            "~/.config/meilisearch/config.toml",
            "~/.config/meilisearch.conf",
            "config.toml", // Local config
        ];

        for config_path in &config_paths {
            let path = shellexpand::tilde(config_path);
            if Path::new(path.as_ref()).exists() {
                // Check if it's a .conf (env format) or .toml file
                if config_path.ends_with(".conf") {
                    if let Ok(config) = Self::read_env_config_file(path.as_ref()) {
                        return config;
                    }
                } else if let Ok(config) = Self::read_config_file(path.as_ref()) {
                    return config;
                }
            }
        }

        // 3. Check Systemd (Linux specific)
        #[cfg(target_os = "linux")]
        if let Ok(config) = Self::check_systemd() {
            return config;
        }

        // 4. Check Docker containers
        if let Ok(config) = Self::check_docker() {
            return config;
        }

        // 5. Check if Meilisearch is running locally
        if Self::check_local_instance() {
            return Self {
                host: "http://localhost:7700".to_string(),
                master_key: None,
                config_source: ConfigSource::Default,
            };
        }

        // 6. Fallback to default
        Self {
            host: "http://localhost:7700".to_string(),
            master_key: None,
            config_source: ConfigSource::Default,
        }
    }

    /// Apply manual overrides from CLI arguments
    pub fn with_overrides(mut self, host: Option<String>, key: Option<String>) -> Self {
        if let Some(h) = host {
            self.host = Self::normalize_host(&h);
            self.config_source = ConfigSource::Manual;
        }
        if let Some(k) = key {
            self.master_key = Some(k);
            if !matches!(self.config_source, ConfigSource::Manual) {
                self.config_source = ConfigSource::Manual;
            }
        }
        self
    }

    /// Normalize the host URL to ensure it has a scheme
    fn normalize_host(host: &str) -> String {
        if host.starts_with("http://") || host.starts_with("https://") {
            host.to_string()
        } else if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
            format!("http://{}", host)
        } else {
            // Assume https for remote hosts
            format!("https://{}", host)
        }
    }

    /// Read configuration from a TOML file
    fn read_config_file(path: &str) -> Result<Self> {
        let settings = Config::builder()
            .add_source(File::with_name(path))
            .build()?;

        let host = settings
            .get_string("http_addr")
            .or_else(|_| settings.get_string("server.http_addr"))
            .unwrap_or_else(|_| "localhost:7700".to_string());

        let master_key = settings
            .get_string("master_key")
            .or_else(|_| settings.get_string("server.master_key"))
            .ok();

        Ok(Self {
            host: Self::normalize_host(&host),
            master_key,
            config_source: ConfigSource::ConfigFile(path.to_string()),
        })
    }

    /// Check systemd for Meilisearch service configuration
    #[cfg(target_os = "linux")]
    fn check_systemd() -> Result<Self> {
        // First check if meilisearch service exists
        let status = Command::new("systemctl")
            .args(&["status", "meilisearch", "--no-pager"])
            .output()?;

        if !status.status.success() {
            bail!("Meilisearch service not found");
        }

        // Get the environment variables from the service
        let output = Command::new("systemctl")
            .args(&["show", "meilisearch", "--property=Environment"])
            .output()?;

        let env_str = String::from_utf8_lossy(&output.stdout);
        let mut host = None;
        let mut master_key = None;

        // Parse the Environment property
        if env_str.starts_with("Environment=") {
            let env_content = &env_str["Environment=".len()..];
            for env_var in env_content.split_whitespace() {
                if let Some((key, value)) = env_var.split_once('=') {
                    match key {
                        "MEILI_HTTP_ADDR" => host = Some(value.trim_matches('"').to_string()),
                        "MEILI_MASTER_KEY" => {
                            master_key = Some(value.trim_matches('"').to_string())
                        }
                        _ => {}
                    }
                }
            }
        }

        // Also check the ExecStart command for arguments
        let exec_output = Command::new("systemctl")
            .args(&["show", "meilisearch", "--property=ExecStart"])
            .output()?;

        let exec_str = String::from_utf8_lossy(&exec_output.stdout);
        if exec_str.starts_with("ExecStart=") {
            let exec_content = &exec_str["ExecStart=".len()..];
            // Parse command line arguments
            let parts: Vec<&str> = exec_content.split_whitespace().collect();
            for i in 0..parts.len() {
                if parts[i] == "--http-addr" && i + 1 < parts.len() {
                    host = Some(parts[i + 1].trim_matches('"').to_string());
                }
                if parts[i] == "--master-key" && i + 1 < parts.len() {
                    master_key = Some(parts[i + 1].trim_matches('"').to_string());
                }
            }
        }

        Ok(Self {
            host: Self::normalize_host(&host.unwrap_or_else(|| "localhost:7700".to_string())),
            master_key,
            config_source: ConfigSource::Systemd,
        })
    }

    /// Read configuration from an environment-style .conf file
    fn read_env_config_file(path: &str) -> Result<Self> {
        use std::fs;
        use std::io::{BufRead, BufReader};

        let file = fs::File::open(path)?;
        let reader = BufReader::new(file);

        let mut host = None;
        let mut master_key = None;

        for line in reader.lines() {
            let line = line?;
            let line = line.trim();

            // Skip comments and empty lines
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            // Parse key=value pairs
            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim();
                let value = value.trim().trim_matches('"').trim_matches('\'');

                match key {
                    "MEILI_HTTP_ADDR" => host = Some(value.to_string()),
                    "MEILI_MASTER_KEY" => master_key = Some(value.to_string()),
                    _ => {}
                }
            }
        }

        Ok(Self {
            host: Self::normalize_host(&host.unwrap_or_else(|| "localhost:7700".to_string())),
            master_key,
            config_source: ConfigSource::ConfigFile(path.to_string()),
        })
    }

    /// Check Docker for running Meilisearch containers
    fn check_docker() -> Result<Self> {
        // Check if docker is available
        let docker_check = Command::new("docker").arg("version").output();

        if docker_check.is_err() {
            bail!("Docker not available");
        }

        // List running containers with Meilisearch
        let output = Command::new("docker")
            .args(&["ps", "--format", "{{.Names}}:{{.Image}}:{{.Ports}}"])
            .output()?;

        if !output.status.success() {
            bail!("Failed to list Docker containers");
        }

        let output_str = String::from_utf8_lossy(&output.stdout);

        for line in output_str.lines() {
            if line.contains("meilisearch") || line.contains("getmeili/meilisearch") {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() >= 3 {
                    let container_name = parts[0];
                    let ports = parts[2];

                    // Try to extract the mapped port
                    let mut host = "localhost:7700".to_string();
                    if let Some(port_mapping) = ports.split(',').find(|p| p.contains("7700/tcp")) {
                        // Parse port mapping like "0.0.0.0:8080->7700/tcp"
                        if let Some(mapped) = port_mapping.split("->").next() {
                            if let Some(port) = mapped.split(':').last() {
                                host = format!("localhost:{}", port);
                            }
                        }
                    }

                    // Try to get environment variables from the container
                    let env_output = Command::new("docker")
                        .args(&[
                            "inspect",
                            container_name,
                            "--format",
                            "{{range .Config.Env}}{{println .}}{{end}}",
                        ])
                        .output()?;

                    let mut master_key = None;
                    if env_output.status.success() {
                        let env_str = String::from_utf8_lossy(&env_output.stdout);
                        for env_line in env_str.lines() {
                            if let Some((key, value)) = env_line.split_once('=') {
                                if key == "MEILI_MASTER_KEY" {
                                    master_key = Some(value.to_string());
                                }
                            }
                        }
                    }

                    return Ok(Self {
                        host: Self::normalize_host(&host),
                        master_key,
                        config_source: ConfigSource::Docker(container_name.to_string()),
                    });
                }
            }
        }

        bail!("No Meilisearch Docker containers found");
    }

    /// Check if a local Meilisearch instance is running
    fn check_local_instance() -> bool {
        // Try to connect to default port
        if let Ok(response) = std::process::Command::new("curl")
            .args(&[
                "-s",
                "-o",
                "/dev/null",
                "-w",
                "%{http_code}",
                "http://localhost:7700/health",
            ])
            .output()
        {
            let status = String::from_utf8_lossy(&response.stdout);
            return status.trim() == "200";
        }
        false
    }

    /// Validate the configuration by attempting to connect
    pub async fn validate(&self) -> Result<()> {
        let client = meilisearch_sdk::client::Client::new(&self.host, self.master_key.as_deref())?;

        client.health().await?;
        Ok(())
    }
}

/// Helper module for shell expansion
mod shellexpand {
    pub fn tilde(path: &str) -> std::borrow::Cow<'_, str> {
        if path.starts_with("~") {
            if let Some(home) = std::env::var_os("HOME") {
                let home_str = home.to_string_lossy();
                return std::borrow::Cow::Owned(path.replacen("~", &home_str, 1));
            }
        }
        std::borrow::Cow::Borrowed(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_host() {
        assert_eq!(
            MeiliConfig::normalize_host("localhost:7700"),
            "http://localhost:7700"
        );
        assert_eq!(
            MeiliConfig::normalize_host("127.0.0.1:7700"),
            "http://127.0.0.1:7700"
        );
        assert_eq!(
            MeiliConfig::normalize_host("http://example.com"),
            "http://example.com"
        );
        assert_eq!(
            MeiliConfig::normalize_host("https://example.com"),
            "https://example.com"
        );
        assert_eq!(
            MeiliConfig::normalize_host("example.com:7700"),
            "https://example.com:7700"
        );
    }
}

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Manages multiple Meilisearch instance configurations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigManager {
    /// The currently active instance
    pub active: Option<String>,
    /// All saved instances
    pub instances: HashMap<String, InstanceConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceConfig {
    pub name: String,
    pub host: String,
    pub master_key: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
}

impl ConfigManager {
    /// Get the configuration file path
    pub fn config_path() -> PathBuf {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("~/.config"))
            .join("mls");

        config_dir.join("config.toml")
    }

    /// Load the configuration from disk
    pub fn load() -> Result<Self> {
        let path = Self::config_path();

        if !path.exists() {
            // Return empty config if file doesn't exist
            return Ok(Self {
                active: None,
                instances: HashMap::new(),
            });
        }

        let contents = std::fs::read_to_string(&path)?;
        let config = toml::from_str(&contents)?;
        Ok(config)
    }

    /// Save the configuration to disk
    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();

        // Create directory if it doesn't exist
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let contents = toml::to_string_pretty(self)?;
        std::fs::write(path, contents)?;
        Ok(())
    }

    /// Add a new instance
    pub fn add_instance(&mut self, config: InstanceConfig) -> Result<()> {
        let name = config.name.clone();

        if self.instances.contains_key(&name) {
            bail!("Instance '{}' already exists", name);
        }

        self.instances.insert(name.clone(), config);

        // If this is the first instance, make it active
        if self.instances.len() == 1 {
            self.active = Some(name);
        }

        Ok(())
    }

    /// Remove an instance
    pub fn remove_instance(&mut self, name: &str) -> Result<()> {
        if !self.instances.contains_key(name) {
            bail!("Instance '{}' not found", name);
        }

        self.instances.remove(name);

        // If this was the active instance, clear it
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }

        Ok(())
    }

    /// Set the active instance
    pub fn set_active(&mut self, name: &str) -> Result<()> {
        if !self.instances.contains_key(name) {
            bail!("Instance '{}' not found", name);
        }

        self.active = Some(name.to_string());
        Ok(())
    }

    /// Get the active instance configuration
    pub fn get_active(&self) -> Option<&InstanceConfig> {
        self.active
            .as_ref()
            .and_then(|name| self.instances.get(name))
    }

    /// Get an instance by name
    pub fn get_instance(&self, name: &str) -> Option<&InstanceConfig> {
        self.instances.get(name)
    }

    /// Update an existing instance
    pub fn update_instance(&mut self, name: &str, config: InstanceConfig) -> Result<()> {
        if !self.instances.contains_key(name) {
            bail!("Instance '{}' not found", name);
        }

        self.instances.insert(name.to_string(), config);
        Ok(())
    }

    /// List all instances
    pub fn list_instances(&self) -> Vec<(&String, &InstanceConfig)> {
        self.instances.iter().collect()
    }

    /// Import instance from discovery
    pub fn import_from_discovery(
        &mut self,
        discovery: &crate::discovery::MeiliConfig,
        name: String,
        description: Option<String>,
    ) -> Result<()> {
        let config = InstanceConfig {
            name: name.clone(),
            host: discovery.host.clone(),
            master_key: discovery.master_key.clone(),
            description,
            tags: vec![match &discovery.config_source {
                crate::discovery::ConfigSource::Docker(container) => {
                    format!("docker:{}", container)
                }
                crate::discovery::ConfigSource::Systemd => "systemd".to_string(),
                crate::discovery::ConfigSource::ConfigFile(path) => format!("config:{}", path),
                _ => "discovered".to_string(),
            }],
        };

        self.add_instance(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_and_get_instance() {
        let mut manager = ConfigManager {
            active: None,
            instances: HashMap::new(),
        };

        let config = InstanceConfig {
            name: "local".to_string(),
            host: "http://localhost:7700".to_string(),
            master_key: Some("test_key".to_string()),
            description: Some("Local development instance".to_string()),
            tags: vec!["dev".to_string()],
        };

        manager.add_instance(config.clone()).unwrap();

        // First instance should become active
        assert_eq!(manager.active, Some("local".to_string()));

        // Should be able to get the instance
        let retrieved = manager.get_instance("local").unwrap();
        assert_eq!(retrieved.host, "http://localhost:7700");
    }

    #[test]
    fn test_remove_instance() {
        let mut manager = ConfigManager {
            active: Some("test".to_string()),
            instances: HashMap::new(),
        };

        let config = InstanceConfig {
            name: "test".to_string(),
            host: "http://localhost:7700".to_string(),
            master_key: None,
            description: None,
            tags: vec![],
        };

        manager.instances.insert("test".to_string(), config);

        manager.remove_instance("test").unwrap();

        assert!(manager.instances.is_empty());
        assert_eq!(manager.active, None);
    }
}

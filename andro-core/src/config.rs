// andro-core/src/config.rs
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use crate::{Result, AndroError};
use dirs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroConfig {
    pub project: ProjectConfig,
    pub gradle: GradleConfig,
    pub cache: CacheConfig,
    pub device: DeviceConfig,
    pub build: BuildConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub root: PathBuf,
    pub modules: Vec<String>,
    pub default_module: String,
    pub flavor: Option<String>,
    pub build_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradleConfig {
    pub jvm_args: Vec<String>,
    pub daemon: bool,
    pub offline: bool,
    pub parallel: bool,
    pub configure_on_demand: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheConfig {
    pub global_dir: PathBuf,
    pub vendor_dir: Option<PathBuf>,
    pub max_size_gb: u64,
    pub mirrors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConfig {
    pub preferred_serial: Option<String>,
    pub emulator_snapshots_dir: PathBuf,
    pub auto_start_emulator: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildConfig {
    pub incremental: bool,
    pub hot_reload: bool,
    pub fast_deploy: bool,
    pub tasks: Vec<String>,
}

impl Default for AndroConfig {
    fn default() -> Self {
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("andro");

        Self {
            project: ProjectConfig {
                root: PathBuf::from("."),
                modules: vec!["app".to_string()],
                default_module: "app".to_string(),
                flavor: None,
                build_type: "debug".to_string(),
            },
            gradle: GradleConfig {
                jvm_args: vec!["-Xmx2g".to_string(), "-XX:+UseG1GC".to_string()],
                daemon: true,
                offline: false,
                parallel: true,
                configure_on_demand: true,
            },
            cache: CacheConfig {
                global_dir: cache_dir.join("maven"),
                vendor_dir: None,
                max_size_gb: 10,
                mirrors: vec![],
            },
            device: DeviceConfig {
                preferred_serial: None,
                emulator_snapshots_dir: cache_dir.join("snapshots"),
                auto_start_emulator: false,
            },
            build: BuildConfig {
                incremental: true,
                hot_reload: false,
                fast_deploy: true,
                tasks: vec![
                    "compileDebugKotlin".to_string(),
                    "assembleDebug".to_string(),
                ],
            },
        }
    }
}

impl AndroConfig {
    pub fn load(path: &Path) -> Result<Self> {
        if path.exists() {
            let content = std::fs::read_to_string(path)?;
            Ok(toml::from_str(&content)?)
        } else {
            Ok(Self::default())
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    pub fn discover() -> Result<Self> {
        let mut config = Self::default();
        let current = std::env::current_dir()?;

        // Find project root (settings.gradle.kts or settings.gradle)
        let mut root = current.clone();
        loop {
            if root.join("settings.gradle.kts").exists() || root.join("settings.gradle").exists() {
                config.project.root = root.clone();
                break;
            }
            if !root.pop() {
                return Err(AndroError::ProjectNotFound(
                    "No Gradle settings file found".to_string(),
                ));
            }
        }

        // Parse modules from settings.gradle.kts
        config.project.modules = Self::parse_modules(&root)?;
        if config.project.modules.is_empty() {
            config.project.modules = vec!["app".to_string()];
        }
        config.project.default_module = config.project.modules[0].clone();

        // Detect build flavors
        config.project.flavor = Self::detect_flavor(&root);
        config.project.build_type = "debug".to_string();

        Ok(config)
    }

    fn parse_modules(root: &Path) -> Result<Vec<String>> {
        let settings_kts = root.join("settings.gradle.kts");
        let settings_gradle = root.join("settings.gradle");
        let path = if settings_kts.exists() { settings_kts } else { settings_gradle };

        let content = std::fs::read_to_string(path)?;
        let mut modules = Vec::new();

        // Match include("module") or include ':module'
        let re = regex::Regex::new(r#"include\s*[\(:]\s*["']([^"']+)["']"#)?;
        for cap in re.captures_iter(&content) {
            if let Some(m) = cap.get(1) {
                modules.push(m.as_str().to_string());
            }
        }

        Ok(modules)
    }

    fn detect_flavor(root: &Path) -> Option<String> {
        let build_gradle = root.join("app").join("build.gradle.kts");
        if !build_gradle.exists() {
            return None;
        }
        let content = std::fs::read_to_string(build_gradle).ok()?;
        let re = regex::Regex::new(r#"flavorDimensions\s+["']([^"']+)["']"#).ok()?;
        re.captures(&content)?.get(1).map(|m| m.as_str().to_string())
    }
}
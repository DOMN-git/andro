// andro-core/src/project.rs
use std::path::{Path, PathBuf};
use std::fs;
use serde::{Deserialize, Serialize};
use crate::{Result, AndroError, config::AndroConfig};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub root: PathBuf,
    pub modules: Vec<Module>,
    pub gradle_version: Option<String>,
    pub kotlin_version: Option<String>,
    pub compile_sdk: Option<u32>,
    pub target_sdk: Option<u32>,
    pub min_sdk: Option<u32>,
    pub namespace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Module {
    pub name: String,
    pub path: PathBuf,
    pub build_file: PathBuf,
    pub is_android: bool,
    pub is_library: bool,
    pub dependencies: Vec<String>,
    pub source_sets: SourceSets,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceSets {
    pub main: SourceSet,
    pub debug: Option<SourceSet>,
    pub release: Option<SourceSet>,
    pub test: Option<SourceSet>,
    pub android_test: Option<SourceSet>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceSet {
    pub java: Option<PathBuf>,
    pub kotlin: Option<PathBuf>,
    pub resources: Option<PathBuf>,
    pub assets: Option<PathBuf>,
    pub jni_libs: Option<PathBuf>,
    pub aidl: Option<PathBuf>,
    pub renderscript: Option<PathBuf>,
}

impl Project {
    pub fn discover(root: &Path) -> Result<Self> {
        let settings_file = root.join("settings.gradle.kts");
        let settings_file_alt = root.join("settings.gradle");
        
        let settings_path = if settings_file.exists() { settings_file } else { settings_file_alt };
        if !settings_path.exists() {
            return Err(AndroError::ProjectNotFound(
                "No settings.gradle(.kts) found".to_string(),
            ));
        }

        let settings_content = fs::read_to_string(&settings_path)?;
        let module_names = Self::parse_modules(&settings_content)?;
        
        let mut modules = Vec::new();
        for name in module_names {
            let module_path = root.join(&name);
            if module_path.exists() {
                if let Ok(module) = Module::parse(&module_path, &name) {
                    modules.push(module);
                }
            }
        }

        let (gradle_version, kotlin_version) = Self::parse_versions(root)?;
        let (compile_sdk, target_sdk, min_sdk, namespace) = Self::parse_sdk_info(&modules)?;

        Ok(Self {
            root: root.to_path_buf(),
            modules,
            gradle_version,
            kotlin_version,
            compile_sdk,
            target_sdk,
            min_sdk,
            namespace,
        })
    }

    fn parse_modules(content: &str) -> Result<Vec<String>> {
        let mut modules = Vec::new();
        let re = regex::Regex::new(r#"include\s*[\(:]\s*["']([^"']+)["']"#)?;
        for cap in re.captures_iter(content) {
            if let Some(m) = cap.get(1) {
                modules.push(m.as_str().to_string());
            }
        }
        Ok(modules)
    }

    fn parse_versions(root: &Path) -> Result<(Option<String>, Option<String>)> {
        let gradle_props = root.join("gradle.properties");
        let mut gradle_version = None;
        let mut kotlin_version = None;

        if gradle_props.exists() {
            let content = fs::read_to_string(gradle_props)?;
            for line in content.lines() {
                if line.starts_with("gradle.version=") {
                    gradle_version = Some(line.split('=').nth(1).unwrap().trim().to_string());
                } else if line.starts_with("kotlin.version=") {
                    kotlin_version = Some(line.split('=').nth(1).unwrap().trim().to_string());
                }
            }
        }

        // Also check wrapper
        let wrapper_props = root.join("gradle").join("wrapper").join("gradle-wrapper.properties");
        if wrapper_props.exists() && gradle_version.is_none() {
            let content = fs::read_to_string(wrapper_props)?;
            for line in content.lines() {
                if line.starts_with("distributionUrl=") {
                    if let Some(v) = line.split("gradle-").nth(1) {
                        gradle_version = Some(v.split("-").next().unwrap().to_string());
                    }
                }
            }
        }

        Ok((gradle_version, kotlin_version))
    }

    fn parse_sdk_info(modules: &[Module]) -> Result<(Option<u32>, Option<u32>, Option<u32>, Option<String>)> {
        for module in modules {
            if module.is_android {
                if let Ok(content) = fs::read_to_string(&module.build_file) {
                    let compile_sdk = Self::extract_sdk(&content, "compileSdk");
                    let target_sdk = Self::extract_sdk(&content, "targetSdk");
                    let min_sdk = Self::extract_sdk(&content, "minSdk");
                    let namespace = Self::extract_namespace(&content);
                    return Ok((compile_sdk, target_sdk, min_sdk, namespace));
                }
            }
        }
        Ok((None, None, None, None))
    }

    fn extract_sdk(content: &str, key: &str) -> Option<u32> {
        let re = regex::Regex::new(&format!(r#"{}\s*=\s*(\d+)"#, key)).ok()?;
        re.captures(content)?.get(1)?.as_str().parse().ok()
    }

    fn extract_namespace(content: &str) -> Option<String> {
        let re = regex::Regex::new(r#"namespace\s*=\s*["']([^"']+)["']"#).ok()?;
        re.captures(content)?.get(1).map(|m| m.as_str().to_string())
    }

    pub fn get_module(&self, name: &str) -> Option<&Module> {
        self.modules.iter().find(|m| m.name == name)
    }

    pub fn get_default_module(&self) -> Option<&Module> {
        self.modules.first()
    }
}

impl Module {
    pub fn parse(path: &Path, name: &str) -> Result<Self> {
        let build_file_kts = path.join("build.gradle.kts");
        let build_file_groovy = path.join("build.gradle");
        let build_file = if build_file_kts.exists() { build_file_kts } else { build_file_groovy };

        if !build_file.exists() {
            return Err(AndroError::ProjectNotFound(
                format!("No build.gradle(.kts) in module {}", name),
            ));
        }

        let content = fs::read_to_string(&build_file)?;
        let is_android = content.contains("com.android.application") 
            || content.contains("com.android.library")
            || content.contains("id(\"com.android.application\")")
            || content.contains("id(\"com.android.library\")");
        
        let is_library = content.contains("com.android.library")
            || content.contains("id(\"com.android.library\")");

        let dependencies = Self::parse_dependencies(&content)?;
        let source_sets = Self::parse_source_sets(&content, path)?;

        Ok(Self {
            name: name.to_string(),
            path: path.to_path_buf(),
            build_file,
            is_android,
            is_library,
            dependencies,
            source_sets,
        })
    }

    fn parse_dependencies(content: &str) -> Result<Vec<String>> {
        let mut deps = Vec::new();
        let re = regex::Regex::new(r#"(?:implementation|api|compileOnly|runtimeOnly|ksp|kapt|testImplementation|androidTestImplementation)\s*[\(\{]\s*["']([^"']+)["']"#)?;
        for cap in re.captures_iter(content) {
            if let Some(m) = cap.get(1) {
                deps.push(m.as_str().to_string());
            }
        }
        Ok(deps)
    }

    fn parse_source_sets(content: &str, module_path: &Path) -> Result<SourceSets> {
        let mut sets = SourceSets::default();
        
        // Default source sets
        sets.main.java = Some(module_path.join("src").join("main").join("java"));
        sets.main.kotlin = Some(module_path.join("src").join("main").join("kotlin"));
        sets.main.resources = Some(module_path.join("src").join("main").join("res"));
        sets.main.assets = Some(module_path.join("src").join("main").join("assets"));
        sets.main.jni_libs = Some(module_path.join("src").join("main").join("jniLibs"));

        sets.test = Some(SourceSet {
            java: Some(module_path.join("src").join("test").join("java")),
            kotlin: Some(module_path.join("src").join("test").join("kotlin")),
            ..Default::default()
        });

        sets.android_test = Some(SourceSet {
            java: Some(module_path.join("src").join("androidTest").join("java")),
            kotlin: Some(module_path.join("src").join("androidTest").join("kotlin")),
            ..Default::default()
        });

        // Override from build file if specified
        let source_set_re = regex::Regex::new(r#"sourceSets\s*\{([^}]+)\}"#)?;
        if let Some(cap) = source_set_re.captures(content) {
            let inner = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            // Parse custom source sets - simplified
        }

        Ok(sets)
    }

    pub fn get_kotlin_sources(&self) -> Vec<PathBuf> {
        let mut sources = Vec::new();
        if let Some(kotlin) = &self.source_sets.main.kotlin {
            if kotlin.exists() {
                Self::collect_kt_files(kotlin, &mut sources);
            }
        }
        if let Some(java) = &self.source_sets.main.java {
            if java.exists() {
                Self::collect_kt_files(java, &mut sources);
            }
        }
        sources
    }

    fn collect_kt_files(dir: &Path, sources: &mut Vec<PathBuf>) {
        for entry in walkdir::WalkDir::new(dir) {
            if let Ok(entry) = entry {
                if entry.file_type().is_file() {
                    if let Some(ext) = entry.path().extension() {
                        if ext == "kt" || ext == "java" {
                            sources.push(entry.path().to_path_buf());
                        }
                    }
                }
            }
        }
    }
}
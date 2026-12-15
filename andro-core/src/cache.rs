// andro-core/src/cache.rs
use std::path::{Path, PathBuf};
use std::fs;
use std::collections::HashMap;
use blake3;
use serde::{Deserialize, Serialize};
use crate::{Result, AndroError};
use indicatif::{ProgressBar, ProgressStyle};
use reqwest::blocking::Client;
use flate2::read::GzDecoder;
use tar::Archive;
use walkdir::WalkDir;
use hex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheIndex {
    pub artifacts: HashMap<String, CachedArtifact>,
    pub last_sync: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedArtifact {
    pub sha256: String,
    pub size: u64,
    pub path: PathBuf,
    pub url: String,
    pub downloaded_at: u64,
    pub last_accessed: u64,
}

pub struct MavenCache {
    pub root: PathBuf,
    index_path: PathBuf,
    pub index: CacheIndex,
    client: Client,
    max_size: u64,
}

impl MavenCache {
    pub fn new(root: PathBuf, max_size_gb: u64) -> Result<Self> {
        fs::create_dir_all(&root)?;
        let index_path = root.join("index.json");
        let index = if index_path.exists() {
            let content = fs::read_to_string(&index_path)?;
            serde_json::from_str(&content)?
        } else {
            CacheIndex {
                artifacts: HashMap::new(),
                last_sync: 0,
            }
        };

        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()?;

        Ok(Self {
            root,
            index_path,
            index,
            client,
            max_size: max_size_gb * 1024 * 1024 * 1024,
        })
    }

    pub fn resolve(&mut self, coord: &MavenCoordinate) -> Result<PathBuf> {
        let key = coord.to_string();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();

        // Check if already cached
        if let Some(artifact) = self.index.artifacts.get(&key) {
            let path = self.root.join(&artifact.path);
            if path.exists() {
                // Update last accessed
                if let Some(a) = self.index.artifacts.get_mut(&key) {
                    a.last_accessed = now;
                }
                self.save_index()?;
                return Ok(path);
            }
        }

        // Download
        self.download(coord)
    }

    pub fn download(&mut self, coord: &MavenCoordinate) -> Result<PathBuf> {
        let urls = coord.maven_urls();
        let key = coord.to_string();

        for url in urls {
            if let Ok(path) = self.download_from_url(&key, &url, coord) {
                return Ok(path);
            }
        }

        Err(AndroError::Cache(format!("Failed to download {}", coord)))
    }

    fn download_from_url(&mut self, key: &str, url: &str, coord: &MavenCoordinate) -> Result<PathBuf> {
        let pb = ProgressBar::new_spinner();
        pb.set_style(ProgressStyle::default_spinner().template("{spinner:.green} {msg}")?);
        pb.set_message(format!("Downloading {}", coord));

        let response = self.client.get(url).send()?;
        let total_size = response.content_length().unwrap_or(0);
        pb.set_length(total_size);
        pb.set_style(ProgressStyle::default_bar().template("{msg} [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta})")?);

        let mut hasher = blake3::Hasher::new();
        let mut content = Vec::new();

        let bytes = response.bytes()?;
        hasher.update(&bytes);
        content.extend_from_slice(&bytes);
        pb.inc(bytes.len() as u64);

        let sha256 = hex::encode(hasher.finalize().as_bytes());
        pb.finish_and_clear();

        // Verify checksum if available
        if let Some(expected) = &coord.sha256 {
            if expected != &sha256 {
                return Err(AndroError::Cache(format!(
                    "Checksum mismatch for {}: expected {}, got {}",
                    coord, expected, sha256
                )));
            }
        }

        // Store in cache
        let rel_path = format!("{}/{}/{}/{}.jar", 
            coord.group_id.replace('.', "/"),
            coord.artifact_id,
            coord.version,
            coord.artifact_id);
        let abs_path = self.root.join(&rel_path);
        fs::create_dir_all(abs_path.parent().unwrap())?;
        fs::write(&abs_path, &content)?;

        // Update index
        self.index.artifacts.insert(key.to_string(), CachedArtifact {
            sha256,
            size: content.len() as u64,
            path: rel_path.into(),
            url: url.to_string(),
            downloaded_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?.as_secs(),
            last_accessed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?.as_secs(),
        });
        self.save_index()?;
        self.maybe_prune()?;

        Ok(abs_path)
    }

    pub fn sync_all(&mut self, coords: &[MavenCoordinate]) -> Result<()> {
        let pb = ProgressBar::new(coords.len() as u64);
        pb.set_style(ProgressStyle::default_bar()
            .template("Syncing deps [{bar:40.cyan/blue}] {pos}/{len} ({eta})")?);

        for coord in coords {
            pb.set_message(coord.to_string());
            self.resolve(coord)?;
            pb.inc(1);
        }
        pb.finish_and_clear();
        Ok(())
    }

    pub fn save_index(&self) -> Result<()> {
        let content = serde_json::to_string_pretty(&self.index)?;
        fs::write(&self.index_path, content)?;
        Ok(())
    }

    fn maybe_prune(&mut self) -> Result<()> {
        let total_size: u64 = self.index.artifacts.values().map(|a| a.size).sum();
        if total_size <= self.max_size {
            return Ok(());
        }

        // Sort by last accessed, remove oldest
        let mut artifacts: Vec<_> = self.index.artifacts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        artifacts.sort_by_key(|(_, a)| a.last_accessed);

        let mut removed = 0u64;
        for (key, artifact) in artifacts {
            if total_size - removed <= self.max_size {
                break;
            }
            let path = self.root.join(&artifact.path);
            if path.exists() {
                fs::remove_file(&path)?;
            }
            self.index.artifacts.remove(&key);
            removed += artifact.size;
        }
        self.save_index()?;
        Ok(())
    }

    pub fn stats(&self) -> CacheStats {
        let total_size: u64 = self.index.artifacts.values().map(|a| a.size).sum();
        CacheStats {
            artifact_count: self.index.artifacts.len(),
            total_size_bytes: total_size,
            max_size_bytes: self.max_size,
        }
    }

    pub fn has_artifact(&self, key: &str) -> bool {
        self.index.artifacts.contains_key(key)
    }

    pub fn get_artifact_path(&self, key: &str) -> Option<PathBuf> {
        self.index.artifacts.get(key).map(|a| self.root.join(&a.path))
    }

    pub fn remove_artifact(&mut self, key: &str) -> bool {
        if let Some(artifact) = self.index.artifacts.remove(key) {
            let path = self.root.join(&artifact.path);
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            self.save_index().ok();
            true
        } else {
            false
        }
    }
}

#[derive(Debug)]
pub struct CacheStats {
    pub artifact_count: usize,
    pub total_size_bytes: u64,
    pub max_size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MavenCoordinate {
    pub group_id: String,
    pub artifact_id: String,
    pub version: String,
    pub classifier: Option<String>,
    pub extension: String,
    pub sha256: Option<String>,
}

impl MavenCoordinate {
    pub fn parse(s: &str) -> Result<Self> {
        // group:artifact:version[:classifier][:extension]
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() < 3 {
            return Err(AndroError::Cache(format!("Invalid coordinate: {}", s)));
        }
        Ok(Self {
            group_id: parts[0].to_string(),
            artifact_id: parts[1].to_string(),
            version: parts[2].to_string(),
            classifier: if parts.len() > 3 && !parts[3].is_empty() { Some(parts[3].to_string()) } else { None },
            extension: if parts.len() > 4 { parts[4].to_string() } else { "jar".to_string() },
            sha256: None,
        })
    }

    pub fn maven_urls(&self) -> Vec<String> {
        let base = format!(
            "{}/{}/{}/",
            self.group_id.replace('.', "/"),
            self.artifact_id,
            self.version
        );
        let filename = if let Some(c) = &self.classifier {
            format!("{}-{}-{}.{}", self.artifact_id, self.version, c, self.extension)
        } else {
            format!("{}-{}.{}", self.artifact_id, self.version, self.extension)
        };

        vec![
            format!("https://repo1.maven.org/maven2/{}{}", base, filename),
            format!("https://maven.google.com/{}{}", base, filename),
            format!("https://jcenter.bintray.com/{}{}", base, filename),
        ]
    }
}

impl std::fmt::Display for MavenCoordinate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{}", self.group_id, self.artifact_id, self.version)?;
        if let Some(c) = &self.classifier {
            write!(f, ":{}", c)?;
        }
        write!(f, ":{}", self.extension)
    }
}

pub fn parse_dependencies(build_gradle: &Path) -> Result<Vec<MavenCoordinate>> {
    let content = fs::read_to_string(build_gradle)?;
    let mut coords = Vec::new();

    // Match implementation("group:artifact:version")
    let re = regex::Regex::new(r#"(?:implementation|api|compileOnly|runtimeOnly|ksp|kapt)\s*[\(\{]\s*["']([^"']+)["']"#)?;
    for cap in re.captures_iter(&content) {
        if let Some(m) = cap.get(1) {
            if let Ok(coord) = MavenCoordinate::parse(m.as_str()) {
                coords.push(coord);
            }
        }
    }

    Ok(coords)
}
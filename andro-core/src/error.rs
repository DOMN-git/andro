// andro-core/src/error.rs
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AndroError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Config error: {0}")]
    Config(String),

    #[error("Project not found: {0}")]
    ProjectNotFound(String),

    #[error("Gradle error: {0}")]
    Gradle(String),

    #[error("Cache error: {0}")]
    Cache(String),

    #[error("Device error: {0}")]
    Device(String),

    #[error("ADB error: {0}")]
    Adb(String),

    #[error("Sync error: {0}")]
    Sync(String),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("TOML deserialize error: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("Walkdir error: {0}")]
    Walkdir(#[from] walkdir::Error),

    #[error("Regex error: {0}")]
    Regex(#[from] regex::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JNI error: {0}")]
    Jni(String),

    #[error("System time error: {0}")]
    SystemTime(#[from] std::time::SystemTimeError),

    #[error("Template error: {0}")]
    Template(#[from] indicatif::style::TemplateError),

    #[error("Other: {0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, AndroError>;
// andro-core/src/gradle.rs
use std::path::PathBuf;
use crate::{Result, AndroError, config::GradleConfig};

pub struct GradleBuild {
    config: GradleConfig,
    project_root: PathBuf,
}

impl GradleBuild {
    pub fn new(config: GradleConfig, project_root: PathBuf) -> Self {
        Self { config, project_root }
    }

    pub fn assemble_debug(&self, module: &str) -> Result<BuildOutput> {
        self.run_task(module, "assembleDebug")
    }

    pub fn compile_kotlin(&self, module: &str) -> Result<BuildOutput> {
        self.run_task(module, "compileDebugKotlin")
    }

    pub fn run_task(&self, module: &str, task: &str) -> Result<BuildOutput> {
        let task_name = if module == "app" || module == ":" {
            format!(":{}", task)
        } else {
            format!(":{}:{}", module, task)
        };

        let mut cmd = std::process::Command::new("./gradlew");
        cmd.current_dir(&self.project_root);
        cmd.arg(&task_name);

        // Apply Gradle config
        if self.config.offline {
            cmd.arg("--offline");
        }
        if self.config.parallel {
            cmd.arg("--parallel");
        }
        if self.config.configure_on_demand {
            cmd.arg("--configure-on-demand");
        }
        if self.config.daemon {
            cmd.arg("--daemon");
        } else {
            cmd.arg("--no-daemon");
        }

        for arg in &self.config.jvm_args {
            cmd.env("GRADLE_OPTS", format!("{} {}", 
                std::env::var("GRADLE_OPTS").unwrap_or_default(), arg));
        }

        let output = cmd.output()?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        Ok(BuildOutput {
            success: output.status.success(),
            stdout,
            stderr,
            task: task_name,
            duration_ms: 0, // Would need timing wrapper
        })
    }

    pub fn run_incremental(&self, module: &str, changed_files: &[PathBuf]) -> Result<BuildOutput> {
        // For incremental Kotlin compilation, we need to pass changed files
        // This is a simplified version - real implementation would use
        // Gradle's file system watching / input changes API
        let mut changed = String::new();
        for f in changed_files {
            if let Some(rel) = f.strip_prefix(&self.project_root).ok() {
                changed.push_str(&format!("{} ", rel.display()));
            }
        }

        let task_suffix = if module == "app" {
            "compileDebugKotlin".to_string()
        } else {
            format!("{}:compileDebugKotlin", module)
        };
        let task = format!(":{}", task_suffix);
        
        let mut cmd = std::process::Command::new("./gradlew");
        cmd.current_dir(&self.project_root);
        cmd.arg(&task);
        cmd.arg("--rerun-tasks"); // Force re-run for incremental

        if self.config.offline { cmd.arg("--offline"); }
        if self.config.daemon { cmd.arg("--daemon"); } else { cmd.arg("--no-daemon"); }

        let output = cmd.output()?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        Ok(BuildOutput {
            success: output.status.success(),
            stdout,
            stderr,
            task,
            duration_ms: 0,
        })
    }
}

#[derive(Debug, Clone)]
pub struct BuildOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub task: String,
    pub duration_ms: u64,
}

impl BuildOutput {
    pub fn parse_errors(&self) -> Vec<BuildError> {
        let mut errors = Vec::new();
        
        // Parse Kotlin compiler errors
        // e: /path/to/file.kt:12:5: error message
        let re = regex::Regex::new(r"(?m)^[ew]:\s*(.+?):(\d+):(\d+):\s*(.+)$").unwrap();
        for cap in re.captures_iter(&self.stdout) {
            errors.push(BuildError {
                file: cap.get(1).map(|m| m.as_str().to_string()).unwrap_or_default(),
                line: cap.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
                column: cap.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
                message: cap.get(4).map(|m| m.as_str().to_string()).unwrap_or_default(),
                severity: if cap.get(0).unwrap().as_str().starts_with('e') { ErrorSeverity::Error } else { ErrorSeverity::Warning },
            });
        }

        // Parse Gradle task errors
        let task_re = regex::Regex::new(r"(?m)>( Task :[^:]+ FAILED)").unwrap();
        for cap in task_re.captures_iter(&self.stdout) {
            errors.push(BuildError {
                file: String::new(),
                line: 0,
                column: 0,
                message: cap.get(1).map(|m| m.as_str().to_string()).unwrap_or_default(),
                severity: ErrorSeverity::Error,
            });
        }

        errors
    }
}

#[derive(Debug, Clone)]
pub struct BuildError {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub severity: ErrorSeverity,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ErrorSeverity {
    Error,
    Warning,
}

pub struct EmbeddedGradle {
    // This would use JNI to embed Gradle Tooling API
    // For MVP, we delegate to ./gradlew
    jvm_initialized: bool,
}

impl EmbeddedGradle {
    pub fn new() -> Result<Self> {
        // In full implementation: initialize JVM, load gradle-tooling-api.jar
        Ok(Self { jvm_initialized: false })
    }

    pub fn initialize_jvm(&mut self, jvm_args: &[String]) -> Result<()> {
        // JNI initialization would go here
        self.jvm_initialized = true;
        Ok(())
    }

    pub fn run_task_embedded(&self, project_dir: &PathBuf, task: &str) -> Result<BuildOutput> {
        if !self.jvm_initialized {
            return Err(AndroError::Gradle("JVM not initialized".to_string()));
        }
        // JNI call to GradleConnector.newConnector().forProjectDirectory().connect().run(task)
        Err(AndroError::Gradle("Embedded Gradle not yet implemented".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_kotlin_error() {
        let output = BuildOutput {
            success: false,
            stdout: "e: /home/user/app/src/main/kotlin/Main.kt:10:5: Unresolved reference: foo".to_string(),
            stderr: String::new(),
            task: ":app:compileDebugKotlin".to_string(),
            duration_ms: 1000,
        };

        let errors = output.parse_errors();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].file, "/home/user/app/src/main/kotlin/Main.kt");
        assert_eq!(errors[0].line, 10);
        assert_eq!(errors[0].column, 5);
        assert_eq!(errors[0].message, "Unresolved reference: foo");
        assert_eq!(errors[0].severity, ErrorSeverity::Error);
    }
}
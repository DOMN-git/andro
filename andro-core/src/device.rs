// andro-core/src/device.rs
use std::process::Command;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use crate::{Result, AndroError};
use async_trait::async_trait;
use tokio::process::Command as AsyncCommand;
use which::which;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogColor {
    Red,
    Yellow,
    Green,
    Blue,
    DarkGray,
    White,
}

impl LogColor {
    pub fn to_ratatui(self) -> ratatui::style::Color {
        use ratatui::style::Color;
        match self {
            LogColor::Red => Color::Red,
            LogColor::Yellow => Color::Yellow,
            LogColor::Green => Color::Green,
            LogColor::Blue => Color::Blue,
            LogColor::DarkGray => Color::DarkGray,
            LogColor::White => Color::White,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub serial: String,
    pub state: DeviceState,
    pub model: Option<String>,
    pub product: Option<String>,
    pub device: Option<String>,
    pub transport_id: Option<u32>,
    pub is_emulator: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum DeviceState {
    Device,
    Offline,
    Unauthorized,
    Bootloader,
    Recovery,
    Sideload,
    NoPermissions,
    Unknown(String),
}

impl std::fmt::Display for DeviceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeviceState::Device => write!(f, "device"),
            DeviceState::Offline => write!(f, "offline"),
            DeviceState::Unauthorized => write!(f, "unauthorized"),
            DeviceState::Bootloader => write!(f, "bootloader"),
            DeviceState::Recovery => write!(f, "recovery"),
            DeviceState::Sideload => write!(f, "sideload"),
            DeviceState::NoPermissions => write!(f, "no permissions"),
            DeviceState::Unknown(s) => write!(f, "{}", s),
        }
    }
}

pub struct DeviceManager {
    pub adb_path: PathBuf,
}

impl DeviceManager {
    pub fn new() -> Result<Self> {
        let adb_path = which::which("adb")
            .map_err(|_| AndroError::Adb("adb not found in PATH".to_string()))?;
        Ok(Self { adb_path })
    }

    pub fn list_devices(&self) -> Result<Vec<Device>> {
        let output = Command::new(&self.adb_path)
            .args(["devices", "-l"])
            .output()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut devices = Vec::new();

        for line in stdout.lines().skip(1) {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }

            let serial = parts[0].to_string();
            let state = match parts[1] {
                "device" => DeviceState::Device,
                "offline" => DeviceState::Offline,
                "unauthorized" => DeviceState::Unauthorized,
                "bootloader" => DeviceState::Bootloader,
                "recovery" => DeviceState::Recovery,
                "sideload" => DeviceState::Sideload,
                "no" if parts.get(2) == Some(&"permissions") => DeviceState::NoPermissions,
                s => DeviceState::Unknown(s.to_string()),
            };

            let mut model = None;
            let mut product = None;
            let mut device = None;
            let mut transport_id = None;

            for part in &parts[2..] {
                if let Some(v) = part.strip_prefix("model:") { model = Some(v.to_string()); }
                else if let Some(v) = part.strip_prefix("product:") { product = Some(v.to_string()); }
                else if let Some(v) = part.strip_prefix("device:") { device = Some(v.to_string()); }
                else if let Some(v) = part.strip_prefix("transport_id:") { 
                    transport_id = v.parse().ok(); 
                }
            }

            let is_emulator = serial.starts_with("emulator-") 
                || model.as_deref() == Some("sdk_gphone")
                || product.as_deref().map(|p| p.contains("sdk")).unwrap_or(false);

            devices.push(Device {
                serial,
                state,
                model,
                product,
                device,
                transport_id,
                is_emulator,
            });
        }

        Ok(devices)
    }

    pub fn get_device(&self, serial: Option<&str>) -> Result<Device> {
        let devices = self.list_devices()?;
        if let Some(s) = serial {
            devices.into_iter()
                .find(|d| d.serial == s)
                .ok_or_else(|| AndroError::Device(format!("Device {} not found", s)))
        } else {
            devices.into_iter()
                .find(|d| d.state == DeviceState::Device)
                .ok_or_else(|| AndroError::Device("No available device".to_string()))
        }
    }

    pub fn install(&self, serial: &str, apk_path: &PathBuf, fast_deploy: bool) -> Result<()> {
        let mut args = vec!["-s", serial, "install"];
        if fast_deploy {
            args.push("--fastdeploy");
        }
        args.push("-r");
        args.push("-t");
        args.push(apk_path.to_str().unwrap());

        let status = Command::new(&self.adb_path)
            .args(&args)
            .status()?;

        if !status.success() {
            return Err(AndroError::Adb(format!("Install failed for {}", serial)));
        }
        Ok(())
    }

    pub fn uninstall(&self, serial: &str, package: &str) -> Result<()> {
        let status = Command::new(&self.adb_path)
            .args(["-s", serial, "uninstall", package])
            .status()?;
        if !status.success() {
            return Err(AndroError::Adb(format!("Uninstall failed for {}", package)));
        }
        Ok(())
    }

    pub fn launch_activity(&self, serial: &str, component: &str) -> Result<()> {
        let status = Command::new(&self.adb_path)
            .args(["-s", serial, "shell", "am", "start", "-n", component])
            .status()?;
        if !status.success() {
            return Err(AndroError::Adb(format!("Launch failed for {}", component)));
        }
        Ok(())
    }

    pub fn shell(&self, serial: &str, cmd: &str) -> Result<String> {
        let output = Command::new(&self.adb_path)
            .args(["-s", serial, "shell", cmd])
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    pub fn logcat(&self, serial: &str, filter: Option<&str>, follow: bool) -> Result<()> {
        let mut args = vec!["-s", serial, "logcat", "-v", "color"];
        if let Some(f) = filter {
            args.push("-s");
            args.push(f);
        }
        if follow {
            args.push("-f");
            args.push("/dev/stdout");
        }

        let mut child = Command::new(&self.adb_path)
            .args(&args)
            .spawn()?;

        child.wait()?;
        Ok(())
    }

    pub fn snapshot_save(&self, serial: &str, name: &str, snapshot_dir: &PathBuf) -> Result<()> {
        let snapshot_path = snapshot_dir.join(format!("{}.qcow2", name));
        std::fs::create_dir_all(snapshot_dir)?;
        
        // Use qemu-img if available for emulator snapshots
        if serial.starts_with("emulator-") {
            // Extract port from serial (emulator-5554 -> 5554)
            if let Some(port_str) = serial.strip_prefix("emulator-") {
                if let Ok(port) = port_str.parse::<u16>() {
                    let telnet_port = port + 1;
                    // Send snapshot command via telnet
                    let cmd = format!("avd snapshot save {}", name);
                    let mut child = Command::new("nc")
                        .args(["localhost", &telnet_port.to_string()])
                        .stdin(std::process::Stdio::piped())
                        .spawn()?;
                    if let Some(stdin) = child.stdin.as_mut() {
                        use std::io::Write;
                        stdin.write_all(cmd.as_bytes())?;
                    }
                    child.wait()?;
                }
            }
        }
        Ok(())
    }

    pub fn snapshot_load(&self, serial: &str, name: &str, snapshot_dir: &PathBuf) -> Result<()> {
        if serial.starts_with("emulator-") {
            if let Some(port_str) = serial.strip_prefix("emulator-") {
                if let Ok(port) = port_str.parse::<u16>() {
                    let telnet_port = port + 1;
                    let cmd = format!("avd snapshot load {}", name);
                    let mut child = Command::new("nc")
                        .args(["localhost", &telnet_port.to_string()])
                        .stdin(std::process::Stdio::piped())
                        .spawn()?;
                    if let Some(stdin) = child.stdin.as_mut() {
                        use std::io::Write;
                        stdin.write_all(cmd.as_bytes())?;
                    }
                    child.wait()?;
                }
            }
        }
        Ok(())
    }

    pub fn list_snapshots(&self, serial: &str) -> Result<Vec<String>> {
        if serial.starts_with("emulator-") {
            if let Some(port_str) = serial.strip_prefix("emulator-") {
                if let Ok(port) = port_str.parse::<u16>() {
                    let telnet_port = port + 1;
                    let cmd = "avd snapshot list";
                    let mut child = Command::new("nc")
                        .args(["localhost", &telnet_port.to_string()])
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .spawn()?;
                    if let Some(stdin) = child.stdin.as_mut() {
                        use std::io::Write;
                        stdin.write_all(cmd.as_bytes())?;
                    }
                    let output = child.wait_with_output()?;
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    return Ok(stdout.lines()
                        .filter(|l| !l.is_empty() && !l.starts_with("OK"))
                        .map(|l| l.trim().to_string())
                        .collect());
                }
            }
        }
        Ok(vec![])
    }
}

#[async_trait]
pub trait LogcatListener: Send + Sync {
    async fn on_log_line(&self, line: LogLine);
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub timestamp: String,
    pub level: LogLevel,
    pub tag: String,
    pub pid: u32,
    pub tid: u32,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Verbose,
    Debug,
    Info,
    Warn,
    Error,
    Assert,
    Unknown,
}

impl LogLine {
    pub fn parse(line: &str) -> Option<Self> {
        // 12-25 10:30:45.123  1234  5678 I  TagName: message
        let re = regex::Regex::new(
            r"^(\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3})\s+(\d+)\s+(\d+)\s+([VDIWEAF])\s+([^:]+):\s*(.*)$"
        ).ok()?;
        
        let caps = re.captures(line)?;
        Some(LogLine {
            timestamp: caps.get(1)?.as_str().to_string(),
            pid: caps.get(2)?.as_str().parse().ok()?,
            tid: caps.get(3)?.as_str().parse().ok()?,
            level: match caps.get(4)?.as_str() {
                "V" => LogLevel::Verbose,
                "D" => LogLevel::Debug,
                "I" => LogLevel::Info,
                "W" => LogLevel::Warn,
                "E" => LogLevel::Error,
                "F" => LogLevel::Assert,
                _ => LogLevel::Unknown,
            },
            tag: caps.get(5)?.as_str().trim().to_string(),
            message: caps.get(6)?.as_str().to_string(),
        })
    }

    pub fn color(&self) -> LogColor {
        match self.level {
            LogLevel::Error | LogLevel::Assert => LogColor::Red,
            LogLevel::Warn => LogColor::Yellow,
            LogLevel::Info => LogColor::Green,
            LogLevel::Debug => LogColor::Blue,
            LogLevel::Verbose => LogColor::DarkGray,
            LogLevel::Unknown => LogColor::White,
        }
    }
}
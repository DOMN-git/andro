// andro-cli/src/lib.rs
pub mod commands;

use clap::{Parser, Subcommand};
use crate::commands::*;

#[derive(Parser)]
#[command(name = "andro")]
#[command(about = "Offline-first Android build & deploy tool", long_about = None)]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,

    #[arg(short, long, global = true)]
    pub verbose: bool,

    #[arg(short, long, global = true)]
    pub config: Option<String>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Initialize andro in current project
    Init(InitArgs),

    /// Sync dependencies to global cache
    Sync(SyncArgs),

    /// Build project (incremental)
    Build(BuildArgs),

    /// Install APK to device
    Install(InstallArgs),

    /// Launch app on device
    Launch(LaunchArgs),

    /// Show logcat
    Logcat(LogcatArgs),

    /// Device management
    Device(DeviceArgs),

    /// Emulator snapshot management
    Snapshot(SnapshotArgs),

    /// Start TUI dashboard
    Dev(DevArgs),

    /// Vendor dependencies for offline builds
    Vendor(VendorArgs),

    /// Cache management
    Cache(CacheArgs),
}

// Command args
#[derive(clap::Args, Clone)]
pub struct InitArgs {
    #[arg(long)]
    pub force: bool,
}

#[derive(clap::Args, Clone)]
pub struct SyncArgs {
    #[arg(long)]
    pub offline: bool,
    #[arg(long)]
    pub module: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct BuildArgs {
    #[arg(long)]
    pub module: Option<String>,
    #[arg(long)]
    pub task: Option<String>,
    #[arg(long)]
    pub watch: bool,
    #[arg(long)]
    pub profile: bool,
}

#[derive(clap::Args, Clone)]
pub struct InstallArgs {
    #[arg(long)]
    pub module: Option<String>,
    #[arg(long)]
    pub device: Option<String>,
    #[arg(long)]
    pub fast: bool,
}

#[derive(clap::Args, Clone)]
pub struct LaunchArgs {
    #[arg(long)]
    pub module: Option<String>,
    #[arg(long)]
    pub device: Option<String>,
    #[arg(long)]
    pub activity: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct LogcatArgs {
    #[arg(short, long)]
    pub filter: Option<String>,
    #[arg(short, long)]
    pub tag: Option<String>,
    #[arg(short, long)]
    pub follow: bool,
    #[arg(long)]
    pub device: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct DeviceArgs {
    #[command(subcommand)]
    pub action: DeviceAction,
}

#[derive(clap::Subcommand, Clone)]
pub enum DeviceAction {
    List,
    Info { serial: Option<String> },
    Shell { serial: String, command: String },
}

#[derive(clap::Args, Clone)]
pub struct SnapshotArgs {
    #[command(subcommand)]
    pub action: SnapshotAction,
}

#[derive(clap::Subcommand, Clone)]
pub enum SnapshotAction {
    Save { name: String, device: Option<String> },
    Load { name: String, device: Option<String> },
    List { device: Option<String> },
}

#[derive(clap::Args, Clone)]
pub struct DevArgs {
    #[arg(long)]
    pub device: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct VendorArgs {
    #[arg(long)]
    pub dir: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct CacheArgs {
    #[command(subcommand)]
    pub action: CacheAction,
}

#[derive(clap::Subcommand, Clone)]
pub enum CacheAction {
    Stats,
    Prune { days: u64 },
    Clear,
}
// andro/src/main.rs
use clap::Parser;
use andro_cli::{Cli, Commands};
use andro_core::{AndroConfig, Result};
use andro_tui::run_tui;
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    // Load or discover config
    let config = if let Some(config_path) = &cli.config {
        AndroConfig::load(std::path::Path::new(config_path))?
    } else {
        AndroConfig::discover()?
    };

    match cli.command {
        Commands::Init(args) => andro_cli::commands::run_init(&args),
        Commands::Sync(args) => andro_cli::commands::run_sync(&args),
        Commands::Build(args) => andro_cli::commands::run_build(&args),
        Commands::Install(args) => andro_cli::commands::run_install(&args),
        Commands::Launch(args) => andro_cli::commands::run_launch(&args),
        Commands::Logcat(args) => andro_cli::commands::run_logcat(&args),
        Commands::Device(args) => andro_cli::commands::run_device(&args),
        Commands::Snapshot(args) => andro_cli::commands::run_snapshot(&args),
        Commands::Dev(args) => {
            run_tui(config, args.device).await
        }
        Commands::Vendor(args) => andro_cli::commands::run_vendor(&args),
        Commands::Cache(args) => andro_cli::commands::run_cache(&args),
    }
}
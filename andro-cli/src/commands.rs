// andro-cli/src/commands.rs
use clap::Args;
use std::path::PathBuf;
use andro_core::{AndroConfig, Result, AndroError, project::Project, sync::SyncManager, gradle::{GradleBuild, ErrorSeverity}, device::DeviceManager, cache::MavenCache};

pub fn run_init(args: &super::InitArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let config_path = std::env::current_dir()?.join("andro.toml");
    
    if config_path.exists() && !args.force {
        return Err(AndroError::Config("andro.toml already exists. Use --force to overwrite".to_string()));
    }

    config.save(&config_path)?;
    println!("Created {}", config_path.display());
    println!("Project root: {}", config.project.root.display());
    println!("Modules: {:?}", config.project.modules);
    println!("Default module: {}", config.project.default_module);
    Ok(())
}

pub fn run_sync(args: &super::SyncArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let project = Project::discover(&config.project.root)?;
    let mut sync = SyncManager::new(&config)?;

    if args.offline {
        sync.sync_offline(&project)?;
    } else {
        sync.sync_project(&project)?;
    }
    Ok(())
}

pub fn run_build(args: &super::BuildArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let project = Project::discover(&config.project.root)?;
    let gradle = GradleBuild::new(config.gradle.clone(), config.project.root.clone());

    let module = args.module.as_deref().unwrap_or(&config.project.default_module);
    let task = args.task.as_deref().unwrap_or("assembleDebug");

    println!("Building {}:{}...", module, task);
    let output = gradle.run_task(module, task)?;

    if output.success {
        println!("✓ Build successful");
        // Find APK
        let module_path = project.get_module(module)
            .map(|m| m.path.display().to_string())
            .unwrap_or_else(|| "app".to_string());
        let apk_pattern = format!("{}/build/outputs/apk/debug/*-debug.apk", module_path);
        if let Ok(entries) = glob::glob(&apk_pattern) {
            for entry in entries.flatten() {
                println!("  APK: {}", entry.display());
            }
        }
    } else {
        eprintln!("✗ Build failed");
        for err in output.parse_errors() {
            if err.severity == ErrorSeverity::Error {
                eprintln!("  {}:{}: {}: {}", err.file, err.line, err.column, err.message);
            }
        }
        std::process::exit(1);
    }
    Ok(())
}

pub fn run_install(args: &super::InstallArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let project = Project::discover(&config.project.root)?;
    let device_mgr = DeviceManager::new()?;
    
    let module = args.module.as_deref().unwrap_or(&config.project.default_module);
    let module_info = project.get_module(module).ok_or_else(|| AndroError::Config("Module not found".to_string()))?;
    
    let device = if let Some(s) = &args.device {
        device_mgr.get_device(Some(s))?
    } else {
        device_mgr.get_device(None)?
    };

    // Find APK
    let apk_path = module_info.path.join("build/outputs/apk/debug")
        .read_dir()?.filter_map(|e| e.ok())
        .find(|e| e.path().extension().map(|x| x == "apk").unwrap_or(false))
        .map(|e| e.path())
        .ok_or_else(|| AndroError::Config("Debug APK not found. Run 'andro build' first.".to_string()))?;

    println!("Installing {} to {}...", apk_path.display(), device.serial);
    device_mgr.install(&device.serial, &apk_path, args.fast)?;
    println!("✓ Installed");

    // Auto-launch
    let pkg = get_package_name(&module_info)?;
    device_mgr.launch_activity(&device.serial, &format!("{}/.MainActivity", pkg))?;
    println!("✓ Launched");

    Ok(())
}

pub fn run_launch(args: &super::LaunchArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let project = Project::discover(&config.project.root)?;
    let device_mgr = DeviceManager::new()?;
    
    let module = args.module.as_deref().unwrap_or(&config.project.default_module);
    let module_info = project.get_module(module).ok_or_else(|| AndroError::Config("Module not found".to_string()))?;
    
    let device = if let Some(s) = &args.device {
        device_mgr.get_device(Some(s))?
    } else {
        device_mgr.get_device(None)?
    };

    let component = args.activity.clone().unwrap_or_else(|| {
        let pkg = get_package_name(&module_info).unwrap_or_default();
        format!("{}/.MainActivity", pkg)
    });

    println!("Launching {} on {}...", component, device.serial);
    device_mgr.launch_activity(&device.serial, &component)?;
    println!("✓ Launched");

    Ok(())
}

pub fn run_logcat(args: &super::LogcatArgs) -> Result<()> {
    let device_mgr = DeviceManager::new()?;
    
    let device = if let Some(s) = &args.device {
        device_mgr.get_device(Some(s))?
    } else {
        device_mgr.get_device(None)?
    };

    let filter = args.filter.clone().or_else(|| args.tag.clone());
    println!("Logcat for {} (filter: {:?})...", device.serial, filter);
    device_mgr.logcat(&device.serial, filter.as_deref(), args.follow)?;
    Ok(())
}

pub fn run_device(args: &super::DeviceArgs) -> Result<()> {
    let device_mgr = DeviceManager::new()?;
    
    match &args.action {
        super::DeviceAction::List => {
            let devices = device_mgr.list_devices()?;
            if devices.is_empty() {
                println!("No devices found");
            } else {
                for d in devices {
                    println!("{}  {}  {}  {}", 
                        d.serial, d.state, 
                        d.model.as_deref().unwrap_or("unknown"),
                        if d.is_emulator { "[emulator]" } else { "" });
                }
            }
        }
        super::DeviceAction::Info { serial } => {
            let device = device_mgr.get_device(serial.as_deref())?;
            println!("Serial: {}", device.serial);
            println!("State: {}", device.state);
            println!("Model: {}", device.model.as_deref().unwrap_or("unknown"));
            println!("Product: {}", device.product.as_deref().unwrap_or("unknown"));
            println!("Device: {}", device.device.as_deref().unwrap_or("unknown"));
            println!("Emulator: {}", device.is_emulator);
        }
        super::DeviceAction::Shell { serial, command } => {
            let device = device_mgr.get_device(Some(serial))?;
            let output = device_mgr.shell(&device.serial, command)?;
            print!("{}", output);
        }
    }
    Ok(())
}

pub fn run_snapshot(args: &super::SnapshotArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let device_mgr = DeviceManager::new()?;
    
    match &args.action {
        super::SnapshotAction::Save { name, device: serial } => {
            let device = device_mgr.get_device(serial.as_deref())?;
            device_mgr.snapshot_save(&device.serial, name, &config.device.emulator_snapshots_dir)?;
            println!("Snapshot '{}' saved for {}", name, device.serial);
        }
        super::SnapshotAction::Load { name, device: serial } => {
            let device = device_mgr.get_device(serial.as_deref())?;
            device_mgr.snapshot_load(&device.serial, name, &config.device.emulator_snapshots_dir)?;
            println!("Snapshot '{}' loaded for {}", name, device.serial);
        }
        super::SnapshotAction::List { device: serial } => {
            let device = device_mgr.get_device(serial.as_deref())?;
            let snaps = device_mgr.list_snapshots(&device.serial)?;
            if snaps.is_empty() {
                println!("No snapshots for {}", device.serial);
            } else {
                for s in snaps {
                    println!("  {}", s);
                }
            }
        }
    }
    Ok(())
}

pub fn run_dev(args: &super::DevArgs) -> Result<()> {
    // This will be implemented in andro-tui
    println!("TUI mode - run 'cargo run --bin andro dev' for full TUI");
    Ok(())
}

pub fn run_vendor(args: &super::VendorArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let project = Project::discover(&config.project.root)?;
    let mut sync = SyncManager::new(&config)?;
    
    let vendor_dir = args.dir.as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| config.project.root.join(".andro").join("vendor"));
    
    sync.vendor_deps(&project, &vendor_dir)?;
    Ok(())
}

pub fn run_cache(args: &super::CacheArgs) -> Result<()> {
    let config = AndroConfig::discover()?;
    let mut sync = SyncManager::new(&config)?;
    
    match &args.action {
        super::CacheAction::Stats => {
            let stats = sync.cache_stats();
            println!("Cache Statistics:");
            println!("  Artifacts: {}", stats.artifact_count);
            println!("  Size: {:.1} MB / {:.1} GB", 
                stats.total_size_bytes as f64 / 1_048_576.0,
                stats.max_size_bytes as f64 / 1_073_741_824.0);
        }
        super::CacheAction::Prune { days } => {
            sync.cache_prune(*days)?;
        }
        super::CacheAction::Clear => {
            std::fs::remove_dir_all(&config.cache.global_dir)?;
            std::fs::create_dir_all(&config.cache.global_dir)?;
            println!("Cache cleared");
        }
    }
    Ok(())
}

fn get_package_name(module: &andro_core::project::Module) -> Result<String> {
    let manifest = module.path.join("src/main/AndroidManifest.xml");
    if manifest.exists() {
        let content = std::fs::read_to_string(&manifest)?;
        let re = regex::Regex::new(r#"package=["']([^"']+)["']"#)?;
        if let Some(cap) = re.captures(&content) {
            return Ok(cap.get(1).unwrap().as_str().to_string());
        }
    }
    // Fallback: check build.gradle for namespace
    let build_content = std::fs::read_to_string(&module.build_file)?;
    let re = regex::Regex::new(r#"namespace\s*=\s*["']([^"']+)["']"#)?;
    if let Some(cap) = re.captures(&build_content) {
        return Ok(cap.get(1).unwrap().as_str().to_string());
    }
    Err(AndroError::Config("Could not determine package name".to_string()))
}
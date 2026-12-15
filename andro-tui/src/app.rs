// andro-tui/src/app.rs
use ratatui::{
    Frame,
    layout::{Layout, Constraint, Direction, Rect},
    style::{Style, Color, Modifier},
    widgets::{Block, Borders, Tabs, List, ListItem, Paragraph, Wrap},
};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use andro_core::{AndroConfig, Result, AndroError, device::{DeviceManager, Device, LogLine, LogLevel}, project::Project, gradle::{GradleBuild, ErrorSeverity}, sync::SyncManager};
use crate::ui::*;
use crate::widgets::*;
use regex::Regex;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Devices,
    Logcat,
    Build,
    Status,
}

impl Tab {
    pub fn title(self) -> &'static str {
        match self {
            Tab::Devices => "Devices",
            Tab::Logcat => "Logcat",
            Tab::Build => "Build",
            Tab::Status => "Status",
        }
    }

    pub fn all() -> [Tab; 4] {
        [Tab::Devices, Tab::Logcat, Tab::Build, Tab::Status]
    }
}

pub struct App {
    config: AndroConfig,
    project: Project,
    device_mgr: DeviceManager,
    gradle: GradleBuild,
    sync_mgr: SyncManager,
    
    current_tab: Tab,
    tabs: [Tab; 4],
    
    // Devices tab
    devices: Vec<Device>,
    selected_device: usize,
    
    // Logcat tab
    log_lines: Vec<LogLine>,
    log_filter: String,
    log_follow: bool,
    log_scroll: usize,
    
    // Build tab
    build_output: String,
    build_running: bool,
    build_task: String,
    
    // Status tab
    cache_stats: String,
    
    // General
    last_tick: Instant,
    tick_rate: Duration,
    should_quit: bool,
}

impl App {
    pub async fn new(config: AndroConfig, device_serial: Option<String>) -> Result<Self> {
        let project = Project::discover(&config.project.root)?;
        let device_mgr = DeviceManager::new()?;
        let gradle = GradleBuild::new(config.gradle.clone(), config.project.root.clone());
        let sync_mgr = SyncManager::new(&config)?;

        let devices = device_mgr.list_devices()?;
        let selected_device = devices.iter().position(|d| {
            device_serial.as_ref().map(|s| s == &d.serial).unwrap_or(d.state == andro_core::device::DeviceState::Device)
        }).unwrap_or(0);

        Ok(Self {
            config,
            project,
            device_mgr,
            gradle,
            sync_mgr,
            current_tab: Tab::Devices,
            tabs: Tab::all(),
            devices,
            selected_device,
            log_lines: Vec::new(),
            log_filter: String::new(),
            log_follow: true,
            log_scroll: 0,
            build_output: String::new(),
            build_running: false,
            build_task: "assembleDebug".to_string(),
            cache_stats: String::new(),
            last_tick: Instant::now(),
            tick_rate: Duration::from_millis(250),
            should_quit: false,
        })
    }

    pub async fn run(&mut self, terminal: &mut ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>) -> Result<()> {
        // Start logcat reader
        let (log_tx, mut log_rx) = mpsc::unbounded_channel();
        self.start_logcat_reader(log_tx).await?;

        while !self.should_quit {
            // Handle events
            if event::poll(self.tick_rate)? {
                if let Event::Key(key) = event::read()? {
                    self.handle_key(key).await?;
                }
            }

            // Handle logcat messages
            while let Ok(line) = log_rx.try_recv() {
                self.log_lines.push(line);
                if self.log_lines.len() > 5000 {
                    self.log_lines.drain(0..1000);
                }
            }

            // Update on tick
            if self.last_tick.elapsed() >= self.tick_rate {
                self.update().await?;
                self.last_tick = Instant::now();
            }

            // Draw
            terminal.draw(|f| self.ui(f))?;
        }

        Ok(())
    }

    async fn handle_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Tab => self.next_tab(),
            KeyCode::BackTab => self.prev_tab(),
            KeyCode::Char('1') => self.current_tab = Tab::Devices,
            KeyCode::Char('2') => self.current_tab = Tab::Logcat,
            KeyCode::Char('3') => self.current_tab = Tab::Build,
            KeyCode::Char('4') => self.current_tab = Tab::Status,
            KeyCode::Up => self.scroll_up(),
            KeyCode::Down => self.scroll_down(),
            KeyCode::PageUp => self.scroll_page_up(),
            KeyCode::PageDown => self.scroll_page_down(),
            KeyCode::Home => self.scroll_home(),
            KeyCode::End => self.scroll_end(),
            KeyCode::Enter => self.handle_enter().await?,
            KeyCode::Char('r') => self.refresh().await?,
            KeyCode::Char('b') => self.trigger_build().await?,
            KeyCode::Char('i') => self.trigger_install().await?,
            KeyCode::Char('l') => self.trigger_launch().await?,
            KeyCode::Char('s') => self.trigger_sync().await?,
            KeyCode::Char('/') => self.start_filter_input().await?,
            KeyCode::Char('c') => self.clear_logs(),
            KeyCode::Char('f') => self.log_follow = !self.log_follow,
            _ => {}
        }
        Ok(())
    }

    fn next_tab(&mut self) {
        let idx = self.tabs.iter().position(|&t| t == self.current_tab).unwrap_or(0);
        self.current_tab = self.tabs[(idx + 1) % self.tabs.len()];
    }

    fn prev_tab(&mut self) {
        let idx = self.tabs.iter().position(|&t| t == self.current_tab).unwrap_or(0);
        self.current_tab = self.tabs[(idx + self.tabs.len() - 1) % self.tabs.len()];
    }

    fn scroll_up(&mut self) {
        match self.current_tab {
            Tab::Devices => {
                if self.selected_device > 0 { self.selected_device -= 1; }
            }
            Tab::Logcat => {
                if self.log_scroll > 0 { self.log_scroll -= 1; }
            }
            Tab::Build => {}
            Tab::Status => {}
        }
    }

    fn scroll_down(&mut self) {
        match self.current_tab {
            Tab::Devices => {
                if self.selected_device + 1 < self.devices.len() { self.selected_device += 1; }
            }
            Tab::Logcat => {
                if self.log_scroll + 1 < self.log_lines.len() { self.log_scroll += 1; }
            }
            _ => {}
        }
    }

    fn scroll_page_up(&mut self) {
        match self.current_tab {
            Tab::Logcat => self.log_scroll = self.log_scroll.saturating_sub(20),
            _ => {}
        }
    }

    fn scroll_page_down(&mut self) {
        match self.current_tab {
            Tab::Logcat => self.log_scroll = (self.log_scroll + 20).min(self.log_lines.len()),
            _ => {}
        }
    }

    fn scroll_home(&mut self) {
        match self.current_tab {
            Tab::Devices => self.selected_device = 0,
            Tab::Logcat => self.log_scroll = 0,
            _ => {}
        }
    }

    fn scroll_end(&mut self) {
        match self.current_tab {
            Tab::Devices => self.selected_device = self.devices.len().saturating_sub(1),
            Tab::Logcat => self.log_scroll = self.log_lines.len().saturating_sub(1),
            _ => {}
        }
    }

    async fn handle_enter(&mut self) -> Result<()> {
        match self.current_tab {
            Tab::Devices => {
                if let Some(device) = self.devices.get(self.selected_device) {
                    // Could show device info popup
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn refresh(&mut self) -> Result<()> {
        self.devices = self.device_mgr.list_devices()?;
        self.selected_device = self.selected_device.min(self.devices.len().saturating_sub(1));
        self.cache_stats = format!("{:?}", self.sync_mgr.cache_stats());
        Ok(())
    }

    async fn trigger_build(&mut self) -> Result<()> {
        if self.build_running { return Ok(()); }
        self.build_running = true;
        self.build_output.clear();
        self.build_output.push_str("Building...\n");

        let module = &self.config.project.default_module;
        let task = &self.build_task;

        match self.gradle.run_task(module, task) {
            Ok(output) => {
                self.build_output.push_str(&output.stdout);
                self.build_output.push_str(&output.stderr);
                if output.success {
                    self.build_output.push_str("\n✓ Build successful\n");
                } else {
                    self.build_output.push_str("\n✗ Build failed\n");
                }
            }
            Err(e) => {
                self.build_output.push_str(&format!("\nError: {}\n", e));
            }
        }
        self.build_running = false;
        Ok(())
    }

    async fn trigger_install(&mut self) -> Result<()> {
        if self.selected_device >= self.devices.len() { return Ok(()); }
        let device = &self.devices[self.selected_device];
        
        self.build_output.push_str(&format!("\nInstalling to {}...\n", device.serial));
        
        let module = self.project.get_module(&self.config.project.default_module)
            .ok_or(AndroError::Config("Module not found".to_string()))?;
        
        let apk_path = module.path.join("build/outputs/apk/debug")
            .read_dir()?.filter_map(|e| e.ok())
            .find(|e| e.path().extension().map(|x| x == "apk").unwrap_or(false))
            .map(|e| e.path());

        if let Some(apk) = apk_path {
            match self.device_mgr.install(&device.serial, &apk, true) {
                Ok(_) => self.build_output.push_str("✓ Installed\n"),
                Err(e) => self.build_output.push_str(&format!("✗ Install failed: {}\n", e)),
            }
        } else {
            self.build_output.push_str("✗ No APK found. Build first.\n");
        }
        Ok(())
    }

    async fn trigger_launch(&mut self) -> Result<()> {
        if self.selected_device >= self.devices.len() { return Ok(()); }
        let device = &self.devices[self.selected_device];
        
        let module = self.project.get_module(&self.config.project.default_module)
            .ok_or(AndroError::Config("Module not found".to_string()))?;
        
        let pkg = get_package_name(module)?;
        match self.device_mgr.launch_activity(&device.serial, &format!("{}/.MainActivity", pkg)) {
            Ok(_) => self.build_output.push_str("✓ Launched\n"),
            Err(e) => self.build_output.push_str(&format!("✗ Launch failed: {}\n", e)),
        }
        Ok(())
    }

    async fn trigger_sync(&mut self) -> Result<()> {
        self.build_output.push_str("\nSyncing dependencies...\n");
        match self.sync_mgr.sync_project(&self.project) {
            Ok(_) => self.build_output.push_str("✓ Sync complete\n"),
            Err(e) => self.build_output.push_str(&format!("✗ Sync failed: {}\n", e)),
        }
        self.cache_stats = format!("{:?}", self.sync_mgr.cache_stats());
        Ok(())
    }

    async fn start_filter_input(&mut self) -> Result<()> {
        // Simplified - would need a proper input widget
        self.log_filter.clear();
        Ok(())
    }

    fn clear_logs(&mut self) {
        self.log_lines.clear();
    }

    async fn update(&mut self) -> Result<()> {
        // Refresh devices periodically
        if let Ok(devices) = self.device_mgr.list_devices() {
            self.devices = devices;
            self.selected_device = self.selected_device.min(self.devices.len().saturating_sub(1));
        }
        Ok(())
    }

    async fn start_logcat_reader(&mut self, tx: mpsc::UnboundedSender<LogLine>) -> Result<()> {
        if self.selected_device >= self.devices.len() { return Ok(()); }
        let device = self.devices[self.selected_device].clone();
        let adb_path = self.device_mgr.adb_path.clone();
        let filter = self.log_filter.clone();

        tokio::spawn(async move {
            use tokio::process::Command;
            let mut cmd = Command::new(adb_path);
            cmd.args(["-s", &device.serial, "logcat", "-v", "color"]);
            if !filter.is_empty() {
                cmd.args(["-s", &filter]);
            }

            let mut child = match cmd.stdout(std::process::Stdio::piped()).spawn() {
                Ok(c) => c,
                Err(_) => return,
            };

            use tokio::io::{AsyncBufReadExt, BufReader};
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                let mut lines = reader.lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(parsed) = LogLine::parse(&line) {
                        let _ = tx.send(parsed);
                    }
                }
            }
        });

        Ok(())
    }

    fn ui(&mut self, f: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Tabs
                Constraint::Min(0),    // Content
                Constraint::Length(3), // Help bar
            ])
            .split(f.area());

        // Tabs
        let tab_titles: Vec<String> = self.tabs.iter()
            .map(|t| format!("{} {}", if *t == self.current_tab { "▸" } else { " " }, t.title()))
            .collect();
        let tabs = Tabs::new(tab_titles)
            .block(Block::default().borders(Borders::ALL).title(" andro "))
            .style(Style::default().fg(Color::White))
            .highlight_style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD))
            .select(self.tabs.iter().position(|&t| t == self.current_tab).unwrap_or(0));
        f.render_widget(tabs, chunks[0]);

        // Content
        match self.current_tab {
            Tab::Devices => self.render_devices(f, chunks[1]),
            Tab::Logcat => self.render_logcat(f, chunks[1]),
            Tab::Build => self.render_build(f, chunks[1]),
            Tab::Status => self.render_status(f, chunks[1]),
        }

        // Help bar
        let help = Paragraph::new(" q:Quit  Tab:Next  1-4:Tabs  ↑↓:Scroll  PgUp/PgDn:Page  Home/End:Jump  Enter:Select  r:Refresh  b:Build  i:Install  l:Launch  s:Sync  /:Filter  c:Clear  f:Follow")
            .block(Block::default().borders(Borders::ALL))
            .wrap(Wrap { trim: true });
        f.render_widget(help, chunks[2]);
    }

    fn render_devices(&self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self.devices.iter().enumerate().map(|(i, d)| {
            let style = if i == self.selected_device {
                Style::default().fg(Color::Black).bg(Color::Cyan)
            } else {
                Style::default()
            };
            let indicator = if d.is_emulator { "📱 " } else { "📲 " };
            let state_color = match d.state {
                andro_core::device::DeviceState::Device => Color::Green,
                andro_core::device::DeviceState::Offline => Color::Yellow,
                andro_core::device::DeviceState::Unauthorized => Color::Red,
                _ => Color::Gray,
            };
            ListItem::new(format!(
                "{} {}  [{}]  {}  {}",
                indicator, d.serial, d.state, 
                d.model.as_deref().unwrap_or("unknown"),
                d.product.as_deref().unwrap_or("unknown")
            )).style(style)
        }).collect();

        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(" Devices "))
            .highlight_style(Style::default().add_modifier(Modifier::BOLD));
        f.render_widget(list, area);
    }

    fn render_logcat(&mut self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self.log_lines.iter()
            .skip(self.log_scroll)
            .take(area.height as usize - 2)
            .map(|line| {
                let level_color = line.color().to_ratatui();
                let style = Style::default().fg(level_color);
                ListItem::new(format!(
                    "{} [{}] {}/{}: {}",
                    line.timestamp, line.level as u8, line.pid, line.tid, line.message
                )).style(style)
            })
            .collect();

        let filter_str = if self.log_filter.is_empty() { 
            String::new() 
        } else { 
            format!("filter:{} ", self.log_filter) 
        };
        let title = format!(" Logcat {} {} ", 
            if self.log_follow { "👁" } else { "⏸" },
            &filter_str);
        
        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(list, area);
    }

    fn render_build(&self, f: &mut Frame, area: Rect) {
        let content = if self.build_output.is_empty() {
            "No build output yet. Press 'b' to build, 'i' to install, 'l' to launch, 's' to sync."
        } else {
            &self.build_output
        };

        let para = Paragraph::new(content)
            .block(Block::default().borders(Borders::ALL).title(" Build Output "))
            .wrap(Wrap { trim: false });
        f.render_widget(para, area);
    }

    fn render_status(&self, f: &mut Frame, area: Rect) {
        let content = format!(
            "Project: {}\nModules: {:?}\nDefault: {}\nGradle: {:?}\nKotlin: {:?}\n\n{}\n\nKeys: r=refresh, s=sync",
            self.config.project.root.display(),
            self.config.project.modules,
            self.config.project.default_module,
            self.project.gradle_version.as_deref().unwrap_or("unknown"),
            self.project.kotlin_version.as_deref().unwrap_or("unknown"),
            self.cache_stats
        );

        let para = Paragraph::new(content)
            .block(Block::default().borders(Borders::ALL).title(" Status "))
            .wrap(Wrap { trim: true });
        f.render_widget(para, area);
    }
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
    let build_content = std::fs::read_to_string(&module.build_file)?;
    let re = regex::Regex::new(r#"namespace\s*=\s*["']([^"']+)["']"#)?;
    if let Some(cap) = re.captures(&build_content) {
        return Ok(cap.get(1).unwrap().as_str().to_string());
    }
    Err(AndroError::Config("Could not determine package name".to_string()))
}
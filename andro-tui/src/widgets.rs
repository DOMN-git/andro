// andro-tui/src/widgets.rs
use ratatui::{
    layout::Rect,
    style::{Style, Color, Modifier},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap, Tabs},
    Frame,
};
use andro_core::device::{Device, LogLine, LogLevel};

pub fn render_device_list(f: &mut Frame, area: Rect, devices: &[Device], selected: usize) {
    let items: Vec<ListItem> = devices.iter().enumerate().map(|(i, d)| {
        let style = if i == selected {
            Style::default().fg(Color::Black).bg(Color::Cyan)
        } else {
            Style::default()
        };
        let indicator = if d.is_emulator { "📱 " } else { "📲 " };
        ListItem::new(format!(
            "{} {}  [{}]  {}  {}",
            indicator, d.serial, d.state, 
            d.model.as_deref().unwrap_or("unknown"),
            d.product.as_deref().unwrap_or("unknown")
        )).style(style)
    }).collect();

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(" Devices "));
    f.render_widget(list, area);
}

pub fn render_logcat(f: &mut Frame, area: Rect, lines: &[LogLine], scroll: usize, filter: &str, follow: bool) {
    let items: Vec<ListItem> = lines.iter()
        .skip(scroll)
        .take(area.height.saturating_sub(2) as usize)
        .map(|line| {
            let level_color = line.color().to_ratatui();
            let style = Style::default().fg(level_color);
            ListItem::new(format!(
                "{} [{}] {}/{}: {}",
                line.timestamp, line.level as u8, line.pid, line.tid, line.message
            )).style(style)
        })
        .collect();

    let filter_str = if filter.is_empty() { 
        String::new() 
    } else { 
        format!("filter:{} ", filter) 
    };
    let title = format!(
        " Logcat {} {} ",
        if follow { "👁" } else { "⏸" },
        &filter_str
    );
    
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title));
    f.render_widget(list, area);
}

pub fn render_build_output(f: &mut Frame, area: Rect, output: &str) {
    let content = if output.is_empty() {
        "No build output yet. Press 'b' to build, 'i' to install, 'l' to launch, 's' to sync."
    } else {
        output
    };

    let para = Paragraph::new(content)
        .block(Block::default().borders(Borders::ALL).title(" Build Output "))
        .wrap(Wrap { trim: false });
    f.render_widget(para, area);
}

pub fn render_status(f: &mut Frame, area: Rect, config: &andro_core::config::AndroConfig, cache_stats: &str) {
    let content = format!(
        "Project: {}\nModules: {:?}\nDefault: {}\n\n{}\n\nKeys: r=refresh, s=sync",
        config.project.root.display(),
        config.project.modules,
        config.project.default_module,
        cache_stats
    );

    let para = Paragraph::new(content)
        .block(Block::default().borders(Borders::ALL).title(" Status "))
        .wrap(Wrap { trim: true });
    f.render_widget(para, area);
}

pub fn render_help_bar(f: &mut Frame, area: Rect) {
    let help = Paragraph::new(" q:Quit  Tab:Next  1-4:Tabs  ↑↓:Scroll  PgUp/PgDn:Page  Home/End:Jump  Enter:Select  r:Refresh  b:Build  i:Install  l:Launch  s:Sync  /:Filter  c:Clear  f:Follow")
        .block(Block::default().borders(Borders::ALL))
        .wrap(Wrap { trim: true });
    f.render_widget(help, area);
}

pub fn render_tabs(f: &mut Frame, area: Rect, current: crate::app::Tab) {
    use crate::app::Tab;
    let tabs = [Tab::Devices, Tab::Logcat, Tab::Build, Tab::Status];
    let tab_titles: Vec<String> = tabs.iter()
        .map(|t| format!("{} {}", if *t == current { "▸" } else { " " }, t.title()))
        .collect();
    let tabs_widget = Tabs::new(tab_titles)
        .block(Block::default().borders(Borders::ALL).title(" andro "))
        .style(Style::default().fg(Color::White))
        .highlight_style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD))
        .select(tabs.iter().position(|&t| t == current).unwrap_or(0));
    f.render_widget(tabs_widget, area);
}
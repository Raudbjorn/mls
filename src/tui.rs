use crate::app::{App, InputMode, MessageLevel, Screen};
use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Tabs},
    Frame, Terminal,
};
use std::io::{self, stdout};

/// Meilisearch brand colors
pub mod colors {
    use ratatui::style::Color;

    pub const MEILI_PINK: Color = Color::Rgb(255, 92, 170); // #FF5CAA
    pub const MEILI_PINK_LIGHT: Color = Color::Rgb(255, 150, 200); // Lighter variant
    pub const MEILI_DARK: Color = Color::Rgb(36, 41, 46); // #24292E
    pub const MEILI_DARKER: Color = Color::Rgb(20, 24, 28); // Darker variant
    pub const MEILI_GRAY: Color = Color::Rgb(100, 108, 116); // Gray for secondary text
    pub const MEILI_WHITE: Color = Color::Rgb(255, 255, 255); // White
    pub const MEILI_GREEN: Color = Color::Rgb(92, 255, 170); // Success green
    pub const MEILI_RED: Color = Color::Rgb(255, 92, 92); // Error red
    pub const MEILI_YELLOW: Color = Color::Rgb(255, 200, 92); // Warning yellow
}

/// Initialize the terminal
pub fn init() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout());
    let terminal = Terminal::new(backend)?;
    Ok(terminal)
}

/// Restore the terminal to its original state
pub fn restore() -> Result<()> {
    disable_raw_mode()?;
    execute!(stdout(), LeaveAlternateScreen)?;
    Ok(())
}

/// Run the TUI application
pub async fn run(mut app: App) -> Result<()> {
    let mut terminal = init()?;

    // Take the receiver from app
    let mut rx = app.rx.take().expect("Receiver should be available");

    // Initialize dashboard with server info
    app.dashboard.refresh().await;

    loop {
        // Draw UI
        terminal.draw(|f| draw(f, &mut app))?;

        // Handle events
        if event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                handle_key_event(&mut app, key).await;
            }
        }

        // Handle async messages
        while let Ok(msg) = rx.try_recv() {
            app.handle_message(msg).await;
        }

        // Clear old status messages
        app.clear_old_status(std::time::Duration::from_secs(5));

        // Check if we should quit
        if app.should_quit() {
            break;
        }
    }

    restore()?;
    Ok(())
}

/// Main drawing function
fn draw(f: &mut Frame, app: &mut App) {
    // Create main layout
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(0),    // Main content
            Constraint::Length(3), // Status bar
        ])
        .split(f.area());

    // Draw header with tabs
    draw_header(f, app, chunks[0]);

    // Draw main content based on current screen
    match app.current_screen {
        Screen::Dashboard => draw_dashboard(f, app, chunks[1]),
        Screen::Search => draw_search(f, app, chunks[1]),
        Screen::Indexes => draw_indexes(f, app, chunks[1]),
        Screen::Tasks => draw_tasks(f, app, chunks[1]),
        Screen::Settings => draw_settings(f, app, chunks[1]),
        Screen::Embedders => draw_embedders(f, app, chunks[1]),
    }

    // Draw status bar
    draw_status_bar(f, app, chunks[2]);

    // Draw help overlay if active
    if app.show_help {
        draw_help_overlay(f);
    }
}

/// Draw the header with navigation tabs
fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let tabs = vec![
        "Dashboard",
        "Search",
        "Indexes",
        "Tasks",
        "Settings",
        "AI/Embedders",
    ];
    let selected = match app.current_screen {
        Screen::Dashboard => 0,
        Screen::Search => 1,
        Screen::Indexes => 2,
        Screen::Tasks => 3,
        Screen::Settings => 4,
        Screen::Embedders => 5,
    };

    let tabs_widget = Tabs::new(tabs)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(colors::MEILI_PINK))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .style(Style::default().fg(colors::MEILI_GRAY))
        .highlight_style(
            Style::default()
                .fg(colors::MEILI_WHITE)
                .bg(colors::MEILI_PINK)
                .add_modifier(Modifier::BOLD),
        )
        .select(selected);

    f.render_widget(tabs_widget, area);
}

/// Draw the status bar
fn draw_status_bar(f: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(30)])
        .split(area);

    // Status message
    let status_text = if let Some(ref status) = app.status_message {
        let color = match status.level {
            MessageLevel::Info => colors::MEILI_WHITE,
            MessageLevel::Success => colors::MEILI_GREEN,
            MessageLevel::Warning => colors::MEILI_YELLOW,
            MessageLevel::Error => colors::MEILI_RED,
        };
        Text::from(status.text.clone()).style(Style::default().fg(color))
    } else {
        Text::from(format!("Connected to: {}", app.config.host))
            .style(Style::default().fg(colors::MEILI_GRAY))
    };

    let status_widget = Paragraph::new(status_text).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    f.render_widget(status_widget, chunks[0]);

    // Help hint
    let help_text = if app.show_help {
        "Press ? to close help"
    } else {
        "? - Help | Tab - Navigate | q/Esc - Quit"
    };

    let help_widget = Paragraph::new(help_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(colors::MEILI_PINK))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .style(Style::default().fg(colors::MEILI_GRAY))
        .alignment(Alignment::Center);

    f.render_widget(help_widget, chunks[1]);
}

/// Draw the dashboard screen
fn draw_dashboard(f: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(10), // Logo
            Constraint::Length(8),  // Server info
            Constraint::Min(0),     // Stats
        ])
        .split(area);

    // ASCII Logo
    let logo = vec![
        r"                _ _ _                          _     ",
        r" _ __ ___   ___(_) (_)___  ___  __ _ _ __ ___| |__  ",
        r"| '_ ` _ \ / _ \ | | / __|/ _ \/ _` | '__/ __| '_ \ ",
        r"| | | | | |  __/ | | \__ \  __/ (_| | | | (__| | | |",
        r"|_| |_| |_|\___|_|_|_|___/\___|\__,_|_|  \___|_| |_|",
        r"                                                     ",
        r"            Beautiful TUI & CLI Interface           ",
    ];

    let logo_text = Text::from(
        logo.iter()
            .map(|line| {
                Line::from(vec![Span::styled(
                    *line,
                    Style::default()
                        .fg(colors::MEILI_PINK)
                        .add_modifier(Modifier::BOLD),
                )])
            })
            .collect::<Vec<_>>(),
    );

    let logo_widget = Paragraph::new(logo_text)
        .block(
            Block::default()
                .borders(Borders::NONE)
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .alignment(Alignment::Center);

    f.render_widget(logo_widget, chunks[0]);

    // Server Information
    let server_info = if let Some(ref info) = app.dashboard.server_info {
        vec![
            format!("Version: {}", info.version),
            format!("Database Size: {}", info.db_size),
            format!(
                "Last Update: {}",
                info.last_update.as_deref().unwrap_or("N/A")
            ),
            format!("Config Source: {}", app.config.config_source),
        ]
    } else {
        vec!["Connecting to server...".to_string()]
    };

    let info_widget = Paragraph::new(
        server_info
            .iter()
            .map(|line| Line::from(line.as_str()))
            .collect::<Vec<_>>(),
    )
    .block(
        Block::default()
            .title(" Server Information ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    )
    .style(Style::default().fg(colors::MEILI_WHITE));

    f.render_widget(info_widget, chunks[1]);

    // Quick Stats
    let stats_widget = Block::default()
        .title(" Quick Stats ")
        .title_style(
            Style::default()
                .fg(colors::MEILI_PINK)
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(colors::MEILI_PINK))
        .style(Style::default().bg(colors::MEILI_DARKER));

    f.render_widget(stats_widget, chunks[2]);
}

/// Draw the search screen
fn draw_search(f: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Search input
            Constraint::Length(3), // Hybrid search options
            Constraint::Min(0),    // Results
        ])
        .split(area);

    // Search input with visual cursor
    let mut input_text = app.search_component.current_query.clone();
    if matches!(app.input_mode, InputMode::Editing) {
        input_text.push('_'); // Add cursor
    }

    let title = if matches!(app.input_mode, InputMode::Editing) {
        " Search (typing...) - Press Enter to search, Esc to cancel "
    } else {
        " Search - Press / or i to type "
    };

    let input_widget = Paragraph::new(input_text)
        .block(
            Block::default()
                .title(title)
                .title_style(
                    Style::default()
                        .fg(colors::MEILI_PINK)
                        .add_modifier(Modifier::BOLD),
                )
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(
                    if matches!(app.input_mode, InputMode::Editing) {
                        colors::MEILI_PINK_LIGHT
                    } else {
                        colors::MEILI_PINK
                    },
                ))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .style(Style::default().fg(colors::MEILI_WHITE));

    f.render_widget(input_widget, chunks[0]);

    // Hybrid search and multimodal options
    let mut ai_info_lines = Vec::new();

    // Hybrid search line
    let hybrid_line = if app.search_component.hybrid_enabled {
        format!(
            "🔍 Hybrid: ON | Embedder: {} | Semantic: {:.0}% | 'h' toggle, '['/']' adjust",
            app.search_component.selected_embedder.as_deref().unwrap_or("none"),
            app.search_component.semantic_ratio * 100.0
        )
    } else {
        "🔍 Hybrid: OFF | Press 'h' to enable".to_string()
    };
    ai_info_lines.push(Line::from(hybrid_line));

    // Multimodal line
    let multimodal_line = if app.search_component.multimodal_enabled {
        if let Some(ref path) = app.search_component.image_path {
            format!(
                "📸 Image: {} | Press 'c' to clear",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("???")
            )
        } else {
            "📸 Multimodal: ON | Press 'm' to select image".to_string()
        }
    } else {
        "📸 Multimodal: OFF | Press 'm' to select image".to_string()
    };
    ai_info_lines.push(Line::from(multimodal_line));

    let has_ai_features = app.search_component.hybrid_enabled || app.search_component.multimodal_enabled;

    let ai_options_widget = Paragraph::new(ai_info_lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(if has_ai_features {
                    colors::MEILI_GREEN
                } else {
                    colors::MEILI_GRAY
                }))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .style(Style::default().fg(if has_ai_features {
            colors::MEILI_WHITE
        } else {
            colors::MEILI_GRAY
        }));

    f.render_widget(ai_options_widget, chunks[1]);

    // Results area
    use ratatui::widgets::{List, ListItem};

    let items: Vec<ListItem> = if let Some(ref results) = app.search_component.search_results {
        if results.hits.is_empty() {
            vec![ListItem::new(format!(
                "No results found for '{}'",
                results.query
            ))]
        } else {
            results
                .hits
                .iter()
                .enumerate()
                .map(|(i, hit)| {
                    // Try to extract a title or meaningful field from the JSON
                    let display = if let Some(obj) = hit.as_object() {
                        let title = obj
                            .get("title")
                            .or_else(|| obj.get("name"))
                            .or_else(|| obj.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("(no title)");
                        format!("{}. {}", i + 1, title)
                    } else {
                        format!("{}. {:?}", i + 1, hit)
                    };

                    let style = if i == app.search_component.selected_result {
                        Style::default()
                            .fg(colors::MEILI_WHITE)
                            .bg(colors::MEILI_PINK)
                    } else {
                        Style::default().fg(colors::MEILI_WHITE)
                    };
                    ListItem::new(display).style(style)
                })
                .collect()
        }
    } else if let Some(ref index) = app.search_component.selected_index {
        vec![ListItem::new(format!("Searching in index: {}", index))]
    } else {
        vec![ListItem::new("Enter a search query and press Enter")]
    };

    let results_title = if let Some(ref results) = app.search_component.search_results {
        format!(
            " Results - {} hits in {}ms ",
            results.total_hits, results.processing_time_ms
        )
    } else {
        " Results ".to_string()
    };

    let results_widget = List::new(items).block(
        Block::default()
            .title(results_title)
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    f.render_widget(results_widget, chunks[2]);

    // Draw file picker dialog if active
    if app.search_component.show_file_picker {
        draw_file_picker_dialog(f, app);
    }
}

/// Draw the file picker dialog for multimodal search
fn draw_file_picker_dialog(f: &mut Frame, app: &App) {
    use ratatui::widgets::{List, ListItem};

    let area = centered_rect(70, 70, f.area());

    // Build file list
    let picker = &app.search_component.file_picker;

    let title = format!(
        " Select Image File - {} ",
        picker.current_path
    );

    let items: Vec<ListItem> = if picker.files.is_empty() {
        vec![ListItem::new("No image files found in this directory")]
    } else {
        picker
            .files
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let filename = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("???");

                let style = if i == picker.selected_idx {
                    Style::default()
                        .fg(colors::MEILI_WHITE)
                        .bg(colors::MEILI_PINK)
                } else {
                    Style::default().fg(colors::MEILI_WHITE)
                };

                ListItem::new(filename).style(style)
            })
            .collect()
    };

    let mut help_lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("↑/↓", Style::default().fg(colors::MEILI_PINK)),
            Span::raw(" - Navigate  "),
            Span::styled("Enter", Style::default().fg(colors::MEILI_GREEN)),
            Span::raw(" - Select  "),
            Span::styled("Esc", Style::default().fg(colors::MEILI_RED)),
            Span::raw(" - Cancel"),
        ]),
    ];

    // Show current selection info
    if let Some(ref path) = picker.selected_file {
        help_lines.insert(
            0,
            Line::from(vec![
                Span::styled("Previously selected: ", Style::default().fg(colors::MEILI_GRAY)),
                Span::styled(
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("???"),
                    Style::default().fg(colors::MEILI_WHITE),
                ),
            ]),
        );
    }

    let file_list = List::new(items).block(
        Block::default()
            .title(title)
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    let help_text = Paragraph::new(help_lines)
        .block(Block::default().style(Style::default().bg(colors::MEILI_DARKER)))
        .style(Style::default().fg(colors::MEILI_WHITE))
        .alignment(Alignment::Center);

    // Split the dialog area into file list and help
    let dialog_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(3)])
        .split(area);

    f.render_widget(Clear, area);
    f.render_widget(file_list, dialog_chunks[0]);
    f.render_widget(help_text, dialog_chunks[1]);
}

/// Draw the indexes screen
fn draw_indexes(f: &mut Frame, app: &App, area: Rect) {
    use ratatui::widgets::{List, ListItem};

    // Create list items from indexes
    let items: Vec<ListItem> = if app.indexes_component.indexes.is_empty() {
        vec![ListItem::new("No indexes found. Press 'r' to refresh.")]
    } else {
        app.indexes_component
            .indexes
            .iter()
            .enumerate()
            .map(|(i, index)| {
                let content = format!(
                    "{} - {} (primary key: {})",
                    i + 1,
                    index.uid,
                    index.primary_key.as_deref().unwrap_or("none")
                );
                let style = if i == app.indexes_component.selected_index {
                    Style::default()
                        .fg(colors::MEILI_WHITE)
                        .bg(colors::MEILI_PINK)
                } else {
                    Style::default().fg(colors::MEILI_WHITE)
                };
                ListItem::new(content).style(style)
            })
            .collect()
    };

    let indexes_widget = List::new(items).block(
        Block::default()
            .title(" Indexes - Use ↑/↓ to navigate, Enter for details, 'r' to refresh ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    f.render_widget(indexes_widget, area);

    // Draw details overlay if active
    if app.indexes_component.show_details {
        let overlay_area = centered_rect(70, 70, f.area());

        let details = if let Some(selected) = app
            .indexes_component
            .indexes
            .get(app.indexes_component.selected_index)
        {
            let stats_text = if let Some(ref stats) = app.indexes_component.index_stats {
                serde_json::to_string_pretty(stats)
                    .unwrap_or_else(|_| "Error formatting stats".to_string())
            } else {
                "Loading stats...".to_string()
            };

            format!(
                "Index: {}\nPrimary Key: {}\nCreated: {}\nUpdated: {}\n\n--- Statistics ---\n{}",
                selected.uid,
                selected.primary_key.as_deref().unwrap_or("none"),
                selected.created_at,
                selected.updated_at,
                stats_text
            )
        } else {
            "No index selected".to_string()
        };

        let details_widget = Paragraph::new(details)
            .block(
                Block::default()
                    .title(" Index Details - Press Esc to close ")
                    .title_style(
                        Style::default()
                            .fg(colors::MEILI_PINK)
                            .add_modifier(Modifier::BOLD),
                    )
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(colors::MEILI_PINK))
                    .style(Style::default().bg(colors::MEILI_DARKER)),
            )
            .style(Style::default().fg(colors::MEILI_WHITE))
            .wrap(ratatui::widgets::Wrap { trim: true });

        f.render_widget(Clear, overlay_area);
        f.render_widget(details_widget, overlay_area);
    }
}

/// Draw the tasks screen
fn draw_tasks(f: &mut Frame, app: &App, area: Rect) {
    use ratatui::widgets::{List, ListItem};

    // Create list items from tasks
    let items: Vec<ListItem> = if app.tasks_component.tasks.is_empty() {
        vec![ListItem::new("No tasks found. Press 'r' to refresh.")]
    } else {
        app.tasks_component
            .tasks
            .iter()
            .enumerate()
            .map(|(i, task)| {
                let content = format!(
                    "#{} - {} - {} ({})",
                    task.uid,
                    task.task_type,
                    task.status,
                    task.index_uid.as_deref().unwrap_or("global")
                );
                let style = if i == app.tasks_component.selected_task {
                    Style::default()
                        .fg(colors::MEILI_WHITE)
                        .bg(colors::MEILI_PINK)
                } else {
                    let color = match task.status.as_str() {
                        "succeeded" => colors::MEILI_GREEN,
                        "failed" => colors::MEILI_RED,
                        "processing" => colors::MEILI_YELLOW,
                        _ => colors::MEILI_WHITE,
                    };
                    Style::default().fg(color)
                };
                ListItem::new(content).style(style)
            })
            .collect()
    };

    let tasks_widget = List::new(items).block(
        Block::default()
            .title(" Tasks - Press 'r' to refresh ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    f.render_widget(tasks_widget, area);
}

/// Draw the settings screen
fn draw_settings(f: &mut Frame, app: &App, area: Rect) {
    // Split into index selector and settings display
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    // Index selector on the left
    use ratatui::widgets::{List, ListItem};

    let indexes: Vec<ListItem> = if app.settings_component.available_indexes.is_empty() {
        vec![ListItem::new("No indexes found. Press 'r' to refresh.")]
    } else {
        app.settings_component
            .available_indexes
            .iter()
            .enumerate()
            .map(|(i, index_name)| {
                let style = if i == app.settings_component.selected_index_idx {
                    Style::default()
                        .fg(colors::MEILI_WHITE)
                        .bg(colors::MEILI_PINK)
                } else {
                    Style::default().fg(colors::MEILI_WHITE)
                };
                ListItem::new(index_name.as_str()).style(style)
            })
            .collect()
    };

    let index_list = List::new(indexes).block(
        Block::default()
            .title(" Select Index ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    f.render_widget(index_list, chunks[0]);

    // Settings display on the right
    let settings_text = if let Some(ref settings) = app.settings_component.current_settings {
        // Format settings as readable text
        serde_json::to_string_pretty(&settings)
            .unwrap_or_else(|_| "Error formatting settings".to_string())
    } else if let Some(ref index) = app.settings_component.selected_index {
        format!("Loading settings for '{}'...", index)
    } else {
        "Select an index to view its settings".to_string()
    };

    let settings_title = if let Some(ref index) = app.settings_component.selected_index {
        format!(" Settings for '{}' ", index)
    } else {
        " Settings ".to_string()
    };

    let settings_display = Paragraph::new(settings_text)
        .block(
            Block::default()
                .title(settings_title)
                .title_style(
                    Style::default()
                        .fg(colors::MEILI_PINK)
                        .add_modifier(Modifier::BOLD),
                )
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(colors::MEILI_PINK))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .style(Style::default().fg(colors::MEILI_WHITE))
        .wrap(ratatui::widgets::Wrap { trim: true });

    f.render_widget(settings_display, chunks[1]);
}

/// Draw help overlay
fn draw_help_overlay(f: &mut Frame) {
    let area = centered_rect(60, 60, f.area());

    let help_text = vec![
        "",
        "  Navigation:",
        "    Tab        - Next tab",
        "    Shift+Tab  - Previous tab",
        "    ↑/↓        - Navigate lists",
        "    Enter      - Select item",
        "    Esc        - Go back",
        "",
        "  Actions:",
        "    /          - Focus search",
        "    n          - New (context-dependent)",
        "    d          - Delete (with confirmation)",
        "    r          - Refresh current view",
        "    e          - Edit selected item",
        "",
        "  Global:",
        "    ?          - Toggle this help",
        "    q/Esc      - Quit application",
        "",
    ];

    let help_widget = Paragraph::new(
        help_text
            .iter()
            .map(|line| Line::from(*line))
            .collect::<Vec<_>>(),
    )
    .block(
        Block::default()
            .title(" Help ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    )
    .style(Style::default().fg(colors::MEILI_WHITE));

    f.render_widget(Clear, area);
    f.render_widget(help_widget, area);
}

/// Create a centered rectangle
fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

/// Handle keyboard events
async fn handle_key_event(app: &mut App, key: KeyEvent) {
    // Global keys that work regardless of screen
    match key.code {
        KeyCode::Char('?') => {
            app.toggle_help();
            return;
        }
        KeyCode::Char('q') if !matches!(app.input_mode, InputMode::Editing) => {
            app.quit();
            return;
        }
        KeyCode::Esc if !matches!(app.input_mode, InputMode::Editing) => {
            // Escape also quits when not editing
            app.quit();
            return;
        }
        KeyCode::Tab if !matches!(app.input_mode, InputMode::Editing) => {
            // Navigate to next screen
            let next_screen = match app.current_screen {
                Screen::Dashboard => Screen::Search,
                Screen::Search => Screen::Indexes,
                Screen::Indexes => Screen::Tasks,
                Screen::Tasks => Screen::Settings,
                Screen::Settings => Screen::Embedders,
                Screen::Embedders => Screen::Dashboard,
            };
            app.navigate_to(next_screen);
            // Load data for the new screen if needed
            let _ = app.init_current_screen().await;
            return;
        }
        KeyCode::BackTab if !matches!(app.input_mode, InputMode::Editing) => {
            // Navigate to previous screen
            let prev_screen = match app.current_screen {
                Screen::Dashboard => Screen::Embedders,
                Screen::Search => Screen::Dashboard,
                Screen::Indexes => Screen::Search,
                Screen::Tasks => Screen::Indexes,
                Screen::Settings => Screen::Tasks,
                Screen::Embedders => Screen::Settings,
            };
            app.navigate_to(prev_screen);
            // Load data for the new screen if needed
            let _ = app.init_current_screen().await;
            return;
        }
        _ => {}
    }

    // Handle screen-specific keys
    match app.current_screen {
        Screen::Dashboard => handle_dashboard_keys(app, key).await,
        Screen::Search => handle_search_keys(app, key).await,
        Screen::Indexes => handle_indexes_keys(app, key).await,
        Screen::Tasks => handle_tasks_keys(app, key).await,
        Screen::Settings => handle_settings_keys(app, key).await,
        Screen::Embedders => handle_embedders_keys(app, key).await,
    }
}

async fn handle_dashboard_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('r') => {
            app.dashboard.refresh().await;
            app.set_status("Dashboard refreshed".to_string(), MessageLevel::Success);
        }
        _ => {}
    }
}

async fn handle_search_keys(app: &mut App, key: KeyEvent) {
    // If file picker is showing, handle file picker keys
    if app.search_component.show_file_picker {
        match key.code {
            KeyCode::Esc => {
                app.search_component.show_file_picker = false;
                app.exit_edit_mode();
                app.set_status("Cancelled image selection".to_string(), MessageLevel::Info);
                return;
            }
            KeyCode::Enter => {
                // Select the file and close picker
                app.search_component.file_picker.select_file();
                if let Some(ref path) = app.search_component.file_picker.selected_file {
                    let path_clone = path.clone();
                    app.search_component.image_path = Some(path_clone.clone());
                    app.search_component.multimodal_enabled = true;

                    // Encode the image
                    match app.search_component.encode_image() {
                        Ok(_) => {
                            app.set_status(
                                format!("Image selected: {}", path_clone.display()),
                                MessageLevel::Success,
                            );
                        }
                        Err(e) => {
                            app.set_status(
                                format!("Failed to encode image: {}", e),
                                MessageLevel::Error,
                            );
                        }
                    }
                }
                app.search_component.show_file_picker = false;
                app.exit_edit_mode();
                return;
            }
            KeyCode::Up => {
                if app.search_component.file_picker.selected_idx > 0 {
                    app.search_component.file_picker.selected_idx -= 1;
                }
                return;
            }
            KeyCode::Down => {
                if app.search_component.file_picker.selected_idx
                    < app.search_component.file_picker.files.len().saturating_sub(1)
                {
                    app.search_component.file_picker.selected_idx += 1;
                }
                return;
            }
            _ => return,
        }
    }

    match app.input_mode {
        InputMode::Normal => {
            match key.code {
                KeyCode::Char('/') | KeyCode::Char('i') => {
                    app.enter_edit_mode();
                }
                KeyCode::Char('r') => {
                    app.search_component.refresh().await;
                    app.set_status("Search refreshed".to_string(), MessageLevel::Success);
                }
                KeyCode::Char('m') => {
                    // Toggle file picker for multimodal search
                    app.search_component.show_file_picker = true;
                    app.search_component.file_picker.load_current_directory();
                    app.enter_edit_mode();
                    app.set_status(
                        "Select an image file for multimodal search".to_string(),
                        MessageLevel::Info,
                    );
                }
                KeyCode::Char('c') => {
                    // Clear selected image
                    if app.search_component.multimodal_enabled {
                        app.search_component.clear_image();
                        app.set_status("Image cleared".to_string(), MessageLevel::Info);
                    }
                }
                KeyCode::Char('h') => {
                    // Toggle hybrid search
                    app.search_component.hybrid_enabled = !app.search_component.hybrid_enabled;
                    app.set_status(
                        format!(
                            "Hybrid search {}",
                            if app.search_component.hybrid_enabled {
                                "enabled"
                            } else {
                                "disabled"
                            }
                        ),
                        MessageLevel::Info,
                    );
                    // If enabling, try to select first available embedder
                    if app.search_component.hybrid_enabled
                        && app.search_component.selected_embedder.is_none()
                    {
                        // This would need to check available embedders from the selected index
                        app.search_component.selected_embedder = Some("default".to_string());
                    }
                }
                KeyCode::Char('[') => {
                    // Decrease semantic ratio
                    if app.search_component.semantic_ratio > 0.0 {
                        app.search_component.semantic_ratio =
                            (app.search_component.semantic_ratio - 0.1).max(0.0);
                        app.set_status(
                            format!(
                                "Semantic ratio: {:.0}%",
                                app.search_component.semantic_ratio * 100.0
                            ),
                            MessageLevel::Info,
                        );
                    }
                }
                KeyCode::Char(']') => {
                    // Increase semantic ratio
                    if app.search_component.semantic_ratio < 1.0 {
                        app.search_component.semantic_ratio =
                            (app.search_component.semantic_ratio + 0.1).min(1.0);
                        app.set_status(
                            format!(
                                "Semantic ratio: {:.0}%",
                                app.search_component.semantic_ratio * 100.0
                            ),
                            MessageLevel::Info,
                        );
                    }
                }
                _ => {}
            }
        }
        InputMode::Editing => {
            match key.code {
                KeyCode::Esc => {
                    app.exit_edit_mode();
                }
                KeyCode::Enter => {
                    // Trigger search
                    app.exit_edit_mode();
                    app.search_component.execute_search().await;
                    app.set_status(
                        format!("Searching for '{}'...", app.search_component.current_query),
                        MessageLevel::Info,
                    );
                }
                KeyCode::Backspace => {
                    app.search_component.current_query.pop();
                }
                KeyCode::Char(c) => {
                    app.search_component.current_query.push(c);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

async fn handle_indexes_keys(app: &mut App, key: KeyEvent) {
    // If details overlay is shown, handle Esc to close it
    if app.indexes_component.show_details {
        match key.code {
            KeyCode::Esc => {
                app.indexes_component.show_details = false;
                app.indexes_component.index_stats = None;
                return;
            }
            _ => return, // Ignore other keys when overlay is shown
        }
    }

    match key.code {
        KeyCode::Char('r') => {
            app.indexes_component.refresh().await;
            app.set_status("Indexes refreshed".to_string(), MessageLevel::Success);
        }
        KeyCode::Up => {
            if app.indexes_component.selected_index > 0 {
                app.indexes_component.selected_index -= 1;
            }
        }
        KeyCode::Down => {
            if app.indexes_component.selected_index
                < app.indexes_component.indexes.len().saturating_sub(1)
            {
                app.indexes_component.selected_index += 1;
            }
        }
        KeyCode::Enter => {
            // Show details for selected index
            if !app.indexes_component.indexes.is_empty() {
                app.indexes_component.show_details = true;
                app.indexes_component.get_selected_stats().await;
                app.set_status("Loading index details...".to_string(), MessageLevel::Info);
            }
        }
        KeyCode::Char('n') => {
            // TODO: New index dialog
            app.set_status(
                "Create new index (not implemented)".to_string(),
                MessageLevel::Info,
            );
        }
        _ => {}
    }
}

async fn handle_tasks_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('r') => {
            app.tasks_component.refresh().await;
            app.set_status("Tasks refreshed".to_string(), MessageLevel::Success);
        }
        _ => {}
    }
}

async fn handle_settings_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('r') => {
            app.settings_component.refresh().await;
            app.set_status("Settings refreshed".to_string(), MessageLevel::Success);
        }
        KeyCode::Up => {
            if app.settings_component.selected_index_idx > 0 {
                app.settings_component.selected_index_idx -= 1;
                app.settings_component
                    .select_index(app.settings_component.selected_index_idx)
                    .await;
            }
        }
        KeyCode::Down => {
            if app.settings_component.selected_index_idx
                < app
                    .settings_component
                    .available_indexes
                    .len()
                    .saturating_sub(1)
            {
                app.settings_component.selected_index_idx += 1;
                app.settings_component
                    .select_index(app.settings_component.selected_index_idx)
                    .await;
            }
        }
        KeyCode::Enter => {
            // Refresh settings for selected index
            app.settings_component.refresh().await;
            app.set_status(
                format!(
                    "Loaded settings for index '{}'",
                    app.settings_component
                        .selected_index
                        .as_ref()
                        .unwrap_or(&"none".to_string())
                ),
                MessageLevel::Success,
            );
        }
        _ => {}
    }
}

/// Draw the embedders screen
fn draw_embedders(f: &mut Frame, app: &App, area: Rect) {
    use ratatui::widgets::{Cell, List, ListItem, Row, Table};

    // Split into index selector and embedders display
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    // Index selector on the left
    let indexes: Vec<ListItem> = if app.embedders_component.available_indexes.is_empty() {
        vec![ListItem::new("No indexes found. Press 'r' to refresh.")]
    } else {
        app.embedders_component
            .available_indexes
            .iter()
            .enumerate()
            .map(|(i, index_name)| {
                let style = if i == app.embedders_component.selected_index_idx {
                    Style::default()
                        .fg(colors::MEILI_WHITE)
                        .bg(colors::MEILI_PINK)
                } else {
                    Style::default().fg(colors::MEILI_WHITE)
                };
                ListItem::new(index_name.as_str()).style(style)
            })
            .collect()
    };

    let index_list = List::new(indexes).block(
        Block::default()
            .title(" Select Index ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    );

    f.render_widget(index_list, chunks[0]);

    // Embedders display on the right - split into list and details
    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(chunks[1]);

    // Embedders list
    let embedders_title = if let Some(ref index) = app.embedders_component.selected_index {
        format!(
            " Embedders for '{}' - Press 'n' to add, 'd' to delete, Enter for details ",
            index
        )
    } else {
        " Embedders - Select an index first ".to_string()
    };

    if app.embedders_component.embedders.is_empty() {
        let no_embedders = Paragraph::new("No embedders configured. Press 'n' to add one.")
            .block(
                Block::default()
                    .title(embedders_title)
                    .title_style(
                        Style::default()
                            .fg(colors::MEILI_PINK)
                            .add_modifier(Modifier::BOLD),
                    )
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(colors::MEILI_PINK))
                    .style(Style::default().bg(colors::MEILI_DARKER)),
            )
            .style(Style::default().fg(colors::MEILI_WHITE));

        f.render_widget(no_embedders, right_chunks[0]);
    } else {
        // Create a table of embedders
        let header = Row::new(vec!["Name", "Source", "Model", "API Key"]).style(
            Style::default()
                .fg(colors::MEILI_WHITE)
                .add_modifier(Modifier::BOLD),
        );

        let rows: Vec<Row> = app
            .embedders_component
            .embedders
            .iter()
            .enumerate()
            .map(|(i, emb)| {
                let style = if i == app.embedders_component.selected_embedder_idx {
                    Style::default()
                        .fg(colors::MEILI_WHITE)
                        .bg(colors::MEILI_PINK)
                } else {
                    Style::default().fg(colors::MEILI_WHITE)
                };

                Row::new(vec![
                    Cell::from(emb.name.as_str()),
                    Cell::from(emb.source.as_str()),
                    Cell::from(emb.model.as_deref().unwrap_or("default")),
                    Cell::from(if emb.api_key_set { "***" } else { "Not set" }),
                ])
                .style(style)
            })
            .collect();

        let table = Table::new(
            rows,
            &[
                Constraint::Percentage(25),
                Constraint::Percentage(25),
                Constraint::Percentage(35),
                Constraint::Percentage(15),
            ],
        )
        .header(header)
        .block(
            Block::default()
                .title(embedders_title)
                .title_style(
                    Style::default()
                        .fg(colors::MEILI_PINK)
                        .add_modifier(Modifier::BOLD),
                )
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(colors::MEILI_PINK))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        );

        f.render_widget(table, right_chunks[0]);
    }

    // Hybrid search configuration panel
    let hybrid_config = vec![
        format!(
            "Hybrid Search: {}",
            if app.embedders_component.hybrid_enabled {
                "Enabled"
            } else {
                "Disabled"
            }
        ),
        format!(
            "Semantic Ratio: {:.1}",
            app.embedders_component.semantic_ratio
        ),
        String::new(),
        "Press 'h' to toggle hybrid search".to_string(),
        "Press '[' / ']' to adjust semantic ratio".to_string(),
    ];

    let hybrid_widget = Paragraph::new(
        hybrid_config
            .iter()
            .map(|line| Line::from(line.as_str()))
            .collect::<Vec<_>>(),
    )
    .block(
        Block::default()
            .title(" Hybrid Search Configuration ")
            .title_style(
                Style::default()
                    .fg(colors::MEILI_PINK)
                    .add_modifier(Modifier::BOLD),
            )
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(colors::MEILI_PINK))
            .style(Style::default().bg(colors::MEILI_DARKER)),
    )
    .style(Style::default().fg(colors::MEILI_WHITE));

    f.render_widget(hybrid_widget, right_chunks[1]);

    // Draw add embedder dialog if active
    if app.embedders_component.show_add_dialog {
        draw_add_embedder_dialog(f, app);
    }
}

/// Draw the add embedder dialog
fn draw_add_embedder_dialog(f: &mut Frame, app: &App) {
    use crate::app::components::embedders::{AddEmbedderField, EmbedderSource};

    let area = centered_rect(70, 80, f.area());

    // Build dialog fields
    let dialog = &app.embedders_component.add_dialog;

    let mut lines = vec![Line::from("Configure your embedder:"), Line::from("")];

    // Name field
    let name_style = if dialog.active_field == AddEmbedderField::Name {
        Style::default()
            .fg(colors::MEILI_PINK_LIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(colors::MEILI_WHITE)
    };
    lines.push(Line::from(vec![
        Span::styled("Name: ", name_style),
        Span::raw(&dialog.name),
        if dialog.active_field == AddEmbedderField::Name {
            Span::styled("_", Style::default().add_modifier(Modifier::RAPID_BLINK))
        } else {
            Span::raw("")
        },
    ]));

    // Source field
    let source_style = if dialog.active_field == AddEmbedderField::Source {
        Style::default()
            .fg(colors::MEILI_PINK_LIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(colors::MEILI_WHITE)
    };
    lines.push(Line::from(vec![
        Span::styled("Source: ", source_style),
        Span::raw(dialog.source.to_string()),
        if dialog.active_field == AddEmbedderField::Source {
            Span::styled(" (← → to change)", Style::default().fg(colors::MEILI_GRAY))
        } else {
            Span::raw("")
        },
    ]));

    // Model field
    let model_style = if dialog.active_field == AddEmbedderField::Model {
        Style::default()
            .fg(colors::MEILI_PINK_LIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(colors::MEILI_WHITE)
    };
    lines.push(Line::from(vec![
        Span::styled("Model: ", model_style),
        Span::raw(&dialog.model),
        if dialog.active_field == AddEmbedderField::Model {
            Span::styled(" (← → to change)", Style::default().fg(colors::MEILI_GRAY))
        } else {
            Span::raw("")
        },
    ]));

    // API Key field
    let api_key_style = if dialog.active_field == AddEmbedderField::ApiKey {
        Style::default()
            .fg(colors::MEILI_PINK_LIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(colors::MEILI_WHITE)
    };
    lines.push(Line::from(vec![
        Span::styled("API Key: ", api_key_style),
        Span::raw(if dialog.api_key.is_empty() { "" } else { "***" }),
        if dialog.active_field == AddEmbedderField::ApiKey {
            Span::styled("_", Style::default().add_modifier(Modifier::RAPID_BLINK))
        } else {
            Span::raw("")
        },
    ]));

    // Document Template field
    let template_style = if dialog.active_field == AddEmbedderField::DocumentTemplate {
        Style::default()
            .fg(colors::MEILI_PINK_LIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(colors::MEILI_WHITE)
    };
    lines.push(Line::from(vec![
        Span::styled("Document Template: ", template_style),
        Span::raw(&dialog.document_template),
        if dialog.active_field == AddEmbedderField::DocumentTemplate {
            Span::styled("_", Style::default().add_modifier(Modifier::RAPID_BLINK))
        } else {
            Span::raw("")
        },
    ]));

    // REST URL field (only for REST source)
    if matches!(dialog.source, EmbedderSource::Rest) {
        let rest_url_style = if dialog.active_field == AddEmbedderField::RestUrl {
            Style::default()
                .fg(colors::MEILI_PINK_LIGHT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(colors::MEILI_WHITE)
        };
        lines.push(Line::from(vec![
            Span::styled("REST URL: ", rest_url_style),
            Span::raw(&dialog.rest_url),
            if dialog.active_field == AddEmbedderField::RestUrl {
                Span::styled("_", Style::default().add_modifier(Modifier::RAPID_BLINK))
            } else {
                Span::raw("")
            },
        ]));
    }

    // Dimensions field (optional)
    let dimensions_style = if dialog.active_field == AddEmbedderField::Dimensions {
        Style::default()
            .fg(colors::MEILI_PINK_LIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(colors::MEILI_WHITE)
    };
    lines.push(Line::from(vec![
        Span::styled("Dimensions (optional): ", dimensions_style),
        Span::raw(&dialog.dimensions),
        if dialog.active_field == AddEmbedderField::Dimensions {
            Span::styled("_", Style::default().add_modifier(Modifier::RAPID_BLINK))
        } else {
            Span::raw("")
        },
    ]));

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Tab", Style::default().fg(colors::MEILI_PINK)),
        Span::raw(" - Next field  "),
        Span::styled("Shift+Tab", Style::default().fg(colors::MEILI_PINK)),
        Span::raw(" - Previous field"),
    ]));
    lines.push(Line::from(vec![
        Span::styled("Enter", Style::default().fg(colors::MEILI_GREEN)),
        Span::raw(" - Save  "),
        Span::styled("Esc", Style::default().fg(colors::MEILI_RED)),
        Span::raw(" - Cancel"),
    ]));

    let dialog_widget = Paragraph::new(lines)
        .block(
            Block::default()
                .title(" Add Embedder ")
                .title_style(
                    Style::default()
                        .fg(colors::MEILI_PINK)
                        .add_modifier(Modifier::BOLD),
                )
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(colors::MEILI_PINK))
                .style(Style::default().bg(colors::MEILI_DARKER)),
        )
        .style(Style::default().fg(colors::MEILI_WHITE));

    f.render_widget(Clear, area);
    f.render_widget(dialog_widget, area);
}

async fn handle_embedders_keys(app: &mut App, key: KeyEvent) {
    use crate::app::components::embedders::{AddEmbedderField, EmbedderSource};

    // If dialog is showing, handle dialog keys
    if app.embedders_component.show_add_dialog {
        match key.code {
            KeyCode::Esc => {
                app.embedders_component.show_add_dialog = false;
                app.exit_edit_mode();
                app.embedders_component.add_dialog =
                    crate::app::components::embedders::AddEmbedderDialog::new();
                app.set_status("Cancelled adding embedder".to_string(), MessageLevel::Info);
                return;
            }
            KeyCode::Enter => {
                // Save the embedder
                match app.embedders_component.add_embedder(&app.embedders_component.add_dialog.clone()).await {
                    Ok(_) => {
                        app.set_status("Embedder added successfully".to_string(), crate::app::MessageLevel::Success);
                    }
                    Err(e) => {
                        app.set_status(format!("Failed to add embedder: {}", e), crate::app::MessageLevel::Error);
                    }
                }
                app.embedders_component.show_add_dialog = false;
                app.exit_edit_mode();
                app.embedders_component.add_dialog =
                    crate::app::components::embedders::AddEmbedderDialog::new();
                return;
            }
            KeyCode::Tab => {
                app.embedders_component.add_dialog.next_field();
                return;
            }
            KeyCode::BackTab => {
                app.embedders_component.add_dialog.prev_field();
                return;
            }
            KeyCode::Left => {
                // Change selection for Source and Model fields
                match app.embedders_component.add_dialog.active_field {
                    AddEmbedderField::Source => {
                        // Cycle through sources
                        let sources = vec![
                            EmbedderSource::OpenAi,
                            EmbedderSource::Cohere,
                            EmbedderSource::HuggingFace,
                            EmbedderSource::Voyage,
                            EmbedderSource::Mistral,
                            EmbedderSource::Cloudflare,
                            EmbedderSource::Rest,
                        ];
                        let current_idx = app.embedders_component.add_dialog.source_idx;
                        if current_idx > 0 {
                            app.embedders_component.add_dialog.source_idx = current_idx - 1;
                            app.embedders_component.add_dialog.source =
                                sources[current_idx - 1].clone();
                            // Update model to first available for new source
                            if let Some(first_model) = app
                                .embedders_component
                                .add_dialog
                                .source
                                .available_models()
                                .first()
                            {
                                app.embedders_component.add_dialog.model = first_model.to_string();
                                app.embedders_component.add_dialog.model_idx = 0;
                            }
                        }
                    }
                    AddEmbedderField::Model => {
                        // Cycle through models for current source
                        let models = app.embedders_component.add_dialog.source.available_models();
                        let current_idx = app.embedders_component.add_dialog.model_idx;
                        if current_idx > 0 && !models.is_empty() {
                            app.embedders_component.add_dialog.model_idx = current_idx - 1;
                            app.embedders_component.add_dialog.model =
                                models[current_idx - 1].to_string();
                        }
                    }
                    _ => {}
                }
                return;
            }
            KeyCode::Right => {
                // Change selection for Source and Model fields
                match app.embedders_component.add_dialog.active_field {
                    AddEmbedderField::Source => {
                        // Cycle through sources
                        let sources = vec![
                            EmbedderSource::OpenAi,
                            EmbedderSource::Cohere,
                            EmbedderSource::HuggingFace,
                            EmbedderSource::Voyage,
                            EmbedderSource::Mistral,
                            EmbedderSource::Cloudflare,
                            EmbedderSource::Rest,
                        ];
                        let current_idx = app.embedders_component.add_dialog.source_idx;
                        if current_idx < sources.len() - 1 {
                            app.embedders_component.add_dialog.source_idx = current_idx + 1;
                            app.embedders_component.add_dialog.source =
                                sources[current_idx + 1].clone();
                            // Update model to first available for new source
                            if let Some(first_model) = app
                                .embedders_component
                                .add_dialog
                                .source
                                .available_models()
                                .first()
                            {
                                app.embedders_component.add_dialog.model = first_model.to_string();
                                app.embedders_component.add_dialog.model_idx = 0;
                            }
                        }
                    }
                    AddEmbedderField::Model => {
                        // Cycle through models for current source
                        let models = app.embedders_component.add_dialog.source.available_models();
                        let current_idx = app.embedders_component.add_dialog.model_idx;
                        if current_idx < models.len() - 1 {
                            app.embedders_component.add_dialog.model_idx = current_idx + 1;
                            app.embedders_component.add_dialog.model =
                                models[current_idx + 1].to_string();
                        }
                    }
                    _ => {}
                }
                return;
            }
            KeyCode::Backspace => {
                // Remove character from text fields
                match app.embedders_component.add_dialog.active_field {
                    AddEmbedderField::Name => {
                        app.embedders_component.add_dialog.name.pop();
                    }
                    AddEmbedderField::ApiKey => {
                        app.embedders_component.add_dialog.api_key.pop();
                    }
                    AddEmbedderField::DocumentTemplate => {
                        app.embedders_component.add_dialog.document_template.pop();
                    }
                    AddEmbedderField::Dimensions => {
                        app.embedders_component.add_dialog.dimensions.pop();
                    }
                    AddEmbedderField::RestUrl => {
                        app.embedders_component.add_dialog.rest_url.pop();
                    }
                    _ => {}
                }
                return;
            }
            KeyCode::Char(c) => {
                // Add character to text fields
                match app.embedders_component.add_dialog.active_field {
                    AddEmbedderField::Name => {
                        app.embedders_component.add_dialog.name.push(c);
                    }
                    AddEmbedderField::ApiKey => {
                        app.embedders_component.add_dialog.api_key.push(c);
                    }
                    AddEmbedderField::DocumentTemplate => {
                        app.embedders_component.add_dialog.document_template.push(c);
                    }
                    AddEmbedderField::Dimensions => {
                        if c.is_numeric() {
                            app.embedders_component.add_dialog.dimensions.push(c);
                        }
                    }
                    AddEmbedderField::RestUrl => {
                        app.embedders_component.add_dialog.rest_url.push(c);
                    }
                    _ => {}
                }
                return;
            }
            _ => {
                return;
            }
        }
    }

    // Normal embedders screen keys
    match key.code {
        KeyCode::Char('r') => {
            app.embedders_component.refresh().await;
            app.set_status("Embedders refreshed".to_string(), MessageLevel::Success);
        }
        KeyCode::Up => {
            // Navigate index list
            if app.embedders_component.selected_index_idx > 0 {
                app.embedders_component.selected_index_idx -= 1;
                app.embedders_component
                    .select_index(app.embedders_component.selected_index_idx)
                    .await;
            }
        }
        KeyCode::Down => {
            // Navigate index list
            if app.embedders_component.selected_index_idx
                < app
                    .embedders_component
                    .available_indexes
                    .len()
                    .saturating_sub(1)
            {
                app.embedders_component.selected_index_idx += 1;
                app.embedders_component
                    .select_index(app.embedders_component.selected_index_idx)
                    .await;
            }
        }
        KeyCode::Left => {
            // Navigate embedders list
            if app.embedders_component.selected_embedder_idx > 0 {
                app.embedders_component.selected_embedder_idx -= 1;
            }
        }
        KeyCode::Right => {
            // Navigate embedders list
            if app.embedders_component.selected_embedder_idx
                < app.embedders_component.embedders.len().saturating_sub(1)
            {
                app.embedders_component.selected_embedder_idx += 1;
            }
        }
        KeyCode::Char('h') => {
            // Toggle hybrid search
            app.embedders_component.hybrid_enabled = !app.embedders_component.hybrid_enabled;
            app.set_status(
                format!(
                    "Hybrid search {}",
                    if app.embedders_component.hybrid_enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ),
                MessageLevel::Info,
            );
        }
        KeyCode::Char('[') => {
            // Decrease semantic ratio
            if app.embedders_component.semantic_ratio > 0.0 {
                app.embedders_component.semantic_ratio =
                    (app.embedders_component.semantic_ratio - 0.1).max(0.0);
                app.set_status(
                    format!(
                        "Semantic ratio: {:.1}",
                        app.embedders_component.semantic_ratio
                    ),
                    MessageLevel::Info,
                );
            }
        }
        KeyCode::Char(']') => {
            // Increase semantic ratio
            if app.embedders_component.semantic_ratio < 1.0 {
                app.embedders_component.semantic_ratio =
                    (app.embedders_component.semantic_ratio + 0.1).min(1.0);
                app.set_status(
                    format!(
                        "Semantic ratio: {:.1}",
                        app.embedders_component.semantic_ratio
                    ),
                    MessageLevel::Info,
                );
            }
        }
        KeyCode::Char('n') => {
            // Add new embedder - show dialog
            if app.embedders_component.selected_index.is_some() {
                app.embedders_component.show_add_dialog = true;
                app.enter_edit_mode();
                app.set_status("Add new embedder".to_string(), MessageLevel::Info);
            } else {
                app.set_status(
                    "Please select an index first".to_string(),
                    MessageLevel::Warning,
                );
            }
        }
        KeyCode::Char('d') => {
            // Delete selected embedder
            if !app.embedders_component.embedders.is_empty() {
                match app.embedders_component
                    .remove_embedder(app.embedders_component.selected_embedder_idx)
                    .await {
                    Ok(_) => {
                        app.set_status("Embedder removed".to_string(), MessageLevel::Success);
                    }
                    Err(e) => {
                        app.set_status(format!("Failed to remove embedder: {}", e), MessageLevel::Error);
                    }
                }
            }
        }
        KeyCode::Enter => {
            // Show embedder details
            if !app.embedders_component.embedders.is_empty() {
                app.embedders_component.show_details = true;
                app.set_status(
                    "Loading embedder details...".to_string(),
                    MessageLevel::Info,
                );
            }
        }
        _ => {}
    }
}

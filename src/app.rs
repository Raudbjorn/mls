use self::components::{
    dashboard::Dashboard, embedders::EmbeddersComponent, indexes::IndexesComponent,
    search::SearchComponent, settings::SettingsComponent, tasks::TasksComponent,
};
use crate::discovery::MeiliConfig;
use anyhow::Result;
use meilisearch_sdk::client::Client;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Main application state
pub struct App {
    /// Current running state
    pub state: AppState,
    /// The active screen/component
    pub current_screen: Screen,
    /// Previous screen for navigation
    pub previous_screen: Option<Screen>,
    /// Meilisearch client
    pub client: Arc<Client>,
    /// Configuration
    pub config: MeiliConfig,
    /// Message channel sender for async operations
    pub tx: mpsc::UnboundedSender<AppMessage>,
    /// Message channel receiver
    pub rx: Option<mpsc::UnboundedReceiver<AppMessage>>,
    /// Components
    pub dashboard: Dashboard,
    pub search_component: SearchComponent,
    pub indexes_component: IndexesComponent,
    pub tasks_component: TasksComponent,
    pub settings_component: SettingsComponent,
    pub embedders_component: EmbeddersComponent,
    /// Global status message
    pub status_message: Option<StatusMessage>,
    /// Show help popup
    pub show_help: bool,
    /// Input mode for various inputs
    pub input_mode: InputMode,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppState {
    Running,
    Quitting,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    Dashboard,
    Search,
    Indexes,
    Tasks,
    Settings,
    Embedders,
}

impl std::fmt::Display for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Screen::Dashboard => write!(f, "Dashboard"),
            Screen::Search => write!(f, "Search"),
            Screen::Indexes => write!(f, "Indexes"),
            Screen::Tasks => write!(f, "Tasks"),
            Screen::Settings => write!(f, "Settings"),
            Screen::Embedders => write!(f, "AI/Embedders"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum InputMode {
    Normal,
    Editing,
    Selecting,
}

#[derive(Debug, Clone)]
pub struct StatusMessage {
    pub text: String,
    pub level: MessageLevel,
    pub timestamp: std::time::Instant,
}

#[derive(Debug, Clone)]
pub enum MessageLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// Messages for async communication
#[derive(Debug, Clone)]
pub enum AppMessage {
    /// Update status message
    Status(String, MessageLevel),
    /// Search results received
    SearchResults(SearchResults),
    /// Tasks updated
    TasksUpdated(Vec<Task>),
    /// Indexes updated
    IndexesUpdated(Vec<Index>),
    /// Server status updated
    ServerStatus(ServerInfo),
    /// Error occurred
    Error(String),
    /// Generic refresh
    Refresh,
}

// Placeholder structs - these would be properly defined based on Meilisearch SDK types
#[derive(Debug, Clone)]
pub struct SearchResults {
    pub hits: Vec<serde_json::Value>,
    pub query: String,
    pub processing_time_ms: u64,
    pub total_hits: usize,
}

#[derive(Debug, Clone)]
pub struct Task {
    pub uid: u32,
    pub index_uid: Option<String>,
    pub status: String,
    pub task_type: String,
    pub details: Option<serde_json::Value>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Index {
    pub uid: String,
    pub primary_key: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct ServerInfo {
    pub version: String,
    pub db_size: String,
    pub last_update: Option<String>,
}

impl App {
    /// Create a new App instance
    pub async fn new(config: MeiliConfig) -> Result<Self> {
        let client = Arc::new(Client::new(&config.host, config.master_key.as_deref())?);

        let (tx, rx) = mpsc::unbounded_channel();

        Ok(Self {
            state: AppState::Running,
            current_screen: Screen::Dashboard,
            previous_screen: None,
            client: client.clone(),
            tx: tx.clone(),
            rx: Some(rx),
            dashboard: Dashboard::new(client.clone()),
            search_component: SearchComponent::new(client.clone()),
            indexes_component: IndexesComponent::new(client.clone()),
            tasks_component: TasksComponent::new(client.clone()),
            settings_component: SettingsComponent::new(client.clone()),
            embedders_component: EmbeddersComponent::with_config(
                client.clone(),
                config.host.clone(),
                config.master_key.clone(),
            ),
            status_message: None,
            show_help: false,
            input_mode: InputMode::Normal,
            config,
        })
    }

    /// Navigate to a specific screen
    pub fn navigate_to(&mut self, screen: Screen) {
        if self.current_screen != screen {
            self.previous_screen = Some(self.current_screen.clone());
            self.current_screen = screen;
        }
    }

    /// Initialize data for current screen if needed
    pub async fn init_current_screen(&mut self) {
        match self.current_screen {
            Screen::Indexes if self.indexes_component.indexes.is_empty() => {
                self.indexes_component.refresh().await;
            }
            Screen::Tasks if self.tasks_component.tasks.is_empty() => {
                self.tasks_component.refresh().await;
            }
            Screen::Settings if self.settings_component.available_indexes.is_empty() => {
                self.settings_component.refresh().await;
            }
            Screen::Embedders => {
                self.embedders_component.refresh().await;
            }
            _ => {}
        }
    }

    /// Go back to the previous screen
    pub fn navigate_back(&mut self) {
        if let Some(prev) = self.previous_screen.take() {
            let current = self.current_screen.clone();
            self.current_screen = prev;
            self.previous_screen = Some(current);
        }
    }

    /// Set a status message
    pub fn set_status(&mut self, text: String, level: MessageLevel) {
        self.status_message = Some(StatusMessage {
            text,
            level,
            timestamp: std::time::Instant::now(),
        });
    }

    /// Clear status message if it's older than duration
    pub fn clear_old_status(&mut self, duration: std::time::Duration) {
        if let Some(ref status) = self.status_message {
            if status.timestamp.elapsed() > duration {
                self.status_message = None;
            }
        }
    }

    /// Handle messages from async operations
    pub async fn handle_message(&mut self, message: AppMessage) {
        match message {
            AppMessage::Status(text, level) => {
                self.set_status(text, level);
            }
            AppMessage::SearchResults(results) => {
                self.search_component.update_results(results);
            }
            AppMessage::TasksUpdated(tasks) => {
                self.tasks_component.update_tasks(tasks);
            }
            AppMessage::IndexesUpdated(indexes) => {
                self.indexes_component.update_indexes(indexes);
            }
            AppMessage::ServerStatus(info) => {
                self.dashboard.update_server_info(info);
            }
            AppMessage::Error(err) => {
                self.set_status(err, MessageLevel::Error);
            }
            AppMessage::Refresh => {
                // Trigger refresh of current component
                match self.current_screen {
                    Screen::Dashboard => self.dashboard.refresh().await,
                    Screen::Search => self.search_component.refresh().await,
                    Screen::Indexes => self.indexes_component.refresh().await,
                    Screen::Tasks => self.tasks_component.refresh().await,
                    Screen::Settings => self.settings_component.refresh().await,
                    Screen::Embedders => self.embedders_component.refresh().await,
                }
            }
        }
    }

    /// Check if we should quit
    pub fn should_quit(&self) -> bool {
        matches!(self.state, AppState::Quitting)
    }

    /// Quit the application
    pub fn quit(&mut self) {
        self.state = AppState::Quitting;
    }

    /// Toggle help display
    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    /// Enter edit mode
    pub fn enter_edit_mode(&mut self) {
        self.input_mode = InputMode::Editing;
    }

    /// Exit edit mode
    pub fn exit_edit_mode(&mut self) {
        self.input_mode = InputMode::Normal;
    }
}

// Component trait that all screen components should implement
pub trait Component {
    /// Initialize the component
    fn init(&mut self) -> impl std::future::Future<Output = ()> + Send;

    /// Refresh component data
    fn refresh(&mut self) -> impl std::future::Future<Output = ()> + Send;

    /// Handle key events
    fn handle_key(&mut self, key: crossterm::event::KeyEvent);

    /// Get component name
    fn name(&self) -> &str;
}

// Placeholder component modules
pub mod components {
    use super::*;

    pub mod dashboard {
        use super::*;

        pub struct Dashboard {
            client: Arc<Client>,
            pub server_info: Option<ServerInfo>, // Make this public
        }

        impl Dashboard {
            pub fn new(client: Arc<Client>) -> Self {
                Self {
                    client,
                    server_info: None,
                }
            }

            pub async fn refresh(&mut self) {
                // Fetch server info
                if let Ok(stats) = self.client.get_stats().await {
                    // Get version from the client separately
                    let version = if let Ok(ver) = self.client.get_version().await {
                        ver.pkg_version
                    } else {
                        "Unknown".to_string()
                    };

                    let info = ServerInfo {
                        version,
                        db_size: format!("{} bytes", stats.database_size),
                        last_update: stats.last_update.map(|dt| format!("{}", dt)),
                    };
                    self.server_info = Some(info);
                }
            }

            pub fn update_server_info(&mut self, info: ServerInfo) {
                self.server_info = Some(info);
            }
        }
    }

    pub mod search {
        use super::*;
        use std::path::PathBuf;

        pub struct SearchComponent {
            client: Arc<Client>,
            pub search_results: Option<SearchResults>,
            pub current_query: String, // Make this public for now
            pub selected_index: Option<String>,
            pub selected_result: usize,
            // Hybrid search settings
            pub hybrid_enabled: bool,
            pub selected_embedder: Option<String>,
            pub semantic_ratio: f32,
            // Multimodal search settings
            pub multimodal_enabled: bool,
            pub image_path: Option<PathBuf>,
            pub image_base64: Option<String>,
            pub show_file_picker: bool,
            pub file_picker: FilePickerDialog,
        }

        pub struct FilePickerDialog {
            pub current_path: String,
            pub selected_file: Option<PathBuf>,
            pub files: Vec<PathBuf>,
            pub selected_idx: usize,
        }

        impl FilePickerDialog {
            pub fn new() -> Self {
                Self {
                    current_path: std::env::current_dir()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    selected_file: None,
                    files: Vec::new(),
                    selected_idx: 0,
                }
            }

            pub fn load_current_directory(&mut self) {
                self.files.clear();
                if let Ok(entries) = std::fs::read_dir(&self.current_path) {
                    for entry in entries.flatten() {
                        if let Ok(metadata) = entry.metadata() {
                            // Only show files, not directories for now
                            if metadata.is_file() {
                                if let Some(ext) = entry.path().extension() {
                                    // Only show image files
                                    let ext_str = ext.to_string_lossy().to_lowercase();
                                    if matches!(ext_str.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp") {
                                        self.files.push(entry.path());
                                    }
                                }
                            }
                        }
                    }
                }
                self.files.sort();
            }

            pub fn select_file(&mut self) {
                if self.selected_idx < self.files.len() {
                    self.selected_file = Some(self.files[self.selected_idx].clone());
                }
            }
        }

        impl SearchComponent {
            pub fn new(client: Arc<Client>) -> Self {
                Self {
                    client,
                    search_results: None,
                    current_query: String::new(),
                    selected_index: None,
                    selected_result: 0,
                    hybrid_enabled: false,
                    selected_embedder: None,
                    semantic_ratio: 0.5,
                    multimodal_enabled: false,
                    image_path: None,
                    image_base64: None,
                    show_file_picker: false,
                    file_picker: FilePickerDialog::new(),
                }
            }

            pub fn encode_image(&mut self) -> Result<(), String> {
                use base64::{Engine as _, engine::general_purpose};

                let Some(ref path) = self.image_path else {
                    return Err("No image selected".to_string());
                };

                // Read the image file
                let image_data = std::fs::read(path)
                    .map_err(|e| format!("Failed to read image: {}", e))?;

                // Encode to base64
                let encoded = general_purpose::STANDARD.encode(&image_data);
                self.image_base64 = Some(encoded);

                Ok(())
            }

            pub fn clear_image(&mut self) {
                self.image_path = None;
                self.image_base64 = None;
                self.multimodal_enabled = false;
            }

            pub async fn refresh(&mut self) {
                // Re-run current search if any
                if !self.current_query.is_empty() {
                    self.execute_search().await;
                }
            }

            pub async fn execute_search(&mut self) {
                if self.current_query.is_empty() {
                    return;
                }

                // Get the first available index to search in
                if self.selected_index.is_none() {
                    if let Ok(indexes) = self.client.list_all_indexes().await {
                        if let Some(first_index) = indexes.results.first() {
                            self.selected_index = Some(first_index.uid.clone());
                        }
                    }
                }

                if let Some(ref index_name) = self.selected_index {
                    let index = self.client.index(index_name);

                    // Execute search
                    if let Ok(results) = index
                        .search()
                        .with_query(&self.current_query)
                        .with_limit(20)
                        .execute::<serde_json::Value>()
                        .await
                    {
                        self.search_results = Some(SearchResults {
                            hits: results.hits.into_iter().map(|hit| hit.result).collect(),
                            query: self.current_query.clone(),
                            processing_time_ms: results.processing_time_ms as u64,
                            total_hits: results.estimated_total_hits.unwrap_or(0),
                        });
                        self.selected_result = 0;
                    }
                }
            }

            pub fn update_results(&mut self, results: SearchResults) {
                self.search_results = Some(results);
            }
        }
    }

    pub mod indexes {
        use super::*;

        pub struct IndexesComponent {
            client: Arc<Client>,
            pub indexes: Vec<Index>,
            pub selected_index: usize,
            pub show_details: bool,
            pub index_stats: Option<serde_json::Value>,
        }

        impl IndexesComponent {
            pub fn new(client: Arc<Client>) -> Self {
                Self {
                    client,
                    indexes: Vec::new(),
                    selected_index: 0,
                    show_details: false,
                    index_stats: None,
                }
            }

            pub async fn refresh(&mut self) {
                // Fetch indexes
                if let Ok(indexes_result) = self.client.list_all_indexes().await {
                    self.indexes = indexes_result
                        .results
                        .into_iter()
                        .map(|idx| Index {
                            uid: idx.uid,
                            primary_key: idx.primary_key,
                            created_at: format!("{:?}", idx.created_at),
                            updated_at: format!("{:?}", idx.updated_at),
                        })
                        .collect();
                }
            }

            pub async fn get_selected_stats(&mut self) {
                if let Some(selected) = self.indexes.get(self.selected_index) {
                    let index = self.client.index(&selected.uid);
                    if let Ok(stats) = index.get_stats().await {
                        // Create a manual JSON representation since IndexStats doesn't implement Serialize
                        let stats_json = serde_json::json!({
                            "number_of_documents": stats.number_of_documents,
                            "is_indexing": stats.is_indexing,
                            "field_distribution": stats.field_distribution
                        });
                        self.index_stats = Some(stats_json);
                    }
                }
            }

            pub fn update_indexes(&mut self, indexes: Vec<Index>) {
                self.indexes = indexes;
            }
        }
    }

    pub mod tasks {
        use super::*;

        pub struct TasksComponent {
            client: Arc<Client>,
            pub tasks: Vec<Task>,
            pub selected_task: usize,
            auto_refresh: bool,
        }

        impl TasksComponent {
            pub fn new(client: Arc<Client>) -> Self {
                Self {
                    client,
                    tasks: Vec::new(),
                    selected_task: 0,
                    auto_refresh: true,
                }
            }

            pub async fn refresh(&mut self) {
                // Fetch tasks - for now, just show a placeholder
                // TODO: Fix mapping of task fields from SDK
                self.tasks = vec![Task {
                    uid: 1,
                    index_uid: Some("placeholder".to_string()),
                    status: "Tasks API integration in progress".to_string(),
                    task_type: "Info".to_string(),
                    details: None,
                    started_at: None,
                    finished_at: None,
                }];
            }

            pub fn update_tasks(&mut self, tasks: Vec<Task>) {
                self.tasks = tasks;
            }
        }
    }

    pub mod settings {
        use super::*;

        pub struct SettingsComponent {
            client: Arc<Client>,
            pub selected_index: Option<String>,
            pub current_settings: Option<serde_json::Value>,
            pub available_indexes: Vec<String>,
            pub selected_index_idx: usize,
        }

        impl SettingsComponent {
            pub fn new(client: Arc<Client>) -> Self {
                Self {
                    client,
                    selected_index: None,
                    current_settings: None,
                    available_indexes: Vec::new(),
                    selected_index_idx: 0,
                }
            }

            pub async fn refresh(&mut self) {
                // Get list of indexes if not already loaded
                if self.available_indexes.is_empty() {
                    if let Ok(indexes) = self.client.list_all_indexes().await {
                        self.available_indexes =
                            indexes.results.into_iter().map(|idx| idx.uid).collect();

                        // Select first index if available
                        if !self.available_indexes.is_empty() && self.selected_index.is_none() {
                            self.selected_index = Some(self.available_indexes[0].clone());
                        }
                    }
                }

                // Fetch settings for selected index
                if let Some(ref index_name) = self.selected_index {
                    let index = self.client.index(index_name);

                    // Get settings - use Debug format as workaround if not Serializable
                    if let Ok(settings) = index.get_settings().await {
                        let settings_json = serde_json::json!({
                            "settings": format!("{:?}", settings)
                        });
                        self.current_settings = Some(settings_json);
                    }
                }
            }

            pub async fn select_index(&mut self, idx: usize) {
                if idx < self.available_indexes.len() {
                    self.selected_index_idx = idx;
                    self.selected_index = Some(self.available_indexes[idx].clone());

                    // Fetch settings for the new index
                    if let Some(ref index_name) = self.selected_index {
                        let index = self.client.index(index_name);

                        if let Ok(settings) = index.get_settings().await {
                            let settings_json = serde_json::json!({
                                "settings": format!("{:?}", settings)
                            });
                            self.current_settings = Some(settings_json);
                        }
                    }
                }
            }
        }
    }

    pub mod embedders {
        use super::*;
        use serde::{Deserialize, Serialize};

        #[derive(Debug, Clone, Serialize, Deserialize)]
        pub struct EmbedderConfig {
            pub name: String,
            pub source: String,
            pub model: Option<String>,
            #[serde(skip)]
            pub api_key_set: bool,
            pub document_template: Option<String>,
            pub dimensions: Option<usize>,
        }

        #[derive(Debug, Clone)]
        pub enum EmbedderSource {
            OpenAi,
            Cohere,
            HuggingFace,
            Voyage,
            Mistral,
            Cloudflare,
            Rest,
        }

        impl EmbedderSource {
            pub fn as_str(&self) -> &str {
                match self {
                    EmbedderSource::OpenAi => "openAi",
                    EmbedderSource::Cohere => "cohere",
                    EmbedderSource::HuggingFace => "huggingFace",
                    EmbedderSource::Voyage => "voyage",
                    EmbedderSource::Mistral => "mistral",
                    EmbedderSource::Cloudflare => "cloudflare",
                    EmbedderSource::Rest => "rest",
                }
            }

            pub fn available_models(&self) -> Vec<&str> {
                match self {
                    EmbedderSource::OpenAi => vec![
                        "text-embedding-3-small",
                        "text-embedding-3-large",
                        "text-embedding-ada-002",
                    ],
                    EmbedderSource::Cohere => vec![
                        "embed-english-v3.0",
                        "embed-multilingual-v3.0",
                        "embed-english-light-v3.0",
                        "embed-multilingual-light-v3.0",
                    ],
                    EmbedderSource::HuggingFace => vec![
                        "BAAI/bge-small-en-v1.5",
                        "sentence-transformers/all-MiniLM-L6-v2",
                        "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2",
                    ],
                    EmbedderSource::Voyage => vec![
                        "voyage-3",
                        "voyage-3-lite",
                        "voyage-code-3",
                        "voyage-finance-2",
                        "voyage-law-2",
                    ],
                    EmbedderSource::Mistral => vec!["mistral-embed"],
                    EmbedderSource::Cloudflare => vec![
                        "@cf/baai/bge-base-en-v1.5",
                        "@cf/baai/bge-large-en-v1.5",
                        "@cf/baai/bge-small-en-v1.5",
                    ],
                    _ => vec![],
                }
            }
        }

        impl std::fmt::Display for EmbedderSource {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.as_str())
            }
        }

        #[derive(Clone)]
        pub struct AddEmbedderDialog {
            pub name: String,
            pub source: EmbedderSource,
            pub source_idx: usize,
            pub model: String,
            pub model_idx: usize,
            pub api_key: String,
            pub document_template: String,
            pub dimensions: String,
            pub rest_url: String,
            pub active_field: AddEmbedderField,
        }

        #[derive(Debug, Clone, PartialEq)]
        pub enum AddEmbedderField {
            Name,
            Source,
            Model,
            ApiKey,
            DocumentTemplate,
            Dimensions,
            RestUrl,
        }

        impl AddEmbedderDialog {
            pub fn new() -> Self {
                Self {
                    name: String::new(),
                    source: EmbedderSource::OpenAi,
                    source_idx: 0,
                    model: "text-embedding-3-small".to_string(),
                    model_idx: 0,
                    api_key: String::new(),
                    document_template: "{{doc}}".to_string(),
                    dimensions: String::new(),
                    rest_url: String::new(),
                    active_field: AddEmbedderField::Name,
                }
            }

            pub fn next_field(&mut self) {
                self.active_field = match self.active_field {
                    AddEmbedderField::Name => AddEmbedderField::Source,
                    AddEmbedderField::Source => AddEmbedderField::Model,
                    AddEmbedderField::Model => AddEmbedderField::ApiKey,
                    AddEmbedderField::ApiKey => AddEmbedderField::DocumentTemplate,
                    AddEmbedderField::DocumentTemplate => {
                        if matches!(self.source, EmbedderSource::Rest) {
                            AddEmbedderField::RestUrl
                        } else {
                            AddEmbedderField::Dimensions
                        }
                    }
                    AddEmbedderField::Dimensions => AddEmbedderField::Name,
                    AddEmbedderField::RestUrl => AddEmbedderField::Dimensions,
                };
            }

            pub fn prev_field(&mut self) {
                self.active_field = match self.active_field {
                    AddEmbedderField::Name => AddEmbedderField::Dimensions,
                    AddEmbedderField::Source => AddEmbedderField::Name,
                    AddEmbedderField::Model => AddEmbedderField::Source,
                    AddEmbedderField::ApiKey => AddEmbedderField::Model,
                    AddEmbedderField::DocumentTemplate => AddEmbedderField::ApiKey,
                    AddEmbedderField::Dimensions => {
                        if matches!(self.source, EmbedderSource::Rest) {
                            AddEmbedderField::RestUrl
                        } else {
                            AddEmbedderField::DocumentTemplate
                        }
                    }
                    AddEmbedderField::RestUrl => AddEmbedderField::DocumentTemplate,
                };
            }

            pub fn to_config(&self) -> EmbedderConfig {
                EmbedderConfig {
                    name: self.name.clone(),
                    source: self.source.as_str().to_string(),
                    model: if self.model.is_empty() {
                        None
                    } else {
                        Some(self.model.clone())
                    },
                    api_key_set: !self.api_key.is_empty(),
                    document_template: if self.document_template.is_empty() {
                        None
                    } else {
                        Some(self.document_template.clone())
                    },
                    dimensions: self.dimensions.parse::<usize>().ok(),
                }
            }
        }

        pub struct EmbeddersComponent {
            client: Arc<Client>,
            host: String,
            master_key: Option<String>,
            pub available_indexes: Vec<String>,
            pub selected_index: Option<String>,
            pub selected_index_idx: usize,
            pub embedders: Vec<EmbedderConfig>,
            pub selected_embedder_idx: usize,
            pub show_add_dialog: bool,
            pub add_dialog: AddEmbedderDialog,
            pub show_details: bool,
            pub embedder_details: Option<serde_json::Value>,
            // For hybrid search configuration
            pub hybrid_enabled: bool,
            pub semantic_ratio: f32,
        }

        impl EmbeddersComponent {
            pub fn new(client: Arc<Client>) -> Self {
                Self {
                    client,
                    host: String::new(),
                    master_key: None,
                    available_indexes: Vec::new(),
                    selected_index: None,
                    selected_index_idx: 0,
                    embedders: Vec::new(),
                    selected_embedder_idx: 0,
                    show_add_dialog: false,
                    add_dialog: AddEmbedderDialog::new(),
                    show_details: false,
                    embedder_details: None,
                    hybrid_enabled: false,
                    semantic_ratio: 0.5,
                }
            }

            pub fn with_config(client: Arc<Client>, host: String, master_key: Option<String>) -> Self {
                Self {
                    client,
                    host,
                    master_key,
                    available_indexes: Vec::new(),
                    selected_index: None,
                    selected_index_idx: 0,
                    embedders: Vec::new(),
                    selected_embedder_idx: 0,
                    show_add_dialog: false,
                    add_dialog: AddEmbedderDialog::new(),
                    show_details: false,
                    embedder_details: None,
                    hybrid_enabled: false,
                    semantic_ratio: 0.5,
                }
            }

            pub async fn refresh(&mut self) {
                // Get list of indexes
                if self.available_indexes.is_empty() {
                    if let Ok(indexes) = self.client.list_all_indexes().await {
                        self.available_indexes =
                            indexes.results.into_iter().map(|idx| idx.uid).collect();

                        if !self.available_indexes.is_empty() && self.selected_index.is_none() {
                            self.selected_index = Some(self.available_indexes[0].clone());
                        }
                    }
                }

                // Get embedders for selected index
                if let Some(ref index_name) = self.selected_index {
                    let index_name_clone = index_name.clone();
                    self.fetch_embedders(&index_name_clone).await;
                }
            }

            pub async fn fetch_embedders(&mut self, index_name: &str) {
                self.embedders.clear();

                // Use HTTP API to fetch embedders directly
                if self.host.is_empty() {
                    return;
                }

                let url = format!("{}/indexes/{}/settings/embedders", self.host, index_name);
                let client = reqwest::Client::new();
                let mut req = client.get(&url);

                if let Some(ref key) = self.master_key {
                    req = req.header("Authorization", format!("Bearer {}", key));
                }

                match req.send().await {
                    Ok(response) => {
                        if response.status().is_success() {
                            if let Ok(embedders_map) = response.json::<std::collections::HashMap<String, serde_json::Value>>().await {
                                for (name, config) in embedders_map {
                                    if let Some(embedder) = Self::parse_embedder_config(name, config) {
                                        self.embedders.push(embedder);
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => {
                        // Failed to fetch, keep list empty
                    }
                }
            }

            fn parse_embedder_config(name: String, config: serde_json::Value) -> Option<EmbedderConfig> {
                let source = config.get("source")?.as_str()?.to_string();
                let model = config.get("model").and_then(|v| v.as_str()).map(|s| s.to_string());
                let document_template = config.get("documentTemplate")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let dimensions = config.get("dimensions")
                    .and_then(|v| v.as_u64())
                    .map(|d| d as usize);

                // Check if API key is set (it will be present but not show the value)
                let api_key_set = config.get("apiKey").is_some();

                Some(EmbedderConfig {
                    name,
                    source,
                    model,
                    api_key_set,
                    document_template,
                    dimensions,
                })
            }

            pub async fn select_index(&mut self, idx: usize) {
                if idx < self.available_indexes.len() {
                    self.selected_index_idx = idx;
                    self.selected_index = Some(self.available_indexes[idx].clone());

                    if let Some(ref index_name) = self.selected_index {
                        let index_name_clone = index_name.clone();
                        self.fetch_embedders(&index_name_clone).await;
                    }
                }
            }

            pub async fn add_embedder(&mut self, dialog: &AddEmbedderDialog) -> Result<(), String> {
                if self.host.is_empty() {
                    return Err("Host not configured".to_string());
                }

                let index_name = match &self.selected_index {
                    Some(name) => name.clone(),
                    None => return Err("No index selected".to_string()),
                };

                // Build embedder configuration JSON
                let mut embedder_config = serde_json::json!({
                    "source": dialog.source.as_str(),
                });

                if !dialog.model.is_empty() {
                    embedder_config["model"] = serde_json::Value::String(dialog.model.clone());
                }

                if !dialog.api_key.is_empty() {
                    embedder_config["apiKey"] = serde_json::Value::String(dialog.api_key.clone());
                }

                if !dialog.document_template.is_empty() {
                    embedder_config["documentTemplate"] = serde_json::Value::String(dialog.document_template.clone());
                }

                if let Ok(dims) = dialog.dimensions.parse::<usize>() {
                    embedder_config["dimensions"] = serde_json::Value::Number(dims.into());
                }

                if matches!(dialog.source, EmbedderSource::Rest) && !dialog.rest_url.is_empty() {
                    embedder_config["url"] = serde_json::Value::String(dialog.rest_url.clone());
                }

                // Update settings with new embedder
                let settings_update = serde_json::json!({
                    "embedders": {
                        dialog.name.clone(): embedder_config
                    }
                });

                let url = format!("{}/indexes/{}/settings", self.host, &index_name);
                let client = reqwest::Client::new();
                let mut req = client.patch(&url).json(&settings_update);

                if let Some(ref key) = self.master_key {
                    req = req.header("Authorization", format!("Bearer {}", key));
                }

                match req.send().await {
                    Ok(response) => {
                        if response.status().is_success() {
                            // Refresh embedders list
                            self.fetch_embedders(&index_name).await;
                            Ok(())
                        } else {
                            Err(format!("API error: {}", response.status()))
                        }
                    }
                    Err(e) => Err(format!("Request failed: {}", e)),
                }
            }

            pub async fn remove_embedder(&mut self, idx: usize) -> Result<(), String> {
                if idx >= self.embedders.len() {
                    return Err("Invalid embedder index".to_string());
                }

                if self.host.is_empty() {
                    return Err("Host not configured".to_string());
                }

                let Some(ref index_name) = self.selected_index else {
                    return Err("No index selected".to_string());
                };

                let embedder_name = &self.embedders[idx].name;

                // To remove an embedder, we set it to null in the settings
                let settings_update = serde_json::json!({
                    "embedders": {
                        embedder_name: serde_json::Value::Null
                    }
                });

                let url = format!("{}/indexes/{}/settings", self.host, index_name);
                let client = reqwest::Client::new();
                let mut req = client.patch(&url).json(&settings_update);

                if let Some(ref key) = self.master_key {
                    req = req.header("Authorization", format!("Bearer {}", key));
                }

                match req.send().await {
                    Ok(response) => {
                        if response.status().is_success() {
                            // Remove locally
                            self.embedders.remove(idx);
                            Ok(())
                        } else {
                            Err(format!("API error: {}", response.status()))
                        }
                    }
                    Err(e) => Err(format!("Request failed: {}", e)),
                }
            }
        }
    }
}

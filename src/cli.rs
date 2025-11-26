use clap::{Parser, Subcommand, ValueEnum};

/// Meilisearch TUI and CLI - A beautiful interface for managing Meilisearch
#[derive(Parser, Debug)]
#[command(name = "mls")]
#[command(author, version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    /// Meilisearch host URL (overrides auto-detection)
    #[arg(long, env = "MEILI_HTTP_ADDR")]
    pub host: Option<String>,

    /// Meilisearch master key (overrides auto-detection)
    #[arg(long, env = "MEILI_MASTER_KEY")]
    pub key: Option<String>,

    /// Output format for CLI commands
    #[arg(long, value_enum, default_value = "table")]
    pub output: OutputFormat,

    /// Verbose output
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum OutputFormat {
    /// Human-readable table format
    Table,
    /// JSON output
    Json,
    /// YAML output
    Yaml,
    /// Plain text
    Plain,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Start the interactive TUI (default when no command is given)
    #[command(alias = "ui")]
    Tui,

    /// Serve the TUI in the browser via WebSocket streaming
    #[command(alias = "web-ui")]
    Web {
        /// Host/interface to bind (default: 127.0.0.1)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Port to bind the web server
        #[arg(long, default_value = "8080")]
        port: u16,
    },

    /// Check server health and display version information
    #[command(alias = "health")]
    Status {
        /// Show detailed information
        #[arg(short, long)]
        detailed: bool,
    },

    /// Search within an index
    Search {
        /// Index UID
        index: String,
        /// Search query
        query: String,
        /// Maximum number of results
        #[arg(short, long, default_value = "10")]
        limit: usize,
        /// Offset for pagination
        #[arg(short, long, default_value = "0")]
        offset: usize,
        /// Attributes to retrieve (comma-separated)
        #[arg(short, long)]
        attributes: Option<String>,
        /// Filter expression
        #[arg(short, long)]
        filter: Option<String>,
        /// Sort expression
        #[arg(short, long)]
        sort: Option<String>,

        // AI-powered search parameters
        /// Enable hybrid search (keyword + semantic)
        #[arg(long)]
        hybrid: bool,
        /// Embedder name for semantic search
        #[arg(long)]
        embedder: Option<String>,
        /// Semantic ratio (0.0-1.0, default 0.5)
        #[arg(long)]
        semantic_ratio: Option<f32>,
        /// Custom vector for search (JSON array as string)
        #[arg(long)]
        vector: Option<String>,
        /// Retrieve vectors in response
        #[arg(long)]
        retrieve_vectors: bool,
        /// Show ranking scores
        #[arg(long)]
        show_ranking_score: bool,
        /// Ranking score threshold (0.0-1.0)
        #[arg(long)]
        ranking_score_threshold: Option<f32>,
        /// Image file path for multimodal search
        #[arg(long)]
        image: Option<String>,
    },

    /// Manage indexes
    #[command(subcommand)]
    Index(IndexCommands),

    /// Manage documents
    #[command(subcommand)]
    Documents(DocumentCommands),

    /// Manage API keys
    #[command(subcommand, alias = "keys")]
    ApiKeys(ApiKeyCommands),

    /// View and manage tasks
    #[command(subcommand, alias = "task")]
    Tasks(TaskCommands),

    /// Manage settings
    #[command(subcommand)]
    Settings(SettingsCommands),

    /// Manage experimental features
    #[command(subcommand)]
    Experimental(ExperimentalCommands),

    /// Generate shell completion scripts
    #[command(alias = "completion")]
    GenerateCompletion {
        /// The shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },

    /// Show current configuration
    Config {
        /// Show configuration source
        #[arg(short, long)]
        source: bool,
    },

    /// Manage saved Meilisearch instances
    #[command(subcommand, alias = "instances")]
    Instance(InstanceCommands),
}

#[derive(Subcommand, Debug)]
pub enum IndexCommands {
    /// List all indexes
    #[command(alias = "ls")]
    List {
        /// Show detailed information
        #[arg(short, long)]
        detailed: bool,
    },

    /// Create a new index
    Create {
        /// Index UID
        uid: String,
        /// Primary key for the index
        #[arg(short, long)]
        primary_key: Option<String>,
    },

    /// Delete an index
    #[command(alias = "rm")]
    Delete {
        /// Index UID
        uid: String,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// Get index information
    #[command(alias = "info")]
    Get {
        /// Index UID
        uid: String,
    },

    /// Update an index
    Update {
        /// Index UID
        uid: String,
        /// New primary key
        #[arg(short, long)]
        primary_key: Option<String>,
    },

    /// Get index stats
    Stats {
        /// Index UID
        uid: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum DocumentCommands {
    /// Add documents to an index
    Add {
        /// Index UID
        index: String,
        /// Path to JSON file containing documents
        file: String,
        /// Primary key field
        #[arg(short, long)]
        primary_key: Option<String>,
    },

    /// Get documents from an index
    #[command(alias = "ls")]
    List {
        /// Index UID
        index: String,
        /// Number of documents to retrieve
        #[arg(short, long, default_value = "20")]
        limit: usize,
        /// Offset for pagination
        #[arg(short, long, default_value = "0")]
        offset: usize,
        /// Fields to display (comma-separated)
        #[arg(short, long)]
        fields: Option<String>,
    },

    /// Get a specific document
    Get {
        /// Index UID
        index: String,
        /// Document ID
        id: String,
    },

    /// Delete documents
    Delete {
        /// Index UID
        index: String,
        /// Document IDs to delete (comma-separated)
        #[arg(short, long)]
        ids: Option<String>,
        /// Delete all documents
        #[arg(long)]
        all: bool,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ApiKeyCommands {
    /// List all API keys
    #[command(alias = "ls")]
    List {
        /// Show detailed information
        #[arg(short, long)]
        detailed: bool,
    },

    /// Create a new API key
    Create {
        /// Key name/description
        name: String,
        /// Actions allowed (comma-separated)
        #[arg(short, long)]
        actions: String,
        /// Indexes allowed (comma-separated, * for all)
        #[arg(short, long, default_value = "*")]
        indexes: String,
        /// Expiration date (ISO 8601 format)
        #[arg(short, long)]
        expires_at: Option<String>,
    },

    /// Delete an API key
    Delete {
        /// Key UID or prefix
        key: String,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// Get information about a key
    Get {
        /// Key UID or prefix
        key: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum TaskCommands {
    /// List tasks
    #[command(alias = "ls")]
    List {
        /// Filter by status (enqueued, processing, succeeded, failed, canceled)
        #[arg(short, long)]
        status: Option<String>,
        /// Filter by type
        #[arg(short, long)]
        task_type: Option<String>,
        /// Filter by index
        #[arg(short, long)]
        index: Option<String>,
        /// Maximum number of tasks to show
        #[arg(short, long, default_value = "20")]
        limit: usize,
    },

    /// Get task details
    Get {
        /// Task UID
        uid: u32,
    },

    /// Cancel tasks
    Cancel {
        /// Task UIDs to cancel (comma-separated)
        #[arg(short, long)]
        uids: Option<String>,
        /// Cancel all enqueued tasks
        #[arg(long)]
        all: bool,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// Watch task queue (auto-refresh)
    Watch {
        /// Refresh interval in seconds
        #[arg(short, long, default_value = "2")]
        interval: u64,
    },
}

#[derive(Subcommand, Debug)]
pub enum SettingsCommands {
    /// Get settings for an index
    Get {
        /// Index UID
        index: String,
        /// Specific setting to get (e.g., synonyms, stop-words, ranking-rules)
        #[arg(short, long)]
        setting: Option<String>,
    },

    /// Update settings for an index
    Update {
        /// Index UID
        index: String,
        /// Path to JSON file with settings
        file: String,
    },

    /// Reset settings to default
    Reset {
        /// Index UID
        index: String,
        /// Specific setting to reset
        #[arg(short, long)]
        setting: Option<String>,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// Manage embedders for AI-powered search
    #[command(subcommand)]
    Embedders(EmbedderCommands),
}

#[derive(Subcommand, Debug)]
pub enum EmbedderCommands {
    /// Get embedder configuration for an index
    Get {
        /// Index UID
        index: String,
    },
    /// Update embedder configuration for an index
    Update {
        /// Index UID
        index: String,
        /// Path to JSON file with embedder configuration
        file: String,
    },
    /// Reset embedder configuration to default
    Reset {
        /// Index UID
        index: String,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum InstanceCommands {
    /// List all saved instances
    #[command(alias = "ls")]
    List {
        /// Show detailed information
        #[arg(short, long)]
        detailed: bool,
    },

    /// Add a new instance
    Add {
        /// Instance name
        name: String,
        /// Meilisearch host URL
        #[arg(short = 'H', long)]
        host: String,
        /// Master key
        #[arg(short, long)]
        key: Option<String>,
        /// Description
        #[arg(short, long)]
        description: Option<String>,
        /// Make this the active instance
        #[arg(short, long)]
        set_active: bool,
    },

    /// Remove a saved instance
    #[command(alias = "rm")]
    Remove {
        /// Instance name
        name: String,
        /// Skip confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// Switch to a different instance
    #[command(alias = "use")]
    Switch {
        /// Instance name to switch to
        name: String,
    },

    /// Show the active instance
    Active,

    /// Import instances from auto-discovery
    Discover {
        /// Save discovered instance with this name
        #[arg(short, long)]
        save_as: Option<String>,
    },

    /// Update an existing instance
    Update {
        /// Instance name
        name: String,
        /// New host URL
        #[arg(short = 'H', long)]
        host: Option<String>,
        /// New master key
        #[arg(short, long)]
        key: Option<String>,
        /// New description
        #[arg(short, long)]
        description: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum ExperimentalCommands {
    /// Enable an experimental feature
    Enable {
        /// Feature to enable (multimodal, vectorStore)
        feature: String,
    },

    /// Disable an experimental feature
    Disable {
        /// Feature to disable
        feature: String,
    },

    /// Show experimental features status
    Status,

    /// List experimental features
    List,

    /// Configure vector search
    VectorSearch {
        /// Index UID
        index: String,
        /// OpenAI API key
        #[arg(long)]
        openai_key: Option<String>,
        /// Voyage AI API key
        #[arg(long)]
        voyage_key: Option<String>,
        /// Custom embedder configuration (JSON)
        #[arg(long)]
        config: Option<String>,
    },
}

impl Cli {
    pub fn should_start_tui(&self) -> bool {
        match &self.command {
            None => true,
            Some(Commands::Tui) => true,
            _ => false,
        }
    }
}

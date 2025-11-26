mod app;
mod cli;
mod config_manager;
mod discovery;
mod tui;
mod web;

use anyhow::Result;
use clap::{CommandFactory, Parser};
use cli::{Cli, Commands, OutputFormat};
use config_manager::{ConfigManager, InstanceConfig};
use discovery::MeiliConfig;

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize error handling - we're using anyhow for consistency
    // color_eyre would be nice, but we'll keep it simple with anyhow

    // Parse command line arguments
    let args = Cli::parse();

    // Load saved instances
    let saved_config = ConfigManager::load().ok();

    // Check for active saved instance first, then auto-discover
    let mut config = if let Some(ref manager) = saved_config {
        if let Some(instance) = manager.get_active() {
            // Use active saved instance
            MeiliConfig {
                host: instance.host.clone(),
                master_key: instance.master_key.clone(),
                config_source: discovery::ConfigSource::Manual,
            }
        } else {
            // No active instance, use auto-discovery
            MeiliConfig::discover()
        }
    } else {
        // No saved config, use auto-discovery
        MeiliConfig::discover()
    };

    // Apply manual overrides from CLI arguments
    config = config.with_overrides(args.host.clone(), args.key.clone());

    // Set up logging based on verbosity
    let log_level = match args.verbose {
        0 => log::LevelFilter::Warn,
        1 => log::LevelFilter::Info,
        2 => log::LevelFilter::Debug,
        _ => log::LevelFilter::Trace,
    };

    env_logger::Builder::from_default_env()
        .filter_level(log_level)
        .init();

    // Handle commands
    match &args.command {
        None | Some(Commands::Tui) => {
            // Start TUI mode
            run_tui(config).await
        }
        Some(Commands::Web { host, port }) => {
            // Serve TUI via browser with PTY streaming
            web::serve_web(config, host.clone(), *port).await
        }
        Some(Commands::GenerateCompletion { shell }) => {
            // Generate shell completion
            generate_completion(*shell);
            Ok(())
        }
        Some(Commands::Config { source }) => {
            // Show configuration
            show_config(&config, *source, &args.output);
            Ok(())
        }
        Some(Commands::Status { detailed }) => {
            // Check server status
            check_status(config, *detailed, &args.output).await
        }
        Some(Commands::Search {
            index,
            query,
            limit,
            offset,
            attributes,
            filter,
            sort,
            hybrid,
            embedder,
            semantic_ratio,
            vector,
            retrieve_vectors,
            show_ranking_score,
            ranking_score_threshold,
            image,
        }) => {
            // Execute search with AI-enhanced parameters
            execute_search(
                config,
                index,
                query,
                *limit,
                *offset,
                attributes.as_deref(),
                filter.as_deref(),
                sort.as_deref(),
                *hybrid,
                embedder.as_deref(),
                *semantic_ratio,
                vector.as_deref(),
                *retrieve_vectors,
                *show_ranking_score,
                *ranking_score_threshold,
                image.as_deref(),
                &args.output,
            )
            .await
        }
        Some(Commands::Index(cmd)) => {
            // Handle index commands
            handle_index_command(config, cmd, &args.output).await
        }
        Some(Commands::Documents(cmd)) => {
            // Handle document commands
            handle_document_command(config, cmd, &args.output).await
        }
        Some(Commands::ApiKeys(cmd)) => {
            // Handle API key commands
            handle_api_key_command(config, cmd, &args.output).await
        }
        Some(Commands::Tasks(cmd)) => {
            // Handle task commands
            handle_task_command(config, cmd, &args.output).await
        }
        Some(Commands::Settings(cmd)) => {
            // Handle settings commands
            handle_settings_command(config, cmd, &args.output).await
        }
        Some(Commands::Experimental(cmd)) => {
            // Handle experimental feature commands
            handle_experimental_command(config, cmd, &args.output).await
        }
        Some(Commands::Instance(cmd)) => {
            // Handle instance management commands
            handle_instance_command(cmd, config, &args.output).await
        }
    }
}

/// Run the TUI application
async fn run_tui(config: MeiliConfig) -> Result<()> {
    // Validate configuration
    if let Err(e) = config.validate().await {
        eprintln!("Failed to connect to Meilisearch: {}", e);
        eprintln!("Please check your configuration:");
        eprintln!("  Host: {}", config.host);
        eprintln!(
            "  Key: {}",
            if config.master_key.is_some() {
                "***"
            } else {
                "Not set"
            }
        );
        eprintln!("  Source: {}", config.config_source);
        eprintln!("\nYou can override these with --host and --key flags");
        std::process::exit(1);
    }

    // Create and run the app
    let app = app::App::new(config).await?;
    tui::run(app).await?;
    Ok(())
}

/// Generate shell completion script
fn generate_completion(shell: clap_complete::Shell) {
    let mut cmd = Cli::command();
    let name = cmd.get_name().to_string();
    clap_complete::generate(shell, &mut cmd, name, &mut std::io::stdout());
}

/// Show current configuration
fn show_config(config: &MeiliConfig, show_source: bool, output: &OutputFormat) {
    match output {
        OutputFormat::Json => {
            let json = serde_json::json!({
                "host": config.host,
                "key": config.master_key.as_ref().map(|_| "***"),
                "source": if show_source { Some(format!("{}", config.config_source)) } else { None },
            });
            println!("{}", serde_json::to_string_pretty(&json).unwrap());
        }
        OutputFormat::Yaml => {
            println!("host: {}", config.host);
            println!(
                "key: {}",
                if config.master_key.is_some() {
                    "***"
                } else {
                    "null"
                }
            );
            if show_source {
                println!("source: {}", config.config_source);
            }
        }
        _ => {
            println!("Meilisearch Configuration:");
            println!("  Host: {}", config.host);
            println!(
                "  Key: {}",
                if config.master_key.is_some() {
                    "***"
                } else {
                    "Not set"
                }
            );
            if show_source {
                println!("  Source: {}", config.config_source);
            }
        }
    }
}

/// Check server status
async fn check_status(config: MeiliConfig, detailed: bool, output: &OutputFormat) -> Result<()> {
    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    match client.health().await {
        Ok(health) => {
            match output {
                OutputFormat::Json => {
                    // Health doesn't implement Serialize, so we'll create a custom JSON
                    let health_json = serde_json::json!({
                        "status": health.status,
                    });
                    println!("{}", serde_json::to_string_pretty(&health_json)?);
                }
                _ => {
                    println!("✓ Meilisearch is healthy");
                    println!("  Status: {}", health.status);

                    if detailed {
                        // Get version info
                        if let Ok(version) = client.get_version().await {
                            println!("  Version: {}", version.pkg_version);
                            println!("  Commit SHA: {}", version.commit_sha);
                            println!("  Commit Date: {}", version.commit_date);
                        }

                        // Get stats
                        if let Ok(stats) = client.get_stats().await {
                            println!("  Database Size: {} bytes", stats.database_size);
                            println!("  Total Indexes: {}", stats.indexes.len());
                        }
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("✗ Meilisearch is not responding: {}", e);
            std::process::exit(1);
        }
    }

    Ok(())
}

/// Execute a search query with optional AI-powered features
async fn execute_search(
    config: MeiliConfig,
    index: &str,
    query: &str,
    limit: usize,
    offset: usize,
    attributes: Option<&str>,
    filter: Option<&str>,
    sort: Option<&str>,
    hybrid: bool,
    embedder: Option<&str>,
    semantic_ratio: Option<f32>,
    vector: Option<&str>,
    retrieve_vectors: bool,
    show_ranking_score: bool,
    ranking_score_threshold: Option<f32>,
    image: Option<&str>,
    output: &OutputFormat,
) -> Result<()> {
    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    let index_name = index; // Save for display
    let index = client.index(index);

    // For AI features, we need to use raw HTTP requests since SDK doesn't support all parameters
    if hybrid || vector.is_some() || retrieve_vectors || ranking_score_threshold.is_some() || image.is_some() {
        return execute_ai_search(
            config,
            index_name,
            query,
            limit,
            offset,
            attributes,
            filter,
            sort,
            hybrid,
            embedder,
            semantic_ratio,
            vector,
            retrieve_vectors,
            show_ranking_score,
            ranking_score_threshold,
            image,
            output,
        )
        .await;
    }

    // Standard search using SDK
    let attrs_vec: Option<Vec<String>> =
        attributes.map(|a| a.split(',').map(|s| s.to_string()).collect());

    let sort_vec: Option<Vec<String>> = sort.map(|s| s.split(',').map(|s| s.to_string()).collect());

    let attrs_slice: Option<Vec<&str>> = attrs_vec
        .as_ref()
        .map(|attrs| attrs.iter().map(|s| s.as_str()).collect());

    let sort_slice: Option<Vec<&str>> = sort_vec
        .as_ref()
        .map(|sorts| sorts.iter().map(|s| s.as_str()).collect());

    let mut search = index.search();

    search
        .with_query(query)
        .with_limit(limit)
        .with_offset(offset);

    if let Some(ref attrs) = attrs_slice {
        use meilisearch_sdk::search::Selectors;
        search.with_attributes_to_retrieve(Selectors::Some(attrs.as_slice()));
    }

    if let Some(f) = filter {
        search.with_filter(f);
    }

    if let Some(ref sorts) = sort_slice {
        search.with_sort(sorts);
    }

    let results = search.execute::<serde_json::Value>().await?;

    match output {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        _ => {
            println!("Search Results for '{}' in index '{}':", query, index_name);
            println!(
                "  Total hits: {}",
                results.estimated_total_hits.unwrap_or(0)
            );
            println!("  Processing time: {}ms", results.processing_time_ms);
            println!("\nResults:");

            for (i, hit) in results.hits.iter().enumerate() {
                println!(
                    "\n  {}. {}",
                    i + 1 + offset,
                    serde_json::to_string(&hit.result)?
                );
            }
        }
    }

    Ok(())
}

/// Execute AI-powered search using raw HTTP requests
async fn execute_ai_search(
    config: MeiliConfig,
    index: &str,
    query: &str,
    limit: usize,
    offset: usize,
    attributes: Option<&str>,
    filter: Option<&str>,
    sort: Option<&str>,
    hybrid: bool,
    embedder: Option<&str>,
    semantic_ratio: Option<f32>,
    vector: Option<&str>,
    retrieve_vectors: bool,
    show_ranking_score: bool,
    ranking_score_threshold: Option<f32>,
    image: Option<&str>,
    output: &OutputFormat,
) -> Result<()> {
    // Build search request JSON
    let mut search_body = serde_json::json!({
        "q": query,
        "limit": limit,
        "offset": offset,
    });

    if let Some(attrs) = attributes {
        let attrs_vec: Vec<&str> = attrs.split(',').collect();
        search_body["attributesToRetrieve"] = serde_json::json!(attrs_vec);
    }

    if let Some(f) = filter {
        search_body["filter"] = serde_json::json!(f);
    }

    if let Some(s) = sort {
        let sorts: Vec<&str> = s.split(',').collect();
        search_body["sort"] = serde_json::json!(sorts);
    }

    // Add hybrid search parameters
    if hybrid {
        let emb =
            embedder.ok_or_else(|| anyhow::anyhow!("--embedder required for hybrid search"))?;
        let ratio = semantic_ratio.unwrap_or(0.5);

        search_body["hybrid"] = serde_json::json!({
            "embedder": emb,
            "semanticRatio": ratio,
        });
    }

    // Add custom vector
    if let Some(vec_str) = vector {
        let vec: Vec<f32> = serde_json::from_str(vec_str)?;
        search_body["vector"] = serde_json::json!(vec);
    }

    // Add vector retrieval
    if retrieve_vectors {
        search_body["retrieveVectors"] = serde_json::json!(true);
    }

    // Add ranking score
    if show_ranking_score {
        search_body["showRankingScore"] = serde_json::json!(true);
    }

    if let Some(threshold) = ranking_score_threshold {
        search_body["rankingScoreThreshold"] = serde_json::json!(threshold);
    }

    // Add multimodal search (image)
    if let Some(image_path) = image {
        use base64::{Engine as _, engine::general_purpose};

        // Read and encode the image
        let image_data = std::fs::read(image_path)?;
        let encoded = general_purpose::STANDARD.encode(&image_data);

        search_body["image"] = serde_json::json!(encoded);
    }

    // Make HTTP request
    let url = format!("{}/indexes/{}/search", config.host, index);
    let response = reqwest::Client::new()
        .post(&url)
        .json(&search_body)
        .header(
            "Authorization",
            format!("Bearer {}", config.master_key.unwrap_or_default()),
        )
        .send()
        .await?;

    let results: serde_json::Value = response.json().await?;

    // Display results
    match output {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        _ => {
            println!(
                "AI-Powered Search Results for '{}' in index '{}':",
                query, index
            );
            println!(
                "  Total hits: {}",
                results["estimatedTotalHits"].as_u64().unwrap_or(0)
            );
            if let Some(semantic_hits) = results["semanticHitCount"].as_u64() {
                println!("  Semantic hits: {}", semantic_hits);
            }
            println!(
                "  Processing time: {}ms",
                results["processingTimeMs"].as_u64().unwrap_or(0)
            );

            if hybrid {
                let ratio = semantic_ratio.unwrap_or(0.5);
                println!(
                    "  Mode: Hybrid ({}% semantic, {}% keyword)",
                    (ratio * 100.0) as i32,
                    ((1.0 - ratio) * 100.0) as i32
                );
            }

            println!("\nResults:");

            if let Some(hits) = results["hits"].as_array() {
                for (i, hit) in hits.iter().enumerate() {
                    print!("\n  {}. ", i + 1 + offset);

                    if show_ranking_score {
                        if let Some(score) = hit["_rankingScore"].as_f64() {
                            print!("(Score: {:.3}) ", score);
                        }
                    }

                    println!("{}", serde_json::to_string_pretty(hit)?);

                    if retrieve_vectors && hit.get("_vectors").is_some() {
                        println!("    Vectors: <included>");
                    }
                }
            }
        }
    }

    Ok(())
}

// Command handlers (these would be fully implemented in a production version)
async fn handle_index_command(
    config: MeiliConfig,
    cmd: &cli::IndexCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::IndexCommands;

    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    match cmd {
        IndexCommands::List { detailed } => {
            let indexes = client.list_all_indexes().await?;

            match output {
                OutputFormat::Json => {
                    // IndexesResults doesn't implement Serialize, create custom JSON
                    let indexes_json: Vec<_> = indexes
                        .results
                        .iter()
                        .map(|idx| {
                            serde_json::json!({
                                "uid": idx.uid,
                                "primary_key": idx.primary_key,
                                "created_at": idx.created_at.map(|t| t.to_string()),
                                "updated_at": idx.updated_at.map(|t| t.to_string()),
                            })
                        })
                        .collect();
                    println!("{}", serde_json::to_string_pretty(&indexes_json)?);
                }
                _ => {
                    println!("Indexes:");
                    for index in indexes.results {
                        println!(
                            "  - {} (primary key: {})",
                            index.uid,
                            index.primary_key.as_deref().unwrap_or("none")
                        );
                        if *detailed {
                            if let Some(created) = index.created_at {
                                println!("    Created: {}", created);
                            }
                            if let Some(updated) = index.updated_at {
                                println!("    Updated: {}", updated);
                            }
                        }
                    }
                }
            }
        }
        IndexCommands::Create { uid, primary_key } => {
            let task = client.create_index(uid, primary_key.as_deref()).await?;
            println!("Index creation task enqueued: {}", task.task_uid);
        }
        IndexCommands::Delete { uid, force } => {
            if !force {
                println!(
                    "Are you sure you want to delete index '{}'? Use --force to confirm.",
                    uid
                );
                return Ok(());
            }
            let task = client.index(uid).delete().await?;
            println!("Index deletion task enqueued: {}", task.task_uid);
        }
        IndexCommands::Get { uid } => {
            let index = client.get_index(uid).await?;
            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&index)?);
                }
                _ => {
                    println!("Index: {}", index.uid);
                    println!(
                        "  Primary Key: {}",
                        index.primary_key.as_deref().unwrap_or("none")
                    );
                    if let Some(created) = index.created_at {
                        println!("  Created: {}", created);
                    }
                    if let Some(updated) = index.updated_at {
                        println!("  Updated: {}", updated);
                    }
                }
            }
        }
        IndexCommands::Update { uid, primary_key } => {
            let mut index = client.index(uid); // Make it mutable
            if let Some(pk) = primary_key {
                let task = index.set_primary_key(pk).await?;
                println!("Index update task enqueued: {}", task.task_uid);
            }
        }
        IndexCommands::Stats { uid } => {
            let stats = client.index(uid).get_stats().await?;
            match output {
                OutputFormat::Json => {
                    // IndexStats doesn't implement Serialize, create custom JSON
                    let stats_json = serde_json::json!({
                        "number_of_documents": stats.number_of_documents,
                        "is_indexing": stats.is_indexing,
                        "field_distribution": stats.field_distribution,
                    });
                    println!("{}", serde_json::to_string_pretty(&stats_json)?);
                }
                _ => {
                    println!("Stats for index '{}':", uid);
                    println!("  Number of documents: {}", stats.number_of_documents);
                    println!("  Field distribution: {:?}", stats.field_distribution);
                }
            }
        }
    }

    Ok(())
}

async fn handle_document_command(
    config: MeiliConfig,
    cmd: &cli::DocumentCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::DocumentCommands;

    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    match cmd {
        DocumentCommands::Add {
            index,
            file,
            primary_key,
        } => {
            // Read the JSON file
            let content = std::fs::read_to_string(file)?;
            let documents: Vec<serde_json::Value> = serde_json::from_str(&content)?;

            let index_obj = client.index(index);
            let task = if let Some(pk) = primary_key {
                index_obj.add_documents(&documents, Some(pk)).await?
            } else {
                index_obj.add_documents(&documents, None).await?
            };

            println!("✓ Document addition task enqueued: {}", task.task_uid);
            println!("  {} documents submitted for indexing", documents.len());
        }
        DocumentCommands::List {
            index,
            limit,
            offset,
            fields,
        } => {
            let index_obj = client.index(index);

            // Use the SDK's direct get_documents method
            // The SDK appears to return a Future directly, not a builder
            // Let's use await directly on the call
            let all_docs = index_obj.get_documents::<serde_json::Value>().await?;

            // Manually apply pagination
            let start = *offset;
            let end = std::cmp::min(start + limit, all_docs.results.len());
            let paginated_results = if start < all_docs.results.len() {
                all_docs.results[start..end].to_vec()
            } else {
                vec![]
            };

            let documents = meilisearch_sdk::documents::DocumentsResults {
                results: paginated_results,
                offset: *offset as u32,
                limit: *limit as u32,
                total: all_docs.total,
            };

            match output {
                OutputFormat::Json => {
                    // Create a simple JSON structure
                    let result = serde_json::json!({
                        "results": documents.results,
                        "offset": documents.offset,
                        "limit": documents.limit,
                        "total": documents.total,
                    });
                    println!("{}", serde_json::to_string_pretty(&result)?);
                }
                _ => {
                    println!(
                        "Documents in index '{}' (showing {} of {}):",
                        index,
                        documents.results.len(),
                        documents.total
                    );

                    for (i, doc) in documents.results.iter().enumerate() {
                        println!("\n  {}. ", i + 1 + offset);

                        // If fields specified, only show those fields
                        if let Some(field_list) = fields {
                            let field_names: Vec<&str> = field_list.split(',').collect();
                            if let Some(obj) = doc.as_object() {
                                for field in field_names {
                                    if let Some(value) = obj.get(field.trim()) {
                                        println!("    {}: {}", field, value);
                                    }
                                }
                            }
                        } else {
                            // Show full document
                            println!("    {}", serde_json::to_string_pretty(doc)?);
                        }
                    }
                }
            }
        }
        DocumentCommands::Get { index, id } => {
            let index_obj = client.index(index);
            let document = index_obj.get_document::<serde_json::Value>(id).await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&document)?);
                }
                _ => {
                    println!("Document '{}' from index '{}':", id, index);
                    println!("{}", serde_json::to_string_pretty(&document)?);
                }
            }
        }
        DocumentCommands::Delete {
            index,
            ids,
            all,
            force,
        } => {
            if !force {
                if *all {
                    println!("Are you sure you want to delete ALL documents from index '{}'? Use --force to confirm.", index);
                } else {
                    println!("Are you sure you want to delete documents? Use --force to confirm.");
                }
                return Ok(());
            }

            let index_obj = client.index(index);

            if *all {
                // Delete all documents
                let task = index_obj.delete_all_documents().await?;
                println!("✓ Delete all documents task enqueued: {}", task.task_uid);
            } else if let Some(id_list) = ids {
                // Delete specific documents by ID
                let ids_vec: Vec<&str> = id_list.split(',').map(|s| s.trim()).collect();
                let task = index_obj.delete_documents(&ids_vec).await?;
                println!("✓ Document deletion task enqueued: {}", task.task_uid);
                println!("  {} documents marked for deletion", ids_vec.len());
            } else {
                eprintln!("Error: Must specify --ids or --all");
                std::process::exit(1);
            }
        }
    }

    Ok(())
}

async fn handle_api_key_command(
    config: MeiliConfig,
    cmd: &cli::ApiKeyCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::ApiKeyCommands;

    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    match cmd {
        ApiKeyCommands::List { detailed } => {
            let keys = client.get_keys().await?;

            match output {
                OutputFormat::Json => {
                    println!("{:#?}", keys); // Keys don't implement Serialize
                }
                _ => {
                    println!("API Keys:");
                    for key in keys.results {
                        println!(
                            "\n  Key: {}...",
                            &key.key[..std::cmp::min(16, key.key.len())]
                        );
                        if *detailed {
                            println!("    UID: {}", key.uid);
                            println!(
                                "    Name: {}",
                                key.name.unwrap_or_else(|| "N/A".to_string())
                            );
                            println!("    Actions: {:?}", key.actions);
                            println!("    Indexes: {:?}", key.indexes);
                            if let Some(expires) = key.expires_at {
                                println!("    Expires: {}", expires);
                            }
                        }
                    }
                }
            }
        }
        ApiKeyCommands::Create {
            name,
            actions,
            indexes,
            expires_at,
        } => {
            use meilisearch_sdk::key::{Action, KeyBuilder};

            // Parse actions
            let action_strings: Vec<&str> = actions.split(',').map(|s| s.trim()).collect();
            let mut action_list = Vec::new();

            for action_str in action_strings {
                let action = match action_str {
                    "search" | "*" => Action::Search,
                    "documents.add" => Action::DocumentsAdd,
                    "documents.get" => Action::DocumentsGet,
                    "documents.delete" => Action::DocumentsDelete,
                    "indexes.create" => Action::IndexesCreate,
                    "indexes.get" => Action::IndexesGet,
                    "indexes.update" => Action::IndexesUpdate,
                    "indexes.delete" => Action::IndexesDelete,
                    "tasks.get" => Action::TasksGet,
                    "settings.get" => Action::SettingsGet,
                    "settings.update" => Action::SettingsUpdate,
                    "stats.get" => Action::StatsGet,
                    "dumps.create" => Action::DumpsCreate,
                    _ => {
                        eprintln!("Warning: Unknown action '{}', skipping", action_str);
                        continue;
                    }
                };
                action_list.push(action);
            }

            // Parse indexes
            let index_vec: Vec<String> = indexes.split(',').map(|s| s.trim().to_string()).collect();

            // Build the key
            let mut key_builder = KeyBuilder::new();
            key_builder
                .with_actions(action_list)
                .with_indexes(index_vec);

            if let Some(name_val) = Some(name) {
                key_builder.with_name(name_val);
            }

            if let Some(expires) = expires_at {
                // Parse ISO 8601 datetime - use time crate
                use time::format_description::well_known::Rfc3339;
                let dt = time::OffsetDateTime::parse(expires, &Rfc3339)?;
                key_builder.with_expires_at(dt);
            }

            let key = client.create_key(key_builder).await?;
            println!("✓ API key created successfully");
            println!("  UID: {}", key.uid);
            println!("  Key: {}", key.key);
            println!("  Save this key - it won't be shown again!");
        }
        ApiKeyCommands::Get { key } => {
            let api_key = client.get_key(key).await?;

            match output {
                OutputFormat::Json => {
                    println!("{:#?}", api_key);
                }
                _ => {
                    println!("API Key Details:");
                    println!("  UID: {}", api_key.uid);
                    println!(
                        "  Key: {}...",
                        &api_key.key[..std::cmp::min(16, api_key.key.len())]
                    );
                    println!(
                        "  Name: {}",
                        api_key.name.unwrap_or_else(|| "N/A".to_string())
                    );
                    println!("  Actions: {:?}", api_key.actions);
                    println!("  Indexes: {:?}", api_key.indexes);
                    if let Some(expires) = api_key.expires_at {
                        println!("  Expires: {}", expires);
                    }
                    println!("  Created: {}", api_key.created_at);
                    println!("  Updated: {}", api_key.updated_at);
                }
            }
        }
        ApiKeyCommands::Delete { key, force } => {
            if !force {
                println!("Are you sure you want to delete this API key? Use --force to confirm.");
                return Ok(());
            }

            client.delete_key(key).await?;
            println!("✓ API key deleted successfully");
        }
    }

    Ok(())
}

async fn handle_task_command(
    config: MeiliConfig,
    cmd: &cli::TaskCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::TaskCommands;

    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    match cmd {
        TaskCommands::List {
            status: _,
            task_type: _,
            index: _,
            limit,
        } => {
            let tasks = client.get_tasks().await?;

            match output {
                OutputFormat::Json => {
                    // TasksResults doesn't implement Serialize, use Debug format
                    println!("{:#?}", tasks);
                }
                _ => {
                    println!("Recent Tasks:");
                    for task in tasks.results.iter().take(*limit) {
                        // Tasks don't have direct uid, task_type, status fields
                        // Let's use Debug format for now
                        println!("  {:?}", task);
                    }
                }
            }
        }
        TaskCommands::Get { uid } => {
            // Workaround: The SDK expects AsRef<u32> but u32 doesn't implement AsRef<u32>
            // Create a wrapper that implements AsRef<u32>
            struct TaskId(u32);
            impl AsRef<u32> for TaskId {
                fn as_ref(&self) -> &u32 {
                    &self.0
                }
            }

            let task_id = TaskId(*uid);
            let task = client.get_task(&task_id).await?;
            match output {
                OutputFormat::Json => {
                    // Task doesn't implement Serialize, use Debug format
                    println!("{:#?}", task);
                }
                _ => {
                    // Use Debug format for now
                    println!("Task Details:");
                    println!("{:#?}", task);
                }
            }
        }
        TaskCommands::Watch { interval } => {
            println!(
                "Watching task queue (refresh every {} seconds)...",
                interval
            );
            // This would be a loop that refreshes the display
        }
        _ => {
            println!("Task command not yet implemented");
        }
    }

    Ok(())
}

async fn handle_settings_command(
    config: MeiliConfig,
    cmd: &cli::SettingsCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::SettingsCommands;

    let client = meilisearch_sdk::client::Client::new(&config.host, config.master_key.as_deref())?;

    match cmd {
        SettingsCommands::Get { index, setting } => {
            let index_obj = client.index(index);
            let settings = index_obj.get_settings().await?;

            match output {
                OutputFormat::Json => {
                    // Settings don't implement Serialize, use Debug
                    println!("{:#?}", settings);
                }
                _ => {
                    if let Some(specific_setting) = setting {
                        println!("Setting '{}' for index '{}':", specific_setting, index);
                        match specific_setting.as_str() {
                            "ranking-rules" => println!("{:?}", settings.ranking_rules),
                            "searchable-attributes" => {
                                println!("{:?}", settings.searchable_attributes)
                            }
                            "displayed-attributes" => {
                                println!("{:?}", settings.displayed_attributes)
                            }
                            "stop-words" => println!("{:?}", settings.stop_words),
                            "synonyms" => println!("{:?}", settings.synonyms),
                            "filterable-attributes" => {
                                println!("{:?}", settings.filterable_attributes)
                            }
                            "sortable-attributes" => println!("{:?}", settings.sortable_attributes),
                            _ => eprintln!("Unknown setting: {}", specific_setting),
                        }
                    } else {
                        println!("Settings for index '{}':", index);
                        println!("{:#?}", settings);
                    }
                }
            }
        }
        SettingsCommands::Update { index, file } => {
            // Read the settings JSON file
            let content = std::fs::read_to_string(file)?;
            let settings_json: serde_json::Value = serde_json::from_str(&content)?;

            // For now, we'll use the SDK's Settings type
            // In a full implementation, we'd parse the JSON and construct a Settings object
            let _index_obj = client.index(index);

            // This is a simplified version - the SDK's Settings type has many fields
            // You'd need to properly deserialize and set each field
            println!("Note: Settings update requires detailed field mapping");
            println!("Raw settings to apply:");
            println!("{}", serde_json::to_string_pretty(&settings_json)?);

            // For a basic implementation, we can update specific known settings
            // Full implementation would parse all fields from JSON
            eprintln!("Advanced settings update from JSON file is not fully implemented.");
            eprintln!("Please use the Meilisearch REST API directly for complex settings updates.");
        }
        SettingsCommands::Reset {
            index,
            setting,
            force,
        } => {
            if !force {
                if let Some(s) = setting {
                    println!("Are you sure you want to reset setting '{}' for index '{}'? Use --force to confirm.", s, index);
                } else {
                    println!("Are you sure you want to reset ALL settings for index '{}'? Use --force to confirm.", index);
                }
                return Ok(());
            }

            let index_obj = client.index(index);

            if setting.is_some() {
                eprintln!("Resetting individual settings is not yet implemented.");
                eprintln!("Use --force without --setting to reset all settings.");
            } else {
                let task = index_obj.reset_settings().await?;
                println!("✓ Settings reset task enqueued: {}", task.task_uid);
            }
        }
        SettingsCommands::Embedders(embedder_cmd) => {
            handle_embedder_command(config, embedder_cmd, output).await?;
        }
    }

    Ok(())
}

/// Handle embedder management commands
async fn handle_embedder_command(
    config: MeiliConfig,
    cmd: &cli::EmbedderCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::EmbedderCommands;

    match cmd {
        EmbedderCommands::Get { index } => {
            // Get embedders using HTTP request
            let url = format!("{}/indexes/{}/settings/embedders", config.host, index);
            let client = reqwest::Client::new();
            let mut request = client.get(&url);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let embedders: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&embedders)?);
                }
                _ => {
                    println!("Embedders for index '{}':", index);
                    if let Some(obj) = embedders.as_object() {
                        if obj.is_empty() {
                            println!("  No embedders configured");
                        } else {
                            for (name, config) in obj {
                                println!("\n  Embedder: {}", name);
                                println!("{}", serde_json::to_string_pretty(config)?);
                            }
                        }
                    }
                }
            }
        }

        EmbedderCommands::Update { index, file } => {
            // Read embedder config from file
            let content = std::fs::read_to_string(file)?;
            let embedders: serde_json::Value = serde_json::from_str(&content)?;

            // Update embedders via HTTP
            let url = format!("{}/indexes/{}/settings/embedders", config.host, index);
            let client = reqwest::Client::new();
            let mut request = client.patch(&url).json(&embedders);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let task: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&task)?);
                }
                _ => {
                    println!("✓ Embedder configuration update enqueued");
                    if let Some(uid) = task["taskUid"].as_u64() {
                        println!("  Task UID: {}", uid);
                    }
                }
            }
        }

        EmbedderCommands::Reset { index, force } => {
            if !force {
                println!("Are you sure you want to reset all embedders for index '{}'? Use --force to confirm.", index);
                return Ok(());
            }

            // Reset embedders via HTTP
            let url = format!("{}/indexes/{}/settings/embedders", config.host, index);
            let client = reqwest::Client::new();
            let mut request = client.delete(&url);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let task: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&task)?);
                }
                _ => {
                    println!("✓ Embedders reset enqueued");
                    if let Some(uid) = task["taskUid"].as_u64() {
                        println!("  Task UID: {}", uid);
                    }
                }
            }
        }
    }

    Ok(())
}

/// Handle experimental feature commands
async fn handle_experimental_command(
    config: MeiliConfig,
    cmd: &cli::ExperimentalCommands,
    output: &OutputFormat,
) -> Result<()> {
    use cli::ExperimentalCommands;

    match cmd {
        ExperimentalCommands::Enable { feature } => {
            // Enable experimental feature via HTTP
            let url = format!("{}/experimental-features", config.host);
            let body = serde_json::json!({
                feature: true
            });

            let client = reqwest::Client::new();
            let mut request = client.patch(&url).json(&body);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let result: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&result)?);
                }
                _ => {
                    println!("✓ Experimental feature '{}' enabled", feature);
                }
            }
        }

        ExperimentalCommands::Disable { feature } => {
            // Disable experimental feature
            let url = format!("{}/experimental-features", config.host);
            let body = serde_json::json!({
                feature: false
            });

            let client = reqwest::Client::new();
            let mut request = client.patch(&url).json(&body);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let result: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&result)?);
                }
                _ => {
                    println!("✓ Experimental feature '{}' disabled", feature);
                }
            }
        }

        ExperimentalCommands::Status => {
            // Get all experimental features status
            let url = format!("{}/experimental-features", config.host);
            let client = reqwest::Client::new();
            let mut request = client.get(&url);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let features: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&features)?);
                }
                _ => {
                    println!("Experimental Features Status:");
                    if let Some(obj) = features.as_object() {
                        for (name, enabled) in obj {
                            let status = if enabled.as_bool().unwrap_or(false) {
                                "✓ ENABLED"
                            } else {
                                "✗ DISABLED"
                            };
                            println!("  {}: {}", name, status);
                        }
                    }
                }
            }
        }

        ExperimentalCommands::List => {
            // List is same as status - inline to avoid recursion
            let url = format!("{}/experimental-features", config.host);
            let client = reqwest::Client::new();
            let mut request = client.get(&url);

            if let Some(key) = &config.master_key {
                request = request.header("Authorization", format!("Bearer {}", key));
            }

            let response = request.send().await?;
            let features: serde_json::Value = response.json().await?;

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&features)?);
                }
                _ => {
                    println!("Experimental Features:");
                    if let Some(obj) = features.as_object() {
                        for (name, enabled) in obj {
                            let status = if enabled.as_bool().unwrap_or(false) {
                                "✓ ENABLED"
                            } else {
                                "✗ DISABLED"
                            };
                            println!("  {}: {}", name, status);
                        }
                    }
                }
            }
        }

        ExperimentalCommands::VectorSearch { .. } => {
            println!("VectorSearch configuration has been moved to embedder management.");
            println!("Use: mls settings embedders --help");
        }
    }

    Ok(())
}

async fn handle_instance_command(
    cmd: &cli::InstanceCommands,
    current_config: MeiliConfig,
    output: &OutputFormat,
) -> Result<()> {
    use cli::InstanceCommands;

    let mut manager = ConfigManager::load().unwrap_or(ConfigManager {
        active: None,
        instances: std::collections::HashMap::new(),
    });

    match cmd {
        InstanceCommands::List { detailed } => {
            let instances = manager.list_instances();

            match output {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&manager)?);
                }
                _ => {
                    if instances.is_empty() {
                        println!("No saved instances. Use 'mls instance add' to add one.");
                    } else {
                        println!("Saved instances:");
                        for (name, instance) in instances {
                            let active_marker = if manager.active.as_deref() == Some(name) {
                                " [active]"
                            } else {
                                ""
                            };
                            println!("  - {}{}", name, active_marker);
                            if *detailed {
                                println!("    Host: {}", instance.host);
                                println!(
                                    "    Key: {}",
                                    if instance.master_key.is_some() {
                                        "***"
                                    } else {
                                        "Not set"
                                    }
                                );
                                if let Some(desc) = &instance.description {
                                    println!("    Description: {}", desc);
                                }
                                if !instance.tags.is_empty() {
                                    println!("    Tags: {}", instance.tags.join(", "));
                                }
                            }
                        }
                    }
                }
            }
        }
        InstanceCommands::Add {
            name,
            host,
            key,
            description,
            set_active,
        } => {
            let config = InstanceConfig {
                name: name.clone(),
                host: host.clone(),
                master_key: key.clone(),
                description: description.clone(),
                tags: vec![],
            };

            manager.add_instance(config)?;

            if *set_active {
                manager.set_active(name)?;
            }

            manager.save()?;
            println!("✓ Instance '{}' added successfully", name);

            if *set_active {
                println!("  Set as active instance");
            }
        }
        InstanceCommands::Remove { name, force } => {
            if !force {
                println!(
                    "Are you sure you want to remove instance '{}'? Use --force to confirm.",
                    name
                );
                return Ok(());
            }

            manager.remove_instance(name)?;
            manager.save()?;
            println!("✓ Instance '{}' removed", name);
        }
        InstanceCommands::Switch { name } => {
            manager.set_active(name)?;
            manager.save()?;
            println!("✓ Switched to instance '{}'", name);

            if let Some(instance) = manager.get_instance(name) {
                println!("  Host: {}", instance.host);
            }
        }
        InstanceCommands::Active => {
            if let Some(name) = &manager.active {
                if let Some(instance) = manager.get_instance(name) {
                    println!("Active instance: {}", name);
                    println!("  Host: {}", instance.host);
                    println!(
                        "  Key: {}",
                        if instance.master_key.is_some() {
                            "***"
                        } else {
                            "Not set"
                        }
                    );
                } else {
                    println!("Active instance '{}' not found in configuration", name);
                }
            } else {
                println!("No active instance set. Use 'mls instance switch <name>' to set one.");
            }
        }
        InstanceCommands::Discover { save_as } => {
            println!("Discovering Meilisearch instances...");
            println!("Current configuration:");
            println!("  Host: {}", current_config.host);
            println!(
                "  Key: {}",
                if current_config.master_key.is_some() {
                    "***"
                } else {
                    "Not set"
                }
            );
            println!("  Source: {}", current_config.config_source);

            if let Some(name) = save_as {
                let description = Some(format!("Discovered from {}", current_config.config_source));
                manager.import_from_discovery(&current_config, name.clone(), description)?;
                manager.save()?;
                println!("✓ Saved as instance '{}'", name);
            }
        }
        InstanceCommands::Update {
            name,
            host,
            key,
            description,
        } => {
            if let Some(mut instance) = manager.get_instance(name).cloned() {
                if let Some(h) = host {
                    instance.host = h.clone();
                }
                if let Some(k) = key {
                    instance.master_key = Some(k.clone());
                }
                if let Some(d) = description {
                    instance.description = Some(d.clone());
                }

                manager.update_instance(name, instance)?;
                manager.save()?;
                println!("✓ Instance '{}' updated", name);
            } else {
                eprintln!("Instance '{}' not found", name);
                std::process::exit(1);
            }
        }
    }

    Ok(())
}

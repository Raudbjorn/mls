# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

MLS is a Terminal User Interface (TUI) and Command-Line Interface (CLI) for Meilisearch, built with Rust. It provides both an interactive TUI mode and a comprehensive CLI for managing Meilisearch instances, with **special emphasis on AI-powered search features** including embedders, hybrid search, and vector search.

## Build and Development Commands

```bash
# Build the project
cargo build

# Build for release
cargo build --release

# Run the TUI (default behavior)
cargo run

# Run with specific host/key
cargo run -- --host http://localhost:7700 --key your-master-key

# Run CLI commands
cargo run -- search movies "star wars" --limit 10
cargo run -- index list
cargo run -- settings embedders get movies

# Run tests
cargo test

# Format code
cargo fmt

# Lint
cargo clippy

# Generate shell completions
cargo run -- generate-completion bash > completions/mls.bash
```

## Architecture

### High-Level Structure

The project follows a **component-based TUI architecture** with clear separation of concerns:

1. **Entry Point** (`main.rs`) - Handles CLI parsing, configuration discovery, and dispatches to TUI or CLI handlers
2. **Discovery System** (`discovery.rs`) - Auto-detects Meilisearch configuration from environment, config files, or systemd
3. **Configuration Manager** (`config_manager.rs`) - Manages multiple saved Meilisearch instances
4. **TUI Framework** (`tui.rs`) - Ratatui-based rendering and event handling
5. **Application State** (`app.rs`) - Component architecture with dedicated modules for each screen
6. **Web Server** (`web.rs`) - Serves TUI in browser via WebSocket/PTY streaming

### Component Architecture Pattern

The TUI is organized around **screen components** in `app.rs` under the `components` module:

```
components/
├── dashboard     - Server overview and statistics
├── search        - Search interface with hybrid/vector search support
├── indexes       - Index management and statistics
├── tasks         - Task queue monitoring
├── settings      - Index settings configuration
└── embedders     - AI/embedder configuration (PRIMARY FOCUS)
```

Each component follows this pattern:
- Has its own struct with `Arc<Client>` for API calls
- Implements async `refresh()` method to fetch data from Meilisearch
- Exposes public fields for TUI rendering in `tui.rs`
- Screen-specific keyboard handlers in `tui.rs` (e.g., `handle_embedders_keys()`)

### Key Design Patterns

**Configuration Discovery Cascade:**
```
CLI args → Saved instances → Environment vars → Config files → Systemd → Defaults
```

**Message Passing Architecture:**
- Uses Tokio mpsc channels for async operations
- Components can send `AppMessage` events (Status, SearchResults, etc.)
- Main loop polls both UI events and message channel

**Two-Mode Operation:**
- **TUI Mode**: Interactive full-screen interface (default when no command given)
- **CLI Mode**: Traditional command-line with structured output (JSON/YAML/Table)

### AI-Powered Search Implementation

**This is the most complex and important part of the codebase:**

#### Embedders Component (`app.rs::components::embedders`)

Core data structures:
- `EmbedderConfig` - Represents configured embedder (name, source, model, API key status)
- `EmbedderSource` - Enum with available providers (OpenAI, Cohere, HuggingFace, Voyage, Mistral, Cloudflare, Rest)
- `AddEmbedderDialog` - Interactive multi-field form for creating embedders
- `AddEmbedderField` - Enum tracking which field is active in the dialog

Provider-specific models are defined in `EmbedderSource::available_models()` - when adding new providers or models, update this method.

#### Hybrid Search Integration

Hybrid search combines keyword and semantic search with a configurable ratio:

- `SearchComponent` has `hybrid_enabled`, `selected_embedder`, and `semantic_ratio` fields
- `semantic_ratio` controls balance: 0.0 = pure keyword, 1.0 = pure semantic
- Keyboard controls: `h` toggles hybrid mode, `[`/`]` adjust ratio by 0.1

#### CLI Support for AI Features

AI-powered searches bypass the SDK and use raw HTTP requests (`execute_ai_search()`) because:
- The meilisearch-sdk doesn't support all hybrid/vector search parameters
- Need to pass custom JSON bodies with `hybrid`, `vector`, `semanticRatio`, etc.
- Responses include special fields like `semanticHitCount` and `_rankingScore`

When implementing new AI features, check if SDK support exists - if not, use HTTP directly.

## Important Implementation Details

### Async Handling

Components use Tokio's async runtime. Key patterns:

```rust
// Component methods are async
pub async fn refresh(&mut self) {
    if let Ok(data) = self.client.some_api_call().await {
        // Update component state
    }
}

// Keyboard handlers are async
async fn handle_embedders_keys(app: &mut App, key: KeyEvent) {
    // Can call async component methods
    app.embedders_component.refresh().await;
}
```

### Input Modes

The app uses three input modes:
- **Normal**: Standard navigation (Tab, arrows, shortcuts)
- **Editing**: Text input (search queries, dialog fields)
- **Selecting**: (Currently unused, reserved for future multi-select features)

When implementing new dialogs/forms:
1. Switch to `Editing` mode when opening dialog
2. Handle `Esc` to close and return to `Normal` mode
3. Handle character input and backspace for text fields
4. Use Tab/Shift+Tab for field navigation

### Dialog Implementation Pattern

The embedders dialog shows the standard pattern for multi-field forms:

```rust
// 1. Define field enum
pub enum MyDialogField { FieldA, FieldB }

// 2. Define dialog struct with active_field tracker
pub struct MyDialog {
    pub field_a: String,
    pub field_b: String,
    pub active_field: MyDialogField,
}

// 3. Implement field navigation
pub fn next_field(&mut self) { /* cycle forward */ }
pub fn prev_field(&mut self) { /* cycle backward */ }

// 4. In keyboard handler, match active_field for input
match dialog.active_field {
    MyDialogField::FieldA => dialog.field_a.push(c),
    MyDialogField::FieldB => dialog.field_b.push(c),
}
```

### Meilisearch SDK Limitations

Some SDK types don't implement `Serialize` or have limited builder APIs. When encountering serialization errors:

1. Create custom JSON using `serde_json::json!()` macro
2. Use Debug formatting as fallback: `format!("{:?}", value)`
3. For HTTP-only features (embedders, experimental), use `reqwest` directly

### Color Scheme

Uses Meilisearch brand colors defined in `tui.rs::colors`:
- `MEILI_PINK` (#FF5CAA) - Primary brand color for borders, highlights
- `MEILI_GREEN`, `MEILI_RED`, `MEILI_YELLOW` - Status indicators
- `MEILI_DARKER` - Background color
- `MEILI_WHITE` - Primary text

Always use these constants for consistency.

## CLI Command Structure

Commands follow this hierarchy:

```
mls [GLOBAL_FLAGS] <COMMAND> [SUBCOMMAND] [ARGS]

Examples:
  mls                                    # TUI mode
  mls --host <url> --key <key>          # Override config
  mls search <index> <query>            # Search
  mls search <index> <query> --hybrid --embedder default --semantic-ratio 0.7
  mls index list                        # List indexes
  mls settings embedders get <index>    # Get embedder config
  mls instance add prod --host <url>    # Save instance
  mls experimental enable vectorStore   # Enable experimental features
```

### Adding New Commands

1. Define command structure in `cli.rs` using Clap's derive macros
2. Add handler in `main.rs` (e.g., `handle_<feature>_command()`)
3. Use `OutputFormat` enum to support JSON/YAML/Table output
4. Include `--force` flag for destructive operations

## Auto-Discovery System

The discovery module (`discovery.rs`) implements a cascade:

1. Checks environment variables (`MEILI_HTTP_ADDR`, `MEILI_MASTER_KEY`)
2. Reads config files (`~/.config/meilisearch/config.toml`, `/etc/meilisearch.conf`)
3. Queries systemd service units for Meilisearch
4. Falls back to default (localhost:7700)

Each source is tracked in `ConfigSource` enum for user transparency.

## Web Mode Architecture

The `web.rs` module implements a novel approach:
- Spawns a PTY (pseudo-terminal) running the TUI
- Streams PTY output to browser via WebSockets
- Uses xterm.js on frontend for terminal emulation
- Allows full TUI interaction through the browser

When modifying TUI rendering, test in both native terminal and web mode.

## Testing Notes

Currently minimal test coverage. When adding tests:
- Mock Meilisearch client using traits
- Test component state transitions
- Test keyboard event handling logic
- Use `tokio::test` for async tests

## Common Pitfalls

1. **Borrowing in async contexts**: Component refresh methods need owned data, not references. Use `.clone()` on strings before passing to async methods.

2. **Dialog state management**: Always reset dialog state when closing (e.g., `app.embedders_component.add_dialog = AddEmbedderDialog::new()`)

3. **SDK vs HTTP**: Don't assume SDK has all features. Check documentation, test, and fall back to HTTP if needed.

4. **Input mode confusion**: Forgetting to switch input modes causes keypresses to be mishandled. Always pair `enter_edit_mode()` with `exit_edit_mode()`.

5. **Navigation state**: When navigating between screens, call `init_current_screen()` to load data if component is empty.

## Embedder Configuration Format

Embedders are configured per-index. Example JSON:

```json
{
  "default": {
    "source": "openAi",
    "model": "text-embedding-3-small",
    "apiKey": "sk-...",
    "documentTemplate": "{{doc.title}} - {{doc.description}}",
    "dimensions": 1536
  }
}
```

Supported sources: openAi, cohere, huggingFace, voyage, mistral, cloudflare, rest

Document templates use Liquid syntax for customizing what gets embedded.

## Performance Considerations

- TUI polls every 100ms for events - avoid heavy computation in render loop
- Component refresh methods fetch from API - cache results, don't refresh on every render
- Status messages auto-clear after 5 seconds to reduce clutter
- Large result sets should be paginated (limit/offset in CLI)

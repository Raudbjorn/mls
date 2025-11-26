# MLS - Beautiful Meilisearch TUI & CLI

A powerful and intuitive Terminal User Interface (TUI) and Command Line Interface (CLI) for [Meilisearch](https://www.meilisearch.com/), the lightning-fast search engine.

![Meilisearch](https://raw.githubusercontent.com/meilisearch/meilisearch/main/assets/logo.svg)

## Features

### 🎨 Beautiful TUI Mode
- **Interactive Dashboard** - ASCII art logo, server stats, and health monitoring
- **Search Interface** - Live search with syntax highlighting and result preview
- **Index Management** - Create, update, delete indexes with visual feedback
- **Task Queue Viewer** - Real-time task monitoring with auto-refresh
- **Settings Editor** - Visual configuration editor with JSON support
- **Meilisearch Brand Colors** - Hot Pink (#FF5CAA) themed interface

### ⚡ Powerful CLI Mode
- **Full API Coverage** - Implements all Meilisearch Postman API endpoints
- **Multiple Output Formats** - Table, JSON, YAML, Plain text
- **Bash Completion** - Auto-completion for all commands and arguments
- **Batch Operations** - Scriptable commands for automation

### 🔍 Smart Auto-Discovery
Automatically detects Meilisearch configuration from:
1. Environment variables (`MEILI_HTTP_ADDR`, `MEILI_MASTER_KEY`)
2. Standard config files (`/etc/meilisearch.conf`, `~/.config/meilisearch/config.toml`)
3. Systemd service configuration
4. Running local instances

## Installation

### From Source
```bash
# Clone the repository
git clone https://github.com/yourusername/mls.git
cd mls

# Build and install
cargo build --release
cargo install --path .

# Generate bash completion
mls generate-completion bash > ~/.local/share/bash-completion/completions/mls
```

### Quick Start

```bash
# Start the TUI (auto-detects configuration)
mls

# Or with manual configuration
mls --host http://localhost:7700 --key your-master-key

# Check server status
mls status

# Search an index
mls search movies "star wars" --limit 10

# List all indexes
mls index list
```

## Usage

### TUI Mode

Launch the TUI by running `mls` without arguments:

```bash
mls
```

### Web TUI in the Browser

Run the TUI inside your browser with a WebSocket/PTY bridge powered by xterm.js:

```bash
# Bind to localhost:8080 by default
mls web

# Or expose it on your LAN
mls web --host 0.0.0.0 --port 8080
```

Then open `http://<host>:<port>` to interact with the full Ratatui interface streamed through your browser.

#### Navigation
- **Tab/Shift+Tab** - Navigate between screens
- **↑/↓** - Navigate lists
- **Enter** - Select item
- **Esc** - Go back
- **?** - Show help
- **q** - Quit

#### Screens
- **Dashboard** - Server overview and statistics
- **Search** - Interactive search interface
- **Indexes** - Manage indexes
- **Tasks** - Monitor async tasks
- **Settings** - Configure indexes and features

### CLI Mode

Execute specific commands without entering the TUI:

#### Index Management
```bash
# List all indexes
mls index list

# Create a new index
mls index create movies --primary-key id

# Get index info
mls index get movies

# Delete an index
mls index delete movies --force

# Get index stats
mls index stats movies
```

#### Document Operations
```bash
# Add documents from JSON file
mls documents add movies documents.json

# List documents
mls documents list movies --limit 20

# Get a specific document
mls documents get movies 12345

# Delete documents
mls documents delete movies --ids 1,2,3
```

#### Search
```bash
# Basic search
mls search movies "star wars"

# Advanced search with filters
mls search movies "sci-fi" \
  --filter "year > 2000" \
  --sort "rating:desc" \
  --limit 20 \
  --attributes "title,year,rating"
```

#### API Keys
```bash
# List API keys
mls api-keys list

# Create a new key
mls api-keys create "Search Key" \
  --actions "search" \
  --indexes "movies,books"

# Delete a key
mls api-keys delete key_uid --force
```

#### Tasks
```bash
# List recent tasks
mls tasks list --limit 20

# Get task details
mls tasks get 1234

# Watch task queue (auto-refresh)
mls tasks watch --interval 2
```

#### Settings
```bash
# Get index settings
mls settings get movies

# Update settings from JSON file
mls settings update movies settings.json

# Configure embedders for vector search
mls settings embedders movies --config embedder.json
```

#### Experimental Features
```bash
# Enable vector search
mls experimental enable vector-store

# Configure OpenAI embedder
mls experimental vector-search movies \
  --openai-key sk-... \
  --config vector-config.json
```

### Configuration

#### Auto-Discovery Priority
1. Command-line arguments (`--host`, `--key`)
2. Environment variables
3. Config files
4. Systemd service
5. Default (localhost:7700)

#### Config File Format
Create `~/.config/meilisearch/config.toml`:
```toml
http_addr = "localhost:7700"
master_key = "your-master-key"
```

#### Environment Variables
```bash
export MEILI_HTTP_ADDR="http://localhost:7700"
export MEILI_MASTER_KEY="your-master-key"
```

### Shell Completion

Generate completion scripts for your shell:

```bash
# Bash
mls generate-completion bash > ~/.local/share/bash-completion/completions/mls

# Zsh
mls generate-completion zsh > ~/.zfunc/_mls

# Fish
mls generate-completion fish > ~/.config/fish/completions/mls.fish

# PowerShell
mls generate-completion powershell > mls.ps1
```

## Architecture

### Project Structure
```
mls/
├── src/
│   ├── main.rs           # Entry point and CLI command handlers
│   ├── app.rs            # Application state management
│   ├── cli.rs            # Clap command definitions
│   ├── discovery.rs      # Configuration auto-discovery
│   └── tui.rs            # TUI rendering and event handling
├── Cargo.toml
└── README.md
```

### Key Components
- **Discovery Module** - Smart configuration detection
- **CLI Parser** - Comprehensive command structure with Clap
- **App State** - Centralized state management for TUI
- **TUI Renderer** - Ratatui-based beautiful interface
- **Async Runtime** - Tokio for concurrent operations

## Advanced Features

### Vector Search Configuration
Configure embedders for semantic search:

```json
{
  "embedders": {
    "default": {
      "source": "openAi",
      "apiKey": "sk-...",
      "model": "text-embedding-ada-002",
      "dimensions": 1536
    }
  }
}
```

### Task Queue Management
Monitor and manage async operations:
```bash
# Cancel all enqueued tasks
mls tasks cancel --all --force

# Filter tasks by status
mls tasks list --status failed --limit 50
```

### Output Formats
Control output format for scripting:
```bash
# JSON output
mls index list --output json | jq '.results[]'

# YAML output
mls status --output yaml

# Plain text (default)
mls status --output table
```

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.

### Development Setup
```bash
# Clone and setup
git clone https://github.com/yourusername/mls.git
cd mls

# Run in development
cargo run

# Run tests
cargo test

# Format code
cargo fmt

# Lint
cargo clippy
```

## License

MIT License - See LICENSE file for details

## Acknowledgments

- [Meilisearch](https://www.meilisearch.com/) - The amazing search engine
- [Ratatui](https://ratatui.rs/) - The TUI framework
- [Clap](https://github.com/clap-rs/clap) - Command-line parsing

---

Made with ❤️ for the Meilisearch community

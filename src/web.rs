use std::{
    io::{Read, Write},
    net::SocketAddr,
    sync::{Arc, Mutex},
    thread,
};

use anyhow::{Context, Result};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use crate::discovery::MeiliConfig;

#[derive(Clone)]
struct WebState {
    config: MeiliConfig,
    index_html: &'static str,
}

/// Serve the TUI through a browser using a PTY + WebSocket bridge.
pub async fn serve_web(config: MeiliConfig, host: String, port: u16) -> Result<()> {
    let addr: SocketAddr = format!("{}:{}", host, port)
        .parse()
        .context("invalid listen address")?;

    let state = Arc::new(WebState {
        config,
        index_html: INDEX_HTML,
    });

    let app = Router::new()
        .route("/", get(index))
        .route("/ws", get(ws_handler))
        .with_state(state.clone());

    let listener = TcpListener::bind(addr).await?;
    println!("Browser TUI available at http://{}", addr);

    axum::serve(listener, app).await?;
    Ok(())
}

async fn index(State(state): State<Arc<WebState>>) -> impl IntoResponse {
    Html(state.index_html)
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<Arc<WebState>>) -> impl IntoResponse {
    ws.on_upgrade(|socket| async move {
        if let Err(err) = handle_socket(socket, state).await {
            eprintln!("websocket session ended: {err:?}");
        }
    })
}

async fn handle_socket(mut socket: WebSocket, state: Arc<WebState>) -> Result<()> {
    let default_size = PtySize {
        rows: 32,
        cols: 120,
        pixel_width: 0,
        pixel_height: 0,
    };

    let mut session = spawn_tui(&state.config, default_size)?;
    let writer = Arc::new(Mutex::new(session.writer.take().unwrap()));
    let master = Arc::new(Mutex::new(session.master.take().unwrap()));
    let mut child = session.child.take().unwrap();
    let reader = session.reader;

    // Forward PTY output to the websocket
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    thread::spawn(move || {
        let mut reader = reader;
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let chunk = String::from_utf8_lossy(&buf[..n]).to_string();
                    if tx.send(chunk).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let (mut ws_tx, mut ws_rx) = socket.split();

    // Outbound task: PTY -> WebSocket
    let outbound = tokio::spawn(async move {
        while let Some(chunk) = rx.recv().await {
            let msg = ServerMessage::Output { data: chunk };
            if ws_tx
                .send(Message::Text(serde_json::to_string(&msg).unwrap()))
                .await
                .is_err()
            {
                break;
            }
        }
        let _ = ws_tx.send(Message::Close(None)).await;
    });

    // Inbound: WebSocket -> PTY
    while let Some(Ok(msg)) = ws_rx.next().await {
        match msg {
            Message::Text(text) => {
                if let Ok(client) = serde_json::from_str::<ClientMessage>(&text) {
                    match client {
                        ClientMessage::Input { data } => {
                            if let Ok(mut guard) = writer.lock() {
                                let _ = guard.write_all(data.as_bytes());
                                let _ = guard.flush();
                            }
                        }
                        ClientMessage::Resize { cols, rows } => {
                            if let Ok(mut guard) = master.lock() {
                                let _ = guard.resize(PtySize {
                                    rows,
                                    cols,
                                    pixel_width: 0,
                                    pixel_height: 0,
                                });
                            }
                        }
                    }
                }
            }
            Message::Binary(bin) => {
                if let Ok(mut guard) = writer.lock() {
                    let _ = guard.write_all(&bin);
                    let _ = guard.flush();
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    let _ = outbound.abort();
    let _ = child.kill();

    Ok(())
}

struct PtySession {
    reader: Box<dyn std::io::Read + Send>,
    writer: Option<Box<dyn std::io::Write + Send>>,
    master: Option<Box<dyn MasterPty + Send>>,
    child: Option<Box<dyn portable_pty::Child + Send>>,
}

fn spawn_tui(config: &MeiliConfig, size: PtySize) -> Result<PtySession> {
    let system = native_pty_system();
    let pair = system.openpty(size)?;

    let exe = std::env::current_exe()?;
    let mut cmd = CommandBuilder::new(exe.to_string_lossy().to_string());
    cmd.arg("tui");
    cmd.env("MEILI_HTTP_ADDR", &config.host);
    if let Some(key) = &config.master_key {
        cmd.env("MEILI_MASTER_KEY", key);
    }

    let child = pair.slave.spawn_command(cmd)?;
    let reader = pair.master.try_clone_reader()?;
    let writer = pair.master.take_writer()?;

    Ok(PtySession {
        reader,
        writer: Some(writer),
        master: Some(pair.master),
        child: Some(child),
    })
}

#[derive(Debug, serde::Deserialize)]
#[serde(tag = "type")]
enum ClientMessage {
    Input { data: String },
    Resize { cols: u16, rows: u16 },
}

#[derive(Debug, serde::Serialize)]
#[serde(tag = "type")]
enum ServerMessage {
    Output { data: String },
}

// Simple static page that hosts xterm.js and connects back to the WebSocket
const INDEX_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>MLS Web TUI</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/xterm@5.3.0/css/xterm.css" />
  <style>
    :root {
      --bg: #0d1117;
      --panel: #111827;
      --accent: #ff5caa;
      --text: #e5e7eb;
    }
    body {
      margin: 0;
      background: radial-gradient(circle at 20% 20%, rgba(255,92,170,0.08), transparent 35%), radial-gradient(circle at 80% 30%, rgba(92,255,170,0.08), transparent 35%), var(--bg);
      color: var(--text);
      font-family: "JetBrains Mono", "Fira Code", Menlo, monospace;
      height: 100vh;
      display: flex;
      align-items: center;
      justify-content: center;
    }
    #frame {
      width: min(1200px, 96vw);
      height: min(720px, 90vh);
      background: var(--panel);
      border: 1px solid rgba(255,255,255,0.05);
      border-radius: 16px;
      box-shadow: 0 20px 60px rgba(0,0,0,0.35);
      overflow: hidden;
      display: flex;
      flex-direction: column;
    }
    header {
      padding: 14px 18px;
      display: flex;
      justify-content: space-between;
      align-items: center;
      background: linear-gradient(90deg, rgba(255,92,170,0.18), transparent);
      border-bottom: 1px solid rgba(255,255,255,0.06);
      letter-spacing: 0.01em;
    }
    header .title {
      font-weight: 700;
      font-size: 16px;
      color: #fff;
    }
    header .pill {
      padding: 6px 12px;
      background: rgba(255,92,170,0.12);
      border: 1px solid rgba(255,92,170,0.4);
      color: var(--text);
      border-radius: 999px;
      font-size: 12px;
    }
    #terminal {
      flex: 1;
      padding: 12px;
      background: #0b1024;
    }
    .xterm {
      padding: 6px;
      border-radius: 10px;
      height: 100%;
    }
  </style>
</head>
<body>
  <div id="frame">
    <header>
      <div class="title">MLS Web Terminal</div>
      <div class="pill">Streaming Ratatui over WebSocket</div>
    </header>
    <div id="terminal"></div>
  </div>

  <script type="module">
    import { Terminal } from "https://cdn.jsdelivr.net/npm/xterm@5.3.0/lib/xterm.js";

    const term = new Terminal({
      cursorBlink: true,
      convertEol: true,
      fontSize: 14,
      theme: {
        background: "#0b1024",
        foreground: "#e5e7eb",
        cursor: "#ff5caa"
      }
    });

    const container = document.getElementById("terminal");
    term.open(container);
    term.focus();

    const proto = location.protocol === "https:" ? "wss" : "ws";
    const socket = new WebSocket(`${proto}://${location.host}/ws`);

    socket.addEventListener("open", () => {
      sendResize();
    });

    socket.addEventListener("message", (event) => {
      try {
        const msg = JSON.parse(event.data);
        if (msg.type === "Output" && msg.data) {
          term.write(msg.data);
        }
      } catch (_) {
        term.write(event.data);
      }
    });

    socket.addEventListener("close", () => {
      term.write("\\r\\n\\r\\n[session closed]\\r\\n");
    });

    term.onData((data) => {
      socket.send(JSON.stringify({ type: "Input", data }));
    });

    window.addEventListener("resize", sendResize);

    function sendResize() {
      const cols = term.cols;
      const rows = term.rows;
      socket.send(JSON.stringify({ type: "Resize", cols, rows }));
    }
  </script>
</body>
</html>
"##;

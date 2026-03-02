// researcher/src/ws_l2book.rs
// 🛡️ Sonde 1: Orderbuch

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use tokio::time::{sleep, Duration};
use tracing::{info, error, warn};
use rust_decimal::Decimal;
use std::str::FromStr;
use crate::types::{L2Snapshot, L2Level};

#[derive(Debug, Clone)]
pub enum L2BookEvent {
    Snapshot(L2Snapshot, String),
}

pub struct L2BookWs {
    rx: mpsc::UnboundedReceiver<L2BookEvent>,
}

impl L2BookWs {
    pub async fn new(is_testnet: bool, initial_symbols: Vec<String>) -> Self {
        let (event_tx, rx) = mpsc::unbounded_channel::<L2BookEvent>();
        let url = if is_testnet {
            "wss://api.hyperliquid-testnet.xyz/ws"
        } else {
            "wss://api.hyperliquid.xyz/ws"
        }
        .to_string();

        tokio::spawn(Self::run_loop(url, event_tx, initial_symbols));
        Self { rx }
    }

    async fn run_loop(
        url: String,
        event_tx: mpsc::UnboundedSender<L2BookEvent>,
        symbols: Vec<String>,
    ) {
        let mut reconnect_attempt = 0u32;

        loop {
            let wait_secs = reconnect_attempt.min(30) as u64;
            sleep(Duration::from_secs(wait_secs.max(2))).await;

            let (ws_stream, _) = match connect_async(&url).await {
                Ok(val) => {
                    reconnect_attempt = 0;
                    val
                }
                Err(e) => {
                    reconnect_attempt += 1;
                    if reconnect_attempt >= 3 {
                        warn!(
                            "⚠️ L2Book-Sonde: Verbindung fehlgeschlagen (Versuch {}): {}",
                            reconnect_attempt, e
                        );
                    } else {
                        error!("❌ L2Book-Sonde Verbindung fehlgeschlagen: {}", e);
                    }
                    continue;
                }
            };

            info!("✅ L2Book-Sonde: Orderbuch-Leitung stabil.");

            // 🛡️ Kurze Pause: Server braucht Zeit nach dem Handshake
            sleep(Duration::from_millis(200)).await;

            let (mut write, mut read) = ws_stream.split();

            let mut subscribe_ok = true;
            for symbol in &symbols {
                let sub = json!({
                    "method": "subscribe",
                    "subscription": {
                        "type": "l2Book",
                        "coin": symbol
                    }
                });
                if write.send(Message::Text(sub.to_string())).await.is_err() {
                    error!("❌ L2Book-Sonde: Subscribe fehlgeschlagen für {}", symbol);
                    subscribe_ok = false;
                    break;
                }
                // 🛡️ Throttling: 30ms Pause pro Symbol
                sleep(Duration::from_millis(30)).await;
            }

            if !subscribe_ok {
                reconnect_attempt += 1;
                continue;
            }

            info!("📡 L2Book-Sonde: {} Symbol-Abos registriert.", symbols.len());

            loop {
                tokio::select! {
                    msg = read.next() => {
                        match msg {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                                    let channel = v["channel"].as_str().unwrap_or("");
                                    if channel == "l2Book" {
                                        if let Some(event) = parse_l2_snapshot(&v["data"], &symbols) {
                                            if event_tx.send(event).is_err() {
                                                return;
                                            }
                                        }
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(p))) => {
                                let _ = write.send(Message::Pong(p)).await;
                            }
                            _ => break,
                        }
                    }
                    _ = sleep(Duration::from_secs(20)) => {
                        let ping = json!({ "method": "ping" });
                        if write.send(Message::Text(ping.to_string())).await.is_err() {
                            break;
                        }
                    }
                }
            }

            reconnect_attempt += 1;
        }
    }

    pub async fn next_event(&mut self) -> Option<L2BookEvent> {
        self.rx.recv().await
    }
}

fn parse_l2_snapshot(data: &Value, filter_symbols: &[String]) -> Option<L2BookEvent> {
    let symbol = data["coin"].as_str()?.to_string();

    if !filter_symbols.contains(&symbol) {
        return None;
    }

    let timestamp = data["time"].as_u64().unwrap_or(0);

    let mut bids = Vec::new();
    let mut asks = Vec::new();

    // Hyperliquid Level-Format: [{"px": "0.1234", "sz": "1000", "n": 5}, ...]
    if let Some(levels) = data["levels"].as_array() {
        if let Some(bids_arr) = levels.get(0).and_then(|l| l.as_array()) {
            for level in bids_arr {
                if let (Some(px), Some(sz)) = (level["px"].as_str(), level["sz"].as_str()) {
                    if let (Ok(price), Ok(size)) =
                        (Decimal::from_str(px), Decimal::from_str(sz))
                    {
                        bids.push(L2Level { price, size });
                    }
                }
            }
        }
        if let Some(asks_arr) = levels.get(1).and_then(|l| l.as_array()) {
            for level in asks_arr {
                if let (Some(px), Some(sz)) = (level["px"].as_str(), level["sz"].as_str()) {
                    if let (Ok(price), Ok(size)) =
                        (Decimal::from_str(px), Decimal::from_str(sz))
                    {
                        asks.push(L2Level { price, size });
                    }
                }
            }
        }
    }

    let raw_json = data.to_string();

    Some(L2BookEvent::Snapshot(
        L2Snapshot {
            symbol,
            timestamp,
            bids,
            asks,
        },
        raw_json,
    ))
}
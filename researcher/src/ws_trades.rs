// researcher/src/ws_trades.rs
// 🛡️ Sonde 2: Trades

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use tokio::time::{sleep, Duration};
use tracing::{info, error, warn};
use rust_decimal::Decimal;
use std::str::FromStr;
use crate::types::TradeSide;

#[derive(Debug, Clone)]
pub struct TradeWsEvent {
    pub symbol: String,
    pub timestamp: u64,
    pub side: TradeSide,
    pub price: Decimal,
    pub size: Decimal,
}

pub struct TradesWs {
    rx: mpsc::UnboundedReceiver<Vec<TradeWsEvent>>,
}

impl TradesWs {
    pub async fn new(is_testnet: bool, initial_symbols: Vec<String>) -> Self {
        let (event_tx, rx) = mpsc::unbounded_channel::<Vec<TradeWsEvent>>();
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
        event_tx: mpsc::UnboundedSender<Vec<TradeWsEvent>>,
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
                            "⚠️ Trade-Sonde: Verbindung fehlgeschlagen (Versuch {}): {}",
                            reconnect_attempt, e
                        );
                    } else {
                        error!("❌ Trade-Sonde Verbindung fehlgeschlagen: {}", e);
                    }
                    continue;
                }
            };

            info!("✅ Trade-Sonde: Trade-Leitung stabil.");

            // 🛡️ Kurze Pause: Server braucht Zeit nach dem Handshake
            sleep(Duration::from_millis(200)).await;

            let (mut write, mut read) = ws_stream.split();

            let mut subscribe_ok = true;
            for symbol in &symbols {
                let sub = json!({
                    "method": "subscribe",
                    "subscription": {
                        "type": "trades",
                        "coin": symbol
                    }
                });
                if write.send(Message::Text(sub.to_string())).await.is_err() {
                    error!("❌ Trade-Sonde: Subscribe fehlgeschlagen für {}", symbol);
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

            info!("📡 Trade-Sonde: {} Symbol-Abos registriert.", symbols.len());

            loop {
                tokio::select! {
                    msg = read.next() => {
                        match msg {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                                    if let Some(events) = parse_trades(&v, &symbols) {
                                        if event_tx.send(events).is_err() {
                                            return;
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

    pub async fn next_event(&mut self) -> Option<Vec<TradeWsEvent>> {
        self.rx.recv().await
    }
}

fn parse_trades(data: &Value, filter_symbols: &[String]) -> Option<Vec<TradeWsEvent>> {
    let trades = data["data"].as_array()?;
    let mut events = Vec::new();

    for trade in trades {
        let symbol = trade["coin"].as_str()?.to_string();

        if !filter_symbols.contains(&symbol) {
            continue;
        }

        let timestamp = trade["time"].as_u64().unwrap_or(0);
        let side_str = trade["side"].as_str().unwrap_or("");
        let side = if side_str == "B" || side_str == "buy" {
            TradeSide::Buy
        } else {
            TradeSide::Sell
        };

        let price = trade["px"]
            .as_str()
            .and_then(|s| Decimal::from_str(s).ok())
            .unwrap_or(Decimal::ZERO);
        let size = trade["sz"]
            .as_str()
            .and_then(|s| Decimal::from_str(s).ok())
            .unwrap_or(Decimal::ZERO);

        events.push(TradeWsEvent {
            symbol,
            timestamp,
            side,
            price,
            size,
        });
    }

    if events.is_empty() {
        None
    } else {
        Some(events)
    }
}
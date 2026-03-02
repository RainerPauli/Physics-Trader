// researcher/src/ws_asset_ctx.rs
// 🛡️ Sonde 3: Context

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use tokio::time::{sleep, Duration};
use tracing::{info, error, warn};
use rust_decimal::Decimal;
use std::str::FromStr;

#[derive(Debug, Clone)]
pub struct ContextEvent {
    pub symbol: String,
    pub oracle_px: Decimal,
    pub funding_rate: Decimal,
    pub open_interest: Decimal,
    pub day_base_vlm: Decimal,
    pub timestamp: u64,
}

pub struct AssetCtxWs {
    rx: mpsc::UnboundedReceiver<Vec<ContextEvent>>,
}

impl AssetCtxWs {
    pub async fn new(is_testnet: bool, initial_symbols: Vec<String>) -> Self {
        let (event_tx, rx) = mpsc::unbounded_channel::<Vec<ContextEvent>>();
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
        event_tx: mpsc::UnboundedSender<Vec<ContextEvent>>,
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
                            "⚠️ Context-Sonde: Verbindung fehlgeschlagen (Versuch {}): {}",
                            reconnect_attempt, e
                        );
                    } else {
                        error!("❌ Context-Sonde Verbindung fehlgeschlagen: {}", e);
                    }
                    continue;
                }
            };

            info!("✅ Context-Sonde: Gravitations-Leitung stabil.");

            // 🛡️ Kurze Pause: Server braucht Zeit nach dem Handshake
            sleep(Duration::from_millis(200)).await;

            let (mut write, mut read) = ws_stream.split();

            let mut subscribe_ok = true;
            for symbol in &symbols {
                let sub = json!({
                    "method": "subscribe",
                    "subscription": {
                        "type": "activeAssetCtx",
                        "coin": symbol
                    }
                });
                if write.send(Message::Text(sub.to_string())).await.is_err() {
                    error!("❌ Context-Sonde: Subscribe fehlgeschlagen für {}", symbol);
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

            info!("📡 Context-Sonde: {} Symbol-Abos registriert.", symbols.len());

            loop {
                tokio::select! {
                    msg = read.next() => {
                        match msg {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                                    let ch = v["channel"].as_str().unwrap_or("");
                                    if ch == "activeAssetCtx" || ch == "activeSpotAssetCtx" {
                                        if let Some(event) = parse_single_ctx(&v["data"], &symbols) {
                                            if event_tx.send(vec![event]).is_err() {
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

    pub async fn next_event(&mut self) -> Option<Vec<ContextEvent>> {
        self.rx.recv().await
    }
}

fn parse_single_ctx(data: &Value, filter_symbols: &[String]) -> Option<ContextEvent> {
    let symbol = data["coin"].as_str()?.to_string();

    if !filter_symbols.contains(&symbol) {
        return None;
    }

    let ctx = data["ctx"].as_object()?;

    let oracle_px = ctx["markPx"]
        .as_str()
        .and_then(|s| Decimal::from_str(s).ok())
        .unwrap_or(Decimal::ZERO);
    let funding_rate = ctx["funding"]
        .as_str()
        .and_then(|s| Decimal::from_str(s).ok())
        .unwrap_or(Decimal::ZERO);
    let open_interest = ctx["openInterest"]
        .as_str()
        .and_then(|s| Decimal::from_str(s).ok())
        .unwrap_or(Decimal::ZERO);
    let day_base_vlm = ctx["dayBaseVlm"]
        .as_str()
        .and_then(|s| Decimal::from_str(s).ok())
        .unwrap_or(Decimal::ZERO);

    if oracle_px == Decimal::ZERO {
        warn!("⚠️ Context-Paket für {} hat oracle_px=0, wird verworfen.", symbol);
        return None;
    }

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    Some(ContextEvent {
        symbol,
        oracle_px,
        funding_rate,
        open_interest,
        day_base_vlm,
        timestamp,
    })
}
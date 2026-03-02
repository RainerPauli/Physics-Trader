// researcher/src/main.rs
// 🛡️ THE ALLIANCE - Researcher v2.8.7 [ELITE-FLOW-COMPLETE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS
// Protocol: Sofortiger Trade-Flow für MEE-Score & Fillrate-Berechnung.

use anyhow::Result;
use tokio::signal;
use tokio::time::{interval_at, Duration, Instant};
use tracing::{info, warn};
use researcher::config::{CSV_FLUSH_SECS, get_profile_dir};
use researcher::handlers::Handlers;
use researcher::services::{run_heartbeat, run_watchdog, save_profiles, shutdown};
use researcher::state::AppState;
use researcher::storage::Storage;
use researcher::discovery::AllianzDiscovery;
use researcher::ws_asset_ctx::AssetCtxWs;
use researcher::ws_l2book::{L2BookWs, L2BookEvent};
use researcher::ws_trades::TradesWs;
use researcher::QuantumAnalyzer;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(tracing::Level::INFO.into()),
        )
        .init();

    info!("🛡️ ALLIANCE RESEARCHER v2.8.7 [FLOW-ACTIVE] startet");

    // 1. Discovery Instanz (Wichtig für den 500-Tick State)
    let mut discovery = AllianzDiscovery::new();
    let mut symbols = discovery.fetch_universe().await?;
    
    // HÄRTERER FILTER: Keine Stables, kein PURR
    symbols.retain(|s| !s.contains("USDC") && !s.contains("USDT") && !s.contains("PURR"));
    info!("📡 Universum: {} Assets geladen.", symbols.len());

    // 2. Infrastruktur initialisieren
    let mut storage = Storage::init()?;
    let mut state = AppState::new(&symbols);
    let mut handlers = Handlers::new();
    let analyzer = QuantumAnalyzer::new(1000.0);

    // Initialer Probation-Start für alle geladenen Assets (mit Persistenz-Check)
    let counts = storage.get_l2_counts();
    let now = researcher::services::now_ms() as i64;
    for s in &symbols {
        let existing_count = counts.get(s).cloned().unwrap_or(0);
        discovery.start_probation(s, now, existing_count);
        if let Some(builder) = state.builders.get_mut(s) {
            builder.l2_update_count = existing_count as u64;
        }
    }

    // 4. Ticker Setup (moved before reconnection loop as they are persistent)
    let start = Instant::now();
    let mut flush_ticker = interval_at(start + Duration::from_secs(CSV_FLUSH_SECS), Duration::from_secs(CSV_FLUSH_SECS));
    let mut hb_ticker = interval_at(start + Duration::from_secs(10), Duration::from_secs(10));
    let mut profile_ticker = interval_at(start + Duration::from_secs(60), Duration::from_secs(60));

    let mut watchdog_last_count: u64;
    let mut watchdog_stale_ticks: u64;
    let profile_dir_str = get_profile_dir().to_string_lossy().into_owned();

    // 3. Reconnection Loop für Sonden
    'reconnection: loop {
        info!("🔄 Sonden-Abonnements werden (neu) gestartet...");
        
        let mut l2_sonde = L2BookWs::new(false, symbols.clone()).await;
        let mut trade_sonde = TradesWs::new(false, symbols.clone()).await;
        let mut ctx_sonde = AssetCtxWs::new(false, symbols.clone()).await;

        // Reset Watchdog Metriken bei jedem (Neu-)Start
        watchdog_last_count = state.count_l2;
        watchdog_stale_ticks = 0;

        // 5. Main Loop (Inner)
        loop {
            tokio::select! {
                biased;

                _ = signal::ctrl_c() => {
                    let (c_l2, c_tr, c_ctx) = (state.count_l2, state.count_tr, state.count_ctx);
                    shutdown(&mut state, &mut storage, &profile_dir_str, c_l2, c_tr, c_ctx, &discovery.active_assets);
                    return Ok(());
                }

                // --- L2 DATEN ---
                event_opt = l2_sonde.next_event() => {
                    if let Some(event) = event_opt {
                        let symbol = match &event {
                            L2BookEvent::Snapshot(snap, _) => &snap.symbol,
                        };

                        // 🛡️ ELITE GATE: Nur Elite oder Probation landet in der DB
                        if discovery.banned_assets.contains(symbol) { 
                            state.builders.remove(symbol);
                            state.last_l2.remove(symbol);
                            continue; 
                        }
                        
                        let _ = handlers.process_l2(event, &mut state, &mut storage);
                    } else { 
                        warn!("⚠️ L2-Sonde Stream unterbrochen.");
                        break; 
                    }
                }

                // --- TRADES ---
                trade_opt = trade_sonde.next_event() => {
                    if let Some(trades) = trade_opt {
                        for trade in trades {
                            if discovery.banned_assets.contains(&trade.symbol) {
                                state.builders.remove(&trade.symbol);
                                state.last_l2.remove(&trade.symbol);
                                continue;
                            }
                            let _ = handlers.process_trades(vec![trade], &mut state, &mut storage);
                        }
                    } else { 
                        warn!("⚠️ Trade-Sonde Stream unterbrochen.");
                        break; 
                    }
                }

                // --- CONTEXT (Oracle/OI/Volume) ---
                ctx_opt = ctx_sonde.next_event() => {
                    if let Some(ctxs) = ctx_opt {
                        for ctx in ctxs {
                            if !discovery.banned_assets.contains(&ctx.symbol) {
                                let _ = handlers.process_ctx(vec![ctx], &mut state, &mut storage);
                            }
                        }
                    } else { 
                        warn!("⚠️ Context-Sonde Stream unterbrochen.");
                        break; 
                    }
                }

                _ = flush_ticker.tick() => { let _ = storage.flush(); }

                _ = hb_ticker.tick() => {
                    run_heartbeat(&mut state, &mut storage, &analyzer);

                    if run_watchdog(state.count_l2, &mut watchdog_last_count, &mut watchdog_stale_ticks) {
                        warn!("🔄 SOFT-RESET: Watchdog ausgelöst. Starte Abos neu...");
                        let _ = storage.flush();
                        continue 'reconnection;
                    }

                    // --- MEE-QUALITY-GATE (Throttled: Max 5 pro Heartbeat) ---
                    let mut updates = Vec::new();
                    let mut check_count = 0;
                    for (symbol, builder) in state.builders.iter_mut() {
                        if discovery.probation_records.contains_key(symbol) {
                            if builder.l2_update_count >= researcher::discovery::MIN_PROBATION_TICKS {
                                if let Some(profile) = builder.try_generate_profile(Some(&storage.conn)) {
                                    let score = profile.microstructure_features.mee_score;
                                    let gap = builder.sum_tick_gap as f64 / builder.tick_count.max(1) as f64;
                                    let spr = builder.sum_spread / builder.l2_update_count.max(1) as f64;

                                    if score >= 60.0 {
                                        updates.push((symbol.clone(), true, score, "MEE Quality OK".to_string()));
                                    } else {
                                        let reason = if builder.tick_count == 0 {
                                            "No Trades".to_string()
                                        } else {
                                            format!("Gap {:.0}ms / Spr {:.2}bps", gap, spr)
                                        };
                                        updates.push((symbol.clone(), false, score, reason));
                                    }
                                    check_count += 1;
                                    if check_count >= 5 { break; } 
                                }
                            }
                        }
                    }

                    for (symbol, is_elite, score, reason) in updates {
                        if is_elite {
                            discovery.promote_to_elite(&symbol);
                        } else {
                            discovery.ban_asset(&symbol, &format!("Score {:.4} < 60.0 ({})", score, reason));
                            state.builders.remove(&symbol);
                            state.last_l2.remove(&symbol);
                        }
                    }
                }

                _ = profile_ticker.tick() => {
                    save_profiles(&mut state, &mut storage, &profile_dir_str, &discovery.active_assets, discovery.probation_records.len());
                }
            }
        }
    }
}
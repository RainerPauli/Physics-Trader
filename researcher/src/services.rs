// researcher/src/services.rs
// 🛡️ THE ALLIANCE - Services v2.9.8 [ALIGNED WITH STORAGE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

use crate::config::{OFI_HEARTBEAT_MS, EPSILON, WATCHDOG_STALE_SECS};
use crate::state::AppState;
use crate::storage::Storage;
use crate::QuantumAnalyzer;

/// Gibt die aktuelle Systemzeit in Millisekunden zurück.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Watchdog-Check: gibt `true` zurück, wenn ein Neustart erzwungen werden soll.
pub fn run_watchdog(
    count_l2: u64,
    last_count: &mut u64,
    stale_ticks: &mut u64,
) -> bool {
    if count_l2 == *last_count {
        *stale_ticks += 10;
        if *stale_ticks >= WATCHDOG_STALE_SECS {
            warn!(
                "🚨 WATCHDOG: L2 seit {}s eingefroren (count={}) – erzwinge Neustart.",
                stale_ticks, count_l2
            );
            return true;
        }
    } else {
        *stale_ticks = 0;
        *last_count = count_l2;
    }
    false
}

/// Heartbeat-Einträge für stille Assets schreiben und Status loggen.
pub fn run_heartbeat(
    state: &mut AppState,
    storage: &mut Storage,
    analyzer: &QuantumAnalyzer,
) {
    let ts = now_ms();

    // Heartbeat-Kandidaten sammeln
    let candidates: Vec<(String, f64, f64, f64, f64, f64, f64, f64, f64)> = state
        .last_l2
        .iter()
        .filter_map(|(symbol, l2)| {
            let age_ms = ts.saturating_sub(l2.last_written);
            if age_ms < OFI_HEARTBEAT_MS {
                return None;
            }
            let mid = (l2.b1_px + l2.a1_px) / 2.0;
            let spread = if mid > EPSILON {
                (l2.a1_px - l2.b1_px) / mid * 10000.0
            } else {
                0.0
            };
            let ofi = analyzer.calculate_energy_state(l2.b1_sz, l2.a1_sz, age_ms as f64);
            // Wir geben 0.0 für Absorption mit, da es ein Heartbeat (stiller Markt) ist
            Some((symbol.clone(), mid, spread, ofi, 0.0, l2.b1_px, l2.b1_sz, l2.a1_px, l2.a1_sz))
        })
        .collect();

    for (symbol, mid, spread, ofi, abs, b1_px, b1_sz, a1_px, a1_sz) in candidates {
        // Nutzt nun die universelle write_l2 mit is_hb=1
        let bids = [(b1_px, b1_sz)]; 
        let asks = [(a1_px, a1_sz)];
        
        let _ = storage.write_l2(
            ts as i64,
            &symbol,
            mid,
            spread,
            ofi,
            abs,
            1, // is_hb = 1
            &bids,
            &asks,
        );
        state.count_l2_hb += 1;
    }

    if state.count_l2 == 0 && state.count_tr == 0 && state.count_ctx == 0 {
        warn!("⚠️  HEARTBEAT: Noch keine Ticks empfangen – WS-Verbindung aufbauend?");
    } else {
        info!(
            "💓 Puls: L2:{} | TR:{} | Assets:{}",
            state.count_l2,
            state.count_tr,
            state.last_l2.len()
        );
    }
}

/// Profile für alle Builder speichern - Zusammengefasstes Logging gegen Spam.
pub fn save_profiles(
    state: &mut AppState,
    storage: &mut Storage,
    profile_dir: &str,
    active_assets: &std::collections::HashSet<String>,
    probation_count: usize,
) {
    let now = now_ms() as i64;
    let mut saved = 0u32;
    let elite_count = active_assets.len();
    
    for (symbol, builder) in state.builders.iter_mut() {
        if !active_assets.contains(symbol) {
            continue;
        }

        match builder.save_profile(profile_dir, now, storage) {
            Ok(true) => saved += 1,
            Ok(false) => {}, 
            Err(e) => warn!("⚠️ Fehler beim Speichern von {}: {}", symbol, e),
        }
    }
    
    info!(
        "💾 Janitor: {}/{} Elite-Profile gesichert | {} Assets in MEE-Probation.",
        saved,
        elite_count,
        probation_count
    );
}

/// Shutdown-Routine: flushen, Profile speichern, loggen.
pub fn shutdown(
    state: &mut AppState,
    storage: &mut Storage,
    profile_dir: &str,
    count_l2: u64,
    count_tr: u64,
    count_ctx: u64,
    active_assets: &std::collections::HashSet<String>,
) {
    let _ = storage.flush();
    let now = now_ms() as i64;
    for (symbol, builder) in state.builders.iter_mut() {
        if active_assets.contains(symbol) {
            let _ = builder.save_profile(profile_dir, now, storage);
        }
    }
    info!(
        "🛑 Shutdown. Allianz-Genom gesichert. L2:{} TR:{} CTX:{}",
        count_l2, count_tr, count_ctx
    );
}
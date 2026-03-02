// researcher/src/discovery.rs
// 🛡️ THE ALLIANCE - Discovery Module v7.8.0 [ELITE-HARDENING]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS
// Protocol: Rückkehr zu verschärften Elite-Standards für die Handelsauslese.

use serde_json::{Value, json};
use reqwest::Client;
use anyhow::{Result, Context, bail};
use crate::types::Precision;
use tracing::{info, warn};
use std::collections::{HashMap, HashSet};

const API_URL: &str = "https://api.hyperliquid.xyz/info";

// ⚡ DIE ELITE-FILTER (Modell 1-1-1) - STRENG
const ELITE_TICK_GAP_MAX_MS: f64 = 5000.0;     // HFT-Puls (5s)
const ELITE_SPREAD_MAX_PCT: f64 = 0.005;     // Geringe Friction (0.5%)
const ELITE_SIDE_BIAS_MAX: f64 = 0.80;       // Balance

// 🛡️ DIE ELITE-MINDESTWERTE (Initialer Gatekeeper) - KALIBRIERT
const ELITE_MIN_VOL_24H: f64 = 50_000.0;     // Tradability-Baseline
const ELITE_MIN_OI: f64 = 25_000.0;          // Markttiefe-Baseline
const MIN_BATTLE_ZONE_VOLUME_USD: f64 = 1000.0; // Zurück auf 1k

// ⏱️ DIE ZEITLICHE HÜRDE (Signifikanz-Fenster)
pub const MIN_PROBATION_TICKS: u64 = 5000;         

pub struct ProbationOffice {
    pub tick_count: u64,
    pub sum_gaps: u64,
    pub last_ts: i64,
    pub sum_spread: f64,
    pub side_counts: (u64, u64),
}

pub struct AllianzDiscovery {
    pub banned_assets: HashSet<String>,
    pub active_assets: HashSet<String>,
    pub probation_records: HashMap<String, ProbationOffice>,
}

impl AllianzDiscovery {
    pub fn new() -> Self {
        Self {
            banned_assets: HashSet::new(),
            active_assets: HashSet::new(),
            probation_records: HashMap::new(),
        }
    }

    /// 1. INITIALER CHECK (API)
    pub async fn fetch_universe(&mut self) -> Result<Vec<String>> {
        let client = Client::new();
        let response = client.post(API_URL)
            .json(&json!({ "type": "metaAndAssetCtxs" }))
            .send().await
            .context("Gatekeeper: API fail")?;

        let meta: Value = response.json().await?;
        let mut symbols = Vec::new();

        if let (Some(universe), Some(ctxs)) = (meta[0]["universe"].as_array(), meta[1].as_array()) {
            for (idx, asset) in universe.iter().enumerate() {
                let name = asset["name"].as_str().unwrap_or_default();
                if let Some(ctx) = ctxs.get(idx) {
                    let vol = ctx["dayNtlVlm"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    let oi = ctx["openInterest"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);

                    // Filtern nach den STRENGEN Elite-Limits für die Datenbank
                    if vol >= ELITE_MIN_VOL_24H && oi >= ELITE_MIN_OI {
                        symbols.push(name.to_string());
                    } else {
                        // Sofortiger Bann für Non-Elite (Keine Junk-Daten in DB)
                        self.banned_assets.insert(name.to_string());
                    }
                }
            }
        }
        info!("🛡️ Gatekeeper: {} Assets für Elite-Selection zugelassen.", symbols.len());
        Ok(symbols)
    }

    /// 2. GATED ACCESS (Elite, Probation oder Banned)
    pub fn is_allowed(&mut self, symbol: &str, ts: i64, current_spread: f64, side: &str) -> bool {
        if self.banned_assets.contains(symbol) { return false; }
        if self.active_assets.contains(symbol) { return true; }

        let office = self.probation_records.entry(symbol.to_string()).or_insert(ProbationOffice {
            tick_count: 0,
            sum_gaps: 0,
            last_ts: ts,
            sum_spread: 0.0,
            side_counts: (0, 0),
        });

        let gap = if office.tick_count > 0 { (ts - office.last_ts).max(0) as u64 } else { 0 };
        office.sum_gaps += gap;
        office.sum_spread += current_spread;
        office.tick_count += 1;
        office.last_ts = ts;
        
        if side.to_uppercase().contains('B') { office.side_counts.0 += 1; } 
        else { office.side_counts.1 += 1; }

        // Wir erlauben den Fluss während der Probation. 
        // Die finale Entscheidung trifft nun die MEE-Metrik in main.rs.
        true 
    }

    pub fn start_probation(&mut self, symbol: &str, ts: i64, initial_count: u64) {
        if self.banned_assets.contains(symbol) || self.active_assets.contains(symbol) { return; }
        self.probation_records.entry(symbol.to_string()).or_insert(ProbationOffice {
            tick_count: initial_count,
            sum_gaps: 0,
            last_ts: ts,
            sum_spread: 0.0,
            side_counts: (0, 0),
        });
    }

    pub fn promote_to_elite(&mut self, symbol: &str) {
        info!("💎 MEE-PROMOTION: {} ist nun ELITE.", symbol);
        self.active_assets.insert(symbol.to_string());
        self.probation_records.remove(symbol);
    }

    pub fn ban_asset(&mut self, symbol: &str, reason: &str) {
        warn!("🚫 EXKOMMUNIZIERT: {} (Grund: {})", symbol, reason);
        self.banned_assets.insert(symbol.to_string());
        self.active_assets.remove(symbol);
        self.probation_records.remove(symbol);
    }

    pub fn is_elite(avg_gap: f64, avg_spread: f64, bias: f64, bz_vol: f64) -> bool {
        avg_gap <= ELITE_TICK_GAP_MAX_MS 
        && avg_spread <= ELITE_SPREAD_MAX_PCT 
        && bias.abs() <= ELITE_SIDE_BIAS_MAX
        && bz_vol >= MIN_BATTLE_ZONE_VOLUME_USD
    }

    pub async fn fetch_precision(symbol: &str) -> Result<Precision> {
        let client = Client::new();
        let meta: Value = client.post(API_URL).json(&json!({ "type": "meta" })).send().await?.json().await?;
        if let Some(universe) = meta["universe"].as_array() {
            if let Some(asset) = universe.iter().find(|a| a["name"].as_str() == Some(symbol)) {
                return Ok(Precision {
                    price_decimals: asset["priceDecimals"].as_u64().unwrap_or(6) as u32,
                    size_decimals: asset["sizeDecimals"].as_u64().unwrap_or(0) as u32,
                    min_tick: asset["tickSize"].as_str().and_then(|s| s.parse().ok()).unwrap_or(1e-6),
                    min_size: asset["minSize"].as_str().and_then(|s| s.parse().ok()).unwrap_or(1.0),
                });
            }
        }
        bail!("⚠️ Precision Lost for {}", symbol)
    }
}
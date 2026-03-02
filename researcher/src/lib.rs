// researcher/src/lib.rs
// 🛡️ THE ALLIANCE - Research Library v5.7.0 [KYBERNETIK-UPDATE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS | THERMODYNAMIC-INTEGRITY
// Purpose: Konsolidierung der Modulhierarchie und physikalische Hilfsmittel.

pub mod types;
pub mod discovery;
pub mod timestamp;
pub mod profile_builder;
pub mod storage;        // 🛡️ Aktiviert den Storage-Layer für BLOBs
pub mod config;         // Pfad- und Systemkonfiguration
pub mod state;          // AppState Management
pub mod handlers;       // WebSocket-Event Handler
pub mod services;       // Hintergrund-Dienste
pub mod ws_l2book;
pub mod ws_trades;
pub mod ws_asset_ctx;

// Diese Module befinden sich im Unterordner "analyzers"
pub mod analyzers {
    pub mod l2book_analyzer;
    pub mod ctx_analyzer;
    pub mod trades_analyzer;
    pub mod regime_analyzer;
    pub mod book_integrity;
    pub mod quantum_heatmap;
    pub mod exit_analyzer;
    // Neue kybernetische Sensoren für MEE-Präzision
    pub mod jump_detector;     // Mancini-Threshold Logik
    pub mod adverse_selection;  // Toxicity & Micro-Price Lead
}

// Re-Exports für direkten Zugriff
pub use crate::analyzers::l2book_analyzer;
pub use crate::analyzers::ctx_analyzer;
pub use crate::analyzers::trades_analyzer;
pub use crate::analyzers::regime_analyzer;
pub use crate::analyzers::book_integrity;
pub use crate::analyzers::quantum_heatmap;
pub use crate::analyzers::exit_analyzer;
pub use crate::analyzers::jump_detector;
pub use crate::analyzers::adverse_selection;

use rust_decimal::prelude::ToPrimitive;
use crate::types::L2Snapshot;

// --- Physikalische Hilfsmittel der Allianz ---

/// Berechnet energetische Zustände basierend auf Orderbuch-Dynamik und Zeit-Zerfall.
pub struct QuantumAnalyzer {
    pub decay_constant: f64,
}

impl QuantumAnalyzer {
    pub fn new(decay_ms: f64) -> Self {
        Self {
            decay_constant: 1.0 / decay_ms.max(1.0),
        }
    }

    /// Berechnet den energetischen Zustand (Imbalance + Zeit-Zerfall)
    pub fn calculate_energy_state(&self, bid_vol: f64, ask_vol: f64, age_ms: f64) -> f64 {
        let decay_factor = (-self.decay_constant * age_ms).exp();
        let imbalance = if bid_vol + ask_vol > 0.0 {
            (bid_vol - ask_vol) / (bid_vol + ask_vol)
        } else {
            0.0
        };
        let result = imbalance * decay_factor;
        if result.abs() < 1e-10 { 0.0 } else { result }
    }

    /// Reine statische Imbalance ohne Zeitkomponente
    pub fn calculate_imbalance(&self, bid: f64, ask: f64) -> f64 {
        let sum = bid + ask;
        if sum == 0.0 { 0.0 } else { (bid - ask) / sum }
    }

    /// Berechnet die Absorptions-Dichte (Volumen pro Preis-Range) in der Battle-Zone
    pub fn absorption_density(&self, snap: &L2Snapshot) -> f64 {
        let total_vol_l3: f64 = snap
            .bids.iter().take(3)
            .chain(snap.asks.iter().take(3))
            .map(|l| l.size.to_f64().unwrap_or(0.0))
            .sum();

        let p_min = snap.bids.get(2)
            .map(|l| l.price.to_f64().unwrap_or(0.0))
            .unwrap_or(0.0);
        let p_max = snap.asks.get(2)
            .map(|l| l.price.to_f64().unwrap_or(0.0))
            .unwrap_or(0.0);
        let price_range = (p_max - p_min).abs();

        if price_range > 1e-9 { 
            total_vol_l3 / price_range 
        } else { 
            0.0 
        }
    }
}

/// Filtert Rauschen aus den energetischen Signalen
pub struct ResonanceFilter {
    pub threshold: f64,
}

impl ResonanceFilter {
    pub fn is_significant(&self, energy: f64) -> bool {
        energy.abs() > self.threshold
    }
}
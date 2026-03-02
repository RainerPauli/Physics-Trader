// researcher/src/regime_analyzer.rs
// 🛡️ THE ALLIANCE - Regime Analyzer v3.0.0 [RUSQLITE-NATIVE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use crate::l2book_analyzer::L2Row;

const PHI: f64 = 1.6180339887;
const EMA_ALPHA: f64 = 1.0 / PHI;

/// Gibt zurück: (stationary_score, mean_reversion_pressure, entropy_z, vola_relative, transition_matrix)
pub fn analyze(rows: &[L2Row]) -> (f64, f64, f64, f64, std::collections::HashMap<String, f64>) {
    let mut mid_prices: Vec<f64> = Vec::new();
    let mut coherence_scores: Vec<f64> = Vec::new();

    for row in rows {
        let b1_px = row.bids[0].1;
        let a1_px = row.asks[0].1;

        if b1_px > 0.0 && a1_px > 0.0 {
            let mid = (b1_px + a1_px) / 2.0;
            mid_prices.push(mid);
            let spread_norm = (a1_px - b1_px) / mid;
            coherence_scores.push(1.0 - spread_norm.min(1.0));
        }
    }

    if mid_prices.len() < 10 {
        return (0.5, 0.01, 0.1, 0.01, std::collections::HashMap::new());
    }

    let tick_moves: Vec<f64> = mid_prices.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .collect();

    let avg_tick = if !tick_moves.is_empty() {
        tick_moves.iter().sum::<f64>() / tick_moves.len() as f64
    } else {
        0.0
    };

    let tick_std = if tick_moves.len() > 1 {
        let var = tick_moves.iter().map(|x| (x - avg_tick).powi(2)).sum::<f64>()
            / (tick_moves.len() - 1) as f64;
        var.sqrt()
    } else {
        0.0
    };

    let avg_coherence = if !coherence_scores.is_empty() {
        coherence_scores.iter().sum::<f64>() / coherence_scores.len() as f64
    } else {
        0.5
    };

    let entropy_raw = if tick_std > 1e-15 {
        let cv = tick_std / avg_tick.max(1e-15);
        (cv / 3.0).min(1.0)
    } else {
        0.1
    };
    let entropy_z = (entropy_raw * EMA_ALPHA).max(0.05).min(1.0);
    let stationary_score = avg_coherence.clamp(0.0, 1.0);

    let mut reversions = 0;
    let mut total_moves = 0;
    for window in mid_prices.windows(3) {
        let move1 = window[1] - window[0];
        let move2 = window[2] - window[1];
        if move1 != 0.0 && move2 != 0.0 {
            total_moves += 1;
            if (move1 > 0.0 && move2 < 0.0) || (move1 < 0.0 && move2 > 0.0) {
                reversions += 1;
            }
        }
    }
    let mean_reversion_pressure = if total_moves > 0 {
        reversions as f64 / total_moves as f64
    } else {
        0.01
    };

    let vola_relative = tick_std / avg_tick.max(1e-15);
    let vola_relative_norm = ((vola_relative / 2.0).min(1.0)).max(0.01);

    // --- MARKOV CHAIN TRANSITION MATRIX ---
    use std::collections::HashMap;
    let mut transitions = HashMap::new();
    let mut state_counts = HashMap::new();
    let mut previous_state = None;

    // Wir konstruieren die Zustände über gleitende Fenster von 5 Ticks
    for window in mid_prices.windows(5) {
        let max_px = window.iter().copied().fold(f64::NAN, f64::max);
        let min_px = window.iter().copied().fold(f64::NAN, f64::min);
        let diff = max_px - min_px;
        let avg = window.iter().sum::<f64>() / 5.0;
        let local_vola = if avg > 0.0 { diff / avg } else { 0.0 };
        
        // Einfache Regime-Klassifizierung
        let current_state = if local_vola > tick_std * 2.0 {
            "Expansive"
        } else if local_vola < tick_std * 0.5 {
            "Fragmented" 
        } else {
            "Oscillatory"
        };

        if let Some(prev) = previous_state {
            if prev != current_state { // Nur echte Übergänge zählen
                let key = format!("{}_to_{}", prev, current_state);
                *transitions.entry(key).or_insert(0) += 1;
                *state_counts.entry(prev).or_insert(0) += 1;
            }
        }
        previous_state = Some(current_state);
    }

    let mut transition_matrix = HashMap::new();
    for (key, count) in transitions {
        let parts: Vec<&str> = key.split("_to_").collect();
        if parts.len() == 2 {
            let from_state = parts[0];
            let from_count = *state_counts.get(from_state).unwrap_or(&1);
            let prob = count as f64 / from_count as f64;
            transition_matrix.insert(key, prob);
        }
    }

    (stationary_score, mean_reversion_pressure, entropy_z, vola_relative_norm, transition_matrix)
}
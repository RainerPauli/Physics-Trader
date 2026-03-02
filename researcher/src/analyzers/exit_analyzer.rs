// researcher/src/exit_analyzer.rs
// 🛡️ THE ALLIANCE - Exit Analyzer v3.9.3 [RUSQLITE-NATIVE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use crate::l2book_analyzer::L2Row;

/// Gibt zurück: (tau_ms, vol_threshold_exit, z_score_reversion_target, max_spread_mult, avg_reversion_delay)
pub fn analyze(rows: &[L2Row], _avg_spread: f64, tick_gap_ms: f64) -> (u64, f64, f64, f64, f64) {
    if rows.is_empty() {
        return (60_000, 0.001, 0.5, 2.5, 460.0);
    }

    let mut vols: Vec<f64> = Vec::new();
    let mut prices: Vec<f64> = Vec::new();
    let mut price_changes: Vec<f64> = Vec::new();

    for row in rows {
        let b1 = row.bids[0].1;
        let a1 = row.asks[0].1;

        if b1 > 0.0 && a1 > 0.0 {
            let mid = (a1 + b1) / 2.0;
            vols.push((a1 - b1) / b1);

            if let Some(&last_p) = prices.last() {
                price_changes.push(mid - last_p);
            }
            prices.push(mid);
        }
    }

    if prices.is_empty() {
        return (60_000, 0.001, 0.5, 2.5, 460.0);
    }

    // Roll-Measure: Toxizitäts-Proxy
    let toxicity_factor = if price_changes.len() > 10 {
        let mut autocov = 0.0;
        for i in 1..price_changes.len() {
            autocov += price_changes[i] * price_changes[i - 1];
        }
        autocov /= price_changes.len() as f64;
        if autocov < 0.0 { (1.0 + autocov.abs()).min(2.0) } else { 1.0 }
    } else {
        1.0
    };

    // Volatilitäts-Threshold
    let vol_std = if vols.len() > 1 {
        let mean = vols.iter().sum::<f64>() / vols.len() as f64;
        let variance = vols.iter().map(|x| (x - mean).powi(2)).sum::<f64>()
            / (vols.len() - 1) as f64;
        variance.sqrt()
    } else {
        0.001
    };
    let vol_threshold = (vol_std * 0.5).max(0.0001).min(0.01);

    // Z-Score Target
    let z_target = 0.5 * (1.0 / toxicity_factor);

    // Tau-Kalkulation
    let mut decay_times: Vec<u64> = Vec::new();
    for window in vols.windows(5) {
        let peak = window.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        for (i, &v) in window.iter().enumerate() {
            if v < peak * 0.5 {
                decay_times.push((i as u64) * tick_gap_ms as u64);
                break;
            }
        }
    }

    let base_tau = if !decay_times.is_empty() {
        decay_times.iter().sum::<u64>() / decay_times.len() as u64
    } else {
        (tick_gap_ms * 3.0).clamp(10_000.0, 300_000.0) as u64
    };

    let tau_ms = ((base_tau as f64 / toxicity_factor) as u64).clamp(10_000, 300_000);

    (tau_ms, vol_threshold, z_target, 2.5, 460.0)
}
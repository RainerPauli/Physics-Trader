// researcher/src/quantum_heatmap.rs
// 🛡️ THE ALLIANCE - Quantum Heatmap v3.6.0 [RUSQLITE-NATIVE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use crate::l2book_analyzer::L2Row;

/// Gibt zurück: (usd_to_quantum_impact, whale_execution_style, normalized_impact)
pub fn analyze(rows: &[L2Row]) -> (f64, f64, f64) {
    if rows.len() < 2 {
        return (0.0, 0.0, 0.0);
    }

    let mut impact_bid_usd = 0.0;
    let mut impact_ask_usd = 0.0;
    let mut sweep_indicators: Vec<f64> = Vec::new();

    for idx in 1..rows.len() {
        let row = &rows[idx];
        let prev = &rows[idx - 1];

        let dt = (row.timestamp - prev.timestamp).abs() as f64 / 1000.0;
        if dt < 0.01 {
            continue;
        }

        // Impact-Berechnung für 0.09% Bewegung
        for i in 0..5_usize {
            let b_px = row.bids[i].1;
            let b_sz = row.bids[i].0;
            let a_px = row.asks[i].1;
            let a_sz = row.asks[i].0;

            if b_px > 0.0 && a_px > 0.0 {
                let mid = (b_px + a_px) / 2.0;
                let threshold = mid * 0.0009;

                if b_sz * b_px >= threshold {
                    impact_bid_usd += b_sz * b_px;
                }
                if a_sz * a_px >= threshold {
                    impact_ask_usd += a_sz * a_px;
                }
            }
        }

        // Sweep-Indicator
        let b1_sz_curr = row.bids[0].0;
        let b1_sz_prev = prev.bids[0].0;
        let a1_sz_curr = row.asks[0].0;
        let a1_sz_prev = prev.asks[0].0;

        let denom = b1_sz_prev + a1_sz_prev + 1e-10;
        let sweep_score = ((b1_sz_prev - b1_sz_curr).abs() + (a1_sz_prev - a1_sz_curr).abs())
            / denom;
        sweep_indicators.push(sweep_score);
    }

    let avg_impact = (impact_bid_usd + impact_ask_usd) / 2.0;
    let avg_sweep = if !sweep_indicators.is_empty() {
        sweep_indicators.iter().sum::<f64>() / sweep_indicators.len() as f64
    } else {
        0.0
    };

    let whale_style = avg_sweep.clamp(0.0, 1.0);
    (avg_impact, whale_style, avg_impact / 10000.0)
}
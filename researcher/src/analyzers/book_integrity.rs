// researcher/src/book_integrity.rs
// 🛡️ THE ALLIANCE - Book Integrity Analyzer v3.8.0 [RUSQLITE-NATIVE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use crate::l2book_analyzer::L2Row;

const LIQUIDITY_THRESHOLD_USD: f64 = 1000.0;

/// Gibt zurück: (effective_depth_limit, ghost_liquidity_ratio, battle_zone_density)
pub fn analyze(rows: &[L2Row]) -> (i32, f64, f64) {
    if rows.is_empty() {
        return (20, 0.01, 10.0);
    }

    let mut depth_limit_samples: Vec<i32> = Vec::new();

    for row in rows.iter().take(50) {
        let mut cumulative_bid_usd = 0.0;
        let mut snap_depth = 20i32;

        for i in 0..20_usize {
            let b_sz = row.bids[i].0;
            let b_px = row.bids[i].1;
            let b_val = b_sz * b_px;

            if b_val > 0.0 {
                cumulative_bid_usd += b_val;
            }
            if cumulative_bid_usd >= LIQUIDITY_THRESHOLD_USD {
                snap_depth = (i + 1) as i32;
                break;
            }
        }
        depth_limit_samples.push(snap_depth);
    }

    let depth_limit = if !depth_limit_samples.is_empty() {
        depth_limit_samples.sort_unstable();
        depth_limit_samples[depth_limit_samples.len() / 2]
    } else {
        20
    };

    let row_count = rows.len().max(1);
    let mut total_bz_volume = 0.0;
    let mut ghost_hits = 0;
    let mut structural_instability = 0.0;

    for (idx, row) in rows.iter().enumerate() {
        let mut row_bid_bz = 0.0;
        let mut row_ask_bz = 0.0;

        for i in 0..5_usize {
            row_bid_bz += row.bids[i].0 * row.bids[i].1;
            row_ask_bz += row.asks[i].0 * row.asks[i].1;
        }
        total_bz_volume += (row_bid_bz + row_ask_bz) / 2.0;

        if idx > 0 {
            let prev = &rows[idx - 1];

            // Ghost-Check: Volumen zieht sich zurück ohne Preisänderung
            if row.bids[0].1 == prev.bids[0].1 && row.bids[0].0 < prev.bids[0].0 * 0.5 {
                ghost_hits += 1;
            }
            if row.asks[0].1 == prev.asks[0].1 && row.asks[0].0 < prev.asks[0].0 * 0.5 {
                ghost_hits += 1;
            }

            // Structural Instability
            let b1_px = row.bids[0].1;
            let b2_px = row.bids[1].1;
            let a1_px = row.asks[0].1;
            let a2_px = row.asks[1].1;

            if b1_px > 0.0 && b2_px > 0.0 && (b1_px - b2_px).abs() / b1_px > 0.001 {
                structural_instability += 1.0;
            }
            if a1_px > 0.0 && a2_px > 0.0 && (a2_px - a1_px).abs() / a1_px > 0.001 {
                structural_instability += 1.0;
            }
        }
    }

    let ghost_ratio = (ghost_hits as f64 / (row_count * 2) as f64).max(0.001);
    let instability_factor = 1.0 - (structural_instability / row_count as f64).min(1.0);
    let effective_bz_density = (total_bz_volume / row_count as f64) * instability_factor;

    (depth_limit, ghost_ratio, effective_bz_density.max(10.0))
}
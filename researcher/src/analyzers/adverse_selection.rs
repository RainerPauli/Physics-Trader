// researcher/src/analyzers/adverse_selection.rs
// 🛡️ THE ALLIANCE - Adverse Selection Analyzer v1.0.0 [MAINNET-DEFENSE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS | THERMODYNAMIC-INTEGRITY
// Purpose: Messung von Micro-Price Lead & Inventory Risk zur Vermeidung von Toxic Flow.

use crate::l2book_analyzer::L2Row;

/// Berechnet (micro_price_lead, inventory_risk_score)
/// micro_price_lead: Wie stark eilt der Micro-Price dem Mid-Price voraus?
/// inventory_risk_score: Risiko, gegen informierte Händler gefillt zu werden.
pub fn analyze(rows: &[L2Row]) -> (f64, f64) {
    if rows.len() < 10 {
        return (0.5, 0.5);
    }

    let mut micro_prices: Vec<f64> = Vec::with_capacity(rows.len());
    let mut mid_prices: Vec<f64> = Vec::with_capacity(rows.len());

    for row in rows {
        let b1_px = row.bids[0].1;
        let b1_sz = row.bids[0].0;
        let a1_px = row.asks[0].1;
        let a1_sz = row.asks[0].0;

        if b1_px > 0.0 && a1_px > 0.0 && (b1_sz + a1_sz) > 0.0 {
            let mid = (b1_px + a1_px) / 2.0;
            // Micro-Price: Gewichteter Preis basierend auf L1-Liquidität
            let micro = (b1_px * a1_sz + a1_px * b1_sz) / (b1_sz + a1_sz);
            
            mid_prices.push(mid);
            micro_prices.push(micro);
        }
    }

    if mid_prices.len() < 2 {
        return (0.5, 0.5);
    }

    // 1. Micro-Price Lead Berechnung (Korrelation der Differenzen)
    // Wir schauen, ob die Änderung des Micro-Price die nächste Änderung des Mid-Price vorhersagt.
    let mut lead_sum = 0.0;
    let mut count = 0;
    for i in 0..mid_prices.len() - 1 {
        let micro_diff = micro_prices[i] - mid_prices[i];
        let mid_next_move = mid_prices[i + 1] - mid_prices[i];
        
        // Wenn Micro-Price signifikant über Mid-Price und nächster Move nach oben -> Lead
        if micro_diff.abs() > 1e-9 {
            if (micro_diff > 0.0 && mid_next_move > 0.0) || (micro_diff < 0.0 && mid_next_move < 0.0) {
                lead_sum += 1.0;
            }
            count += 1;
        }
    }

    let micro_price_lead = if count > 0 {
        (lead_sum / count as f64).clamp(0.0, 1.0)
    } else {
        0.5
    };

    // 2. Inventory Risk Score (Basierend auf Imbalance-Volatilität)
    // Hohes Risiko bedeutet: Die Book-Imbalance schwankt extrem schnell (Flip-Flop Gefahr)
    let mut imbalance_changes = Vec::new();
    for i in 1..rows.len() {
        let imb_prev = calculate_imbalance(&rows[i-1]);
        let imb_curr = calculate_imbalance(&rows[i]);
        imbalance_changes.push((imb_curr - imb_prev).abs());
    }

    let avg_imb_change = imbalance_changes.iter().sum::<f64>() / imbalance_changes.len() as f64;
    let inventory_risk_score = (avg_imb_change * 10.0).clamp(0.0, 1.0);

    (micro_price_lead, inventory_risk_score)
}

fn calculate_imbalance(row: &L2Row) -> f64 {
    let b1_sz = row.bids[0].0;
    let a1_sz = row.asks[0].0;
    if (b1_sz + a1_sz) > 0.0 {
        (b1_sz - a1_sz) / (b1_sz + a1_sz)
    } else {
        0.0
    }
}
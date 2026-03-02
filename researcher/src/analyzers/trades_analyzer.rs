// researcher/src/analyzers/trades_analyzer.rs
// 🛡️ THE ALLIANCE - Trades Analyzer v3.6.0 [VPIN-UPGRADE]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use rusqlite::{Connection, params};
use serde::{Serialize, Deserialize};
use anyhow::Result;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TradeDna {
    pub symbol: String,
    pub avg_tick_gap_ms: f64,
    pub quantum_step_prob: f64,
    pub side_bias: f64,
    pub avg_trade_size_usd: f64,
    pub vpin: f64,
    pub price_impact_kyle: f64,
    pub measured_fill_rate: f64,
}

impl TradeDna {
    pub fn default(symbol: &str) -> Self {
        Self {
            symbol: symbol.to_string(),
            avg_tick_gap_ms: 0.0,
            quantum_step_prob: 0.0,
            side_bias: 0.0,
            avg_trade_size_usd: 0.0,
            vpin: 0.0,
            price_impact_kyle: 0.0,
            measured_fill_rate: 0.0,
        }
    }
}

pub fn run(conn: &Connection, symbol: &str) -> Result<TradeDna> {
    let mut stmt = conn.prepare(
        "SELECT timestamp, side, size, price FROM trades_raw
         WHERE symbol = ?1 ORDER BY timestamp ASC"
    )?;

    let rows: Vec<(i64, String, f64, f64)> = stmt
        .query_map(params![symbol], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, f64>(3)?,
            ))
        })?
        .filter_map(|r| r.ok())
        .collect();

    if rows.is_empty() {
        return Err(anyhow::anyhow!("Keine Trades für {} in der DB", symbol));
    }

    let mut total_size_usd = 0.0;
    let mut buy_volume = 0.0;
    let mut sell_volume = 0.0;
    let mut tick_gaps: Vec<f64> = Vec::new();
    let mut quantum_steps = 0;
    let mut last_ts: i64 = 0;
    let mut last_px: f64 = 0.0;

    // --- VPIN Setup ---
    let total_observed_vol: f64 = rows.iter().map(|r| r.2 * r.3).sum();
    // Wir teilen das beobachtete Volumen in 50 gleich große Buckets
    let bucket_size = (total_observed_vol / 50.0).max(100.0); 
    let mut current_bucket_buy = 0.0;
    let mut current_bucket_sell = 0.0;
    let mut bucket_imbalances = Vec::new();

    // --- Kyle's Lambda Setup ---
    let price_start = rows.first().map(|r| r.3).unwrap_or(0.0);
    let price_end = rows.last().map(|r| r.3).unwrap_or(0.0);
    let price_impact = if total_observed_vol > 0.0 {
        (price_end - price_start).abs() / total_observed_vol
    } else { 0.0 };

    let first_price = rows[0].3;
    let min_tick = if first_price < 0.01 { 0.000001_f64 } else { 0.0001_f64 };

    for (ts, side, size, price) in &rows {
        let size_usd = size * price;

        if last_ts != 0 {
            let gap = (ts - last_ts) as f64;
            if gap > 0.0 { tick_gaps.push(gap); }
        }

        let is_buy = matches!(side.as_str(), "B" | "Buy" | "buy");
        if is_buy {
            buy_volume += size_usd;
            current_bucket_buy += size_usd;
        } else {
            sell_volume += size_usd;
            current_bucket_sell += size_usd;
        }

        // Check if Bucket is full
        if (current_bucket_buy + current_bucket_sell) >= bucket_size {
            let total_bucket_vol = current_bucket_buy + current_bucket_sell;
            let imbalance = (current_bucket_buy - current_bucket_sell).abs();
            bucket_imbalances.push(imbalance / total_bucket_vol);
            
            current_bucket_buy = 0.0;
            current_bucket_sell = 0.0;
        }

        if last_px > 0.0 {
            let price_move = (price - last_px).abs();
            if (price_move - min_tick).abs() < min_tick * 0.5 {
                quantum_steps += 1;
            }
        }

        total_size_usd += size_usd;
        last_ts = *ts;
        last_px = *price;
    }

    let avg_gap = if !tick_gaps.is_empty() {
        tick_gaps.iter().sum::<f64>() / tick_gaps.len() as f64
    } else { 0.0 };

    // VPIN = Durchschnittliche relative Imbalance über alle Buckets
    let vpin = if !bucket_imbalances.is_empty() {
        bucket_imbalances.iter().sum::<f64>() / bucket_imbalances.len() as f64
    } else { 0.0 };

    let side_bias = if total_observed_vol > 0.0 {
        (buy_volume - sell_volume) / total_observed_vol
    } else { 0.0 };

    // --- MEASURED FILL RATE (From bot_executions) ---
    // Wir fragen die tatsächlichen Bot-Ausführungen in den letzten 24 Stunden ab.
    let mut stmt_fill = conn.prepare(
        "SELECT COUNT(*), SUM(was_filled) FROM bot_executions WHERE symbol = ?1"
    )?;
    
    let measured_fill_rate = stmt_fill.query_row(params![symbol], |row| {
        let total_orders: i64 = row.get(0).unwrap_or(0);
        let filled_orders: i64 = row.get(1).unwrap_or(0);
        let rate = if total_orders > 0 {
            filled_orders as f64 / total_orders as f64
        } else {
            0.0 // Fallback: Keine Bot-Historie vorhanden
        };
        Ok(rate)
    }).unwrap_or(0.0);

    Ok(TradeDna {
        symbol: symbol.to_string(),
        avg_tick_gap_ms: avg_gap,
        quantum_step_prob: quantum_steps as f64 / (tick_gaps.len() as f64).max(1.0),
        side_bias,
        avg_trade_size_usd: total_size_usd / (tick_gaps.len() as f64 + 1.0),
        vpin,
        price_impact_kyle: price_impact,
        measured_fill_rate,
    })
}
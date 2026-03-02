// analyzer/src/ctx_analyzer.rs
// 🛡️ THE ALLIANCE - Context Analyzer v3.1.0 [EXACT-SCHEMA-MATCH]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use rusqlite::{Connection, params};
use serde::{Serialize, Deserialize};
use anyhow::Result;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CtxDna {
    pub symbol: String,
    pub avg_funding_rate: f64,
    pub funding_skew: f64,
    pub oi_velocity: f64,
    pub market_gravity_score: f64,
}

pub fn run(conn: &Connection, symbol: &str) -> Result<CtxDna> {
    // Die Abfrage nutzt exakt die in main.rs definierten Spalten der Tabelle 'context_raw'
    let mut stmt = conn.prepare(
        "SELECT funding, open_interest, timestamp FROM context_raw 
         WHERE symbol = ? ORDER BY timestamp ASC LIMIT 100"
    )?;

    let rows: Vec<(f64, f64, i64)> = stmt
        .query_map(params![symbol], |row| {
            Ok((
                row.get::<_, f64>(0)?, // funding
                row.get::<_, f64>(1)?, // open_interest
                row.get::<_, i64>(2)?, // timestamp
            ))
        })?
        .filter_map(|r| r.ok())
        .collect();

    // Ohne ausreichende Historie (mindestens 2 Datenpunkte) ist keine Velocity-Berechnung möglich
    if rows.len() < 2 {
        return Ok(CtxDna {
            symbol: symbol.to_string(),
            avg_funding_rate: 0.0,
            funding_skew: 0.0,
            oi_velocity: 0.0,
            market_gravity_score: 1.0,
        });
    }

    let funding_rates: Vec<f64> = rows.iter().map(|(f, _, _)| *f).collect();
    let oi_values: Vec<f64> = rows.iter().map(|(_, o, _)| *o).collect();
    let timestamps: Vec<i64> = rows.iter().map(|(_, _, t)| *t).collect();

    // Berechnung der durchschnittlichen Funding Rate über den Zeitraum
    let avg_funding_rate = funding_rates.iter().sum::<f64>() / funding_rates.len() as f64;

    // Funding Skew: Relative Abweichung der letzten Rate vom Durchschnitt
    let latest_funding = *funding_rates.last().unwrap_or(&0.0);
    let funding_skew = if avg_funding_rate.abs() > 1e-10 {
        (latest_funding - avg_funding_rate) / avg_funding_rate.abs()
    } else {
        0.0
    };

    // Berechnung der normalisierten OI-Velocity (prozentuale Änderung pro Sekunde)
    let oi_velocity = {
        let oi_delta = oi_values.last().unwrap_or(&0.0) - oi_values.first().unwrap_or(&0.0);
        let oi_mean = oi_values.iter().sum::<f64>() / oi_values.len() as f64;
        let time_delta = (timestamps.last().unwrap_or(&0) - timestamps.first().unwrap_or(&0)) as f64 / 1000.0;

        if time_delta > 0.0 && oi_mean.abs() > 1e-10 {
            // Clamp verhindert extreme Ausreißer in der Signalgebung
            ((oi_delta / oi_mean) / time_delta).clamp(-10.0, 10.0)
        } else {
            0.0
        }
    };

    // Market Gravity Score: 1.0 bedeutet maximale Stabilität (geringe Standardabweichung des OI)
    let oi_mean = oi_values.iter().sum::<f64>() / oi_values.len() as f64;
    let market_gravity_score = if oi_values.len() > 1 && oi_mean > 0.0 {
        let variance = oi_values
            .iter()
            .map(|x| (x - oi_mean).powi(2))
            .sum::<f64>()
            / (oi_values.len() - 1) as f64;
        let std_dev = variance.sqrt();
        (1.0 - (std_dev / oi_mean).min(1.0)).clamp(0.0, 1.0)
    } else {
        1.0
    };

    Ok(CtxDna {
        symbol: symbol.to_string(),
        avg_funding_rate,
        funding_skew,
        oi_velocity,
        market_gravity_score,
    })
}
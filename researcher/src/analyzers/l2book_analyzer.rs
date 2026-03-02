// researcher/src/analyzers/l2book_analyzer.rs
// 🛡️ THE ALLIANCE - L2Book Analyzer v5.7.1 [COMPILER-READY]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS
// Mapping: timestamp(0), symbol(1), analysis(2-6), bids(7-46), asks(47-86)

use rusqlite::{Connection, params};
use serde::{Serialize, Deserialize};
use anyhow::{Result, bail};
use super::ctx_analyzer::CtxDna;
use super::regime_analyzer;
use super::book_integrity;
use super::quantum_heatmap;
use super::exit_analyzer;
use super::jump_detector;   
use super::adverse_selection;

#[derive(Debug, Clone)]
pub struct L2Row {
    pub timestamp: i64,
    pub bids: [(f64, f64); 20],  // (size, price)
    pub asks: [(f64, f64); 20],  // (size, price)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct L2Dna {
    pub symbol: String,
    pub regime_indicators: RegimeIndicators,
    pub execution_profile: ExecutionProfile,
    pub micro_dna: MicroDna,
    pub mlofi_current: f64,
    pub micro_price_lead: f64, 
    pub transition_matrix: std::collections::HashMap<String, f64>,
}

impl L2Dna {
    pub fn default(symbol: &str, trade_prob: f64, tick_gap: f64) -> Self {
        Self {
            symbol: symbol.to_string(),
            regime_indicators: RegimeIndicators {
                stationary_score: 0.5,
                mean_reversion_pressure: 0.0,
                entropy_z: 1.0,
                vola_relative: 0.01,
                funding_skew: 0.0,
                oi_velocity: 0.0,
            },
            execution_profile: ExecutionProfile {
                whale_execution_style: 0.0,
                tau_decay_ms: 1000,
                vol_threshold_exit: 0.7,
                z_score_reversion_target: 0.6,
                max_spread_mult: 2.0,
            },
            micro_dna: MicroDna {
                quantum_step_prob: trade_prob,
                avg_tick_gap_ms: tick_gap,
                market_gravity_score: 1.0,
                battle_zone_density_l1_20: 0.0,
                usd_to_quantum_impact: 0.0,
                effective_depth_limit: 1,
                ghost_liquidity_ratio: 0.0,
                tau_decay_ms: 1000.0,
                jump_intensity: 0.0,
                inventory_risk_score: 0.0,
            },
            mlofi_current: 0.0,
            micro_price_lead: 0.0,
            transition_matrix: std::collections::HashMap::new(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RegimeIndicators {
    pub stationary_score: f64,
    pub mean_reversion_pressure: f64,
    pub entropy_z: f64,
    pub vola_relative: f64,
    pub funding_skew: f64,
    pub oi_velocity: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ExecutionProfile {
    pub whale_execution_style: f64,
    pub tau_decay_ms: u64,
    pub vol_threshold_exit: f64,
    pub z_score_reversion_target: f64,
    pub max_spread_mult: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MicroDna {
    pub quantum_step_prob: f64,
    pub avg_tick_gap_ms: f64,
    pub market_gravity_score: f64,
    pub battle_zone_density_l1_20: f64,
    pub usd_to_quantum_impact: f64,
    pub effective_depth_limit: i32,
    pub ghost_liquidity_ratio: f64,
    pub tau_decay_ms: f64,
    pub jump_intensity: f64,      
    pub inventory_risk_score: f64, 
}

pub fn run(
    conn: &Connection,
    symbol: &str,
    ctx: Option<&CtxDna>,
    trade_prob: f64,
    tick_gap: f64,
) -> Result<L2Dna> {
    let dynamic_limit = (10_000_000.0 / tick_gap.max(100.0)).clamp(200.0, 2000.0) as i64;

    let mut stmt = conn.prepare(&format!(
        "SELECT timestamp,
                b1_px,b1_sz,b2_px,b2_sz,b3_px,b3_sz,b4_px,b4_sz,b5_px,b5_sz,
                b6_px,b6_sz,b7_px,b7_sz,b8_px,b8_sz,b9_px,b9_sz,b10_px,b10_sz,
                b11_px,b11_sz,b12_px,b12_sz,b13_px,b13_sz,b14_px,b14_sz,b15_px,b15_sz,
                b16_px,b16_sz,b17_px,b17_sz,b18_px,b18_sz,b19_px,b19_sz,b20_px,b20_sz,
                a1_px,a1_sz,a2_px,a2_sz,a3_px,a3_sz,a4_px,a4_sz,a5_px,a5_sz,
                a6_px,a6_sz,a7_px,a7_sz,a8_px,a8_sz,a9_px,a9_sz,a10_px,a10_sz,
                a11_px,a11_sz,a12_px,a12_sz,a13_px,a13_sz,a14_px,a14_sz,a15_px,a15_sz,
                a16_px,a16_sz,a17_px,a17_sz,a18_px,a18_sz,a19_px,a19_sz,a20_px,a20_sz
         FROM l2_book_deep
         WHERE symbol = ?1 AND b1_px IS NOT NULL AND is_heartbeat = 0
         ORDER BY timestamp DESC LIMIT {}",
        dynamic_limit
    ))?;

    let rows: Vec<L2Row> = stmt
        .query_map(params![symbol], |row| {
            let ts: i64 = row.get(0)?;
            let mut bids = [(0.0, 0.0); 20];
            let mut asks = [(0.0, 0.0); 20];

            for i in 0..20 {
                let b_base = 1 + i * 2;
                let a_base = 41 + i * 2;
                bids[i] = (row.get::<_, f64>(b_base + 1)?, row.get::<_, f64>(b_base)?);
                asks[i] = (row.get::<_, f64>(a_base + 1)?, row.get::<_, f64>(a_base)?);
            }
            Ok(L2Row { timestamp: ts, bids, asks })
        })?
        .filter_map(|r| r.ok())
        .collect();

    if rows.is_empty() {
        bail!("Keine validen L2-Daten für {}", symbol);
    }

    // --- MLOFI Calculation ---
    let latest = &rows[0];
    let mut mlofi_sum = 0.0;
    let mut weight_sum = 0.0;
    
    for i in 0..20 {
        let weight = 1.0 / (i + 1) as f64;
        let b_sz = latest.bids[i].0;
        let a_sz = latest.asks[i].0;
        
        if (b_sz + a_sz) > 0.0 {
            mlofi_sum += ((b_sz - a_sz) / (b_sz + a_sz)) * weight;
            weight_sum += weight;
        }
    }
    let mlofi_current = if weight_sum > 0.0 { mlofi_sum / weight_sum } else { 0.0 };

    let avg_spread = rows.iter().filter_map(|r| {
        let b = r.bids[0].1;
        let a = r.asks[0].1;
        if b > 0.0 && a > 0.0 { Some(a - b) } else { None }
    }).sum::<f64>() / rows.len().max(1) as f64;

    // Sub-Analyzer Aufrufe mit Tupel-Destrukturierung
    let (stat, mr_press, ent_z, vol_rel, transition_matrix) = regime_analyzer::analyze(&rows);
    let (depth_limit, ghost_ratio, bz_density) = book_integrity::analyze(&rows);
    let (quantum_impact, whale_style, _) = quantum_heatmap::analyze(&rows);
    let (tau, vol_exit, z_target, spread_m, _) = exit_analyzer::analyze(&rows, avg_spread, tick_gap);
    
    // 🛡️ Korrekturen für Jump Detector & Adverse Selection (Tupel-Handling)
    let (jump_intensity, _avg_jump) = jump_detector::detect_jumps(&rows);
    let (micro_lead, inventory_risk) = adverse_selection::analyze(&rows);

    Ok(L2Dna {
        symbol: symbol.to_string(),
        regime_indicators: RegimeIndicators {
            stationary_score: stat,
            mean_reversion_pressure: mr_press,
            entropy_z: ent_z.max(0.05),
            vola_relative: vol_rel.max(0.01),
            funding_skew: ctx.map(|c| c.funding_skew).unwrap_or(0.0),
            oi_velocity: ctx.map(|c| c.oi_velocity).unwrap_or(0.0),
        },
        execution_profile: ExecutionProfile {
            whale_execution_style: whale_style,
            tau_decay_ms: tau,
            vol_threshold_exit: vol_exit,
            z_score_reversion_target: z_target,
            max_spread_mult: spread_m,
        },
        micro_dna: MicroDna {
            quantum_step_prob: trade_prob,
            avg_tick_gap_ms: tick_gap,
            market_gravity_score: ctx.map(|c| c.market_gravity_score).unwrap_or(1.0),
            battle_zone_density_l1_20: bz_density,
            usd_to_quantum_impact: quantum_impact,
            effective_depth_limit: depth_limit as i32,
            ghost_liquidity_ratio: ghost_ratio,
            tau_decay_ms: tau as f64,
            jump_intensity,
            inventory_risk_score: inventory_risk,
        },
        mlofi_current,
        micro_price_lead: micro_lead,
        transition_matrix,
    })
}
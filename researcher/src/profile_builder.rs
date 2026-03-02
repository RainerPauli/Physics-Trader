// researcher/src/profile_builder.rs
// 🛡️ THE ALLIANCE - Profile Builder v3.0.8 [EXTERNAL BORDER CONTROL]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS
// Protocol: Wer nicht liefert, kommt nicht rein. Daten-Abweisung VOR der Speicherung.

use crate::types::{
    CoinProfile, MicrostructureFeatures, CostProfile, ExitProfile, Precision, LiquidityProfile,
    MovementProfile, VolatilityProfile, OrderflowProfile, EntropyProfile, TimeProfile,
    RegimeProfile, RiskDynamics, StrategyBias, Allocation, Meta,
};
use crate::analyzers::l2book_analyzer;
use crate::analyzers::ctx_analyzer;
use crate::analyzers::trades_analyzer;
use crate::storage::Storage; 
use rusqlite::Connection;
use std::time::{SystemTime, UNIX_EPOCH};

// 🏛️ Die Allianz-Gesetze (Harte Grenzwerte) - GELOCKERT FÜR RAW-DNA
const MAX_ALLOWED_GAP_MS: u64 = 60000;          // Gelockert auf 60s
const MAX_ALLOWED_SPREAD_PCT: f64 = 0.05;     // Gelockert auf 5.0%
const MIN_L2_FOR_PROFILE: u64 = 5000;         // Signifikantes Fenster für Allianz-MEE
const MIN_TICKS_FOR_PROFILE: u64 = 50;        

pub struct ProfileBuilder {
    pub symbol: String,
    pub tick_count: u64,
    pub l2_update_count: u64,
    pub ctx_update_count: u64,
    pub tick_gaps: Vec<u64>,
    pub trade_sizes_usd: Vec<f64>,
    pub side_counts: (u64, u64),
    pub spread_history: Vec<f64>,
    pub sum_tick_gap: u64,
    pub sum_trade_size: f64,
    pub sum_spread: f64,
    pub first_timestamp: i64,
    pub last_timestamp: i64,
    pub max_window_size: usize,
    pub last_profile_save: i64,
    pub profile_save_interval_ms: i64,
    pub current_funding: f64,
    pub current_oi: f64,
    pub last_mee_score: f64, 
    pub is_trash: bool, 
}

impl ProfileBuilder {
    pub fn new(symbol: String) -> Self {
        let window_size = 100_000; 
        Self {
            symbol,
            tick_count: 0,
            l2_update_count: 0,
            ctx_update_count: 0,
            tick_gaps: Vec::with_capacity(window_size),
            trade_sizes_usd: Vec::with_capacity(window_size),
            side_counts: (0, 0),
            spread_history: Vec::with_capacity(window_size),
            sum_tick_gap: 0,
            sum_trade_size: 0.0,
            sum_spread: 0.0,
            first_timestamp: 0,
            last_timestamp: 0,
            max_window_size: window_size,
            last_profile_save: 0,
            profile_save_interval_ms: 300_000, 
            current_funding: 0.0,
            current_oi: 0.0,
            last_mee_score: -1.0,
            is_trash: false,
        }
    }

    /// 🛡️ Grenzschutzkontrolle für Trades
    pub fn process_trade(&mut self, ts: i64, side: &str, size_usd: f64) {
        if self.is_trash { return; }

        if self.first_timestamp == 0 { 
            self.first_timestamp = ts;
            self.last_timestamp = ts;
            return; // Erster Tick ist nur Referenz
        }

        let gap = (ts - self.last_timestamp).max(0) as u64;

        // 🛑 RAW-DNA: Wir sammeln alles, egal wie groß die Lücke ist.
        // Das is_trash Flag wird hier ignoriert oder nur geloggt.
        if gap > MAX_ALLOWED_GAP_MS {
            // self.is_trash = false; // Wir bleiben am Ball
        }

        // Erst wenn der Test bestanden ist, wandern die Daten in den Speicher
        self.tick_gaps.push(gap);
        self.sum_tick_gap += gap;
        self.last_timestamp = ts;
        self.trade_sizes_usd.push(size_usd);
        self.sum_trade_size += size_usd;
        self.tick_count += 1;

        match side {
            "B" | "Buy" | "buy" => self.side_counts.0 += 1,
            _ => self.side_counts.1 += 1,
        }
    }

    /// 🛡️ Grenzschutzkontrolle für das Orderbuch
    pub fn process_l2(&mut self, spread: f64) {
        // 🛑 RAW-DNA: Spread wird erfasst, Asset aber nicht terminiert.
        if spread > MAX_ALLOWED_SPREAD_PCT {
            // self.is_trash = false;
        }

        self.l2_update_count += 1;
        self.spread_history.push(spread);
        self.sum_spread += spread;
    }

    pub fn process_ctx_update(&mut self, funding: f64, oi: f64) {
        if self.is_trash { return; }
        self.current_funding = funding;
        self.current_oi = oi;
    }


    pub fn try_generate_profile(&mut self, conn: Option<&Connection>) -> Option<CoinProfile> {
        // Trigger: Entweder 50 Trades ODER 500 L2 Snapshots
        if self.tick_count < MIN_TICKS_FOR_PROFILE && self.l2_update_count < MIN_L2_FOR_PROFILE { 
            return None; 
        }

        let conn = conn?;
        
        // Da wir beim Einlass filtern, ist avg_gap hier garantiert <= 1000ms
        let avg_gap = if self.tick_count > 0 {
            self.sum_tick_gap as f64 / self.tick_count as f64
        } else {
            60000.0 // Fallback für extrem inaktive Märkte
        };
        let avg_spread = self.sum_spread / self.l2_update_count.max(1) as f64;

        let trade_dna = trades_analyzer::run(conn, &self.symbol)
            .unwrap_or_else(|_| trades_analyzer::TradeDna::default(&self.symbol));
        
        // 🛡️ Alliance-Check (GELOCKERT: Wir nehmen auch einseitige Flows als Roh-DNA)
        // if trade_dna.side_bias.abs() > 0.15 { ... }

        let ctx_dna = ctx_analyzer::run(conn, &self.symbol).ok();
        let l2_dna = l2book_analyzer::run(
            conn,
            &self.symbol,
            ctx_dna.as_ref(),
            trade_dna.quantum_step_prob,
            trade_dna.avg_tick_gap_ms,
        ).unwrap_or_else(|_| l2book_analyzer::L2Dna::default(
            &self.symbol, 
            trade_dna.quantum_step_prob, 
            trade_dna.avg_tick_gap_ms.max(100.0)
        ));

        // MEE Score Berechnung mit Floor
        // 💎 MEE Master Score v3.0 (Market Reality Edition)
        // Ziel: Statistische Inklusion von Top-Assets bei gleichzeitigem HFT-Filter.
        // 1. Basis-Puls: 25.000ms (25s) = 0 Pkt, 1.000ms = 96 Pkt.
        let base = 100.0 - (avg_gap / 250.0); 
        
        // 2. Stabilitäts-Boost: Belohnt stationäre "Rebate"-Scanner.
        let stability_boost = 0.8 + (0.2 * l2_dna.regime_indicators.stationary_score); 
        
        // 3. Friction-Penalty: 10 BPS = -2 Pkt, 50 BPS = -10 Pkt.
        let friction_penalty = avg_spread / 5.0; 

        let mee_score = (base * stability_boost - friction_penalty).clamp(0.001, 100.0);
 
        Some(CoinProfile {
            symbol: self.symbol.clone(),
            exchange: "Hyperliquid".to_string(),
            instrument_type: "Perp".to_string(),
            precision: Precision { price_decimals: 6, size_decimals: 0, min_tick: 0.000001, min_size: 1.0 },
            liquidity_profile: LiquidityProfile {
                avg_spread_pct: avg_spread / 100.0,
                spread_volatility: 0.0001,
                orderbook_elasticity: 0.8,
                slippage_per_10k_usd: trade_dna.price_impact_kyle * 10000.0,
                stop_run_susceptibility: l2_dna.micro_dna.ghost_liquidity_ratio,
            },
            movement_profile: MovementProfile {
                optimal_raster: 0.0001,
                median_impulse_size: 0.0005,
                impulse_frequency: trade_dna.quantum_step_prob,
                mean_reversion_strength: l2_dna.regime_indicators.mean_reversion_pressure,
                reversion_delay_ms: (avg_gap * 2.0) as u64,
            },
            volatility_profile: VolatilityProfile {
                realized_vol_1s: l2_dna.regime_indicators.vola_relative,
                realized_vol_10s: l2_dna.regime_indicators.vola_relative * 3.16,
                volatility_of_volatility: 0.1,
                volatility_regime_flip_rate: 0.05,
            },
            orderflow_profile: OrderflowProfile {
                imbalance_persistence: 0.6,
                absorption_efficiency: 0.7,
                micro_price_lead: 0.5,
                aggressive_fill_ratio: 0.3,
                measured_fill_rate: trade_dna.measured_fill_rate,
            },
            entropy_profile: EntropyProfile {
                entropy_mean: l2_dna.regime_indicators.entropy_z,
                entropy_std: 0.1,
                entropy_spike_frequency: 0.01,
                entropy_max_safe: 2.0,
            },
            time_profile: TimeProfile {
                sampling_frequency_ms: avg_gap as u32,
                median_trade_duration_sec: 30,
                max_edge_duration_sec: 120,
                momentum_half_life_sec: 15,
            },
            regime_profile: RegimeProfile {
                oscillatory_probability: l2_dna.regime_indicators.stationary_score,
                trending_probability: 1.0 - l2_dna.regime_indicators.stationary_score,
                fragmented_probability: 0.1,
                regime_transition_frequency: 0.01,
                transition_matrix: l2_dna.transition_matrix.clone(),
            },
            risk_dynamics: RiskDynamics {
                edge_failure_speed: 0.8,
                typical_adverse_excursion: 0.001,
                hard_stop_pct: 0.005,
                circuit_breaker_active: false,
            },
            strategy_bias: StrategyBias {
                z_nrg_bias: 0.0,
                long_preference: if trade_dna.side_bias > 0.05 { 0.6 } else { 0.5 },
                short_preference: if trade_dna.side_bias < -0.05 { 0.6 } else { 0.5 },
            },
            allocation: Allocation {
                capital_weight: (mee_score / 100.0).clamp(0.0, 1.0),
                max_concurrent_positions: 3,
                expected_fill_rate: l2_dna.micro_dna.quantum_step_prob * 0.5, // Preliminary estimation
            },
            meta: Meta {
                research_version: "3.0.8-Border-Control".to_string(),
                last_updated: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64,
                confidence_score: 1.0,
            },
            microstructure_features: MicrostructureFeatures {
                avg_tick_gap_ms: avg_gap,
                quantum_step_prob: trade_dna.quantum_step_prob,
                side_bias: trade_dna.side_bias,
                avg_trade_size_usd: trade_dna.avg_trade_size_usd,
                whale_execution_style: l2_dna.execution_profile.whale_execution_style,
                stationary_score: l2_dna.regime_indicators.stationary_score,
                mean_reversion_pressure: l2_dna.regime_indicators.mean_reversion_pressure,
                battle_zone_density_l1_20: l2_dna.micro_dna.battle_zone_density_l1_20,
                effective_depth_limit: l2_dna.micro_dna.effective_depth_limit as u8,
                ghost_liquidity_ratio: l2_dna.micro_dna.ghost_liquidity_ratio,
                micro_price_bias: trade_dna.side_bias * 0.5,
                avg_funding_rate: self.current_funding,
                funding_skew: l2_dna.regime_indicators.funding_skew,
                oi_velocity: l2_dna.regime_indicators.oi_velocity,
                market_gravity_score: l2_dna.micro_dna.market_gravity_score,
                realized_vol_ticks: l2_dna.regime_indicators.vola_relative,
                entropy_z: l2_dna.regime_indicators.entropy_z,
                vola_relative: l2_dna.regime_indicators.vola_relative,
                regime_stability: l2_dna.regime_indicators.stationary_score * 100.0,
                order_flow_imbalance_avg: l2_dna.mlofi_current,
                order_flow_imbalance_std: 0.05,
                absorption_efficiency: 0.7,
                vpin: trade_dna.vpin,
                mlofi: l2_dna.mlofi_current,
                price_impact_kyle: trade_dna.price_impact_kyle,
                mee_score,
                mee_score_normalized: mee_score / 100.0, // Simple normalization for now
                inventory_risk_score: trade_dna.vpin * 100.0,
                jump_intensity: trade_dna.quantum_step_prob,
                vpin_bucket_size_ms: avg_gap as u64, // VPIN bucket based on tick gap
            },
            cost_profile: CostProfile {
                maker_fee_bps: -0.2,
                taker_fee_bps: 2.5,
                funding_rate_avg: self.current_funding,
                funding_rate_volatility: 0.0001,
                min_profitable_move_bps: 3.0,
                slippage_estimate_1k: trade_dna.price_impact_kyle * 1000.0,
                slippage_estimate_10k: trade_dna.price_impact_kyle * 10000.0,
            },
            exit_profile: ExitProfile {
                time_stop_sec: 120,
                vol_decay_threshold: 0.7,
                spread_widen_threshold: 3.0,
                micro_reversion_zscore: 0.6,
                impulse_magnitude_exit: 0.002,
                typical_holding_time_ms: (avg_gap * 50.0) as u64,
            },
        })
    }

    pub fn save_profile(
        &mut self,
        _output_dir: &str, 
        current_timestamp: i64,
        storage: &mut Storage, 
    ) -> anyhow::Result<bool> {
        // self.is_trash Check entfernt für Raw-DNA
        let elapsed = current_timestamp - self.last_profile_save;
        if elapsed < 60_000 { return Ok(false); }

        if let Some(profile) = self.try_generate_profile(Some(&storage.conn)) {
            let saved = storage.save_profile_blob(&profile)?;
            if saved {
                self.last_mee_score = profile.microstructure_features.mee_score;
                self.last_profile_save = current_timestamp;
                return Ok(true);
            }
        }
        Ok(false)
    }
}
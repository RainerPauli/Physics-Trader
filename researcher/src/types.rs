// researcher/src/types.rs
// 🛡️ THE ALLIANCE - Deep Genome Types v6.2 [REALISTIC-KYBERNETIK]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS | THERMODYNAMIC-INTEGRITY
// Purpose: Konservative Fillrate-Schätzung & Allianz-Sensorik zur Vermeidung von Over-Optimism.

use serde::{Deserialize, Serialize};
use rust_decimal::Decimal;
use thiserror::Error;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoinProfile {
    pub symbol: String,
    pub exchange: String,
    pub instrument_type: String,
    pub precision: Precision,
    pub liquidity_profile: LiquidityProfile,
    pub movement_profile: MovementProfile,
    pub volatility_profile: VolatilityProfile,
    pub orderflow_profile: OrderflowProfile,
    pub entropy_profile: EntropyProfile,
    pub time_profile: TimeProfile,
    pub regime_profile: RegimeProfile,
    pub risk_dynamics: RiskDynamics,
    pub strategy_bias: StrategyBias,
    pub allocation: Allocation,
    pub meta: Meta,
    pub cost_profile: CostProfile,
    pub exit_profile: ExitProfile,
    pub microstructure_features: MicrostructureFeatures,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Precision {
    pub price_decimals: u32,
    pub size_decimals: u32,
    pub min_tick: f64,
    pub min_size: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidityProfile {
    pub avg_spread_pct: f64,
    pub spread_volatility: f64,
    pub orderbook_elasticity: f64,
    pub slippage_per_10k_usd: f64,
    pub stop_run_susceptibility: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MovementProfile {
    pub optimal_raster: f64,
    pub median_impulse_size: f64,
    pub impulse_frequency: f64,
    pub mean_reversion_strength: f64,
    pub reversion_delay_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolatilityProfile {
    pub realized_vol_1s: f64,
    pub realized_vol_10s: f64,
    pub volatility_of_volatility: f64,
    pub volatility_regime_flip_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderflowProfile {
    pub imbalance_persistence: f64,
    pub absorption_efficiency: f64,
    pub micro_price_lead: f64,
    pub aggressive_fill_ratio: f64,
    pub measured_fill_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntropyProfile {
    pub entropy_mean: f64,
    pub entropy_std: f64,
    pub entropy_spike_frequency: f64,
    pub entropy_max_safe: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeProfile {
    pub sampling_frequency_ms: u32,
    pub median_trade_duration_sec: u64,
    pub max_edge_duration_sec: u64,
    pub momentum_half_life_sec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeProfile {
    pub oscillatory_probability: f64,
    pub trending_probability: f64,
    pub fragmented_probability: f64,
    pub regime_transition_frequency: f64,
    pub transition_matrix: std::collections::HashMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskDynamics {
    pub edge_failure_speed: f64,
    pub typical_adverse_excursion: f64,
    pub hard_stop_pct: f64,
    pub circuit_breaker_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyBias {
    pub z_nrg_bias: f64,
    pub long_preference: f64,
    pub short_preference: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Allocation {
    pub capital_weight: f64,
    pub max_concurrent_positions: u32,
    pub expected_fill_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub research_version: String,
    pub last_updated: i64,
    pub confidence_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostProfile {
    pub maker_fee_bps: f64,
    pub taker_fee_bps: f64,
    pub funding_rate_avg: f64,
    pub funding_rate_volatility: f64,
    pub min_profitable_move_bps: f64,
    pub slippage_estimate_1k: f64,
    pub slippage_estimate_10k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExitProfile {
    pub time_stop_sec: u64,
    pub vol_decay_threshold: f64,
    pub spread_widen_threshold: f64,
    pub micro_reversion_zscore: f64,
    pub impulse_magnitude_exit: f64,
    pub typical_holding_time_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MicrostructureFeatures {
    pub avg_tick_gap_ms: f64,
    pub quantum_step_prob: f64,
    pub side_bias: f64,
    pub avg_trade_size_usd: f64,
    pub whale_execution_style: f64,
    pub stationary_score: f64,
    pub mean_reversion_pressure: f64,
    pub battle_zone_density_l1_20: f64,
    pub effective_depth_limit: u8,
    pub ghost_liquidity_ratio: f64,
    pub micro_price_bias: f64,
    pub avg_funding_rate: f64,
    pub funding_skew: f64,
    pub oi_velocity: f64,
    pub market_gravity_score: f64,
    pub realized_vol_ticks: f64,
    pub entropy_z: f64,
    pub vola_relative: f64,
    pub regime_stability: f64,
    pub order_flow_imbalance_avg: f64,
    pub order_flow_imbalance_std: f64,
    pub absorption_efficiency: f64,
    // --- ALLIANZ SENSORIK v6.2 ---
    pub vpin: f64,
    pub mlofi: f64,
    pub price_impact_kyle: f64,
    pub jump_intensity: f64,       
    pub inventory_risk_score: f64, 
    pub mee_score: f64,
    pub mee_score_normalized: f64,
    pub vpin_bucket_size_ms: u64,
}

impl MicrostructureFeatures {
    /// 🛡️ REALISTISCHE FILLRATE-SCHÄTZUNG (v6.2)
    /// Ersetzt die optimistische Addition durch konservative Multiplikatoren.
    pub fn estimate_post_only_fillrate(&self) -> f64 {
        // Wir starten bei einer theoretischen Basis-Rate von 55% für Post-Only (realistisch imo für langsame Märkte).
        let mut rate = 0.55;

        // 1. STRAFE: Adverse Selection / Toxizität (VPIN)
        // Je höher der VPIN, desto eher wirst du nur gefüllt, wenn du falsch liegst.
        let vpin_impact = (1.0 - self.vpin).clamp(0.1, 1.0);
        rate *= vpin_impact;

        // 2. STRAFE: MLOFI (Gerichteter Flow)
        // Ein hoher MLOFI-Absolutwert bedeutet, der Preis rennt weg oder drückt durch dich durch.
        let flow_penalty = (1.0 - self.mlofi.abs() * 0.5).clamp(0.5, 1.0);
        rate *= flow_penalty;

        // 3. STRAFE: Ghost Liquidity
        // Wenn das Buch nicht echt ist, verschwindet die Liquidität, wenn wir kommen.
        let integrity_penalty = (1.0 - self.ghost_liquidity_ratio).clamp(0.2, 1.0);
        rate *= integrity_penalty;

        // 4. BONUS: Dichte in der Battle-Zone (L1-20)
        // Viel echte Liquidität um uns herum erhöht die Chance auf passive Fills.
        let density_bonus = 1.0 + (self.battle_zone_density_l1_20 * 0.2);
        rate *= density_bonus;

        // 5. STRAFE: Latenz / Tick-Gap
        // Bei extrem langsamen Märkten (> 5000ms Gap) sinkt die Relevanz unseres Limits drastisch.
        // Das Asset ist langsam, aber aktiv. Unter 5000ms ist der Flow verlässlich genug.
        if self.avg_tick_gap_ms > 5000.0 {
            rate *= 0.7;
        }

        // Ergebnis clampen: Zwischen 1% und 65% (85% ist im HFT-Bereich eine Illusion).
        rate.clamp(0.01, 0.65)
    }

    pub fn calculate_mee_score(&self) -> f64 {
        let fill_prob = self.estimate_post_only_fillrate();
        
        // Stress-Level bestimmt, wie viel Angst wir haben (VPIN + Inventory Risk)
        let stress = (self.vpin + self.inventory_risk_score).min(1.5) / 1.5;
        let w_safety = 0.4 + (0.4 * stress);
        let w_efficiency = (1.0 - w_safety).max(0.1);

        // Sicherheits-Komponente
        let safety_comp = (1.0 - self.vpin).max(0.0) * 100.0;
        
        // Effizienz-Komponente (Mean Reversion & Stationarität)
        let efficiency_comp = (self.stationary_score * 0.7 + self.mean_reversion_pressure * 0.3) * 100.0;

        let mut score = (safety_comp * w_safety) + (efficiency_comp * w_efficiency);

        // Kybernetische Korrektur: Fill-Wahrscheinlichkeit skaliert den Score massiv.
        // Ein Asset mit 5% Fillrate wird niemals ein Elite-Asset.
        score *= 0.2 + 0.8 * fill_prob;

        // Malus für Jumps und Rauschen
        if self.jump_intensity > 0.05 { score -= 20.0; }
        score -= self.vola_relative * 10.0;

        score.clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L2Level {
    pub price: Decimal,
    pub size: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L2Snapshot {
    pub symbol: String,
    pub timestamp: u64,
    pub bids: Vec<L2Level>,
    pub asks: Vec<L2Level>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeEvent {
    pub symbol: String,
    pub timestamp: u64,
    pub side: TradeSide,
    pub price: Decimal,
    pub size: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TradeSide { Buy, Sell }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextEvent {
    pub symbol: String,
    pub timestamp: u64,
    pub oracle_px: Decimal,
    pub funding_rate: Decimal,
    pub open_interest: Decimal,
    pub day_base_vlm: Decimal,
}

#[derive(Debug, Error)]
pub enum DataError {
    #[error("Database error: {0}")] Database(String),
    #[error("Physics violation: {0}")] Physics(String),
    #[error("Timestamp error: {0}")] Timestamp(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ObservationWindow {
    Quantum, 
    MicroRegime,
    MacroRegime,
}

impl ObservationWindow {
    pub fn to_duration(&self) -> Duration {
        match self {
            ObservationWindow::Quantum => Duration::from_millis(500),
            ObservationWindow::MicroRegime => Duration::from_secs(60),
            ObservationWindow::MacroRegime => Duration::from_secs(3600),
        }
    }
}
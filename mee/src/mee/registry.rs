/// Formula Registry – v3.13 Deep Physics [ULTIMATE-HARDENING + PROFIT-MAX]
/// Fokus: Extreme-Only, Divergence-Protection & Gate-Variance (Negative Selection)
/// Autor: Allianz (Rainer & Gemini)

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() { return 0.0; }
    xs.iter().sum::<f64>() / xs.len() as f64
}

fn std_dev(xs: &[f64]) -> f64 {
    if xs.len() < 2 { return 0.0; }
    let m = mean(xs);
    (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / xs.len() as f64).sqrt()
}

fn autocorr_lag1(xs: &[f64]) -> f64 {
    let n = xs.len();
    if n < 3 { return 0.0; }
    let m   = mean(xs);
    let cov: f64 = xs[..n - 1].iter().zip(xs[1..].iter())
        .map(|(a, b)| (a - m) * (b - m))
        .sum::<f64>() / (n - 1) as f64;
    let var: f64 = xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n as f64;
    if var < 1e-12 { 0.0 } else { (cov / var).clamp(-1.0, 1.0) }
}

// ══ REGIME ══════════════════════════════════════════════════════════════════

pub fn stationary_score(prices: &[f64]) -> f64 {
    1.0 - autocorr_lag1(prices).abs()
}

pub fn mean_reversion_pressure(prices: &[f64]) -> f64 {
    if prices.is_empty() { return 0.0; }
    let m    = mean(prices);
    let last = *prices.last().unwrap();
    let sd   = std_dev(prices);
    if sd < 1e-12 { 0.0 } else { (m - last) / sd }
}

pub fn entropy_z(prices: &[f64]) -> f64 {
    let n = prices.len();
    if n < 4 { return 0.0; }
    let changes: Vec<f64> = prices.windows(2).map(|w| w[1] - w[0]).collect();
    let pos = changes.iter().filter(|&&d| d > 0.0).count();
    let p   = pos as f64 / changes.len() as f64;
    let q   = 1.0 - p;
    let ent = if p > 0.0 && q > 0.0 { -(p * p.ln() + q * q.ln()) } else { 0.0 };
    ent / std::f64::consts::LN_2
}

pub fn fakeout_risk(prices: &[f64], window: usize) -> f64 {
    if prices.len() < window * 2 { return 0.0; }
    let local_volas: Vec<f64> = prices.windows(window).map(|w| std_dev(w)).collect();
    let vov       = std_dev(&local_volas);
    let mean_vola = mean(&local_volas);
    if mean_vola < 1e-12 { 0.0 } else { (vov / mean_vola).clamp(0.0, 10.0) }
}

pub fn spread_efficiency(ask: &[f64], bid: &[f64]) -> f64 {
    if ask.is_empty() || ask.len() != bid.len() { return 0.0; }
    let spreads: Vec<f64> = ask.iter().zip(bid.iter())
        .filter(|(&a, &b)| a > 0.0 && b > 0.0)
        .map(|(&a, &b)| (a - b) / b)
        .collect();
    if spreads.is_empty() { 0.0 } else { mean(&spreads) }
}

pub fn step_integrity(prices: &[f64]) -> f64 {
    let n = prices.len();
    if n < 3 { return 0.0; }
    let changes: Vec<f64> = prices.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let median_change = {
        let mut sorted = changes.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sorted[sorted.len() / 2]
    };
    if median_change < 1e-12 { return 0.0; }
    let clean = changes.iter()
        .filter(|&&c| (c / median_change - (c / median_change).round()).abs() < 0.15)
        .count();
    clean as f64 / changes.len() as f64
}

// ══ SIGNAL ══════════════════════════════════════════════════════════════════

pub fn velocity_1s(prices: &[f64]) -> f64 {
    let n = prices.len();
    if n < 2 { return 0.0; }
    let delta = prices[n - 1] - prices[n - 2];
    let sd    = std_dev(prices);
    if sd < 1e-12 { 0.0 } else { delta / sd }
}

pub fn acceleration_px(prices: &[f64]) -> f64 {
    let n = prices.len();
    if n < 3 { return 0.0; }
    let v1 = prices[n - 1] - prices[n - 2];
    let v0 = prices[n - 2] - prices[n - 3];
    let sd = std_dev(prices);
    if sd < 1e-12 { 0.0 } else { (v1 - v0) / sd }
}

pub fn oi_velocity(open_interest: &[f64]) -> f64 {
    let n = open_interest.len();
    if n < 2 { return 0.0; }
    let delta = open_interest[n - 1] - open_interest[n - 2];
    let base  = open_interest[n - 2].abs();
    if base < 1e-12 { 0.0 } else { delta / base }
}

pub fn funding_skew(funding_rates: &[f64]) -> f64 {
    if funding_rates.is_empty() { return 0.0; }
    let last = *funding_rates.last().unwrap();
    if last > 0.0001 { last - 0.0001 }
    else if last < -0.0001 { last + 0.0001 }
    else { 0.0 }
}

pub fn vola_relative(prices: &[f64], short_window: usize, long_window: usize) -> f64 {
    let n = prices.len();
    if n < long_window { return 1.0; }
    let short_vola = std_dev(&prices[n - short_window.min(n)..]);
    let long_vola  = std_dev(&prices[n - long_window..]);
    if long_vola < 1e-12 { 1.0 } else { short_vola / long_vola }
}

pub fn mlofi_20(bid_sizes: &[f64], ask_sizes: &[f64], prev_bid_sizes: &[f64], prev_ask_sizes: &[f64]) -> f64 {
    if bid_sizes.len() < 20 || ask_sizes.len() < 20 || prev_bid_sizes.len() < 20 || prev_ask_sizes.len() < 20 {
        return 0.0;
    }
    let mut total_imbalance = 0.0;
    let mut total_weight = 0.0;
    
    for i in 0..20 {
        let weight = (-0.15 * i as f64).exp();
        let db = bid_sizes[i] - prev_bid_sizes[i];
        let da = ask_sizes[i] - prev_ask_sizes[i];
        total_imbalance += weight * (db - da);
        total_weight += weight;
    }
    
    if total_weight < 1e-6 { 0.0 } else { (total_imbalance / total_weight).clamp(-1.0, 1.0) }
}

pub fn liquidity_density(bid_sizes: &[f64], ask_sizes: &[f64]) -> f64 {
    if bid_sizes.is_empty() { return 0.0; }
    let total: f64 = bid_sizes.iter().chain(ask_sizes.iter()).sum();
    let layers = (bid_sizes.len() + ask_sizes.len()) as f64;
    if layers < 1.0 { 0.0 } else { total / layers }
}

// ══ KYBERNETIK ══════════════════════════════════════════════════════════════

pub fn harmonic_score(prices: &[f64]) -> f64 {
    let n = prices.len();
    if n < 8 { return 0.0; }
    let phi = 1.618_033_988_749_895_f64;
    let mut extrema_gaps: Vec<usize> = Vec::new();
    let mut last_extremum = 0usize;
    for i in 1..n - 1 {
        let is_max = prices[i] > prices[i - 1] && prices[i] > prices[i + 1];
        let is_min = prices[i] < prices[i - 1] && prices[i] < prices[i + 1];
        if is_max || is_min {
            if last_extremum > 0 { extrema_gaps.push(i - last_extremum); }
            last_extremum = i;
        }
    }
    if extrema_gaps.is_empty() { return 0.0; }
    let mean_gap = mean(&extrema_gaps.iter().map(|&g| g as f64).collect::<Vec<_>>());
    let fib = [1.0, 2.0, 3.0, 5.0, 8.0, 13.0, 21.0, 34.0, 55.0, 89.0_f64];
    fib.iter()
        .map(|&f| { let r = mean_gap / f; 1.0 / (1.0 + (r - r.round()).abs() * phi) })
        .fold(0.0_f64, f64::max)
        .clamp(0.0, 1.0)
}

pub fn resonance_filter(delta_deg: f64, center_deg: f64, sigma_deg: f64) -> f64 {
    let mut w = (delta_deg - center_deg).abs();
    if w > 180.0 { w = 360.0 - w; }
    let s2 = 2.0 * sigma_deg * sigma_deg.max(1e-6);
    ((-(w * w) / s2).exp()).clamp(0.0, 1.0)
}

pub fn zange_score(forward_impulse: f64, backward_impulse: f64) -> f64 {
    forward_impulse * backward_impulse
}

pub fn kyb_coherence(indicator_values: &[f64]) -> f64 {
    if indicator_values.is_empty() { return 0.0; }
    let m  = mean(indicator_values);
    let sd = std_dev(indicator_values);
    if m < 1e-12 { 0.0 } else { (1.0 - sd / (m + 1e-12)).clamp(0.0, 1.0) }
}

pub fn regime_stability(regime_labels: &[u8]) -> f64 {
    let n = regime_labels.len();
    if n < 2 { return 0.0; }
    let last = regime_labels[n - 1];
    let mut streak = 1usize;
    for i in (0..n - 1).rev() {
        if regime_labels[i] == last { streak += 1; } else { break; }
    }
    ((streak as f64) / (n as f64 * 0.5)).clamp(0.0, 1.0)
}

// ══ RISIKO ══════════════════════════════════════════════════════════════════

pub fn slippage_estimate(
    ask_prices:     &[f64],
    ask_sizes:      &[f64],
    order_size_usd: f64,
) -> f64 {
    if ask_prices.is_empty() || ask_prices.len() != ask_sizes.len() { return 0.0; }
    let best_ask = ask_prices[0];
    if best_ask < 1e-12 { return 0.0; }
    let mut filled     = 0.0_f64;
    let mut value_paid = 0.0_f64;
    for i in 0..ask_prices.len().min(20) {
        if filled >= order_size_usd { break; }
        let level_value = ask_prices[i] * ask_sizes[i];
        let take        = (order_size_usd - filled).min(level_value);
        value_paid     += take * (ask_prices[i] / best_ask);
        filled         += take;
    }
    if filled < 1e-12 { 0.0 }
    else { (value_paid / filled - 1.0).clamp(0.0, 1.0) }
}

pub fn liquidation_echo(prices: &[f64], liquidation_flags: &[f64]) -> f64 {
    let n = prices.len().min(liquidation_flags.len());
    if n < 2 { return 0.0; }
    (liquidation_flags[..n].iter().filter(|&&v| v > 0.0).count() as f64 / n as f64)
        .clamp(0.0, 1.0)
}

pub fn tau_decay_health(tau_ms: f64, min_healthy_ms: f64, max_healthy_ms: f64) -> f64 {
    if tau_ms < min_healthy_ms || tau_ms > max_healthy_ms { return 0.0; }
    let range  = max_healthy_ms - min_healthy_ms;
    let center = (min_healthy_ms + max_healthy_ms) / 2.0;
    let dist   = (tau_ms - center).abs();
    (1.0 - dist / (range / 2.0)).clamp(0.0, 1.0)
}

pub fn ghost_liquidity_ratio_20(bid_sizes: &[f64], ask_sizes: &[f64], prev_bid_sizes: &[f64], prev_ask_sizes: &[f64], vol_traded: f64) -> f64 {
    if bid_sizes.len() < 20 || ask_sizes.len() < 20 || prev_bid_sizes.len() < 20 || prev_ask_sizes.len() < 20 {
        return 0.0;
    }
    
    let mut total_drop = 0.0;
    for i in 0..20 {
        let db = (bid_sizes[i] - prev_bid_sizes[i]).min(0.0).abs();
        let da = (ask_sizes[i] - prev_ask_sizes[i]).min(0.0).abs();
        total_drop += db + da;
    }
    
    if total_drop < 1e-12 { return 0.0; }
    let ghost_v = (total_drop - vol_traded).max(0.0);
    (ghost_v / total_drop).clamp(0.0, 1.0)
}

// ─── RegistryReport ──────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct RegistryReport {
    pub stationary_score:        f64,
    pub mean_reversion_pressure: f64,
    pub entropy_z:               f64,
    pub fakeout_risk:            f64,
    pub spread_efficiency:       f64,
    pub step_integrity:          f64,
    pub velocity_1s:             f64,
    pub acceleration_px:         f64,
    pub oi_velocity:             f64,
    pub funding_skew:            f64,
    pub vola_relative:           f64,
    pub ofi_deep:                f64, 
    pub liquidity_density:       f64,
    pub harmonic_score:          f64,
    pub resonance_filter:        f64,
    pub zange_score:             f64,
    pub kyb_coherence:           f64,
    pub regime_stability:        f64,
    pub slippage_estimate:       f64,
    pub liquidation_echo:        f64,
    pub tau_decay_health:        f64,
    pub ghost_liquidity_ratio:   f64, 
    pub gate_variance:           f64, // ← NEU: Profit-Max Indikator für Regime-Stabilität
}

impl RegistryReport {
    pub fn compute(
        prices:            &[f64],
        ask_prices:        &[f64],
        bid_prices:        &[f64],
        ask_sizes:         &[f64],
        bid_sizes:         &[f64],
        prev_ask_sizes:    &[f64],
        prev_bid_sizes:    &[f64],
        open_interest:     &[f64],
        funding_rates:     &[f64],
        vol_traded:        f64,
        liquidation_flags: &[f64],
        regime_labels:     &[u8],
        order_size_usd:    f64,
        tau_ms:            f64,
        gate_history:      &[f64], // ← NEU: Array der letzten berechneten Gates
    ) -> Self {
        let vel = velocity_1s(prices);
        let mrp = mean_reversion_pressure(prices);
        let gate_var = if gate_history.len() > 1 { std_dev(gate_history) } else { 0.0 };
        
        Self {
            stationary_score:        stationary_score(prices),
            mean_reversion_pressure: mrp,
            entropy_z:               entropy_z(prices),
            fakeout_risk:            fakeout_risk(prices, 20),
            spread_efficiency:       spread_efficiency(ask_prices, bid_prices),
            step_integrity:          step_integrity(prices),
            velocity_1s:             vel,
            acceleration_px:         acceleration_px(prices),
            oi_velocity:             oi_velocity(open_interest),
            funding_skew:            funding_skew(funding_rates),
            vola_relative:           vola_relative(prices, 20, 100),
            ofi_deep:                mlofi_20(bid_sizes, ask_sizes, prev_bid_sizes, prev_ask_sizes),
            liquidity_density:       liquidity_density(bid_sizes, ask_sizes),
            harmonic_score:          harmonic_score(prices),
            resonance_filter:        resonance_filter(0.0, 0.0, 30.0),
            zange_score:             zange_score(vel, -mrp),
            kyb_coherence:           kyb_coherence(&[0.5, 0.5]), 
            regime_stability:        regime_stability(regime_labels),
            slippage_estimate:       slippage_estimate(ask_prices, ask_sizes, order_size_usd),
            liquidation_echo:        liquidation_echo(prices, liquidation_flags),
            tau_decay_health:        tau_decay_health(tau_ms, 5_000.0, 600_000.0),
            ghost_liquidity_ratio:   ghost_liquidity_ratio_20(bid_sizes, ask_sizes, prev_bid_sizes, prev_ask_sizes, vol_traded),
            gate_variance:           gate_var,
        }
    }

    pub fn coherence_gate(&self) -> f64 {
        // --- 1. PHYSIKALISCHE DIVERGENZ-SPERRE ---
        // Wenn der Orderflow (ofi_deep) negativ ist, aber der Preis steigt (velocity > 0), 
        // ist der PnL massiv gefährdet. Gate schließt sofort (0.0).
        if (self.ofi_deep * self.velocity_1s) < -0.1 {
            return 0.0; 
        }

        // --- 2. ZAPPEL-SCHUTZ (Negative Selection / v4.5.9) ---
        // Wenn das Gate in den letzten Ticks eine zu hohe Varianz aufweist, 
        // ist das Regime hochgradig instabil. Wir lassen die Finger davon.
        if self.gate_variance > 0.10 {
            return 0.0;
        }

        // --- 3. EXTREME-ONLY FILTER ---
        // Wir bestrafen Signale, die nicht in der "Extreme Zone" liegen (> 0.85).
        let signal_strength = self.ofi_deep.abs().max(self.velocity_1s.abs() / 3.0);
        if signal_strength < 0.80 {
            return 0.0; // Keine Trades im Rauschen.
        }

        let regime_health = (
            self.stationary_score
            + (1.0 - self.entropy_z.clamp(0.0, 1.0))
            + self.step_integrity
            + (1.0 - self.fakeout_risk.clamp(0.0, 10.0) / 10.0)
            + self.regime_stability
        ) / 5.0;

        let signal_quality = (
            self.velocity_1s.abs().clamp(0.0, 3.0) / 3.0
            + self.acceleration_px.abs().clamp(0.0, 3.0) / 3.0
            + self.ofi_deep.abs().clamp(0.0, 1.0) 
            + (1.0 - (self.vola_relative - 1.0).abs().clamp(0.0, 2.0) / 2.0)
        ) / 4.0;

        let risk_penalty = (
            self.slippage_estimate * 5.0      // Slippage wiegt schwer
            + self.ghost_liquidity_ratio.powi(2)
            + (1.0 - self.tau_decay_health)
            + (self.spread_efficiency * 3.0)  // Hoher Spread → erhöhte Kosten
            + self.liquidation_echo * 2.0     // Viele Liquidationen → instabil
        ).clamp(0.0, 1.0);

        // Kybernetische Kohärenz-Verstärkung: stimmen Indikatoren überein?
        let kyb_boost = self.kyb_coherence * 0.05;

        // OI-Velocity: positiver OI-Strom stützt das Signal
        let oi_contribution = (self.oi_velocity * 0.05).clamp(-0.05, 0.05);

        // Funding-Skew: extremes Funding erhöht das Kontraparteien-Risiko
        let funding_drag = self.funding_skew.abs().clamp(0.0, 0.1);

        let final_gate = (regime_health * 0.4 + signal_quality * 0.4)
            - (risk_penalty * 0.2)
            + kyb_boost
            + oi_contribution
            - funding_drag;
            
        final_gate.clamp(0.0, 1.0)
    }

    pub fn log(&self) {
        println!(
            "    📡 Registry Gate: {:.4} (Var: {:.4})\n\
                    Regime  stat={:.3} mrp={:.3} ent={:.3} fk={:.3} si={:.3}\n\
                    Signal  vel={:.3} acc={:.3} ofi={:.3} vr={:.3} ld={:.3}\n\
                    Kyb     harm={:.3} res={:.3} zng={:.3} rst={:.3}\n\
                    Risk    slip={:.4} ghost={:.3} tau={:.3}",
            self.coherence_gate(), self.gate_variance,
            self.stationary_score, self.mean_reversion_pressure,
            self.entropy_z, self.fakeout_risk, self.step_integrity,
            self.velocity_1s, self.acceleration_px, self.ofi_deep,
            self.vola_relative, self.liquidity_density,
            self.harmonic_score, self.resonance_filter, self.zange_score,
            self.regime_stability,
            self.slippage_estimate, self.ghost_liquidity_ratio,
            self.tau_decay_health,
        );
    }
}
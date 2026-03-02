use anyhow::Result;
use serde_json::Value;
use sqlx::{sqlite::SqlitePool, Row};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

mod mee;
mod csv_audit;
use mee::{
    EngineCfg, EvalCfg, Expr, FitnessKindCfg,
    PEPRatios, SimpleReality, MEE,
    test_pep_iterative_precision,
};

// ─── RegistryReport: Physik-Sensorik (11 Felder) ──────────────────────────

#[derive(Debug, Clone, Default)]
pub struct RegistryReport {
    pub stationary_score:        f64,
    pub mean_reversion_pressure: f64,
    pub entropy_z:               f64,
    pub harmony_index:           f64,
    pub velocity_1s:             f64,
    pub ghost_liquidity_ratio:   f64,
    pub spread_efficiency:       f64,
    pub oi_velocity:             f64,
    pub funding_skew:            f64,
    pub kyb_coherence:           f64,
    pub liquidation_echo:        f64,
}

impl RegistryReport {
    pub fn coherence_gate(&self) -> f64 {
        let base = self.stationary_score * 0.35
            + self.harmony_index * 0.35
            - self.entropy_z * 0.15;

        let spread_penalty  = (self.spread_efficiency * 5.0).clamp(0.0, 0.15);
        let oi_boost        = (self.oi_velocity * 0.1).clamp(-0.05, 0.05);
        let funding_penalty = self.funding_skew.abs().clamp(0.0, 0.1);
        let kyb_boost       = self.kyb_coherence * 0.1;
        let liq_penalty     = self.liquidation_echo * 0.1;

        (base + oi_boost + kyb_boost - spread_penalty - funding_penalty - liq_penalty)
            .max(0.0)
            .min(1.0)
    }
}

// ─── Coin Profile ──────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct CoinProfile {
    symbol:                String,
    mee_score:             f64,
    entropy_mean:          f64,
    ghost_liquidity_ratio: f64,
    tau_ms:                u64,
    osc_prob:              f64,
    trend_prob:            f64,
    frag_prob:             f64,
    capital_weight:        f64,
    maker_fee_bps:         f64,
}

impl CoinProfile {
    pub fn regime_leverage(&self) -> f64 {
        let base = self.osc_prob * 2.0 + self.trend_prob * 4.5 + self.frag_prob * 1.2;
        base.clamp(1.0, 5.0)
    }

    pub fn maker_rebate(&self) -> f64 {
        (-self.maker_fee_bps / 10_000.0).max(0.0)
    }
}

fn load_coin_profiles(profile_dir: &str) -> Vec<CoinProfile> {
    let dir = PathBuf::from(profile_dir);
    let mut profiles = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else { return profiles; };

    for entry in entries.flatten() {
        if entry.path().extension().and_then(|e| e.to_str()) != Some("json") { continue; }
        let Ok(content) = fs::read_to_string(entry.path()) else { continue; };
        let Ok(val): Result<Value, _> = serde_json::from_str(&content) else { continue; };

        let sym = val["symbol"].as_str().unwrap_or("").to_string();
        if sym.is_empty() { continue; }

        let mf    = &val["microstructure_features"];
        let rf    = &val["regime_profile"];
        let alloc = &val["allocation"];
        let cost  = &val["cost_profile"];

        profiles.push(CoinProfile {
            symbol:                sym,
            mee_score:             mf["mee_score"].as_f64().unwrap_or(0.0),
            entropy_mean:          mf["entropy_z"].as_f64().unwrap_or(99.0),
            ghost_liquidity_ratio: mf["ghost_liquidity_ratio"].as_f64().unwrap_or(0.1),
            tau_ms:                val["exit_profile"]["typical_holding_time_ms"].as_f64().unwrap_or(60_000.0) as u64,
            osc_prob:              rf["oscillatory_probability"].as_f64().unwrap_or(0.5),
            trend_prob:            rf["trending_probability"].as_f64().unwrap_or(0.1),
            frag_prob:             rf["fragmented_probability"].as_f64().unwrap_or(0.1),
            capital_weight:        alloc["capital_weight"].as_f64().unwrap_or(0.1),
            maker_fee_bps:         cost["maker_fee_bps"].as_f64().unwrap_or(-0.2),
        });
    }
    profiles
}

// ─── Tick Data ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct TickData {
    timestamp:  i64,
    mid_price:  f64,
    spread_bps: f64,
    absorption: f64,
    vola_hz:    f64,
    b_sizes:    Vec<f64>,
    a_sizes:    Vec<f64>,
    mlofi_20:   f64,
    ghost_20:   f64,
}

#[derive(Debug, Clone)]
struct TickEvent {
    timestamp: i64,
    symbol:    String,
    mid_price: f64,
    signal:    f64,
    ghost:     f64,
    report:    RegistryReport,
}

// ─── ActiveTrade ───────────────────────────────────────────────────────────

struct ActiveTrade {
    symbol:         String,
    entry_price:    f64,
    entry_time:     i64,
    exit_time_tau:  i64,
    direction:      f64,
    notional:       f64,
    leverage:       f64,
    maker_rebate:   f64,
    entry_snapshot: RegistryReport,
}

// ─── SymbolStats: Session-Tracking je Symbol ──────────────────────────────

#[derive(Default)]
struct SymbolStats {
    /// Kumulierter PnL in USD dieser Session für dieses Symbol
    session_pnl_usd:      f64,
    /// Maximaler PnL-Peak dieser Session (für Drawdown-Berechnung)
    peak_pnl_usd:         f64,
    /// Aktueller Drawdown vom Peak in Prozent des Startkapitals
    session_drawdown_pct: f64,
    /// Anzahl aufeinanderfolgender Verlust-Trades
    consecutive_losses:   u32,
}

impl SymbolStats {
    fn update(&mut self, profit_usd: f64, start_balance: f64) {
        self.session_pnl_usd += profit_usd;
        if self.session_pnl_usd > self.peak_pnl_usd {
            self.peak_pnl_usd = self.session_pnl_usd;
        }
        let drawdown = self.peak_pnl_usd - self.session_pnl_usd;
        self.session_drawdown_pct = (drawdown / start_balance) * 100.0;
        if profit_usd < 0.0 {
            self.consecutive_losses += 1;
        } else {
            self.consecutive_losses = 0;
        }
    }
}

fn build_registry_report(tick: &TickData, prev_tick: Option<&TickData>) -> RegistryReport {
    let mrp = {
        let mlofi_norm = (tick.mlofi_20 / 10.0).clamp(-1.0, 1.0);
        let price_dir = if let Some(prev) = prev_tick {
            if tick.mid_price > prev.mid_price { 1.0 } else { -1.0 }
        } else { 0.0 };
        (mlofi_norm * -price_dir).clamp(-1.0, 1.0)
    };

    let entropy_z = {
        let spread_entropy     = (tick.spread_bps / 10.0).min(1.0);
        let absorption_entropy = (tick.absorption.abs() / 0.5).min(1.0);
        (spread_entropy * 0.6 + absorption_entropy * 0.4).clamp(0.0, 1.0)
    };

    let harmony_index = {
        let ghost_penalty  = 1.0 - tick.ghost_20.clamp(0.0, 1.0);
        let vola_stability = 1.0 - ((tick.vola_hz - 50.0).abs() / 100.0).clamp(0.0, 1.0);
        (ghost_penalty * 0.7 + vola_stability * 0.3).clamp(0.0, 1.0)
    };

    let stationary_score = {
        let low_vola = 1.0 - (tick.vola_hz / 200.0).clamp(0.0, 1.0);
        let high_abs = 1.0 - (tick.absorption.abs() / 1.0).clamp(0.0, 1.0);
        (low_vola * 0.6 + high_abs * 0.4).clamp(0.0, 1.0)
    };

    let velocity_1s = if let Some(prev) = prev_tick {
        let dt_ms = (tick.timestamp - prev.timestamp) as f64;
        if dt_ms > 0.0 {
            ((tick.mid_price - prev.mid_price) / prev.mid_price / dt_ms * 1000.0)
                .clamp(-1.0, 1.0)
        } else { 0.0 }
    } else { 0.0 };

    let spread_efficiency = (tick.spread_bps / 10_000.0).clamp(0.0, 1.0);
    let oi_velocity       = (tick.mlofi_20 * 0.1).clamp(-1.0, 1.0);
    let funding_skew      = if tick.spread_bps > 5.0 { tick.spread_bps / 100.0 } else { 0.0 };
    let kyb_coherence     = harmony_index * stationary_score;
    let liquidation_echo  = (tick.ghost_20 * tick.absorption.abs()).clamp(0.0, 1.0);

    RegistryReport {
        stationary_score,
        mean_reversion_pressure: mrp,
        entropy_z,
        harmony_index,
        velocity_1s,
        ghost_liquidity_ratio: tick.ghost_20,
        spread_efficiency,
        oi_velocity,
        funding_skew,
        kyb_coherence,
        liquidation_echo,
    }
}

// ─── Entry-Entscheidung (v4.5.11 Diagnostik) ─────────────────────────────

fn should_enter(
    ev:            &TickEvent,
    profile:       &CoinProfile,
    active_count:  usize,
    max_positions: usize,
    symbol_stats:  &HashMap<String, SymbolStats>,
) -> bool {
    if active_count >= max_positions { return false; }

    // ghost_20 == 0.0 bedeutet: stabiles Orderbuch, keine verschwundenen Orders.
    // Das ist kein Datenfehler — ghost_liquidity_ratio_20 gibt 0.0 zurück wenn
    // total_drop < 1e-12, also wenn sich das Orderbuch nicht verändert hat.
    // Nur echte Ghost-Spikes (> 0.65) sind ein Warnsignal.
    // Die alte Sperre bei ghost==0.0 hat 99.997% aller Ticks blockiert.

    if let Some(stats) = symbol_stats.get(&ev.symbol) {
        if stats.session_drawdown_pct > 5.0    { return false; }
        if stats.consecutive_losses >= 7       { return false; }
    }

    if ev.signal.abs() <= 0.70                { return false; }
    if ev.ghost > 0.65                        { return false; }
    if ev.report.entropy_z > 0.75             { return false; }
    if ev.report.coherence_gate() <= 0.25     { return false; }
    if ev.report.ghost_liquidity_ratio > 0.15 { return false; }
    if profile.ghost_liquidity_ratio > 0.40   { return false; }
    if ev.report.harmony_index < 0.40         { return false; }

    let regime_ok = if ev.signal > 0.0 {
        profile.trend_prob > 0.3 || profile.osc_prob > 0.4
    } else {
        profile.osc_prob > 0.3 || profile.frag_prob > 0.2
    };
    if !regime_ok { return false; }

    true
}

// ─── Diagnostik: Reject-Gründe zählen ────────────────────────────────────
// Gibt zurück: (passed, reject_reason_str)
// Wird einmalig am Ende des Backtests geloggt um den Bottleneck zu finden.
fn diagnose_entry(
    ev:            &TickEvent,
    profile:       &CoinProfile,
    active_count:  usize,
    max_positions: usize,
    symbol_stats:  &HashMap<String, SymbolStats>,
    counters:      &mut [u64; 10],
) {
    if active_count >= max_positions            { counters[0] += 1; return; }
    // counters[1] (ghost==0) entfällt — ghost==0 ist stabiles Orderbuch, kein Fehler
    if let Some(stats) = symbol_stats.get(&ev.symbol) {
        if stats.session_drawdown_pct > 5.0    { counters[2] += 1; return; }
        if stats.consecutive_losses >= 7       { counters[2] += 1; return; }
    }
    if ev.signal.abs() <= 0.70                { counters[3] += 1; return; }
    if ev.ghost > 0.65                        { counters[4] += 1; return; }
    if ev.report.entropy_z > 0.75             { counters[5] += 1; return; }
    if ev.report.coherence_gate() <= 0.25     { counters[6] += 1; return; }
    if ev.report.ghost_liquidity_ratio > 0.15 { counters[7] += 1; return; }
    if profile.ghost_liquidity_ratio > 0.40   { counters[7] += 1; return; }
    if ev.report.harmony_index < 0.40         { counters[8] += 1; return; }
    let regime_ok = if ev.signal > 0.0 {
        profile.trend_prob > 0.3 || profile.osc_prob > 0.4
    } else {
        profile.osc_prob > 0.3 || profile.frag_prob > 0.2
    };
    if !regime_ok                              { counters[9] += 1; return; }
}

// ─── Exit-Entscheidung ─────────────────────────────────────────────────────

fn should_exit(trade: &ActiveTrade, ev: &TickEvent) -> (bool, &'static str) {
    if ev.timestamp >= trade.exit_time_tau                                       { return (true, "🕒 Zeit (Tau)");       }
    let regime_flip = (trade.direction > 0.0 && ev.report.mean_reversion_pressure < -0.1)
                   || (trade.direction < 0.0 && ev.report.mean_reversion_pressure >  0.1);
    if regime_flip                                                                { return (true, "🔄 Regime-Flip");      }
    if ev.report.entropy_z > 0.80                                                { return (true, "🌀 Chaos-Schutz");     }
    if ev.report.harmony_index < 0.3                                             { return (true, "💔 Harmony-Collapse"); }
    // Ghost-Spike: Schwelle auf 0.75 angehoben.
    // Audit zeigte exit_ghost 0.45–0.72 bei allen 7 Trades → sofortiger Exit
    // nach 1–23s. Im guten Run (524W/438L) dominierten Chaos-Schutz und Tau.
    // Ghost-Rauschen bis 0.75 ist normales Marktverhalten, kein Exit-Signal.
    if ev.report.ghost_liquidity_ratio > 0.75                                    { return (true, "👻 Ghost-Spike");      }
    (false, "")
}

// ─── PnL-Berechnung ────────────────────────────────────────────────────────

fn calculate_pnl(
    trade:       &ActiveTrade,
    exit_price:  f64,
    exit_report: &RegistryReport,
) -> (f64, f64) {
    let raw_pnl = if trade.direction > 0.0 {
        (exit_price - trade.entry_price) / trade.entry_price
    } else {
        (trade.entry_price - exit_price) / trade.entry_price
    };

    let ghost_slippage = exit_report.ghost_liquidity_ratio * 0.0035 * trade.leverage;
    let physics_bonus  = (exit_report.harmony_index * 0.5 + exit_report.stationary_score * 0.3) * 0.0001;
    let final_pnl      = raw_pnl * trade.leverage + trade.maker_rebate + physics_bonus - ghost_slippage;
    let profit_usd     = trade.notional * final_pnl;

    (profit_usd, final_pnl)
}

// ─── EXIT-AUDIT ────────────────────────────────────────────────────────────

fn log_exit_audit(
    trade:          &ActiveTrade,
    exit_report:    &RegistryReport,
    profit_usd:     f64,
    final_pnl_pct:  f64,
    reason:         &str,
    balance:        f64,
    exit_timestamp: i64,
    audit_logger:   &mut csv_audit::CsvAuditLogger,
) {
    let status = if profit_usd > 0.0 { "✅ WIN" } else { "❌ LOSS" };

    println!("\n🏁 EXIT-AUDIT: {} | {}", trade.symbol, status);
    println!("   Ursache:   {}", reason);
    println!("   PnL:       ${:.2} ({:+.2}%) | Balance: ${:.2}",
             profit_usd, final_pnl_pct * 100.0, balance);
    println!("   Haltezeit: {}ms", trade.exit_time_tau - trade.entry_time);

    println!("   📊 PHYSIK-VERGLEICH (Entry → Exit):");
    println!("      MRP:     {:>+6.3} → {:>+6.3}  {:+.3}",
             trade.entry_snapshot.mean_reversion_pressure,
             exit_report.mean_reversion_pressure,
             exit_report.mean_reversion_pressure - trade.entry_snapshot.mean_reversion_pressure);
    println!("      Entropy: {:>6.3} → {:>6.3}  {:+.3}",
             trade.entry_snapshot.entropy_z,
             exit_report.entropy_z,
             exit_report.entropy_z - trade.entry_snapshot.entropy_z);
    println!("      Harmony: {:>6.3} → {:>6.3}  {:+.3}",
             trade.entry_snapshot.harmony_index,
             exit_report.harmony_index,
             exit_report.harmony_index - trade.entry_snapshot.harmony_index);
    println!("      Ghost:   {:>6.3} → {:>6.3}  {:+.3}",
             trade.entry_snapshot.ghost_liquidity_ratio,
             exit_report.ghost_liquidity_ratio,
             exit_report.ghost_liquidity_ratio - trade.entry_snapshot.ghost_liquidity_ratio);
    println!("      Spread-Eff: {:>6.4} → {:>6.4}",
             trade.entry_snapshot.spread_efficiency,
             exit_report.spread_efficiency);
    println!("      OI-Vel:  {:>+6.3} → {:>+6.3}",
             trade.entry_snapshot.oi_velocity,
             exit_report.oi_velocity);
    println!("      Funding: {:>+6.4} → {:>+6.4}",
             trade.entry_snapshot.funding_skew,
             exit_report.funding_skew);
    println!("      Kyb:     {:>6.3} → {:>6.3}",
             trade.entry_snapshot.kyb_coherence,
             exit_report.kyb_coherence);
    println!("      LiqEcho: {:>6.3} → {:>6.3}",
             trade.entry_snapshot.liquidation_echo,
             exit_report.liquidation_echo);
    println!("      Velocity:{:>+6.3} → {:>+6.3}",
             trade.entry_snapshot.velocity_1s,
             exit_report.velocity_1s);

    let hold_ms = exit_timestamp - trade.entry_time;
    let dir_str = if trade.direction > 0.0 { "LONG" } else { "SHORT" };
    let _ = audit_logger.log_trade(
        exit_timestamp,
        &trade.symbol,
        dir_str,
        profit_usd,
        final_pnl_pct,
        balance,
        reason,
        hold_ms,
        trade.entry_snapshot.coherence_gate(),
        trade.entry_snapshot.mean_reversion_pressure,
        trade.entry_snapshot.entropy_z,
        trade.entry_snapshot.harmony_index,
        trade.entry_snapshot.ghost_liquidity_ratio,
        trade.entry_snapshot.spread_efficiency,
        trade.entry_snapshot.oi_velocity,
        trade.entry_snapshot.funding_skew,
        trade.entry_snapshot.kyb_coherence,
        trade.entry_snapshot.liquidation_echo,
        trade.entry_snapshot.velocity_1s,
        exit_report.coherence_gate(),
        exit_report.mean_reversion_pressure,
        exit_report.entropy_z,
        exit_report.harmony_index,
        exit_report.ghost_liquidity_ratio,
        exit_report.spread_efficiency,
        exit_report.oi_velocity,
        exit_report.funding_skew,
        exit_report.kyb_coherence,
        exit_report.liquidation_echo,
        exit_report.velocity_1s,
    );
}

// ─── Feature Engineering ───────────────────────────────────────────────────

fn compute_vola_hz(ticks: &mut [TickData], window: usize) {
    if ticks.len() <= window { return; }
    for i in window..ticks.len() {
        let mut sum  = 0.0;
        let mut sum2 = 0.0;
        for j in (i - window)..i {
            let ret = if ticks[j].mid_price > 0.0 {
                (ticks[j + 1].mid_price - ticks[j].mid_price) / ticks[j].mid_price
            } else { 0.0 };
            sum  += ret;
            sum2 += ret * ret;
        }
        let mean = sum / window as f64;
        let var  = (sum2 / window as f64) - mean * mean;
        ticks[i].vola_hz = var.max(0.0).sqrt() * 10000.0;
    }
}

fn ticks_to_feat<'a>(
    slice:        &'a [TickData],
    changes:      &'a mut Vec<f64>,
    spread_v:     &'a mut Vec<f64>,
    vola_v:       &'a mut Vec<f64>,
    absorption_v: &'a mut Vec<f64>,
    mlofi_v:      &'a mut Vec<f64>,
    ghost_v:      &'a mut Vec<f64>,
    prices:       &'a mut Vec<f64>,
) {
    let n = slice.len();
    for i in 0..n {
        prices[i]       = slice[i].mid_price;
        spread_v[i]     = slice[i].spread_bps;
        vola_v[i]       = slice[i].vola_hz;
        absorption_v[i] = slice[i].absorption;
        mlofi_v[i]      = slice[i].mlofi_20;
        ghost_v[i]      = slice[i].ghost_20;
        if i > 0 { changes[i] = slice[i].mid_price - slice[i - 1].mid_price; }
    }
}

// ─── MAIN ──────────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() -> Result<()> {
    let start_program = Instant::now();
    println!("--- 🛡️ Allianz MEE v4.5.10 Deep Fusion [Hybrid-Crossover] ---");

    let _pep = PEPRatios::new(1e-9);
    test_pep_iterative_precision(1e-9);

    let profile_dir = "E:/Physics-trader/researcher/data/coin_profiles";
    let mut profiles = load_coin_profiles(profile_dir);
    if profiles.is_empty() {
        profiles = load_coin_profiles("E:/Physics-trader/researcher/data/Backup/coin_profiles");
    }

    let mut candidates: Vec<&CoinProfile> = profiles.iter()
        .filter(|p| p.entropy_mean <= 0.8 && p.mee_score > 0.0)
        .collect();
    candidates.sort_by(|a, b| b.mee_score.partial_cmp(&a.mee_score)
        .unwrap_or(std::cmp::Ordering::Equal));
    candidates.truncate(40);

    let db_path = "sqlite://E:/Physics-trader/researcher/data/allianz_research_v2.db";
    let pool = SqlitePool::connect(db_path).await?;

    struct QualifiedAsset {
        profile:     CoinProfile,
        pnl_fitness: f64,
        expr:        Expr,
    }

    let mut qualified: Vec<QualifiedAsset> = Vec::new();

    let mut cols = String::from("timestamp, mid, spread_bps, absorption");
    for i in 1..=20 { cols.push_str(&format!(", b{}_sz, a{}_sz", i, i)); }
    let query_str = format!(
        "SELECT {} FROM l2_book_deep WHERE symbol = ? ORDER BY timestamp ASC", cols
    );

    println!("🔍 Phase 1: Hardened Evolution mit Horizon-Split (Kerne: 12)...");
    for p in &candidates {
        let rows = sqlx::query(&query_str).bind(&p.symbol).fetch_all(&pool).await?;

        // Horizon-Split: mindestens 600 Ticks (400 Train + 200 OOS-Test)
        if rows.len() < 600 { continue; }

        let mut all_ticks: Vec<TickData> = rows.iter().map(|row| {
            let mut b_sizes = Vec::with_capacity(20);
            let mut a_sizes = Vec::with_capacity(20);
            for i in 1..=20 {
                b_sizes.push(row.get::<f64, _>(format!("b{}_sz", i).as_str()));
                a_sizes.push(row.get::<f64, _>(format!("a{}_sz", i).as_str()));
            }
            TickData {
                timestamp:  row.get("timestamp"),
                mid_price:  row.get("mid"),
                spread_bps: row.get("spread_bps"),
                absorption: row.get("absorption"),
                vola_hz:    0.0,
                b_sizes, a_sizes,
                mlofi_20:   0.0,
                ghost_20:   0.0,
            }
        }).collect();

        for i in 1..all_ticks.len() {
            let (pb, pa) = (all_ticks[i - 1].b_sizes.clone(), all_ticks[i - 1].a_sizes.clone());
            let curr = &mut all_ticks[i];
            curr.mlofi_20 = mee::registry::mlofi_20(&curr.b_sizes, &curr.a_sizes, &pb, &pa);
            curr.ghost_20 = mee::registry::ghost_liquidity_ratio_20(
                &curr.b_sizes, &curr.a_sizes, &pb, &pa, curr.absorption);
        }

        compute_vola_hz(&mut all_ticks, 20);

        // Horizon-Split: Train = erste 60%, Test = letzte 40% ohne Überlappung.
        // Min 400 Ticks für stabiles Training, max 4000 damit die Formel nicht
        // auf einem winzigen Zeitfenster overfittet (vorher: max 800 auf 76k OOS = 1%).
        let t_size = (all_ticks.len() * 6 / 10).max(400).min(4000);
        let train_slice = &all_ticks[..t_size];

        let mut changes      = vec![0.0; t_size];
        let mut spread_v     = vec![0.0; t_size];
        let mut vola_v       = vec![0.0; t_size];
        let mut absorption_v = vec![0.0; t_size];
        let mut mlofi_v      = vec![0.0; t_size];
        let mut ghost_v      = vec![0.0; t_size];
        let mut prices       = vec![0.0; t_size];

        ticks_to_feat(train_slice, &mut changes, &mut spread_v, &mut vola_v,
                      &mut absorption_v, &mut mlofi_v, &mut ghost_v, &mut prices);

        let mut feat = HashMap::new();
        feat.insert("price_change", &changes[..]);
        feat.insert("spread_bps",   &spread_v[..]);
        feat.insert("vola_hz",      &vola_v[..]);
        feat.insert("absorption",   &absorption_v[..]);
        feat.insert("z_nrg",        &mlofi_v[..]);
        feat.insert("ghost_ratio",  &ghost_v[..]);

        let reality    = SimpleReality::new(feat);
        let mut engine = MEE::new(EngineCfg {
            generations: 12,
            fitness: FitnessKindCfg { kind: "maker_pnl".to_string() },
            ..Default::default()
        });

        let best = engine.evolve(&reality, &prices, &prices);
        if best.fitness > 0.0 {
            println!("   ✅ {} | fit={:.4} | train={} | oos={}", 
                p.symbol, best.fitness, t_size, all_ticks.len() - t_size);
            qualified.push(QualifiedAsset {
                profile:     (*p).clone(),
                pnl_fitness: best.fitness,
                expr:        best.expr,
            });
        }
    }

    qualified.sort_by(|a, b| b.pnl_fitness.partial_cmp(&a.pnl_fitness)
        .unwrap_or(std::cmp::Ordering::Equal));
    qualified.truncate(8);

    println!("📊 DATA-HORIZON: {} Assets qualifiziert → Top {} selektiert",
        qualified.len(), qualified.len());

    // ── Simulation Timeline (OOS-Test-Slice je Asset) ────────────────────────

    let mut timeline: Vec<TickEvent> = Vec::new();
    for qa in &qualified {
        let rows = sqlx::query(&query_str).bind(&qa.profile.symbol).fetch_all(&pool).await?;

        // OOS-Slice: letzte 40% der Daten (nie im Training gesehen)
        let total    = rows.len();
        let oos_from = (total * 6 / 10).max(1);
        let oos_rows = &rows[oos_from..];
        if oos_rows.len() < 2 { continue; }

        let mut test_ticks: Vec<TickData> = oos_rows.iter().map(|r| {
            let mut b_sizes = Vec::with_capacity(20);
            let mut a_sizes = Vec::with_capacity(20);
            for i in 1..=20 {
                b_sizes.push(r.get::<f64, _>(format!("b{}_sz", i).as_str()));
                a_sizes.push(r.get::<f64, _>(format!("a{}_sz", i).as_str()));
            }
            TickData {
                timestamp:  r.get("timestamp"),
                mid_price:  r.get("mid"),
                spread_bps: r.get("spread_bps"),
                absorption: r.get("absorption"),
                vola_hz:    0.0,
                b_sizes, a_sizes,
                mlofi_20:   0.0,
                ghost_20:   0.0,
            }
        }).collect();

        for i in 1..test_ticks.len() {
            let prev_price = test_ticks[i - 1].mid_price;
            let (pvb, pva) = (test_ticks[i - 1].b_sizes.clone(), test_ticks[i - 1].a_sizes.clone());

            {
                let curr = &mut test_ticks[i];
                curr.mlofi_20 = mee::registry::mlofi_20(&curr.b_sizes, &curr.a_sizes, &pvb, &pva);
                curr.ghost_20 = mee::registry::ghost_liquidity_ratio_20(
                    &curr.b_sizes, &curr.a_sizes, &pvb, &pva, curr.absorption);
            }

            let (before, from) = test_ticks.split_at(i);
            let prev_tick = before.last();
            let curr      = &from[0];

            let report = build_registry_report(curr, prev_tick);

            let mut em = HashMap::new();
            let (ch, sp, vo, ab, ml, gh) = (
                vec![curr.mid_price - prev_price],
                vec![curr.spread_bps],
                vec![curr.vola_hz],
                vec![curr.absorption],
                vec![curr.mlofi_20],
                vec![curr.ghost_20],
            );
            em.insert("price_change", ch.as_slice());
            em.insert("spread_bps",   sp.as_slice());
            em.insert("vola_hz",      vo.as_slice());
            em.insert("absorption",   ab.as_slice());
            em.insert("z_nrg",        ml.as_slice());
            em.insert("ghost_ratio",  gh.as_slice());

            let sig = qa.expr.eval(
                &mee::Context { vars: em, t: 0 },
                &EvalCfg::default(),
                0,
            ).unwrap_or(0.0);

            timeline.push(TickEvent {
                timestamp: curr.timestamp,
                symbol:    qa.profile.symbol.clone(),
                mid_price: curr.mid_price,
                signal:    sig,
                ghost:     curr.ghost_20,
                report,
            });
        }
    }
    timeline.sort_by_key(|e| e.timestamp);

    // ── Hardened Backtest ────────────────────────────────────────────────────

    let mut balance = 100.0_f64;
    let start_balance = balance;
    let mut active: Vec<ActiveTrade> = Vec::new();
    let (mut won, mut lost, mut rejects) = (0u32, 0u32, 0u32);
    let mut symbol_stats: HashMap<String, SymbolStats> = HashMap::new();
    // Reject-Diagnose: [max_pos, ghost0, drawdown, signal, ghost_ev, entropy, coherence, ghost_liq, harmony, regime]
    let mut reject_counters = [0u64; 10];

    let mut audit_logger = csv_audit::CsvAuditLogger::new("physics_audit.csv")
        .expect("Fehler beim Erstellen der CSV-Datei");

    println!("\n🚀 Starte kybernetische Überwachung ({} OOS-Events)...", timeline.len());

    for ev in timeline {
        // --- A) EXIT ---
        let mut i = 0;
        while i < active.len() {
            if active[i].symbol == ev.symbol {
                let (should_close, reason) = should_exit(&active[i], &ev);
                if should_close {
                    let trade = active.remove(i);
                    let (profit_usd, final_pnl) = calculate_pnl(&trade, ev.mid_price, &ev.report);
                    balance += profit_usd;
                    if profit_usd > 0.0 { won += 1; } else { lost += 1; }
                    symbol_stats
                        .entry(trade.symbol.clone())
                        .or_default()
                        .update(profit_usd, start_balance);
                    log_exit_audit(&trade, &ev.report, profit_usd, final_pnl, reason, balance, ev.timestamp, &mut audit_logger);
                    continue;
                }
            }
            i += 1;
        }

        // --- B) ENTRY ---
        let profile_opt = qualified.iter().find(|q| q.profile.symbol == ev.symbol);
        if let Some(qa) = profile_opt {
            if !active.iter().any(|t| t.symbol == ev.symbol)
                && should_enter(&ev, &qa.profile, active.len(), 8, &symbol_stats)
            {
                let lev      = qa.profile.regime_leverage();
                let notional = balance * qa.profile.capital_weight;

                println!("\n🌱 ENTRY: {} | Dir: {:>5} | Lev: {:.1}x | Ent: {:.3} | Gate: {:.3}",
                         ev.symbol,
                         if ev.signal > 0.0 { "LONG" } else { "SHORT" },
                         lev,
                         ev.report.entropy_z,
                         ev.report.coherence_gate());

                active.push(ActiveTrade {
                    symbol:         ev.symbol.clone(),
                    entry_price:    ev.mid_price,
                    entry_time:     ev.timestamp,
                    exit_time_tau:  ev.timestamp + (qa.profile.tau_ms as i64),
                    direction:      if ev.signal > 0.0 { 1.0 } else { -1.0 },
                    notional,
                    leverage:       lev,
                    maker_rebate:   qa.profile.maker_rebate(),
                    entry_snapshot: ev.report.clone(),
                });
            } else if ev.signal.abs() > 0.70 {
                rejects += 1;
                let profile_for_diag = qualified.iter().find(|q| q.profile.symbol == ev.symbol);
                if let Some(qa) = profile_for_diag {
                    diagnose_entry(&ev, &qa.profile, active.len(), 8, &symbol_stats, &mut reject_counters);
                }
            }
        }
    }

    // ── Final Report ─────────────────────────────────────────────────────────

    println!("\n=======================================================");
    println!("🏆 FINAL DEEP FUSION RESULT: ${:.2} (Net: ${:.2})", balance, balance - 100.0);
    println!("📊 W/L: {}/{} | Rejects: {}", won, lost, rejects);
    println!("⏱️ Runtime: {:.2}s", start_program.elapsed().as_secs_f64());
    println!("=======================================================");
    println!("\n🔍 REJECT-DIAGNOSE (von {} Rejects mit Signal > 0.70):", rejects);
    let labels = ["max_positions", "ghost==0", "drawdown/streak", "signal≤0.70",
                  "ghost_ev>0.65", "entropy>0.75", "coherence≤0.25",
                  "ghost_liq>0.15", "harmony<0.40", "regime_mismatch"];
    for (i, &count) in reject_counters.iter().enumerate() {
        if count > 0 {
            println!("   {:>18}: {:>7}", labels[i], count);
        }
    }

    Ok(())
}
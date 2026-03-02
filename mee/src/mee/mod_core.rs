use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use crate::mee::ast::{Context, EvalCfg, Expr};

// ─── Reality-Trait ──────────────────────────────────────────────────────────

pub trait Reality: Send + Sync {
    fn series<'a>(&'a self) -> HashMap<&'a str, &'a [f64]>;
    fn len(&self) -> usize;
}

pub struct SimpleReality<'a> {
    series: HashMap<&'a str, &'a [f64]>,
    lenv:   usize,
}

impl<'a> SimpleReality<'a> {
    pub fn new(vars: HashMap<&'a str, &'a [f64]>) -> Self {
        let lenv = vars.values().map(|s| s.len()).min().unwrap_or(0);
        Self { series: vars, lenv }
    }
}

impl<'a> Reality for SimpleReality<'a> {
    fn series<'b>(&'b self) -> HashMap<&'b str, &'b [f64]> { self.series.clone() }
    fn len(&self) -> usize { self.lenv }
}

// ─── Fitness ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub enum FitnessKind { Corr, NegRmse, Pnl, MakerPnl }

#[derive(Clone, Serialize, Deserialize)]
pub struct FitnessKindCfg { pub kind: String }

pub fn fitness_kind_from(cfg: &FitnessKindCfg) -> FitnessKind {
    match cfg.kind.as_str() {
        "pnl"       => FitnessKind::Pnl,
        "maker_pnl" => FitnessKind::MakerPnl,
        "negrmse"   => FitnessKind::NegRmse,
        _           => FitnessKind::Corr,
    }
}

pub fn fitness_series(pred: &[f64], target: &[f64], kind: FitnessKind, reality_series: &HashMap<&str, &[f64]>) -> f64 {
    let n = pred.len().min(target.len());
    if n < 2 { return -1.0; }

    let raw_fit = match kind {
        FitnessKind::MakerPnl => {
            let mut balance           = 1.0_f64;
            let mut peak_balance      = 1.0_f64;
            let mut max_drawdown      = 0.0_f64;
            let mut trades            = 0usize;
            let mut wins              = 0usize;
            let mut gross_profit      = 0.0_f64;
            let mut gross_loss        = 0.0_f64;
            let mut consec_losses     = 0u32;
            let mut max_consec_losses = 0u32;
            // Summen für Payoff-Ratio-Berechnung
            let mut sum_win_pnl       = 0.0_f64;
            let mut sum_loss_pnl      = 0.0_f64;

            let maker_rebate = 0.00003_f64;

            let spread_bps_series = reality_series.get("spread_bps");
            let vola_hz_series    = reality_series.get("vola_hz");
            let mlofi_series      = reality_series.get("z_nrg");
            let ghost_series      = reality_series.get("ghost_ratio");

            for i in 0..(n - 1) {
                let signal = pred[i];
                if signal.abs() <= 0.5 { continue; }

                let spread = spread_bps_series.map(|s| s[i]).unwrap_or(5.0);
                let vola   = vola_hz_series.map(|v| v[i]).unwrap_or(0.0);
                let ghost  = ghost_series.map(|g| g[i]).unwrap_or(0.0);

                // ghost == 0.0 im Training = fehlende Daten, neutral behandeln
                if ghost > 0.65 { continue; }
                if vola  > 80.0 { continue; }
                if spread < 0.8 { continue; }

                let direction    = if signal > 0.0 { 1.0_f64 } else { -1.0_f64 };
                let price_change = (target[i + 1] - target[i]) / target[i];
                let mut trade_pnl = direction * price_change + maker_rebate;

                // MLOFI-Druck: moderater Faktor
                if let Some(mlofi_v) = mlofi_series {
                    let m_val = mlofi_v[i];
                    if (direction > 0.0 && m_val < -0.1) || (direction < 0.0 && m_val > 0.1) {
                        trade_pnl *= 0.60;
                    } else if (direction > 0.0 && m_val > 0.1) || (direction < 0.0 && m_val < -0.1) {
                        trade_pnl *= 1.10;
                    }
                }

                if consec_losses >= 7 {
                    consec_losses = 0;
                    continue;
                }

                if trade_pnl > 0.0 {
                    wins          += 1;
                    gross_profit  += trade_pnl;
                    sum_win_pnl   += trade_pnl;
                    consec_losses  = 0;
                } else {
                    gross_loss    += trade_pnl.abs();
                    sum_loss_pnl  += trade_pnl.abs();
                    consec_losses += 1;
                    if consec_losses > max_consec_losses {
                        max_consec_losses = consec_losses;
                    }
                }

                balance *= 1.0 + trade_pnl;
                if balance > peak_balance { peak_balance = balance; }
                let dd = (peak_balance - balance) / peak_balance;
                if dd > max_drawdown { max_drawdown = dd; }
                trades += 1;
            }

            if trades < 5 { return -1.0; }

            let win_rate      = wins as f64 / trades as f64;
            let losses        = trades - wins;
            let profit_factor = if gross_loss > 1e-9 { gross_profit / gross_loss } else { 10.0 };

            // ── Payoff-Ratio: avg_win / avg_loss ──
            // Das Kernproblem des letzten Runs: avg_win=$0.14, avg_loss=$0.29
            // → Payoff-Ratio 0.5, Breakeven-Win-Rate 66.7%, tatsächlich 34.6%.
            // Eine Formel mit Payoff < 1.0 muss sehr hohe Win-Rate haben um
            // profitabel zu sein — das ist im OOS kaum reproduzierbar.
            let avg_win  = if wins   > 0 { sum_win_pnl  / wins as f64   } else { 0.0 };
            let avg_loss = if losses > 0 { sum_loss_pnl / losses as f64 } else { 1e-9 };
            let payoff_ratio = avg_win / avg_loss;

            // Breakeven-Win-Rate bei diesem Payoff-Ratio
            let breakeven_wr = 1.0 / (1.0 + payoff_ratio);

            // Basis: geometrischer Kapitalzuwachs
            let mut final_fitness = balance - 1.0;

            // ── Payoff-Strafe ──
            // Wenn die Win-Rate unter der Breakeven-Win-Rate liegt, ist die
            // Formel strukturell nicht profitabel — harter Malus.
            if win_rate < breakeven_wr {
                // Wie weit ist die Win-Rate unter dem Breakeven?
                let deficit = breakeven_wr - win_rate;
                final_fitness -= deficit * 2.0;
            }

            // ── Payoff-Bonus: Formeln mit Payoff ≥ 1.0 bevorzugen ──
            // Eine Formel die im Schnitt mehr gewinnt als verliert ist strukturell
            // robuster gegen Win-Rate-Schwankungen im OOS.
            if payoff_ratio >= 1.0 {
                final_fitness += (payoff_ratio - 1.0).min(1.0) * 0.02;
            }

            // ── Profit-Factor < 1.0 = definitiv unprofitabel ──
            if profit_factor < 1.0 {
                return (balance - 1.0) * 0.1 - 0.5;
            }

            // ── Drawdown-Strafe ──
            let drawdown_penalty = if max_drawdown > 0.08 {
                (max_drawdown - 0.08) * 2.0
            } else {
                0.0
            };
            final_fitness -= drawdown_penalty;

            // ── Win-Rate-Mindest relativ zum Payoff ──
            if win_rate < 0.40 && profit_factor <= 1.2 {
                final_fitness *= 0.3;
            } else if win_rate < 0.35 {
                final_fitness *= 0.5;
            }

            // ── Consecutive-Loss-Strafe ──
            if max_consec_losses >= 7 {
                final_fitness -= (max_consec_losses - 6) as f64 * 0.005;
            }

            final_fitness
        }
        FitnessKind::Pnl => {
            let mut balance = 1.0;
            let mut trades = 0;
            let friction = 0.0005; 
            for i in 0..(n - 1) {
                let signal = pred[i];
                if signal.abs() > 0.5 {
                    let direction = if signal > 0.0 { 1.0 } else { -1.0 };
                    let price_change = (target[i + 1] - target[i]) / target[i];
                    let trade_pnl = (direction * price_change) - friction;
                    balance *= 1.0 + trade_pnl;
                    trades += 1;
                }
            }
            if trades == 0 { -1.0 } else { balance - 1.0 }
        }
        FitnessKind::Corr => {
            let (mut sum_x, mut sum_y, mut sum_xy, mut sum_x2, mut sum_y2) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for i in 0..n {
                let x = pred[i];
                let y = target[i];
                sum_x += x; sum_y += y;
                sum_xy += x * y;
                sum_x2 += x * x; sum_y2 += y * y;
            }
            let nf = n as f64;
            let num = nf * sum_xy - sum_x * sum_y;
            let den = ((nf * sum_x2 - sum_x * sum_x) * (nf * sum_y2 - sum_y * sum_y)).sqrt();
            if den.abs() < 1e-12 { 0.0 } else { num / den }
        }
        FitnessKind::NegRmse => {
            let mut mse = 0.0;
            for i in 0..n { mse += (pred[i] - target[i]).powi(2); }
            -(mse / n as f64).sqrt()
        }
    };

    if raw_fit.is_finite() {
        raw_fit.clamp(-1e9, 1e9)
    } else {
        -1.0
    }
}

pub fn eval_expr_series(expr: &Expr, reality: &dyn Reality, eval_cfg: &EvalCfg) -> Vec<f64> {
    let n = reality.len();
    let mut res = Vec::with_capacity(n);
    let mut ctx = Context { vars: reality.series(), t: 0 };
    for t in 0..n {
        ctx.t = t;
        let v = expr.eval(&ctx, eval_cfg, 0).unwrap_or(0.0);
        res.push(if v.is_finite() && !v.is_nan() { v } else { 0.0 });
    }
    res
}

/// Zählt die Gesamtanzahl der Knoten im AST.
/// Wird als Komplexitätsmaß für die Regularisierung verwendet:
/// Tiefere/breitere Bäume tendieren zum Overfit auf kurzen Trainingszeitreihen.
pub fn expr_tree_size(expr: &Expr) -> usize {
    use Expr::*;
    match expr {
        Const(_) | Var(_) => 1,
        Neg(a) | Abs(a) | Sqrt(a) | Exp(a) | Ln(a)
        | Sin(a) | Cos(a) | Tan(a) | Wrap01(a) | Wrap360(a) => 1 + expr_tree_size(a),
        Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
            1 + expr_tree_size(a) + expr_tree_size(b)
        }
        Resonance { delta, .. } => 1 + expr_tree_size(delta),
        Zange { forward, backward } => 1 + expr_tree_size(forward) + expr_tree_size(backward),
    }
}

// ─── Evolutionäre Strukturen ─────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
pub struct PruneCfg {
    pub min_retention: f64,
    pub max_keep:      usize,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub expr:      Expr,
    pub fitness:   f64,
    pub score:     f64,
    pub k:         f64,
    pub retention: f64,
}

impl std::fmt::Display for Candidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Candidate{{fitness:{:.4}, score:{:.4}, k:{:.3}, retention:{:.3}}}",
            self.fitness, self.score, self.k, self.retention
        )
    }
}

// ─── Knowledge-Mechanismus ───────────────────────────────────────────────────

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct KnowledgeCfg {
    pub alpha:     f64,
    pub beta:      f64,
    pub gamma:     f64,
    pub age_scale: f64,
}

impl Default for KnowledgeCfg {
    fn default() -> Self {
        Self { alpha: 0.02, beta: 0.01, gamma: 0.02, age_scale: 720.0 }
    }
}

pub fn knowledge_update(
    k:         f64,
    alpha:     f64,
    beta:      f64,
    gamma:     f64,
    q:         f64,
    v:         f64,
    _age:      f64,
    age_scale: f64,
    _vol:      f64,
) -> f64 {
    let growth = alpha * q + beta * v;
    let decay  = gamma * (1.0 / age_scale);
    (k + growth - decay).clamp(0.0, 1.0)
}

// ─── Hilfsmittel ────────────────────────────────────────────────────────────

pub fn expr_const_vector(expr: &Expr) -> Vec<f64> {
    let mut res = Vec::new();
    fill_const_vector(expr, &mut res);
    res
}

fn fill_const_vector(expr: &Expr, res: &mut Vec<f64>) {
    match expr {
        Expr::Const(c) => res.push(*c),
        Expr::Var(_) => {},
        Expr::Neg(a) | Expr::Abs(a) | Expr::Sqrt(a) | Expr::Exp(a) | 
        Expr::Ln(a) | Expr::Sin(a) | Expr::Cos(a) | Expr::Tan(a) |
        Expr::Wrap01(a) | Expr::Wrap360(a) => fill_const_vector(a, res),
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) | 
        Expr::Div(a, b) | Expr::Pow(a, b) | Expr::Zange { forward: a, backward: b } => {
            fill_const_vector(a, res);
            fill_const_vector(b, res);
        }
        Expr::Resonance { delta, .. } => fill_const_vector(delta, res),
    }
}

pub fn expr_with_params(expr: &Expr, params: &[f64]) -> Expr {
    let mut idx = 0;
    map_expr_params(expr, params, &mut idx)
}

fn map_expr_params(expr: &Expr, params: &[f64], idx: &mut usize) -> Expr {
    match expr {
        Expr::Const(_) => {
            let val = params.get(*idx).cloned().unwrap_or(0.0);
            *idx += 1;
            Expr::Const(val)
        }
        Expr::Var(s) => Expr::Var(s.clone()),
        Expr::Neg(a) => Expr::Neg(Box::new(map_expr_params(a, params, idx))),
        Expr::Abs(a) => Expr::Abs(Box::new(map_expr_params(a, params, idx))),
        Expr::Sqrt(a) => Expr::Sqrt(Box::new(map_expr_params(a, params, idx))),
        Expr::Exp(a) => Expr::Exp(Box::new(map_expr_params(a, params, idx))),
        Expr::Ln(a) => Expr::Ln(Box::new(map_expr_params(a, params, idx))),
        Expr::Sin(a) => Expr::Sin(Box::new(map_expr_params(a, params, idx))),
        Expr::Cos(a) => Expr::Cos(Box::new(map_expr_params(a, params, idx))),
        Expr::Tan(a) => Expr::Tan(Box::new(map_expr_params(a, params, idx))),
        Expr::Wrap01(a) => Expr::Wrap01(Box::new(map_expr_params(a, params, idx))),
        Expr::Wrap360(a) => Expr::Wrap360(Box::new(map_expr_params(a, params, idx))),
        Expr::Add(a, b) => Expr::Add(
            Box::new(map_expr_params(a, params, idx)),
            Box::new(map_expr_params(b, params, idx)),
        ),
        Expr::Sub(a, b) => Expr::Sub(
            Box::new(map_expr_params(a, params, idx)),
            Box::new(map_expr_params(b, params, idx)),
        ),
        Expr::Mul(a, b) => Expr::Mul(
            Box::new(map_expr_params(a, params, idx)),
            Box::new(map_expr_params(b, params, idx)),
        ),
        Expr::Div(a, b) => Expr::Div(
            Box::new(map_expr_params(a, params, idx)),
            Box::new(map_expr_params(b, params, idx)),
        ),
        Expr::Pow(a, b) => Expr::Pow(
            Box::new(map_expr_params(a, params, idx)),
            Box::new(map_expr_params(b, params, idx)),
        ),
        Expr::Resonance { delta, delta0_deg, sigma_deg } => Expr::Resonance {
            delta: Box::new(map_expr_params(delta, params, idx)),
            delta0_deg: *delta0_deg,
            sigma_deg: *sigma_deg,
        },
        Expr::Zange { forward, backward } => Expr::Zange {
            forward: Box::new(map_expr_params(forward, params, idx)),
            backward: Box::new(map_expr_params(backward, params, idx)),
        },
    }
}
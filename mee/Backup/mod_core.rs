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
            let mut balance = 1.0;
            let mut trades = 0;
            let mut wins = 0;
            let mut gross_profit = 0.0;
            let mut gross_loss = 0.0;
            
            let maker_rebate = 0.00003; 
            
            let spread_bps_series = reality_series.get("spread_bps");
            let vola_hz_series = reality_series.get("vola_hz");
            let mlofi_series = reality_series.get("z_nrg"); // MLOFI-20
            let ghost_series = reality_series.get("ghost_ratio");

            for i in 0..(n - 1) {
                let signal = pred[i];
                if signal.abs() > 0.5 {
                    let spread = spread_bps_series.map(|s| s[i]).unwrap_or(5.0);
                    let vola   = vola_hz_series.map(|v| v[i]).unwrap_or(0.0);
                    let ghost  = ghost_series.map(|g| g[i]).unwrap_or(0.0);
                    
                    if vola > 25.0 || spread < 0.8 || ghost > 0.6 {
                        continue; 
                    }

                    let direction = if signal > 0.0 { 1.0 } else { -1.0 };
                    let price_change = (target[i + 1] - target[i]) / target[i];
                    let mut trade_pnl = (direction * price_change) + maker_rebate;

                    // Hardening: MLOFI-Pressure Multiplier
                    // Ein Profit, der gegen den 20-Level-MLOFI erzielt wurde, gilt als 'Zufall'.
                    if let Some(mlofi_v) = mlofi_series {
                        let m_val = mlofi_v[i];
                        if (direction > 0.0 && m_val < -0.1) || (direction < 0.0 && m_val > 0.1) {
                            // Trade gegen den Druck -> Fitness-Malus
                            trade_pnl *= 0.4; 
                        } else if (direction > 0.0 && m_val > 0.1) || (direction < 0.0 && m_val < -0.1) {
                            // Trade mit dem Druck -> Kleiner Bonus
                            trade_pnl *= 1.1;
                        }
                    }

                    if trade_pnl > 0.0 {
                        wins += 1;
                        gross_profit += trade_pnl;
                    } else {
                        gross_loss += trade_pnl.abs();
                    }

                    balance *= 1.0 + trade_pnl;
                    trades += 1;
                }
            }

            if trades == 0 { return -1.0; }

            let win_rate = wins as f64 / trades as f64;
            let profit_factor = if gross_loss > 1e-9 { gross_profit / gross_loss } else { 10.0 };
            
            let mut final_fitness = balance - 1.0;

            // Hardening: Win-Rate & Profit-Factor Rules
            // Bestrafe Strategien, deren Win-Rate unter 40% liegt, es sei denn, der Profit-Faktor ist > 2.0.
            if win_rate < 0.40 && profit_factor <= 2.0 {
                final_fitness *= 0.2; // Massiver Malus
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
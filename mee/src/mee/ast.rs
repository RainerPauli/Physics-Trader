use rand::{rngs::StdRng, Rng};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

use crate::mee::pep::PEPRatios;

// ─── Fehlertypen ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Error)]
pub enum EvalError {
    /// Exakter Null-Nenner nach eps-Schutz (theoretisch nicht erreichbar,
    /// aber durch den Arm explizit konstruiert → kein dead_code).
    #[error("division by zero")]
    DivZero,
    #[error("domain error")]
    Domain,
    #[error("NaN produced")]
    NaN,
    #[error("Infinite result")]
    Inf,
    #[error("depth overflow")]
    Depth,
}

// ─── AST ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Expr {
    Const(f64),
    Var(String),
    Neg(Box<Expr>),
    Abs(Box<Expr>),
    Sqrt(Box<Expr>),
    Exp(Box<Expr>),
    Ln(Box<Expr>),
    Sin(Box<Expr>),
    Cos(Box<Expr>),
    Tan(Box<Expr>),
    Wrap01(Box<Expr>),
    Wrap360(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Resonance {
        delta:      Box<Expr>,
        delta0_deg: f64,
        sigma_deg:  f64,
    },
    Zange {
        forward:  Box<Expr>,
        backward: Box<Expr>,
    },
}

// ─── Hilfsfunktionen ────────────────────────────────────────────────────────

fn wrap01(x: f64) -> f64 {
    let mut y = x % 1.0;
    if y < 0.0 { y += 1.0; }
    y
}

fn wrap360_deg(x: f64) -> f64 {
    let mut y = x % 360.0;
    if y < 0.0 { y += 360.0; }
    y
}

// ─── EvalCfg / Context ──────────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
pub struct EvalCfg {
    pub max_depth: usize,
    /// Alle Teilbaum-Rückgaben werden auf ±clamp_inf begrenzt.
    pub clamp_inf: f64,
    pub eps_div:   f64,
}

impl Default for EvalCfg {
    fn default() -> Self {
        Self { max_depth: 64, clamp_inf: 1e12, eps_div: 1e-12 }
    }
}

#[derive(Default, Clone)]
pub struct Context<'a> {
    pub vars: HashMap<&'a str, &'a [f64]>,
    pub t:    usize,
}

// ─── Konstanten-Traversal ───────────────────────────────────────────────────

impl Expr {
    pub fn consts(precision: f64) -> HashMap<&'static str, f64> {
        let pep = PEPRatios::new(precision);
        let res = pep.all_ratios();
        HashMap::from([
            ("PI",      res.pi),
            ("E",       res.e),
            ("PHI",     res.phi),
            ("SQRT2",   2.0_f64.sqrt()),
            ("SQRT3",   3.0_f64.sqrt()),
            ("PI_E",    res.pi_over_e),
            ("PHI2_PI", res.phi_squared_over_pi),
        ])
    }

    #[allow(dead_code)]
    pub fn collect_consts(&self, out: &mut Vec<f64>) {
        use Expr::*;
        match self {
            Const(c) => out.push(*c),
            Var(_) => (),
            Neg(a) | Abs(a) | Sqrt(a) | Exp(a) | Ln(a)
            | Sin(a) | Cos(a) | Tan(a) | Wrap01(a) | Wrap360(a) => {
                a.collect_consts(out);
            }
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
                a.collect_consts(out);
                b.collect_consts(out);
            }
            Resonance { delta, .. } => delta.collect_consts(out),
            Zange { forward, backward } => {
                forward.collect_consts(out);
                backward.collect_consts(out);
            }
        }
    }

    #[allow(dead_code)]
    pub fn rebuild_with_consts<'a>(
        &self,
        it: &mut impl Iterator<Item = &'a f64>,
    ) -> Expr {
        use Expr::*;
        match self {
            Const(_)   => Const(*it.next().unwrap_or(&0.0)),
            Var(v)     => Var(v.clone()),
            Neg(a)     => Neg(Box::new(a.rebuild_with_consts(it))),
            Abs(a)     => Abs(Box::new(a.rebuild_with_consts(it))),
            Sqrt(a)    => Sqrt(Box::new(a.rebuild_with_consts(it))),
            Exp(a)     => Exp(Box::new(a.rebuild_with_consts(it))),
            Ln(a)      => Ln(Box::new(a.rebuild_with_consts(it))),
            Sin(a)     => Sin(Box::new(a.rebuild_with_consts(it))),
            Cos(a)     => Cos(Box::new(a.rebuild_with_consts(it))),
            Tan(a)     => Tan(Box::new(a.rebuild_with_consts(it))),
            Wrap01(a)  => Wrap01(Box::new(a.rebuild_with_consts(it))),
            Wrap360(a) => Wrap360(Box::new(a.rebuild_with_consts(it))),
            Add(a, b)  => Add(
                Box::new(a.rebuild_with_consts(it)),
                Box::new(b.rebuild_with_consts(it)),
            ),
            Sub(a, b)  => Sub(
                Box::new(a.rebuild_with_consts(it)),
                Box::new(b.rebuild_with_consts(it)),
            ),
            Mul(a, b)  => Mul(
                Box::new(a.rebuild_with_consts(it)),
                Box::new(b.rebuild_with_consts(it)),
            ),
            Div(a, b)  => Div(
                Box::new(a.rebuild_with_consts(it)),
                Box::new(b.rebuild_with_consts(it)),
            ),
            Pow(a, b)  => Pow(
                Box::new(a.rebuild_with_consts(it)),
                Box::new(b.rebuild_with_consts(it)),
            ),
            Resonance { delta, delta0_deg, sigma_deg } => Resonance {
                delta:      Box::new(delta.rebuild_with_consts(it)),
                delta0_deg: *delta0_deg,
                sigma_deg:  *sigma_deg,
            },
            Zange { forward, backward } => Zange {
                forward:  Box::new(forward.rebuild_with_consts(it)),
                backward: Box::new(backward.rebuild_with_consts(it)),
            },
        }
    }
}

// ─── Auswertung ─────────────────────────────────────────────────────────────

impl Expr {
    pub fn eval(
        &self,
        ctx:   &Context,
        cfg:   &EvalCfg,
        depth: usize,
    ) -> Result<f64, EvalError> {
        if depth > cfg.max_depth {
            return Err(EvalError::Depth);
        }
        use Expr::*;

        let bump = |e: &Expr| -> Result<f64, EvalError> {
            let v = e.eval(ctx, cfg, depth + 1)?;
            Ok(v.clamp(-cfg.clamp_inf, cfg.clamp_inf))
        };

        let v = match self {
            Const(c) => *c,
            Var(name) => {
                let Some(series) = ctx.vars.get(name.as_str()) else {
                    return Err(EvalError::Domain);
                };
                let idx = ctx.t.min(series.len().saturating_sub(1));
                series[idx]
            }
            Neg(a)    => -bump(a)?,
            Abs(a)    => bump(a)?.abs(),
            Sqrt(a)   => {
                let x = bump(a)?;
                if x < 0.0 { return Err(EvalError::Domain); }
                x.sqrt()
            }
            Exp(a)    => bump(a)?.exp(),
            Ln(a)     => {
                let x = bump(a)?;
                if x <= 0.0 { return Err(EvalError::Domain); }
                x.ln()
            }
            Sin(a)    => bump(a)?.sin(),
            Cos(a)    => bump(a)?.cos(),
            Tan(a)    => bump(a)?.tan(),
            Wrap01(a)  => wrap01(bump(a)?),
            Wrap360(a) => wrap360_deg(bump(a)?),
            Add(a, b)  => bump(a)? + bump(b)?,
            Sub(a, b)  => bump(a)? - bump(b)?,
            Mul(a, b)  => bump(a)? * bump(b)?,
            Div(a, b)  => {
                let raw_den = bump(b)?;
                // eps-Schutz: Nenner kleiner als eps_div → auf eps_div anheben
                let den = if raw_den.abs() < cfg.eps_div {
                    // Wenn nach eps-Korrektur immer noch exakt Null → DivZero
                    let corrected = cfg.eps_div.copysign(raw_den);
                    if corrected == 0.0 { return Err(EvalError::DivZero); }
                    corrected
                } else {
                    raw_den
                };
                bump(a)? / den
            }
            Pow(a, b)  => {
                let x   = bump(a)?;
                let p   = bump(b)?;
                let res = x.powf(p);
                if !res.is_finite() { return Err(EvalError::Inf); }
                res
            }
            Resonance { delta, delta0_deg, sigma_deg } => {
                let d     = bump(delta)?;
                let mut w = (d - *delta0_deg).abs();
                if w > 180.0 { w = 360.0 - w; }
                let s2 = 2.0 * (*sigma_deg) * (*sigma_deg).max(1e-6);
                (-(w * w) / s2).exp()
            }
            Zange { forward, backward } => bump(forward)? * bump(backward)?,
        };

        if v.is_nan()     { return Err(EvalError::NaN); }
        if !v.is_finite() { return Err(EvalError::Inf); }
        Ok(v)
    }
}

// ─── Grammatik ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Grammar {
    pub unary:     Vec<fn(Box<Expr>) -> Expr>,
    pub binary:    Vec<fn(Box<Expr>, Box<Expr>) -> Expr>,
    pub terminals: Vec<Expr>,
    /// Wahrscheinlichkeit für Wrap-Knoten (Wrap01/Wrap360) in `random_expr`.
    pub p_wrap:    f64,
}

impl Grammar {
    pub fn new(pep_precision: f64) -> Self {
        let consts = Expr::consts(pep_precision);
        let mut terms = vec![
            // Korrekte Feature-Namen passend zu SimpleReality
            Expr::Var("price_change".into()),
            Expr::Var("spread_bps".into()),
            Expr::Var("vola_hz".into()),
            Expr::Var("absorption".into()),
            Expr::Var("z_nrg".into()),
            Expr::Var("ghost_ratio".into()),
        ];
        for (_k, v) in consts {
            terms.push(Expr::Const(v));
        }
        for k in [-2.0, -1.0, -0.5, -0.25, 0.25, 0.5, 1.0, 2.0, 3.0] {
            terms.push(Expr::Const(k));
        }
        Self {
            unary: vec![
                |a| Expr::Neg(a),
                |a| Expr::Abs(a),
                |a| Expr::Sqrt(a),
                |a| Expr::Exp(a),
                |a| Expr::Ln(a),
                |a| Expr::Sin(a),
                |a| Expr::Cos(a),
                |a| Expr::Tan(a),
                |a| Expr::Wrap01(a),   // Index 8
                |a| Expr::Wrap360(a),  // Index 9
            ],
            binary: vec![
                |a, b| Expr::Add(a, b),
                |a, b| Expr::Sub(a, b),
                |a, b| Expr::Mul(a, b),
                |a, b| Expr::Div(a, b),
                |a, b| Expr::Pow(a, b),
            ],
            terminals: terms,
            p_wrap: 0.15,
        }
    }
}

// ─── ComposerCfg / Composer ─────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComposerCfg {
    pub max_depth:      usize,
    pub const_jitter:   f64,
    pub crossover_rate: f64,
    pub mutation_rate:  f64,
}

impl Default for ComposerCfg {
    fn default() -> Self {
        Self {
            max_depth:      6,
            const_jitter:   0.5,   // Erhöht: 0.05 war bei PEP-Konstanten (>1.0) wirkungslos
            crossover_rate: 0.60,  // Erhöht: echter Subtree-Swap soll häufiger angewendet werden
            mutation_rate:  0.35,
        }
    }
}

pub struct Composer {
    pub grammar: Grammar,
    pub cfg:     ComposerCfg,
}

impl Composer {
    pub fn new(pep_precision: f64) -> Self {
        Self { grammar: Grammar::new(pep_precision), cfg: ComposerCfg::default() }
    }

    pub fn random_expr(&self, rng: &mut StdRng, depth: usize) -> Expr {
        if depth == 0 || rng.gen_bool(0.2) {
            return self.grammar.terminals
                [rng.gen_range(0..self.grammar.terminals.len())]
                .clone();
        }
        if rng.gen_bool(0.5) {
            let unary_count = self.grammar.unary.len(); // 10
            let wrap_start  = unary_count - 2;          // 8
            let idx = if rng.gen_bool(self.grammar.p_wrap) {
                wrap_start + rng.gen_range(0..2)
            } else {
                rng.gen_range(0..wrap_start)
            };
            let f = self.grammar.unary[idx];
            let a = self.random_expr(rng, depth - 1);
            f(Box::new(a))
        } else {
            let f = self.grammar.binary
                [rng.gen_range(0..self.grammar.binary.len())];
            let a = self.random_expr(rng, depth - 1);
            let b = self.random_expr(rng, depth - 1);
            f(Box::new(a), Box::new(b))
        }
    }

    pub fn mutate(&self, e: &Expr, rng: &mut StdRng, depth: usize) -> Expr {
        use Expr::*;
        if depth == 0 || rng.gen_bool(0.2) {
            return self.random_expr(rng, self.cfg.max_depth.min(4));
        }
        match e {
            Const(c) => {
                // ── Gerichtete Konstanten-Mutation ──
                // Statt gleichverteiltem Rauschen: mit 60% Wahrscheinlichkeit
                // wird ein kleiner φ-gewichteter Schritt gemacht (fein),
                // mit 40% ein größerer Sprung (Exploration).
                let phi = 1.618_033_988_749_895_f64;
                let new_c = if rng.gen_bool(0.60) {
                    let fine_step = self.cfg.const_jitter / phi;
                    c + rng.gen_range(-fine_step..fine_step)
                } else {
                    c + rng.gen_range(-self.cfg.const_jitter..self.cfg.const_jitter)
                };
                Const(new_c)
            }
            Var(v)    => Var(v.clone()),
            Neg(a)    => Neg(Box::new(self.mutate(a, rng, depth - 1))),
            Abs(a)    => Abs(Box::new(self.mutate(a, rng, depth - 1))),
            Sqrt(a)   => Sqrt(Box::new(self.mutate(a, rng, depth - 1))),
            Exp(a)    => Exp(Box::new(self.mutate(a, rng, depth - 1))),
            Ln(a)     => Ln(Box::new(self.mutate(a, rng, depth - 1))),
            Sin(a)    => Sin(Box::new(self.mutate(a, rng, depth - 1))),
            Cos(a)    => Cos(Box::new(self.mutate(a, rng, depth - 1))),
            Tan(a)    => Tan(Box::new(self.mutate(a, rng, depth - 1))),
            Wrap01(a)  => Wrap01(Box::new(self.mutate(a, rng, depth - 1))),
            Wrap360(a) => Wrap360(Box::new(self.mutate(a, rng, depth - 1))),
            Add(a, b) => {
                // ── Operator-Bias für binäre Knoten ──
                // Mit 15% Chance wird der Operator selbst mutiert, bevorzugt
                // zu verlustreduzierenden Strukturen (Mul, Sub statt Add/Pow).
                if rng.gen_bool(0.15) {
                    let ma = self.mutate(a, rng, depth - 1);
                    let mb = self.mutate(b, rng, depth - 1);
                    match rng.gen_range(0u8..3) {
                        0 => Sub(Box::new(ma), Box::new(mb)),
                        1 => Mul(Box::new(ma), Box::new(mb)),
                        _ => Add(Box::new(ma), Box::new(mb)),
                    }
                } else {
                    Add(
                        Box::new(self.mutate(a, rng, depth - 1)),
                        Box::new(self.mutate(b, rng, depth - 1)),
                    )
                }
            }
            Sub(a, b)  => Sub(
                Box::new(self.mutate(a, rng, depth - 1)),
                Box::new(self.mutate(b, rng, depth - 1)),
            ),
            Mul(a, b)  => Mul(
                Box::new(self.mutate(a, rng, depth - 1)),
                Box::new(self.mutate(b, rng, depth - 1)),
            ),
            Div(a, b)  => Div(
                Box::new(self.mutate(a, rng, depth - 1)),
                Box::new(self.mutate(b, rng, depth - 1)),
            ),
            Pow(a, b)  => {
                // Pow tendiert zu numerischer Instabilität → mit 20% Chance
                // zu Mul degradieren (stabiler, ähnliche Ausdrucksstärke).
                if rng.gen_bool(0.20) {
                    Mul(
                        Box::new(self.mutate(a, rng, depth - 1)),
                        Box::new(self.mutate(b, rng, depth - 1)),
                    )
                } else {
                    Pow(
                        Box::new(self.mutate(a, rng, depth - 1)),
                        Box::new(self.mutate(b, rng, depth - 1)),
                    )
                }
            }
            Resonance { delta, delta0_deg, sigma_deg } => Resonance {
                delta:      Box::new(self.mutate(delta, rng, depth - 1)),
                delta0_deg: *delta0_deg,
                sigma_deg:  *sigma_deg,
            },
            Zange { forward, backward } => Zange {
                forward:  Box::new(self.mutate(forward, rng, depth - 1)),
                backward: Box::new(self.mutate(backward, rng, depth - 1)),
            },
        }
    }

    pub fn crossover(&self, a: &Expr, b: &Expr, rng: &mut StdRng) -> Expr {
        // Echter Subtree-Swap: einen zufälligen Teilbaum aus `a` durch
        // einen zufälligen Teilbaum aus `b` ersetzen.
        let donor = Self::random_subtree(b, rng);
        Self::replace_random_subtree(a, &donor, rng, self.cfg.max_depth)
    }

    /// Gibt einen zufällig gewählten Teilbaum (geklont) zurück.
    fn random_subtree(e: &Expr, rng: &mut StdRng) -> Expr {
        let nodes = Self::collect_subtrees(e);
        if nodes.is_empty() { return e.clone(); }
        nodes[rng.gen_range(0..nodes.len())].clone()
    }

    fn collect_subtrees(e: &Expr) -> Vec<Expr> {
        let mut out = vec![e.clone()];
        use Expr::*;
        match e {
            Const(_) | Var(_) => {}
            Neg(a) | Abs(a) | Sqrt(a) | Exp(a) | Ln(a)
            | Sin(a) | Cos(a) | Tan(a) | Wrap01(a) | Wrap360(a) => {
                out.extend(Self::collect_subtrees(a));
            }
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
                out.extend(Self::collect_subtrees(a));
                out.extend(Self::collect_subtrees(b));
            }
            Resonance { delta, .. } => out.extend(Self::collect_subtrees(delta)),
            Zange { forward, backward } => {
                out.extend(Self::collect_subtrees(forward));
                out.extend(Self::collect_subtrees(backward));
            }
        }
        out
    }

    /// Ersetzt einen zufälligen Subtree in `e` durch `donor`.
    /// `budget` verhindert exponentielle Tiefe.
    fn replace_random_subtree(e: &Expr, donor: &Expr, rng: &mut StdRng, budget: usize) -> Expr {
        // An jedem Knoten mit Wahrscheinlichkeit 1/budget einsetzen,
        // damit alle Knoten gleichwahrscheinlich getroffen werden.
        if budget == 0 || rng.gen_bool(1.0 / (budget as f64).max(1.0)) {
            return donor.clone();
        }
        let next = budget.saturating_sub(1);
        use Expr::*;
        match e {
            Const(_) | Var(_) => donor.clone(),
            Neg(a)     => Neg(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Abs(a)     => Abs(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Sqrt(a)    => Sqrt(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Exp(a)     => Exp(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Ln(a)      => Ln(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Sin(a)     => Sin(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Cos(a)     => Cos(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Tan(a)     => Tan(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Wrap01(a)  => Wrap01(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Wrap360(a) => Wrap360(Box::new(Self::replace_random_subtree(a, donor, rng, next))),
            Add(a, b)  => Add(
                Box::new(Self::replace_random_subtree(a, donor, rng, next)),
                Box::new(Self::replace_random_subtree(b, donor, rng, next)),
            ),
            Sub(a, b)  => Sub(
                Box::new(Self::replace_random_subtree(a, donor, rng, next)),
                Box::new(Self::replace_random_subtree(b, donor, rng, next)),
            ),
            Mul(a, b)  => Mul(
                Box::new(Self::replace_random_subtree(a, donor, rng, next)),
                Box::new(Self::replace_random_subtree(b, donor, rng, next)),
            ),
            Div(a, b)  => Div(
                Box::new(Self::replace_random_subtree(a, donor, rng, next)),
                Box::new(Self::replace_random_subtree(b, donor, rng, next)),
            ),
            Pow(a, b)  => Pow(
                Box::new(Self::replace_random_subtree(a, donor, rng, next)),
                Box::new(Self::replace_random_subtree(b, donor, rng, next)),
            ),
            Resonance { delta, delta0_deg, sigma_deg } => Resonance {
                delta:      Box::new(Self::replace_random_subtree(delta, donor, rng, next)),
                delta0_deg: *delta0_deg,
                sigma_deg:  *sigma_deg,
            },
            Zange { forward, backward } => Zange {
                forward:  Box::new(Self::replace_random_subtree(forward, donor, rng, next)),
                backward: Box::new(Self::replace_random_subtree(backward, donor, rng, next)),
            },
        }
    }
}
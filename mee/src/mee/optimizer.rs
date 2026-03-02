use crate::mee::ast::{EvalCfg, Expr};
use crate::mee::mod_core::{eval_expr_series, expr_with_params, FitnessKind, Reality};

// ─── Konfigurationen ────────────────────────────────────────────────────────

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RefinementCfg {
    pub enable:      bool,
    pub max_iters:   usize,
    pub init_step:   f64,
    pub tol:         f64,
    pub clamp_const: f64,
}

impl Default for RefinementCfg {
    fn default() -> Self {
        Self {
            enable:      true,
            max_iters:   80,
            init_step:   0.2,
            tol:         1e-5,
            clamp_const: 1e6,
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct CmaEsCfg {
    pub enable:        bool,
    pub max_iters:     usize,
    /// Initialer Suchradius σ₀. Wird durch PEP-Verhältnisse ersetzt wenn
    /// `use_pep_sigma == true`.
    pub sigma0:        f64,
    pub tol:           f64,
    /// Wenn true, wird σ₀ aus den PEP-Konstanten (e^π/φ · √(φ·π)) abgeleitet.
    pub use_pep_sigma: bool,
}

impl Default for CmaEsCfg {
    fn default() -> Self {
        Self {
            enable:        true,
            max_iters:     200,
            sigma0:        0.3,
            tol:           1e-6,
            use_pep_sigma: true,
        }
    }
}

// ─── Gemeinsame Zielfunktion ─────────────────────────────────────────────────

fn objective(
    params:  &[f64],
    base:    &Expr,
    reality: &dyn Reality,
    target:  &[f64],
    eval:    &EvalCfg,
    fk:      FitnessKind,
) -> f64 {
    let e    = expr_with_params(base, params);
    let pred = eval_expr_series(&e, reality, eval);
    let series = reality.series();
    let mut fit = crate::mee::mod_core::fitness_series(&pred, target, fk, &series);
    
    // MEE-Score Gewichtung v3.9:
    // Ghost-Penalty nur wenn ghost > 0 (ghost == 0.0 = fehlende Daten, nicht bestrafen).
    // Andernfalls würde der Optimizer Formeln bevorzugen die ghost=0-Ticks erzeugen.
    if let Some(ghost_v) = series.get("ghost_ratio") {
        let valid_ghosts: Vec<f64> = ghost_v.iter().copied().filter(|&g| g > 0.0).collect();
        if !valid_ghosts.is_empty() {
            let mean_ghost = valid_ghosts.iter().sum::<f64>() / valid_ghosts.len() as f64;
            fit -= mean_ghost * 0.1;
        }
    }
    
    if let Some(ofi_v) = series.get("z_nrg") { // z_nrg used as ofi
        let alignment = pred.iter().zip(ofi_v.iter()).map(|(p, o)| p * o).sum::<f64>() / ofi_v.len() as f64;
        fit += alignment * 0.05;
    }

    // NaN-Guard: ungültige Formeln erhalten worst-case Score → sinken im Ranking
    if fit.is_nan() || !fit.is_finite() { f64::MAX } else { -fit }
}

// ─── NaN-sicherer Vergleich ──────────────────────────────────────────────────

/// Verhindert unwrap()-Panic bei NaN in f[]: NaN → Greater (schlechtester Platz).
#[inline]
fn nan_safe_cmp(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| {
        if a.is_nan() { std::cmp::Ordering::Greater }
        else          { std::cmp::Ordering::Less    }
    })
}

// ─── Nelder-Mead (Simplex) ──────────────────────────────────────────────────

/// Klassischer Nelder-Mead-Simplex-Algorithmus.
/// Schrittweiten werden φ-gewichtet initialisiert (abwechselnd φ und 1/φ).
pub fn nelder_mead(
    x0:      Vec<f64>,
    base:    &Expr,
    reality: &dyn Reality,
    target:  &[f64],
    eval:    &EvalCfg,
    fk:      FitnessKind,
    cfg:     &RefinementCfg,
) -> Vec<f64> {
    let n = x0.len();
    if n == 0 { return x0; }

    let phi = 1.618_033_988_749_895_f64;
    let (alpha, gamma, rho, sigma) = (1.0_f64, 2.0_f64, 0.5_f64, 0.5_f64);

    let mut simplex: Vec<Vec<f64>> = Vec::with_capacity(n + 1);
    simplex.push(x0.clone());
    for i in 0..n {
        let mut v = x0.clone();
        let step  = cfg.init_step * if i % 2 == 0 { phi } else { 1.0 / phi };
        v[i]     += step;
        simplex.push(v);
    }

    let mut f: Vec<f64> = simplex
        .iter()
        .map(|p| objective(p, base, reality, target, eval, fk))
        .collect();

    for _it in 0..cfg.max_iters {
        let mut idx: Vec<usize> = (0..simplex.len()).collect();
        idx.sort_by(|&i, &j| nan_safe_cmp(f[i], f[j]));
        simplex = idx.iter().map(|&i| simplex[i].clone()).collect();
        f       = idx.iter().map(|&i| f[i]).collect();

        if (f[f.len() - 1] - f[0]).abs() < cfg.tol { break; }

        let mut centroid = vec![0.0_f64; n];
        for i in 0..n {
            for j in 0..n { centroid[j] += simplex[i][j]; }
        }
        for j in 0..n { centroid[j] /= n as f64; }

        let xr: Vec<f64> = (0..n)
            .map(|j| centroid[j] + alpha * (centroid[j] - simplex[n][j]))
            .collect();
        let fr = objective(&xr, base, reality, target, eval, fk);

        if fr < f[0] {
            let xe: Vec<f64> = (0..n)
                .map(|j| centroid[j] + gamma * (xr[j] - centroid[j]))
                .collect();
            let fe = objective(&xe, base, reality, target, eval, fk);
            if fe < fr { simplex[n] = xe; f[n] = fe; }
            else        { simplex[n] = xr; f[n] = fr; }
        } else if fr < f[n - 1] {
            simplex[n] = xr; f[n] = fr;
        } else {
            let xc: Vec<f64> = (0..n)
                .map(|j| centroid[j] + rho * (simplex[n][j] - centroid[j]))
                .collect();
            let fc = objective(&xc, base, reality, target, eval, fk);
            if fc < f[n] {
                simplex[n] = xc; f[n] = fc;
            } else {
                for i in 1..=n {
                    for j in 0..n {
                        simplex[i][j] = simplex[0][j]
                            + sigma * (simplex[i][j] - simplex[0][j]);
                    }
                    f[i] = objective(&simplex[i], base, reality, target, eval, fk);
                }
            }
        }
    }
    simplex[0].clone()
}

// ─── CMA-ES ─────────────────────────────────────────────────────────────────

/// Vereinfachte (1+λ)-CMA-ES mit diagonaler Kovarianz.
/// σ₀ wird aus PEP-Konstanten abgeleitet wenn `cfg.use_pep_sigma == true`.
pub fn cma_es(
    x0:      Vec<f64>,
    base:    &Expr,
    reality: &dyn Reality,
    target:  &[f64],
    eval:    &EvalCfg,
    fk:      FitnessKind,
    cfg:     &CmaEsCfg,
    nm_cfg:  &RefinementCfg,
) -> Vec<f64> {
    let n = x0.len();
    if n == 0 { return x0; }

    let sigma_init = if cfg.use_pep_sigma {
        use crate::mee::pep::PEPRatios;
        let ratios = PEPRatios::new(1e-9).all_ratios();
        let raw = (ratios.e_power_pi_over_phi * ratios.sqrt_phi_times_pi).sqrt();
        (raw / nm_cfg.clamp_const.powf(0.25)).clamp(0.05, 1.0)
    } else {
        cfg.sigma0
    };

    let lambda:  usize = (4 + (3.0 * (n as f64).ln()) as usize).max(4);
    let mu:      usize = lambda / 2;
    let c_sigma: f64   = (mu as f64 + 2.0) / (n as f64 + mu as f64 + 5.0);
    let d_sigma: f64   = 1.0
        + 2.0 * (((mu as f64 - 1.0) / (n as f64 + 1.0)).max(0.0)).sqrt()
        + c_sigma;
    let chi_n: f64 = (n as f64).sqrt()
        * (1.0 - 1.0 / (4.0 * n as f64)
            + 1.0 / (21.0 * (n as f64).powi(2)));

    let mut mean:  Vec<f64> = x0.clone();
    let mut sigma: f64      = sigma_init;
    let mut ps:    Vec<f64> = vec![0.0_f64; n];

    let weights: Vec<f64> = {
        let raw: Vec<f64> = (0..mu)
            .map(|i| ((mu as f64 + 0.5).ln() - ((i + 1) as f64).ln()).max(0.0))
            .collect();
        let s: f64 = raw.iter().sum();
        if s < 1e-12 { vec![1.0 / mu as f64; mu] }
        else         { raw.into_iter().map(|w| w / s).collect() }
    };
    let mu_eff: f64 = {
        let sw2: f64 = weights.iter().map(|w| w * w).sum();
        if sw2 < 1e-12 { 1.0 } else { 1.0 / sw2 }
    };

    let mut best_x   = mean.clone();
    let mut best_val = objective(&best_x, base, reality, target, eval, fk);

    use rand::Rng;
    let mut rng = rand::thread_rng();

    for _gen in 0..cfg.max_iters {
        let mut samples: Vec<(Vec<f64>, f64)> = (0..lambda)
            .map(|_| {
                let z: Vec<f64> = (0..n).map(|_| rng.gen::<f64>() * 2.0 - 1.0).collect();
                let x: Vec<f64> = (0..n).map(|j| mean[j] + sigma * z[j]).collect();
                let fx = objective(&x, base, reality, target, eval, fk);
                (x, fx)
            })
            .collect();

        samples.sort_by(|a, b| nan_safe_cmp(a.1, b.1));

        if samples[0].1 < best_val {
            best_val = samples[0].1;
            best_x   = samples[0].0.clone();
        }

        let old_mean = mean.clone();
        mean = vec![0.0_f64; n];
        for (i, (x, _)) in samples.iter().take(mu).enumerate() {
            for j in 0..n { mean[j] += weights[i] * x[j]; }
        }

        let step_norm = mu_eff.sqrt() / sigma;
        for j in 0..n {
            ps[j] = (1.0 - c_sigma) * ps[j]
                + step_norm
                    * c_sigma.sqrt()
                    * (2.0 - c_sigma).sqrt()
                    * (mean[j] - old_mean[j]);
        }
        let ps_norm: f64 = ps.iter().map(|v| v * v).sum::<f64>().sqrt();

        sigma *= ((c_sigma / d_sigma) * (ps_norm / chi_n - 1.0)).exp();
        sigma  = sigma.clamp(1e-10, 1e3);

        if sigma < cfg.tol { break; }
    }
    best_x
}

// ─── Zweistufiger Refinement-Dispatcher ─────────────────────────────────────

/// Vollständiges Refinement: Nelder-Mead gefolgt von CMA-ES.
/// Wird für die initiale Population und Elite eingesetzt.
pub fn refine_constants(
    expr:    &Expr,
    reality: &dyn Reality,
    target:  &[f64],
    eval:    &EvalCfg,
    fk:      FitnessKind,
    nm_cfg:  &RefinementCfg,
    cma_cfg: &CmaEsCfg,
) -> Expr {
    use crate::mee::mod_core::expr_const_vector;

    let params0 = expr_const_vector(expr);
    if params0.is_empty() { return expr.clone(); }

    let params1 = if nm_cfg.enable {
        nelder_mead(params0.clone(), expr, reality, target, eval, fk, nm_cfg)
    } else {
        params0
    };

    let params2 = if cma_cfg.enable {
        cma_es(params1.clone(), expr, reality, target, eval, fk, cma_cfg, nm_cfg)
    } else {
        params1
    };

    expr_with_params(expr, &params2)
}

/// Warmes Refinement für Kinder-Kandidaten: ausschließlich Nelder-Mead, kein CMA-ES.
/// Neue Strukturen erhalten so eine schnelle aber günstige Konstanten-Optimierung,
/// bevor sie im nächsten Generations-Turnier gegen die vollständig polierte Elite
/// antreten. Dies schützt strukturelle Vielfalt vor verfrühter Elimination.
pub fn refine_constants_warm(
    expr:    &Expr,
    reality: &dyn Reality,
    target:  &[f64],
    eval:    &EvalCfg,
    fk:      FitnessKind,
    nm_cfg:  &RefinementCfg,
) -> Expr {
    use crate::mee::mod_core::expr_const_vector;

    let params0 = expr_const_vector(expr);
    if params0.is_empty() { return expr.clone(); }

    if !nm_cfg.enable { return expr.clone(); }

    let params1 = nelder_mead(params0, expr, reality, target, eval, fk, nm_cfg);
    expr_with_params(expr, &params1)
}
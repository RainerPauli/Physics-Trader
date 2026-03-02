//! # MEE – Mathematical Evolution Engine
//! Allianz-Version: v3.12.6 [ULTIMATE-ORDINAL-INTEGRITY]

pub mod ast;
pub mod mod_core;
pub mod optimizer;
pub mod pep;
pub mod registry;

pub use ast::{Composer, ComposerCfg, Context, EvalCfg, Expr};
pub use mod_core::{
    Candidate, FitnessKindCfg, KnowledgeCfg, PruneCfg,
    Reality, SimpleReality,
    fitness_kind_from, fitness_series, knowledge_update,
    expr_tree_size,
};
pub use optimizer::{CmaEsCfg, RefinementCfg};

use crate::mee::mod_core;
pub use pep::{PEPRatios, test_pep_iterative_precision};
pub use registry::RegistryReport;

use serde::{Deserialize, Serialize};
use rand::{rngs::StdRng, Rng, SeedableRng};
use rayon::prelude::*; 
use std::io::Write;

#[derive(Clone, Serialize, Deserialize)]
pub struct EngineCfg {
    pub seed:          u64,
    pub population:    usize,
    pub generations:   usize,
    pub elite:         usize,
    pub composer:      ComposerCfg,
    pub eval:          EvalCfg,
    pub fitness:       FitnessKindCfg,
    pub knowledge:     KnowledgeCfg,
    pub prune:         PruneCfg,
    pub refine:        RefinementCfg,
    pub cma:           CmaEsCfg,
    pub pep_precision: f64,
}

impl Default for EngineCfg {
    fn default() -> Self {
        Self {
            seed:          42,
            population:    128,
            generations:   25,
            elite:         8,
            composer:      ComposerCfg::default(),
            eval:          EvalCfg::default(),
            fitness:       FitnessKindCfg { kind: "corr".into() },
            knowledge:     KnowledgeCfg::default(),
            prune:         PruneCfg { min_retention: 0.15, max_keep: 256 },
            refine:        RefinementCfg::default(),
            cma:           CmaEsCfg::default(),
            pep_precision: 1e-9,
        }
    }
}

pub struct MEE {
    pub cfg:      EngineCfg,
    pub composer: Composer,
    pub rng:      StdRng,
    pub memories: Vec<Candidate>,
}

/// Garantierte Total-Order für f64 (Panik-sicher)
fn cmp_f64(a: f64, b: f64) -> std::cmp::Ordering {
    if a < b { std::cmp::Ordering::Less }
    else if a > b { std::cmp::Ordering::Greater }
    else if a == b { std::cmp::Ordering::Equal }
    else {
        // Falls NaN involviert sind, sortieren wir sie nach hinten
        a.is_nan().cmp(&b.is_nan())
    }
}

impl MEE {
    pub fn new(cfg: EngineCfg) -> Self {
        Self {
            rng:      StdRng::seed_from_u64(cfg.seed),
            composer: Composer::new(cfg.pep_precision),
            cfg,
            memories: Vec::new(),
        }
    }

    pub fn propose_population(&mut self) -> Vec<Expr> {
        (0..self.cfg.population)
            .map(|_| {
                self.composer.random_expr(&mut self.rng, self.composer.cfg.max_depth)
            })
            .collect()
    }

    pub fn evaluate_series(
        &self,
        expr:    &Expr,
        reality: &dyn Reality,
        target:  &[f64],
    ) -> f64 {
        let n   = reality.len().min(target.len());
        let mut pred = Vec::with_capacity(n);
        let mut ctx  = Context::<'_> { vars: reality.series(), t: 0 };
        for t in 0..n {
            ctx.t = t;
            let v = expr.eval(&ctx, &self.cfg.eval, 0).unwrap_or(0.0);
            pred.push(if v.is_finite() && !v.is_nan() { v } else { 0.0 });
        }
        let series = reality.series();
        let raw = fitness_series(&pred, target, fitness_kind_from(&self.cfg.fitness), &series);

        // Komplexitätsstrafe (Occam-Regularisierung):
        // Verhindert, dass tiefe Bäume mit vielen Konstanten kurze Trainingszeitreihen
        // perfekt interpolieren und dadurch strukturell neue Kinder verdrängen.
        // Strafe wächst linear mit Knotenanzahl, Skalierung so gewählt, dass ein
        // Baum mit 20 Knoten ~1% Fitness verliert — spürbar aber nicht dominierend.
        let tree_nodes = mod_core::expr_tree_size(expr) as f64;
        let complexity_penalty = (tree_nodes - 5.0).max(0.0) * 0.0005;

        raw - complexity_penalty
    }

    fn refine_candidate(
        &self,
        expr:    &Expr,
        reality: &dyn Reality,
        target:  &[f64],
    ) -> Expr {
        optimizer::refine_constants(
            expr,
            reality,
            target,
            &self.cfg.eval,
            fitness_kind_from(&self.cfg.fitness),
            &self.cfg.refine,
            &self.cfg.cma,
        )
    }

    /// Leichtes Refinement für neue Kinder: nur Nelder-Mead, kein CMA-ES.
    /// Gibt neuen Strukturen Healing-Zeit, bevor sie gegen die polierte Elite antreten.
    fn refine_candidate_warm(
        &self,
        expr:    &Expr,
        reality: &dyn Reality,
        target:  &[f64],
    ) -> Expr {
        optimizer::refine_constants_warm(
            expr,
            reality,
            target,
            &self.cfg.eval,
            fitness_kind_from(&self.cfg.fitness),
            &self.cfg.refine,
        )
    }

    pub fn evolve(
        &mut self,
        reality:    &(dyn Reality + Sync),
        target:     &[f64],
        price_hist: &[f64],
    ) -> Candidate {
        println!("    ⏳ Starte parallele MEE-Kybernetik (Kerne: {})...", rayon::current_num_threads());
        
        let mut pop: Vec<Candidate> = self
            .propose_population()
            .into_par_iter() 
            .map(|e| {
                let e_ref = self.refine_candidate(&e, reality, target);
                let fit   = self.evaluate_series(&e_ref, reality, target);
                Candidate { expr: e_ref, fitness: fit, score: fit, k: 0.5, retention: 0.5 }
            })
            .collect();

        let mut best = pop[0].clone();

        for gen in 0..self.cfg.generations {
            pop.sort_by(|a, b| cmp_f64(b.fitness, a.fitness));

            if pop[0].fitness > best.fitness { best = pop[0].clone(); }

            let progress = ((gen as f64 / self.cfg.generations as f64) * 20.0) as usize;
            let bar = "█".repeat(progress) + &"░".repeat(20 - progress);
            print!("\r    🧬 Evolution [{}] Gen {}/{} | Best Fit: {:.4} ", 
                bar, gen + 1, self.cfg.generations, best.fitness);
            let _ = std::io::stdout().flush();

            for (rank, c) in pop.iter_mut().take(self.cfg.elite).enumerate() {
                let q = c.fitness.abs();
                let v = ((self.cfg.elite - rank) as f64) / (self.cfg.elite as f64);
                c.k = knowledge_update(
                    c.k, self.cfg.knowledge.alpha, self.cfg.knowledge.beta,
                    self.cfg.knowledge.gamma, q, v, 0.0, self.cfg.knowledge.age_scale, 0.0,
                ).clamp(0.0, 1.0);
                
                // Score und Retention bereinigen
                c.score = (c.score * 0.9 + c.fitness * 0.1).clamp(-1e9, 1e9);
                let ret_val = 1.0 / (1.0 + (-3.0 * (c.k + 0.5 * c.fitness)).exp());
                c.retention = if ret_val.is_finite() { ret_val.clamp(0.0, 1.0) } else { 0.5 };
            }

            let elite_clones: Vec<Candidate> = pop.iter().take(self.cfg.elite).cloned().collect();
            let mut next: Vec<Candidate> = elite_clones.clone();
            let needed = self.cfg.population - self.cfg.elite;
            let thread_seeds: Vec<u64> = (0..needed).map(|_| self.rng.gen()).collect();

            let mut children: Vec<Candidate> = thread_seeds
                .into_par_iter()
                .map(|seed| {
                    let mut local_rng = StdRng::seed_from_u64(seed);

                    // Tournament Selection: Turniersieger als Eltern.
                    // Zieht k Kandidaten und wählt den Fittesten — bevorzugt
                    // qualitativ hochwertige Eltern ohne die schwachen zu eliminieren.
                    let tournament_k = (elite_clones.len() / 2).max(2).min(elite_clones.len());
                    let parent_a = {
                        let mut best_idx = local_rng.gen_range(0..elite_clones.len());
                        for _ in 1..tournament_k {
                            let idx = local_rng.gen_range(0..elite_clones.len());
                            if elite_clones[idx].fitness > elite_clones[best_idx].fitness {
                                best_idx = idx;
                            }
                        }
                        &elite_clones[best_idx]
                    };
                    let parent_b = {
                        let mut best_idx = local_rng.gen_range(0..elite_clones.len());
                        for _ in 1..tournament_k {
                            let idx = local_rng.gen_range(0..elite_clones.len());
                            if elite_clones[idx].fitness > elite_clones[best_idx].fitness {
                                best_idx = idx;
                            }
                        }
                        &elite_clones[best_idx]
                    };
                    
                    let mut child_expr = if local_rng.gen_bool(self.composer.cfg.crossover_rate) {
                        self.composer.crossover(&parent_a.expr, &parent_b.expr, &mut local_rng)
                    } else {
                        parent_a.expr.clone()
                    };

                    if local_rng.gen_bool(self.composer.cfg.mutation_rate) {
                        child_expr = self.composer.mutate(&child_expr, &mut local_rng, self.composer.cfg.max_depth);
                    }

                    let child_ref = self.refine_candidate_warm(&child_expr, reality, target);
                    let fit       = self.evaluate_series(&child_ref, reality, target);
                    
                    Candidate { expr: child_ref, fitness: fit, score: fit, k: 0.5, retention: 0.5 }
                })
                .collect();

            next.append(&mut children);
            pop = next;
        }

        println!("\r    ✅ Evolution [████████████████████] Abgeschlossen!        ");

        let empty_f: Vec<f64> = Vec::new();
        let empty_u: Vec<u8>  = Vec::new();
        let report = RegistryReport::compute(
            price_hist, &empty_f, &empty_f, &empty_f, &empty_f,
            &empty_f, &empty_f, &empty_f, &empty_f, 0.0, &empty_f, &empty_u, 25.0, 300_000.0,
        );
        report.log();

        pop.sort_by(|a, b| cmp_f64(b.fitness, a.fitness));
        for c in pop.into_iter().take(self.cfg.elite) {
            self.memories.push(c);
        }
        self.prune_memories();

        let top3 = self.export_topk(3);
        for (i, c) in top3.iter().enumerate() {
            println!("    🏅 Memory #{}: fit={:.4} score={:.4} k={:.3}", i + 1, c.fitness, c.score, c.k);
        }

        best
    }

    pub fn prune_memories(&mut self) {
        self.memories.sort_by(|a, b| cmp_f64(b.retention, a.retention));
        self.memories.retain(|c| c.retention >= self.cfg.prune.min_retention);
        if self.memories.len() > self.cfg.prune.max_keep {
            self.memories.truncate(self.cfg.prune.max_keep);
        }
    }

    pub fn export_topk(&self, k: usize) -> Vec<Candidate> {
        let mut v = self.memories.clone();
        v.sort_by(|a, b| {
            let cf = cmp_f64(b.fitness, a.fitness);
            if cf == std::cmp::Ordering::Equal {
                cmp_f64(b.score, a.score)
            } else {
                cf
            }
        });
        v.truncate(k);
        v
    }
}
/// PEP – Phi · Euler · Pi
///
/// Alle drei Konstanten werden iterativ berechnet (keine std::f64::consts-Abkürzung),
/// sodass die gewünschte Präzision steuerbar und nachvollziehbar bleibt.
///
/// Nutzungsübersicht:
///   `PEPRatios::new(prec).all_ratios()` → `PEPRatioResults`
///   `pep::test_pep_iterative_precision(prec)` → Diagnose-Log in main

// ─── Iterativer Kern ────────────────────────────────────────────────────────

pub struct PEPIterative {
    pub precision_target: f64,
}

impl PEPIterative {
    pub fn new(precision: f64) -> Self {
        Self { precision_target: precision }
    }

    /// π nach der Machin-Formel:  π = 4 · (4·arctan(1/5) − arctan(1/239))
    pub fn pi_machin(&self) -> f64 {
        let arctan_1_5   = self.arctan_series(1.0_f64 / 5.0);
        let arctan_1_239 = self.arctan_series(1.0_f64 / 239.0);
        4.0 * (4.0 * arctan_1_5 - arctan_1_239)
    }

    fn arctan_series(&self, x: f64) -> f64 {
        let mut result = 0.0;
        let mut term   = x;
        let mut n      = 1.0;
        let x_sq       = x * x;
        loop {
            let ct = term / n;
            result += ct;
            if ct.abs() < self.precision_target { break; }
            term *= -x_sq;
            n    += 2.0;
            if n > 10_000.0 { break; }
        }
        result
    }

    /// e nach der Euler-Reihe:  e = Σ 1/n!
    pub fn e_euler_series(&self) -> f64 {
        let mut e_approx  = 1.0;
        let mut factorial = 1.0;
        let mut n         = 1.0;
        loop {
            factorial *= n;
            let term = 1.0 / factorial;
            e_approx += term;
            if term < self.precision_target { break; }
            n += 1.0;
            if n > 100.0 { break; }
        }
        e_approx
    }

    /// φ über Fibonacci-Quotienten:  φ = lim F(n+1)/F(n)
    pub fn phi_fibonacci(&self) -> f64 {
        let mut a          = 1.0_f64;
        let mut b          = 1.0_f64;
        let mut prev_ratio = 1.0_f64;
        for _ in 0..1_000 {
            let next  = a + b;
            let ratio = next / b;
            if (ratio - prev_ratio).abs() < self.precision_target {
                return ratio;
            }
            prev_ratio = ratio;
            a = b;
            b = next;
        }
        prev_ratio
    }
}

// ─── Abgeleitete Verhältnisse ────────────────────────────────────────────────

pub struct PEPRatios {
    pep: PEPIterative,
}

impl PEPRatios {
    pub fn new(precision: f64) -> Self {
        Self { pep: PEPIterative::new(precision) }
    }

    pub fn pi_over_e(&self) -> f64 {
        self.pep.pi_machin() / self.pep.e_euler_series()
    }

    pub fn phi_squared_over_pi(&self) -> f64 {
        let phi = self.pep.phi_fibonacci();
        (phi * phi) / self.pep.pi_machin()
    }

    /// e^π / φ — wird in CMA-ES als harmonische Basisschrittweite verwendet.
    pub fn e_power_pi_over_phi(&self) -> f64 {
        self.pep.e_euler_series().powf(self.pep.pi_machin())
            / self.pep.phi_fibonacci()
    }

    /// √(φ·π) — wird in CMA-ES als zweiter Schrittweiten-Anker verwendet.
    pub fn sqrt_phi_times_pi(&self) -> f64 {
        (self.pep.phi_fibonacci() * self.pep.pi_machin()).sqrt()
    }

    pub fn all_ratios(&self) -> PEPRatioResults {
        PEPRatioResults {
            pi:                  self.pep.pi_machin(),
            e:                   self.pep.e_euler_series(),
            phi:                 self.pep.phi_fibonacci(),
            pi_over_e:           self.pi_over_e(),
            phi_squared_over_pi: self.phi_squared_over_pi(),
            e_power_pi_over_phi: self.e_power_pi_over_phi(),
            sqrt_phi_times_pi:   self.sqrt_phi_times_pi(),
        }
    }

    /// PDF Resonance v4.5: Resonanter Schwellwert für Fill-Rate-Simulation.
    /// Formel: (π/φ) / e  — gibt einen Wert nahe 0.7154 zurück.
    /// Wird als σ-Anker in CMA-ES verwendet: Signale unterhalb dieses Schwellwerts
    /// gelten als nicht resonant und werden gefiltert.
    pub fn pdf_resonance_threshold(&self) -> f64 {
        let pi  = self.pep.pi_machin();
        let phi = self.pep.phi_fibonacci();
        (pi / phi) / self.pep.e_euler_series()
    }
}

// ─── Ergebnis-Struct ────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct PEPRatioResults {
    pub pi:                  f64,
    pub e:                   f64,
    pub phi:                 f64,
    pub pi_over_e:           f64,
    pub phi_squared_over_pi: f64,
    /// e^π / φ  →  Harmonische Schrittweite σ₀ in CMA-ES.
    pub e_power_pi_over_phi: f64,
    /// √(φ·π)   →  Sekundärer Schrittweiten-Anker in CMA-ES.
    pub sqrt_phi_times_pi:   f64,
}

// ─── Diagnose (wird in main aufgerufen) ─────────────────────────────────────

pub fn test_pep_iterative_precision(precision: f64) {
    let ratios  = PEPRatios::new(precision);
    let results = ratios.all_ratios();
    let pdf_res = ratios.pdf_resonance_threshold();
    println!(
        "🔬 PEP Präzisions-Check (Ziel: {:.2e})\n   \
         π = {:.10}  |  Fehler: {:.2e}\n   \
         e = {:.10}  |  Fehler: {:.2e}\n   \
         φ = {:.10}  |  Fehler: {:.2e}\n   \
         e^π/φ = {:.6}  |  √(φ·π) = {:.6}\n   \
         PDF-Resonanz σ-Anker = {:.6}  (Signal-Filter < σ wird verworfen)",
        precision,
        results.pi,
        (results.pi - std::f64::consts::PI).abs(),
        results.e,
        (results.e - std::f64::consts::E).abs(),
        results.phi,
        (results.phi - 1.618_033_988_749_895_f64).abs(),
        results.e_power_pi_over_phi,
        results.sqrt_phi_times_pi,
        pdf_res,
    );
}
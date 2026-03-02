/// CSV-Audit-Logger für die thermodynamische Signal-Analyse.
/// Schreibt alle kybernetischen Metriken und Trade-Ergebnisse lückenlos mit.
/// Nutzt ausschließlich die Rust-Standardbibliothek; kein externer Crate nötig.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

pub struct CsvAuditLogger {
    file: std::fs::File,
}

impl CsvAuditLogger {
    /// Initialisiert den Logger. Wenn die Datei nicht existiert, wird sie erstellt
    /// und der CSV-Header für die spätere Analyse geschrieben.
    pub fn new(filepath: &str) -> io::Result<Self> {
        let path = Path::new(filepath);
        let file_exists = path.exists();

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;

        if !file_exists {
            writeln!(
                file,
                "timestamp_exit,symbol,direction,pnl_usd,pnl_percent,balance,exit_reason,hold_time_ms,\
entry_gate,entry_mrp,entry_entropy,entry_harmony,entry_ghost,entry_spread,entry_oi,entry_funding,entry_kyb,entry_liq,entry_vel,\
exit_gate,exit_mrp,exit_entropy,exit_harmony,exit_ghost,exit_spread,exit_oi,exit_funding,exit_kyb,exit_liq,exit_vel"
            )?;
            file.flush()?;
        }

        Ok(Self { file })
    }

    /// Schreibt einen kompletten Trade-Zyklus (Entry- und Exit-Physik) in die CSV-Datei.
    /// Nach jedem Schreibvorgang wird sofort geflusht, damit bei einem Absturz
    /// keine Messdaten verloren gehen.
    #[allow(clippy::too_many_arguments)]
    pub fn log_trade(
        &mut self,
        timestamp_exit: i64,
        symbol:         &str,
        direction:      &str,
        pnl_usd:        f64,
        pnl_percent:    f64,
        balance:        f64,
        exit_reason:    &str,
        hold_time_ms:   i64,
        // Entry Physik-Snapshot
        entry_gate:     f64,
        entry_mrp:      f64,
        entry_entropy:  f64,
        entry_harmony:  f64,
        entry_ghost:    f64,
        entry_spread:   f64,
        entry_oi:       f64,
        entry_funding:  f64,
        entry_kyb:      f64,
        entry_liq:      f64,
        entry_vel:      f64,
        // Exit Physik-Snapshot
        exit_gate:      f64,
        exit_mrp:       f64,
        exit_entropy:   f64,
        exit_harmony:   f64,
        exit_ghost:     f64,
        exit_spread:    f64,
        exit_oi:        f64,
        exit_funding:   f64,
        exit_kyb:       f64,
        exit_liq:       f64,
        exit_vel:       f64,
    ) -> io::Result<()> {
        // Kommas im exit_reason durch Semikolon ersetzen, damit die CSV-Struktur erhalten bleibt
        let reason_safe = exit_reason.replace(',', ";");

        writeln!(
            self.file,
            "{},{},{},{:.4},{:.4},{:.4},{},{},\
{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},\
{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}",
            timestamp_exit, symbol, direction,
            pnl_usd, pnl_percent, balance,
            reason_safe, hold_time_ms,
            entry_gate, entry_mrp, entry_entropy, entry_harmony, entry_ghost,
            entry_spread, entry_oi, entry_funding, entry_kyb, entry_liq, entry_vel,
            exit_gate, exit_mrp, exit_entropy, exit_harmony, exit_ghost,
            exit_spread, exit_oi, exit_funding, exit_kyb, exit_liq, exit_vel,
        )?;
        self.file.flush()?;
        Ok(())
    }
}
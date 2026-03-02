// researcher/src/timestamp.rs
// 🛡️ ZENTRALE TIMESTAMP-VALIDIERUNG

use anyhow::{Result, Context};
use tracing::warn;
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximaler Replay-Horizont für Trades: 30 Minuten.
pub const REPLAY_HORIZON_MS: i64 = 1_800_000;

/// Maximale Zukunfts-Toleranz: 5 Sekunden (Uhren-Jitter).
pub const FUTURE_TOLERANCE_MS: i64 = 5_000;

/// Maximaler Drift für gecachte L2-Snapshots: 6 Stunden.
pub const DRIFT_THRESHOLD_CACHED_MS: i64 = 21_600_000;

/// Datenquelle bestimmt die Validierungslogik.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DataSource {
    /// L2-Orderbuch-Snapshots: Timestamp kann gecacht/verzögert sein.
    L2Snapshot,
    /// Trades: historische Timestamps durch Replay-Buffer sind normal.
    Live,
}

/// Rückgabewert der Validierung.
#[derive(Debug)]
pub enum ValidationResult {
    /// Timestamp ist valide – enthält den zu verwendenden Timestamp.
    Valid(i64),
    /// Datensatz liegt außerhalb des Forschungshorizonts – verwerfen.
    Stale,
}

pub struct TimestampValidator {
    symbol: String,
}

impl TimestampValidator {
    pub fn new(symbol: &str) -> Self {
        Self {
            symbol: symbol.to_string(),
        }
    }

    pub fn validate_hl_timestamp(
        &mut self,
        hl_ts: i64,
        source: DataSource,
    ) -> Result<ValidationResult> {
        if hl_ts < 1_000_000_000_000i64 {
            warn!(
                "⚠️ Timestamp könnte in Sekunden sein: {} (Symbol: {})",
                hl_ts, self.symbol
            );
            return Ok(ValidationResult::Valid(hl_ts * 1000));
        }

        let system_ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("SystemTime failed")?
            .as_millis() as i64;

        match source {
            DataSource::Live => {
                if hl_ts > system_ts + FUTURE_TOLERANCE_MS {
                    warn!(
                        "⚠️ Timestamp in der Zukunft: {}ms ahead (Symbol: {})",
                        hl_ts - system_ts,
                        self.symbol
                    );
                    return Ok(ValidationResult::Stale);
                }
                if hl_ts < system_ts - REPLAY_HORIZON_MS {
                    return Ok(ValidationResult::Stale);
                }
            }
            DataSource::L2Snapshot => {
                if hl_ts > system_ts + FUTURE_TOLERANCE_MS {
                    warn!(
                        "⚠️ L2-Timestamp in der Zukunft: {}ms ahead (Symbol: {})",
                        hl_ts - system_ts,
                        self.symbol
                    );
                    return Ok(ValidationResult::Stale);
                }
                if hl_ts < system_ts - DRIFT_THRESHOLD_CACHED_MS {
                    return Ok(ValidationResult::Valid(system_ts));
                }
            }
        }

        Ok(ValidationResult::Valid(hl_ts))
    }

    pub fn to_iso_string(ts: i64) -> String {
        let secs = ts / 1000;
        let millis = ts % 1000;
        let datetime = chrono::DateTime::from_timestamp(secs, 0).unwrap_or_default();
        format!("{}.{:03}Z", datetime.format("%Y-%m-%dT%H:%M:%S"), millis.abs())
    }
}

impl Default for TimestampValidator {
    fn default() -> Self {
        Self::new("UNKNOWN")
    }
}

// researcher/src/config.rs
// 🛡️ THE ALLIANCE - Konfiguration v1.0.0

use std::path::PathBuf;

pub const DATA_DIR: &str = "data";
pub const UPPER_PRICE_LIMIT: f64 = 1_000_000.0; // Erhöht für BTC/ETH/HYPE
pub const OFI_HEARTBEAT_MS: u64 = 60_000;
pub const CSV_FLUSH_SECS: u64 = 5;
pub const WATCHDOG_STALE_SECS: u64 = 30;
pub const EPSILON: f64 = 1e-9;

pub fn get_data_dir() -> PathBuf {
    PathBuf::from(DATA_DIR)
}

pub fn get_db_path() -> PathBuf {
    get_data_dir().join("allianz_research_v2.db")
}

pub fn get_profile_dir() -> PathBuf {
    get_data_dir().join("coin_profiles")
}
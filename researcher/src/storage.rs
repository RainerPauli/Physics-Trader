// researcher/src/storage.rs
// 🛡️ THE ALLIANCE - Storage Layer v3.1.0 [GROUND TRUTH]
// Status: FULL FILE | COMPLETE | NO-SHORTCUTS

use rusqlite::{params, params_from_iter, types::Value, Connection};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;
use crate::config::{get_data_dir, get_db_path, get_profile_dir};
use crate::types::CoinProfile;
use tracing::{info, error};

pub struct Storage {
    pub conn: Connection,
    pub csv_l2: BufWriter<std::fs::File>,
    pub csv_tr: BufWriter<std::fs::File>,
    pub csv_ctx: BufWriter<std::fs::File>,
    last_mid_prices: HashMap<String, f64>,
    last_hb_timestamps: HashMap<String, i64>,
}

impl Storage {
    pub fn init() -> anyhow::Result<Self> {
        let data_dir = get_data_dir();
        fs::create_dir_all(&data_dir)?;
        fs::create_dir_all(get_profile_dir())?;

        let db_path = get_db_path();
        
        // 🔥 DIE ABSOLUTE WAHRHEIT
        let abs_db = std::fs::canonicalize(&data_dir)?.join("allianz_research_v2.db");
        let display_path = abs_db.to_string_lossy().replace("\\\\?\\", "");
        info!("📍 ALLIANZ-HAUPTSPEICHER: {}", display_path);
        let conn = Connection::open(&db_path)?;
        Self::init_schema(&conn)?;

        let csv_l2 = Self::init_csv(&data_dir, "l2_book_deep.csv", &Self::l2_header())?;
        let csv_tr = Self::init_csv(&data_dir, "trades_raw.csv", "timestamp,symbol,side,price,size,trade_id")?;
        let csv_ctx = Self::init_csv(&data_dir, "context_raw.csv", "timestamp,symbol,oracle_px,funding,open_interest,day_vlm")?;

        Ok(Self { 
            conn, csv_l2, csv_tr, csv_ctx,
            last_mid_prices: HashMap::new(),
            last_hb_timestamps: HashMap::new(),
        })
    }

    fn init_schema(conn: &Connection) -> anyhow::Result<()> {
        let mut schema = String::from(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS profiles (
                 symbol TEXT PRIMARY KEY,
                 data BLOB NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS l2_book_deep (
                 timestamp INTEGER, symbol TEXT, mid REAL, spread_bps REAL,
                 ofi REAL, absorption REAL, is_heartbeat INTEGER",
        );
        for i in 1..=20 { schema.push_str(&format!(", b{}_px REAL, b{}_sz REAL", i, i)); }
        for i in 1..=20 { schema.push_str(&format!(", a{}_px REAL, a{}_sz REAL", i, i)); }
        schema.push_str("); CREATE TABLE IF NOT EXISTS trades_raw (timestamp INTEGER, symbol TEXT, side TEXT, price REAL, size REAL, trade_id TEXT); 
                           CREATE TABLE IF NOT EXISTS context_raw (timestamp INTEGER, symbol TEXT, oracle_px REAL, funding REAL, open_interest REAL, day_vlm REAL);
                           CREATE TABLE IF NOT EXISTS bot_executions (timestamp INTEGER, symbol TEXT, order_side TEXT, limit_price REAL, size REAL, was_filled INTEGER, fill_latency_ms INTEGER);");
        conn.execute_batch(&schema)?;
        Ok(())
    }

    pub fn save_profile_blob(&self, profile: &CoinProfile) -> anyhow::Result<bool> {
        // RAW-DNA: Wir speichern alles, was in die DB kommt (Score >= 0.0)
        if profile.microstructure_features.mee_score < 0.0 {
            return Ok(false); 
        }

        let config = bincode::config::standard();
        let binary_data = bincode::serde::encode_to_vec(profile, config)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64;

        // 1. JSON Backup (Zuerst, damit wir sehen, dass er arbeitet)
        let json_path = get_profile_dir().join(format!("{}_profile.json", profile.symbol));
        let json_data = serde_json::to_string_pretty(profile)?;
        fs::write(json_path, json_data)?;

        // 2. DB Transaktion mit explizitem COMMIT
        self.conn.execute("BEGIN IMMEDIATE", [])?;
        let res = self.conn.execute(
            "INSERT INTO profiles (symbol, data, updated_at) 
             VALUES (?1, ?2, ?3) 
             ON CONFLICT(symbol) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
            params![profile.symbol, binary_data, now],
        );

        match res {
            Ok(_) => {
                self.conn.execute("COMMIT", [])?;
                Ok(true)
            },
            Err(e) => {
                let _ = self.conn.execute("ROLLBACK", []);
                error!("❌ DB-FEHLER: {}", e);
                Err(anyhow::anyhow!(e))
            }
        }
    }

    fn init_csv(dir: &Path, name: &str, header: &str) -> anyhow::Result<BufWriter<std::fs::File>> {
        let path = dir.join(name);
        if !path.exists() { let mut f = fs::File::create(&path)?; writeln!(f, "{}", header)?; }
        let file = OpenOptions::new().append(true).open(&path)?;
        Ok(BufWriter::new(file))
    }

    fn l2_header() -> String {
        let mut hdr = String::from("timestamp,symbol,mid,spread_bps,ofi,absorption,is_heartbeat");
        for i in 1..=20 { hdr.push_str(&format!(",b{}_px,b{}_sz", i, i)); }
        for i in 1..=20 { hdr.push_str(&format!(",a{}_px,a{}_sz", i, i)); }
        hdr
    }

    pub fn write_l2(&mut self, ts: i64, symbol: &str, mid: f64, spread: f64, ofi: f64, absorption: f64, is_hb: i32, bids: &[(f64, f64)], asks: &[(f64, f64)]) -> anyhow::Result<()> {
        let last_p = self.last_mid_prices.get(symbol).cloned().unwrap_or(0.0);
        let last_hb = self.last_hb_timestamps.get(symbol).cloned().unwrap_or(0);
        let delta = (mid - last_p).abs() / last_p.max(1e-9);
        let is_significant = delta > 0.00001;
        let force_hb = (ts - last_hb) >= 10_000;

        if !is_significant && !force_hb && is_hb == 0 { return Ok(()); }
        
        self.last_mid_prices.insert(symbol.to_string(), mid);
        if force_hb || is_hb == 1 { self.last_hb_timestamps.insert(symbol.to_string(), ts); }

        let mut p_vec: Vec<Value> = vec![ts.into(), symbol.to_owned().into(), mid.into(), spread.into(), ofi.into(), absorption.into(), (if force_hb { 1 } else { is_hb }).into()];
        for i in 0..20 {
            let (p, s) = bids.get(i).copied().unwrap_or((0.0, 0.0));
            p_vec.push(p.into()); p_vec.push(s.into());
        }
        for i in 0..20 {
            let (p, s) = asks.get(i).copied().unwrap_or((0.0, 0.0));
            p_vec.push(p.into()); p_vec.push(s.into());
        }
        
        let placeholders = vec!["?"; 87].join(",");
        self.conn.execute(&format!("INSERT INTO l2_book_deep VALUES ({})", placeholders), params_from_iter(p_vec))?;

        if is_significant || force_hb {
            let mut row = format!("{},{},{:.8},{:.4},{:.6},{:.4},{}", ts, symbol, mid, spread, ofi, absorption, if force_hb { 1 } else { is_hb });
            for i in 0..20 {
                let (p, s) = bids.get(i).copied().unwrap_or((0.0, 0.0));
                row.push_str(&format!(",{:.8},{:.4}", p, s));
            }
            for i in 0..20 {
                let (p, s) = asks.get(i).copied().unwrap_or((0.0, 0.0));
                row.push_str(&format!(",{:.8},{:.4}", p, s));
            }
            writeln!(self.csv_l2, "{}", row)?;
        }
        Ok(())
    }

    pub fn write_trade(&mut self, ts: i64, symbol: &str, side: &str, price: f64, size: f64) -> anyhow::Result<()> {
        self.conn.execute("INSERT INTO trades_raw (timestamp, symbol, side, price, size, trade_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![ts, symbol, side, price, size, "N/A"])?;
        writeln!(self.csv_tr, "{},{},{},{:.8},{:.4},N/A", ts, symbol, side, price, size)?;
        Ok(())
    }

    pub fn write_ctx(&mut self, ts: i64, symbol: &str, oracle_px: f64, funding: f64, oi: f64, day_vlm: f64) -> anyhow::Result<()> {
        self.conn.execute("INSERT INTO context_raw (timestamp, symbol, oracle_px, funding, open_interest, day_vlm) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![ts, symbol, oracle_px, funding, oi, day_vlm])?;
        writeln!(self.csv_ctx, "{},{},{:.8},{:.6},{:.2},{:.2}", ts, symbol, oracle_px, funding, oi, day_vlm)?;
        Ok(())
    }

    pub fn get_l2_counts(&self) -> HashMap<String, u64> {
        let mut counts = HashMap::new();
        let mut stmt = match self.conn.prepare("SELECT symbol, COUNT(*) FROM l2_book_deep GROUP BY symbol") {
            Ok(s) => s,
            Err(_) => return counts,
        };
        let _ = stmt.query_map([], |row| {
            let symbol: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            counts.insert(symbol, count as u64);
            Ok(())
        }).and_then(|iter| {
            for item in iter { let _ = item; }
            Ok(())
        });
        counts
    }

    pub fn restored_counts(&self) -> (u64, u64, u64) {
        let trades = self.conn.query_row("SELECT COUNT(*) FROM trades_raw", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64;
        let l2 = self.conn.query_row("SELECT COUNT(*) FROM l2_book_deep", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64;
        let ctx = self.conn.query_row("SELECT COUNT(*) FROM context_raw", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64;
        (trades, l2, ctx)
    }

    pub fn flush(&mut self) -> anyhow::Result<()> {
        let _ = self.csv_l2.flush();
        let _ = self.csv_tr.flush();
        let _ = self.csv_ctx.flush();
        Ok(())
    }
}
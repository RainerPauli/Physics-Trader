// researcher/src/handlers.rs
// 🛡️ THE ALLIANCE - Event Handler v1.0.0

use rust_decimal::prelude::ToPrimitive;
use tracing::warn;

use crate::config::EPSILON;
use crate::state::{AppState, CtxState, L2State};
use crate::storage::Storage;
use crate::timestamp::{DataSource, ValidationResult};
use crate::ws_asset_ctx::ContextEvent;
use crate::ws_l2book::L2BookEvent;
use crate::ws_trades::TradeWsEvent;
use crate::QuantumAnalyzer;

pub struct Handlers {
    pub analyzer: QuantumAnalyzer,
}

impl Handlers {
    pub fn new() -> Self {
        Self {
            analyzer: QuantumAnalyzer::new(1000.0),
        }
    }

    // -------------------------------------------------------------------------
    // L2 BOOK
    // -------------------------------------------------------------------------
    pub fn process_l2(
        &mut self,
        event: L2BookEvent,
        state: &mut AppState,
        storage: &mut Storage,
    ) -> anyhow::Result<()> {
        let L2BookEvent::Snapshot(snap, _raw_json) = event;
        if snap.bids.is_empty() || snap.asks.is_empty() {
            return Ok(());
        }

        let b1_px = snap.bids[0].price.to_f64().unwrap_or(0.0);
        let a1_px = snap.asks[0].price.to_f64().unwrap_or(0.0);
        let b1_sz = snap.bids[0].size.to_f64().unwrap_or(0.0);
        let a1_sz = snap.asks[0].size.to_f64().unwrap_or(0.0);

        if b1_px <= 0.0 {
            return Ok(());
        }

        if let Some(validator) = state.validators.get_mut(&snap.symbol) {
            match validator.validate_hl_timestamp(snap.timestamp as i64, DataSource::L2Snapshot) {
                Ok(ValidationResult::Valid(_ts)) => {
                    if let Some(builder) = state.builders.get_mut(&snap.symbol) {
                        let mid = (a1_px + b1_px) / 2.0;
                        let spread_bps = if mid > EPSILON {
                            (a1_px - b1_px) / mid * 10000.0
                        } else {
                            0.0
                        };
                        builder.process_l2(spread_bps);
                    }
                }
                Ok(ValidationResult::Stale) => return Ok(()),
                Err(e) => {
                    warn!("⚠️ Timestamp-Validator Fehler für {}: {}", snap.symbol, e);
                    return Ok(());
                }
            }
        }

        let mid = (b1_px + a1_px) / 2.0;
        let spread = if mid > EPSILON {
            (a1_px - b1_px) / mid * 10000.0
        } else {
            0.0
        };

        let new_bids: Vec<(f64, f64)> = snap
            .bids
            .iter()
            .take(20)
            .map(|l| (l.price.to_f64().unwrap_or(0.0), l.size.to_f64().unwrap_or(0.0)))
            .collect();
        let new_asks: Vec<(f64, f64)> = snap
            .asks
            .iter()
            .take(20)
            .map(|l| (l.price.to_f64().unwrap_or(0.0), l.size.to_f64().unwrap_or(0.0)))
            .collect();

        if let Some(prev) = state.last_l2.get(&snap.symbol) {
            if prev.bids_snapshot == new_bids && prev.asks_snapshot == new_asks {
                return Ok(());
            }
        }

        let last_t = state
            .last_l2
            .get(&snap.symbol)
            .map(|s| s.last_written)
            .unwrap_or(snap.timestamp);
        let dt = (snap.timestamp.saturating_sub(last_t)).max(1) as f64;
        let ofi = self.analyzer.calculate_energy_state(b1_sz, a1_sz, dt);
        let absorption = self.analyzer.absorption_density(&snap);

        storage.write_l2(
            snap.timestamp as i64,
            &snap.symbol,
            mid,
            spread,
            ofi,
            absorption,
            0,
            &new_bids,
            &new_asks,
        )?;

        state.last_l2.insert(
            snap.symbol.clone(),
            L2State {
                b1_px,
                b1_sz,
                a1_px,
                a1_sz,
                last_written: snap.timestamp,
                bids_snapshot: new_bids,
                asks_snapshot: new_asks,
            },
        );
        state.count_l2 += 1;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // TRADES
    // -------------------------------------------------------------------------
    pub fn process_trades(
        &mut self,
        trades: Vec<TradeWsEvent>,
        state: &mut AppState,
        storage: &mut Storage,
    ) -> anyhow::Result<()> {
        for t in &trades {
            if let Some(validator) = state.validators.get_mut(&t.symbol) {
                match validator.validate_hl_timestamp(t.timestamp as i64, DataSource::Live) {
                    Ok(ValidationResult::Valid(ts)) => {
                        if let Some(builder) = state.builders.get_mut(&t.symbol) {
                            let size_usd =
                                t.size.to_f64().unwrap_or(0.0) * t.price.to_f64().unwrap_or(0.0);
                            builder.process_trade(ts, &format!("{:?}", t.side), size_usd);
                        }
                    }
                    Ok(ValidationResult::Stale) => continue,
                    Err(e) => {
                        warn!("⚠️ Timestamp-Validator Fehler für {}: {}", t.symbol, e);
                        continue;
                    }
                }
            }

            let price = t.price.to_f64().unwrap_or(0.0);
            let size = t.size.to_f64().unwrap_or(0.0);
            let side = format!("{:?}", t.side);
            storage.write_trade(t.timestamp as i64, &t.symbol, &side, price, size)?;
            state.count_tr += 1;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // CONTEXT
    // -------------------------------------------------------------------------
    pub fn process_ctx(
        &mut self,
        ctxs: Vec<ContextEvent>,
        state: &mut AppState,
        storage: &mut Storage,
    ) -> anyhow::Result<()> {
        for c in &ctxs {
            let oracle_px = c.oracle_px.to_f64().unwrap_or(0.0);
            let funding = c.funding_rate.to_f64().unwrap_or(0.0);
            let oi = c.open_interest.to_f64().unwrap_or(0.0);
            let day_vlm = c.day_base_vlm.to_f64().unwrap_or(0.0);

            if let Some(prev) = state.last_ctx.get(&c.symbol) {
                if (prev.oracle_px - oracle_px).abs() < f64::EPSILON
                    && (prev.funding_rate - funding).abs() < f64::EPSILON
                    && (prev.open_interest - oi).abs() < f64::EPSILON
                    && (prev.day_base_vlm - day_vlm).abs() < f64::EPSILON
                {
                    continue;
                }
            }

            state.last_ctx.insert(
                c.symbol.clone(),
                CtxState {
                    oracle_px,
                    funding_rate: funding,
                    open_interest: oi,
                    day_base_vlm: day_vlm,
                },
            );

            if let Some(builder) = state.builders.get_mut(&c.symbol) {
                builder.process_ctx_update(funding, oi);
            }

            storage.write_ctx(c.timestamp as i64, &c.symbol, oracle_px, funding, oi, day_vlm)?;
            state.count_ctx += 1;
        }
        Ok(())
    }
}
// researcher/src/state.rs
// 🛡️ THE ALLIANCE - State Management v1.0.0

use std::collections::HashMap;
use crate::timestamp::TimestampValidator;
use crate::profile_builder::ProfileBuilder;

#[derive(Clone)]
pub struct L2State {
    pub b1_px: f64,
    pub b1_sz: f64,
    pub a1_px: f64,
    pub a1_sz: f64,
    pub last_written: u64,
    pub bids_snapshot: Vec<(f64, f64)>,
    pub asks_snapshot: Vec<(f64, f64)>,
}

#[derive(Clone)]
pub struct CtxState {
    pub oracle_px: f64,
    pub funding_rate: f64,
    pub open_interest: f64,
    pub day_base_vlm: f64,
}

pub struct AppState {
    pub last_l2: HashMap<String, L2State>,
    pub last_ctx: HashMap<String, CtxState>,
    pub validators: HashMap<String, TimestampValidator>,
    pub builders: HashMap<String, ProfileBuilder>,
    pub count_l2: u64,
    pub count_l2_hb: u64,
    pub count_tr: u64,
    pub count_ctx: u64,
}

impl AppState {
    pub fn new(symbols: &[String]) -> Self {
        let mut validators = HashMap::new();
        let mut builders = HashMap::new();
        for symbol in symbols {
            validators.insert(symbol.clone(), TimestampValidator::new(symbol));
            builders.insert(symbol.clone(), ProfileBuilder::new(symbol.clone()));
        }
        Self {
            last_l2: HashMap::new(),
            last_ctx: HashMap::new(),
            validators,
            builders,
            count_l2: 0,
            count_l2_hb: 0,
            count_tr: 0,
            count_ctx: 0,
        }
    }
}
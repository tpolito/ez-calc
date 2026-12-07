//! Exchange rates. Base currency is USD.
//!
//! Rates are held in a shared table that can be refreshed in the background
//! (live fetching lands in a later phase); USD always works.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[derive(Clone, Default)]
pub struct Rates(Arc<RwLock<HashMap<String, f64>>>);

impl Rates {
    /// Set rates as "units of currency per 1 USD".
    pub fn set_per_usd(&self, rates: impl IntoIterator<Item = (String, f64)>) {
        let mut map = self.0.write().unwrap();
        map.clear();
        map.extend(rates);
    }
}

impl fend_core::ExchangeRateFnV2 for Rates {
    fn relative_to_base_currency(
        &self,
        currency: &str,
        _options: &fend_core::ExchangeRateFnV2Options,
    ) -> Result<f64, Box<dyn std::error::Error + Send + Sync + 'static>> {
        if currency == "USD" {
            return Ok(1.0);
        }
        self.0
            .read()
            .unwrap()
            .get(currency)
            // fend expects "units of this currency per 1 base unit".
            .copied()
            .ok_or_else(|| format!("no exchange rate for {currency}").into())
    }
}

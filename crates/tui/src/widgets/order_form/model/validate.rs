//! Order-form validation: turn the raw field strings into a venue-valid [`OrderRequest`], or record
//! per-field errors. Price/size go through the instrument's `base` tick/lot builders, so a rounded,
//! valid order is the only thing that can come out.

use base::Universe;

use crate::venue::{OrderRequest, OrderTif};
use crate::widgets::order_form::OrderFormState;

impl OrderFormState {
    /// Validate and build. On success returns the order; on failure marks the offending fields invalid,
    /// fills `self.errors`, and returns `None`.
    pub(crate) fn validate(&mut self, universe: &Universe) -> Option<OrderRequest> {
        self.errors_mut().clear();
        self.price_mut().set_valid();
        self.size_mut().set_valid();

        let coin = self.coin().value().to_string();
        let Some(instrument) = universe.instruments().iter().find(|i| i.coin() == coin).cloned() else {
            self.errors_mut().push(format!("{coin} not in universe"));
            return None;
        };

        let is_buy = self.side().value() == "BUY";
        let reduce_only = self.reduce_only().value() == "YES";
        let tif = match self.tif().value() {
            "ALO" => OrderTif::Alo,
            "GTC" => OrderTif::Gtc,
            _ => OrderTif::Ioc,
        };

        let px = match Self::parse_positive(self.price().value()) {
            Ok(raw) => match instrument.price(raw).nearest() {
                Ok(px) => Some(px),
                Err(e) => {
                    self.price_mut().set_invalid("invalid tick");
                    self.errors_mut().push(format!("price: {e}"));
                    None
                }
            },
            Err(msg) => {
                self.price_mut().set_invalid(msg);
                self.errors_mut().push(format!("price {msg}"));
                None
            }
        };

        let sz = match Self::parse_positive(self.size().value()) {
            Ok(raw) => match instrument.qty(raw).nearest() {
                Ok(sz) => Some(sz),
                Err(e) => {
                    self.size_mut().set_invalid("invalid lot");
                    self.errors_mut().push(format!("size: {e}"));
                    None
                }
            },
            Err(msg) => {
                self.size_mut().set_invalid(msg);
                self.errors_mut().push(format!("size {msg}"));
                None
            }
        };

        match (px, sz) {
            (Some(px), Some(sz)) => Some(OrderRequest::new(instrument, is_buy, px, sz, reduce_only, tif)),
            _ => None,
        }
    }

    /// Parse a strictly-positive finite number, or a short reason for the field marker.
    fn parse_positive(s: &str) -> Result<f64, &'static str> {
        let v: f64 = s.trim().parse().map_err(|_| "must be a number")?;
        if !v.is_finite() || v <= 0.0 {
            return Err("must be > 0");
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use crate::venue::{MockVenue, Venue};
    use crate::widgets::order_form::OrderFormState;

    #[test]
    fn valid_fields_build_a_rounded_order() {
        let venue = MockVenue::new();
        let universe = venue.universe();
        let mut state = OrderFormState::new(universe);
        state.next_field(); // → side
        state.next_field(); // → price
        "3000".chars().for_each(|c| state.input_char(c));
        state.next_field(); // → size
        "0.5".chars().for_each(|c| state.input_char(c));

        let order = state.validate(universe).expect("should validate");
        assert_eq!(order.instrument().coin(), "BTC");
        assert!(order.is_buy());
        assert_eq!(order.px().as_f64(), 3000.0);
        assert_eq!(order.sz().as_f64(), 0.5);
        assert!(state.errors().is_empty());
    }

    #[test]
    fn empty_price_fails_with_a_field_error() {
        let venue = MockVenue::new();
        let universe = venue.universe();
        let mut state = OrderFormState::new(universe);
        state.next_field(); // → side
        state.next_field(); // → price
        state.next_field(); // → size
        "0.5".chars().for_each(|c| state.input_char(c));

        assert!(state.validate(universe).is_none());
        assert!(!state.errors().is_empty());
        assert!(state.price().invalid().is_some());
    }
}

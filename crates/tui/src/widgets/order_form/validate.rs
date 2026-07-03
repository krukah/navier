//! Order-form validation: turn the raw field strings into a venue-valid [`OrderRequest`], or record
//! per-field errors. Price/size go through the instrument's `base` tick/lot builders, so a rounded,
//! valid order is the only thing that can come out.

use super::model::OrderFormState;
use crate::venue::{OrderRequest, OrderTif};
use base::Universe;

/// Validate and build. On success returns the order; on failure marks the offending fields invalid,
/// fills `state.errors`, and returns `None`.
pub(crate) fn validate(state: &mut OrderFormState, universe: &Universe) -> Option<OrderRequest> {
    state.errors.clear();
    state.price.set_valid();
    state.size.set_valid();

    let coin = state.coin.value().to_string();
    let Some(instrument) = universe
        .instruments()
        .iter()
        .find(|i| i.coin() == coin)
        .cloned()
    else {
        state.errors.push(format!("{coin} not in universe"));
        return None;
    };

    let is_buy = state.side.value() == "BUY";
    let reduce_only = state.reduce_only.value() == "YES";
    let tif = match state.tif.value() {
        "ALO" => OrderTif::Alo,
        "GTC" => OrderTif::Gtc,
        _ => OrderTif::Ioc,
    };

    let px = match parse_positive(state.price.value()) {
        Ok(raw) => match instrument.price(raw).nearest() {
            Ok(px) => Some(px),
            Err(e) => {
                state.price.set_invalid("invalid tick");
                state.errors.push(format!("price: {e}"));
                None
            }
        },
        Err(msg) => {
            state.price.set_invalid(msg);
            state.errors.push(format!("price {msg}"));
            None
        }
    };

    let sz = match parse_positive(state.size.value()) {
        Ok(raw) => match instrument.qty(raw).nearest() {
            Ok(sz) => Some(sz),
            Err(e) => {
                state.size.set_invalid("invalid lot");
                state.errors.push(format!("size: {e}"));
                None
            }
        },
        Err(msg) => {
            state.size.set_invalid(msg);
            state.errors.push(format!("size {msg}"));
            None
        }
    };

    match (px, sz) {
        (Some(px), Some(sz)) => Some(OrderRequest::new(
            instrument,
            is_buy,
            px,
            sz,
            reduce_only,
            tif,
        )),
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

#[cfg(test)]
mod tests {
    use super::super::model::OrderFormState;
    use super::super::transitions;
    use super::validate;
    use crate::venue::{MockVenue, Venue};

    /// Build a form on the mock universe with the cursor on the price field (Coin→Side→Price).
    fn form_on_price(universe: &base::Universe) -> OrderFormState {
        let mut state = OrderFormState::new(universe);
        transitions::next_field(&mut state);
        transitions::next_field(&mut state);
        state
    }

    fn typed(state: &mut OrderFormState, text: &str) {
        for c in text.chars() {
            transitions::input_char(state, c);
        }
    }

    #[test]
    fn valid_fields_build_a_rounded_order() {
        let venue = MockVenue::new();
        let universe = venue.universe();
        let mut state = form_on_price(universe);
        typed(&mut state, "3000"); // price
        transitions::next_field(&mut state); // → size
        typed(&mut state, "0.5");

        let order = validate(&mut state, universe).expect("should validate");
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
        let mut state = form_on_price(universe);
        transitions::next_field(&mut state); // → size
        typed(&mut state, "0.5");

        assert!(validate(&mut state, universe).is_none());
        assert!(!state.errors().is_empty());
        assert!(state.price().invalid().is_some());
    }
}

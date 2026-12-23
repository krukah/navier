//! Axis label formats: how a tick value becomes text.

use crate::num::Whole;

/// How a panel axis formats its tick values.
#[derive(Clone, Copy)]
pub enum Label {
    /// Thousands-separated integers, trailing fractional zeros trimmed.
    Num,
    /// Seconds as `m:ss` (the time axis).
    Clock,
}

impl Label {
    /// Format one tick value.
    pub fn format(self, v: f64) -> String {
        match self {
            Self::Num => Self::num(v),
            Self::Clock => {
                let s = v.whole();
                format!("{}:{:02}", s / 60, s % 60)
            }
        }
    }

    fn num(v: f64) -> String {
        let a = v.abs();
        if a == 0.0 {
            "0".into()
        } else if a >= 1000.0 {
            Self::thousands(v)
        } else if a >= 1.0 {
            Self::trim(format!("{v:.2}"))
        } else {
            Self::trim(format!("{v:.4}"))
        }
    }

    /// A rounded integer with thousands separators.
    fn thousands(v: f64) -> String {
        let n = v.round().whole();
        let digits = n.unsigned_abs().to_string();
        let mut out = String::new();
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(ch);
        }
        if n < 0 { format!("-{out}") } else { out }
    }

    /// Drop a trailing fractional zero-run (and a bare trailing dot) from a formatted decimal.
    fn trim(s: String) -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    }
}

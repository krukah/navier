//! One order's outcome parsed from a WS `post` response.

/// One order's outcome from a `post` response. The exact envelope is unverified, so the parse is
/// defensive; authoritative order state still arrives via `orderUpdates`.
#[derive(Debug, PartialEq)]
pub(crate) enum Outcome {
    Resting(u64),
    Filled,
    Rejected(String),
}

impl Outcome {
    /// The correlation id and per-order outcomes of a `post`-channel response
    /// (`{"channel":"post","data":{"id":n,"response":{…}}}`).
    pub(crate) fn parse_response(text: &str) -> (Option<u64>, Vec<Self>) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return (None, Vec::new());
        };
        let id = value.pointer("/data/id").and_then(serde_json::Value::as_u64);
        let mut outcomes = Vec::new();
        Self::collect(&value, &mut outcomes);
        (id, outcomes)
    }

    /// Walk to the order `statuses` array (or a top-level `{"status":"err"}`), pushing each outcome.
    fn collect(value: &serde_json::Value, out: &mut Vec<Self>) {
        if let Some(statuses) = value.get("statuses").and_then(serde_json::Value::as_array) {
            for status in statuses {
                if let Some(oid) = status.pointer("/resting/oid").and_then(serde_json::Value::as_u64) {
                    out.push(Self::Resting(oid));
                } else if status.get("filled").is_some() {
                    out.push(Self::Filled);
                } else if let Some(error) = status.get("error").and_then(serde_json::Value::as_str) {
                    out.push(Self::Rejected(error.to_string()));
                }
            }
            return;
        }
        if value.get("status").and_then(serde_json::Value::as_str) == Some("err")
            && let Some(error) = value.get("response").and_then(serde_json::Value::as_str)
        {
            out.push(Self::Rejected(error.to_string()));
            return;
        }
        match value {
            serde_json::Value::Object(map) => map.values().for_each(|c| Self::collect(c, out)),
            serde_json::Value::Array(items) => items.iter().for_each(|c| Self::collect(c, out)),
            _ => {}
        }
    }
}

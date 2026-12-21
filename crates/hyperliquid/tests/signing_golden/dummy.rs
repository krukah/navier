use serde::Serialize;

/// The `dummy` vector is not a navier action — a bare `{type, num:u64}` exercising the uint64
/// msgpack path. Modeled locally so the typed crate surface stays free of it.
#[derive(Serialize)]
pub(crate) struct Dummy {
    #[serde(rename = "type")]
    kind: &'static str,
    num: u64,
}

impl Dummy {
    pub(crate) fn new(num: u64) -> Self {
        Self { kind: "dummy", num }
    }
}

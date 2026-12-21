//! The REST `info` endpoint: unsigned queries for the universe, mids, and account state. Control
//! plane, never the hot path; each query lives beside the type it parses into.

use crate::Network;

/// A client for one network's REST `info` endpoint.
pub struct Info {
    url: String,
    http: reqwest::Client,
}

impl Info {
    /// The `info` endpoint of `network`.
    #[must_use]
    pub fn new(network: Network) -> Self {
        Self {
            url: format!("{}/info", network.rest_url()),
            http: reqwest::Client::new(),
        }
    }

    /// The endpoint URL, for logging.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// POST `body` and return the response text verbatim.
    pub(crate) async fn query(&self, body: &serde_json::Value) -> Result<String, reqwest::Error> {
        self.http().post(self.url()).json(body).send().await?.text().await
    }

    const fn http(&self) -> &reqwest::Client {
        &self.http
    }
}

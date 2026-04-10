use anyhow::{Context, Result};
use std::time::Duration;

#[derive(Clone)]
pub struct Fetcher {
    pub client: reqwest::Client,
    timeout: Duration,
    user_agent: String,
}

#[derive(Debug, Clone)]
pub struct FetchedPage {
    pub status: u16,
    pub body: String,
}

impl Fetcher {
    pub fn new(timeout_secs: u64, user_agent: &str) -> Self {
        let client = reqwest::Client::builder()
            .pool_max_idle_per_host(100)
            .tcp_keepalive(Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            timeout: Duration::from_secs(timeout_secs),
            user_agent: user_agent.to_string(),
        }
    }

    pub async fn fetch(&self, url: &str) -> Result<FetchedPage> {
        let response = self
            .client
            .get(url)
            .header("User-Agent", &self.user_agent)
            .timeout(self.timeout)
            .send()
            .await
            .with_context(|| format!("Failed to fetch: {}", url))?;

        let status = response.status().as_u16();
        let body = response
            .text()
            .await
            .with_context(|| format!("Failed to read body from: {}", url))?;

        Ok(FetchedPage { status, body })
    }
}

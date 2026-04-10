use serde::Serialize;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum LinkType {
    Direct,
    Internal,
    External,
}

impl LinkType {
    pub fn as_str(&self) -> &'static str {
        match self {
            LinkType::Direct => "direct",
            LinkType::Internal => "internal",
            LinkType::External => "external",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UrlResult {
    pub url: String,
    pub status_code: Option<u16>,
    pub canonical: Option<String>,
    pub canonical_match: bool,
    pub referring_page: Option<String>,
    pub source_sitemap: String,
    pub link_type: LinkType,
    pub errors: Vec<String>,
}

impl UrlResult {
    pub fn new(url: String, source_sitemap: String, link_type: LinkType) -> Self {
        Self {
            url,
            status_code: None,
            canonical: None,
            canonical_match: false,
            referring_page: None,
            source_sitemap,
            link_type,
            errors: Vec::new(),
        }
    }

    pub fn with_referring_page(mut self, referring_page: String) -> Self {
        self.referring_page = Some(referring_page);
        self
    }

    pub fn with_status(mut self, status: u16) -> Self {
        self.status_code = Some(status);
        self
    }

    pub fn with_canonical(mut self, canonical: Option<String>) -> Self {
        self.canonical = canonical;
        self
    }

    pub fn set_http_error(&mut self, error: String) {
        self.errors.push(error);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SitemapReport {
    pub sitemap_name: String,
    pub sitemap_url: String,
    pub checked_at: String,
    pub total_urls: usize,
    pub results: Vec<UrlResult>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SitemapSummary {
    pub name: String,
    pub total: usize,
    pub ok: usize,
    pub errors: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectionMetadata {
    pub sitemap_index: String,
    pub checked_at: String,
    pub duration_seconds: f64,
    pub workers: usize,
    pub timeout_seconds: u64,
    pub max_depth: usize,
    pub total_sitemaps: usize,
    pub total_unique_urls: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverallSummary {
    pub total_urls: usize,
    pub direct: usize,
    pub internal: usize,
    pub external: usize,
    pub status: HashMap<String, usize>,
    pub canonical: CanonicalSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalSummary {
    pub ok: usize,
    pub missing: usize,
    pub mismatch: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectionSummary {
    pub metadata: InspectionMetadata,
    pub by_sitemap: Vec<SitemapSummary>,
    pub overall: OverallSummary,
}

pub fn chrono_lite_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[derive(Clone)]
pub struct SeenUrlSet {
    seen: Arc<Mutex<HashSet<String>>>,
    requests: Arc<Mutex<usize>>,
}

impl SeenUrlSet {
    pub fn new() -> Self {
        Self {
            seen: Arc::new(Mutex::new(HashSet::new())),
            requests: Arc::new(Mutex::new(0)),
        }
    }

    fn normalize(url: &str) -> String {
        let url_lower = url.to_lowercase();
        if let Some(idx) = url_lower.find('?') {
            String::from(&url[..idx])
        } else if let Some(idx) = url_lower.find('#') {
            String::from(&url[..idx])
        } else {
            url.to_string()
        }
    }

    pub async fn should_fetch(&self, url: &str) -> bool {
        let normalized = Self::normalize(url);
        let mut seen = self.seen.lock().await;
        if seen.insert(normalized) {
            let mut requests = self.requests.lock().await;
            *requests += 1;
            true
        } else {
            false
        }
    }

    pub async fn requests_made(&self) -> usize {
        *self.requests.lock().await
    }

    pub async fn unique_urls(&self) -> usize {
        self.seen.lock().await.len()
    }
}

impl Default for SeenUrlSet {
    fn default() -> Self {
        Self::new()
    }
}

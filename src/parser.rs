use scraper::{Html, Selector};
use url::Url;

use crate::models::LinkType;

#[derive(Debug, Clone)]
pub struct ExtractedLink {
    pub url: String,
    pub link_type: LinkType,
}

#[derive(Debug, Clone)]
pub struct ParsedPage {
    pub canonical_tag: Option<String>,
    pub canonical_match: bool,
    pub links: Vec<ExtractedLink>,
}

pub fn parse_page(html: &str, page_url: &str) -> Result<ParsedPage, String> {
    let document = Html::parse_document(html);
    let page_domain = get_domain(page_url);

    let canonical_tag = extract_canonical(&document);
    let links = extract_all_links(&document, page_url, &page_domain);

    let canonical_match = match &canonical_tag {
        Some(canonical) => normalize_url(canonical) == normalize_url(page_url),
        None => false,
    };

    Ok(ParsedPage {
        canonical_tag,
        canonical_match,
        links,
    })
}

fn extract_canonical(document: &Html) -> Option<String> {
    let selector = Selector::parse("link[rel=\"canonical\"]").ok()?;
    let element = document.select(&selector).next()?;
    element.value().attr("href").map(|s| s.to_string())
}

fn extract_all_links(document: &Html, page_url: &str, page_domain: &str) -> Vec<ExtractedLink> {
    let selector = match Selector::parse("a[href]") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let mut links = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for element in document.select(&selector) {
        let href = match element.value().attr("href") {
            Some(h) => h,
            None => continue,
        };

        if href.starts_with("tel:")
            || href.starts_with("mailto:")
            || href.starts_with('#')
            || href.starts_with("javascript:")
            || href.contains("/cdn-cgi/l/email-protection")
        {
            continue;
        }

        let full_url = resolve_url(href, page_url);
        let url_domain = get_domain(&full_url);

        let link_type = if url_domain != page_domain {
            LinkType::External
        } else {
            LinkType::Internal
        };

        if seen.insert(full_url.clone()) {
            links.push(ExtractedLink {
                url: full_url,
                link_type,
            });
        }
    }

    links
}

fn resolve_url(href: &str, base_url: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }

    if href.starts_with("//") {
        return format!("https:{}", href);
    }

    if href.starts_with('/') {
        if let Ok(base) = Url::parse(base_url) {
            let scheme = base.scheme();
            let host = base.host_str().unwrap_or("");
            return format!("{}://{}{}", scheme, host, href);
        }
    }

    if let Ok(base) = Url::parse(base_url) {
        if let Ok(resolved) = base.join(href) {
            return resolved.to_string();
        }
    }

    href.to_string()
}

fn get_domain(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
        .unwrap_or_default()
}

pub fn normalize_url(url: &str) -> String {
    let parsed = Url::parse(url).ok();
    match parsed {
        Some(u) => {
            let scheme = u.scheme();
            let host = u.host_str().unwrap_or("");
            let path = u.path();
            format!("{}://{}{}", scheme, host, path)
        }
        None => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_links_internal_external() {
        let html = r#"
        <html>
        <body>
            <a href="https://example.com/page1">Link 1</a>
            <a href="https://example.com/page2">Link 2</a>
            <a href="https://external.com/page">External</a>
        </body>
        </html>
        "#;
        let parsed = parse_page(html, "https://example.com/").unwrap();
        assert_eq!(parsed.links.len(), 3);

        let internal_count = parsed
            .links
            .iter()
            .filter(|l| l.link_type == LinkType::Internal)
            .count();
        let external_count = parsed
            .links
            .iter()
            .filter(|l| l.link_type == LinkType::External)
            .count();
        assert_eq!(internal_count, 2);
        assert_eq!(external_count, 1);
    }

    #[test]
    fn test_canonical_extraction() {
        let html = r#"
        <html>
        <head>
            <link rel="canonical" href="https://example.com/page/" />
        </head>
        </html>
        "#;
        let parsed = parse_page(html, "https://example.com/page/").unwrap();
        assert_eq!(
            parsed.canonical_tag,
            Some("https://example.com/page/".to_string())
        );
        assert!(parsed.canonical_match);
    }

    #[test]
    fn test_skip_non_http_links() {
        let html = r##"
        <html>
        <body>
            <a href="https://example.com/page1">Valid Link</a>
            <a href="tel:+84123456789">Phone</a>
            <a href="mailto:test@example.com">Email</a>
            <a href="#section">Anchor</a>
            <a href="#">Empty Anchor</a>
            <a href="javascript:void(0)">JS</a>
            <a href="/page2">Internal</a>
            <a href="https://example.com/cdn-cgi/l/email-protection#hash123">Cloudflare Email</a>
        </body>
        </html>
        "##;
        let parsed = parse_page(html, "https://example.com/").unwrap();
        assert_eq!(parsed.links.len(), 2);

        let urls: Vec<&str> = parsed.links.iter().map(|l| l.url.as_str()).collect();
        assert!(urls.contains(&"https://example.com/page1"));
        assert!(urls.contains(&"https://example.com/page2"));
        assert!(!urls.iter().any(|u| u.contains("tel:")));
        assert!(!urls.iter().any(|u| u.contains("mailto:")));
        assert!(!urls.iter().any(|u| u.starts_with('#')));
        assert!(!urls.iter().any(|u| u.contains("javascript:")));
        assert!(!urls
            .iter()
            .any(|u| u.contains("/cdn-cgi/l/email-protection")));
    }
}

use anyhow::Result;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct SitemapPages {
    pub name: String,
    pub pages: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum SitemapEntry {
    Page(String),
    SubSitemap(String),
}

#[derive(Debug, Clone)]
pub struct SitemapParseResult {
    pub entries: Vec<SitemapEntry>,
}

pub fn parse_sitemap_entries(sitemap_data: &str) -> Result<SitemapParseResult> {
    let mut reader = Reader::from_str(sitemap_data);
    reader.config_mut().trim_text(true);

    let mut entries = Vec::new();
    let mut buf = Vec::new();
    let mut current_parent = None;
    let mut in_loc = false;
    let mut loc_value = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"url" => current_parent = Some("url"),
                b"sitemap" => current_parent = Some("sitemap"),
                b"loc" => {
                    in_loc = true;
                    loc_value.clear();
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"loc" => {
                    in_loc = false;
                    let url_str = loc_value.trim().to_string();
                    if !url_str.is_empty() {
                        match current_parent.as_deref() {
                            Some("url") => entries.push(SitemapEntry::Page(url_str)),
                            Some("sitemap") => entries.push(SitemapEntry::SubSitemap(url_str)),
                            _ => {}
                        }
                    }
                }
                b"url" | b"sitemap" => current_parent = None,
                _ => {}
            },
            Ok(Event::Text(e)) if in_loc => {
                let text = e.unescape()?;
                loc_value.push_str(&text);
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => anyhow::bail!("XML parsing error: {}", e),
        }
        buf.clear();
    }

    Ok(SitemapParseResult { entries })
}

pub fn parse_sitemap(sitemap_data: &str) -> Result<Vec<String>> {
    let result = parse_sitemap_entries(sitemap_data)?;
    Ok(result
        .entries
        .into_iter()
        .filter_map(|e| match e {
            SitemapEntry::Page(url) => Some(url),
            SitemapEntry::SubSitemap(_) => None,
        })
        .collect())
}

pub async fn parse_sitemap_recursively_grouped(
    client: &reqwest::Client,
    sitemap_url: &str,
    max_depth: usize,
) -> Result<Vec<SitemapPages>> {
    let mut visited = HashSet::new();
    let mut all_sitemap_pages = Vec::new();
    let mut errors = Vec::new();
    let mut stack: Vec<(String, usize)> = vec![(sitemap_url.to_string(), 0)];

    while let Some((url, depth)) = stack.pop() {
        if depth > max_depth {
            errors.push(format!("Max depth {} exceeded at {}", max_depth, url));
            continue;
        }

        if visited.contains(&url) {
            continue;
        }
        visited.insert(url.clone());

        let body = match client.get(&url).send().await {
            Ok(response) => match response.text().await {
                Ok(b) => b,
                Err(e) => {
                    errors.push(format!("Failed to read body from {}: {}", url, e));
                    continue;
                }
            },
            Err(e) => {
                errors.push(format!("Failed to fetch {}: {}", url, e));
                continue;
            }
        };

        let result = match parse_sitemap_entries(&body) {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("Failed to parse {}: {}", url, e));
                continue;
            }
        };

        let sitemap_name = extract_sitemap_name(&url);
        let mut sub_sitemaps = Vec::new();
        let mut pages = Vec::new();

        for entry in result.entries {
            match entry {
                SitemapEntry::Page(page_url) => {
                    pages.push(page_url);
                }
                SitemapEntry::SubSitemap(sub_url) => {
                    sub_sitemaps.push((sub_url, depth + 1));
                }
            }
        }

        if !pages.is_empty() {
            all_sitemap_pages.push(SitemapPages {
                name: sitemap_name,
                pages,
            });
        }

        stack.extend(sub_sitemaps);
    }

    if !errors.is_empty() {
        eprintln!("Warnings during parsing:");
        for err in &errors {
            eprintln!("  - {}", err);
        }
    }

    Ok(all_sitemap_pages)
}

fn extract_sitemap_name(url: &str) -> String {
    url.split('/')
        .last()
        .unwrap_or("unknown")
        .replace(".xml", "")
        .replace("-", "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_sitemap_urlset() {
        let xml = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
            <url>
                <loc>https://example.com/page1</loc>
            </url>
            <url>
                <loc>https://example.com/page2</loc>
            </url>
        </urlset>
        "#;
        let result = parse_sitemap_entries(xml).unwrap();
        assert_eq!(result.entries.len(), 2);
        assert!(matches!(result.entries[0], SitemapEntry::Page(_)));
    }

    #[test]
    fn test_parse_sitemap_index() {
        let xml = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
            <sitemap>
                <loc>https://example.com/sitemap1.xml</loc>
            </sitemap>
            <sitemap>
                <loc>https://example.com/sitemap2.xml</loc>
            </sitemap>
        </sitemapindex>
        "#;
        let result = parse_sitemap_entries(xml).unwrap();
        assert_eq!(result.entries.len(), 2);
        assert!(matches!(result.entries[0], SitemapEntry::SubSitemap(_)));
    }

    #[test]
    fn test_mixed_sitemap() {
        let xml = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
            <url>
                <loc>https://example.com/page1</loc>
            </url>
            <url>
                <loc>https://example.com/page2</loc>
            </url>
            <url>
                <loc>https://example.com/page3</loc>
            </url>
        </urlset>
        "#;
        let urls = parse_sitemap(xml).unwrap();
        assert_eq!(urls.len(), 3);
        assert_eq!(urls[0], "https://example.com/page1");
    }
}

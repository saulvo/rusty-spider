mod config;
mod fetcher;
mod models;
mod parser;
mod reporter;
mod sitemap;

use anyhow::Result;
use clap::Parser;
use config::Config;
use fetcher::Fetcher;
use futures::stream::{self, StreamExt};
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use models::{LinkType, UrlResult, SeenUrlSet};
use parser::parse_page;
use reporter::Reporter;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::parse();
    let start_time = Instant::now();

    println!("🔍 rusty-spider - URL Inspection Tool");
    println!("   Sitemap: {}", config.sitemap);
    println!("   Workers: {}", config.workers);
    println!("   Max Depth: {}", config.max_depth);
    println!();

    let fetcher = Fetcher::new(config.timeout, config.user_agent());

    println!("📥 Fetching and parsing sitemap recursively...");
    let sitemap_pages = if config.sitemap.starts_with("http://") || config.sitemap.starts_with("https://") {
        sitemap::parse_sitemap_recursively_grouped(&fetcher.client, &config.sitemap, config.max_depth).await?
    } else {
        let content = std::fs::read_to_string(&config.sitemap)?;
        let urls = sitemap::parse_sitemap(&content)?;
        let name = std::path::Path::new(&config.sitemap)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sitemap")
            .to_string();
        vec![sitemap::SitemapPages {
            name,
            pages: urls,
        }]
    };

    let total_pages: usize = sitemap_pages.iter().map(|s| s.pages.len()).sum();
    println!("   Found {} pages across {} sitemap(s)\n", total_pages, sitemap_pages.len());

    let fetcher = Arc::new(fetcher);
    let progress = Arc::new(MultiProgress::new());
    let pb = progress.add(ProgressBar::new(total_pages as u64));

    let pb_style = ProgressStyle::with_template("{spinner:.green} [{bar}] {pos}/{len} {msg}")
        .expect("Invalid progress bar template")
        .progress_chars("██░");
    pb.set_style(pb_style);
    pb.set_message("Checking URLs...");

    let semaphore = Arc::new(tokio::sync::Semaphore::new(config.workers));
    let seen_urls = Arc::new(SeenUrlSet::new());
    let reporter = Arc::new(Mutex::new(Reporter::new(config.sitemap.clone())));

    let mut handles = Vec::new();

    for sitemap in sitemap_pages.iter() {
        let fetcher = Arc::clone(&fetcher);
        let pb = pb.clone();
        let semaphore = Arc::clone(&semaphore);
        let seen_urls = Arc::clone(&seen_urls);
        let reporter = Arc::clone(&reporter);
        let sitemap_name = sitemap.name.clone();
        let pages: Vec<String> = sitemap.pages.clone();
        let check_links = config.check_links;
        let check_internal = config.check_internal;
        let report_dir = config.report_dir.clone();
        let summary_format = config.summary_format.clone();

        let handle = tokio::spawn(async move {
            let stream = stream::iter(pages.into_iter().map(|page_url| {
                let fetcher = Arc::clone(&fetcher);
                let semaphore = Arc::clone(&semaphore);
                let seen_urls = Arc::clone(&seen_urls);
                let sitemap_name = sitemap_name.clone();
                let pb = pb.clone();

                async move {
                    let _permit = semaphore.acquire().await
                        .expect("Semaphore closed unexpectedly");

                    if !seen_urls.should_fetch(&page_url).await {
                        return Vec::new();
                    }

                    let mut results = Vec::new();

                    let mut result = UrlResult::new(
                        page_url.clone(),
                        sitemap_name.clone(),
                        LinkType::Direct,
                    );

                    match fetcher.fetch(&page_url).await {
                        Ok(page) => {
                            result = result.with_status(page.status);

                            if page.status == 200 {
                                match parse_page(&page.body, &page_url) {
                                    Ok(parsed) => {
                                        result = result.with_canonical(parsed.canonical_tag);
                                        result.canonical_match = parsed.canonical_match;

                                        if check_links && check_internal {
                                            for link in parsed.links.iter().filter(|l| l.link_type == LinkType::Internal) {
                                                if !seen_urls.should_fetch(&link.url).await {
                                                    continue;
                                                }

                                                let mut link_result = UrlResult::new(
                                                    link.url.clone(),
                                                    sitemap_name.clone(),
                                                    LinkType::Internal,
                                                )
                                                .with_referring_page(page_url.clone());

                                                match fetcher.fetch(&link.url).await {
                                                    Ok(p) => {
                                                        link_result = link_result.with_status(p.status);
                                                    }
                                                    Err(e) => {
                                                        link_result.set_http_error(format!("fetch error: {}", e));
                                                    }
                                                }

                                                pb.inc(1);
                                                results.push(link_result);
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        result.set_http_error(format!("parse error: {}", e));
                                    }
                                }
                            } else {
                                result.set_http_error(format!("HTTP {}", page.status));
                            }
                        }
                        Err(e) => {
                            result.set_http_error(format!("fetch error: {}", e));
                        }
                    }

                    pb.inc(1);
                    results.push(result);
                    results
                }
            }));

            let results: Vec<Vec<UrlResult>> = stream.buffer_unordered(config.workers).collect().await;
            let flattened: Vec<UrlResult> = results.into_iter().flatten().collect();

            let deduplicated = {
                let mut seen = std::collections::HashSet::new();
                let mut dedup: Vec<UrlResult> = Vec::new();

                let (direct_results, other_results): (Vec<_>, Vec<_>) =
                    flattened.iter().partition(|r| r.link_type == LinkType::Direct);

                for r in direct_results {
                    if seen.insert(r.url.clone()) {
                        dedup.push(r.clone());
                    }
                }

                for r in other_results {
                    if seen.insert(r.url.clone()) {
                        dedup.push(r.clone());
                    }
                }

                dedup
            };

            let mut reporter_guard = reporter.lock().await;
            reporter_guard.add_results(&sitemap_name, deduplicated.clone());
            let _ = reporter_guard.write_single_sitemap_checkpoint(
                &sitemap_name,
                &deduplicated,
                &report_dir,
                &summary_format,
            );
        });
        handles.push(handle);
    }

    for handle in handles {
        if let Err(e) = handle.await {
            eprintln!("Task failed: {:?}", e);
        }
    }

    pb.finish_with_message("Done!");

    let duration = start_time.elapsed().as_secs_f64();

    let requests_made = seen_urls.requests_made().await;
    let unique_urls = seen_urls.unique_urls().await;

    println!("\n📝 Writing final summary to {}...", config.report_dir);

    let reporter_guard = reporter.lock().await;
    let summary = reporter_guard.write_reports(&config.report_dir, &config.summary_format)?;

    println!();
    println!("═══════════════════════════════════════════");
    println!("          URL INSPECTION COMPLETE");
    println!("═══════════════════════════════════════════");
    println!("  Duration: {:.2}s", duration);
    println!("  Requests made: {}", requests_made);
    println!("  Unique URLs: {}", unique_urls);
    println!("  Deduplication ratio: {:.1}:1", if unique_urls > 0 { requests_made as f64 / unique_urls as f64 } else { 0.0 });
    println!("  Sitemaps: {}", summary.metadata.total_sitemaps);
    println!("═══════════════════════════════════════════");

    Ok(())
}

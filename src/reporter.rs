use crate::models::{
    chrono_lite_now, CanonicalSummary, InspectionMetadata, InspectionSummary, LinkType,
    OverallSummary, SitemapReport, SitemapSummary, UrlResult,
};
use anyhow::Result;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

pub struct Reporter {
    sitemap_index: String,
    results_by_sitemap: HashMap<String, Vec<UrlResult>>,
}

impl Reporter {
    pub fn new(sitemap_index: String) -> Self {
        Self {
            sitemap_index,
            results_by_sitemap: HashMap::new(),
        }
    }

    pub fn add_results(&mut self, sitemap_name: &str, results: Vec<UrlResult>) {
        self.results_by_sitemap
            .entry(sitemap_name.to_string())
            .or_default()
            .extend(results);
    }

    pub fn write_reports(&self, output_dir: &str, format: &str) -> Result<InspectionSummary> {
        let base_path = Path::new(output_dir);
        let by_sitemap_path = base_path.join("by-sitemap");
        let summary_path = base_path.join("summary");

        fs::create_dir_all(&by_sitemap_path)?;
        fs::create_dir_all(&summary_path)?;

        let checked_at = chrono_lite_now();
        let mut by_sitemap_summaries = Vec::new();
        let overall = self.compute_overall_summary();

        for (sitemap_name, results) in &self.results_by_sitemap {
            self.write_single_sitemap_report(
                sitemap_name,
                results,
                &by_sitemap_path,
                &checked_at,
                format,
            )?;
            by_sitemap_summaries.push(self.compute_sitemap_summary(sitemap_name, results));
        }

        let summary = InspectionSummary {
            metadata: InspectionMetadata {
                sitemap_index: self.sitemap_index.clone(),
                checked_at: checked_at.clone(),
                duration_seconds: 0.0,
                workers: 0,
                timeout_seconds: 0,
                max_depth: 0,
                total_sitemaps: by_sitemap_summaries.len(),
                total_unique_urls: overall.total_urls,
            },
            by_sitemap: by_sitemap_summaries,
            overall,
        };

        if format == "json" || format == "both" {
            let json_path = summary_path.join("summary.json");
            let json = serde_json::to_string_pretty(&summary)?;
            let mut file = File::create(&json_path)?;
            file.write_all(json.as_bytes())?;
        }

        if format == "text" || format == "both" {
            let txt_path = summary_path.join("summary.txt");
            let mut file = File::create(&txt_path)?;
            write_text_summary(&mut file, &summary)?;
        }

        Ok(summary)
    }

    pub fn write_single_sitemap_checkpoint(
        &self,
        sitemap_name: &str,
        results: &[UrlResult],
        output_dir: &str,
        format: &str,
    ) -> Result<()> {
        let base_path = Path::new(output_dir);
        let by_sitemap_path = base_path.join("by-sitemap");
        fs::create_dir_all(&by_sitemap_path)?;
        let checked_at = chrono_lite_now();
        self.write_single_sitemap_report(
            sitemap_name,
            results,
            &by_sitemap_path,
            &checked_at,
            format,
        )?;
        Ok(())
    }

    fn write_single_sitemap_report(
        &self,
        sitemap_name: &str,
        results: &[UrlResult],
        by_sitemap_path: &Path,
        checked_at: &str,
        format: &str,
    ) -> Result<()> {
        let report = SitemapReport {
            sitemap_name: sitemap_name.to_string(),
            sitemap_url: results
                .first()
                .map(|r| r.source_sitemap.clone())
                .unwrap_or_default(),
            checked_at: checked_at.to_string(),
            total_urls: results.len(),
            results: results.to_vec(),
        };

        let safe_name = sanitize_filename(sitemap_name);
        let json_path = by_sitemap_path.join(format!("report-{}.json", safe_name));
        let json = serde_json::to_string_pretty(&report)?;
        let mut file = File::create(&json_path)?;
        file.write_all(json.as_bytes())?;

        if format == "csv" || format == "both" {
            let csv_path = by_sitemap_path.join(format!("report-{}.csv", safe_name));
            self.write_csv(&csv_path, results)?;
        }

        Ok(())
    }

    fn compute_sitemap_summary(&self, sitemap_name: &str, results: &[UrlResult]) -> SitemapSummary {
        let total = results.len();
        let ok = results
            .iter()
            .filter(|r| {
                r.link_type == LinkType::Direct
                    && r.canonical.is_some()
                    && r.canonical_match
                    && r.errors.is_empty()
                    && r.status_code
                        .map(|s| (200..400).contains(&s))
                        .unwrap_or(false)
            })
            .count();
        let errors = total - ok;

        SitemapSummary {
            name: sitemap_name.to_string(),
            total,
            ok,
            errors,
        }
    }

    fn compute_overall_summary(&self) -> OverallSummary {
        let mut total_urls = 0;
        let mut direct = 0;
        let mut internal = 0;
        let mut external = 0;
        let mut status: HashMap<String, usize> = HashMap::new();
        let mut canonical_ok = 0;
        let mut canonical_missing = 0;
        let mut canonical_mismatch = 0;

        for results in self.results_by_sitemap.values() {
            for r in results {
                total_urls += 1;

                match r.link_type {
                    LinkType::Direct => direct += 1,
                    LinkType::Internal => internal += 1,
                    LinkType::External => external += 1,
                }

                if let Some(status_code) = r.status_code {
                    let key = status_code.to_string();
                    *status.entry(key).or_insert(0) += 1;
                } else {
                    *status.entry("not_checked".to_string()).or_insert(0) += 1;
                }

                if r.link_type == LinkType::Direct {
                    if r.canonical.is_none() {
                        canonical_missing += 1;
                    } else if r.canonical_match {
                        canonical_ok += 1;
                    } else {
                        canonical_mismatch += 1;
                    }
                }
            }
        }

        OverallSummary {
            total_urls,
            direct,
            internal,
            external,
            status,
            canonical: CanonicalSummary {
                ok: canonical_ok,
                missing: canonical_missing,
                mismatch: canonical_mismatch,
            },
        }
    }

    fn write_csv(&self, path: &Path, results: &[UrlResult]) -> Result<()> {
        let mut wtr = csv::Writer::from_path(path)?;
        wtr.write_record([
            "URL",
            "Status Code",
            "Canonical",
            "Canonical Match",
            "Referring Page",
            "Source Sitemap",
            "Link Type",
            "Errors",
        ])?;
        for r in results {
            let status_str = r.status_code.map(|s| s.to_string()).unwrap_or_default();
            wtr.write_record([
                r.url.as_str(),
                &status_str,
                r.canonical.as_deref().unwrap_or(""),
                if r.canonical_match { "true" } else { "false" },
                r.referring_page.as_deref().unwrap_or(""),
                r.source_sitemap.as_str(),
                r.link_type.as_str(),
                &r.errors.join("; "),
            ])?;
        }
        wtr.flush()?;
        Ok(())
    }
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn write_text_summary(file: &mut File, summary: &InspectionSummary) -> Result<()> {
    writeln!(file, "═══════════════════════════════════════════")?;
    writeln!(file, "          URL INSPECTION REPORT")?;
    writeln!(file, "═══════════════════════════════════════════")?;
    writeln!(file, "Sitemap Index: {}", summary.metadata.sitemap_index)?;
    writeln!(
        file,
        "Duration: {:.2}s | Workers: {} | Timeout: {}s",
        summary.metadata.duration_seconds,
        summary.metadata.workers,
        summary.metadata.timeout_seconds
    )?;
    writeln!(
        file,
        "Sitemaps: {} | Total URLs: {}",
        summary.metadata.total_sitemaps, summary.metadata.total_unique_urls
    )?;
    writeln!(file)?;
    writeln!(file, "BY SITEMAP")?;
    for s in &summary.by_sitemap {
        writeln!(file, "  {}: {} URLs ({} errors)", s.name, s.total, s.errors)?;
    }
    writeln!(file)?;
    writeln!(file, "OVERALL")?;
    writeln!(file, "  Direct (from sitemap): {}", summary.overall.direct)?;
    writeln!(file, "  Internal links: {}", summary.overall.internal)?;
    writeln!(file, "  External links: {}", summary.overall.external)?;
    writeln!(file)?;
    writeln!(file, "CANONICAL STATUS")?;
    let total = summary.overall.total_urls;
    writeln!(
        file,
        "  ✅ OK:          {}  ({:.1}%)",
        summary.overall.canonical.ok,
        if total > 0 {
            (summary.overall.canonical.ok as f64 / total as f64) * 100.0
        } else {
            0.0
        }
    )?;
    writeln!(
        file,
        "  ⚠️  Missing:    {}",
        summary.overall.canonical.missing
    )?;
    writeln!(
        file,
        "  ❌ Mismatch:    {}",
        summary.overall.canonical.mismatch
    )?;
    writeln!(file)?;
    writeln!(file, "HTTP STATUS")?;
    for (status, count) in &summary.overall.status {
        writeln!(file, "  {}:  {}", status, count)?;
    }
    writeln!(file, "═══════════════════════════════════════════")?;
    Ok(())
}

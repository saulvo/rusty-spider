# rusty-spider

URL Inspection Tool - Parse sitemap index, check canonical tags, HTTP status, and links recursively.

## Features

- Parse sitemap index recursively (parent sitemaps with child sitemaps)
- Check `<link rel="canonical">` tags in HTML pages
- Extract and check all `<a href>` links from pages
- Verify HTTP status codes with async concurrent requests
- Split reports by sitemap (like Google Search Console URL Inspection)
- Export results to JSON or CSV
- High performance with async HTTP (reqwest) and connection pooling

## Installation

```bash
# Build from source
cargo build --release

# Binary will be at target/release/rusty-spider
```

## Usage

```bash
# Basic usage - check canonical tags for sitemap URLs (fast)
cargo run -- https://example.com/sitemap.xml

# With internal links checking (slower, more comprehensive)
cargo run -- https://example.com/sitemap.xml --check-links --check-internal

# High performance - increase workers for large sitemaps
cargo run -- https://example.com/sitemap.xml --workers 200

# Include external links checking (much slower)
cargo run -- https://example.com/sitemap.xml --check-links --check-internal --check-external

# Custom timeout
cargo run -- https://example.com/sitemap.xml --workers 200 --timeout 15

# Control sitemap recursion depth
cargo run -- https://example.com/sitemap.xml --max-depth 2

# Custom report output directory
cargo run -- https://example.com/sitemap.xml --report-dir ./reports

# Local sitemap file
cargo run -- ./path/to/sitemap.xml
```

## Performance

The tool uses async HTTP with reqwest and connection pooling for high performance.

### Estimated Processing Speed

| Mode | Workers | Speed |
|------|---------|-------|
| Sitemap URLs only | 100-200 | ~9 URLs/sec |
| With internal links | 100-200 | ~6-7 URLs/sec |

### Time Estimates for Large Sitemaps

| URLs | Mode | Workers | Estimated Time |
|------|------|---------|---------------|
| 10,000 | sitemap only | 200 | ~15 min |
| 50,000 | sitemap only | 200 | ~1.5 hours |
| 100,000 | sitemap only | 200 | ~3 hours |
| 189,410 | sitemap only | 200 | ~6 hours |
| 189,410 | with links | 200 | ~8 hours |

### Tips for Large Sitemaps

```bash
# Use high worker count for maximum speed
cargo run -- https://example.com/sitemap.xml --workers 300

# If you only need sitemap URL status (skip link checking)
cargo run -- https://example.com/sitemap.xml --workers 200

# For comprehensive check with links
cargo run -- https://example.com/sitemap.xml --workers 200 --check-links --check-internal
```

## Command Line Options

| Option | Default | Description |
|--------|---------|-------------|
| `<SITEMAP>` | Required | URL or path to sitemap.xml |
| `--check-links` | `false` | Extract all links from pages |
| `--check-internal` | `false` | Check HTTP status of internal links (same domain) |
| `--check-external` | `false` | Check HTTP status of external links (different domain) |
| `--workers` | `20` | Number of concurrent workers (recommend 100-300) |
| `--timeout` | `10` | Request timeout in seconds |
| `--user-agent` | - | Custom User-Agent string |
| `--max-depth` | `10` | Maximum recursion depth for sitemap index |
| `--report-dir` | `./report` | Report output directory |
| `--split-report` | `true` | Split report by sitemap |
| `--summary-format` | `both` | Summary format: `text`, `json`, or `both` |

## Output Structure

```
./report/
├── summary/
│   ├── summary.json    # JSON summary
│   └── summary.txt     # Text summary
└── by-sitemap/
    ├── report-sitemap_1.json
    ├── report-sitemap_1.csv
    ├── report-sitemap_2.json
    └── report-sitemap_2.csv
```

## Output Format

### JSON (sitemap report)

```json
{
  "sitemap_name": "category_news",
  "sitemap_url": "https://example.com/news/category-news.xml",
  "checked_at": "2026-04-20T03:59:09Z",
  "total_urls": 147,
  "results": [
    {
      "url": "https://example.com/page",
      "status_code": 200,
      "canonical": "https://example.com/page",
      "canonical_match": true,
      "referring_page": null,
      "source_sitemap": "category_news",
      "link_type": "Direct",
      "errors": []
    }
  ]
}
```

### JSON (summary)

```json
{
  "metadata": {
    "sitemap_index": "https://example.com/sitemap.xml",
    "checked_at": "2026-04-20T03:59:09Z",
    "duration_seconds": 13.2,
    "workers": 20,
    "timeout_seconds": 10,
    "max_depth": 10,
    "total_sitemaps": 5,
    "total_unique_urls": 147
  },
  "by_sitemap": [
    {"name": "category_news", "total": 50, "ok": 45, "errors": 5}
  ],
  "overall": {
    "total_urls": 147,
    "direct": 100,
    "internal": 40,
    "external": 7,
    "status": {"200": 130, "404": 5, "not_checked": 12},
    "canonical": {"ok": 130, "missing": 10, "mismatch": 7}
  }
}
```

### Text (summary)

```
═══════════════════════════════════════════
          URL INSPECTION REPORT
═══════════════════════════════════════════
Sitemap Index: https://example.com/sitemap.xml
Duration: 13.23s | Workers: 20 | Timeout: 10s
Sitemaps: 5 | Total URLs: 147

BY SITEMAP
  category_news: 50 URLs (5 errors)
  products: 97 URLs (3 errors)

OVERALL
  Direct (from sitemap): 100
  Internal links: 40
  External links: 7

CANONICAL STATUS
  ✅ OK:          130  (88.4%)
  ⚠️  Missing:    10
  ❌ Mismatch:    7

HTTP STATUS
  200:  130
  404:  5
  not_checked: 12
═══════════════════════════════════════════
```

## Link Types

| Type | Description |
|------|-------------|
| `Direct` | URL listed directly in sitemap |
| `Internal` | Link found on a page, same domain |
| `External` | Link found on a page, different domain |

**Note:** Direct URLs take precedence over Internal links during deduplication.

## Link Filtering

The following href patterns are automatically skipped:

| Pattern | Example | Description |
|---------|---------|-------------|
| `tel:` | `tel:+84-123-456-789` | Telephone links |
| `mailto:` | `mailto:info@example.com` | Email links |
| `#` | `#section` or `#` | Same-page anchor links |
| `javascript:` | `javascript:void(0)` | JavaScript execution links |
| `cdn-cgi/l/email-protection` | `.../cdn-cgi/l/email-protection#hash` | Cloudflare email obfuscation |

## Canonical Status Meanings

| Status | Description |
|--------|-------------|
| `ok` | Canonical tag matches the page URL exactly |
| `missing` | No canonical tag found in HTML `<head>` |
| `mismatch` | Canonical tag points to a different URL |

## Architecture

```
src/
├── main.rs       # CLI entry, async orchestration with tokio
├── config.rs     # CLI argument parsing (clap)
├── models.rs     # Data structures (UrlResult, LinkType, etc.)
├── sitemap.rs    # XML sitemap parsing (quick-xml)
├── fetcher.rs    # HTTP client (reqwest async)
├── parser.rs     # HTML parsing (scraper)
└── reporter.rs   # Output formatting, statistics
```

## Dependencies

- **tokio** - Async runtime
- **reqwest** - Async HTTP client with connection pooling
- **scraper** - HTML parsing (CSS selectors)
- **quick-xml** - Sitemap XML parsing
- **clap** - CLI argument parsing
- **serde** - JSON serialization
- **indicatif** - Progress bars
- **futures** - Async stream utilities

## License

MIT

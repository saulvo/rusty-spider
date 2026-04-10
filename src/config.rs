use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "rusty-spider")]
#[command(author = "rusty-spider")]
#[command(version = "0.1.0")]
#[command(about = "URL Inspection Tool - Check links, canonical tags and HTTP status")]
pub struct Config {
    #[arg(help = "URL or path to sitemap.xml")]
    pub sitemap: String,

    #[arg(
        long,
        help = "Extract all links from pages and check status",
        default_value_t = false
    )]
    pub check_links: bool,

    #[arg(
        long,
        help = "Check HTTP status of internal links (same domain)",
        default_value_t = false
    )]
    pub check_internal: bool,

    #[arg(
        long,
        help = "Check HTTP status of external links (different domain)",
        default_value = "false"
    )]
    pub check_external: bool,

    #[arg(long, help = "Number of concurrent workers", default_value = "20")]
    pub workers: usize,

    #[arg(long, help = "Request timeout in seconds", default_value = "10")]
    pub timeout: u64,

    #[arg(long, help = "User agent string")]
    pub user_agent: Option<String>,

    #[arg(
        long,
        help = "Maximum recursion depth for sitemap index",
        default_value = "10"
    )]
    pub max_depth: usize,

    #[arg(long, help = "Report output directory", default_value = "./report")]
    pub report_dir: String,

    #[arg(long, help = "Split report by sitemap", default_value = "true")]
    pub split_report: bool,

    #[arg(
        long,
        help = "Summary format: text, json, or both",
        default_value = "both"
    )]
    pub summary_format: String,
}

impl Config {
    pub fn user_agent(&self) -> &str {
        self.user_agent
            .as_deref()
            .unwrap_or("rusty-spider/0.1.0 (+https://github.com/rusty-spider)")
    }
}

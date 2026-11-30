
use anyhow::{anyhow, Context, Result};
use ashpd::desktop::screenshot::Screenshot;
use std::io::Write;
use std::sync::OnceLock;
use url::Url;

const ZH_CN: &str = include_str!("../locales/zh_CN.UTF-8");
const EN_US: &str = include_str!("../locales/en_US.UTF-8");

static CATALOG: OnceLock<&'static str> = OnceLock::new();

fn catalog() -> &'static str {
    CATALOG.get_or_init(|| {
        let locale = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LC_MESSAGES"))
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default()
            .to_lowercase();

        if locale.starts_with("en") {
            EN_US
        } else {
            ZH_CN
        }
    })
}

fn tr(key: &str) -> String {
    catalog()
        .lines()
        .find_map(|line| {
            let (k, value) = line.split_once('=')?;
            (k.trim() == key).then(|| value.trim().to_string())
        })
        .unwrap_or_else(|| key.to_string())
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("{}: {error:#}", tr("error.screenshot_failed"));
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    // Request a screenshot through the desktop Screenshot Portal.
    let request = Screenshot::request()
        .interactive(true)
        .modal(false)
        .send()
        .await
        .context(tr("error.portal_connection"))?;

    let screenshot = request
        .response()
        .context(tr("error.screenshot_cancelled"))?;

    // Get the screenshot file URI returned by the Portal.
    let uri = screenshot.uri();

    let source_path = Url::parse(uri.as_str())
        .context(tr("error.invalid_screenshot_uri"))?
        .to_file_path()
        .map_err(|_| anyhow!("{}", tr("error.not_local_file_uri")))?;

    // Read the image data returned by the Portal.
    let image = std::fs::read(&source_path)
        .context(tr("error.open_portal_file"))?;

    // Write the image bytes directly to stdout.
    let stdout = std::io::stdout();
    let mut output = stdout.lock();

    output
        .write_all(&image)
        .context(tr("error.write_stdout"))?;

    output
        .flush()
        .context(tr("error.write_stdout"))?;

    Ok(())
}

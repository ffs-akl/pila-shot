use anyhow::{anyhow, Context, Result};
use ashpd::desktop::screenshot::Screenshot;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use url::Url;

const ZH_CN: &str = include_str!("../locales/zh_CN.UTF-8");
const EN_US: &str = include_str!("../locales/en_US.UTF-8");

static CATALOG: OnceLock<&'static str> = OnceLock::new();

/// Select a catalog from the standard POSIX locale environment variables.
/// Unsupported or unset locales fall back to Simplified Chinese.
fn catalog() -> &'static str {
    *CATALOG.get_or_init(|| {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty())
            .unwrap_or_default();

        let language = locale
            .split(['.', '@'])
            .next()
            .unwrap_or(locale.as_str())
            .replace('-', "_")
            .to_ascii_lowercase();

        if language == "en_us"
            || language.starts_with("en_")
            || language == "en"
        {
            EN_US
        } else {
            ZH_CN
        }
    })
}

/// Look up a translated message by key.
/// Missing keys are returned verbatim.
fn tr(key: &str) -> String {
    catalog()
        .lines()
        .filter_map(|line| line.split_once('='))
        .find_map(|(candidate, value)| {
            (candidate.trim() == key).then_some(value.trim())
        })
        .unwrap_or(key)
        .to_owned()
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("{}: {error:#}", tr("error.screenshot_failed"));
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    // 1. Request a screenshot through the system Screenshot Portal.
    let request = Screenshot::request()
        .interactive(true)
        .modal(false)
        .send()
        .await
        .context(tr("error.portal_connection"))?;

    // 2. Wait for the user to complete the screenshot.
    let screenshot = request
        .response()
        .context(tr("error.screenshot_cancelled"))?;

    // 3. Convert the returned URI to a local file path.
    let uri = screenshot.uri();

    let source_path = Url::parse(uri.as_str())
        .context(tr("error.invalid_screenshot_uri"))?
        .to_file_path()
        .map_err(|_| anyhow!("{}", tr("error.not_local_file_uri")))?;

    // 4. Read screenshot data returned by the Portal.
    let image = std::fs::read(&source_path)
        .context(tr("error.open_portal_file"))?;

    // 5. Launch Satty and pass PNG data through stdin.
    let mut child = Command::new("satty")
        .arg("--filename")
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()
        .context(tr("error.satty_launch"))?;

    // 6. Write image data to Satty.
    let mut stdin = child
        .stdin
        .take()
        .context(tr("error.satty_stdin"))?;

    stdin
        .write_all(&image)
        .context(tr("error.satty_write"))?;

    // Close stdin so Satty knows the image input is complete.
    drop(stdin);

    // 7. Wait for Satty to exit.
    let status = child
        .wait()
        .context(tr("error.satty_wait"))?;

    if !status.success() {
        anyhow::bail!(
            "{}: {status}",
            tr("error.satty_failed")
        );
    }

    Ok(())
}

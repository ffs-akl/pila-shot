use anyhow::{anyhow, Context, Result};
use ashpd::desktop::screenshot::Screenshot;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

const ZH_CN: &str = include_str!("../locales/zh_CN.UTF-8/messages.txt");
const EN_US: &str = include_str!("../locales/en_US.UTF-8/messages.txt");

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

        if language == "en_us" || language.starts_with("en_") || language == "en" {
            EN_US
        } else {
            ZH_CN
        }
    })
}

/// Look up a translated message by key. Missing keys are returned verbatim,
/// making it safe to add translations incrementally.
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

    // 4. Find the user's XDG Pictures directory.
    let pictures_dir =
        dirs::picture_dir().context(tr("error.pictures_directory"))?;

    // 5. Create the localized output directory.
    let output_dir = pictures_dir.join(tr("directory.name"));
    fs::create_dir_all(&output_dir)
        .context(tr("error.create_directory"))?;

    // 6. Generate a unique filename.
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context(tr("error.system_time"))?;

    let filename = format!(
        "screenshot_{}_{}.png",
        timestamp.as_secs(),
        timestamp.subsec_nanos()
    );
    let output_path: PathBuf = output_dir.join(filename);

    // 7. Copy the screenshot without overwriting an existing file.
    let mut source =
        File::open(&source_path).context(tr("error.open_portal_file"))?;

    let mut destination = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output_path)
        .context(tr("error.create_screenshot_file"))?;

    if let Err(error) = io::copy(&mut source, &mut destination) {
        drop(destination);
        let _ = fs::remove_file(&output_path);
        return Err(error).context(tr("error.save_screenshot"));
    }

    eprintln!("{}: {}", tr("message.saved_to"), output_path.display());

    // Preserve the original behavior: write the PNG bytes to stdout.
    let mut file =
        File::open(&output_path).context(tr("error.open_saved_file"))?;
    io::copy(&mut file, &mut io::stdout())
        .context(tr("error.write_stdout"))?;

    Ok(())
}

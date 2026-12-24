#![cfg_attr(windows, windows_subsystem = "windows")]
mod bing;
mod config;
mod imaging;
mod library;
mod net;
mod platform;
mod providers;
mod schedule;
#[cfg(test)]
mod tests;
mod ui;
mod update;
mod worker;

use anyhow::{Context, Result, bail, ensure};
use config::*;
use std::path::PathBuf;

const HELP: &str = concat!(
    "Wallpapers ",
    env!("CARGO_PKG_VERSION"),
    "
Run without arguments to open the desktop app.
  --date YYYY-MM-DD | --pick-date | -d, --days 1..8
  --providers all|bing|nasa|wikimedia|aapod2|earth|wikipedia|openverse|
              inaturalist|loc|met|cleveland|openart  Comma-separated sources
  --categories all|nature|wildlife|cities|art        Comma-separated daily categories
  -m, --market all|en-US|...       Regional Bing feed
  -q, --quality 4k|original|highest|1920x1080|...
  -o, --output DIRECTORY            Destination
  --dry-run  --metadata  --overwrite  --include-non-wallpaper
  --next  --previous  --toggle-pause  --disable
  --check-update                    Download the verified new package if available
  --licenses                        Export third-party notices to the data directory
  --version                         Print application version"
);

fn cli(args: Vec<String>) -> Result<()> {
    let mut prefs = Preferences::load();
    if args.iter().any(|a| a == "--market" || a == "-m") && !args.iter().any(|a| a == "--providers")
    {
        prefs.feeds = providers::Feeds::bing_only();
    }
    let providers_given = args.iter().any(|a| a == "--providers");
    let mut categories = None;
    let mut iter = args.into_iter();
    let mut date = None;
    let mut days = None;
    let mut market = "all".to_owned();
    let (mut dry, mut overwrite, mut include) = (false, false, false);
    while let Some(arg) = iter.next() {
        let mut val = || {
            iter.next()
                .with_context(|| format!("Missing value for {arg}"))
        };
        match arg.as_str() {
            "--date" => {
                ensure!(date.is_none() && days.is_none(), "Choose one date mode");
                date = Some(bing::parse_date(&val()?)?)
            }
            "--pick-date" => {
                ensure!(date.is_none() && days.is_none(), "Choose one date mode");
                println!("Enter YYYY-MM-DD or press Enter for today");
                let mut line = String::new();
                std::io::stdin().read_line(&mut line)?;
                date = Some(if line.trim().is_empty() {
                    today()
                } else {
                    bing::parse_date(&line)?
                });
            }
            "-d" | "--days" => {
                ensure!(date.is_none() && days.is_none(), "Choose one date mode");
                days = Some(val()?.parse::<usize>()?)
            }
            "--categories" => categories = Some(providers::Feeds::category_list(&val()?)?),
            "--providers" => prefs.feeds = providers::Feeds::parse(&val()?)?,
            "-q" | "--quality" => prefs.resolution = bing::normalize(&val()?.to_lowercase()).into(),
            "-m" | "--market" => market = val()?,
            "-o" | "--output" => {
                prefs.folder = std::env::current_dir()?.join(PathBuf::from(val()?))
            }
            "--dry-run" => dry = true,
            "--overwrite" => overwrite = true,
            "--metadata" => prefs.save_metadata = true,
            "--include-non-wallpaper" => include = true,
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            _ => bail!("Unknown option {arg}\n{HELP}"),
        }
    }
    if let Some(mask) = categories {
        prefs.feeds = if providers_given {
            prefs.feeds.intersect(mask)
        } else {
            mask
        };
        ensure!(
            prefs.feeds.any(),
            "Selected providers do not offer those categories"
        );
    }
    if prefs.feeds.has_openverse() {
        eprintln!("{}", providers::OPENVERSE_NOTICE);
    }
    ensure!(bing::quality_ok(&prefs.resolution), "Invalid resolution");
    if days.is_none() && date.is_none() {
        date = Some(today())
    }
    ensure!(
        date.is_none_or(|d| d <= today()),
        "Choose today or an earlier date"
    );
    let http = bing::client();
    let result = providers::catalog(
        &http,
        date,
        days.unwrap_or(1),
        &market,
        include,
        prefs.feeds,
    )?;
    for e in result.errors.iter().chain(&result.notes) {
        eprintln!("{e}")
    }
    println!(
        "{} photos from {} of {} feeds",
        result.photos.len(),
        result.available,
        result.count
    );
    ensure!(!result.photos.is_empty(), "No photos for this selection");
    let opts = bing::Save {
        folder: &prefs.folder,
        quality: &prefs.resolution,
        metadata: prefs.save_metadata,
        overwrite,
        regional: market != "all",
        remaining: None,
    };
    let mut failed = result.errors.len();
    for p in &result.photos {
        if dry {
            println!(
                "{} · {} · {} · {}",
                p.day,
                p.title,
                p.source_label(),
                p.url(bing::labels(&prefs.resolution)[0])
            );
            continue;
        }
        match opts.run(&http, p, &|| true) {
            Ok(file) => println!(
                "{} {} · {} · {}",
                if file.new { "Saved" } else { "Skipped" },
                file.path.display(),
                p.provider.label(),
                p.credit
            ),
            Err(e) => {
                eprintln!("{e}");
                failed += 1
            }
        }
    }
    ensure!(failed == 0, "{failed} feed or download errors");
    Ok(())
}
fn run() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() {
        return ui::open();
    }
    match args[0].as_str() {
        "--background" => worker::background(),
        "--wake" => worker::wake(args.get(1).context("Missing wake identifier")?.parse()?),
        "--tray" => worker::tray(),
        "--job" => worker::job(),
        "--toggle-pause" => worker::toggle(),
        "--disable" => Plan::default().save(),
        #[cfg(target_os = "linux")]
        "--detach-portable" => platform::detach_portable(std::path::Path::new(
            args.get(1).context("Missing portable installation path")?,
        )),
        "--next" | "--previous" => worker::step(if args[0] == "--next" { 1 } else { -1 })
            .map(|p| println!("{}", p.display())),
        "--check-update" => update::run().map(|v| println!("{v}")),
        "--licenses" => {
            let dest = root().join("ThirdPartyNotices.txt");
            write(&dest, include_bytes!("../ThirdPartyNotices.txt"))?;
            println!("{}", dest.display());
            Ok(())
        }
        "--version" => {
            println!("{}", update::VERSION);
            Ok(())
        }
        _ => cli(args),
    }
}
fn main() {
    // Keep decoder and network bursts from raising glibc's dynamic threshold
    // and leaving large idle arenas behind after a worker exits.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: constant glibc parameters, before starting any app threads.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
    }
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
        }
    }
    if let Err(e) = run() {
        eprintln!("{e:#}");
        if std::env::args().nth(1).is_some_and(|arg| {
            matches!(arg.as_str(), "--job" | "--tray" | "--wake" | "--background")
        }) {
            let _ = write(&root().join("last-error.txt"), e.to_string().as_bytes());
        }
        std::process::exit(1);
    }
}

pub mod analysis;
mod app;
pub mod backend;
pub mod config;
pub mod edit;
pub mod editor;
pub mod fonts;
pub mod i18n;
pub mod interaction;
pub mod keys;
pub mod logging;
pub mod ocr;
pub mod profiler;
pub mod renderer;
pub mod scroll;
pub mod theme;
pub mod tools;
pub mod types;
pub mod ui;
pub mod utils;

use backend::wayland::{clipboard, pin};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const HELP: &str = "\
Usage: {name} [MODE] [OPTIONS]
       {name} --edit [FILE]
       {name} --ocr-daemon [serve|status|stop|calibrate]

Modes (without one, the editor opens):
  -f, --full           Capture the screen right away, no editor
  -w, --window         Capture the active window right away (KDE Plasma, COSMIC,
                       Hyprland, niri, and GNOME with the extension)
  -r, --region [ocr]   Drag a region, releasing the mouse immediately takes the shot.
                       With ocr, reads the text in it instead. Unlike OCR in the editor,
                       it doesn't show any scanning progress: it closes, and when the scan
                       finishes, shows a notification with the outcome.
                       Recommended to use with -t, see below
  -p, --pick           Click a pixel to copy its color as hex, no editor
  -S, --scroll         Start in scrolling capture: pick a region, scroll the page, and
                       the frames are stitched into one long image. Enter saves it,
                       Escape cancels
      --edit [FILE]    Open an image in the editor window instead of taking a shot,
                       reads it from stdin without FILE. The wheel scrolls it, Ctrl+wheel
                       zooms, the middle button drags it
                       For now this window editor mode is used to edit long pictures from
                       scrolling screenshots

Options:
  -m, --monitor        Only the monitor under the pointer (on GNOME needs the extension)
  -d, --delay <SECONDS>
                       Take the shot this long after the launch, e.g. -d 3 or -d 0.5
  -t, --to <LETTERS>   What to do with the shot: c copy, p pin, s save, o write the PNG
                       to stdout, in any order and mix, e.g. -t pc. Defaults to general.to
                       in the config. In the editor, Enter and a double click do this, and
                       any other finish adds it. A bare -t means nothing by default.
                       Only for -r ocr and --pick: r copies the text to the primary selection
                       (middle click). Screenshots ignore r, apps paste only text with the
                       middle click
  -o, --output <DIR>   Save the shot into this directory instead of the configured
                       one, creating it if needed; implies s in --to
  -F, --format <FORMAT>
                       Save and copy the shot as png, webp, avif or jpeg instead of
                       save.file_format in the config. The clipboard offers PNG too,
                       stdout stays PNG
  -n, --nonotify       Disable notifications for this launch
  -s, --speed          Print how long each startup step took to stderr
      --config <PATH>  Use this config file instead of the default location
      --print-default-config
                       Print the default config.toml and exit
  -h, --help           Print this help and exit
  -V, --version        Print the version and exit
";

fn print_help() {
    println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
    println!("{}", env!("CARGO_PKG_DESCRIPTION"));
    println!();
    print!("{}", HELP.replace("{name}", env!("CARGO_PKG_NAME")));
}

fn usage_error(e: impl std::fmt::Display) -> ! {
    eprintln!("{}: {e}", env!("CARGO_PKG_NAME"));
    eprintln!("See --help");
    std::process::exit(2);
}

fn parse_delay(s: &str) -> Result<Duration, &'static str> {
    s.parse::<f64>()
        .ok()
        .and_then(|secs| Duration::try_from_secs_f64(secs).ok())
        .ok_or("expected seconds, e.g. 3 or 0.5")
}

fn parse_launch(
    pargs: &mut pico_args::Arguments,
    started: Instant,
) -> Result<app::Launch, Box<dyn std::error::Error>> {
    let modes = [
        (pargs.contains(["-f", "--full"]), types::Mode::Full),
        (pargs.contains(["-w", "--window"]), types::Mode::Window),
        (pargs.contains(["-r", "--region"]), types::Mode::Region),
        (pargs.contains(["-S", "--scroll"]), types::Mode::Scroll),
        (pargs.contains(["-p", "--pick"]), types::Mode::Pick),
    ];
    let mut picked = modes.iter().filter(|(on, _)| *on).map(|(_, mode)| *mode);
    let mode = picked.next().unwrap_or_default();
    if picked.next().is_some() {
        return Err("pick one mode: --full, --window, --region, --scroll or --pick".into());
    }
    let one_monitor = pargs.contains(["-m", "--monitor"]);
    let output =
        pargs.opt_value_from_os_str(["-o", "--output"], |s| Ok::<_, String>(PathBuf::from(s)))?;
    let speed = pargs.contains(["-s", "--speed"]);
    let shot_at = match pargs.opt_value_from_fn(["-d", "--delay"], parse_delay)? {
        Some(delay) => Some(started.checked_add(delay).ok_or("the delay is too long")?),
        None => None,
    };
    let to = match pargs.opt_value_from_fn(["-t", "--to"], types::Outputs::parse) {
        Err(pico_args::Error::OptionWithoutAValue(_)) => {
            pargs.contains(["-t", "--to"]);
            Some(types::Outputs::default())
        }
        to => to?,
    };
    // since it's -r [ocr], with ocr being optional,
    // i didn't find any other solution but to read 'ocr' after every option,
    // because pico-args takes any next argument as the value of -r
    let mode = if mode == types::Mode::Region {
        match pargs.opt_free_from_str::<String>()?.as_deref() {
            Some("ocr") => types::Mode::Ocr,
            Some(other) => {
                return Err(format!("unknown argument {other:?}, -r only takes ocr").into());
            }
            None => mode,
        }
    } else {
        mode
    };
    Ok(app::Launch {
        mode,
        one_monitor,
        to,
        output,
        speed,
        shot_at,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let mut pargs = pico_args::Arguments::from_env();

    if pargs.contains(["-h", "--help"]) {
        print_help();
        return Ok(());
    }
    if pargs.contains(["-V", "--version"]) {
        println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if pargs.contains("--print-default-config") {
        print!("{}", config::TEMPLATE);
        return Ok(());
    }
    let config_path: Option<PathBuf> =
        pargs.opt_value_from_os_str(config::CONFIG_ARG, |s| Ok::<_, String>(PathBuf::from(s)))?;
    let no_notify = pargs.contains(["-n", backend::notify::NO_NOTIFY_ARG]);
    let format = match pargs.opt_value_from_fn(["-F", "--format"], utils::format::FileFormat::parse)
    {
        Ok(format) => format,
        Err(e) => usage_error(e),
    };
    let launch = match parse_launch(&mut pargs, started) {
        Ok(launch) => launch,
        Err(e) => usage_error(e),
    };
    config::init(config_path, |config| {
        if let Some(format) = format {
            config.save.file_format = format;
        }
        if no_notify {
            config.notifications.enabled = false;
        }
    });

    let mut args = pargs
        .finish()
        .into_iter()
        .map(|s| s.into_string().unwrap_or_default());
    // supplementary processes start before initializing Tokio to avoid inheriting the runtime or its worker threads
    let command = args.next();
    let process = match command.as_deref() {
        Some(clipboard::DAEMON_ARG) => logging::Process::Clipboard,
        Some(pin::PIN_ARG) => logging::Process::Pin,
        Some(edit::EDIT_ARG) => logging::Process::Edit,
        Some(ocr::daemon::DAEMON_ARG) => logging::Process::OcrDaemon,
        Some(other) => usage_error(format!("unknown argument {other:?}")),
        None => logging::Process::Overlay,
    };
    init_process(process);
    match command.as_deref() {
        // wayland clipboard requires the source process to stay alive to serve data.
        // we spawn a short-lived daemon so clipboard managers can fetch the capture
        Some(clipboard::DAEMON_ARG) => {
            clipboard::daemon::cli(args);
            Ok(())
        }
        Some(pin::PIN_ARG) => {
            let result = pin::cli(args);
            if let Err(e) = &result {
                log::error!("pin failed: {e}");
                backend::notify::send_blocking(backend::notify::Notice::PinFailed(e.to_string()));
            }
            result
        }
        Some(edit::EDIT_ARG) => {
            let result = edit::cli(args, launch);
            if let Err(e) = &result {
                log::error!("editor failed: {e}");
            }
            result
        }
        Some(ocr::daemon::DAEMON_ARG) => ocr::daemon::cli(args),
        Some(other) => usage_error(format!("unknown argument {other:?}")),
        None => tokio::runtime::Runtime::new()?.block_on(async {
            let result = match wayland_client::Connection::connect_to_env() {
                Ok(conn) => app::run(conn, launch).await,
                Err(e) => Err(format!("can't connect to Wayland: {e}").into()),
            };
            if let Err(e) = &result {
                log::error!("screenshot failed: {e}");
                backend::notify::send(backend::notify::Notice::Failed(e.to_string())).await;
            }
            result
        }),
    }
}

fn init_process(process: logging::Process) {
    logging::init(process);
    if process != logging::Process::Clipboard {
        i18n::init();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> pico_args::Arguments {
        pico_args::Arguments::from_vec(list.iter().map(Into::into).collect())
    }

    fn mode(list: &[&str]) -> Result<types::Mode, String> {
        parse_launch(&mut args(list), Instant::now())
            .map(|launch| launch.mode)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn region_takes_an_optional_ocr() {
        assert_eq!(mode(&["-r"]), Ok(types::Mode::Region));
        assert_eq!(mode(&["-r", "ocr"]), Ok(types::Mode::Ocr));
        assert_eq!(mode(&["--region", "ocr"]), Ok(types::Mode::Ocr));
        assert_eq!(mode(&["-rm", "ocr"]), Ok(types::Mode::Ocr));
        assert_eq!(mode(&["-r", "-t", "c", "ocr"]), Ok(types::Mode::Ocr));
        assert_eq!(mode(&["-r", "-o", "ocr"]), Ok(types::Mode::Region));
        assert_eq!(mode(&["-p"]), Ok(types::Mode::Pick));
        assert_eq!(mode(&["--pick"]), Ok(types::Mode::Pick));
        assert!(mode(&["-p", "-r"]).is_err());
    }

    fn edit_launch(list: &[&str]) -> (Option<types::Outputs>, Option<PathBuf>, Vec<String>) {
        let mut pargs = args(list);
        let launch = parse_launch(&mut pargs, Instant::now()).unwrap();
        let rest = pargs
            .finish()
            .into_iter()
            .map(|s| s.into_string().unwrap())
            .collect();
        (launch.to, launch.output, rest)
    }

    #[test]
    fn edit_takes_to_and_output_around_the_file() {
        let copy = Some(types::Outputs::parse("c").unwrap());
        let rest = vec!["--edit".to_string(), "a.png".to_string()];
        let dir = Some(PathBuf::from("dir"));
        assert_eq!(
            edit_launch(&["--edit", "a.png", "-t", "c"]),
            (copy, None, rest.clone())
        );
        assert_eq!(
            edit_launch(&["--edit", "-t", "c", "a.png"]),
            (copy, None, rest.clone())
        );
        assert_eq!(
            edit_launch(&["-o", "dir", "--edit", "a.png"]),
            (None, dir.clone(), rest.clone())
        );
        assert_eq!(
            edit_launch(&["--edit", "a.png", "-o", "dir", "-t", "c"]),
            (copy, dir, rest)
        );
    }

    #[test]
    fn edit_takes_bare_and_combined_to() {
        let none = Some(types::Outputs::default());
        let rest = vec!["--edit".to_string(), "-".to_string()];
        assert_eq!(
            edit_launch(&["--edit", "-", "-t"]),
            (none, None, rest.clone())
        );
        assert_eq!(
            edit_launch(&["--edit", "-", "-t", ""]),
            (none, None, rest.clone())
        );
        let both = Some(types::Outputs::parse("cs").unwrap());
        assert_eq!(
            edit_launch(&["--edit", "-", "-t", "cs"]),
            (both, None, rest)
        );
    }

    #[test]
    fn edit_leaves_unknown_arguments_for_the_cli() {
        let (_, _, rest) = edit_launch(&["--edit", "a.png", "extra", "-t", "c"]);
        assert_eq!(rest, ["--edit", "a.png", "extra"]);
    }

    #[test]
    fn region_rejects_any_other_word() {
        assert!(mode(&["-r", "nope"]).is_err());
    }
}

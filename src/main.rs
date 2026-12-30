use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use gitfork::adapters::git::{GitRepository, GitWorkspace};
use gitfork::adapters::tui::App;
use gitfork::adapters::tui::layout::Sizes;
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Exit code for a command line that could not be understood.
const USAGE_ERROR: u8 = 2;

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    /// Open the repository at this path, or at the current directory.
    Open(Option<PathBuf>),
    Version,
    Help,
}

/// Reads the arguments after the program name. `--help` and `--version` win
/// wherever they appear, as they do in most command-line tools.
fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut path = None;
    let mut wanted = None;

    for argument in arguments {
        let text = argument.to_string_lossy();
        match text.as_ref() {
            "-h" | "--help" => wanted = Some(Command::Help),
            // Help answers more than the version does, so it is kept.
            "-V" | "--version" => wanted = wanted.or(Some(Command::Version)),
            option if option.starts_with('-') && option != "-" => {
                return Err(format!("unknown option '{option}'"));
            }
            _ if path.is_some() => {
                return Err(format!("expected one path, got a second one: '{text}'"));
            }
            _ => path = Some(PathBuf::from(argument)),
        }
    }

    Ok(wanted.unwrap_or(Command::Open(path)))
}

fn help() -> String {
    format!(
        "gitfork {VERSION}
{description}

Usage: gitfork [PATH]

Arguments:
  [PATH]  Repository to open, or any folder inside it [default: current folder]

Options:
  -h, --help     Print this help
  -V, --version  Print the version

Inside gitfork, the bottom line lists the keys; press q to quit.
",
        description = env!("CARGO_PKG_DESCRIPTION")
    )
}

fn main() -> ExitCode {
    let command = match parse(env::args_os().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("gitfork: {message}\nTry 'gitfork --help'.");
            return ExitCode::from(USAGE_ERROR);
        }
    };

    match command {
        Command::Version => println!("gitfork {VERSION}"),
        Command::Help => print!("{}", help()),
        Command::Open(path) => {
            if let Err(error) = run(path) {
                eprintln!("gitfork: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn run(path: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let path = match path {
        Some(path) => path,
        None => env::current_dir()?,
    };

    let repository = GitRepository::open(&path)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    // Other projects are looked for under the home directory.
    let workspace = GitWorkspace::new(env::home_dir().into_iter().collect());
    // Panels start with the sizes the last session ended with.
    let layout = layout_file(env::var_os("XDG_CONFIG_HOME"), env::home_dir());
    let sizes = layout.as_deref().map_or_else(Sizes::default, load_sizes);
    let mut app = App::new(workspace, repository, now, sizes)?
        .with_terminal_symbols(terminal_draws_extra_symbols());
    let result = ratatui::run(|terminal| {
        // Mouse reporting lets borders be dragged; it is turned off again
        // before the terminal is handed back.
        execute!(io::stdout(), EnableMouseCapture)?;
        let result = app.run(terminal);
        execute!(io::stdout(), DisableMouseCapture)?;
        result
    });

    // Not being able to remember the sizes is no reason to fail the session.
    if let Some(file) = &layout
        && let Err(error) = save_sizes(file, app.sizes())
    {
        eprintln!("gitfork: could not save the panel sizes: {error}");
    }
    result?;
    Ok(())
}

/// The file that remembers the panel sizes between sessions:
/// `$XDG_CONFIG_HOME/gitfork/layout`, or `~/.config/gitfork/layout` when that
/// variable does not name a directory.
fn layout_file(config_home: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    // The specification tells to ignore a value that is not an absolute path.
    let config = config_home
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| home.join(".config")))?;
    Some(config.join("gitfork").join("layout"))
}

/// The sizes saved in `file`. A file that is missing or cannot be read means
/// the defaults.
fn load_sizes(file: &Path) -> Sizes {
    fs::read_to_string(file).map_or_else(|_| Sizes::default(), |text| Sizes::from_text(&text))
}

fn save_sizes(file: &Path, sizes: Sizes) -> io::Result<()> {
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    fs::write(file, sizes.to_text())
}

/// True for the terminals known to draw the branch symbols (`U+F5D0` to
/// `U+F60D`) and the Nerd Fonts icons themselves, whatever the font.
fn terminal_draws_extra_symbols() -> bool {
    matches!(
        env::var("TERM").as_deref(),
        Ok("xterm-kitty" | "xterm-ghostty")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Result<Command, String> {
        parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_open_the_current_directory() {
        assert_eq!(parsed(&[]), Ok(Command::Open(None)));
    }

    #[test]
    fn a_path_opens_that_repository() {
        assert_eq!(
            parsed(&["/work/pathsys"]),
            Ok(Command::Open(Some(PathBuf::from("/work/pathsys"))))
        );
    }

    #[test]
    fn version_and_help_have_a_long_and_a_short_form() {
        assert_eq!(parsed(&["--version"]), Ok(Command::Version));
        assert_eq!(parsed(&["-V"]), Ok(Command::Version));
        assert_eq!(parsed(&["--help"]), Ok(Command::Help));
        assert_eq!(parsed(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn help_and_version_win_over_a_path() {
        assert_eq!(parsed(&["/work/pathsys", "--help"]), Ok(Command::Help));
        assert_eq!(
            parsed(&["--version", "/work/pathsys"]),
            Ok(Command::Version)
        );
    }

    #[test]
    fn unknown_option_is_rejected_by_name() {
        assert_eq!(
            parsed(&["--verbose"]),
            Err("unknown option '--verbose'".to_owned())
        );
    }

    #[test]
    fn second_path_is_rejected() {
        assert_eq!(
            parsed(&["/work/one", "/work/two"]),
            Err("expected one path, got a second one: '/work/two'".to_owned())
        );
    }

    #[test]
    fn help_shows_the_version_the_usage_and_every_option() {
        let help = help();

        assert!(help.starts_with(&format!("gitfork {VERSION}\n")), "{help}");
        for text in ["Usage: gitfork [PATH]", "-h, --help", "-V, --version"] {
            assert!(help.contains(text), "{text} missing in:\n{help}");
        }
        assert!(help.ends_with('\n'));
    }

    fn custom_sizes() -> Sizes {
        Sizes {
            proportional: false,
            left: 60,
            status: 4,
            ..Sizes::default()
        }
    }

    #[test]
    fn layout_file_lives_under_the_xdg_config_directory() {
        let file = layout_file(Some("/custom/config".into()), Some("/home/jp".into()));

        assert_eq!(file, Some(PathBuf::from("/custom/config/gitfork/layout")));
    }

    #[test]
    fn layout_file_falls_back_to_dot_config_in_the_home_directory() {
        let expected = Some(PathBuf::from("/home/jp/.config/gitfork/layout"));

        assert_eq!(layout_file(None, Some("/home/jp".into())), expected);
        // The specification tells to ignore a value that is empty or relative.
        assert_eq!(
            layout_file(Some("".into()), Some("/home/jp".into())),
            expected
        );
        assert_eq!(
            layout_file(Some("relative/config".into()), Some("/home/jp".into())),
            expected
        );
    }

    #[test]
    fn nowhere_to_remember_the_sizes_without_a_config_or_home_directory() {
        assert_eq!(layout_file(None, None), None);
    }

    #[test]
    fn saved_sizes_are_read_back_and_the_directory_is_made_on_the_way() {
        let config = tempfile::tempdir().unwrap();
        let file = config.path().join("gitfork").join("layout");

        save_sizes(&file, custom_sizes()).unwrap();

        assert_eq!(load_sizes(&file), custom_sizes());
        // Saving again replaces what was there.
        save_sizes(&file, Sizes::default()).unwrap();
        assert_eq!(load_sizes(&file), Sizes::default());
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            Sizes::default().to_text()
        );
    }

    #[test]
    fn missing_or_unreadable_file_means_the_default_sizes() {
        let config = tempfile::tempdir().unwrap();

        assert_eq!(load_sizes(&config.path().join("layout")), Sizes::default());
        // A directory where the file should be cannot be read as text.
        assert_eq!(load_sizes(config.path()), Sizes::default());
    }

    #[test]
    fn file_with_unknown_keys_still_gives_the_sizes_it_knows() {
        let config = tempfile::tempdir().unwrap();
        let file = config.path().join("layout");
        fs::write(&file, "theme=dark\nleft=60\nproportional=false\nstatus=4\n").unwrap();

        assert_eq!(load_sizes(&file), custom_sizes());
    }
}

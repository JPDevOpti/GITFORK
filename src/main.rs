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

/// Usage: `gitfork [path]`. Opens the repository containing `path`, or the
/// current directory when no path is given.
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gitfork: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let path = match env::args_os().nth(1) {
        Some(argument) => PathBuf::from(argument),
        None => env::current_dir()?,
    };

    let repository = GitRepository::open(&path)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    // Other projects are looked for under the home directory.
    let workspace = GitWorkspace::new(env::home_dir().into_iter().collect());
    // Panels start with the sizes the last session ended with.
    let layout = layout_file(env::var_os("XDG_CONFIG_HOME"), env::home_dir());
    let sizes = layout.as_deref().map_or_else(Sizes::default, load_sizes);
    let mut app = App::new(workspace, repository, now, sizes)?;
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

#[cfg(test)]
mod tests {
    use super::*;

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

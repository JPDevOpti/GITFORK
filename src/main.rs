use std::env;
use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use gitfork::adapters::git::{GitRepository, GitWorkspace};
use gitfork::adapters::tui::App;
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
    let mut app = App::new(workspace, repository, now)?;
    ratatui::run(|terminal| {
        // Mouse reporting lets borders be dragged; it is turned off again
        // before the terminal is handed back.
        execute!(io::stdout(), EnableMouseCapture)?;
        let result = app.run(terminal);
        execute!(io::stdout(), DisableMouseCapture)?;
        result
    })?;
    Ok(())
}

use std::process::ExitCode;

use sdr::cli::App;

fn main() -> ExitCode {
    App::from_env().run()
}

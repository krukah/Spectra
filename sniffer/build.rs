use std::io::{self, Write};
use std::process::ExitCode;

/// esp-generate's linker helper: the linker re-runs this script with
/// `<kind> <symbol>` on a link error, and it prints a hint for the usual causes.
struct LinkerError {
    kind: String,
    what: String,
}

impl LinkerError {
    /// `None` when cargo runs this as an ordinary build script.
    fn from_args() -> Option<Self> {
        let mut args = std::env::args().skip(1);
        let kind = args.next()?;
        Some(Self {
            kind,
            what: args.next().unwrap_or_default(),
        })
    }

    /// Only undefined symbols have a hint; "missing-lib" has nothing helpful yet.
    fn report(&self) -> io::Result<ExitCode> {
        if self.kind() != "undefined-symbol" {
            return Ok(ExitCode::FAILURE);
        }
        if let Some(hint) = self.hint() {
            writeln!(io::stderr().lock(), "\n💡 {hint}\n")?;
        }
        Ok(ExitCode::SUCCESS)
    }

    fn hint(&self) -> Option<&'static str> {
        match self.what() {
            what if what.starts_with("_defmt_") => Some(
                "`defmt` not found - make sure `defmt.x` is added as a linker script and you have included `use defmt_rtt as _;`",
            ),
            "_stack_start" => Some("Is the linker script `linkall.x` missing?"),
            what if what.starts_with("esp_rtos_") => Some(
                "`esp-radio` has no scheduler enabled. Make sure you have initialized `esp-rtos` or provided an external scheduler.",
            ),
            "embedded_test_linker_file_not_added_to_rustflags" => {
                Some("`embedded-test` not found - make sure `embedded-test.x` is added as a linker script for tests")
            }
            "free"
            | "malloc"
            | "calloc"
            | "get_free_internal_heap_size"
            | "malloc_internal"
            | "realloc_internal"
            | "calloc_internal"
            | "free_internal" => {
                Some("Did you forget the `esp-alloc` dependency or didn't enable the `compat` feature on it?")
            }
            _ => None,
        }
    }

    fn kind(&self) -> &str {
        self.kind.as_str()
    }

    fn what(&self) -> &str {
        self.what.as_str()
    }
}

fn main() -> io::Result<ExitCode> {
    if let Some(error) = LinkerError::from_args() {
        return error.report();
    }
    let mut out = io::stdout().lock();
    let script = std::env::current_exe()?;
    writeln!(out, "cargo:rustc-link-arg=-Wl,--error-handling-script={}", script.display())?;
    // linkall.x must be the last linker script, or flip-link may break.
    writeln!(out, "cargo:rustc-link-arg=-Tlinkall.x")?;
    Ok(ExitCode::SUCCESS)
}

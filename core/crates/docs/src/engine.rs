//! The LaTeX engine behind `compile_tex`. `TectonicCli` shells out to the `tectonic` binary exactly like
//! `latex.py` did; an in-process engine (the `tectonic` crate) can implement `Engine` later without touching
//! the rest of the crate.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use types::{Error, Result};

/// First compile downloads packages, hence the generous limit (same as `COMPILE_TIMEOUT` in latex.py).
pub const COMPILE_TIMEOUT: Duration = Duration::from_secs(180);

/// Env var naming the tectonic binary to use instead of the one found on PATH.
pub const TECTONIC_ENV: &str = "JOBTRACKER_TECTONIC";

/// What an engine run produced. `success` is the engine's own verdict (exit status); `compile_tex` also
/// requires `main.pdf` to exist before calling the compile ok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineOutput {
    pub success: bool,
    /// stdout followed by stderr, unfiltered.
    pub output: String,
}

pub trait Engine: Send + Sync {
    /// Compile `main_tex` (a file inside `work_dir`), leaving `main.pdf` next to it on success. TeX errors
    /// are not `Err`: they come back in `output` with `success == false`. `Err` is for I/O failures.
    fn compile(&self, main_tex: &Path, work_dir: &Path) -> Result<EngineOutput>;
}

/// `tectonic -X compile main.tex --untrusted --keep-logs`, run in the work dir, killed after `timeout`.
#[derive(Debug, Clone)]
pub struct TectonicCli {
    /// None when no binary was found; compiles then fail with the "not installed" message.
    pub program: Option<PathBuf>,
    pub timeout: Duration,
}

impl Default for TectonicCli {
    fn default() -> Self {
        Self::from_env()
    }
}

impl TectonicCli {
    /// `$JOBTRACKER_TECTONIC`, else the binary bundled with the app, else `tectonic` on PATH, else the Homebrew
    /// locations (GUI apps on macOS do not inherit the shell PATH).
    pub fn from_env() -> Self {
        let program = std::env::var_os(TECTONIC_ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                let exe = std::env::current_exe().ok()?;
                bundled_path(&exe).filter(|p| p.is_file())
            })
            .or_else(|| find_on_path("tectonic"))
            .or_else(|| {
                ["/opt/homebrew/bin/tectonic", "/usr/local/bin/tectonic"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|p| p.is_file())
            });
        TectonicCli {
            program,
            timeout: COMPILE_TIMEOUT,
        }
    }

    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        TectonicCli {
            program: Some(program.into()),
            timeout: COMPILE_TIMEOUT,
        }
    }

    pub fn is_available(&self) -> bool {
        self.program.is_some()
    }
}

/// Shown as the compile error when no binary was found. The apps bundle Tectonic and point
/// `JOBTRACKER_TECTONIC` at it, so this is what a development build or the CLI reports.
#[cfg(target_os = "macos")]
const NOT_INSTALLED: &str = "tectonic is not installed: brew install tectonic";
#[cfg(windows)]
const NOT_INSTALLED: &str =
    "tectonic is not installed: put tectonic.exe on PATH or set JOBTRACKER_TECTONIC to its full path";
#[cfg(not(any(target_os = "macos", windows)))]
const NOT_INSTALLED: &str =
    "tectonic is not installed: put tectonic on PATH or set JOBTRACKER_TECTONIC to its full path";

impl Engine for TectonicCli {
    fn compile(&self, main_tex: &Path, work_dir: &Path) -> Result<EngineOutput> {
        let Some(program) = &self.program else {
            return Ok(EngineOutput {
                success: false,
                output: NOT_INSTALLED.into(),
            });
        };
        let file_name = main_tex.file_name().unwrap_or(main_tex.as_os_str());
        let mut command = Command::new(program);
        command
            .args(["-X", "compile"])
            .arg(file_name)
            .args(["--untrusted", "--keep-logs"])
            .current_dir(work_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: a GUI app starting a console program would otherwise flash a console window.
            command.creation_flags(0x0800_0000);
        }
        let spawned = command.spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(EngineOutput {
                    success: false,
                    output: NOT_INSTALLED.into(),
                })
            }
            Err(e) => return Err(Error::Latex(format!("could not start {}: {e}", program.display()))),
        };
        let stdout = child.stdout.take().map(drain);
        let stderr = child.stderr.take().map(drain);

        let deadline = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(e) => {
                    let _ = child.kill();
                    return Err(Error::Latex(format!("waiting for tectonic: {e}")));
                }
            }
        };
        let collect = |h: Option<thread::JoinHandle<String>>| h.and_then(|h| h.join().ok()).unwrap_or_default();
        let (out, err) = (collect(stdout), collect(stderr));
        Ok(match status {
            Some(status) => EngineOutput {
                success: status.success(),
                output: out + &err,
            },
            None => EngineOutput {
                success: false,
                output: format!("compile timed out after {}s", self.timeout.as_secs()),
            },
        })
    }
}

fn drain(mut r: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

/// The file name of an executable called `name` on this platform (`tectonic.exe` on Windows).
fn executable_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Where the macOS app ships its own Tectonic: `JobTracker.app/Contents/Helpers/tectonic`, next to the
/// `Contents/MacOS` folder holding the running executable (`apps/macos/scripts/fetch-tectonic.sh`).
pub(crate) fn bundled_path(exe: &Path) -> Option<PathBuf> {
    let contents = exe.parent()?.parent()?;
    Some(contents.join("Helpers").join("tectonic"))
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    find_in(&std::env::var_os("PATH")?, &executable_name(name))
}

fn find_in(path: &std::ffi::OsStr, file_name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|dir| dir.join(file_name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_platform_executable_on_a_search_path() {
        let dir = std::env::temp_dir().join(format!("jobtracker-engine-{}", std::process::id()));
        let empty = dir.join("empty");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(executable_name("tectonic"));
        std::fs::write(&exe, b"").unwrap();

        let path = std::env::join_paths([&empty, &bin]).unwrap();
        assert_eq!(find_in(&path, &executable_name("tectonic")), Some(exe));
        assert_eq!(find_in(&path, &executable_name("missing")), None);
        assert_eq!(executable_name("tectonic").ends_with(".exe"), cfg!(windows));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

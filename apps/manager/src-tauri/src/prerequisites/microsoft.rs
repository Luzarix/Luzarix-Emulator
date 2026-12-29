// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Microsoft's own installers: downloaded over HTTPS, run only when Microsoft signed the file. Nothing else on the
//! system changes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{AppError, AppResult};

/// The whole download, in seconds.
const DOWNLOAD_LIMIT: &str = "600";
/// The exit codes of the checking script below; Microsoft's installers use their own (3010, 1638, ...).
const NOT_SIGNED: i32 = 90;
pub const NOT_STARTED: i32 = 91;
/// The environment variable that names the downloaded file for the script.
const FILE_VARIABLE: &str = "LUZ_MICROSOFT_INSTALLER";

pub struct Installer {
    /// Microsoft's permanent link to the newest one.
    pub url: &'static str,
    pub file_name: &'static str,
    pub arguments: &'static [&'static str],
    /// Asks for the administrator permission (Windows shows its prompt).
    pub elevated: bool,
}

impl Installer {
    /// What runs, as the user reads it.
    pub fn command_line(&self) -> String {
        format!("{} {}", self.file_name, self.arguments.join(" "))
    }

    /// Downloads, checks and runs it; blocks until it ends (a minute or two, longer while a permission prompt waits).
    /// Its exit code, or `NOT_STARTED`.
    pub fn run(&self) -> AppResult<i32> {
        let folder =
            std::env::temp_dir().join(format!("luzarix-{}-{}", self.file_name, std::process::id()));
        fs::create_dir_all(&folder)?;
        let file = folder.join(self.file_name);
        let code = self
            .download(&file)
            .and_then(|()| self.check_and_run(&file));
        let _ = fs::remove_dir_all(&folder);
        match code? {
            NOT_SIGNED => Err(AppError::runtime(
                "The downloaded file is not signed by Microsoft; it was not run",
            )),
            code => Ok(code),
        }
    }

    /// Windows ships `curl.exe` (Windows 10 and later): no download code of our own, and no console window. A redirect
    /// away from HTTPS is refused.
    fn download(&self, file: &Path) -> AppResult<()> {
        let mut command = Command::new(system32().join("curl.exe"));
        command
            .args([
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--silent",
                "--show-error",
                "--connect-timeout",
                "30",
                "--max-time",
                DOWNLOAD_LIMIT,
            ])
            .arg("--output")
            .arg(file)
            .arg(self.url);
        let output = hidden(&mut command).output()?;
        if output.status.success() && file.is_file() {
            return Ok(());
        }
        let reason = String::from_utf8_lossy(&output.stderr);
        Err(AppError::runtime(format!(
            "The download from Microsoft failed: {}",
            reason.trim()
        )))
    }

    /// Checks the signature (a valid one of Microsoft Corporation), then starts the file and waits for it. The file
    /// comes through the environment, so no path is ever part of the script text.
    fn script(&self) -> String {
        let arguments: Vec<String> = self
            .arguments
            .iter()
            .map(|argument| format!("'{argument}'"))
            .collect();
        let verb = if self.elevated { "-Verb RunAs " } else { "" };
        format!(
            "$ErrorActionPreference='Stop'; $file=$env:{FILE_VARIABLE}; \
             $signature=Get-AuthenticodeSignature -LiteralPath $file; \
             if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*') {{ exit {NOT_SIGNED} }}; \
             try {{ $process=Start-Process -FilePath $file -ArgumentList {} {verb}-Wait -PassThru }} catch {{ exit {NOT_STARTED} }}; \
             exit $process.ExitCode",
            arguments.join(",")
        )
    }

    fn check_and_run(&self, file: &Path) -> AppResult<i32> {
        let shell = system32()
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        let mut command = Command::new(shell);
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", &self.script()])
            .env(FILE_VARIABLE, file);
        let status = hidden(&mut command).status()?;
        status
            .code()
            .ok_or_else(|| AppError::runtime("Microsoft's installer was stopped"))
    }
}

fn system32() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32")
}

#[cfg(windows)]
fn hidden(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
fn hidden(command: &mut Command) -> &mut Command {
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: Installer = Installer {
        url: "https://example.invalid/any.exe",
        file_name: "any.exe",
        arguments: &["/silent", "/install"],
        elevated: false,
    };

    #[test]
    fn the_script_checks_the_signature_before_it_runs_anything() {
        let script = ANY.script();
        let check = script.find("Get-AuthenticodeSignature").unwrap();
        let run = script.find("Start-Process").unwrap();
        assert!(check < run);
        assert!(script.contains("'/silent','/install' -Wait"));
        assert!(script.contains("$env:LUZ_MICROSOFT_INSTALLER"));
        assert!(
            !script.contains('"'),
            "double quotes would break the command line"
        );
    }

    #[test]
    fn only_an_elevated_one_asks_for_the_permission() {
        assert!(!ANY.script().contains("RunAs"));
        let elevated = Installer {
            elevated: true,
            ..ANY
        };
        assert!(elevated.script().contains("-Verb RunAs -Wait"));
    }

    #[cfg(windows)]
    #[test]
    fn a_file_microsoft_did_not_sign_is_not_run() {
        let ours = std::env::current_exe().unwrap();
        assert_eq!(ANY.check_and_run(&ours).unwrap(), NOT_SIGNED);
    }

    #[cfg(windows)]
    #[test]
    fn nothing_is_downloaded_without_encryption() {
        let plain = Installer {
            url: "http://127.0.0.1:9/any.exe",
            ..ANY
        };
        let error = plain.run().unwrap_err();
        assert!(error.message.contains("http"), "{}", error.message);
    }
}

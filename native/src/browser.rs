//! Finds a local Chromium-based browser and takes headless screenshots with a deadline and a
//! private profile, so the user's own browser session is never touched.

use crate::error::{JdwError, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        let apps = [
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Chromium.app/Contents/MacOS/Chromium",
            "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "Brave Browser.app/Contents/MacOS/Brave Browser",
        ];
        let mut roots = vec![PathBuf::from("/Applications")];
        if let Some(h) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(h).join("Applications"));
        }
        for r in &roots {
            for a in apps {
                out.push(r.join(a));
            }
        }
    } else if cfg!(windows) {
        let rels = [
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
        ];
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
            if let Some(base) = std::env::var_os(var) {
                for r in rels {
                    out.push(PathBuf::from(&base).join(r));
                }
            }
        }
    } else if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in [
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
                "microsoft-edge",
                "brave-browser",
            ] {
                out.push(dir.join(name));
            }
        }
    }
    out
}

pub fn find() -> Result<PathBuf> {
    if let Some(b) = std::env::var_os("JDW_BROWSER") {
        let p = PathBuf::from(b);
        if p.is_file() {
            return Ok(p);
        }
        return Err(JdwError::new(format!(
            "JDW_BROWSER points to {}, which is not a file",
            p.display()
        )));
    }
    candidates().into_iter().find(|p| p.is_file()).ok_or_else(|| {
        JdwError::new("no Chrome, Edge, Chromium or Brave found for rendering").hint(
            "install Google Chrome or Microsoft Edge, or set JDW_BROWSER to a Chromium-based browser",
        )
    })
}

pub struct Shot<'a> {
    pub browser: &'a Path,
    pub profile: &'a Path,
    pub url: &'a str,
    pub out: &'a Path,
    pub width: u32,
    pub height: u32,
    pub deadline: Duration,
}

pub fn screenshot(s: &Shot) -> Result<()> {
    let _ = std::fs::remove_file(s.out);
    let mut child = Command::new(s.browser)
        .args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--mute-audio",
            "--hide-scrollbars",
            "--force-device-scale-factor=1",
        ])
        .arg(format!("--user-data-dir={}", s.profile.display()))
        .arg(format!("--window-size={},{}", s.width, s.height))
        .arg("--virtual-time-budget=20000")
        .arg(format!("--screenshot={}", s.out.display()))
        .arg(s.url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| JdwError::new(format!("could not start {}: {e}", s.browser.display())))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > s.deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(JdwError::new(format!(
                    "the browser did not finish within {} s",
                    s.deadline.as_secs()
                )));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(JdwError::new(format!("browser failed: {e}"))),
        }
    }
    match std::fs::metadata(s.out) {
        Ok(m) if m.len() > 0 => Ok(()),
        _ => Err(JdwError::new("the browser wrote no screenshot")),
    }
}

/// Runs a page in headless mode in real time (no virtual time, no screenshot) until `done()` is
/// true, the browser exits, or the deadline passes; the browser is always stopped before returning.
/// Used by showcase renders, which draw progressively and deliver their image over loopback.
pub fn run_until(
    browser: &Path,
    profile: &Path,
    url: &str,
    width: u32,
    height: u32,
    deadline: Duration,
    done: &dyn Fn() -> bool,
) -> Result<()> {
    let mut child = Command::new(browser)
        .args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--mute-audio",
            "--hide-scrollbars",
            "--force-device-scale-factor=1",
            "--disable-background-timer-throttling",
            "--disable-renderer-backgrounding",
            "--disable-backgrounding-occluded-windows",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--window-size={width},{height}"))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| JdwError::new(format!("could not start {}: {e}", browser.display())))?;
    let start = Instant::now();
    let outcome = loop {
        if done() {
            break Ok(());
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                break Err(JdwError::new(
                    "the browser exited before the image was delivered",
                ))
            }
            Ok(None) if start.elapsed() > deadline => {
                break Err(JdwError::new(format!(
                    "the image was not delivered within {} s",
                    deadline.as_secs()
                )))
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => break Err(JdwError::new(format!("browser failed: {e}"))),
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    outcome
}

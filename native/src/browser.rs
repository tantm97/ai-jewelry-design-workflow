//! Finds a local Chromium-based browser and takes headless screenshots with a deadline and a
//! private profile, so the user's own browser session is never touched.
//!
//! A command that is stopped (Ctrl+C, a terminate or hang-up signal, a kill) must not leave its
//! browser running or its profile on disk. The standard library cannot catch signals, so each
//! browser command starts a watchdog: a second `jdw` process that holds a pipe from the command and
//! cleans up when the pipe closes without the word "done".

use crate::error::{JdwError, Result};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

/// Profile folders in the temp folder: `jdw-browser-<pid>` (drafts) and `jdw-showcase-<pid>`.
const PROFILE_KINDS: [&str; 2] = ["browser", "showcase"];

/// The pid in a profile folder's name, or None when the name is not one of ours.
fn profile_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("jdw-")?;
    let (kind, pid) = rest.split_once('-')?;
    if !PROFILE_KINDS.contains(&kind) || pid.is_empty() || pid.len() > 10 {
        return None;
    }
    pid.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| pid.parse().ok())?
}

/// A folder directly in the temp folder with a profile name: the only thing ever removed here.
fn is_profile(path: &Path) -> bool {
    path.parent() == Some(std::env::temp_dir().as_path())
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(profile_pid)
            .is_some()
}

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
}

/// Whether a process with this id exists. Unknown (the system tool did not run) counts as yes.
fn pid_alive(pid: u32) -> bool {
    if cfg!(windows) {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => true,
        }
    } else {
        quiet(Command::new("ps").args(["-p", &pid.to_string()]))
            .status()
            .map(|s| s.success())
            .unwrap_or(true)
    }
}

/// Stops a browser and its helper processes. On Unix the browser leads its own process group.
fn kill_tree(pid: u32) {
    let _ = if cfg!(windows) {
        quiet(Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"])).status()
    } else {
        quiet(Command::new("kill").args(["-s", "KILL", "--", &format!("-{pid}")])).status()
    };
}

/// Starts a process in its own process group, so a Ctrl+C in the terminal reaches `jdw` only and
/// the group can be stopped as one.
fn own_group(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
        cmd.creation_flags(0x0000_0200 | 0x0800_0000);
    }
    cmd
}

fn remove_folder(dir: &Path) {
    // A browser that was just killed may still be letting go of its files.
    for _ in 0..15 {
        let _ = std::fs::remove_dir_all(dir);
        if !dir.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Removes the profile folders in `tmp` whose owning process is gone; returns how many.
fn remove_stale_in(tmp: &Path, alive: &dyn Fn(u32) -> bool) -> usize {
    let mut removed = 0;
    for e in std::fs::read_dir(tmp).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = profile_pid(&name) else {
            continue;
        };
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir && pid != std::process::id() && !alive(pid) {
            let _ = std::fs::remove_dir_all(e.path());
            removed += 1;
        }
    }
    removed
}

/// What the watchdog knows about the command it watches.
#[derive(Default)]
struct Watch {
    profile: Option<PathBuf>,
    records: Vec<PathBuf>,
    browser: Option<u32>,
}

impl Watch {
    /// Takes one message from the command; true when the command ended normally. The messages are
    /// checked like any input: only a profile folder of ours, only a few status files.
    fn apply(&mut self, line: &str) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if v["done"] == true {
            return true;
        }
        if let Some(p) = v["profile"].as_str().map(PathBuf::from) {
            self.profile = is_profile(&p).then_some(p);
        }
        if let Some(list) = v["records"].as_array() {
            self.records = list
                .iter()
                .take(64)
                .filter_map(|r| r.as_str().map(PathBuf::from))
                .collect();
        }
        if let Some(b) = v.get("browser") {
            self.browser = b
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 1);
        }
        false
    }

    /// The command is gone without saying "done": stop its browser, remove its profile, and mark
    /// the showcase images it had not finished.
    fn clean_up(&self) {
        if let Some(pid) = self.browser {
            kill_tree(pid);
        }
        for r in &self.records {
            crate::showcase::mark_interrupted(r);
        }
        if let Some(p) = &self.profile {
            remove_folder(p);
        }
    }
}

/// `jdw watchdog`: reads the command's messages until its pipe closes.
pub fn watchdog() {
    let mut watch = Watch::default();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if watch.apply(&line) {
            return;
        }
    }
    watch.clean_up();
}

/// The private profile of one browser command and the watchdog that cleans up after it if the
/// command is stopped. Dropping it removes the profile and dismisses the watchdog.
pub struct Session {
    profile: PathBuf,
    watchdog: Option<(Child, ChildStdin)>,
}

impl Session {
    /// `kind` is "browser" or "showcase"; `records` are the showcase status files to mark as
    /// interrupted. Also removes profiles left by commands that are no longer running.
    pub fn start(kind: &str, records: &[PathBuf]) -> Session {
        let tmp = std::env::temp_dir();
        remove_stale_in(&tmp, &pid_alive);
        let profile = tmp.join(format!("jdw-{kind}-{}", std::process::id()));
        let watchdog = std::env::current_exe().ok().and_then(|exe| {
            let mut child = own_group(Command::new(exe).arg("watchdog").current_dir(&tmp))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let stdin = child.stdin.take()?;
            Some((child, stdin))
        });
        let s = Session { profile, watchdog };
        s.tell(&json!({ "profile": s.profile, "records": records }));
        s
    }

    pub fn profile(&self) -> &Path {
        &self.profile
    }

    fn tell(&self, v: &Value) {
        if let Some((_, pipe)) = &self.watchdog {
            let mut pipe: &ChildStdin = pipe;
            let _ = pipe.write_all(format!("{v}\n").as_bytes());
            let _ = pipe.flush();
        }
    }

    /// Starts a browser in its own process group and tells the watchdog about it.
    fn spawn(&self, cmd: &mut Command, browser: &Path) -> Result<Child> {
        let child = own_group(quiet(cmd))
            .spawn()
            .map_err(|e| JdwError::new(format!("could not start {}: {e}", browser.display())))?;
        self.tell(&json!({ "browser": child.id() }));
        Ok(child)
    }

    /// Stops a browser that has not been waited for yet, with its helpers.
    fn stop(&self, child: &mut Child) {
        if matches!(child.try_wait(), Ok(None)) {
            kill_tree(child.id());
            let _ = child.kill();
        }
        let _ = child.wait();
        self.gone();
    }

    /// The browser has exited: its process id may be reused, so the watchdog forgets it.
    fn gone(&self) {
        self.tell(&json!({ "browser": null }));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        remove_folder(&self.profile);
        self.tell(&json!({ "done": true }));
        if let Some((mut child, pipe)) = self.watchdog.take() {
            drop(pipe);
            let _ = child.wait();
        }
    }
}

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
    pub session: &'a Session,
    pub url: &'a str,
    pub out: &'a Path,
    pub width: u32,
    pub height: u32,
    pub deadline: Duration,
}

pub fn screenshot(s: &Shot) -> Result<()> {
    let _ = std::fs::remove_file(s.out);
    let mut cmd = Command::new(s.browser);
    cmd.args([
        "--headless=new",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-sync",
        "--mute-audio",
        "--hide-scrollbars",
        "--force-device-scale-factor=1",
    ])
    .arg(format!("--user-data-dir={}", s.session.profile().display()))
    .arg(format!("--window-size={},{}", s.width, s.height))
    .arg("--virtual-time-budget=20000")
    .arg(format!("--screenshot={}", s.out.display()))
    .arg(s.url);
    let mut child = s.session.spawn(&mut cmd, s.browser)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                s.session.gone();
                break;
            }
            Ok(None) if start.elapsed() > s.deadline => {
                s.session.stop(&mut child);
                return Err(JdwError::new(format!(
                    "the browser did not finish within {} s",
                    s.deadline.as_secs()
                )));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                s.session.stop(&mut child);
                return Err(JdwError::new(format!("browser failed: {e}")));
            }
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
    session: &Session,
    url: &str,
    width: u32,
    height: u32,
    deadline: Duration,
    done: &dyn Fn() -> bool,
) -> Result<()> {
    let mut cmd = Command::new(browser);
    cmd.args([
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
    .arg(format!("--user-data-dir={}", session.profile().display()))
    .arg(format!("--window-size={width},{height}"))
    .arg(url);
    let mut child = session.spawn(&mut cmd, browser)?;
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
    session.stop(&mut child);
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile-like folder in the real temp folder, removed when the test ends.
    #[cfg(unix)]
    struct TempProfile(PathBuf);

    #[cfg(unix)]
    impl TempProfile {
        fn new(kind: &str, pid: u32) -> Self {
            let p = std::env::temp_dir().join(format!("jdw-{kind}-{pid}"));
            std::fs::create_dir_all(p.join("Default")).unwrap();
            std::fs::write(p.join("Default").join("Cookies"), b"x").unwrap();
            TempProfile(p)
        }
    }

    #[cfg(unix)]
    impl Drop for TempProfile {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn profile_names_are_strict() {
        assert_eq!(profile_pid("jdw-showcase-4711"), Some(4711));
        assert_eq!(profile_pid("jdw-browser-1"), Some(1));
        assert_eq!(profile_pid("jdw-test-project-4711"), None);
        assert_eq!(profile_pid("jdw-showcase-"), None);
        assert_eq!(profile_pid("jdw-showcase-12x"), None);
        assert_eq!(profile_pid("jdw-showcase-99999999999"), None);
        assert_eq!(profile_pid("showcase-12"), None);
        assert!(is_profile(&std::env::temp_dir().join("jdw-browser-12")));
        assert!(!is_profile(
            &std::env::temp_dir().join("x").join("jdw-browser-12")
        ));
        assert!(!is_profile(Path::new("/jdw-browser-12")));
        assert!(!is_profile(&std::env::temp_dir().join("Documents")));
    }

    #[test]
    fn stale_profiles_are_removed_and_live_ones_kept() {
        let tmp = crate::project::tests::temp_root("browser-stale");
        let mk = |name: &str| {
            std::fs::create_dir_all(tmp.join(name).join("Default")).unwrap();
        };
        let own = format!("jdw-browser-{}", std::process::id());
        for name in [
            "jdw-showcase-101",
            "jdw-browser-102",
            "jdw-showcase-103",
            "jdw-other-101",
            "keep",
        ] {
            mk(name);
        }
        mk(&own);
        std::fs::write(tmp.join("jdw-showcase-104"), b"a file, not a profile").unwrap();
        // 103 is still running.
        let removed = remove_stale_in(&tmp, &|pid| pid == 103);
        assert_eq!(removed, 2);
        let left = |name: &str| tmp.join(name).exists();
        assert!(!left("jdw-showcase-101") && !left("jdw-browser-102"));
        assert!(left("jdw-showcase-103") && left("jdw-other-101") && left("keep"));
        assert!(left(&own) && left("jdw-showcase-104"));
    }

    #[cfg(unix)]
    #[test]
    fn a_stopped_command_is_cleaned_up_after() {
        assert!(pid_alive(std::process::id()));
        // Stands in for the browser: a process that leads its own group, with a helper in it.
        let mut browser = own_group(quiet(Command::new("sh").args(["-c", "sleep 300 & wait"])))
            .spawn()
            .unwrap();
        let profile = TempProfile::new("showcase", browser.id());
        let root = crate::project::tests::temp_root("browser-watch");
        let record = root.join("R1-02-studio.json");
        crate::fsx::write_json(
            &record,
            &json!({ "concept": "R1-02", "scene": "studio", "state": "running",
                "created": "2026-01-01T00:00:00Z", "beat": 1 }),
        )
        .unwrap();
        let mut w = Watch::default();
        assert!(!w.apply(&json!({ "profile": profile.0, "records": [record] }).to_string()));
        assert!(!w.apply(&json!({ "browser": browser.id() }).to_string()));
        assert!(!w.apply("not json"));
        // The pipe closed without "done".
        w.clean_up();
        let start = Instant::now();
        while browser.try_wait().unwrap().is_none() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "the browser was not stopped"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        // The helper in its group is gone too (give the system a moment to reap it).
        let group = format!("-{}", browser.id());
        let helper_left = || {
            quiet(Command::new("kill").args(["-s", "0", "--", &group]))
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };
        while helper_left() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "a helper was left running"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!pid_alive(browser.id()));
        assert!(!profile.0.exists());
        let rec: Value = crate::fsx::read_json(&record).unwrap();
        assert_eq!(rec["state"], "failed");
        assert!(rec["error"].as_str().unwrap().contains("interrupted"));
    }

    #[test]
    fn the_watchdog_trusts_little() {
        let mut w = Watch::default();
        // A folder that is not a profile of ours is never taken for removal.
        let home = std::env::temp_dir().join("Documents");
        w.apply(&json!({ "profile": home }).to_string());
        assert!(w.profile.is_none());
        w.apply(&json!({ "profile": "/jdw-browser-12" }).to_string());
        assert!(w.profile.is_none());
        // Process ids 0 and 1 are never killed; a browser that exited is forgotten.
        w.apply(&json!({ "browser": 1 }).to_string());
        assert!(w.browser.is_none());
        w.apply(&json!({ "browser": 4711 }).to_string());
        assert_eq!(w.browser, Some(4711));
        w.apply(&json!({ "browser": null }).to_string());
        assert!(w.browser.is_none());
        // "done" ends the watch without cleaning up.
        assert!(w.apply(&json!({ "done": true }).to_string()));
    }
}

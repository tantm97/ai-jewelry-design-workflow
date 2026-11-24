//! Gallery feedback: what the user selected, approved, rejected and wrote. Saved per round in
//! rounds/<n>/feedback/<seq>.json and delivered to Claude once by the prompt hook.

use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::project;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const MAX_BODY: usize = 256 * 1024;
const HOOK_LIMIT: usize = 9000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub selected: bool,
    /// "approve", "reject" or absent.
    #[serde(default)]
    pub decision: Option<String>,
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub round: u32,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Saved {
    pub round: u32,
    pub seq: u32,
    pub sent: String,
    pub delivered: bool,
    pub items: Vec<Item>,
    pub note: String,
}

fn folder(dir: &Path, round: u32) -> PathBuf {
    ids::round_dir(dir, round).join("feedback")
}

/// Validates and saves a submission from the gallery, then records the user's decisions.
pub fn submit(dir: &Path, body: &[u8]) -> Result<Saved> {
    if body.len() > MAX_BODY {
        return fail("feedback is too large");
    }
    let sub: Submission = serde_json::from_slice(body)?;
    let round = project::load_round(dir, sub.round)?;
    if sub.items.len() > 400 || sub.note.chars().count() > 5000 {
        return fail("too many items or the note is too long");
    }
    let decided = project::decisions(dir);
    for it in &sub.items {
        if !round.concepts.contains(&it.id) {
            return fail(format!("{} is not a concept of round {}", it.id, sub.round));
        }
        if it.comment.chars().count() > 2000 {
            return fail(format!("the comment on {} is too long", it.id));
        }
        match it.decision.as_deref() {
            None | Some("approve") => {}
            Some("reject") if decided.get(&it.id).map(String::as_str) == Some("approved") => {
                return Err(JdwError::new(format!(
                    "{} is approved; an approval is final",
                    it.id
                )));
            }
            Some("reject") => {}
            Some(other) => return fail(format!("unknown decision {other:?}")),
        }
    }
    let fdir = folder(dir, sub.round);
    let seq = std::fs::read_dir(&fdir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .strip_suffix(".json")
                        .and_then(|s| s.parse::<u32>().ok())
                })
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        + 1;
    let saved = Saved {
        round: sub.round,
        seq,
        sent: clock::now(),
        delivered: false,
        items: sub.items,
        note: sub.note,
    };
    let path = fdir.join(format!("{seq:04}.json"));
    if path.exists() {
        return fail("feedback file already exists; send again");
    }
    fsx::write_json(&path, &saved)?;
    for it in &saved.items {
        match it.decision.as_deref() {
            Some("approve") => project::decide(dir, &it.id, true, "gallery", &it.comment)?,
            Some("reject") => project::decide(dir, &it.id, false, "gallery", &it.comment)?,
            _ => {}
        }
    }
    project::log(
        dir,
        "feedback-sent",
        json!({ "round": saved.round, "seq": seq }),
    )?;
    Ok(saved)
}

/// Feedback not yet delivered to Claude, oldest first, with its file.
pub fn pending(dir: &Path) -> Vec<(PathBuf, Saved)> {
    let mut out = Vec::new();
    for r in project::rounds(dir) {
        let Ok(rd) = std::fs::read_dir(folder(dir, r.n)) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for f in files {
            match fsx::read_json::<Saved>(&f) {
                Ok(s) if !s.delivered => out.push((f, s)),
                Ok(_) => {}
                Err(e) => eprintln!("jdw: skipped {}: {e}", f.display()),
            }
        }
    }
    out
}

pub fn mark_delivered(path: &Path, saved: &Saved) -> Result<()> {
    let mut s = saved.clone();
    s.delivered = true;
    fsx::write_json(path, &s)
}

/// Plain-language summary for Claude's context.
pub fn summarize(project_id: &str, s: &Saved) -> String {
    let pick = |f: &dyn Fn(&Item) -> bool| -> Vec<String> {
        s.items
            .iter()
            .filter(|i| f(i))
            .map(|i| i.id.clone())
            .collect()
    };
    let mut lines = vec![format!(
        "Project {project_id}, round {} (sent {}):",
        s.round, s.sent
    )];
    let sel = pick(&|i| i.selected);
    let app = pick(&|i| i.decision.as_deref() == Some("approve"));
    let rej = pick(&|i| i.decision.as_deref() == Some("reject"));
    if !sel.is_empty() {
        lines.push(format!("- Selected: {}", sel.join(", ")));
    }
    if !app.is_empty() {
        lines.push(format!("- Approved (final): {}", app.join(", ")));
    }
    if !rej.is_empty() {
        lines.push(format!("- Rejected: {}", rej.join(", ")));
    }
    for i in s.items.iter().filter(|i| !i.comment.trim().is_empty()) {
        lines.push(format!("- {}: {:?}", i.id, i.comment.trim()));
    }
    if !s.note.trim().is_empty() {
        lines.push(format!("- Note: {:?}", s.note.trim()));
    }
    lines.join("\n")
}

/// The UserPromptSubmit hook: prints pending feedback once, then marks it delivered.
/// Never fails the user's prompt: errors go to stderr and the exit code stays 0.
pub fn hook_prompt_submit(stdin: &str) {
    let cwd = serde_json::from_str::<serde_json::Value>(stdin)
        .ok()
        .and_then(|v| v["cwd"].as_str().map(PathBuf::from))
        .or_else(|| std::env::current_dir().ok());
    let root = match std::env::var_os("JDW_PROJECTS") {
        Some(d) => PathBuf::from(d),
        None => match cwd {
            Some(c) => c.join(project::FOLDER),
            None => return,
        },
    };
    let Ok(projects) = project::list(&root) else {
        return;
    };
    let mut blocks = Vec::new();
    let mut used = 0;
    for p in projects {
        let dir = root.join(&p.id);
        for (path, saved) in pending(&dir) {
            let text = summarize(&p.id, &saved);
            if used + text.len() > HOOK_LIMIT {
                break;
            }
            used += text.len();
            blocks.push(text);
            if let Err(e) = mark_delivered(&path, &saved) {
                eprintln!("jdw: {e}");
            }
        }
    }
    if !blocks.is_empty() {
        println!(
            "[jewelry-design] The user sent feedback from the design gallery. Act on it (approvals are final; refine into new concepts):\n{}",
            blocks.join("\n\n")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    fn setup(name: &str) -> PathBuf {
        let root = temp_root(name);
        let (dir, _) = project::create(&root, "F", "en", None).unwrap();
        let mut r = project::new_round(&dir, "", None).unwrap();
        for id in ["R1-01", "R1-02"] {
            fsx::write_atomic(&ids::concept_path(&dir, id).unwrap(), b"{}").unwrap();
            r.concepts.push(id.into());
        }
        project::save_round(&dir, &r).unwrap();
        dir
    }

    #[test]
    fn submit_and_deliver_once() {
        let dir = setup("feedback");
        let body = br#"{"round":1,"items":[{"id":"R1-02","selected":true,"decision":"approve","comment":"thinner bail"}],"note":"warmer gold"}"#;
        let saved = submit(&dir, body).unwrap();
        assert_eq!(saved.seq, 1);
        assert_eq!(project::decisions(&dir)["R1-02"], "approved");
        let p = pending(&dir);
        assert_eq!(p.len(), 1);
        let text = summarize("f", &p[0].1);
        assert!(text.contains("thinner bail") && text.contains("Approved (final): R1-02"));
        mark_delivered(&p[0].0, &p[0].1).unwrap();
        assert!(pending(&dir).is_empty());
    }

    #[test]
    fn refuses_bad_submissions() {
        let dir = setup("feedback-bad");
        assert!(submit(&dir, br#"{"round":1,"items":[{"id":"R9-01"}]}"#).is_err());
        assert!(submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","decision":"maybe"}]}"#
        )
        .is_err());
        assert!(submit(&dir, br#"{"round":1,"evil":true}"#).is_err());
        assert!(submit(&dir, br#"{"round":7}"#).is_err());
        submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","decision":"approve"}]}"#,
        )
        .unwrap();
        assert!(submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","decision":"reject"}]}"#
        )
        .is_err());
        assert_eq!(pending(&dir).len(), 1);
    }
}

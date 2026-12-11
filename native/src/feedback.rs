//! Gallery feedback: what the user selected, approved, rejected and wrote. Saved per round in
//! rounds/<n>/feedback/<seq>.json and delivered to Claude by the prompt hook: printed first, marked
//! delivered only after that.

use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::lock;
use crate::project;
use crate::showcase;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAX_BODY: usize = 256 * 1024;
const HOOK_LIMIT: usize = 9000;
/// Most product photos one submission may ask for (1 to 2 minutes of rendering each).
pub const MAX_PHOTOS: usize = 8;
/// The server has several workers: one submission is checked and saved at a time.
static SUBMITTING: Mutex<()> = Mutex::new(());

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
    /// Scenes the user wants a product photo in. A request, never a selection or an approval.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showcase: Vec<String>,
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
    let _one_at_a_time = SUBMITTING.lock();
    let _lock = crate::lock::project(dir)?;
    let round = project::load_round(dir, sub.round)?;
    if sub.items.len() > 400 || sub.note.chars().count() > 5000 {
        return fail("too many items or the note is too long");
    }
    let decided = project::decisions(dir);
    // Whole or not at all: everything is checked before the first decision is recorded and the
    // feedback is saved, so a refused body records nothing.
    let mut named = BTreeSet::new();
    for it in &sub.items {
        if !round.concepts.contains(&it.id) {
            return fail(format!("{} is not a concept of round {}", it.id, sub.round));
        }
        if !named.insert(it.id.as_str()) {
            return fail(format!(
                "{} is named twice in one submission; nothing was recorded",
                it.id
            ));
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
        // What recording the decision would refuse is refused here, before anything is written.
        if it.decision.is_some()
            && ids::concept_path(dir, &it.id).map(|p| p.is_file()) != Some(true)
        {
            return fail(format!("no concept {} in this project", it.id));
        }
    }
    if sub.items.iter().all(says_nothing) && sub.note.trim().is_empty() {
        return fail(
            "nothing to send: select, approve or reject a design, comment, ask for a photo or write a note",
        );
    }
    check_photos(dir, &sub)?;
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
    fsx::create_dir(&fdir)?;
    for it in &saved.items {
        match it.decision.as_deref() {
            Some("approve") => project::decide_locked(dir, &it.id, true, "gallery", &it.comment)?,
            Some("reject") => project::decide_locked(dir, &it.id, false, "gallery", &it.comment)?,
            _ => {}
        }
    }
    fsx::write_json(&path, &saved)?;
    project::log(
        dir,
        "feedback-sent",
        json!({ "round": saved.round, "seq": seq }),
    )?;
    Ok(saved)
}

/// An item that carries no selection, decision, comment or photo request.
fn says_nothing(it: &Item) -> bool {
    !it.selected && it.decision.is_none() && it.comment.trim().is_empty() && it.showcase.is_empty()
}

/// The last decision on a concept, as the events tell it.
#[derive(Debug, Clone, Serialize)]
pub struct Decision {
    /// "approved" or "rejected".
    pub decision: String,
    /// "gallery" or "command".
    pub by: String,
    pub ts: String,
    pub note: String,
    /// The concept's content hash recorded with the decision, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// The decision in force on each concept with who made it and when. An approval is final: events
/// after it do not change it.
pub fn decision_records(dir: &Path) -> BTreeMap<String, Decision> {
    let mut out: BTreeMap<String, Decision> = BTreeMap::new();
    for ev in project::events(dir).0 {
        if ev["kind"] != "decision" {
            continue;
        }
        let (Some(c), Some(d)) = (ev["concept"].as_str(), ev["decision"].as_str()) else {
            continue;
        };
        if out.get(c).is_some_and(|x| x.decision == "approved") {
            continue;
        }
        let text = |k: &str| ev[k].as_str().unwrap_or("").to_string();
        out.insert(
            c.to_string(),
            Decision {
                decision: d.to_string(),
                by: text("by"),
                ts: text("ts"),
                note: text("note"),
                hash: ev["hash"].as_str().map(String::from),
            },
        );
    }
    out
}

/// `jdw decide`: records a decision the user asked for in the chat and reports the one before it.
/// A rejection the user made in the gallery is only overturned when asked for explicitly.
pub fn decide_by_command(
    dir: &Path,
    concept: &str,
    approve: bool,
    note: &str,
    overturn: bool,
) -> Result<Value> {
    if note.chars().count() > 2000 {
        return fail("the note is too long (2000 characters at most)");
    }
    let _lock = lock::project(dir)?;
    let previous = decision_records(dir).remove(concept);
    let was = previous.as_ref().map(|p| p.decision.as_str());
    if approve && !overturn && was == Some("rejected") {
        if let Some(p) = previous.as_ref().filter(|p| p.by == "gallery") {
            return Err(JdwError::new(format!(
                "{concept} was rejected by the user in the gallery ({}); nothing was changed",
                p.ts
            ))
            .hint("if the user now asks to approve it, run again with --overturn"));
        }
    }
    project::decide_locked(dir, concept, approve, "command", note)?;
    let mut out = json!({
        "concept": concept,
        "decision": if approve { "approved" } else { "rejected" },
        "previous": previous,
    });
    if approve && was == Some("approved") {
        out["unchanged"] = json!(true);
        out["note"] = json!("it was approved already; the first approval stands");
    }
    Ok(out)
}

/// Checks the product photos a submission asks for.
fn check_photos(dir: &Path, sub: &Submission) -> Result<()> {
    let total: usize = sub.items.iter().map(|i| i.showcase.len()).sum();
    if total == 0 {
        return Ok(());
    }
    if total > MAX_PHOTOS {
        return fail(format!(
            "{total} product photos asked for; the limit is {MAX_PHOTOS} at a time"
        ));
    }
    let status = photo_status(dir, sub.round);
    let mut asked = std::collections::BTreeSet::new();
    for it in sub.items.iter().filter(|i| !i.showcase.is_empty()) {
        let concept = crate::concepts::load(dir, &it.id)?;
        let layout = concept["model"]["layout"].as_str().unwrap_or("");
        showcase::check_scenes(layout, &it.showcase)?;
        for scene in &it.showcase {
            if !asked.insert((&it.id, scene)) {
                return fail(format!("{} in {scene} is asked for twice", it.id));
            }
            let busy = status
                .get(&it.id)
                .into_iter()
                .flatten()
                .any(|s| s["scene"] == *scene && s["busy"] == true);
            if busy {
                return fail(format!("{} in {scene} is already on its way", it.id));
            }
        }
    }
    Ok(())
}

/// The readable feedback of a round, oldest first, with its file.
fn saved(dir: &Path, round: u32) -> Vec<(PathBuf, Saved)> {
    let Ok(rd) = std::fs::read_dir(folder(dir, round)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|f| match fsx::read_json::<Saved>(&f) {
            Ok(s) => Some((f, s)),
            Err(e) => {
                eprintln!("jdw: skipped {}: {e}", f.display());
                None
            }
        })
        .collect()
}

/// A comment the user sent on a concept from the gallery.
#[derive(Debug, Clone)]
pub struct Comment {
    pub sent: String,
    pub text: String,
}

/// Every comment the user sent on a concept, oldest first.
pub fn comments_on(dir: &Path, concept: &str) -> Vec<Comment> {
    let Some((round, _)) = ids::parse_concept_id(concept) else {
        return Vec::new();
    };
    saved(dir, round)
        .into_iter()
        .flat_map(|(_, s)| {
            let sent = s.sent;
            s.items
                .into_iter()
                .filter(|i| i.id == concept && !i.comment.trim().is_empty())
                .map(move |i| Comment {
                    sent: sent.clone(),
                    text: i.comment,
                })
        })
        .collect()
}

/// Feedback not yet delivered to Claude, oldest first, with its file.
pub fn pending(dir: &Path) -> Vec<(PathBuf, Saved)> {
    project::rounds(dir)
        .iter()
        .flat_map(|r| saved(dir, r.n))
        .filter(|(_, s)| !s.delivered)
        .collect()
}

/// Status of the product photos of a round, per concept: those the user asked for, and any being
/// rendered now. `state` is waiting, rendering, done or failed; `busy` means asking again is refused.
pub fn photo_status(dir: &Path, round: u32) -> BTreeMap<String, Vec<Value>> {
    let Ok(r) = project::load_round(dir, round) else {
        return BTreeMap::new();
    };
    // The newest request per concept and scene: when it was sent and whether Claude has it.
    let mut requests: BTreeMap<(String, String), (String, bool)> = BTreeMap::new();
    for (_, s) in saved(dir, round) {
        for it in s.items {
            for scene in it.showcase {
                requests.insert((it.id.clone(), scene), (s.sent.clone(), s.delivered));
            }
        }
    }
    let mut out = BTreeMap::new();
    for id in r.concepts {
        let list: Vec<Value> = showcase::SCENES
            .iter()
            .filter_map(|scene| {
                let request = requests.get(&(id.clone(), scene.to_string()));
                one_photo(scene, request, showcase::record(dir, &id, scene))
            })
            .collect();
        if !list.is_empty() {
            out.insert(id, list);
        }
    }
    out
}

fn one_photo(
    scene: &str,
    request: Option<&(String, bool)>,
    record: Option<showcase::Record>,
) -> Option<Value> {
    if let Some(r) = record.as_ref().filter(|r| r.live()) {
        let state = if r.state == "running" {
            "rendering"
        } else {
            "waiting"
        };
        return Some(json!({ "scene": scene, "state": state, "delivered": true, "busy": true }));
    }
    let (sent, delivered) = request?;
    // Only a command started after the request answers it.
    Some(match record.filter(|r| r.created >= *sent) {
        Some(r) if r.state == "done" => {
            json!({ "scene": scene, "state": "done", "file": r.file, "busy": false })
        }
        Some(r) if r.state == "failed" => {
            json!({ "scene": scene, "state": "failed", "error": r.error, "busy": false })
        }
        Some(_) => json!({ "scene": scene, "state": "failed", "interrupted": true, "busy": false }),
        None => {
            json!({ "scene": scene, "state": "waiting", "delivered": delivered, "busy": !delivered })
        }
    })
}

/// Product photos the user asked for that are not done, for `jdw feedback`.
pub fn open_photos(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    for r in project::rounds(dir) {
        for (id, list) in photo_status(dir, r.n) {
            for mut s in list.into_iter().filter(|s| s["state"] != "done") {
                s["concept"] = json!(id);
                out.push(s);
            }
        }
    }
    out
}

pub fn mark_delivered(path: &Path, saved: &Saved) -> Result<()> {
    // <project>/rounds/<n>/feedback/<seq>.json
    let _lock = path
        .ancestors()
        .nth(4)
        .map(crate::lock::project)
        .transpose()?;
    let mut s = saved.clone();
    s.delivered = true;
    fsx::write_json(path, &s)
}

/// Records that a feedback was given to Claude: marks the file, then logs who delivered it.
pub fn deliver(
    dir: &Path,
    path: &Path,
    saved: &Saved,
    by: &str,
    session: Option<&str>,
) -> Result<()> {
    mark_delivered(path, saved)?;
    let mut ev = json!({ "round": saved.round, "seq": saved.seq, "by": by });
    if let Some(s) = session {
        ev["session_id"] = json!(s);
    }
    project::log(dir, "feedback-delivered", ev)
}

/// Plain-language summary for Claude's context. The file may have been edited: only concept ids of
/// its round and known scenes are shown. `adds_to` is the time an earlier feedback of the same
/// round, printed just before this one, was sent.
pub fn summarize(dir: &Path, project_id: &str, s: &Saved, adds_to: Option<&str>) -> String {
    let listed = project::load_round(dir, s.round).ok().map(|r| r.concepts);
    let items: Vec<&Item> = s
        .items
        .iter()
        .filter(|i| {
            ids::parse_concept_id(&i.id).is_some_and(|(r, _)| r == s.round)
                && listed.as_ref().is_none_or(|l| l.contains(&i.id))
        })
        .collect();
    let pick = |f: &dyn Fn(&Item) -> bool| -> Vec<String> {
        items
            .iter()
            .filter(|i| f(i))
            .map(|i| i.id.clone())
            .collect()
    };
    let mut lines = vec![match adds_to {
        None => format!("Project {project_id}, round {} (sent {}):", s.round, s.sent),
        Some(earlier) => format!(
            "Project {project_id}, round {} (sent {}; it adds to the feedback above, sent {earlier}: both apply):",
            s.round, s.sent
        ),
    }];
    let sel = pick(&|i| i.selected);
    let app = pick(&|i| i.decision.as_deref() == Some("approve"));
    let rej = pick(&|i| i.decision.as_deref() == Some("reject"));
    if !sel.is_empty() {
        lines.push(format!("- Shortlisted: {}", sel.join(", ")));
    }
    if !app.is_empty() {
        lines.push(format!("- Approved (final): {}", app.join(", ")));
    }
    if !rej.is_empty() {
        lines.push(format!("- Rejected: {}", rej.join(", ")));
    }
    // First, so that shortening a long text never drops them.
    let mut commands = Vec::new();
    let mut made = Vec::new();
    for i in &items {
        // A photo made after the request answers it.
        let answered = |scene: &str| {
            showcase::record(dir, &i.id, scene)
                .is_some_and(|r| r.state == "done" && r.created >= s.sent)
        };
        let asked: Vec<&str> = showcase::SCENES
            .into_iter()
            .filter(|k| i.showcase.iter().any(|x| x == k))
            .collect();
        let (done, scenes): (Vec<&str>, Vec<&str>) = asked.into_iter().partition(|k| answered(k));
        if !done.is_empty() {
            made.push(format!("{} in {}", i.id, done.join(", ")));
        }
        if scenes.is_empty() {
            continue;
        }
        lines.push(format!(
            "- Product photos asked for: {} in {}",
            i.id,
            scenes.join(", ")
        ));
        commands.push(format!(
            "  jdw showcase {project_id} --concept {} --scene {}",
            i.id,
            scenes.join(" --scene ")
        ));
    }
    if !commands.is_empty() {
        lines.push(
            "  A photo request is not a selection or an approval. Run in the background, one after the other:"
                .to_string(),
        );
        lines.extend(commands);
    }
    if !made.is_empty() {
        lines.push(format!(
            "- Product photos asked for and already made (nothing to do): {}",
            made.join("; ")
        ));
    }
    for i in items.iter().filter(|i| !i.comment.trim().is_empty()) {
        lines.push(format!("- {}: {}", i.id, quote(&i.comment)));
    }
    if !s.note.trim().is_empty() {
        lines.push(format!("- Note: {}", quote(&s.note)));
    }
    lines.join("\n")
}

/// The pending feedback of a project, oldest first, each with its summary. A feedback that follows
/// another of the same round says that it adds to it.
pub fn pending_summaries(dir: &Path, project_id: &str) -> Vec<(PathBuf, Saved, String)> {
    let mut earlier: Option<(u32, String)> = None;
    pending(dir)
        .into_iter()
        .map(|(path, s)| {
            let adds_to = earlier
                .as_ref()
                .filter(|(round, _)| *round == s.round)
                .map(|(_, sent)| sent.as_str());
            let text = summarize(dir, project_id, &s, adds_to);
            earlier = Some((s.round, s.sent.clone()));
            (path, s, text)
        })
        .collect()
}

/// The most recent feedback of the newest round that has one, delivered or not, for a session that
/// needs to read it again. Changes nothing.
pub fn last(dir: &Path, project_id: &str) -> Option<Value> {
    let (path, s) = project::rounds(dir)
        .iter()
        .rev()
        .find_map(|r| saved(dir, r.n).pop())?;
    let delivery = project::events(dir).0.into_iter().rev().find(|ev| {
        ev["kind"] == "feedback-delivered" && ev["round"] == s.round && ev["seq"] == s.seq
    });
    Some(json!({
        "summary": summarize(dir, project_id, &s, None),
        "delivered": s.delivered,
        "delivery": delivery,
        "file": path,
        "feedback": s,
    }))
}

/// The text on one line in quotes. JSON quoting, because Rust's escapes the combining accents of
/// decomposed Vietnamese text.
fn quote(text: &str) -> String {
    json!(text.trim()).to_string()
}

/// The text cut to at most `limit` bytes, pointing to the file that holds all of it.
fn shorten(text: String, limit: usize, file: &Path) -> String {
    if text.len() <= limit {
        return text;
    }
    let tail = format!(
        "\n... (shortened; the full feedback is in {})",
        file.display()
    );
    let mut end = limit.saturating_sub(tail.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{tail}", &text[..end])
}

/// A feedback about to be printed: its project folder, file and content.
struct Printed {
    dir: PathBuf,
    path: PathBuf,
    saved: Saved,
}

/// The pending feedback of all projects that fits one message, with the files it came from.
fn collect(root: &Path, projects: &[project::Project]) -> (Vec<String>, Vec<Printed>) {
    let (mut blocks, mut files) = (Vec::new(), Vec::new());
    let mut used = 0;
    for p in projects {
        let dir = root.join(&p.id);
        for (path, saved, text) in pending_summaries(&dir, &p.id) {
            let text = shorten(text, HOOK_LIMIT, &path);
            if used + text.len() > HOOK_LIMIT {
                return (blocks, files); // the rest goes with the next message
            }
            used += text.len();
            blocks.push(text);
            files.push(Printed {
                dir: dir.clone(),
                path,
                saved,
            });
        }
    }
    (blocks, files)
}

const HOOK_OPENING: &str = "[jewelry-design] The user sent feedback from the design gallery. Use the jewelry-design skill (read references/refinement.md) to act on it. Approvals are final. A selection is a shortlist, not an instruction: confirm it and ask what to do with it unless a comment or note says.";

/// The session id Claude Code gives the hook, kept only when it looks like one.
fn session_id(input: &Value) -> Option<String> {
    input["session_id"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .map(String::from)
}

/// The process's real standard output. The standard library's handle reports success when the
/// output is closed (a closed output is reopened on the null device when the program starts); this
/// one reports an error for a closed or discarded output, so nothing is taken as printed that was
/// not.
pub fn real_stdout() -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    let file = {
        use std::os::fd::AsFd;
        use std::os::unix::fs::MetadataExt;
        let file = std::fs::File::from(std::io::stdout().as_fd().try_clone_to_owned()?);
        let id = |m: std::fs::Metadata| (m.dev(), m.ino());
        if let (Ok(out), Ok(null)) = (file.metadata(), std::fs::metadata("/dev/null")) {
            if id(out) == id(null) {
                return Err(std::io::Error::other(
                    "the output is closed or goes to the null device",
                ));
            }
        }
        file
    };
    #[cfg(windows)]
    let file = {
        use std::os::windows::io::AsHandle;
        std::fs::File::from(std::io::stdout().as_handle().try_clone_to_owned()?)
    };
    Ok(file)
}

/// Writes all of `text` to the real standard output, or says why it could not.
pub fn print_checked(text: &str) -> std::io::Result<()> {
    let mut out = real_stdout()?;
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Prints the pending feedback of the projects in `root` to `out`, and only when all of it was
/// written and flushed marks it delivered. Returns how many feedbacks were delivered.
fn deliver_pending(root: &Path, session: Option<&str>, out: &mut dyn Write) -> usize {
    let Ok(projects) = project::list(root) else {
        return 0;
    };
    let (blocks, files) = collect(root, &projects);
    if blocks.is_empty() {
        return 0;
    }
    let text = format!("{HOOK_OPENING}\n{}\n", blocks.join("\n\n"));
    if let Err(e) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        eprintln!("jdw: the feedback could not be printed ({e}); it stays pending");
        return 0;
    }
    let mut delivered = 0;
    for f in &files {
        match deliver(&f.dir, &f.path, &f.saved, "hook", session) {
            Ok(()) => delivered += 1,
            Err(e) => eprintln!("jdw: {e}"),
        }
    }
    delivered
}

/// The UserPromptSubmit hook: prints pending feedback, then marks it delivered.
/// Never fails the user's prompt: errors go to stderr and the exit code stays 0.
pub fn hook_prompt_submit(stdin: &str) {
    let input = serde_json::from_str::<Value>(stdin).unwrap_or(Value::Null);
    let cwd = input["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok());
    let root = match std::env::var_os("JDW_PROJECTS") {
        Some(d) => PathBuf::from(d),
        None => match cwd {
            Some(c) => c.join(project::FOLDER),
            None => return,
        },
    };
    match real_stdout() {
        Ok(mut out) => {
            deliver_pending(&root, session_id(&input).as_deref(), &mut out);
        }
        Err(e) => eprintln!("jdw: no output to print feedback to ({e}); it stays pending"),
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
        let text = summarize(&dir, "f", &p[0].1, None);
        assert!(text.contains("thinner bail") && text.contains("Approved (final): R1-02"));
        mark_delivered(&p[0].0, &p[0].1).unwrap();
        assert!(pending(&dir).is_empty());
    }

    fn setup_with_layouts(name: &str) -> PathBuf {
        let dir = setup(name);
        for (id, layout) in [("R1-01", "bracelet"), ("R1-02", "pendant")] {
            let c = json!({ "id": id, "model": { "layout": layout, "parts": [] } });
            fsx::write_json(&ids::concept_path(&dir, id).unwrap(), &c).unwrap();
        }
        dir
    }

    fn write_record(dir: &Path, state: &str, created: &str, beat: u64) {
        let rec = json!({ "concept": "R1-02", "scene": "studio", "state": state,
            "created": created, "beat": beat, "file": "R1-02-studio.png" });
        let path = dir.join("rounds/1/showcase/status/R1-02-studio.json");
        fsx::write_json(&path, &rec).unwrap();
    }

    fn unix_now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    #[test]
    fn a_photo_request_is_only_a_request() {
        let dir = setup_with_layouts("photos");
        submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-02","showcase":["suede","studio"]}]}"#,
        )
        .unwrap();
        assert!(project::decisions(&dir).is_empty());
        let p = pending(&dir);
        assert!(!p[0].1.items[0].selected && p[0].1.items[0].decision.is_none());
        let text = summarize(&dir, "f", &p[0].1, None);
        assert!(text.contains("Product photos asked for: R1-02 in studio, suede"));
        assert!(text.contains("jdw showcase f --concept R1-02 --scene studio --scene suede"));
        assert!(!text.contains("Shortlisted") && !text.contains("Approved"));
    }

    #[test]
    fn refuses_bad_photo_requests() {
        let dir = setup_with_layouts("photos-bad");
        let refused = |items: &str, why: &str| {
            let body = format!(r#"{{"round":1,"items":[{items}]}}"#);
            let e = submit(&dir, body.as_bytes()).unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
        };
        refused(r#"{"id":"R1-02","showcase":["beach"]}"#, "beach");
        refused(r#"{"id":"R1-02","showcase":["../x"]}"#, "unknown scene");
        refused(r#"{"id":"R1-02","showcase":["wrist"]}"#, "bracelets");
        refused(r#"{"id":"R1-02","showcase":["studio","studio"]}"#, "twice");
        refused(
            r#"{"id":"R1-02","showcase":["studio"]},{"id":"R1-02","showcase":["studio"]}"#,
            "twice",
        );
        refused(r#"{"id":"R9-01","showcase":["studio"]}"#, "not a concept");
        refused(
            r#"{"id":"R1-01","showcase":["studio","bokeh-blue","bokeh-warm","suede","wrist"]},{"id":"R1-02","showcase":["studio","bokeh-blue","bokeh-warm","suede"]}"#,
            "limit is 8",
        );
        // An approval in a refused body is not recorded either.
        refused(
            r#"{"id":"R1-02","decision":"approve","showcase":["beach"]}"#,
            "beach",
        );
        assert!(project::decisions(&dir).is_empty());
        assert!(pending(&dir).is_empty());
    }

    #[test]
    fn photo_status_comes_from_disk() {
        let dir = setup_with_layouts("photo-status");
        let body = br#"{"round":1,"items":[{"id":"R1-02","showcase":["studio"]}]}"#;
        let state = || photo_status(&dir, 1)["R1-02"][0].clone();
        // An image from before the request does not answer it.
        write_record(&dir, "done", "2020-01-01T00:00:00Z", 0);
        assert!(photo_status(&dir, 1).is_empty());
        submit(&dir, body).unwrap();
        assert_eq!(state()["state"], "waiting");
        assert_eq!(state()["delivered"], false);
        assert!(submit(&dir, body).is_err());
        let (path, saved) = pending(&dir).remove(0);
        mark_delivered(&path, &saved).unwrap();
        assert_eq!(state()["busy"], false);
        assert_eq!(open_photos(&dir).len(), 1);
        let later = "2999-01-01T00:00:00Z";
        write_record(&dir, "running", later, unix_now());
        assert_eq!(state()["state"], "rendering");
        assert!(submit(&dir, body).is_err());
        // The process died: no sign of life for a while.
        write_record(&dir, "running", later, unix_now() - 60);
        assert_eq!(state()["state"], "failed");
        assert_eq!(state()["interrupted"], true);
        write_record(&dir, "done", later, 0);
        assert_eq!(state()["state"], "done");
        assert_eq!(state()["file"], "R1-02-studio.png");
        assert!(open_photos(&dir).is_empty());
        submit(&dir, body).unwrap();
    }

    #[test]
    fn feedback_of_0_2_0_loads() {
        let dir = setup("feedback-old");
        let old = br#"{"round":1,"seq":1,"sent":"2026-11-24T18:45:01Z","delivered":false,
            "items":[{"id":"R1-01","selected":true,"decision":null,"comment":"thinner"}],"note":""}"#;
        fsx::write_atomic(&folder(&dir, 1).join("0001.json"), old).unwrap();
        let p = pending(&dir);
        assert!(summarize(&dir, "f", &p[0].1, None).contains("thinner"));
        // Feedback without photos is written in the old shape.
        mark_delivered(&p[0].0, &p[0].1).unwrap();
        assert!(!fsx::read_string(&p[0].0).unwrap().contains("showcase"));
    }

    #[test]
    fn long_feedback_is_shortened_not_held_back() {
        let dir = setup("feedback-long");
        let note = "ngọc ".repeat(1000);
        let body = json!({ "round": 1, "note": note }).to_string();
        submit(&dir, body.as_bytes()).unwrap();
        submit(&dir, br#"{"round":1,"note":"second"}"#).unwrap();
        // Make the first one longer than a message: many comments.
        let (path, mut first) = pending(&dir).remove(0);
        first.note = note.repeat(3);
        fsx::write_json(&path, &first).unwrap();
        let root = dir.parent().unwrap().to_path_buf();
        let projects = project::list(&root).unwrap();
        let (blocks, files) = collect(&root, &projects);
        assert_eq!(files.len(), 1);
        assert!(blocks[0].len() <= HOOK_LIMIT && blocks[0].contains("0001.json"));
        mark_delivered(&files[0].path, &files[0].saved).unwrap();
        assert!(collect(&root, &projects).0[0].contains("second"));
    }

    #[test]
    fn accents_are_not_escaped() {
        // "ngọc" with a combining dot below, as some systems paste it.
        assert_eq!(quote("ngo\u{323}c \"a\""), "\"ngo\u{323}c \\\"a\\\"\"");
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

    #[test]
    fn a_refused_submission_records_nothing() {
        let dir = setup("feedback-atomic");
        let events = fsx::read_string(&dir.join("events.jsonl")).unwrap();
        let refused = |body: &str, why: &str| {
            let e = submit(&dir, body.as_bytes()).unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
            assert!(project::decisions(&dir).is_empty(), "{body}");
            assert!(pending(&dir).is_empty(), "{body}");
            assert!(!folder(&dir, 1).join("0001.json").exists(), "{body}");
            assert_eq!(fsx::read_string(&dir.join("events.jsonl")).unwrap(), events);
        };
        // The defect: the approval was recorded, then the rejection failed the request.
        refused(
            r#"{"round":1,"items":[{"id":"R1-01","decision":"approve"},{"id":"R1-01","decision":"reject"}]}"#,
            "R1-01 is named twice",
        );
        refused(
            r#"{"round":1,"items":[{"id":"R1-02","decision":"approve"},{"id":"R1-01","decision":"maybe"}]}"#,
            "unknown decision",
        );
        refused(r#"{"round":1}"#, "nothing to send");
        refused(
            r#"{"round":1,"items":[],"note":"  \n "}"#,
            "nothing to send",
        );
        refused(
            r#"{"round":1,"items":[{"id":"R1-01","comment":" "}]}"#,
            "nothing to send",
        );
        // A decision on a concept whose file is gone is refused before the others are recorded.
        std::fs::remove_file(ids::concept_path(&dir, "R1-02").unwrap()).unwrap();
        refused(
            r#"{"round":1,"items":[{"id":"R1-01","decision":"approve"},{"id":"R1-02","decision":"reject"}]}"#,
            "no concept R1-02",
        );
    }

    /// An output that is closed.
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn printed_before_marked_delivered() {
        let dir = setup("feedback-order");
        let root = dir.parent().unwrap().to_path_buf();
        submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","selected":true}]}"#,
        )
        .unwrap();
        // The output is closed: nothing is delivered, nothing is lost.
        assert_eq!(deliver_pending(&root, Some("abc"), &mut Closed), 0);
        assert_eq!(pending(&dir).len(), 1);
        let events = fsx::read_string(&dir.join("events.jsonl")).unwrap();
        assert!(!events.contains("feedback-delivered"));

        let mut out = Vec::new();
        assert_eq!(deliver_pending(&root, Some("abc"), &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("[jewelry-design] The user sent feedback from the design gallery. Use the jewelry-design skill (read references/refinement.md) to act on it. Approvals are final. A selection is a shortlist, not an instruction: confirm it and ask what to do with it unless a comment or note says.\nProject f, round 1"), "{text}");
        assert!(text.contains("- Shortlisted: R1-01"));
        assert!(pending(&dir).is_empty());
        let (events, _) = project::events(&dir);
        let ev = events.last().unwrap();
        assert_eq!(ev["kind"], "feedback-delivered");
        assert_eq!((&ev["round"], &ev["seq"]), (&json!(1), &json!(1)));
        assert_eq!(
            (&ev["by"], &ev["session_id"]),
            (&json!("hook"), &json!("abc"))
        );
        // Once.
        let mut again = Vec::new();
        assert_eq!(deliver_pending(&root, None, &mut again), 0);
        assert!(again.is_empty());

        // A resumed session reads it again, and nothing changes.
        let before = fsx::read_string(&dir.join("events.jsonl")).unwrap();
        let last = last(&dir, "f").unwrap();
        assert_eq!(last["delivered"], true);
        assert_eq!(last["delivery"]["by"], "hook");
        assert!(last["summary"]
            .as_str()
            .unwrap()
            .contains("Shortlisted: R1-01"));
        assert_eq!(fsx::read_string(&dir.join("events.jsonl")).unwrap(), before);
        assert_eq!(session_id(&json!({ "session_id": "a b\n" })), None);
        assert_eq!(session_id(&json!({})), None);
    }

    #[test]
    fn last_is_none_without_feedback_and_newest_otherwise() {
        let dir = setup("feedback-last");
        assert!(last(&dir, "f").is_none());
        submit(&dir, br#"{"round":1,"note":"one"}"#).unwrap();
        submit(&dir, br#"{"round":1,"note":"two"}"#).unwrap();
        // A newer round without feedback does not hide it.
        project::new_round(&dir, "", Some(1)).unwrap();
        let l = last(&dir, "f").unwrap();
        assert_eq!(l["feedback"]["seq"], 2);
        assert_eq!(l["delivered"], false);
        assert!(l["delivery"].is_null());
    }

    #[test]
    fn the_summary_shows_only_the_rounds_concepts() {
        let dir = setup("feedback-ids");
        submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","selected":true,"comment":"keep"}]}"#,
        )
        .unwrap();
        // The file is edited by hand afterwards.
        let (path, mut s) = pending(&dir).remove(0);
        for id in ["R9-01", "$(reboot)", "R1-77", "../x"] {
            s.items.push(Item {
                id: id.into(),
                selected: true,
                decision: Some("approve".into()),
                comment: "evil".into(),
                showcase: vec!["studio".into()],
            });
        }
        fsx::write_json(&path, &s).unwrap();
        let text = summarize(&dir, "f", &pending(&dir)[0].1, None);
        assert!(text.contains("- Shortlisted: R1-01\n") && text.contains("- R1-01: \"keep\""));
        for bad in [
            "R9-01", "reboot", "R1-77", "..", "evil", "Approved", "showcase",
        ] {
            assert!(!text.contains(bad), "{bad} in {text}");
        }
    }

    #[test]
    fn a_second_feedback_adds_to_the_first() {
        let dir = setup("feedback-adds");
        submit(&dir, br#"{"round":1,"note":"first"}"#).unwrap();
        submit(&dir, br#"{"round":1,"note":"second"}"#).unwrap();
        let list = pending_summaries(&dir, "f");
        assert!(!list[0].2.contains("adds to"));
        let sent = &list[0].1.sent;
        assert!(
            list[1].2.contains(&format!(
                "it adds to the feedback above, sent {sent}: both apply"
            )),
            "{}",
            list[1].2
        );
        let root = dir.parent().unwrap().to_path_buf();
        let mut out = Vec::new();
        assert_eq!(deliver_pending(&root, None, &mut out), 2);
        assert_eq!(
            String::from_utf8(out).unwrap().matches("adds to").count(),
            1
        );
    }

    #[test]
    fn an_answered_photo_request_is_not_asked_again() {
        let dir = setup_with_layouts("photos-answered");
        submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-02","showcase":["suede","studio"]}]}"#,
        )
        .unwrap();
        let s = pending(&dir).remove(0).1;
        // An image from before the request does not answer it.
        write_record(&dir, "done", "2020-01-01T00:00:00Z", 0);
        assert!(summarize(&dir, "f", &s, None).contains("--scene studio --scene suede"));
        write_record(&dir, "done", "2999-01-01T00:00:00Z", 0);
        let text = summarize(&dir, "f", &s, None);
        assert!(
            text.contains("jdw showcase f --concept R1-02 --scene suede\n"),
            "{text}"
        );
        assert!(
            text.contains("already made (nothing to do): R1-02 in studio"),
            "{text}"
        );
        assert!(!text.contains("--scene studio"));
    }

    #[test]
    fn decide_reports_the_previous_decision_and_guards_gallery_rejections() {
        let dir = setup("feedback-decide");
        submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","decision":"reject","comment":"too heavy"}]}"#,
        )
        .unwrap();
        let e = decide_by_command(&dir, "R1-01", true, "", false).unwrap_err();
        assert!(e.message.contains("rejected by the user in the gallery"));
        assert!(e.hint.unwrap().contains("--overturn"));
        assert_eq!(project::decisions(&dir)["R1-01"], "rejected");
        let v =
            decide_by_command(&dir, "R1-01", true, "the user changed their mind", true).unwrap();
        assert_eq!(v["decision"], "approved");
        assert_eq!(v["previous"]["decision"], "rejected");
        assert_eq!(v["previous"]["by"], "gallery");
        assert_eq!(v["previous"]["note"], "too heavy");
        // An approval is final, with or without --overturn.
        assert!(decide_by_command(&dir, "R1-01", false, "", true).is_err());
        assert_eq!(
            decide_by_command(&dir, "R1-01", true, "", false).unwrap()["unchanged"],
            true
        );
        // A rejection made by command needs no --overturn; a first decision has no previous one.
        let v = decide_by_command(&dir, "R1-02", false, "", false).unwrap();
        assert!(v["previous"].is_null());
        let v = decide_by_command(&dir, "R1-02", true, "", false).unwrap();
        assert_eq!(v["previous"]["by"], "command");
        assert!(decide_by_command(&dir, "R1-09", true, "", false).is_err());
        let rec = decision_records(&dir);
        assert_eq!(rec["R1-01"].by, "command");
        assert_eq!(rec["R1-01"].note, "the user changed their mind");
    }
}

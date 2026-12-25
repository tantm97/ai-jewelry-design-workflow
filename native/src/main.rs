//! jdw: the command line of the ai-jewelry-design-workflow plugin. Claude calls it; the user can too.

mod assets;
mod browser;
mod catalog;
mod clock;
mod concepts;
mod error;
mod export;
mod feedback;
mod fsx;
mod ids;
mod lock;
mod project;
mod render;
mod segment;
mod server;
mod showcase;
mod sources;
mod trace;

use clap::{Args, Parser, Subcommand};
use error::{JdwError, Result};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Parser)]
#[command(
    name = "jdw",
    version,
    about = "Jewelry design projects: sources, concepts, renders, gallery, export"
)]
struct Cli {
    /// Folder holding the projects (default: $JDW_PROJECTS, else ./jewelry-projects).
    #[arg(long, global = true)]
    dir: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create, list and show projects.
    #[command(subcommand)]
    Project(ProjectCmd),
    /// Add source images (stone photos and references).
    #[command(subcommand)]
    Source(SourceCmd),
    /// The maker's components (mounts, beads, charms, clasps, cords, chains, findings), shared by
    /// every project of the projects folder.
    #[command(subcommand)]
    Catalog(CatalogCmd),
    /// Start a design round.
    #[command(subcommand)]
    Round(RoundCmd),
    /// Add or show concepts.
    #[command(subcommand)]
    Concept(ConceptCmd),
    /// Render concepts to PNG with a local Chrome, Edge or Chromium.
    Render(RenderArgs),
    /// Path-traced product image of a concept in a scene (studio, bokeh-blue, bokeh-warm, suede,
    /// wrist). About 2 minutes per image at 1200 px; never overwrites an earlier image.
    Showcase {
        project: String,
        #[arg(long)]
        concept: String,
        #[arg(long = "scene")]
        scenes: Vec<String>,
        #[arg(long, default_value_t = 1200)]
        size: u32,
        #[arg(long, default_value_t = 256)]
        samples: u32,
    },
    /// Validate and render draft concept files without adding them (for review before adding).
    Preview {
        project: String,
        #[arg(required = true)]
        files: Vec<PathBuf>,
        #[arg(long = "view")]
        views: Vec<String>,
        #[arg(long, default_value_t = 700)]
        size: u32,
    },
    /// Serve the gallery on 127.0.0.1 (runs until stopped). Prints JSON: url, port, requested_port,
    /// and a note when the wanted port was busy and another one is used.
    Gallery {
        project: String,
        #[arg(long, default_value_t = 4817)]
        port: u16,
        /// Open the gallery in the default browser.
        #[arg(long)]
        open: bool,
    },
    /// Print gallery feedback not yet delivered to Claude.
    Feedback {
        project: String,
        /// Mark the feedback as delivered, after it was printed.
        #[arg(long, conflicts_with = "last")]
        mark_delivered: bool,
        /// Print the most recent feedback of the newest round that has one, delivered or not, with
        /// its delivered state (for a resumed session). Changes nothing.
        #[arg(long)]
        last: bool,
    },
    /// Record the user's decision on a concept (only at the user's explicit request). Prints the
    /// decision the concept had before and who made it. An approval is final.
    Decide {
        project: String,
        /// Approve this concept, e.g. R2-03.
        #[arg(
            long,
            value_name = "CONCEPT",
            conflicts_with = "reject",
            required_unless_present = "reject"
        )]
        approve: Option<String>,
        /// Reject this concept (refused for an approved one).
        #[arg(long, value_name = "CONCEPT")]
        reject: Option<String>,
        /// The user's reason, kept with the decision.
        #[arg(long, default_value = "")]
        note: String,
        /// Approve a concept the user rejected in the gallery (only when the user now asks for it).
        #[arg(long, conflicts_with = "reject")]
        overturn: bool,
    },
    /// Export a design package (approved concepts by default).
    Export {
        project: String,
        #[arg(long = "concept")]
        concepts: Vec<String>,
    },
    /// Claude Code hooks.
    #[command(subcommand)]
    Hook(HookCmd),
    /// Internal: cleans up after a browser command that was stopped.
    #[command(hide = true)]
    Watchdog,
}

#[derive(Subcommand)]
enum ProjectCmd {
    New {
        title: String,
        #[arg(long, default_value = "en")]
        language: String,
        #[arg(long)]
        id: Option<String>,
    },
    List,
    Show {
        project: String,
    },
    /// Change the communication language (en or vi).
    Language {
        project: String,
        language: String,
    },
}

#[derive(Subcommand)]
enum SourceCmd {
    Add {
        project: String,
        file: PathBuf,
        /// stone, structure, style, material, element or design
        #[arg(long)]
        role: String,
        /// Size in mm: D (diameter of a round stone, e.g. 15), LxW (20x15) or LxWxH (20x15x7). For
        /// a round stone one number is the diameter; the thickness is always the third number
        /// (15x15x4).
        #[arg(long, value_name = "D|LxW|LxWxH")]
        size: Option<String>,
        /// The size was not measured by the user (assumed from a typical stone): it is stored and
        /// shown as assumed until `jdw source set ... --size-measured` or a new --size.
        #[arg(long, requires = "size")]
        size_assumed: bool,
        /// A note kept with the source (at most 500 characters).
        #[arg(long, default_value = "")]
        note: String,
        /// Where the stone is, when it is not alone on a plain background: cx,cy,rx,ry[,degrees] as
        /// fractions of the photo's width and height.
        #[arg(long, value_name = "CX,CY,RX,RY", allow_hyphen_values = true)]
        stone: Option<String>,
        /// Where the stone's through-hole is: cx,cy,rx,ry, like --stone.
        #[arg(
            long,
            value_name = "CX,CY,RX,RY",
            requires = "stone",
            allow_hyphen_values = true
        )]
        hole: Option<String>,
        /// Only draw the stone's outline on the photo; add nothing.
        #[arg(long)]
        check: bool,
    },
    /// Change the size or the note of a source (the photo and the cut-out are not touched).
    Set {
        project: String,
        /// The source, e.g. S1.
        id: String,
        /// New size in mm: D, LxW or LxWxH (see `source add`). Recorded as measured unless
        /// --size-assumed is given.
        #[arg(long, value_name = "D|LxW|LxWxH")]
        size: Option<String>,
        /// Mark the size as assumed, not measured.
        #[arg(long, conflicts_with = "size_measured")]
        size_assumed: bool,
        /// Mark the size as measured by the user.
        #[arg(long)]
        size_measured: bool,
        /// Replace the note (at most 500 characters).
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Subcommand)]
enum CatalogCmd {
    /// Record a component the maker has. Prints it with its id (K1, K2, ...).
    Add {
        /// mount, bead, charm, clasp, cord, chain, finding or other
        #[arg(long)]
        kind: String,
        /// What it is, in the maker's words (at most 120 characters).
        #[arg(long)]
        name: String,
        /// What it is made of, e.g. "silver 925" (at most 60 characters).
        #[arg(long, default_value = "")]
        material: String,
        /// Size in mm: D (a round item, e.g. 4), LxW or LxWxH.
        #[arg(long, value_name = "D|LxW|LxWxH")]
        size: Option<String>,
        /// A photo of the component (PNG, JPEG or WebP), stored unchanged.
        #[arg(long)]
        photo: Option<PathBuf>,
        /// A note kept with the item (at most 500 characters).
        #[arg(long, default_value = "")]
        note: String,
    },
    /// List the components in use.
    List {
        /// Only this kind.
        #[arg(long)]
        kind: Option<String>,
        /// Retired items too.
        #[arg(long)]
        all: bool,
    },
    Show {
        /// The item, e.g. K3.
        id: String,
    },
    /// Change an item's description. Concepts already added keep the description they were added with.
    Set {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        material: Option<String>,
        #[arg(long, value_name = "D|LxW|LxWxH")]
        size: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Mark an item as no longer available. It is never deleted and its id is never used again.
    Retire { id: String },
}

#[derive(Subcommand)]
enum RoundCmd {
    New {
        project: String,
        /// What the user asked for in this round.
        #[arg(long, default_value = "")]
        request: String,
        /// The round this one refines.
        #[arg(long)]
        from: Option<u32>,
    },
}

#[derive(Subcommand)]
enum ConceptCmd {
    /// Validate concept files and add them to a round (all or nothing).
    Add {
        project: String,
        #[arg(long)]
        round: u32,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    Show {
        project: String,
        id: String,
    },
}

#[derive(Args)]
struct RenderArgs {
    project: String,
    #[arg(long)]
    round: Option<u32>,
    #[arg(long = "concept")]
    concepts: Vec<String>,
    /// front, three-quarter, side, back, top (default three-quarter)
    #[arg(long = "view")]
    views: Vec<String>,
    #[arg(long, default_value_t = 900)]
    size: u32,
}

#[derive(Subcommand)]
enum HookCmd {
    /// UserPromptSubmit: adds pending gallery feedback to Claude's context. Never blocks.
    PromptSubmit,
}

fn print(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

/// A render or showcase that drew what it could still fails the command when an image failed.
fn images_failed(v: &Value) -> Result<()> {
    match v["failed"].as_u64().unwrap_or(0) {
        0 => Ok(()),
        n => Err(JdwError::new(format!(
            "{n} image(s) failed; see \"results\" in the output"
        ))),
    }
}

/// Prints to the real output, reporting a closed one instead of taking the result as printed.
fn emit(v: &Value) -> Result<()> {
    let mut text = serde_json::to_string_pretty(v)?;
    text.push('\n');
    feedback::print_checked(&text)
        .map_err(|e| JdwError::new(format!("could not print the result: {e}")))
}

/// Why `project list` found nothing in `root`, when the folder itself explains it.
fn list_hint(root: &Path) -> Option<String> {
    let nested = root.join(project::FOLDER);
    if root.join("project.json").is_file() {
        let parent = root.parent().unwrap_or(root);
        return Some(format!(
            "{} is a project, not the folder holding projects; use --dir {}",
            root.display(),
            parent.display()
        ));
    }
    if nested.is_dir() {
        return Some(format!(
            "{} holds a {} folder; use --dir {}",
            root.display(),
            project::FOLDER,
            nested.display()
        ));
    }
    // A projects folder next to an ancestor: the command was run from a sub-folder.
    let above = root
        .ancestors()
        .skip(1)
        .map(|a| a.join(project::FOLDER))
        .find(|c| c != root && c.is_dir());
    let missing = !root.is_dir();
    match (missing, above) {
        (_, Some(found)) => Some(format!(
            "{}; projects are in {}: use --dir {} or run jdw from its parent folder",
            if missing {
                format!("{} does not exist", root.display())
            } else {
                format!("{} holds no project", root.display())
            },
            found.display(),
            found.display()
        )),
        (true, None) => Some(format!(
            "{} does not exist; run jdw from the folder where the projects were created, pass --dir <folder>, or create one with `jdw project new`",
            root.display()
        )),
        (false, None) => None,
    }
}

fn run(cli: Cli) -> Result<()> {
    if matches!(cli.cmd, Cmd::Watchdog) {
        browser::watchdog();
        return Ok(());
    }
    let root = project::root(cli.dir.as_deref())?;
    match cli.cmd {
        Cmd::Project(ProjectCmd::New {
            title,
            language,
            id,
        }) => {
            let (dir, p) = project::create(&root, &title, &language, id.as_deref())?;
            print(&json!({ "project": p, "folder": dir }));
        }
        Cmd::Project(ProjectCmd::List) => {
            let projects = project::list(&root)?;
            let mut out = json!({ "folder": root, "projects": projects });
            if projects.is_empty() {
                if let Some(h) = list_hint(&root) {
                    out["hint"] = json!(h);
                }
            }
            print(&out);
        }
        Cmd::Project(ProjectCmd::Show { project: id }) => {
            let (dir, p) = project::open(&root, &id)?;
            let decisions = project::decisions(&dir);
            let rounds: Vec<Value> = project::rounds(&dir)
                .iter()
                .map(|r| {
                    let cs: Vec<Value> = r
                        .concepts
                        .iter()
                        .map(|c| {
                            let name = concepts::load(&dir, c).ok().and_then(|v| v["name"].as_str().map(String::from));
                            json!({ "id": c, "name": name, "decision": decisions.get(c), "renders": server::rendered_views(&dir, c) })
                        })
                        .collect();
                    json!({ "n": r.n, "request": r.request, "from_round": r.from_round, "concepts": cs })
                })
                .collect();
            let srcs: Vec<Value> = sources::load(&dir)?
                .sources
                .iter()
                .map(|s| json!({ "id": s.id, "role": s.role, "size_mm": s.size_mm, "size_assumed": s.size_assumed, "note": s.note, "confidence": s.stone.as_ref().map(|x| x.confidence) }))
                .collect();
            let (_, bad) = project::events(&dir);
            print(
                &json!({ "project": p, "folder": dir, "sources": srcs, "rounds": rounds, "pending_feedback": feedback::pending(&dir).len(), "unreadable_events": bad }),
            );
        }
        Cmd::Project(ProjectCmd::Language {
            project: id,
            language,
        }) => {
            let (dir, mut p) = project::open(&root, &id)?;
            project::set_language(&dir, &mut p, &language)?;
            print(&json!({ "project": p }));
        }
        Cmd::Source(SourceCmd::Add {
            project: id,
            file,
            role,
            size,
            size_assumed,
            note,
            stone,
            hole,
            check,
        }) => {
            let (dir, _) = project::open(&root, &id)?;
            let size = size.as_deref().map(sources::parse_size).transpose()?;
            sources::check_note(&note)?;
            let hint = stone
                .map(|s| sources::Hint::parse(&s, hole.as_deref()))
                .transpose()?;
            if check {
                if role != "stone" {
                    return error::fail("--check is only for a stone photo (--role stone)");
                }
                print(&serde_json::to_value(sources::check(
                    &dir,
                    &file,
                    hint.as_ref(),
                )?)?);
                return Ok(());
            }
            if let Some(old) = sources::find_existing(&dir, &file, &role, hint.as_ref())? {
                let mut v = source_json(&dir, &old)?;
                v["already_added"] = json!(true);
                let differs = size.is_some_and(|s| old.size_mm != Some(s))
                    || (size.is_some() && size_assumed != old.size_assumed)
                    || (!note.is_empty() && note != old.note);
                if differs {
                    if let Some(w) = v.get("warning").cloned() {
                        v["cutout_warning"] = w;
                    }
                    v["warning"] = json!(format!(
                        "this photo is already source {0}; nothing was changed. The size and note printed here are the stored ones. To change them: jdw source set {id} {0} [--size D|LxW|LxWxH] [--size-assumed|--size-measured] [--note \"...\"]",
                        old.id
                    ));
                }
                print(&v);
                return Ok(());
            }
            // An assumed size is set in a second step: if that step never happens the source has
            // no size, which is true, instead of an assumed size shown as measured.
            let first = if size_assumed { None } else { size };
            let mut s = sources::add(&dir, &file, &role, first, &note, hint.as_ref())?;
            if size_assumed {
                s = sources::set(
                    &dir,
                    &s.id,
                    &sources::Change {
                        size_mm: size,
                        assumed: Some(true),
                        note: None,
                    },
                )?;
            }
            print(&source_json(&dir, &s)?);
        }
        Cmd::Source(SourceCmd::Set {
            project: id,
            id: source,
            size,
            size_assumed,
            size_measured,
            note,
        }) => {
            let (dir, _) = project::open(&root, &id)?;
            let change = sources::Change {
                size_mm: size.as_deref().map(sources::parse_size).transpose()?,
                assumed: match (size_assumed, size_measured) {
                    (true, _) => Some(true),
                    (_, true) => Some(false),
                    _ => None,
                },
                note: note.as_deref(),
            };
            let s = sources::set(&dir, &source, &change)?;
            print(&source_json(&dir, &s)?);
        }
        Cmd::Catalog(CatalogCmd::Add {
            kind,
            name,
            material,
            size,
            photo,
            note,
        }) => {
            let item = catalog::add(
                &root,
                &catalog::New {
                    kind: &kind,
                    name: &name,
                    material: &material,
                    size: size.as_deref(),
                    photo: photo.as_deref(),
                    note: &note,
                },
            )?;
            print(&item_json(&root, &item)?);
        }
        Cmd::Catalog(CatalogCmd::List { kind, all }) => {
            if let Some(k) = kind.as_deref().filter(|k| !catalog::KINDS.contains(k)) {
                return Err(JdwError::new(format!("unknown kind {k:?}"))
                    .hint(format!("kinds: {}", catalog::KINDS.join(", "))));
            }
            let items = catalog::load(&root)?
                .items
                .iter()
                .filter(|i| all || !i.retired)
                .filter(|i| kind.as_deref().is_none_or(|k| i.kind == k))
                .map(|i| item_json(&root, i))
                .collect::<Result<Vec<Value>>>()?;
            let mut out = json!({ "folder": root.join(catalog::FOLDER), "items": items });
            if items.is_empty() && kind.is_none() {
                out["hint"] = json!("no components yet: add what the maker has with `jdw catalog add --kind bead --name \"...\" --material \"...\" --size 4 [--photo file]`");
            }
            print(&out);
        }
        Cmd::Catalog(CatalogCmd::Show { id }) => {
            let index = catalog::load(&root)?;
            let item = index.find(&id).ok_or_else(|| {
                JdwError::new(format!("no catalogue item {id}"))
                    .hint("list the items with `jdw catalog list --all`")
            })?;
            print(&item_json(&root, item)?);
        }
        Cmd::Catalog(CatalogCmd::Set {
            id,
            name,
            material,
            size,
            note,
        }) => {
            let change = catalog::Change {
                name: name.as_deref(),
                material: material.as_deref(),
                size: size.as_deref(),
                note: note.as_deref(),
                retire: false,
            };
            print(&item_json(&root, &catalog::set(&root, &id, &change)?)?);
        }
        Cmd::Catalog(CatalogCmd::Retire { id }) => {
            let change = catalog::Change {
                retire: true,
                ..catalog::Change::default()
            };
            print(&item_json(&root, &catalog::set(&root, &id, &change)?)?);
        }
        Cmd::Round(RoundCmd::New {
            project: id,
            request,
            from,
        }) => {
            let (dir, _) = project::open(&root, &id)?;
            let r = project::new_round(&dir, &request, from)?;
            print(&json!({ "round": r.n, "folder": ids::round_dir(&dir, r.n) }));
        }
        Cmd::Concept(ConceptCmd::Add {
            project: id,
            round,
            files,
        }) => {
            let (dir, _) = project::open(&root, &id)?;
            let added = concepts::add(&dir, round, &files)?;
            print(&json!({ "added": added }));
        }
        Cmd::Concept(ConceptCmd::Show {
            project: id,
            id: cid,
        }) => {
            let (dir, _) = project::open(&root, &id)?;
            print(&concepts::load(&dir, &cid)?);
        }
        Cmd::Render(a) => {
            let v = render::run(
                &root,
                &a.project,
                &render::Request {
                    round: a.round,
                    concepts: &a.concepts,
                    views: &a.views,
                    size: a.size,
                },
            )?;
            print(&v);
            images_failed(&v)?;
        }
        Cmd::Showcase {
            project: id,
            concept,
            scenes,
            size,
            samples,
        } => {
            let v = showcase::run(
                &root,
                &id,
                &showcase::Request {
                    concept: &concept,
                    scenes: &scenes,
                    size,
                    samples,
                },
            )?;
            print(&v);
            images_failed(&v)?;
        }
        Cmd::Preview {
            project: id,
            files,
            views,
            size,
        } => print(&render::preview(&root, &id, &files, &views, size)?),
        Cmd::Gallery {
            project: id,
            port,
            open,
        } => {
            let (dir, _) = project::open(&root, &id)?;
            let ctx = Arc::new(server::Ctx {
                dir,
                project_id: id,
                drafts: Vec::new(),
                reports: Mutex::new(Default::default()),
                showcase: Mutex::new(Default::default()),
            });
            let (running, busy) = match server::start(Arc::clone(&ctx), port) {
                Ok(r) => (r, None),
                Err(e) => (server::start(ctx, 0)?, Some(e.message)),
            };
            let url = format!("http://127.0.0.1:{}/", running.port);
            let mut out = json!({
                "url": url,
                "port": running.port,
                "requested_port": port,
                "stop": "Ctrl+C",
            });
            if let Some(why) = busy {
                out["note"] = json!(format!(
                    "port {port} was not available ({why}), probably because another gallery is running; this gallery is at {url}. A browser tab opened on port {port} belongs to the other one and may be stale: open {url} instead."
                ));
            }
            print(&out);
            if open {
                open_url(&url);
            }
            for w in running.workers {
                let _ = w.join();
            }
        }
        Cmd::Feedback {
            project: id,
            mark_delivered,
            last,
        } => {
            let (dir, _) = project::open(&root, &id)?;
            if last {
                print(&json!({ "last": feedback::last(&dir, &id) }));
                return Ok(());
            }
            let pending = feedback::pending_summaries(&dir, &id);
            let list: Vec<Value> = pending
                .iter()
                .map(|(_, s, summary)| json!({ "summary": summary, "feedback": s }))
                .collect();
            // Printed first: feedback that could not be printed stays pending.
            emit(&json!({ "pending": list, "open_photo_requests": feedback::open_photos(&dir) }))?;
            if mark_delivered {
                for (path, s, _) in &pending {
                    feedback::deliver(&dir, path, s, "command", None)?;
                }
            }
        }
        Cmd::Decide {
            project: id,
            approve,
            reject,
            note,
            overturn,
        } => {
            let (dir, _) = project::open(&root, &id)?;
            let (concept, ok) = match (approve, reject) {
                (Some(c), _) => (c, true),
                (None, Some(c)) => (c, false),
                (None, None) => return Err(JdwError::new("give --approve <id> or --reject <id>")),
            };
            print(&feedback::decide_by_command(
                &dir, &concept, ok, &note, overturn,
            )?);
        }
        Cmd::Export {
            project: id,
            concepts,
        } => print(&export::run(&root, &id, &concepts)?),
        Cmd::Hook(HookCmd::PromptSubmit) => {
            let mut input = String::new();
            let _ = std::io::stdin()
                .take(1024 * 1024)
                .read_to_string(&mut input);
            feedback::hook_prompt_submit(&input);
        }
        Cmd::Watchdog => {}
    }
    Ok(())
}

/// A catalogue item as the catalogue commands print it: the record and the full path of its photo.
fn item_json(root: &Path, item: &catalog::Item) -> Result<Value> {
    let mut v = serde_json::to_value(item)?;
    if let Some(p) = catalog::photo_path(root, item) {
        v["photo_path"] = json!(p);
    }
    Ok(v)
}

/// A source as the source commands print it: the record without the outline, with full paths.
fn source_json(dir: &Path, s: &sources::Source) -> Result<Value> {
    let mut v = serde_json::to_value(s)?;
    v["size_assumed"] = json!(s.size_assumed);
    if let Some(st) = s.stone.as_ref() {
        v["cutout_file"] = json!(dir.join("sources").join(&st.cutout));
        if st.confidence < segment::CHECK_BELOW {
            v["warning"] = json!("low-confidence cut-out: look at the cut-out image, then give or correct the --stone hint, or retake the photo");
        }
    }
    if let Some(o) = v.get_mut("stone").and_then(Value::as_object_mut) {
        o.remove("outline");
    }
    v["file_path"] = json!(dir.join("sources").join(&s.file));
    Ok(v)
}

fn open_url(url: &str) {
    let r = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = r {
        eprintln!("jdw: could not open the browser: {e}");
    }
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("jdw: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn an_empty_project_list_explains_itself() {
        let base = project::tests::temp_root("cli-list");
        let root = base.join("work").join(project::FOLDER);
        // The folder does not exist and no other is near.
        let h = list_hint(&root).unwrap();
        assert!(h.contains("does not exist") && h.contains("--dir"), "{h}");
        project::create(&root, "Lotus", "en", None).unwrap();
        assert_eq!(list_hint(&root), None, "projects exist: no hint");
        // The folder is itself a project.
        let h = list_hint(&root.join("lotus")).unwrap();
        assert!(
            h.contains("is a project") && h.ends_with(&root.display().to_string()),
            "{h}"
        );
        // The folder holds jewelry-projects (the workspace was named instead).
        let h = list_hint(&base.join("work")).unwrap();
        assert!(h.contains(&format!("use --dir {}", root.display())), "{h}");
        // Run from a sub-folder: the default folder does not exist, an ancestor has one.
        let sub = base.join("work").join("photos").join(project::FOLDER);
        let h = list_hint(&sub).unwrap();
        assert!(
            h.contains("does not exist") && h.contains(&root.display().to_string()),
            "{h}"
        );
    }

    fn help(path: &[&str]) -> String {
        let mut cmd = Cli::command();
        let mut sub = &mut cmd;
        for name in path {
            sub = sub.find_subcommand_mut(name).unwrap();
        }
        sub.render_long_help().to_string()
    }

    #[test]
    fn help_shows_the_options() {
        let decide = help(&["decide"]);
        for opt in ["--approve", "--reject", "--note", "--overturn"] {
            assert!(decide.contains(opt), "{opt} in\n{decide}");
        }
        let add = help(&["source", "add"]);
        assert!(
            add.contains("one number is the diameter") && add.contains("15x15x4"),
            "{add}"
        );
        assert!(add.contains("--size-assumed"));
        assert!(help(&["source", "set"]).contains("--size-measured"));
        assert!(help(&["feedback"]).contains("--last"));
        let add = help(&["catalog", "add"]);
        for opt in [
            "--kind",
            "--name",
            "--material",
            "--size",
            "--photo",
            "--note",
        ] {
            assert!(add.contains(opt), "{opt} in\n{add}");
        }
        assert!(help(&["catalog", "list"]).contains("--all"));
    }

    #[test]
    fn option_combinations() {
        let parse = |args: &[&str]| Cli::try_parse_from([&["jdw"], args].concat()).is_ok();
        assert!(parse(&[
            "source",
            "add",
            "p",
            "f.png",
            "--role",
            "stone",
            "--size",
            "15",
            "--size-assumed"
        ]));
        assert!(!parse(&[
            "source",
            "add",
            "p",
            "f.png",
            "--role",
            "stone",
            "--size-assumed"
        ]));
        assert!(parse(&["source", "set", "p", "S1", "--size-measured"]));
        assert!(!parse(&[
            "source",
            "set",
            "p",
            "S1",
            "--size-measured",
            "--size-assumed"
        ]));
        assert!(parse(&["decide", "p", "--approve", "R1-01", "--overturn"]));
        assert!(!parse(&["decide", "p", "--reject", "R1-01", "--overturn"]));
        assert!(!parse(&[
            "decide",
            "p",
            "--approve",
            "R1-01",
            "--reject",
            "R1-02"
        ]));
        assert!(!parse(&["decide", "p"]));
        assert!(!parse(&["feedback", "p", "--last", "--mark-delivered"]));
        assert!(parse(&[
            "catalog", "add", "--kind", "bead", "--name", "Spacer", "--size", "4"
        ]));
        assert!(!parse(&["catalog", "add", "--name", "Spacer"]));
        assert!(parse(&["catalog", "list", "--kind", "bead", "--all"]));
        assert!(parse(&["catalog", "set", "K1", "--note", "x"]));
        assert!(parse(&["catalog", "retire", "K1"]));
        assert!(parse(&["catalog", "show", "K1"]));
    }
}

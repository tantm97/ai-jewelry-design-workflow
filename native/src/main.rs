//! jdw: the command line of the ai-jewelry-design-workflow plugin. Claude calls it; the user can too.

mod assets;
mod browser;
mod clock;
mod concepts;
mod error;
mod export;
mod feedback;
mod fsx;
mod ids;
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
use std::path::PathBuf;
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
    /// Serve the gallery on 127.0.0.1 (runs until stopped).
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
        /// Mark the printed feedback as delivered.
        #[arg(long)]
        mark_delivered: bool,
    },
    /// Record the user's decision on a concept (only at the user's explicit request).
    Decide {
        project: String,
        #[arg(long, conflicts_with = "reject", required_unless_present = "reject")]
        approve: Option<String>,
        #[arg(long)]
        reject: Option<String>,
        #[arg(long, default_value = "")]
        note: String,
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
        /// Length x width [x height] in mm, e.g. 20x15x7.
        #[arg(long)]
        size: Option<String>,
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

fn run(cli: Cli) -> Result<()> {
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
            print(&json!({ "folder": root, "projects": project::list(&root)? }))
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
                .map(|s| json!({ "id": s.id, "role": s.role, "size_mm": s.size_mm, "note": s.note, "confidence": s.stone.as_ref().map(|x| x.confidence) }))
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
            note,
            stone,
            hole,
            check,
        }) => {
            let (dir, _) = project::open(&root, &id)?;
            let size = size.as_deref().map(sources::parse_size).transpose()?;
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
            let s = sources::add(&dir, &file, &role, size, &note, hint.as_ref())?;
            let mut v = serde_json::to_value(&s)?;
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
            print(&v);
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
        }
        Cmd::Showcase {
            project: id,
            concept,
            scenes,
            size,
            samples,
        } => print(&showcase::run(
            &root,
            &id,
            &showcase::Request {
                concept: &concept,
                scenes: &scenes,
                size,
                samples,
            },
        )?),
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
            let running =
                server::start(Arc::clone(&ctx), port).or_else(|_| server::start(ctx, 0))?;
            let url = format!("http://127.0.0.1:{}/", running.port);
            println!("Gallery: {url}\nStop with Ctrl+C.");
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
        } => {
            let (dir, _) = project::open(&root, &id)?;
            let pending = feedback::pending(&dir);
            let list: Vec<Value> = pending
                .iter()
                .map(|(_, s)| json!({ "summary": feedback::summarize(&id, s), "feedback": s }))
                .collect();
            if mark_delivered {
                for (path, s) in &pending {
                    feedback::mark_delivered(path, s)?;
                }
            }
            print(&json!({ "pending": list, "open_photo_requests": feedback::open_photos(&dir) }));
        }
        Cmd::Decide {
            project: id,
            approve,
            reject,
            note,
        } => {
            let (dir, _) = project::open(&root, &id)?;
            let (concept, ok) = match (approve, reject) {
                (Some(c), _) => (c, true),
                (None, Some(c)) => (c, false),
                (None, None) => return Err(JdwError::new("give --approve <id> or --reject <id>")),
            };
            project::decide(&dir, &concept, ok, "command", &note)?;
            print(
                &json!({ "concept": concept, "decision": if ok { "approved" } else { "rejected" } }),
            );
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
    }
    Ok(())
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

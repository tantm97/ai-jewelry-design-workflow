//! Design package: renders, a design sheet per concept, sources and history. Conceptual only.

use crate::clock;
use crate::concepts;
use crate::error::{fail, Result};
use crate::fsx;
use crate::ids;
use crate::project;
use crate::server;
use crate::sources;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::path::Path;

const NOTICE: &str = "These are conceptual design visualisations made with the ai-jewelry-design-workflow. \
They are not CAD models or manufacturing specifications: dimensions are indicative, construction notes are \
conceptual, and a bench jeweller or CAD designer must confirm every detail. Nothing here states a stone's \
authenticity, treatment or internal integrity.";

fn list(v: &Value) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| format!("- {s}\n"))
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "- n/a\n".to_string())
}

fn sheet(c: &Value, views: &[String]) -> String {
    let s = |k: &str| c[k].as_str().unwrap_or("n/a").to_string();
    let mut md = String::new();
    let _ = writeln!(md, "# {} — {}\n", s("id"), s("name"));
    let _ = writeln!(
        md,
        "> Conceptual design, not a manufacturing specification.\n"
    );
    let _ = writeln!(md, "| | |\n|---|---|");
    for (label, key) in [
        ("Category", "category"),
        ("Style", "style"),
        ("Complexity", "complexity"),
        ("Stone preservation", "preservation"),
    ] {
        let _ = writeln!(md, "| {label} | {} |", s(key));
    }
    let parents = c["parents"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let _ = writeln!(
        md,
        "| Parents | {} |\n",
        if parents.is_empty() { "none" } else { &parents }
    );
    let _ = writeln!(md, "## Rationale\n\n{}\n", s("rationale"));
    for (title, key) in [
        ("Materials", "materials"),
        ("Stone shapes", "stone_shapes"),
        ("Distinctive features", "features"),
        ("Conceptual construction notes", "manufacturing"),
        ("Limitations and assumptions", "limitations"),
    ] {
        let _ = writeln!(md, "## {title}\n\n{}", list(&c[key]));
    }
    let _ = writeln!(
        md,
        "## Model (dimensions in mm, indicative)\n\n```json\n{}\n```\n",
        serde_json::to_string_pretty(&c["model"]).unwrap_or_default()
    );
    let _ = writeln!(md, "## Images\n");
    for v in views {
        let _ = writeln!(md, "![{v}]({}-{v}.png)", s("id"));
    }
    md
}

pub fn run(root: &Path, project_id: &str, wanted: &[String]) -> Result<Value> {
    let (dir, p) = project::open(root, project_id)?;
    let decisions = project::decisions(&dir);
    let chosen: Vec<String> = if wanted.is_empty() {
        decisions
            .iter()
            .filter(|(_, d)| *d == "approved")
            .map(|(c, _)| c.clone())
            .collect()
    } else {
        wanted.to_vec()
    };
    if chosen.is_empty() {
        return fail("no approved concept to export; approve one in the gallery or name concepts with --concept");
    }
    let out = dir.join("exports").join(clock::stamp());
    if out.exists() {
        return fail("an export was made this second; try again");
    }
    for id in &chosen {
        let c = concepts::load(&dir, id)?;
        let views = server::rendered_views(&dir, id);
        let cdir = out.join(id);
        let Some((r, _)) = ids::parse_concept_id(id) else {
            continue;
        };
        for v in &views {
            let f = format!("{id}-{v}.png");
            fsx::copy(
                &ids::round_dir(&dir, r).join("renders").join(&f),
                &cdir.join(&f),
            )?;
        }
        // Showcase images and their notes (scene, samples, how the stone is shown).
        let sdir = ids::round_dir(&dir, r).join("showcase");
        for f in crate::showcase::files_of(&dir, id) {
            fsx::copy(&sdir.join(&f), &cdir.join("showcase").join(&f))?;
            let meta = std::path::Path::new(&f).with_extension("json");
            if sdir.join(&meta).is_file() {
                fsx::copy(&sdir.join(&meta), &cdir.join("showcase").join(&meta))?;
            }
        }
        fsx::write_json(&cdir.join("concept.json"), &c)?;
        fsx::write_atomic(&cdir.join("design.md"), sheet(&c, &views).as_bytes())?;
    }
    for s in sources::load(&dir)?.sources {
        fsx::copy(
            &dir.join("sources").join(&s.file),
            &out.join("sources").join(format!("{}-{}", s.id, s.file)),
        )?;
    }
    if dir.join("events.jsonl").is_file() {
        fsx::copy(&dir.join("events.jsonl"), &out.join("history.jsonl"))?;
    }
    let mut readme = format!(
        "# {} — design package\n\n{NOTICE}\n\nExported {}.\n\n| Concept | Status |\n|---|---|\n",
        p.title,
        clock::now()
    );
    for id in &chosen {
        let _ = writeln!(
            readme,
            "| [{id}]({id}/design.md) | {} |",
            decisions
                .get(id)
                .map(String::as_str)
                .unwrap_or("not decided")
        );
    }
    readme.push_str("\n`sources/` holds the original images exactly as given. `history.jsonl` is the project's event log.\n");
    fsx::write_atomic(&out.join("README.md"), readme.as_bytes())?;
    project::log(
        &dir,
        "exported",
        json!({ "concepts": chosen, "folder": out }),
    )?;
    Ok(json!({ "folder": out, "concepts": chosen }))
}

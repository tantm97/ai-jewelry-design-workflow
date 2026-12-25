//! Concepts: card fields plus a model (layout and parts). Added only as new files with new ids;
//! nothing edits or deletes a concept. Part semantics belong to the renderer; this checks the
//! envelope: fields, layout, known part types, ids, stone references, numbers and materials.

use crate::assets;
use crate::catalog as stock;
use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::lock;
use crate::project;
use crate::sources;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// File in which `jdw preview` records the checks of each draft model it rendered.
pub const CHECKS_FILE: &str = "drafts/previews/checks.json";

/// How many checks the file keeps: plenty for a session.
const CHECKS_KEPT: usize = 500;

/// Identifies the renderer that ran a check: the crate version and the content of every renderer
/// file, so a pass from an older renderer is not trusted by a newer one.
pub fn renderer_stamp() -> &'static str {
    static STAMP: OnceLock<String> = OnceLock::new();
    STAMP.get_or_init(|| {
        let mut h = Sha256::new();
        for path in assets::paths().filter(|p| p.starts_with("renderer/")) {
            h.update(path.as_bytes());
            h.update([0]);
            h.update(Sha256::digest(assets::get(path).unwrap_or_default()));
        }
        format!("{}-{:x}", env!("CARGO_PKG_VERSION"), h.finalize())
    })
}

fn key_for(stamp: &str, v: &Value) -> String {
    let mut h = Sha256::new();
    h.update(stamp.as_bytes());
    h.update([0]);
    h.update(v["model"].to_string().as_bytes());
    format!("{:x}", h.finalize())
}

/// Content key of a draft's model under this renderer: the checks depend on these two only.
pub fn model_key(v: &Value) -> String {
    key_for(renderer_stamp(), v)
}

fn read_checks(dir: &Path) -> Map<String, Value> {
    let path = dir.join(CHECKS_FILE);
    if path.is_file() {
        fsx::read_json(&path).unwrap_or_default()
    } else {
        Map::new()
    }
}

/// Drops the oldest checks beyond the cap; the newest (highest seq) always stay. Records of the
/// old shape have no seq and go first.
fn evict(all: &mut Map<String, Value>, keep: usize) {
    if all.len() <= keep {
        return;
    }
    let mut by_age: Vec<(u64, String)> = all
        .iter()
        .map(|(k, v)| (v["seq"].as_u64().unwrap_or(0), k.clone()))
        .collect();
    by_age.sort();
    for (_, k) in by_age.iter().take(all.len() - keep) {
        all.remove(k);
    }
}

/// Records what the renderer found for a draft model: construction problems and spec errors.
pub fn record_check(
    dir: &Path,
    v: &Value,
    construction: &[String],
    spec_errors: &[String],
) -> Result<()> {
    let _lock = lock::project(dir)?;
    let mut all = read_checks(dir);
    let seq = all
        .values()
        .filter_map(|c| c["seq"].as_u64())
        .max()
        .unwrap_or(0)
        + 1;
    all.insert(
        model_key(v),
        json!({ "seq": seq, "construction": construction, "spec_errors": spec_errors }),
    );
    evict(&mut all, CHECKS_KEPT);
    fsx::write_json(&dir.join(CHECKS_FILE), &Value::Object(all))
}

/// Forgets the check of a draft model: its page failed before the construction check ran, so an
/// earlier pass says nothing about it.
pub fn forget_check(dir: &Path, v: &Value) -> Result<()> {
    let _lock = lock::project(dir)?;
    let mut all = read_checks(dir);
    if all.remove(&model_key(v)).is_none() {
        return Ok(());
    }
    fsx::write_json(&dir.join(CHECKS_FILE), &Value::Object(all))
}

/// The problems recorded for this model (construction problems, then spec errors), or an error
/// when this renderer never previewed it. Records written before spec errors were kept (a bare
/// list) count as not previewed.
fn checked(dir: &Path, v: &Value) -> std::result::Result<Vec<String>, String> {
    let all = read_checks(dir);
    let texts = |x: &Value, label: &str| -> Option<Vec<String>> {
        Some(
            x.as_array()?
                .iter()
                .filter_map(|e| e.as_str().map(|e| format!("{label}: {e}")))
                .collect(),
        )
    };
    let found = all.get(&model_key(v)).and_then(|c| {
        let mut list = texts(&c["construction"], "construction")?;
        list.extend(texts(&c["spec_errors"], "spec error")?);
        Some(list)
    });
    found.ok_or_else(|| {
        "not previewed: run `jdw preview` on it first (the construction and spec checks run there)"
            .into()
    })
}

pub struct Catalog {
    layouts: Vec<String>,
    parts: BTreeSet<String>,
    stone_parts: BTreeSet<String>,
    metals: Vec<String>,
    stones: Vec<String>,
    cords: Vec<String>,
}

/// Parts that are a strap round the neck: a new one states its worn length.
const STRAPS: [&str; 4] = ["cord", "cord-loop", "chain", "chain-through"];

pub fn catalog() -> Result<Catalog> {
    let v: Value = serde_json::from_slice(&assets::get("renderer/parts.json")?)?;
    let strings = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let parts_obj = v["parts"].as_object().cloned().unwrap_or_default();
    Ok(Catalog {
        layouts: strings("layouts"),
        parts: parts_obj.keys().cloned().collect(),
        stone_parts: parts_obj
            .iter()
            .filter(|(_, d)| d["group"] == "stone")
            .map(|(k, _)| k.clone())
            .collect(),
        metals: strings("metals"),
        stones: strings("stones"),
        cords: v["cords"]["colours"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn str_field(c: &Map<String, Value>, key: &str, max: usize, errors: &mut Vec<String>) {
    match c.get(key).and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() && s.chars().count() <= max => {}
        _ => errors.push(format!(
            "{key}: a text of 1 to {max} characters is required"
        )),
    }
}

fn list_field(c: &Map<String, Value>, key: &str, errors: &mut Vec<String>) {
    match c.get(key) {
        None => {}
        Some(Value::Array(a))
            if a.len() <= 40
                && a.iter()
                    .all(|x| x.as_str().is_some_and(|s| s.chars().count() <= 400)) => {}
        _ => errors.push(format!("{key}: a list of texts is required")),
    }
}

fn check_numbers(v: &Value, path: &str, errors: &mut Vec<String>) {
    match v {
        Value::Number(n) => {
            if !n
                .as_f64()
                .is_some_and(|f| f.is_finite() && f.abs() <= 500.0)
            {
                errors.push(format!("{path}: numbers must be within ±500"));
            }
        }
        Value::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, x)| check_numbers(x, &format!("{path}[{i}]"), errors)),
        Value::Object(o) => {
            // A strap's worn length is the one measure longer than the piece itself.
            let strap = o
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| STRAPS.contains(&t));
            for (k, x) in o {
                if strap && k == "length" && x.is_number() {
                    if !x.as_f64().is_some_and(|f| (350.0..=900.0).contains(&f)) {
                        errors.push(format!("{path}.length: a worn length is 350 to 900 mm"));
                    }
                } else {
                    check_numbers(x, &format!("{path}.{k}"), errors);
                }
            }
        }
        _ => {}
    }
}

fn check_material(
    v: &Value,
    path: &str,
    cat: &Catalog,
    stone_sources: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    match v {
        Value::String(s) => {
            let cord = s
                .strip_prefix("cord-")
                .is_some_and(|c| cat.cords.iter().any(|x| x == c));
            if !cat.metals.contains(s) && !cat.stones.contains(s) && !cord {
                errors.push(format!(
                    "{path}: unknown material {s:?}; metals: {}; stones: {}",
                    cat.metals.join(", "),
                    cat.stones.join(", ")
                ));
            }
        }
        Value::Object(o) => {
            if let Some(p) = o.get("photo") {
                match p.as_str() {
                    Some(id) if stone_sources.contains(id) => {}
                    _ => errors.push(format!(
                        "{path}: photo must name a stone source of this project ({})",
                        if stone_sources.is_empty() {
                            "none added yet".to_string()
                        } else {
                            stone_sources.iter().cloned().collect::<Vec<_>>().join(", ")
                        }
                    )),
                }
            } else if let Some(c) = o.get("color").and_then(Value::as_str) {
                let ok = c.len() == 7
                    && c.starts_with('#')
                    && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
                if !ok {
                    errors.push(format!("{path}: color must look like #1a2b3c"));
                }
            } else {
                errors.push(format!("{path}: a material object needs photo or color"));
            }
        }
        _ => errors.push(format!("{path}: material must be a name or an object")),
    }
}

/// Checks one concept. Returns the list of problems (empty when valid).
pub fn validate(
    concept: &Value,
    cat: &Catalog,
    stone_sources: &BTreeSet<String>,
    known_concepts: &BTreeSet<String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(c) = concept.as_object() else {
        return vec!["a concept must be a JSON object".to_string()];
    };
    str_field(c, "name", 120, &mut errors);
    str_field(c, "category", 60, &mut errors);
    str_field(c, "style", 200, &mut errors);
    str_field(c, "rationale", 2000, &mut errors);
    for key in [
        "materials",
        "stone_shapes",
        "features",
        "manufacturing",
        "limitations",
        "custom_work",
    ] {
        list_field(c, key, &mut errors);
    }
    if !matches!(
        c.get("complexity").and_then(Value::as_str),
        Some("low" | "medium" | "high")
    ) {
        errors.push("complexity: low, medium or high".to_string());
    }
    if !matches!(
        c.get("preservation").and_then(Value::as_str),
        None | Some("strict" | "creative")
    ) {
        errors.push("preservation: strict or creative".to_string());
    }
    match c.get("parents") {
        None => {}
        Some(Value::Array(a)) => {
            for p in a {
                match p.as_str() {
                    Some(id) if known_concepts.contains(id) => {}
                    _ => errors.push(format!("parents: {p} is not an existing concept")),
                }
            }
        }
        _ => errors.push("parents: a list of concept ids".to_string()),
    }

    let Some(model) = c.get("model").and_then(Value::as_object) else {
        errors.push("model: an object with layout and parts is required".to_string());
        return errors;
    };
    match model.get("layout").and_then(Value::as_str) {
        Some(l) if cat.layouts.iter().any(|x| x == l) => {}
        _ => errors.push(format!("model.layout: one of {}", cat.layouts.join(", "))),
    }
    if let Some(m) = model.get("metal") {
        if !m
            .as_str()
            .is_some_and(|s| cat.metals.iter().any(|x| x == s))
        {
            errors.push(format!("model.metal: one of {}", cat.metals.join(", ")));
        }
    }
    if let Some(o) = model.get("orientation") {
        if !matches!(o.as_str(), Some("north-south" | "east-west")) {
            errors.push("model.orientation: north-south or east-west".to_string());
        }
    }
    let Some(parts) = model.get("parts").and_then(Value::as_array) else {
        errors.push("model.parts: a list is required".to_string());
        return errors;
    };
    if parts.is_empty() || parts.len() > 200 {
        errors.push("model.parts: 1 to 200 parts".to_string());
    }
    let mut ids_seen = BTreeSet::new();
    let mut stones_seen = BTreeSet::new();
    let mut photo_stone = false;
    let mut straps = 0;
    for (i, p) in parts.iter().enumerate() {
        let path = format!("model.parts[{i}]");
        let Some(po) = p.as_object() else {
            errors.push(format!("{path}: must be an object"));
            continue;
        };
        let ty = po.get("type").and_then(Value::as_str).unwrap_or("");
        if !cat.parts.contains(ty) {
            errors.push(format!(
                "{path}: unknown part type {ty:?}; available: {}",
                cat.parts.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        photo_stone |= cat.stone_parts.contains(ty) && uses_photo(p);
        if STRAPS.contains(&ty) {
            straps += 1;
            if !po.get("length").is_some_and(Value::is_number) {
                errors.push(format!(
                    "{path}: a strap needs \"length\" (worn length in mm, 350 to 900)"
                ));
            }
        }
        if let Some(id) = po.get("id") {
            match id.as_str() {
                Some(s) if !s.is_empty() && s.len() <= 40 && ids_seen.insert(s.to_string()) => {
                    if cat.stone_parts.contains(ty) {
                        stones_seen.insert(s.to_string());
                    }
                }
                _ => errors.push(format!("{path}.id: a unique short text")),
            }
        }
        if let Some(a) = po.get("around") {
            if !a.as_str().is_some_and(|s| stones_seen.contains(s)) {
                errors.push(format!(
                    "{path}.around: must name a stone part defined before it"
                ));
            }
        }
        for key in ["material", "gem"] {
            if let Some(m) = po.get(key) {
                check_material(m, &format!("{path}.{key}"), cat, stone_sources, &mut errors);
            }
        }
        check_numbers(p, &path, &mut errors);
    }
    // The chain a necklace layout would add by itself has no length: the craftsman could not cut it.
    if model.get("layout").and_then(Value::as_str) == Some("necklace") && straps == 0 {
        errors.push(
            "model.parts: a necklace needs a chain or cord part with a \"length\" (worn length in mm, 350 to 900)"
                .to_string(),
        );
    }
    // A simulated stone is never labelled as the user's own.
    if c.get("preservation").and_then(Value::as_str) == Some("strict") && !photo_stone {
        errors.push(
            "preservation: strict needs a stone part that uses a photo source ({\"photo\": \"S1\"}); with simulated stones use creative"
                .to_string(),
        );
    }
    errors
}

fn uses_photo(part: &Value) -> bool {
    part["material"]["photo"].is_string()
}

/// The label a concept gets when it gives none: strict when a stone part shows a photo source.
fn default_preservation(concept: &Value, cat: &Catalog) -> &'static str {
    let photo_stone = concept["model"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|p| cat.stone_parts.contains(p["type"].as_str().unwrap_or("")) && uses_photo(p));
    if photo_stone {
        "strict"
    } else {
        "creative"
    }
}

/// Most components a card lists.
const MAX_COMPONENTS: usize = 40;
const MAX_USE: usize = 200;

/// The catalogue a card's components are checked against: read only when the card names some, so
/// a damaged catalogue does not stop a card that uses none. The catalogue is beside the project.
fn stock_for(dir: &Path, concept: &Value) -> Result<stock::Index> {
    match (concept.get("components"), dir.parent()) {
        (Some(_), Some(root)) => stock::load(root),
        _ => Ok(stock::Index::default()),
    }
}

/// Checks a card's `components` against the catalogue: each names an item in use.
pub fn check_components(concept: &Value, items: &stock::Index) -> Vec<String> {
    let mut errors = Vec::new();
    let list = match concept.get("components") {
        None => return errors,
        Some(Value::Array(a)) if a.len() <= MAX_COMPONENTS => a,
        Some(_) => {
            return vec![format!(
                "components: a list of at most {MAX_COMPONENTS} catalogue items is required"
            )]
        }
    };
    for (i, entry) in list.iter().enumerate() {
        let at = format!("components[{i}]");
        let Some(o) = entry.as_object() else {
            errors.push(format!(
                "{at}: an object like {{ \"item\": \"K3\", \"quantity\": 2, \"use\": \"...\" }} is required"
            ));
            continue;
        };
        match o.get("item").and_then(Value::as_str) {
            Some(id) if stock::parse_item_id(id).is_some() => match items.find(id) {
                None => errors.push(format!("{at}: no catalogue item {id}")),
                Some(item) if item.retired => errors.push(format!(
                    "{at}: {id} is retired (no longer available); use another item or list the part under custom_work"
                )),
                Some(_) => {}
            },
            _ => errors.push(format!("{at}: item must be a catalogue id like K3")),
        }
        if let Some(q) = o.get("quantity") {
            if !q.as_u64().is_some_and(|n| (1..=99).contains(&n)) {
                errors.push(format!("{at}: quantity is a whole number from 1 to 99"));
            }
        }
        if let Some(u) = o.get("use") {
            if !u.as_str().is_some_and(|s| s.chars().count() <= MAX_USE) {
                errors.push(format!(
                    "{at}: use is a text of at most {MAX_USE} characters"
                ));
            }
        }
    }
    errors
}

/// The card with each component described as the catalogue describes it now (name, kind, material,
/// size): the stored concept does not change when the catalogue does. Only for a card that passed
/// `check_components`.
fn with_snapshot(concept: &Value, items: &stock::Index) -> Value {
    let mut v = concept.clone();
    let Some(list) = v.get_mut("components").and_then(Value::as_array_mut) else {
        return v;
    };
    for entry in list.iter_mut() {
        let Some(item) = entry["item"].as_str().and_then(|id| items.find(id)) else {
            continue;
        };
        let mut snap = json!({
            "item": item.id,
            "quantity": entry["quantity"].as_u64().unwrap_or(1),
            "name": item.name,
            "kind": item.kind,
            "material": item.material,
            "size_mm": item.size_mm,
        });
        if let Some(u) = entry["use"].as_str().filter(|u| !u.trim().is_empty()) {
            snap["use"] = json!(u.trim());
        }
        *entry = snap;
    }
    v
}

/// The concept as it is stored, without what `add` assigns: the defaults filled in, no id, round
/// or creation time.
fn stored_form(concept: &Value, cat: &Catalog) -> Value {
    let mut v = concept.clone();
    let label = default_preservation(concept, cat);
    if let Some(o) = v.as_object_mut() {
        for k in ["id", "round", "created"] {
            o.remove(k);
        }
        o.entry("preservation").or_insert(json!(label));
        o.entry("parents").or_insert(json!([]));
    }
    v
}

/// Two drafts with the same content key are the same design.
fn content_key(concept: &Value, cat: &Catalog) -> String {
    format!(
        "{:x}",
        Sha256::digest(stored_form(concept, cat).to_string().as_bytes())
    )
}

/// Concept numbers that have a file in the round's folder, listed in round.json or not.
fn numbers_on_disk(dir: &Path, round_n: u32) -> BTreeSet<u32> {
    std::fs::read_dir(ids::round_dir(dir, round_n).join("concepts"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            match ids::parse_concept_id(name.strip_suffix(".json")?) {
                Some((r, n)) if r == round_n => Some(n),
                _ => None,
            }
        })
        .collect()
}

fn known_concepts(dir: &Path) -> BTreeSet<String> {
    project::rounds(dir)
        .into_iter()
        .flat_map(|r| r.concepts)
        .collect()
}

fn stone_source_ids(dir: &Path) -> Result<BTreeSet<String>> {
    Ok(sources::load(dir)?
        .sources
        .into_iter()
        .filter(|s| s.stone.is_some())
        .map(|s| s.id)
        .collect())
}

/// Reads and validates one draft file against this project.
pub fn check_file(dir: &Path, f: &Path) -> Result<Value> {
    let v: Value = serde_json::from_str(&fsx::read_string(f)?)
        .map_err(|e| JdwError::new(format!("{}: invalid JSON: {e}", f.display())))?;
    let mut errs = validate(
        &v,
        &catalog()?,
        &stone_source_ids(dir)?,
        &known_concepts(dir),
    );
    match stock_for(dir, &v) {
        Ok(items) => errs.extend(check_components(&v, &items)),
        Err(e) => errs.push(format!("components: {}", e.message)),
    }
    if errs.is_empty() {
        Ok(v)
    } else {
        Err(JdwError::new(format!(
            "{}:\n    {}",
            f.display(),
            errs.join("\n    ")
        )))
    }
}

/// Validates every file first; writes nothing unless all are valid. Holds the project's lock from
/// reading the round to listing the new concepts in it.
pub fn add(dir: &Path, round_n: u32, files: &[PathBuf]) -> Result<Vec<String>> {
    let _lock = lock::project(dir)?;
    add_with(dir, round_n, files, &|path, v| {
        let mut text = serde_json::to_string_pretty(v)?;
        text.push('\n');
        fsx::write_new(path, text.as_bytes())
    })
}

type Writer<'a> = &'a dyn Fn(&Path, &Value) -> Result<bool>;

fn add_with(dir: &Path, round_n: u32, files: &[PathBuf], write: Writer) -> Result<Vec<String>> {
    let mut round = project::load_round(dir, round_n)?;
    let cat = catalog()?;
    let stones = stone_source_ids(dir)?;
    let known = known_concepts(dir);
    let on_disk = numbers_on_disk(dir, round_n);
    // Content of the concepts already in the round, to refuse the same design twice.
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for n in &on_disk {
        let id = ids::concept_id(round_n, *n);
        if let Ok(c) = load(dir, &id) {
            seen.insert(content_key(&c, &cat), id);
        }
    }
    let mut parsed = Vec::new();
    let mut problems = Vec::new();
    for f in files {
        let text = fsx::read_string(f)?;
        match serde_json::from_str::<Value>(&text) {
            Ok(v) => {
                let mut errs = validate(&v, &cat, &stones, &known);
                let items = stock_for(dir, &v).unwrap_or_else(|e| {
                    errs.push(format!("components: {}", e.message));
                    stock::Index::default()
                });
                errs.extend(check_components(&v, &items));
                // From here the card carries its components as the catalogue describes them now.
                let v = with_snapshot(&v, &items);
                if errs.is_empty() {
                    match checked(dir, &v) {
                        Ok(list) => errs.extend(list),
                        Err(e) => errs.push(e),
                    }
                }
                if errs.is_empty() {
                    let key = content_key(&v, &cat);
                    match seen.get(&key) {
                        Some(same) => errs.push(format!(
                            "identical to {same}; a design is added once (change it, or refine {same} into a new concept)"
                        )),
                        None => {
                            seen.insert(key, f.display().to_string());
                        }
                    }
                }
                if errs.is_empty() {
                    parsed.push((f, v));
                } else {
                    problems.push(format!("{}:\n    {}", f.display(), errs.join("\n    ")));
                }
            }
            Err(e) => problems.push(format!("{}: invalid JSON: {e}", f.display())),
        }
    }
    if !problems.is_empty() {
        return Err(JdwError::new(format!(
            "no concept was added; fix these first:\n  {}",
            problems.join("\n  ")
        )));
    }
    // After the highest id the round lists or has on disk: a file left unlisted keeps its id.
    let first = round
        .concepts
        .iter()
        .filter_map(|c| ids::parse_concept_id(c).map(|(_, n)| n))
        .chain(on_disk)
        .max()
        .unwrap_or(0)
        + 1;
    if first as usize + parsed.len() > 1000 {
        return fail("no concept was added: a round holds at most 999 concepts");
    }
    // Every concept file first, then the round once, then the history.
    let mut added: Vec<(String, Value)> = Vec::new();
    let mut failure = None;
    for (i, (f, v)) in parsed.iter().enumerate() {
        let id = ids::concept_id(round_n, first + i as u32);
        let mut v = stored_form(v, &cat);
        if let Some(o) = v.as_object_mut() {
            o.insert("id".into(), json!(id));
            o.insert("round".into(), json!(round_n));
            o.insert("created".into(), json!(clock::now()));
        }
        let written = ids::concept_path(dir, &id)
            .ok_or_else(|| JdwError::new(format!("bad concept id {id}")))
            .and_then(|path| write(&path, &v))
            .and_then(|new| {
                if new {
                    Ok(())
                } else {
                    fail(format!(
                        "{id} already exists; concepts are never overwritten"
                    ))
                }
            });
        match written {
            Ok(()) => added.push((id, v)),
            Err(e) => {
                let rest: Vec<String> = parsed[i..]
                    .iter()
                    .map(|(f, _)| f.display().to_string())
                    .collect();
                failure = Some(format!(
                    "not added: {} ({}: {})",
                    rest.join(", "),
                    f.display(),
                    e.message
                ));
                break;
            }
        }
    }
    let ids_added: Vec<String> = added.iter().map(|(id, _)| id.clone()).collect();
    if !added.is_empty() {
        round.concepts.extend(ids_added.iter().cloned());
        if let Err(e) = project::save_round(dir, &round) {
            return Err(JdwError::new(format!(
                "the concept files {} were written but round {round_n} could not be updated ({}); they are not listed in the round and their ids will not be used again{}",
                ids_added.join(", "),
                e.message,
                failure.map(|f| format!("; {f}")).unwrap_or_default()
            )));
        }
        for (id, v) in &added {
            let logged = project::log(
                dir,
                "concept-added",
                json!({ "concept": id, "round": round_n, "parents": v["parents"] }),
            );
            if let Err(e) = logged {
                failure.get_or_insert(format!("the history could not be written: {}", e.message));
            }
        }
    }
    match failure {
        None => Ok(ids_added),
        Some(f) if ids_added.is_empty() => Err(JdwError::new(format!("no concept was added; {f}"))),
        Some(f) => Err(JdwError::new(format!(
            "added {} to round {round_n}; {f}",
            ids_added.join(", ")
        ))),
    }
}

pub fn load(dir: &Path, id: &str) -> Result<Value> {
    let path = ids::concept_path(dir, id).ok_or_else(|| {
        JdwError::new(format!("invalid concept id {id:?}")).hint("ids look like R1-02")
    })?;
    if !path.is_file() {
        return fail(format!("no concept {id} in this project"));
    }
    fsx::read_json(&path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    fn good() -> Value {
        json!({
            "name": "Lotus", "category": "pendant", "style": "modern", "rationale": "why",
            "complexity": "low", "materials": ["18K gold"],
            "model": { "layout": "pendant", "parts": [
                { "id": "s", "type": "cabochon", "length": 20, "material": "jade-icy" },
                { "type": "bezel", "around": "s" }
            ]}
        })
    }

    #[test]
    fn a_new_strap_states_its_length_and_cord_colours_come_from_the_catalogue() {
        let cat = catalog().unwrap();
        let none = BTreeSet::new();
        let necklace = |strap: Value| {
            let mut v = good();
            v["model"] = json!({ "layout": "necklace", "parts": [
                { "id": "d", "type": "donut", "outer": 25, "inner": 6, "material": "jade-icy" }, strap
            ]});
            v
        };
        let errs = validate(
            &necklace(json!({ "type": "chain-through" })),
            &cat,
            &none,
            &none,
        );
        assert_eq!(
            errs,
            ["model.parts[1]: a strap needs \"length\" (worn length in mm, 350 to 900)"]
        );
        for strap in ["cord", "cord-loop", "chain", "chain-through"] {
            let ok = necklace(json!({ "type": strap, "length": 600 }));
            assert_eq!(validate(&ok, &cat, &none, &none), Vec::<String>::new());
            let long = necklace(json!({ "type": strap, "length": 1200 }));
            assert_eq!(
                validate(&long, &cat, &none, &none),
                ["model.parts[1].length: a worn length is 350 to 900 mm"]
            );
            let text = necklace(json!({ "type": strap, "length": "600" }));
            assert_eq!(validate(&text, &cat, &none, &none).len(), 1, "{strap}");
        }
        // The chain the layout would add has no length either.
        let mut bare = good();
        bare["model"]["layout"] = json!("necklace");
        let errs = validate(&bare, &cat, &none, &none);
        assert!(errs.len() == 1 && errs[0].contains("a necklace needs a chain or cord part"));
        // A pendant without a strap is a pendant.
        assert!(validate(&good(), &cat, &none, &none).is_empty());

        let thread = |m: &str| {
            let mut v = good();
            v["model"] = json!({ "layout": "bracelet", "parts": [
                { "id": "d", "type": "donut", "outer": 14, "inner": 4 },
                { "type": "bracelet-thread", "material": m }
            ]});
            validate(&v, &cat, &none, &none)
        };
        assert!(thread("cord-navy").is_empty());
        assert!(thread("steel-316l").is_empty());
        assert!(thread("cord-lime").iter().any(|e| e.contains("cord-lime")));
    }

    #[test]
    fn a_concept_stored_before_straps_had_lengths_still_loads() {
        let root = temp_root("concept-old-strap");
        let (dir, _) = project::create(&root, "Old", "en", None).unwrap();
        let mut old = good();
        old["model"]["layout"] = json!("necklace");
        let path = ids::concept_path(&dir, "R1-01").unwrap();
        fsx::create_dir(path.parent().unwrap()).unwrap();
        fsx::write_json(&path, &old).unwrap();
        assert_eq!(load(&dir, "R1-01").unwrap(), old);
    }

    #[test]
    fn validation() {
        let cat = catalog().unwrap();
        let none = BTreeSet::new();
        assert!(validate(&good(), &cat, &none, &none).is_empty());
        let mut bad = good();
        bad["model"]["parts"][1]["type"] = json!("dragon");
        assert!(validate(&bad, &cat, &none, &none)
            .iter()
            .any(|e| e.contains("dragon")));
        let mut bad = good();
        bad["model"]["parts"][1]["around"] = json!("nope");
        assert!(validate(&bad, &cat, &none, &none)
            .iter()
            .any(|e| e.contains("around")));
        let mut bad = good();
        bad["name"] = json!("");
        assert!(validate(&bad, &cat, &none, &none)
            .iter()
            .any(|e| e.contains("name")));
        let mut bad = good();
        bad["model"]["parts"][0]["material"] = json!({ "photo": "S1" });
        assert!(validate(&bad, &cat, &none, &none)
            .iter()
            .any(|e| e.contains("photo")));
        let stones: BTreeSet<String> = ["S1".to_string()].into();
        assert!(validate(&bad, &cat, &stones, &none).is_empty());
        let mut bad = good();
        bad["model"]["parts"][0]["length"] = json!(1e9);
        assert!(!validate(&bad, &cat, &none, &none).is_empty());
        let mut bad = good();
        bad["parents"] = json!(["R1-09"]);
        assert!(validate(&bad, &cat, &none, &none)
            .iter()
            .any(|e| e.contains("R1-09")));
    }

    /// A valid draft that differs from `good()` by its name, previewed without problems.
    fn draft(root: &Path, dir: &Path, name: &str) -> PathBuf {
        let mut v = good();
        v["name"] = json!(name);
        record_check(dir, &v, &[], &[]).unwrap();
        let f = root.join(format!("{name}.json"));
        std::fs::write(&f, v.to_string()).unwrap();
        f
    }

    fn project_with_round(name: &str) -> (PathBuf, PathBuf) {
        let root = temp_root(name);
        let (dir, _) = project::create(&root, "C", "en", None).unwrap();
        project::new_round(&dir, "", None).unwrap();
        (root, dir)
    }

    /// A previewed draft named `name` with the given `components` and `custom_work`.
    fn draft_with(
        root: &Path,
        dir: &Path,
        name: &str,
        components: Value,
        custom: Value,
    ) -> PathBuf {
        let mut v = good();
        v["name"] = json!(name);
        v["components"] = components;
        v["custom_work"] = custom;
        record_check(dir, &v, &[], &[]).unwrap();
        let f = root.join(format!("{name}.json"));
        std::fs::write(&f, v.to_string()).unwrap();
        f
    }

    #[test]
    fn components_must_be_catalogue_items_in_use() {
        let (root, dir) = project_with_round("concept-components");
        stock::add(&root, &stock::tests::bead("Silver round spacer")).unwrap();
        stock::add(&root, &stock::tests::bead("Old bead")).unwrap();
        let retire = stock::Change {
            retire: true,
            ..stock::Change::default()
        };
        stock::set(&root, "K2", &retire).unwrap();
        let cases = [
            (
                json!([{ "item": "K9" }]),
                "components[0]: no catalogue item K9",
            ),
            (
                json!([{ "item": "K1" }, { "item": "K2" }]),
                "components[1]: K2 is retired",
            ),
            (
                json!([{ "item": "../K1" }]),
                "components[0]: item must be a catalogue id like K3",
            ),
            (
                json!([{ "quantity": 2 }]),
                "components[0]: item must be a catalogue id like K3",
            ),
            (
                json!([{ "item": "K1", "quantity": 0 }]),
                "components[0]: quantity is a whole number from 1 to 99",
            ),
            (
                json!([{ "item": "K1", "quantity": 1.5 }]),
                "components[0]: quantity",
            ),
            (
                json!([{ "item": "K1", "use": "x".repeat(201) }]),
                "components[0]: use is a text",
            ),
            (json!(["K1"]), "components[0]: an object like"),
            (json!({ "item": "K1" }), "components: a list of at most 40"),
            (
                json!(vec![json!({ "item": "K1" }); 41]),
                "components: a list of at most 40",
            ),
        ];
        for (i, (components, message)) in cases.iter().enumerate() {
            let f = draft_with(
                &root,
                &dir,
                &format!("Bad {i}"),
                components.clone(),
                json!([]),
            );
            for e in [
                add(&dir, 1, std::slice::from_ref(&f)).unwrap_err(),
                check_file(&dir, &f).unwrap_err(),
            ] {
                assert!(e.message.contains(message), "{message}: {}", e.message);
            }
        }
        let f = draft_with(&root, &dir, "Custom", json!([]), json!("a bezel"));
        let e = add(&dir, 1, &[f]).unwrap_err();
        assert!(
            e.message.contains("custom_work: a list of texts"),
            "{}",
            e.message
        );
        assert!(
            project::load_round(&dir, 1).unwrap().concepts.is_empty(),
            "nothing was added"
        );
    }

    #[test]
    fn a_concept_keeps_its_components_as_they_were_when_it_was_added() {
        let (root, dir) = project_with_round("concept-snapshot");
        stock::add(&root, &stock::tests::bead("Silver round spacer")).unwrap();
        let components = json!([{ "item": "K1", "quantity": 2, "use": " either side of the stone " }, { "item": "K1" }]);
        let f = draft_with(
            &root,
            &dir,
            "Beaded",
            components,
            json!(["silver bezel 20 x 15 mm"]),
        );
        assert!(check_file(&dir, &f).is_ok());
        assert_eq!(
            add(&dir, 1, std::slice::from_ref(&f)).unwrap(),
            vec!["R1-01"]
        );
        let stored = load(&dir, "R1-01").unwrap();
        assert_eq!(
            stored["components"],
            json!([
                { "item": "K1", "quantity": 2, "use": "either side of the stone", "name": "Silver round spacer",
                  "kind": "bead", "material": "silver 925", "size_mm": [4.0, 4.0, 4.0] },
                { "item": "K1", "quantity": 1, "name": "Silver round spacer",
                  "kind": "bead", "material": "silver 925", "size_mm": [4.0, 4.0, 4.0] }
            ])
        );
        assert_eq!(stored["custom_work"], json!(["silver bezel 20 x 15 mm"]));
        // The same draft again is the same design.
        let e = add(&dir, 1, std::slice::from_ref(&f)).unwrap_err();
        assert!(e.message.contains("identical to R1-01"), "{}", e.message);
        // The catalogue changes; the stored concept does not.
        let path = ids::concept_path(&dir, "R1-01").unwrap();
        let before = fsx::read(&path).unwrap();
        let hash = project::concept_hash(&dir, "R1-01").unwrap();
        let rename = stock::Change {
            name: Some("Renamed"),
            ..stock::Change::default()
        };
        stock::set(&root, "K1", &rename).unwrap();
        let retire = stock::Change {
            retire: true,
            ..stock::Change::default()
        };
        stock::set(&root, "K1", &retire).unwrap();
        assert_eq!(fsx::read(&path).unwrap(), before);
        assert_eq!(project::concept_hash(&dir, "R1-01").unwrap(), hash);
    }

    #[test]
    fn a_card_without_components_does_not_read_the_catalogue() {
        let (root, dir) = project_with_round("concept-no-components");
        fsx::write_atomic(&root.join("catalog").join("index.json"), b"{ damaged").unwrap();
        let plain = draft(&root, &dir, "Plain");
        assert_eq!(add(&dir, 1, &[plain]).unwrap(), vec!["R1-01"]);
        let stored = load(&dir, "R1-01").unwrap();
        assert!(stored.get("components").is_none() && stored.get("custom_work").is_none());
        let f = draft_with(&root, &dir, "Uses", json!([{ "item": "K1" }]), json!([]));
        let e = add(&dir, 1, &[f]).unwrap_err();
        assert!(
            e.message.contains("components:") && e.message.contains("index.json"),
            "{}",
            e.message
        );
    }

    #[test]
    fn add_is_all_or_nothing_and_never_overwrites() {
        let (root, dir) = project_with_round("concepts");
        let ok = root.join("a.json");
        std::fs::write(&ok, good().to_string()).unwrap();
        let mut b = good();
        b["complexity"] = json!("extreme");
        let bad = root.join("b.json");
        std::fs::write(&bad, b.to_string()).unwrap();
        // Never previewed: refused.
        let err = add(&dir, 1, std::slice::from_ref(&ok)).unwrap_err();
        assert!(err.message.contains("not previewed"), "{}", err.message);
        record_check(&dir, &good(), &[], &[]).unwrap();
        assert!(add(&dir, 1, &[ok.clone(), bad]).is_err());
        assert!(project::load_round(&dir, 1).unwrap().concepts.is_empty());
        let other = draft(&root, &dir, "Other");
        let added = add(&dir, 1, &[ok.clone(), other]).unwrap();
        assert_eq!(added, vec!["R1-01", "R1-02"]);
        let third = draft(&root, &dir, "Third");
        assert_eq!(add(&dir, 1, &[third]).unwrap(), vec!["R1-03"]);
        assert_eq!(load(&dir, "R1-02").unwrap()["id"], "R1-02");
        assert!(load(&dir, "../x").is_err());
    }

    #[test]
    fn add_refuses_a_duplicate() {
        let (root, dir) = project_with_round("concepts-dup");
        let a = draft(&root, &dir, "A");
        // Twice in one command.
        let err = add(&dir, 1, &[a.clone(), a.clone()]).unwrap_err();
        assert!(err.message.contains("identical to"), "{}", err.message);
        assert!(project::load_round(&dir, 1).unwrap().concepts.is_empty());
        assert_eq!(
            add(&dir, 1, std::slice::from_ref(&a)).unwrap(),
            vec!["R1-01"]
        );
        // Again later, also with the stored defaults spelled out and another key order.
        let err = add(&dir, 1, std::slice::from_ref(&a)).unwrap_err();
        assert!(
            err.message.contains("identical to R1-01"),
            "{}",
            err.message
        );
        let mut spelled = load(&dir, "R1-01").unwrap();
        spelled["id"] = json!("draft");
        let f = root.join("spelled.json");
        std::fs::write(&f, serde_json::to_string_pretty(&spelled).unwrap()).unwrap();
        let err = add(&dir, 1, &[f]).unwrap_err();
        assert!(
            err.message.contains("identical to R1-01"),
            "{}",
            err.message
        );
        assert_eq!(
            project::load_round(&dir, 1).unwrap().concepts,
            vec!["R1-01"]
        );
        // The same design in another round is allowed (a round may repeat an earlier idea).
        project::new_round(&dir, "", None).unwrap();
        assert_eq!(add(&dir, 2, &[a]).unwrap(), vec!["R2-01"]);
    }

    #[test]
    fn add_numbers_after_files_not_listed_in_the_round() {
        let (root, dir) = project_with_round("concepts-orphan");
        let a = draft(&root, &dir, "A");
        assert_eq!(add(&dir, 1, &[a]).unwrap(), vec!["R1-01"]);
        // A file left by a command that stopped before it listed the concept.
        let orphan = ids::concept_path(&dir, "R1-03").unwrap();
        std::fs::write(&orphan, b"{\"left\": true}").unwrap();
        let b = draft(&root, &dir, "B");
        assert_eq!(add(&dir, 1, &[b]).unwrap(), vec!["R1-04"]);
        assert_eq!(std::fs::read(&orphan).unwrap(), b"{\"left\": true}");
        assert_eq!(
            project::load_round(&dir, 1).unwrap().concepts,
            vec!["R1-01", "R1-04"]
        );
    }

    #[test]
    fn a_failure_part_way_says_what_was_added() {
        let (root, dir) = project_with_round("concepts-partial");
        let files = [
            draft(&root, &dir, "A"),
            draft(&root, &dir, "B"),
            draft(&root, &dir, "C"),
        ];
        let err = add_with(&dir, 1, &files, &|path, v| {
            if path.ends_with("R1-02.json") {
                return fail("disk full");
            }
            fsx::write_json(path, v).map(|()| true)
        })
        .unwrap_err();
        let m = &err.message;
        assert!(m.starts_with("added R1-01 to round 1; not added: "), "{m}");
        assert!(
            m.contains("B.json") && m.contains("C.json") && m.contains("disk full"),
            "{m}"
        );
        assert!(!m.contains("A.json"), "{m}");
        assert_eq!(
            project::load_round(&dir, 1).unwrap().concepts,
            vec!["R1-01"]
        );
        assert!(!ids::concept_path(&dir, "R1-03").unwrap().exists());
        let events = project::events(&dir).0;
        let n = events
            .iter()
            .filter(|e| e["kind"] == "concept-added")
            .count();
        assert_eq!(n, 1);
        // Nothing written at all: said so.
        let err = add_with(&dir, 1, &files[1..], &|_, _| fail("disk full")).unwrap_err();
        assert!(
            err.message.starts_with("no concept was added; "),
            "{}",
            err.message
        );
    }

    #[test]
    fn parallel_adds_get_their_own_ids() {
        let (root, dir) = project_with_round("concepts-parallel");
        let files: Vec<PathBuf> = (0..6)
            .map(|i| draft(&root, &dir, &format!("P{i}")))
            .collect();
        let mut got: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = files
                .iter()
                .map(|f| {
                    let dir = &dir;
                    s.spawn(move || add(dir, 1, std::slice::from_ref(f)).unwrap())
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        got.sort();
        let want: Vec<String> = (1..=6).map(|n| ids::concept_id(1, n)).collect();
        assert_eq!(got, want);
        let mut listed = project::load_round(&dir, 1).unwrap().concepts;
        listed.sort();
        assert_eq!(listed, want);
    }

    #[test]
    fn add_refuses_spec_errors_from_the_preview() {
        let (root, dir) = project_with_round("concepts-spec");
        let f = root.join("a.json");
        std::fs::write(&f, good().to_string()).unwrap();
        let spec = ["part 2 (chain): link must be from 1 to 12 mm, got 99".to_string()];
        record_check(&dir, &good(), &[], &spec).unwrap();
        let err = add(&dir, 1, std::slice::from_ref(&f)).unwrap_err();
        assert!(
            err.message.contains("spec error: part 2 (chain)"),
            "{}",
            err.message
        );
        assert!(project::load_round(&dir, 1).unwrap().concepts.is_empty());
        // A later clean preview of the same model replaces the record.
        record_check(&dir, &good(), &[], &[]).unwrap();
        assert_eq!(add(&dir, 1, &[f]).unwrap(), vec!["R1-01"]);
    }

    #[test]
    fn old_and_foreign_check_records_do_not_count() {
        let (root, dir) = project_with_round("concepts-oldchecks");
        let f = root.join("a.json");
        std::fs::write(&f, good().to_string()).unwrap();
        let path = dir.join(CHECKS_FILE);
        let not_previewed = |what: &str| {
            let err = add(&dir, 1, std::slice::from_ref(&f)).unwrap_err();
            assert!(
                err.message.contains("not previewed"),
                "{what}: {}",
                err.message
            );
        };
        // 0.2.0 shape: a bare list of construction problems, no spec errors.
        fsx::write_json(&path, &json!({ model_key(&good()): [] })).unwrap();
        not_previewed("old shape");
        // A pass recorded by another renderer.
        let other = key_for("0.1.0-other", &good());
        assert_ne!(other, model_key(&good()));
        fsx::write_json(
            &path,
            &json!({ other: { "seq": 1, "construction": [], "spec_errors": [] } }),
        )
        .unwrap();
        not_previewed("other renderer");
        // The page failed before the construction check: an earlier pass is forgotten.
        record_check(&dir, &good(), &[], &[]).unwrap();
        forget_check(&dir, &good()).unwrap();
        not_previewed("forgotten");
        // A damaged file is not a pass either.
        std::fs::write(&path, b"{ broken").unwrap();
        not_previewed("damaged");
    }

    #[test]
    fn checks_are_evicted_oldest_first_never_the_new_one() {
        let dir = temp_root("concepts-evict");
        let model = |i: usize| json!({ "model": { "layout": "pendant", "n": i } });
        // A full file, oldest first.
        let full: Map<String, Value> = (0..CHECKS_KEPT)
            .map(|i| {
                let rec = json!({ "seq": i + 1, "construction": [], "spec_errors": [] });
                (model_key(&model(i)), rec)
            })
            .collect();
        fsx::write_json(&dir.join(CHECKS_FILE), &Value::Object(full)).unwrap();
        for i in CHECKS_KEPT..CHECKS_KEPT + 20 {
            record_check(&dir, &model(i), &[], &[]).unwrap();
            // The check just written is always there, whatever its key sorts as.
            assert!(checked(&dir, &model(i)).is_ok(), "{i}");
        }
        assert_eq!(read_checks(&dir).len(), CHECKS_KEPT);
        for i in 0..20 {
            assert!(checked(&dir, &model(i)).is_err(), "{i} is among the oldest");
        }
        assert!(checked(&dir, &model(20)).is_ok());
        // Old-shape records are dropped before any dated one.
        let mut all = read_checks(&dir);
        all.insert("0000-old".into(), json!([]));
        evict(&mut all, CHECKS_KEPT);
        assert!(!all.contains_key("0000-old"));
        assert!(checked(&dir, &model(20)).is_ok());
    }

    #[test]
    fn the_renderer_stamp_names_version_and_content() {
        let stamp = renderer_stamp();
        assert!(stamp.starts_with(concat!(env!("CARGO_PKG_VERSION"), "-")));
        assert_eq!(stamp.len(), env!("CARGO_PKG_VERSION").len() + 1 + 64);
    }

    #[test]
    fn preservation_follows_the_stone() {
        let cat = catalog().unwrap();
        let none = BTreeSet::new();
        let stones: BTreeSet<String> = ["S1".to_string()].into();
        let mut photo = good();
        photo["model"]["parts"][0]["material"] = json!({ "photo": "S1" });
        // No label: derived from the stones.
        assert_eq!(stored_form(&photo, &cat)["preservation"], "strict");
        assert_eq!(stored_form(&good(), &cat)["preservation"], "creative");
        // strict without a photo stone is refused; a photo on a part that is not a stone is not one.
        let mut wrong = good();
        wrong["preservation"] = json!("strict");
        let errs = validate(&wrong, &cat, &none, &none);
        assert!(
            errs.iter().any(|e| e.contains("strict needs a stone part")),
            "{errs:?}"
        );
        wrong["model"]["parts"][1]["material"] = json!({ "photo": "S1" });
        let errs = validate(&wrong, &cat, &stones, &none);
        assert!(
            errs.iter().any(|e| e.contains("strict needs a stone part")),
            "{errs:?}"
        );
        // strict with a photo stone, and an explicit creative with one, are both accepted and kept.
        photo["preservation"] = json!("strict");
        assert!(validate(&photo, &cat, &stones, &none).is_empty());
        photo["preservation"] = json!("creative");
        assert!(validate(&photo, &cat, &stones, &none).is_empty());
        assert_eq!(stored_form(&photo, &cat)["preservation"], "creative");
    }

    #[test]
    fn add_refuses_construction_problems() {
        let (root, dir) = project_with_round("construction");
        let mut floating = good();
        floating["model"]["parts"][1] = json!({ "type": "granules", "around": "s", "offset": 1.2 });
        let f = root.join("f.json");
        std::fs::write(&f, floating.to_string()).unwrap();
        record_check(
            &dir,
            &floating,
            &["part 2 (granules): does not touch the piece (0.75 mm from the piece)".into()],
            &[],
        )
        .unwrap();
        let err = add(&dir, 1, &[f]).unwrap_err();
        assert!(err.message.contains("0.75 mm"), "{}", err.message);
        assert!(project::load_round(&dir, 1).unwrap().concepts.is_empty());
    }
}

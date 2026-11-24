//! Concepts: card fields plus a model (layout and parts). Added only as new files with new ids;
//! nothing edits or deletes a concept. Part semantics belong to the renderer; this checks the
//! envelope: fields, layout, known part types, ids, stone references, numbers and materials.

use crate::assets;
use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::ids;
use crate::project;
use crate::sources;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;

/// File in which `jdw preview` records the construction check of each draft model it rendered.
pub const CHECKS_FILE: &str = "drafts/previews/checks.json";

/// Content key of a draft's model: the construction check depends on the model only.
pub fn model_key(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v["model"].to_string().as_bytes()))
}

/// Records the construction problems the renderer found for a draft model.
pub fn record_check(dir: &Path, v: &Value, problems: &[String]) -> Result<()> {
    let path = dir.join(CHECKS_FILE);
    let mut all: Map<String, Value> = if path.is_file() {
        fsx::read_json(&path).unwrap_or_default()
    } else {
        Map::new()
    };
    all.insert(model_key(v), json!(problems));
    // Keep the file small: the newest 500 checks are plenty for a session.
    while all.len() > 500 {
        let Some(k) = all.keys().next().cloned() else {
            break;
        };
        all.remove(&k);
    }
    fsx::write_json(&path, &Value::Object(all))
}

/// The construction problems recorded for this model, or an error when it was never previewed.
fn construction_of(dir: &Path, v: &Value) -> std::result::Result<Vec<String>, String> {
    let path = dir.join(CHECKS_FILE);
    let all: Map<String, Value> = if path.is_file() {
        fsx::read_json(&path).unwrap_or_default()
    } else {
        Map::new()
    };
    match all.get(&model_key(v)).and_then(Value::as_array) {
        Some(list) => Ok(list
            .iter()
            .filter_map(|e| e.as_str().map(str::to_string))
            .collect()),
        None => Err(
            "not previewed: run `jdw preview` on it first (the construction check runs there)"
                .into(),
        ),
    }
}

pub struct Catalog {
    layouts: Vec<String>,
    parts: BTreeSet<String>,
    stone_parts: BTreeSet<String>,
    metals: Vec<String>,
    stones: Vec<String>,
}

const CORD_COLOURS: [&str; 6] = ["red", "black", "brown", "gold", "green", "white"];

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
        Value::Object(o) => o
            .iter()
            .for_each(|(k, x)| check_numbers(x, &format!("{path}.{k}"), errors)),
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
                .is_some_and(|c| CORD_COLOURS.contains(&c));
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
    errors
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
    let errs = validate(
        &v,
        &catalog()?,
        &stone_source_ids(dir)?,
        &known_concepts(dir),
    );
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

/// Validates every file first; writes nothing unless all are valid.
pub fn add(dir: &Path, round_n: u32, files: &[std::path::PathBuf]) -> Result<Vec<String>> {
    let mut round = project::load_round(dir, round_n)?;
    let cat = catalog()?;
    let stones = stone_source_ids(dir)?;
    let known = known_concepts(dir);
    let mut parsed = Vec::new();
    let mut problems = Vec::new();
    for f in files {
        let text = fsx::read_string(f)?;
        match serde_json::from_str::<Value>(&text) {
            Ok(v) => {
                let mut errs = validate(&v, &cat, &stones, &known);
                if errs.is_empty() {
                    match construction_of(dir, &v) {
                        Ok(list) => {
                            errs.extend(list.into_iter().map(|e| format!("construction: {e}")))
                        }
                        Err(e) => errs.push(e),
                    }
                }
                if errs.is_empty() {
                    parsed.push(v);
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
    let mut added = Vec::new();
    let mut next = round
        .concepts
        .iter()
        .filter_map(|c| ids::parse_concept_id(c).map(|(_, n)| n))
        .max()
        .unwrap_or(0);
    for mut v in parsed {
        next += 1;
        if next > 999 {
            return fail("a round holds at most 999 concepts");
        }
        let id = ids::concept_id(round_n, next);
        if let Some(o) = v.as_object_mut() {
            o.insert("id".into(), json!(id));
            o.insert("round".into(), json!(round_n));
            o.insert("created".into(), json!(clock::now()));
            o.entry("preservation").or_insert(json!("creative"));
            o.entry("parents").or_insert(json!([]));
        }
        let path = ids::concept_path(dir, &id)
            .ok_or_else(|| JdwError::new(format!("bad concept id {id}")))?;
        if path.exists() {
            return fail(format!(
                "{id} already exists; concepts are never overwritten"
            ));
        }
        fsx::write_json(&path, &v)?;
        round.concepts.push(id.clone());
        project::save_round(dir, &round)?;
        project::log(
            dir,
            "concept-added",
            json!({ "concept": id, "round": round_n, "parents": v["parents"] }),
        )?;
        added.push(id);
    }
    Ok(added)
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

    #[test]
    fn add_is_all_or_nothing_and_never_overwrites() {
        let root = temp_root("concepts");
        let (dir, _) = project::create(&root, "C", "en", None).unwrap();
        project::new_round(&dir, "", None).unwrap();
        let ok = root.join("a.json");
        std::fs::write(&ok, good().to_string()).unwrap();
        let mut b = good();
        b["complexity"] = json!("extreme");
        let bad = root.join("b.json");
        std::fs::write(&bad, b.to_string()).unwrap();
        // Never previewed: refused.
        let err = add(&dir, 1, std::slice::from_ref(&ok)).unwrap_err();
        assert!(err.message.contains("not previewed"), "{}", err.message);
        record_check(&dir, &good(), &[]).unwrap();
        assert!(add(&dir, 1, &[ok.clone(), bad]).is_err());
        assert!(project::load_round(&dir, 1).unwrap().concepts.is_empty());
        let added = add(&dir, 1, &[ok.clone(), ok.clone()]).unwrap();
        assert_eq!(added, vec!["R1-01", "R1-02"]);
        assert_eq!(add(&dir, 1, &[ok]).unwrap(), vec!["R1-03"]);
        assert_eq!(load(&dir, "R1-02").unwrap()["id"], "R1-02");
        assert!(load(&dir, "../x").is_err());
    }

    #[test]
    fn add_refuses_construction_problems() {
        let root = temp_root("construction");
        let (dir, _) = project::create(&root, "C", "en", None).unwrap();
        project::new_round(&dir, "", None).unwrap();
        let mut floating = good();
        floating["model"]["parts"][1] = json!({ "type": "granules", "around": "s", "offset": 1.2 });
        let f = root.join("f.json");
        std::fs::write(&f, floating.to_string()).unwrap();
        record_check(
            &dir,
            &floating,
            &["part 2 (granules): does not touch the piece (0.75 mm from the piece)".into()],
        )
        .unwrap();
        let err = add(&dir, 1, &[f]).unwrap_err();
        assert!(err.message.contains("0.75 mm"), "{}", err.message);
        assert!(project::load_round(&dir, 1).unwrap().concepts.is_empty());
    }
}

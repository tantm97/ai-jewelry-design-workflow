//! Ids and the paths built from them. No path is built from an id that did not pass its pattern.

use crate::error::{JdwError, Result};
use std::path::{Path, PathBuf};

/// Project ids: ^[a-z0-9][a-z0-9-]{0,47}$
pub fn valid_project_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 48
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

pub fn check_project_id(id: &str) -> Result<()> {
    if valid_project_id(id) {
        Ok(())
    } else {
        Err(JdwError::new(format!("invalid project id {id:?}")).hint(
            "a project id is 1 to 48 characters: lower-case letters, digits and '-', starting with a letter or digit",
        ))
    }
}

/// The base letters of an accented Latin letter (Vietnamese and western European), lower case.
fn base_letter(c: char) -> Option<&'static str> {
    const TABLE: [(&str, &str); 15] = [
        ("a", "àáảãạăằắẳẵặâầấẩẫậäåā"),
        ("c", "çćč"),
        ("d", "đð"),
        ("e", "èéẻẽẹêềếểễệëēę"),
        ("i", "ìíỉĩịîïī"),
        ("l", "ł"),
        ("n", "ñńň"),
        ("o", "òóỏõọôồốổỗộơờớởỡợöøō"),
        ("s", "śš"),
        ("u", "ùúủũụưừứửữựûüūů"),
        ("y", "ỳýỷỹỵÿ"),
        ("z", "źžż"),
        ("ae", "æ"),
        ("oe", "œ"),
        ("ss", "ß"),
    ];
    let lower = c.to_lowercase().next()?;
    TABLE
        .iter()
        .find(|(_, set)| set.contains(lower))
        .map(|(base, _)| *base)
}

/// A readable id from a title: "Lotus Pendant (v2)" -> "lotus-pendant-v2", "Ngọc bích" -> "ngoc-bich".
pub fn slugify(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if ('\u{300}'..='\u{36f}').contains(&c) {
            // An accent typed as its own character, after its letter.
            continue;
        }
        if let Some(base) = base_letter(c) {
            out.push_str(base);
        } else if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let mut s: String = out.trim_matches('-').chars().take(48).collect();
    while s.ends_with('-') {
        s.pop();
    }
    if s.is_empty() {
        "project".to_string()
    } else {
        s
    }
}

/// Concept ids: R<round>-<nn>, e.g. R2-05.
pub fn parse_concept_id(id: &str) -> Option<(u32, u32)> {
    let rest = id.strip_prefix('R')?;
    let (r, n) = rest.split_once('-')?;
    if r.is_empty() || n.len() < 2 || r.len() > 4 || n.len() > 3 {
        return None;
    }
    if !r.bytes().all(|c| c.is_ascii_digit()) || !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (r, n) = (r.parse().ok()?, n.parse().ok()?);
    (r > 0 && n > 0).then_some((r, n))
}

pub fn concept_id(round: u32, n: u32) -> String {
    format!("R{round}-{n:02}")
}

/// Source ids: S<n>.
pub fn parse_source_id(id: &str) -> Option<u32> {
    let n = id.strip_prefix('S')?;
    if n.is_empty() || n.len() > 4 || !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    n.parse().ok().filter(|v| *v > 0)
}

/// The name a source photo is stored under: 16 hexadecimal digits of its hash and its format.
pub fn valid_source_file(name: &str) -> bool {
    name.split_once('.').is_some_and(|(stem, ext)| {
        stem.len() == 16
            && stem
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && ["png", "jpg", "webp"].contains(&ext)
    })
}

/// The cut-out of a stone source.
pub fn cutout_name(source_id: &str) -> String {
    format!("{source_id}-cutout.png")
}

pub fn round_dir(project: &Path, round: u32) -> PathBuf {
    project.join("rounds").join(round.to_string())
}

pub fn concept_path(project: &Path, id: &str) -> Option<PathBuf> {
    let (r, _) = parse_concept_id(id)?;
    Some(
        round_dir(project, r)
            .join("concepts")
            .join(format!("{id}.json")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_ids() {
        assert!(valid_project_id("lotus-pendant"));
        assert!(valid_project_id("a"));
        assert!(!valid_project_id("../etc"));
        assert!(!valid_project_id("-x"));
        assert!(!valid_project_id("Lotus"));
        assert!(!valid_project_id(""));
        assert!(!valid_project_id(&"a".repeat(49)));
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("Lotus Pendant (v2)"), "lotus-pendant-v2");
        assert_eq!(slugify("Ngọc bích"), "ngoc-bich");
        assert_eq!(
            slugify("Dây chuyền và vòng tay ngọc đồng điếu"),
            "day-chuyen-va-vong-tay-ngoc-dong-dieu"
        );
        assert_eq!(slugify("ĐÊM LẶNG"), "dem-lang");
        assert_eq!(slugify("Ngo\u{323}c"), "ngoc", "decomposed accents");
        assert!(
            valid_project_id("ng-c-b-ch"),
            "ids made by 0.2.0 stay valid"
        );
        assert_eq!(slugify("!!!"), "project");
        assert!(valid_project_id(&slugify(&"x y ".repeat(40))));
    }

    #[test]
    fn concept_ids() {
        assert_eq!(parse_concept_id("R2-05"), Some((2, 5)));
        assert_eq!(parse_concept_id("R12-103"), Some((12, 103)));
        assert_eq!(parse_concept_id("R2-5"), None);
        assert_eq!(parse_concept_id("R0-01"), None);
        assert_eq!(parse_concept_id("R1-01/../x"), None);
        assert_eq!(parse_concept_id("R-01"), None);
        assert_eq!(concept_id(3, 7), "R3-07");
    }

    #[test]
    fn source_ids() {
        assert_eq!(parse_source_id("S1"), Some(1));
        assert_eq!(parse_source_id("S0"), None);
        assert_eq!(parse_source_id("S1a"), None);
        assert_eq!(parse_source_id("1"), None);
        assert_eq!(parse_source_id("../S1"), None);
        assert!(valid_source_file("1140e87d2d220419.png"));
        assert!(valid_source_file("64ef10213f710494.jpg"));
        for bad in [
            "../../secret.txt",
            "1140e87d2d220419.txt",
            "1140E87D2D220419.png",
            "1140e87d2d22041.png",
            "1140e87d2d220419.png.png",
            "/etc/passwd",
            "",
        ] {
            assert!(!valid_source_file(bad), "{bad}");
        }
        assert_eq!(cutout_name("S3"), "S3-cutout.png");
    }
}

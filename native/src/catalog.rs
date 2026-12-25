//! The maker's components (mounts, beads, charms, clasps, cords, chains, findings): one catalogue
//! for every project of a projects folder, in `<projects>/catalog/`. An item is never deleted and
//! an id never reused, so the id kept with a concept always means the same item. Photos are stored
//! as given.

use crate::clock;
use crate::error::{fail, JdwError, Result};
use crate::fsx;
use crate::lock;
use crate::sources;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The catalogue's folder inside the projects folder; reserved, never a project id.
pub const FOLDER: &str = "catalog";
pub const KINDS: [&str; 8] = [
    "mount", "bead", "charm", "clasp", "cord", "chain", "finding", "other",
];
pub const MAX_NAME: usize = 120;
pub const MAX_MATERIAL: usize = 60;
const MAX_ITEMS: u32 = 99_999;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub material: String,
    #[serde(default)]
    pub size_mm: Option<[f64; 3]>,
    /// File name in `photos/`: the id and the type found in the photo's content.
    #[serde(default)]
    pub photo: Option<String>,
    #[serde(default)]
    pub note: String,
    pub created: String,
    #[serde(default)]
    pub retired: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Index {
    pub items: Vec<Item>,
}

impl Index {
    pub fn find(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
}

/// Item ids: `K1` to `K99999`, no leading zero.
pub fn parse_item_id(id: &str) -> Option<u32> {
    let digits = id.strip_prefix('K')?;
    if digits.is_empty() || digits.len() > 5 || digits.starts_with('0') {
        return None;
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|n| *n <= MAX_ITEMS)
}

fn photo_name_ok(id: &str, name: &str) -> bool {
    ["png", "jpg", "webp"]
        .iter()
        .any(|ext| name == format!("{id}.{ext}"))
}

fn index_file(root: &Path) -> PathBuf {
    root.join(FOLDER).join("index.json")
}

/// Reads the catalogue. The file is untrusted: an entry whose id, kind or photo name is not of the
/// form `jdw` writes is refused, so no path is ever built from it.
pub fn load(root: &Path) -> Result<Index> {
    let f = index_file(root);
    if !f.is_file() {
        return Ok(Index::default());
    }
    let index: Index = fsx::read_json(&f)?;
    let mut seen = std::collections::BTreeSet::new();
    for (i, item) in index.items.iter().enumerate() {
        let problem = if parse_item_id(&item.id).is_none() {
            Some(format!("id {:?} is not an item id", item.id))
        } else if !seen.insert(item.id.as_str()) {
            Some(format!("id {} is used twice", item.id))
        } else if !KINDS.contains(&item.kind.as_str()) {
            Some(format!("kind {:?} of {} is not a kind", item.kind, item.id))
        } else {
            item.photo
                .as_ref()
                .filter(|p| !photo_name_ok(&item.id, p))
                .map(|p| format!("photo {p:?} of {} is not a stored photo name", item.id))
        };
        if let Some(problem) = problem {
            return Err(JdwError::new(format!(
                "{} is not valid: entry {}: {problem}",
                f.display(),
                i + 1
            ))
            .hint("the catalogue was changed outside jdw; restore it, nothing was read or written through it"));
        }
    }
    Ok(index)
}

/// Where an item's photo is stored, when it has one.
pub fn photo_path(root: &Path, item: &Item) -> Option<PathBuf> {
    let name = item.photo.as_ref()?;
    photo_name_ok(&item.id, name).then(|| root.join(FOLDER).join("photos").join(name))
}

/// One line of the maker's text: trimmed, no control characters, within the length.
fn text(label: &str, s: &str, min: usize, max: usize) -> Result<String> {
    let t = s.trim();
    let n = t.chars().count();
    if n < min || n > max {
        return fail(format!(
            "the {label} has {n} characters; it takes {min} to {max}"
        ));
    }
    if t.chars().any(char::is_control) {
        return fail(format!("the {label} must be one line of text"));
    }
    Ok(t.to_string())
}

fn check_kind(kind: &str) -> Result<()> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(JdwError::new(format!("unknown kind {kind:?}"))
            .hint(format!("kinds: {}", KINDS.join(", "))))
    }
}

/// A size in mm: one number is a round item (a 4 mm bead is 4 x 4 x 4), otherwise as for a source.
pub fn parse_size(s: &str) -> Result<[f64; 3]> {
    let size = sources::parse_size(s)?;
    let single = !s.contains(['x', 'X', '*', '×']);
    Ok(if single {
        [size[0], size[0], size[0]]
    } else {
        size
    })
}

/// The catalogue's folder, for a change. A project that was named `catalog` before the name was
/// reserved keeps its folder: the catalogue does not start inside it.
fn folder_for_change(root: &Path) -> Result<PathBuf> {
    let dir = root.join(FOLDER);
    if dir.join("project.json").is_file() {
        return Err(JdwError::new(format!(
            "{} is a project; the component catalogue cannot be kept in it",
            dir.display()
        ))
        .hint("move that project to a folder of another name, then add the components again"));
    }
    Ok(dir)
}

fn save(root: &Path, index: &Index) -> Result<()> {
    fsx::write_json(&index_file(root), index)
}

pub struct New<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub material: &'a str,
    pub size: Option<&'a str>,
    pub photo: Option<&'a Path>,
    pub note: &'a str,
}

/// Adds one item. Everything is checked before anything is written.
pub fn add(root: &Path, new: &New) -> Result<Item> {
    check_kind(new.kind)?;
    let name = text("name", new.name, 1, MAX_NAME)?;
    let material = text("material", new.material, 0, MAX_MATERIAL)?;
    let note = text("note", new.note, 0, sources::MAX_NOTE)?;
    let size_mm = new.size.map(parse_size).transpose()?;
    let photo = new.photo.map(sources::read_image).transpose()?;
    let dir = folder_for_change(root)?;
    let _lock = lock::project(&dir)?;
    let mut index = load(root)?;
    let n = index
        .items
        .iter()
        .filter_map(|i| parse_item_id(&i.id))
        .max()
        .unwrap_or(0)
        + 1;
    if n > MAX_ITEMS {
        return fail(format!("the catalogue holds at most {MAX_ITEMS} items"));
    }
    let id = format!("K{n}");
    let photo = match photo {
        Some((bytes, ext, _)) => {
            let file = format!("{id}.{ext}");
            fsx::write_atomic(&dir.join("photos").join(&file), &bytes)?;
            Some(file)
        }
        None => None,
    };
    let item = Item {
        id,
        kind: new.kind.to_string(),
        name,
        material,
        size_mm,
        photo,
        note,
        created: clock::now(),
        retired: false,
    };
    index.items.push(item.clone());
    save(root, &index)?;
    Ok(item)
}

#[derive(Default)]
pub struct Change<'a> {
    pub name: Option<&'a str>,
    pub material: Option<&'a str>,
    pub size: Option<&'a str>,
    pub note: Option<&'a str>,
    pub retire: bool,
}

fn no_item(id: &str) -> JdwError {
    JdwError::new(format!("no catalogue item {id}"))
        .hint("list the items with `jdw catalog list --all`")
}

/// Changes an item's description, or retires it. Concepts keep the description they were added with.
pub fn set(root: &Path, id: &str, change: &Change) -> Result<Item> {
    if parse_item_id(id).is_none() {
        return Err(no_item(id));
    }
    if !change.retire
        && change.name.is_none()
        && change.material.is_none()
        && change.size.is_none()
        && change.note.is_none()
    {
        return fail("nothing to change: give --name, --material, --size or --note");
    }
    let name = change
        .name
        .map(|s| text("name", s, 1, MAX_NAME))
        .transpose()?;
    let material = change
        .material
        .map(|s| text("material", s, 0, MAX_MATERIAL))
        .transpose()?;
    let note = change
        .note
        .map(|s| text("note", s, 0, sources::MAX_NOTE))
        .transpose()?;
    let size_mm = change.size.map(parse_size).transpose()?;
    if load(root)?.find(id).is_none() {
        return Err(no_item(id));
    }
    let dir = folder_for_change(root)?;
    let _lock = lock::project(&dir)?;
    let mut index = load(root)?;
    let item = index
        .items
        .iter_mut()
        .find(|i| i.id == id)
        .ok_or_else(|| no_item(id))?;
    if let Some(v) = name {
        item.name = v;
    }
    if let Some(v) = material {
        item.material = v;
    }
    if let Some(v) = note {
        item.note = v;
    }
    if let Some(v) = size_mm {
        item.size_mm = Some(v);
    }
    if change.retire {
        item.retired = true;
    }
    let out = item.clone();
    save(root, &index)?;
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    pub fn bead<'a>(name: &'a str) -> New<'a> {
        New {
            kind: "bead",
            name,
            material: "silver 925",
            size: Some("4"),
            photo: None,
            note: "",
        }
    }

    fn photo(path: &Path) {
        image::RgbImage::from_pixel(80, 70, image::Rgb([200, 200, 205]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn items_get_ids_sizes_and_keep_their_photo_bytes() {
        let root = temp_root("catalog-add");
        assert!(load(&root).unwrap().items.is_empty());
        assert!(!root.join(FOLDER).exists(), "reading creates nothing");
        let a = add(&root, &bead("Silver round spacer")).unwrap();
        assert_eq!(
            (a.id.as_str(), a.kind.as_str(), a.size_mm),
            ("K1", "bead", Some([4.0, 4.0, 4.0]))
        );
        let file = root.join("clasp.jpg");
        photo(&root.join("clasp.png"));
        std::fs::rename(root.join("clasp.png"), &file).unwrap();
        let b = add(
            &root,
            &New {
                kind: "clasp",
                name: "  Lobster clasp 12 mm ",
                material: "inox 316L mạ vàng",
                size: Some("12x6"),
                photo: Some(&file),
                note: "bag of 20",
            },
        )
        .unwrap();
        assert_eq!(b.id, "K2");
        assert_eq!(b.name, "Lobster clasp 12 mm");
        assert_eq!(b.size_mm, Some([12.0, 6.0, 0.0]));
        // The content decides the stored type: a PNG saved under a .jpg name.
        assert_eq!(b.photo.as_deref(), Some("K2.png"));
        let stored = photo_path(&root, &b).unwrap();
        assert_eq!(fsx::read(&stored).unwrap(), fsx::read(&file).unwrap());
        let index = load(&root).unwrap();
        assert_eq!(index.items, vec![a, b]);
    }

    #[test]
    fn refused_input_changes_nothing() {
        let root = temp_root("catalog-refuse");
        add(&root, &bead("Spacer")).unwrap();
        let before = fsx::read(&index_file(&root)).unwrap();
        let notes = root.join("notes.txt");
        std::fs::write(&notes, "not an image").unwrap();
        let big = root.join("big.png");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(sources::MAX_BYTES + 1).unwrap();
        let long = "x".repeat(MAX_NAME + 1);
        let cases: Vec<(New, &str)> = vec![
            (
                New {
                    kind: "gizmo",
                    ..bead("a")
                },
                "unknown kind",
            ),
            (bead(&long), "the name has 121 characters"),
            (bead("  "), "the name has 0 characters"),
            (bead("two\nlines"), "one line"),
            (
                New {
                    material: &long,
                    ..bead("a")
                },
                "the material has",
            ),
            (
                New {
                    size: Some("big"),
                    ..bead("a")
                },
                "invalid size",
            ),
            (
                New {
                    photo: Some(&notes),
                    ..bead("a")
                },
                "not a PNG, JPEG or WebP image",
            ),
            (
                New {
                    photo: Some(&big),
                    ..bead("a")
                },
                "larger than 25 MB",
            ),
        ];
        for (new, message) in cases {
            let e = add(&root, &new).unwrap_err();
            assert!(e.message.contains(message), "{message}: {}", e.message);
        }
        assert_eq!(fsx::read(&index_file(&root)).unwrap(), before);
        assert!(!root.join(FOLDER).join("photos").exists());
    }

    #[test]
    fn a_damaged_or_foreign_index_is_named_and_not_overwritten() {
        let root = temp_root("catalog-damaged");
        let f = index_file(&root);
        for (content, message) in [
            ("{ not json", "is not valid"),
            (
                r#"{"items":[{"id":"../x","kind":"bead","name":"a","created":""}]}"#,
                "is not an item id",
            ),
            (
                r#"{"items":[{"id":"K1","kind":"bead","name":"a","created":"","photo":"../../p.png"}]}"#,
                "is not a stored photo name",
            ),
            (
                r#"{"items":[{"id":"K1","kind":"bead","name":"a","created":""},{"id":"K1","kind":"bead","name":"b","created":""}]}"#,
                "used twice",
            ),
        ] {
            fsx::write_atomic(&f, content.as_bytes()).unwrap();
            let errors = [
                load(&root).unwrap_err(),
                add(&root, &bead("Spacer")).unwrap_err(),
                set(
                    &root,
                    "K1",
                    &Change {
                        retire: true,
                        ..Change::default()
                    },
                )
                .unwrap_err(),
            ];
            for e in errors {
                assert!(
                    e.message.contains(message) && e.message.contains("index.json"),
                    "{}",
                    e.message
                );
            }
            assert_eq!(fsx::read_string(&f).unwrap(), content);
        }
    }

    #[test]
    fn set_changes_an_item_and_a_retired_id_is_never_reused() {
        let root = temp_root("catalog-set");
        add(&root, &bead("One")).unwrap();
        add(&root, &bead("Two")).unwrap();
        let changed = set(
            &root,
            "K1",
            &Change {
                name: Some("Silver spacer"),
                size: Some("5"),
                note: Some("new batch"),
                ..Change::default()
            },
        )
        .unwrap();
        assert_eq!(changed.name, "Silver spacer");
        assert_eq!(changed.size_mm, Some([5.0, 5.0, 5.0]));
        assert_eq!(changed.material, "silver 925", "what is not given stays");
        let retired = set(
            &root,
            "K2",
            &Change {
                retire: true,
                ..Change::default()
            },
        )
        .unwrap();
        assert!(retired.retired);
        assert_eq!(add(&root, &bead("Three")).unwrap().id, "K3");
        let index = load(&root).unwrap();
        assert_eq!(
            index.items.len(),
            3,
            "a retired item stays in the catalogue"
        );
        assert!(index.find("K2").unwrap().retired);
        for id in ["K99", "K0", "../K1", "k1"] {
            let e = set(
                &root,
                id,
                &Change {
                    note: Some("x"),
                    ..Change::default()
                },
            )
            .unwrap_err();
            assert_eq!(e.message, format!("no catalogue item {id}"));
        }
        let e = set(&root, "K1", &Change::default()).unwrap_err();
        assert!(e.message.contains("nothing to change"));
    }

    #[test]
    fn additions_at_the_same_time_each_get_their_own_id() {
        let root = temp_root("catalog-parallel");
        let handles: Vec<_> = (0..6)
            .map(|i| {
                let root = root.clone();
                std::thread::spawn(move || add(&root, &bead(&format!("Bead {i}"))).unwrap().id)
            })
            .collect();
        let mut got: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        got.sort();
        assert_eq!(got, ["K1", "K2", "K3", "K4", "K5", "K6"]);
        assert_eq!(load(&root).unwrap().items.len(), 6);
    }

    #[test]
    fn the_catalogue_does_not_start_inside_a_project() {
        let root = temp_root("catalog-project");
        fsx::write_atomic(&root.join(FOLDER).join("project.json"), b"{}").unwrap();
        let e = add(&root, &bead("Spacer")).unwrap_err();
        assert!(e.message.contains("is a project"), "{}", e.message);
        assert!(!index_file(&root).exists());
    }
}

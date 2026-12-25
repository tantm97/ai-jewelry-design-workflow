//! Design package: renders, a design sheet per concept, the sources used and the history, written in
//! the project's language. Conceptual only. Everything is checked before the folder is made, and the
//! folder appears under its final name only when it is complete.

use crate::catalog;
use crate::clock;
use crate::concepts;
use crate::error::{fail, JdwError, Result};
use crate::feedback::{self, Decision};
use crate::fsx;
use crate::ids;
use crate::lock;
use crate::project;
use crate::server;
use crate::showcase;
use crate::sources::{self, Source};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Every heading, label and status word of the package, in one language.
struct Text {
    notice: &'static str,
    package: &'static str,
    exported: &'static str,
    concept: &'static str,
    name: &'static str,
    status: &'static str,
    images: &'static str,
    /// "{id}" is replaced.
    no_image: &'static str,
    warnings: &'static str,
    about_files: &'static str,
    sheet_notice: &'static str,
    category: &'static str,
    style: &'static str,
    complexity: &'static str,
    low: &'static str,
    medium: &'static str,
    high: &'static str,
    preservation: &'static str,
    strict: &'static str,
    creative: &'static str,
    parents: &'static str,
    parent_card: &'static str,
    parent_missing: &'static str,
    none: &'static str,
    not_given: &'static str,
    decision: &'static str,
    approved: &'static str,
    rejected: &'static str,
    not_decided: &'static str,
    when: &'static str,
    how: &'static str,
    by_gallery: &'static str,
    by_command: &'static str,
    note: &'static str,
    comments: &'static str,
    no_comments: &'static str,
    rationale: &'static str,
    materials: &'static str,
    stone_shapes: &'static str,
    features: &'static str,
    construction: &'static str,
    limitations: &'static str,
    stone: &'static str,
    no_stone: &'static str,
    source: &'static str,
    original_photo: &'static str,
    cutout: &'static str,
    size: &'static str,
    thick: &'static str,
    assumed: &'static str,
    measured: &'static str,
    no_size: &'static str,
    hole: &'static str,
    no_hole: &'static str,
    hole_unknown_mm: &'static str,
    confidence: &'static str,
    cutout_notes: &'static str,
    hint: &'static str,
    hint_none: &'static str,
    hint_form: &'static str,
    photo_truth: &'static str,
    /// "{name}" is replaced.
    preset_truth: &'static str,
    /// "{id}" is replaced.
    source_missing: &'static str,
    model: &'static str,
    draft_renders: &'static str,
    showcase: &'static str,
    scene: &'static str,
    samples: &'static str,
    stone_from_photo: &'static str,
    simulated: &'static str,
    /// Cut-out notes of the segmentation, English to this language (empty for English).
    cutout_note_table: &'static [(&'static str, &'static str)],
    scaled_to: &'static str,
    components: &'static str,
    no_components: &'static str,
    /// The header of the components table: item, name, kind, material, size, quantity, use, photo.
    component_columns: &'static str,
    photo_lost: &'static str,
    custom_work: &'static str,
    no_custom_work: &'static str,
    /// Catalogue kinds, English to this language (empty for English).
    kind_table: &'static [(&'static str, &'static str)],
}

const EN: Text = Text {
    notice: "These are conceptual design visualisations made with the ai-jewelry-design-workflow. \
They are not CAD models or manufacturing specifications: dimensions are indicative, construction notes are \
conceptual, and a bench jeweller or CAD designer must confirm every detail. Nothing here states a stone's \
authenticity, treatment or internal integrity.",
    package: "design package",
    exported: "Exported",
    concept: "Concept",
    name: "Name",
    status: "Status",
    images: "Images",
    no_image: "{id} has no image: it was never rendered. Render it and export again to include its images.",
    warnings: "Warnings",
    about_files: "Each concept has its own folder with `design.md`, `concept.json` (the design as recorded) and its images. `sources/` holds the original photos of the stones these designs use, exactly as given, their cut-outs and `index.json` (what was measured on them). `history.jsonl` is the project's event log.",
    sheet_notice: "Conceptual design, not a manufacturing specification.",
    category: "Category",
    style: "Style",
    complexity: "Complexity",
    low: "low",
    medium: "medium",
    high: "high",
    preservation: "Stone preservation",
    strict: "strict",
    creative: "creative",
    parents: "Parents",
    parent_card: "card",
    parent_missing: "its card was not found",
    none: "none",
    not_given: "n/a",
    decision: "Decision",
    approved: "approved",
    rejected: "rejected",
    not_decided: "not decided",
    when: "When",
    how: "How",
    by_gallery: "in the gallery",
    by_command: "by command, asked for in the chat",
    note: "Note",
    comments: "Your comments",
    no_comments: "none",
    rationale: "Rationale",
    materials: "Materials",
    stone_shapes: "Stone shapes",
    features: "Distinctive features",
    construction: "Conceptual construction notes",
    limitations: "Limitations and assumptions",
    stone: "Stone",
    no_stone: "This design has no stone part.",
    source: "Source",
    original_photo: "Original photo",
    cutout: "Cut-out",
    size: "Size",
    thick: "thick",
    assumed: "assumed, not measured",
    measured: "as given",
    no_size: "no size given",
    hole: "Hole diameter",
    no_hole: "no hole",
    hole_unknown_mm: "of the stone's longer side (no size given)",
    confidence: "Cut-out confidence",
    cutout_notes: "Cut-out notes",
    hint: "Hint used",
    hint_none: "none (the stone was found without one)",
    hint_form: "centre x, centre y, radius x, radius y as fractions of the photo; rotation",
    photo_truth: "The face of the stone is your photo (its own pixels, cut to the outline). The rim, sides and back are reconstructed: the photo shows one side only.",
    preset_truth: "This stone is a preset material ({name}): a simulation, not a photo of your stone.",
    source_missing: "source {id} is not in the project",
    model: "Model (dimensions in mm, indicative)",
    draft_renders: "Draft renders",
    showcase: "Product images",
    scene: "scene",
    samples: "samples",
    stone_from_photo: "stone from photo",
    simulated: "simulated stone",
    cutout_note_table: &[],
    scaled_to: " to ",
    components: "Components from the catalogue",
    no_components: "No catalogue components were recorded for this design.",
    component_columns: "| Item | Name | Kind | Material | Size (mm) | Quantity | Use | Photo |",
    photo_lost: "no longer in the catalogue",
    custom_work: "Custom work (to be made for this design)",
    no_custom_work: "None recorded.",
    kind_table: &[],
};

const VI: Text = Text {
    notice: "Đây là hình ảnh thiết kế ý tưởng được tạo bằng ai-jewelry-design-workflow. \
Đây không phải mô hình CAD hay bản đặc tả sản xuất: kích thước chỉ để tham khảo, ghi chú chế tác chỉ là ý tưởng, \
và thợ kim hoàn hoặc người thiết kế CAD phải xác nhận mọi chi tiết. Tài liệu này không khẳng định điều gì về \
tính xác thực, việc xử lý hay tình trạng bên trong của viên đá.",
    package: "bộ hồ sơ thiết kế",
    exported: "Xuất lúc",
    concept: "Thiết kế",
    name: "Tên",
    status: "Trạng thái",
    images: "Hình ảnh",
    no_image: "{id} chưa có hình ảnh: thiết kế này chưa được dựng hình. Hãy dựng hình rồi xuất lại để có ảnh.",
    warnings: "Cảnh báo",
    about_files: "Mỗi thiết kế có một thư mục riêng gồm `design.md`, `concept.json` (thiết kế đúng như đã lưu) và các hình ảnh. `sources/` chứa ảnh gốc của những viên đá được dùng trong các thiết kế này, giữ nguyên như bạn đã gửi, cùng ảnh tách nền và `index.json` (các số đo lấy từ ảnh). `history.jsonl` là nhật ký sự kiện của dự án.",
    sheet_notice: "Thiết kế ý tưởng, không phải bản đặc tả sản xuất.",
    category: "Loại trang sức",
    style: "Phong cách",
    complexity: "Độ phức tạp",
    low: "thấp",
    medium: "trung bình",
    high: "cao",
    preservation: "Giữ nguyên viên đá",
    strict: "nghiêm ngặt",
    creative: "sáng tạo",
    parents: "Thiết kế gốc",
    parent_card: "thẻ thiết kế",
    parent_missing: "không tìm thấy thẻ thiết kế",
    none: "không có",
    not_given: "không có",
    decision: "Quyết định",
    approved: "đã duyệt",
    rejected: "đã từ chối",
    not_decided: "chưa quyết định",
    when: "Thời điểm",
    how: "Cách thực hiện",
    by_gallery: "trong thư viện thiết kế",
    by_command: "bằng lệnh, theo yêu cầu trong cuộc trò chuyện",
    note: "Ghi chú",
    comments: "Nhận xét của bạn",
    no_comments: "không có",
    rationale: "Ý tưởng",
    materials: "Vật liệu",
    stone_shapes: "Hình dáng đá",
    features: "Điểm nổi bật",
    construction: "Ghi chú chế tác (ý tưởng)",
    limitations: "Giới hạn và giả định",
    stone: "Viên đá",
    no_stone: "Thiết kế này không có viên đá.",
    source: "Nguồn",
    original_photo: "Ảnh gốc",
    cutout: "Ảnh tách nền",
    size: "Kích thước",
    thick: "dày",
    assumed: "giả định, chưa đo",
    measured: "theo số bạn cho",
    no_size: "chưa có kích thước",
    hole: "Đường kính lỗ",
    no_hole: "không có lỗ",
    hole_unknown_mm: "cạnh dài của viên đá (chưa có kích thước)",
    confidence: "Độ tin cậy của đường cắt",
    cutout_notes: "Ghi chú về đường cắt",
    hint: "Gợi ý vị trí đã dùng",
    hint_none: "không (viên đá được tìm tự động)",
    hint_form: "tâm x, tâm y, bán kính x, bán kính y theo tỉ lệ của ảnh; góc xoay",
    photo_truth: "Mặt viên đá là ảnh của bạn (chính các điểm ảnh trong ảnh, cắt theo đường viền). Viền, cạnh bên và mặt sau được dựng lại: ảnh chỉ cho thấy một mặt.",
    preset_truth: "Viên đá này là vật liệu có sẵn ({name}): chỉ là mô phỏng, không phải ảnh viên đá của bạn.",
    source_missing: "nguồn {id} không có trong dự án",
    model: "Mô hình (kích thước mm, tham khảo)",
    draft_renders: "Bản dựng nháp",
    showcase: "Ảnh sản phẩm",
    scene: "bối cảnh",
    samples: "mẫu",
    stone_from_photo: "đá từ ảnh",
    simulated: "đá mô phỏng",
    cutout_note_table: &[
        ("the outline was found from a hint", "đường viền được tìm từ gợi ý vị trí"),
        ("no stone edge was found near the hint", "không tìm thấy mép đá gần gợi ý"),
        ("no hole edge was found near the hole hint", "không tìm thấy mép lỗ gần gợi ý lỗ"),
        (
            "part of the outline follows no visible edge: check it, and correct the hint or use a photo with the stone apart from others",
            "một phần đường viền không bám theo mép nhìn thấy được: cần kiểm tra, rồi sửa gợi ý hoặc dùng ảnh có viên đá nằm tách riêng",
        ),
        (
            "the stone touches the photo edge; part of it may be missing",
            "viên đá chạm mép ảnh; có thể thiếu một phần",
        ),
        (
            "no stone found: the photo looks like plain background",
            "không tìm thấy viên đá: ảnh trông như chỉ có nền",
        ),
        (
            "the background is not uniform; retake the photo on a plain, evenly lit background",
            "nền không đồng đều; nên chụp lại trên nền trơn, ánh sáng đều",
        ),
        (
            "the stone touches the photo edge; leave space around it",
            "viên đá chạm mép ảnh; nên chừa khoảng trống xung quanh",
        ),
        (
            "the stone fills too little or too much of the photo",
            "viên đá chiếm quá ít hoặc quá nhiều diện tích ảnh",
        ),
        (
            "several separate objects were found; only the largest was kept",
            "tìm thấy nhiều vật thể tách rời; chỉ giữ vật lớn nhất",
        ),
        (
            "the outline does not follow a clear edge everywhere (a shadow or a soft edge); check it, or give a hint",
            "đường viền không bám theo mép rõ ở mọi chỗ (do bóng đổ hoặc mép mờ); cần kiểm tra hoặc cho gợi ý vị trí",
        ),
        ("the cut-out is a copy scaled from ", "ảnh tách nền là bản thu nhỏ từ "),
    ],
    scaled_to: " xuống ",
    components: "Linh kiện có sẵn trong danh mục",
    no_components: "Thiết kế này chưa ghi linh kiện nào từ danh mục.",
    component_columns: "| Mã | Tên | Loại | Chất liệu | Kích thước (mm) | Số lượng | Dùng cho | Ảnh |",
    photo_lost: "không còn trong danh mục",
    custom_work: "Phần phải làm riêng cho thiết kế này",
    no_custom_work: "Chưa ghi phần nào.",
    kind_table: &[
        ("mount", "phôi gắn đá"),
        ("bead", "hạt"),
        ("charm", "charm"),
        ("clasp", "khóa"),
        ("cord", "dây"),
        ("chain", "dây xích"),
        ("finding", "phụ kiện"),
        ("other", "khác"),
    ],
};

fn text_of(language: &str) -> &'static Text {
    if language == "vi" {
        &VI
    } else {
        &EN
    }
}

/// User text on one line, safe inside a table cell or a list item.
fn one_line(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

fn list(v: &Value, t: &Text) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| format!("- {}\n", one_line(s)))
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("- {}\n", t.not_given))
}

/// A number without a trailing ".0".
fn num(n: f64) -> String {
    let r = (n * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r}")
    }
}

fn cutout_note(note: &str, t: &Text) -> String {
    for (en, local) in t.cutout_note_table {
        if note == *en {
            return (*local).to_string();
        }
        if en.ends_with(' ') {
            if let Some(rest) = note.strip_prefix(en) {
                return format!("{local}{}", rest.replace(" to ", t.scaled_to));
            }
        }
    }
    note.to_string()
}

/// Refuses a concept whose approval recorded a hash that its file no longer has.
fn check_unchanged(dir: &Path, id: &str, decision: Option<&Decision>) -> Result<()> {
    let Some(d) = decision.filter(|d| d.decision == "approved") else {
        return Ok(());
    };
    let Some(recorded) = d.hash.as_deref() else {
        return Ok(()); // approved before hashes were recorded
    };
    if project::concept_hash(dir, id)? == recorded {
        return Ok(());
    }
    Err(JdwError::new(format!(
        "{id} changed after it was approved on {}: its file no longer matches the approval; it is not exported and nothing was written",
        d.ts
    ))
    .hint("an approved concept is never edited: restore its file, or add the changed design as a new concept and let the user approve that one"))
}

/// One concept ready to be written.
struct Card {
    id: String,
    round: u32,
    concept: Value,
    views: Vec<String>,
    showcase: Vec<String>,
    decision: Option<Decision>,
    comments: Vec<feedback::Comment>,
    photos: BTreeSet<String>,
    presets: BTreeSet<String>,
    /// Parents by id: Some(card) to copy into the package, None when missing.
    parents: Vec<(String, Option<Value>)>,
    components: Vec<Component>,
}

/// A catalogue item as the concept recorded it when it was added, and its photo as the catalogue
/// has it now.
struct Component {
    id: String,
    name: String,
    kind: String,
    material: String,
    size: Option<[f64; 3]>,
    quantity: u64,
    purpose: String,
    /// Where the photo is, and its name in the package.
    photo: Option<(PathBuf, String)>,
    /// The item had a photo that is not there any more.
    photo_lost: bool,
}

/// The components a stored concept lists. The concept file is untrusted: an entry without a
/// well-formed item id is left out, and the photo's path comes from the catalogue, never from it.
fn components_of(concept: &Value, root: &Path, stock: Option<&catalog::Index>) -> Vec<Component> {
    let text = |v: &Value| one_line(v.as_str().unwrap_or(""));
    concept["components"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let id = c["item"]
                .as_str()
                .filter(|id| catalog::parse_item_id(id).is_some())?;
            let stored = stock
                .and_then(|s| s.find(id))
                .and_then(|item| Some((catalog::photo_path(root, item)?, item.photo.clone()?)));
            let photo = stored.clone().filter(|(path, _)| path.is_file());
            let size = c["size_mm"].as_array().and_then(|a| {
                let n: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                (n.len() == 3 && n.iter().all(|x| x.is_finite() && (0.0..=500.0).contains(x)))
                    .then(|| [n[0], n[1], n[2]])
            });
            Some(Component {
                id: id.to_string(),
                name: text(&c["name"]),
                kind: text(&c["kind"]),
                material: text(&c["material"]),
                size,
                quantity: c["quantity"].as_u64().unwrap_or(1),
                purpose: text(&c["use"]),
                photo_lost: stored.is_some() && photo.is_none(),
                photo,
            })
        })
        .collect()
}

/// "4" for a round item, "12 × 6" without a height, "20 × 15 × 7".
fn size_text(s: [f64; 3]) -> String {
    if s[0] == s[1] && s[1] == s[2] {
        num(s[0])
    } else if s[2] == 0.0 {
        format!("{} × {}", num(s[0]), num(s[1]))
    } else {
        format!("{} × {} × {}", num(s[0]), num(s[1]), num(s[2]))
    }
}

/// What the craftsman takes from stock and what has to be made.
fn components_section(card: &Card, t: &Text) -> String {
    let mut md = format!("## {}\n\n", t.components);
    if card.components.is_empty() {
        let _ = writeln!(md, "{}", t.no_components);
    } else {
        let _ = writeln!(
            md,
            "{}\n|---|---|---|---|---|---|---|---|",
            t.component_columns
        );
    }
    let or_dash = |s: &str| {
        if s.is_empty() {
            "—".to_string()
        } else {
            s.to_string()
        }
    };
    for c in &card.components {
        let kind = t
            .kind_table
            .iter()
            .find(|(en, _)| *en == c.kind)
            .map_or(c.kind.as_str(), |(_, local)| local);
        let photo = match &c.photo {
            Some((_, name)) => format!("[{name}](components/{name})"),
            None if c.photo_lost => t.photo_lost.to_string(),
            None => "—".to_string(),
        };
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} | {} | {} | {photo} |",
            c.id,
            or_dash(&c.name),
            or_dash(kind),
            or_dash(&c.material),
            c.size.map_or("—".to_string(), size_text),
            c.quantity,
            or_dash(&c.purpose),
        );
    }
    let _ = writeln!(md, "\n## {}\n", t.custom_work);
    let custom: Vec<&str> = card.concept["custom_work"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if custom.is_empty() {
        let _ = writeln!(md, "{}", t.no_custom_work);
    }
    for line in custom {
        let _ = writeln!(md, "- {}", one_line(line));
    }
    md
}

/// The name of a source's original photo in the package.
fn package_photo(s: &Source) -> String {
    format!("{}-{}", s.id, s.file)
}

fn stone_section(card: &Card, used: &BTreeMap<String, Source>, t: &Text) -> String {
    let mut md = String::new();
    if card.photos.is_empty() && card.presets.is_empty() {
        let _ = writeln!(md, "{}\n", t.no_stone);
        return md;
    }
    for id in &card.photos {
        let Some(s) = used.get(id) else {
            let _ = writeln!(md, "- {}\n", t.source_missing.replace("{id}", id));
            continue;
        };
        let _ = writeln!(md, "### {} {}\n", t.source, s.id);
        let _ = writeln!(md, "{}\n", t.photo_truth);
        let _ = writeln!(
            md,
            "- {}: [`sources/{1}`](../sources/{1})",
            t.original_photo,
            package_photo(s)
        );
        let facts = s.stone.as_ref();
        if let Some(f) = facts {
            let _ = writeln!(
                md,
                "- {}: [`sources/{1}`](../sources/{1})",
                t.cutout, f.cutout
            );
        }
        let size = match s.size_mm {
            None => t.no_size.to_string(),
            Some([l, w, h]) => {
                let mut text = format!("{} × {} mm", num(l), num(w));
                if h > 0.0 {
                    let _ = write!(text, ", {} {} mm", t.thick, num(h));
                }
                let kind = if s.size_assumed {
                    t.assumed
                } else {
                    t.measured
                };
                format!("{text} ({kind})")
            }
        };
        let _ = writeln!(md, "- {}: {size}", t.size);
        let hole = match facts.and_then(|f| f.hole.as_ref()) {
            None => t.no_hole.to_string(),
            Some(h) => match (h["diameter_mm"].as_f64(), h["ratio"].as_f64()) {
                (Some(mm), _) => {
                    let kind = if s.size_assumed {
                        t.assumed
                    } else {
                        t.measured
                    };
                    format!("{} mm ({} {kind})", num(mm), t.size.to_lowercase())
                }
                (None, Some(r)) => format!("{} % {}", num(r * 100.0), t.hole_unknown_mm),
                (None, None) => t.not_given.to_string(),
            },
        };
        let _ = writeln!(md, "- {}: {hole}", t.hole);
        if let Some(f) = facts {
            let _ = writeln!(md, "- {}: {}", t.confidence, num(f.confidence));
            let notes = if f.notes.is_empty() {
                t.none.to_string()
            } else {
                f.notes
                    .iter()
                    .map(|n| cutout_note(n, t))
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            let _ = writeln!(md, "- {}: {notes}", t.cutout_notes);
            let hint = match &f.hint {
                None => t.hint_none.to_string(),
                Some(h) => {
                    let mut text = format!(
                        "`{},{},{},{},{}`",
                        h.stone[0], h.stone[1], h.stone[2], h.stone[3], h.degrees
                    );
                    if let Some(o) = h.hole {
                        let _ = write!(
                            text,
                            "; {} `{},{},{},{}`",
                            t.hole.to_lowercase(),
                            o[0],
                            o[1],
                            o[2],
                            o[3]
                        );
                    }
                    format!("{text} ({})", t.hint_form)
                }
            };
            let _ = writeln!(md, "- {}: {hint}", t.hint);
        }
        if !s.note.trim().is_empty() {
            let _ = writeln!(md, "- {}: {}", t.note, one_line(&s.note));
        }
        md.push('\n');
    }
    for name in &card.presets {
        let _ = writeln!(md, "- {}", t.preset_truth.replace("{name}", name));
    }
    if !card.presets.is_empty() {
        md.push('\n');
    }
    md
}

fn status_word<'a>(d: Option<&Decision>, t: &'a Text) -> &'a str {
    match d.map(|d| d.decision.as_str()) {
        Some("approved") => t.approved,
        Some("rejected") => t.rejected,
        _ => t.not_decided,
    }
}

fn sheet(card: &Card, used: &BTreeMap<String, Source>, exported: &[String], t: &Text) -> String {
    let c = &card.concept;
    let s = |k: &str| one_line(c[k].as_str().unwrap_or(t.not_given));
    let enumerated = |k: &str| match c[k].as_str() {
        Some("low") => t.low.to_string(),
        Some("medium") => t.medium.to_string(),
        Some("high") => t.high.to_string(),
        Some("strict") => t.strict.to_string(),
        Some("creative") => t.creative.to_string(),
        Some(other) => one_line(other),
        None => t.not_given.to_string(),
    };
    let mut md = String::new();
    let _ = writeln!(md, "# {} — {}\n", card.id, s("name"));
    let _ = writeln!(md, "> {}\n", t.sheet_notice);
    let _ = writeln!(md, "| | |\n|---|---|");
    let _ = writeln!(md, "| {} | {} |", t.category, s("category"));
    let _ = writeln!(md, "| {} | {} |", t.style, s("style"));
    let _ = writeln!(md, "| {} | {} |", t.complexity, enumerated("complexity"));
    let _ = writeln!(
        md,
        "| {} | {} |",
        t.preservation,
        enumerated("preservation")
    );
    let parents = card
        .parents
        .iter()
        .map(|(id, card)| {
            if exported.contains(id) {
                format!("[{id}](../{id}/design.md)")
            } else if card.is_some() {
                format!("{id} ([{}](parents/{id}/concept.json))", t.parent_card)
            } else {
                format!("{id} ({})", t.parent_missing)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(
        md,
        "| {} | {} |\n",
        t.parents,
        if parents.is_empty() { t.none } else { &parents }
    );

    let _ = writeln!(md, "## {}\n", t.decision);
    let _ = writeln!(
        md,
        "- {}: {}",
        t.status,
        status_word(card.decision.as_ref(), t)
    );
    if let Some(d) = &card.decision {
        let _ = writeln!(md, "- {}: {}", t.when, d.ts);
        let how = match d.by.as_str() {
            "gallery" => t.by_gallery.to_string(),
            "command" => t.by_command.to_string(),
            other => one_line(other),
        };
        let _ = writeln!(md, "- {}: {how}", t.how);
        if !d.note.trim().is_empty() {
            let _ = writeln!(md, "- {}: {}", t.note, one_line(&d.note));
        }
    }
    let _ = writeln!(md, "\n## {}\n", t.comments);
    if card.comments.is_empty() {
        let _ = writeln!(md, "- {}", t.no_comments);
    }
    for cm in &card.comments {
        let _ = writeln!(md, "- {}: {}", cm.sent, one_line(&cm.text));
    }
    let _ = writeln!(md, "\n## {}\n\n{}\n", t.rationale, s("rationale"));
    for (title, key) in [
        (t.materials, "materials"),
        (t.stone_shapes, "stone_shapes"),
        (t.features, "features"),
        (t.construction, "manufacturing"),
        (t.limitations, "limitations"),
    ] {
        let _ = writeln!(md, "## {title}\n\n{}", list(&c[key], t));
    }
    let _ = writeln!(md, "{}", components_section(card, t));
    let _ = writeln!(md, "## {}\n\n{}", t.stone, stone_section(card, used, t));
    let _ = writeln!(
        md,
        "## {}\n\n```json\n{}\n```\n",
        t.model,
        serde_json::to_string_pretty(&c["model"]).unwrap_or_default()
    );
    let _ = writeln!(md, "## {}\n", t.images);
    if card.views.is_empty() && card.showcase.is_empty() {
        let _ = writeln!(md, "{}", t.no_image.replace("{id}", &card.id));
    }
    if !card.views.is_empty() {
        let _ = writeln!(md, "### {}\n", t.draft_renders);
        for v in &card.views {
            let _ = writeln!(md, "![{v}]({}-{v}.png)\n", card.id);
        }
    }
    md
}

/// The lines of a design sheet that show its showcase images, with what each one is.
fn showcase_lines(card: &Card, metas: &BTreeMap<String, Value>, t: &Text) -> String {
    let mut md = String::new();
    if card.showcase.is_empty() {
        return md;
    }
    let _ = writeln!(md, "### {}\n", t.showcase);
    for f in &card.showcase {
        let mut facts = Vec::new();
        if let Some(m) = metas.get(f) {
            if let Some(scene) = m["scene"].as_str().filter(|s| showcase::SCENES.contains(s)) {
                facts.push(format!("{} {scene}", t.scene));
            }
            if let Some(n) = m["samples"].as_u64() {
                facts.push(format!("{n} {}", t.samples));
            }
            let names = |k: &str| {
                m[k].as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|s| s.len() <= 60 && !s.contains(['\n', '|', '`']))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            for (label, key) in [
                (t.stone_from_photo, "stone_sources"),
                (t.simulated, "simulated_stones"),
            ] {
                let list = names(key);
                if !list.is_empty() {
                    facts.push(format!("{label}: {list}"));
                }
            }
        }
        let _ = writeln!(md, "![{f}](showcase/{f})\n");
        let _ = writeln!(md, "`{f}`{}\n", {
            if facts.is_empty() {
                String::new()
            } else {
                format!(": {}", facts.join("; "))
            }
        });
    }
    md
}

/// The history without absolute paths: folders of export events become relative to the project, and
/// the project's own path is removed wherever else it appears. Lines that are not JSON are left out.
fn history(dir: &Path) -> Option<(String, usize)> {
    let text = std::fs::read_to_string(dir.join("events.jsonl")).ok()?;
    let here = dir.display().to_string();
    let escaped = json!(here).to_string();
    let escaped = escaped.trim_matches('"');
    let (mut out, mut bad) = (String::new(), 0);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(mut ev) = serde_json::from_str::<Value>(line) else {
            bad += 1;
            continue;
        };
        if let Some(folder) = ev["folder"].as_str() {
            let name = folder
                .rsplit(['/', '\\'])
                .find(|p| !p.is_empty())
                .unwrap_or("");
            ev["folder"] = json!(format!("exports/{name}"));
        }
        let mut line = ev.to_string();
        if !here.is_empty() {
            line = line.replace(escaped, ".").replace(&here, ".");
        }
        out.push_str(&line);
        out.push('\n');
    }
    Some((out, bad))
}

/// `exports/<stamp>`, or with `-2`, `-3`, ... when an export was already made this second.
fn free_folder(exports: &Path, stamp: &str) -> String {
    let taken = |name: &str| {
        exports.join(name).exists() || exports.join(format!(".partial-{name}")).exists()
    };
    if !taken(stamp) {
        return stamp.to_string();
    }
    (2..)
        .map(|k| format!("{stamp}-{k}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| stamp.to_string())
}

/// Reads and checks everything about one concept; writes nothing.
fn card(
    dir: &Path,
    id: &str,
    decisions: &BTreeMap<String, Decision>,
    stock: Option<&catalog::Index>,
) -> Result<Card> {
    let Some((round, _)) = ids::parse_concept_id(id) else {
        return Err(JdwError::new(format!("invalid concept id {id:?}")).hint("ids look like R1-02"));
    };
    let concept = concepts::load(dir, id)?;
    let decision = decisions.get(id).cloned();
    check_unchanged(dir, id, decision.as_ref())?;
    let (photos, presets) = showcase::stones_of(&concept);
    let parents = concept["parents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|p| ids::parse_concept_id(p).is_some())
        .map(|p| (p.to_string(), concepts::load(dir, p).ok()))
        .collect();
    Ok(Card {
        id: id.to_string(),
        round,
        views: server::rendered_views(dir, id),
        showcase: showcase::files_of(dir, id),
        decision,
        comments: feedback::comments_on(dir, id),
        photos: photos
            .into_iter()
            .filter(|s| ids::parse_source_id(s).is_some())
            .collect(),
        presets: presets
            .into_iter()
            .filter(|s| s.len() <= 60 && !s.contains(['\n', '|', '`']))
            .collect(),
        parents,
        components: components_of(&concept, dir.parent().unwrap_or(dir), stock),
        concept,
    })
}

/// Writes the whole package into `out`.
fn write_package(
    dir: &Path,
    out: &Path,
    p: &project::Project,
    cards: &[Card],
    used: &BTreeMap<String, Source>,
    t: &Text,
) -> Result<Vec<String>> {
    let exported: Vec<String> = cards.iter().map(|c| c.id.clone()).collect();
    let mut warnings = Vec::new();
    for card in cards {
        let cdir = out.join(&card.id);
        let rdir = ids::round_dir(dir, card.round);
        for v in &card.views {
            let f = format!("{}-{v}.png", card.id);
            fsx::copy(&rdir.join("renders").join(&f), &cdir.join(&f))?;
        }
        // Showcase images and their notes (scene, samples, how the stone is shown).
        let sdir = rdir.join("showcase");
        let mut metas = BTreeMap::new();
        for f in &card.showcase {
            fsx::copy(&sdir.join(f), &cdir.join("showcase").join(f))?;
            let meta = Path::new(f).with_extension("json");
            if sdir.join(&meta).is_file() {
                fsx::copy(&sdir.join(&meta), &cdir.join("showcase").join(&meta))?;
                if let Ok(m) = fsx::read_json::<Value>(&sdir.join(&meta)) {
                    metas.insert(f.clone(), m);
                }
            }
        }
        for (pid, parent) in &card.parents {
            if let (Some(parent), false) = (parent, exported.contains(pid)) {
                fsx::write_json(&cdir.join("parents").join(pid).join("concept.json"), parent)?;
            }
        }
        for (from, name) in card.components.iter().filter_map(|c| c.photo.as_ref()) {
            fsx::copy(from, &cdir.join("components").join(name))?;
        }
        fsx::write_json(&cdir.join("concept.json"), &card.concept)?;
        let mut md = sheet(card, used, &exported, t);
        md.push_str(&showcase_lines(card, &metas, t));
        fsx::write_atomic(&cdir.join("design.md"), md.as_bytes())?;
        if card.views.is_empty() && card.showcase.is_empty() {
            warnings.push(t.no_image.replace("{id}", &card.id));
        }
        for id in card.photos.iter().filter(|id| !used.contains_key(*id)) {
            warnings.push(format!(
                "{}: {}",
                card.id,
                t.source_missing.replace("{id}", id)
            ));
        }
    }

    // Only the sources these concepts use: original bytes, cut-out, and their index entries.
    let src = dir.join("sources");
    let mut entries = Vec::new();
    for s in used.values() {
        fsx::copy(
            &src.join(&s.file),
            &out.join("sources").join(package_photo(s)),
        )?;
        if let Some(st) = &s.stone {
            fsx::copy(&src.join(&st.cutout), &out.join("sources").join(&st.cutout))?;
        }
        let mut entry = serde_json::to_value(s)?;
        entry["package_file"] = json!(package_photo(s));
        entry["size_assumed"] = json!(s.size_assumed);
        entries.push(entry);
    }
    if !entries.is_empty() {
        fsx::write_json(
            &out.join("sources").join("index.json"),
            &json!({ "sources": entries }),
        )?;
    }
    if let Some((text, _)) = history(dir) {
        fsx::write_atomic(&out.join("history.jsonl"), text.as_bytes())?;
    }

    let mut readme = format!(
        "# {} — {}\n\n{}\n\n{} {}.\n\n| {} | {} | {} | {} |\n|---|---|---|---|\n",
        one_line(&p.title),
        t.package,
        t.notice,
        t.exported,
        clock::now(),
        t.concept,
        t.name,
        t.status,
        t.images
    );
    for card in cards {
        let _ = writeln!(
            readme,
            "| [{0}]({0}/design.md) | {1} | {2} | {3} |",
            card.id,
            one_line(card.concept["name"].as_str().unwrap_or(t.not_given)),
            status_word(card.decision.as_ref(), t),
            card.views.len() + card.showcase.len()
        );
    }
    if !warnings.is_empty() {
        let _ = writeln!(readme, "\n## {}\n", t.warnings);
        for w in &warnings {
            let _ = writeln!(readme, "- {w}");
        }
    }
    let _ = writeln!(readme, "\n{}", t.about_files);
    fsx::write_atomic(&out.join("README.md"), readme.as_bytes())?;
    Ok(warnings)
}

pub fn run(root: &Path, project_id: &str, wanted: &[String]) -> Result<Value> {
    // Ids first: nothing is read or written for a malformed one. Each concept once.
    let mut chosen: Vec<String> = Vec::new();
    for id in wanted {
        if ids::parse_concept_id(id).is_none() {
            return Err(
                JdwError::new(format!("invalid concept id {id:?}; nothing was exported"))
                    .hint("ids look like R1-02"),
            );
        }
        if !chosen.contains(id) {
            chosen.push(id.clone());
        }
    }
    let (dir, p) = project::open(root, project_id)?;
    let _lock = lock::project(&dir)?;
    let decisions = feedback::decision_records(&dir);
    if wanted.is_empty() {
        chosen = decisions
            .iter()
            .filter(|(_, d)| d.decision == "approved")
            .map(|(c, _)| c.clone())
            .collect();
    }
    if chosen.is_empty() {
        return fail("no approved concept to export; approve one in the gallery or name concepts with --concept");
    }
    let t = text_of(&p.language);
    let index = sources::load(&dir)?;
    // Photos of components come from the catalogue as it is now; without it the sheet still lists
    // what the concept recorded.
    let stock = catalog::load(root).ok();
    let cards = chosen
        .iter()
        .map(|id| card(&dir, id, &decisions, stock.as_ref()))
        .collect::<Result<Vec<Card>>>()?;
    let used: BTreeMap<String, Source> = index
        .sources
        .into_iter()
        .filter(|s| cards.iter().any(|c| c.photos.contains(&s.id)))
        .map(|s| (s.id.clone(), s))
        .collect();

    let exports = dir.join("exports");
    let name = free_folder(&exports, &clock::stamp());
    let partial: PathBuf = exports.join(format!(".partial-{name}"));
    let out = exports.join(&name);
    let written = write_package(&dir, &partial, &p, &cards, &used, t).and_then(|warnings| {
        std::fs::rename(&partial, &out)
            .map_err(|e| JdwError::new(format!("could not finish {}: {e}", out.display())))?;
        Ok(warnings)
    });
    let warnings = match written {
        Ok(w) => w,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(e);
        }
    };
    // Relative to the project: the history is copied into packages and must not carry the path of
    // the user's machine.
    project::log(
        &dir,
        "exported",
        json!({ "concepts": chosen, "folder": format!("exports/{name}") }),
    )?;
    Ok(json!({
        "folder": out,
        "concepts": chosen,
        "language": p.language,
        "warnings": warnings,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    fn write_stone(path: &Path) {
        let img = image::RgbImage::from_fn(200, 160, |x, y| {
            let (dx, dy) = ((x as f64 - 100.0) / 50.0, (y as f64 - 80.0) / 60.0);
            if dx * dx + dy * dy <= 1.0 {
                image::Rgb([30, 140, 60])
            } else {
                image::Rgb([245, 244, 240])
            }
        });
        img.save(path).unwrap();
    }

    fn concept(id: &str, material: Value, parents: Value) -> Value {
        json!({
            "id": id, "round": 1, "created": "2026-12-11T00:00:00Z",
            "name": "Lotus | one", "category": "pendant", "style": "modern", "rationale": "why",
            "complexity": "low", "preservation": "strict", "materials": ["18K gold"],
            "stone_shapes": [], "features": [], "manufacturing": [], "limitations": [],
            "parents": parents,
            "model": { "layout": "pendant", "parts": [
                { "type": "cabochon", "material": material }, { "type": "bail" } ] }
        })
    }

    /// A project with two stone sources (S1 assumed size) and three concepts: R1-01 uses the photo
    /// S1, R1-02 a preset and has R1-01 as parent, R1-03 has no stone material given.
    fn setup(name: &str, language: &str) -> (PathBuf, PathBuf) {
        let root = temp_root(name);
        let (dir, _) = project::create(&root, "Ngọc bích", language, Some("p")).unwrap();
        for (file, role) in [("a.png", "stone"), ("b.png", "stone")] {
            let photo = root.join(file);
            write_stone(&photo);
            if file == "b.png" {
                // Other bytes: another source.
                let mut img = image::open(&photo).unwrap().to_rgb8();
                img.put_pixel(0, 0, image::Rgb([1, 2, 3]));
                img.save(&photo).unwrap();
            }
            sources::add(&dir, &photo, role, None, "", None).unwrap();
        }
        let assumed = sources::Change {
            size_mm: Some([18.0, 18.0, 4.0]),
            assumed: Some(true),
            note: None,
        };
        sources::set(&dir, "S1", &assumed).unwrap();
        let mut r = project::new_round(&dir, "", None).unwrap();
        for (id, c) in [
            (
                "R1-01",
                concept("R1-01", json!({ "photo": "S1" }), json!([])),
            ),
            (
                "R1-02",
                concept("R1-02", json!("jade-lavender"), json!(["R1-01"])),
            ),
            ("R1-03", concept("R1-03", Value::Null, json!([]))),
        ] {
            fsx::write_json(&ids::concept_path(&dir, id).unwrap(), &c).unwrap();
            r.concepts.push(id.into());
        }
        project::save_round(&dir, &r).unwrap();
        (root, dir)
    }

    fn export(root: &Path, ids: &[&str]) -> Result<PathBuf> {
        let wanted: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        let v = run(root, "p", &wanted)?;
        Ok(PathBuf::from(v["folder"].as_str().unwrap()))
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_complete_package() {
        let (root, dir) = setup("export-full", "en");
        feedback::submit(
            &dir,
            br#"{"round":1,"items":[{"id":"R1-01","decision":"approve","comment":"thinner | bail"}]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("rounds/1/renders/R1-01-three-quarter.png"), b"png").unwrap();
        let sdir = dir.join("rounds/1/showcase");
        std::fs::create_dir_all(&sdir).unwrap();
        std::fs::write(sdir.join("R1-01-studio.png"), b"png").unwrap();
        fsx::write_json(
            &sdir.join("R1-01-studio.json"),
            &json!({ "scene": "studio", "samples": 256, "stone_sources": ["S1"], "simulated_stones": [] }),
        )
        .unwrap();
        std::fs::write(sdir.join("R1-01-suede-2.png"), b"png").unwrap();

        // Approved concepts by default; a repeated id is exported once.
        let out = export(&root, &[]).unwrap();
        assert_eq!(
            names(&out),
            ["R1-01", "README.md", "history.jsonl", "sources"]
        );
        let out2 = export(&root, &["R1-01", "R1-02", "R1-01"]).unwrap();
        assert_eq!(
            names(&out2),
            ["R1-01", "R1-02", "README.md", "history.jsonl", "sources"]
        );

        let md = fsx::read_string(&out.join("R1-01/design.md")).unwrap();
        for want in [
            "# R1-01 — Lotus \\| one",
            "## Decision\n\n- Status: approved\n- When: 20",
            "- How: in the gallery",
            "## Your comments\n\n- 20",
            ": thinner \\| bail",
            "### Source S1",
            "The face of the stone is your photo",
            "The rim, sides and back are reconstructed",
            "- Size: 18 × 18 mm, thick 4 mm (assumed, not measured)",
            "- Hole diameter: no hole",
            "- Cut-out confidence: ",
            "- Cut-out notes: ",
            "- Hint used: none",
            "![three-quarter](R1-01-three-quarter.png)",
            "![R1-01-studio.png](showcase/R1-01-studio.png)",
            "scene studio; 256 samples; stone from photo: S1",
            "![R1-01-suede-2.png](showcase/R1-01-suede-2.png)",
        ] {
            assert!(md.contains(want), "missing {want:?} in\n{md}");
        }
        let s1 = &sources::load(&dir).unwrap().sources[0];
        assert!(md.contains(&format!("sources/S1-{}", s1.file)));
        assert_eq!(
            fsx::read(&out.join("R1-01/concept.json")).unwrap(),
            fsx::read(&ids::concept_path(&dir, "R1-01").unwrap()).unwrap()
        );
        assert!(out.join("R1-01/showcase/R1-01-studio.json").is_file());

        // Only S1 is used: its original bytes, its cut-out and an index trimmed to it.
        assert_eq!(
            names(&out.join("sources")),
            [
                format!("S1-{}", s1.file),
                "S1-cutout.png".into(),
                "index.json".into()
            ]
        );
        assert_eq!(
            fsx::read(&out.join("sources").join(format!("S1-{}", s1.file))).unwrap(),
            fsx::read(&root.join("a.png")).unwrap()
        );
        let index: Value = fsx::read_json(&out.join("sources/index.json")).unwrap();
        assert_eq!(index["sources"].as_array().unwrap().len(), 1);
        assert_eq!(index["sources"][0]["size_assumed"], true);

        // A preset stone is said to be one; the parent's card comes along unless it is exported too.
        let md2 = fsx::read_string(&out2.join("R1-02/design.md")).unwrap();
        assert!(md2
            .contains("preset material (jade-lavender): a simulation, not a photo of your stone"));
        assert!(
            md2.contains("- Status: not decided") && md2.contains("## Your comments\n\n- none")
        );
        assert!(md2.contains("| Parents | [R1-01](../R1-01/design.md) |"));
        assert!(!out2.join("R1-02/parents").exists());
        let out3 = export(&root, &["R1-02"]).unwrap();
        let md3 = fsx::read_string(&out3.join("R1-02/design.md")).unwrap();
        assert!(md3.contains("| Parents | R1-01 ([card](parents/R1-01/concept.json)) |"));
        assert!(out3.join("R1-02/parents/R1-01/concept.json").is_file());
        // No photo stone used: no sources folder at all. No render: the README warns.
        assert!(!out3.join("sources").exists());
        let readme = fsx::read_string(&out3.join("README.md")).unwrap();
        assert!(
            readme.contains("## Warnings\n\n- R1-02 has no image"),
            "{readme}"
        );
        assert!(md3.contains("R1-02 has no image"));
        let readme = fsx::read_string(&out.join("README.md")).unwrap();
        assert!(!readme.contains("Warnings"));
        assert!(readme.contains("| [R1-01](R1-01/design.md) | Lotus \\| one | approved | 3 |"));
        assert!(readme.contains("not CAD models or manufacturing specifications"));
    }

    /// Two catalogue items (K1 with a photo) and R1-01 rewritten to use both, with one line of
    /// custom work, as `concept add` would have stored it.
    fn with_components(root: &Path, dir: &Path) {
        let photo = root.join("bead.png");
        write_stone(&photo);
        let bead = catalog::New {
            photo: Some(&photo),
            ..catalog::tests::bead("Silver | spacer")
        };
        catalog::add(root, &bead).unwrap();
        let clasp = catalog::New {
            kind: "clasp",
            size: Some("12x6"),
            ..catalog::tests::bead("Lobster clasp")
        };
        catalog::add(root, &clasp).unwrap();
        let mut c = concept("R1-01", json!({ "photo": "S1" }), json!([]));
        c["components"] = json!([
            { "item": "K1", "quantity": 2, "use": "either side of the stone", "name": "Silver | spacer",
              "kind": "bead", "material": "silver 925", "size_mm": [4.0, 4.0, 4.0] },
            { "item": "K2", "quantity": 1, "name": "Lobster clasp", "kind": "clasp",
              "material": "silver 925", "size_mm": [12.0, 6.0, 0.0] },
            { "item": "../../x", "name": "not an item" }
        ]);
        c["custom_work"] = json!(["Silver bezel\n20 x 15 mm"]);
        fsx::write_json(&ids::concept_path(dir, "R1-01").unwrap(), &c).unwrap();
    }

    #[test]
    fn the_sheet_lists_components_and_custom_work_for_the_craftsman() {
        let (root, dir) = setup("export-components", "en");
        with_components(&root, &dir);
        project::decide(&dir, "R1-01", true, "command", "").unwrap();
        // The catalogue changes after the approval: the sheet keeps what the concept recorded.
        let rename = catalog::Change {
            name: Some("Renamed"),
            retire: true,
            ..catalog::Change::default()
        };
        catalog::set(&root, "K1", &rename).unwrap();
        let out = export(&root, &["R1-01", "R1-02"]).unwrap();
        let md = fsx::read_string(&out.join("R1-01/design.md")).unwrap();
        for want in [
            "## Components from the catalogue\n\n| Item | Name | Kind | Material | Size (mm) | Quantity | Use | Photo |\n|---|---|---|---|---|---|---|---|\n",
            "| K1 | Silver \\| spacer | bead | silver 925 | 4 | 2 | either side of the stone | [K1.png](components/K1.png) |\n",
            "| K2 | Lobster clasp | clasp | silver 925 | 12 × 6 | 1 | — | — |\n\n",
            "## Custom work (to be made for this design)\n\n- Silver bezel 20 x 15 mm\n",
        ] {
            assert!(md.contains(want), "{want:?} in\n{md}");
        }
        assert_eq!(
            md.matches("\n| K").count(),
            2,
            "an entry without an item id is left out"
        );
        assert!(!md.contains("Renamed") && !md.contains("not an item"));
        assert_eq!(names(&out.join("R1-01/components")), ["K1.png"]);
        assert_eq!(
            fsx::read(&out.join("R1-01/components/K1.png")).unwrap(),
            fsx::read(&root.join("bead.png")).unwrap()
        );
        let none = fsx::read_string(&out.join("R1-02/design.md")).unwrap();
        assert!(none.contains("## Components from the catalogue\n\nNo catalogue components were recorded for this design.\n"));
        assert!(none.contains("## Custom work (to be made for this design)\n\nNone recorded.\n"));
        assert!(!out.join("R1-02/components").exists());

        // A photo that is gone, then a catalogue that cannot be read: the export still succeeds.
        std::fs::remove_file(root.join("catalog/photos/K1.png")).unwrap();
        let out = export(&root, &["R1-01"]).unwrap();
        let md = fsx::read_string(&out.join("R1-01/design.md")).unwrap();
        assert!(
            md.contains("| either side of the stone | no longer in the catalogue |"),
            "{md}"
        );
        assert!(!out.join("R1-01/components").exists());
        std::fs::write(root.join("catalog/index.json"), "{ damaged").unwrap();
        let out = export(&root, &["R1-01"]).unwrap();
        let md = fsx::read_string(&out.join("R1-01/design.md")).unwrap();
        assert!(md.contains("| K1 | Silver \\| spacer | bead |"), "{md}");
    }

    #[test]
    fn a_vietnamese_sheet_lists_components_in_vietnamese() {
        let (root, dir) = setup("export-components-vi", "vi");
        with_components(&root, &dir);
        let out = export(&root, &["R1-01", "R1-02"]).unwrap();
        let md = fsx::read_string(&out.join("R1-01/design.md")).unwrap();
        for want in [
            "## Linh kiện có sẵn trong danh mục\n\n| Mã | Tên | Loại | Chất liệu | Kích thước (mm) | Số lượng | Dùng cho | Ảnh |",
            "| K1 | Silver \\| spacer | hạt | silver 925 | 4 | 2 |",
            "| K2 | Lobster clasp | khóa |",
            "## Phần phải làm riêng cho thiết kế này\n\n- Silver bezel 20 x 15 mm",
        ] {
            assert!(md.contains(want), "{want:?} in\n{md}");
        }
        let none = fsx::read_string(&out.join("R1-02/design.md")).unwrap();
        assert!(none.contains("Thiết kế này chưa ghi linh kiện nào từ danh mục."));
        assert!(none.contains("Chưa ghi phần nào."));
    }

    #[test]
    fn a_vietnamese_package_has_no_english_labels() {
        let (root, dir) = setup("export-vi", "vi");
        feedback::submit(
            &dir,
            "{\"round\":1,\"items\":[{\"id\":\"R1-01\",\"decision\":\"approve\",\"comment\":\"mỏng hơn\"}]}".as_bytes(),
        )
        .unwrap();
        feedback::decide_by_command(&dir, "R1-02", false, "", false).unwrap();
        std::fs::write(dir.join("rounds/1/renders/R1-01-front.png"), b"png").unwrap();
        let out = export(&root, &["R1-01", "R1-02", "R1-03"]).unwrap();
        let readme = fsx::read_string(&out.join("README.md")).unwrap();
        assert!(readme
            .starts_with("# Ngọc bích — bộ hồ sơ thiết kế\n\nĐây là hình ảnh thiết kế ý tưởng"));
        assert!(readme.contains("| Thiết kế | Tên | Trạng thái | Hình ảnh |"));
        assert!(readme.contains("| đã duyệt |") && readme.contains("| đã từ chối |"));
        assert!(readme.contains("| chưa quyết định |"));
        assert!(readme.contains("## Cảnh báo\n\n- R1-02 chưa có hình ảnh"));
        let md = fsx::read_string(&out.join("R1-01/design.md")).unwrap();
        for want in [
            "> Thiết kế ý tưởng, không phải bản đặc tả sản xuất.",
            "| Độ phức tạp | thấp |",
            "| Giữ nguyên viên đá | nghiêm ngặt |",
            "## Quyết định\n\n- Trạng thái: đã duyệt",
            "- Cách thực hiện: trong thư viện thiết kế",
            ": mỏng hơn",
            "## Viên đá\n\n### Nguồn S1",
            "Mặt viên đá là ảnh của bạn",
            "Viền, cạnh bên và mặt sau được dựng lại",
            "- Kích thước: 18 × 18 mm, dày 4 mm (giả định, chưa đo)",
            "## Mô hình (kích thước mm, tham khảo)",
            "### Bản dựng nháp",
        ] {
            assert!(md.contains(want), "missing {want:?} in\n{md}");
        }
        let md2 = fsx::read_string(&out.join("R1-02/design.md")).unwrap();
        assert!(md2.contains("- Cách thực hiện: bằng lệnh"));
        assert!(md2.contains("Viên đá này là vật liệu có sẵn (jade-lavender)"));
        // No English heading, label or status word is left in any of the texts.
        let model = "```json";
        for text in [&readme, &md, &md2] {
            let prose = text.split(model).next().unwrap();
            for en in [
                EN.package,
                EN.exported,
                EN.status,
                EN.images,
                EN.warnings,
                EN.sheet_notice,
                EN.category,
                EN.style,
                EN.complexity,
                EN.preservation,
                EN.parents,
                EN.decision,
                EN.approved,
                EN.rejected,
                EN.not_decided,
                EN.when,
                EN.by_gallery,
                EN.comments,
                EN.rationale,
                EN.materials,
                EN.stone_shapes,
                EN.features,
                EN.construction,
                EN.limitations,
                EN.original_photo,
                EN.size,
                EN.assumed,
                EN.measured,
                EN.hole,
                EN.confidence,
                EN.cutout_notes,
                EN.hint,
                EN.draft_renders,
                EN.showcase,
                "Stone",
                "Source",
                "Concept",
                "Name",
                "none",
                "Note",
                "conceptual",
                "photo",
            ] {
                assert!(!prose.contains(en), "English {en:?} in\n{prose}");
            }
        }
        // The keys and values of concept.json stay as they are.
        assert_eq!(
            fsx::read(&out.join("R1-01/concept.json")).unwrap(),
            fsx::read(&ids::concept_path(&dir, "R1-01").unwrap()).unwrap()
        );
        assert_eq!(
            cutout_note("the cut-out is a copy scaled from 3000 to 1024 px", &VI),
            "ảnh tách nền là bản thu nhỏ từ 3000 xuống 1024 px"
        );
        assert_eq!(cutout_note("something new", &VI), "something new");
        // Every cut-out note of the segmentation has a translation.
        let segment = include_str!("segment.rs");
        for (en, _) in VI.cutout_note_table {
            assert!(segment.contains(en.trim_end()), "{en}");
        }
    }

    #[test]
    fn a_tampered_index_copies_nothing_from_outside() {
        let (root, dir) = setup("export-tampered", "en");
        std::fs::write(root.join("secret.txt"), b"secret").unwrap();
        let f = dir.join("sources/index.json");
        let good = fsx::read_string(&f).unwrap();
        let file = sources::load(&dir).unwrap().sources[0].file.clone();
        for bad in [
            good.replace(&file, "../../secret.txt"),
            good.replace("\"S1\"", "\"../../x\""),
            good.replace("S1-cutout.png", "../../secret.txt"),
        ] {
            std::fs::write(&f, bad).unwrap();
            let e = export(&root, &["R1-01"]).unwrap_err();
            assert!(
                e.message.contains("index.json is not valid"),
                "{}",
                e.message
            );
            assert!(!dir.join("exports").exists());
            assert_eq!(names(&root), ["a.png", "b.png", "p", "secret.txt"]);
        }
    }

    #[test]
    fn ids_are_checked_first_and_a_failure_leaves_no_folder() {
        let (root, dir) = setup("export-ids", "en");
        for bad in ["../x", "R1-1", "R0-01", "x"] {
            let e = export(&root, &["R1-01", bad]).unwrap_err();
            assert!(e.message.contains("invalid concept id"), "{}", e.message);
        }
        assert!(export(&root, &["R1-01", "R1-99"])
            .unwrap_err()
            .message
            .contains("no concept R1-99"));
        assert!(export(&root, &[])
            .unwrap_err()
            .message
            .contains("no approved concept"));
        assert!(!dir.join("exports").exists());
        // An image that cannot be copied fails the export and removes what was written.
        std::fs::write(dir.join("rounds/1/renders/R1-01-front.png"), b"png").unwrap();
        std::fs::create_dir_all(dir.join("rounds/1/showcase/R1-01-studio.png")).unwrap();
        assert!(export(&root, &["R1-01"]).is_err());
        assert!(names(&dir.join("exports")).is_empty());
        assert!(!fsx::read_string(&dir.join("events.jsonl"))
            .unwrap()
            .contains("exported"));
    }

    #[test]
    fn two_exports_in_one_second_and_a_history_without_absolute_paths() {
        let (root, dir) = setup("export-twice", "en");
        // An export event as 0.2.0 logged it.
        let old = dir.join("exports").join("20261124-184501");
        project::log(
            &dir,
            "exported",
            json!({ "concepts": ["R1-01"], "folder": old }),
        )
        .unwrap();
        fsx::append_line(&dir.join("events.jsonl"), "not json").unwrap();
        let mut made = Vec::new();
        for _ in 0..3 {
            made.push(export(&root, &["R1-01"]).unwrap());
        }
        let exports = names(&dir.join("exports"));
        assert_eq!(exports.len(), 3);
        assert!(exports.iter().any(|n| n.ends_with("-2")), "{exports:?}");
        assert!(exports.iter().all(|n| !n.starts_with('.')));
        let here = dir.display().to_string();
        let history = fsx::read_string(&made[2].join("history.jsonl")).unwrap();
        assert!(!history.contains(&here) && !history.contains(&root.display().to_string()));
        assert!(history.contains("\"folder\":\"exports/20261124-184501\""));
        assert!(!history.contains("not json"));
        assert!(history
            .lines()
            .all(|l| serde_json::from_str::<Value>(l).is_ok()));
        // The new event is relative in the project's own log too.
        let log = fsx::read_string(&dir.join("events.jsonl")).unwrap();
        let last = log.lines().last().unwrap();
        assert!(
            last.contains("\"kind\":\"exported\"") && !last.contains(&here),
            "{last}"
        );
        let name = made[2].file_name().unwrap().to_string_lossy().to_string();
        assert!(
            last.contains(&format!("\"folder\":\"exports/{name}\"")),
            "{last}"
        );
    }

    #[test]
    fn a_concept_changed_after_its_approval_is_refused() {
        let (root, dir) = setup("export-hash", "en");
        let c = concepts::load(&dir, "R1-01").unwrap();
        // Approved the way the gallery does it: the decision records the fingerprint export compares.
        project::decide(&dir, "R1-01", true, "gallery", "").unwrap();
        export(&root, &[]).unwrap();
        let mut edited = c.clone();
        edited["materials"] = json!(["platinum"]);
        fsx::write_json(&ids::concept_path(&dir, "R1-01").unwrap(), &edited).unwrap();
        let before = names(&dir.join("exports"));
        let e = export(&root, &["R1-02", "R1-01"]).unwrap_err();
        assert!(
            e.message.contains("R1-01 changed after it was approved"),
            "{}",
            e.message
        );
        assert_eq!(names(&dir.join("exports")), before);
        // An approval without a hash (0.2.0) exports as before.
        project::log(
            &dir,
            "decision",
            json!({ "concept": "R1-03", "decision": "approved", "by": "gallery", "note": "" }),
        )
        .unwrap();
        export(&root, &["R1-03"]).unwrap();
    }
}

// Gallery: browse rounds, inspect and compare concepts, shortlist, approve, reject, comment, and
// send it all to Claude. Every text from a file is set with textContent, never as HTML.
//
// The first part is logic without the page (exported for the node tests); the page starts at the
// end of the file, only in a browser.

export const LIMITS = { comment: 2000, note: 5000 };

/** Where the unsent marks of a round are kept. `created` tells two projects with the same id apart. */
export function draftKey(project, round) {
  return `jdw:${project.id}:${project.created}:${round}`;
}

export const emptyDraft = () => ({ items: {}, note: '' });

const isBusy = (c, scene) => (c.photos ?? []).some((p) => p.scene === scene && p.busy);

/**
 * A stored draft made safe for the round's concepts: marks on designs that are not in the round are
 * dropped, a decision the project no longer accepts is cleared, texts are cut to their limits.
 * Drafts of earlier versions (`selected`, no `scenes`) are read.
 */
export function pruneDraft(raw, concepts) {
  const out = emptyDraft();
  if (!raw || typeof raw !== 'object') return out;
  if (typeof raw.note === 'string') out.note = raw.note.slice(0, LIMITS.note);
  const items = raw.items && typeof raw.items === 'object' ? raw.items : {};
  for (const c of concepts ?? []) {
    const it = Object.hasOwn(items, c.id) ? items[c.id] : null;
    if (!it || typeof it !== 'object') continue;
    let decision = it.decision === 'approve' || it.decision === 'reject' ? it.decision : null;
    // An approval is final, and a second rejection would only repeat the first.
    if (c.decision === 'approved') decision = null;
    if (c.decision === 'rejected' && decision === 'reject') decision = null;
    out.items[c.id] = {
      shortlist: Boolean(it.shortlist ?? it.selected),
      decision,
      comment: typeof it.comment === 'string' ? it.comment.slice(0, LIMITS.comment) : '',
      scenes: (Array.isArray(it.scenes) ? it.scenes : []).filter((s) => (c.scenes ?? []).includes(s) && !isBusy(c, s)),
    };
  }
  return out;
}

/** What a draft would send: counts per kind, and `total` (0 means there is nothing to send). */
export function draftCounts(draft) {
  const items = Object.values(draft?.items ?? {});
  const n = {
    shortlist: items.filter((i) => i.shortlist).length,
    approve: items.filter((i) => i.decision === 'approve').length,
    reject: items.filter((i) => i.decision === 'reject').length,
    comments: items.filter((i) => (i.comment ?? '').trim()).length,
    photos: items.reduce((sum, i) => sum + (i.scenes?.length ?? 0), 0),
    note: (draft?.note ?? '').trim() ? 1 : 0,
  };
  n.total = n.shortlist + n.approve + n.reject + n.comments + n.photos + n.note;
  return n;
}

/** The body of POST /api/feedback, or null when the draft holds nothing (never send an empty one). */
export function feedbackBody(round, draft) {
  const items = Object.entries(draft?.items ?? {})
    .filter(([, i]) => i.shortlist || i.decision || (i.comment ?? '').trim() || i.scenes?.length)
    .map(([id, i]) => ({
      id,
      selected: Boolean(i.shortlist), // the server and Claude know a shortlist as "selected"
      decision: i.decision ?? undefined,
      comment: (i.comment ?? '').trim(),
      showcase: i.scenes?.length ? [...i.scenes] : undefined,
    }));
  const note = (draft?.note ?? '').trim();
  if (round == null || (!items.length && !note)) return null;
  return { round, items, note };
}

/** The round to open: the latest that has designs, else the latest. */
export function openingRound(rounds) {
  const list = rounds ?? [];
  const withDesigns = list.filter((r) => r.concepts?.length);
  return (withDesigns.at(-1) ?? list.at(-1))?.n ?? null;
}

/** 'designs' when Claude added or removed designs, 'state' for any other change, else null. */
export function revisionChange(shown, now) {
  if (!shown || !now) return null;
  if (shown.concepts !== now.concepts) return 'designs';
  return ['rounds', 'events', 'last_event'].some((k) => shown[k] !== now[k]) ? 'state' : null;
}

/**
 * What to disclose under an image of a design: `kind` is 'photo' (a stone shows the user's photo),
 * 'simulated' (preset stones only) or 'none' (no stone). `meta` is the record written with a
 * product photo; without it the design's own stones are used.
 */
export function disclosure(concept, meta) {
  const known = meta && (meta.preservation === 'strict' || meta.preservation === 'creative');
  const sources = (known ? meta.stone_sources : concept?.stone_sources) ?? [];
  const simulated = (known ? meta.simulated_stones : concept?.simulated_stones) ?? [];
  const kind = sources.length ? 'photo' : simulated.length || known ? 'simulated' : 'none';
  return { kind, sources: [...sources], mixed: kind === 'photo' && simulated.length > 0 };
}

const T = {
  en: {
    eyebrow: 'Design gallery', assumed: 'assumed size', sources: 'Your stones and references', show: 'Show', all: 'All',
    shortlisted: 'Shortlisted', approved: 'Approved', rejected: 'Rejected', compare: 'Compare',
    note: 'Note for the whole round', notePlaceholder: 'e.g. warmer gold, fewer petals, more traditional',
    send: 'Send to Claude', sending: 'Sending…', comment: 'Comment', round: 'Round', rounds: 'Rounds', shortlist: 'Shortlist',
    approveFinal: 'Approve (final)', reject: 'Reject', notRendered: 'Not rendered yet', addComment: 'Comment…', view3d: '3D', showcase: 'Product photo',
    rationale: 'Why this design', features: 'Distinctive features', materials: 'Materials',
    stoneShapes: 'Stone shapes', manufacturing: 'Construction notes (conceptual)', limitations: 'Limitations',
    parents: 'Based on', complexity: 'complexity', originalStone: 'original photo',
    close: 'Close', openDesign: (name) => `Open ${name}`, enlarge: (id) => `Enlarge ${id}`, enlarged: 'Enlarged image',
    legend: 'Shortlist tells Claude which designs to develop further. Approve is final once sent. Reject can still be overturned by approving later. The Compare tick is only for you and is never sent.',
    nothing: 'Shortlist, approve, reject or comment on a design first.', nothingYet: 'Nothing to send yet.',
    noConcepts: 'No designs in this round yet.', noMatch: 'No design in this round matches this filter.', showAll: 'Show all designs',
    summary: (n) => `${n.shortlist} shortlisted · ${n.approve} to approve · ${n.reject} to reject · ${n.comments} comments · ${n.photos} photos${n.note ? ' · round note' : ''}`,
    waiting: (n) => `${n} feedback waiting for Claude: go back to Claude Code and type any message (for example "done").`,
    waitingShort: 'Sent. Now go back to Claude Code and type any message.',
    received: 'Claude received your feedback.',
    newDesigns: 'New designs available', showNew: 'Show', newKeeps: 'Your unsent marks are kept.',
    unsentRound: 'unsent feedback',
    lastSent: 'Sent', sentShortlisted: 'shortlisted', sentWaiting: 'waiting for Claude', lastNote: 'Last note sent',
    toApprove: 'Approve on send', toReject: 'Reject on send',
    rejectedHint: 'Rejected. You can still approve it.',
    approvedHint: 'Approved: this is final. To change it, ask Claude to refine it into a new design.',
    confirmTitle: 'Approve for good?',
    confirmText: (n) => (n === 1 ? 'You are approving this design:' : `You are approving these ${n} designs:`),
    confirmWarn: 'An approval cannot be changed afterwards. An approved design can only be refined into a new design.',
    confirmYes: 'Approve and send', confirmNo: 'Go back',
    limitReached: (n) => `This text is at its limit of ${n} characters.`,
    captions: {
      photoShot: (ids) => `Conceptual image. The face of the stone shows the pixels of your photo (${ids}); its rim, sides, back and the lighting are reconstructed.`,
      photoModel: (ids) => `Conceptual 3D preview. The face of the stone shows your photo (${ids}); its rim, sides, back and the lighting are reconstructed.`,
      mixed: 'The other stones are simulated.',
      simulated: 'Conceptual image. The stone is simulated from a material preset, not taken from a photo.',
      none: 'Conceptual image, not a manufacturing drawing.',
    },
    errors: {
      offline: 'The gallery is not running any more. Ask Claude to open the gallery again, then reload this page. Your unsent marks are kept.',
      server: 'The gallery answered with an error. Reload this page; if it stays, tell Claude.',
      project_unreadable: 'The project could not be read. Reload this page; if it stays, tell Claude.',
      refused: 'The gallery refused this feedback. Reload this page and try again.',
      too_large: 'This feedback is too large to send. Shorten the comments or the note.',
      note_too_long: 'The round note is too long (5000 characters at most).',
      comment_too_long: 'A comment is too long (2000 characters at most).',
      unknown_concept: 'A design in this feedback is no longer in this round. The page was reloaded: check and send again.',
      unknown_round: 'This round no longer exists. The page was reloaded.',
      approval_final: 'A design you rejected is already approved, and an approval is final. The page was reloaded: check and send again.',
      photo_busy: 'A photo you asked for is already on its way. The page was reloaded: check and send again.',
      invalid_scene: 'A scene you picked does not suit that design. The page was reloaded: check and send again.',
      retry: 'Two sends collided. Press Send again.',
      unknown: 'Something went wrong.',
    },
    photos: 'Photos', productPhotos: 'Product photos', photosHint: 'Pick scenes, close this and press Send to Claude. About 2 minutes per photo. Asking for a photo does not shortlist or approve the design.',
    photosLimit: (n) => `At most ${n} photos at a time.`, photosDropped: 'A photo you picked is already on its way, so it was left out.',
    scenes: { studio: 'Studio', 'bokeh-blue': 'Blue bokeh', 'bokeh-warm': 'Warm bokeh', suede: 'Suede', wrist: 'On a wrist' },
    photoStates: { unsent: 'not sent yet', undelivered: 'waiting: write anything to Claude to start', waiting: 'Claude has it, waiting to be rendered', rendering: 'being rendered', done: 'done', failed: 'failed', interrupted: 'the render was interrupted; pick the scene again to retry' },
    photoShort: { waiting: 'waiting', rendering: 'rendering', failed: 'failed', unsent: 'to send' },
    final: 'Approved (final)', requestLabel: 'Request', compareHint: 'Tick Compare on 2 to 4 designs.',
    views: { 'three-quarter': '3/4', front: 'Front', side: 'Side', back: 'Back', top: 'Top', whole: 'Whole piece' },
    levels: { low: 'low', medium: 'medium', high: 'high' },
    roles: { stone: 'stone', structure: 'structure ref.', style: 'style ref.', material: 'material ref.', element: 'element ref.', design: 'earlier design' },
  },
  vi: {
    eyebrow: 'Thư viện thiết kế', assumed: 'kích thước giả định', sources: 'Đá và ảnh tham khảo của bạn', show: 'Hiện', all: 'Tất cả',
    shortlisted: 'Đã chọn lọc', approved: 'Đã duyệt', rejected: 'Đã loại', compare: 'So sánh',
    note: 'Ghi chú chung cho vòng này', notePlaceholder: 'ví dụ: vàng ấm hơn, ít cánh hơn, truyền thống hơn',
    send: 'Gửi cho Claude', sending: 'Đang gửi…', comment: 'Nhận xét', round: 'Vòng', rounds: 'Các vòng', shortlist: 'Chọn lọc',
    approveFinal: 'Duyệt (cố định)', reject: 'Loại', notRendered: 'Chưa có ảnh', addComment: 'Nhận xét…', view3d: '3D', showcase: 'Ảnh sản phẩm',
    rationale: 'Ý tưởng', features: 'Điểm nổi bật', materials: 'Chất liệu', stoneShapes: 'Dáng đá',
    manufacturing: 'Ghi chú chế tác (ý tưởng)', limitations: 'Giới hạn', parents: 'Dựa trên',
    complexity: 'độ phức tạp', originalStone: 'ảnh gốc',
    close: 'Đóng', openDesign: (name) => `Mở ${name}`, enlarge: (id) => `Phóng to ${id}`, enlarged: 'Ảnh phóng to',
    legend: 'Chọn lọc: báo cho Claude những mẫu bạn muốn phát triển tiếp. Duyệt là cố định sau khi gửi. Loại vẫn có thể đổi lại bằng cách duyệt sau. Ô So sánh chỉ để bạn xem, không gửi đi.',
    nothing: 'Hãy chọn lọc, duyệt, loại hoặc nhận xét ít nhất một mẫu.', nothingYet: 'Chưa có gì để gửi.',
    noConcepts: 'Vòng này chưa có mẫu.', noMatch: 'Không có mẫu nào trong vòng này khớp với bộ lọc.', showAll: 'Hiện tất cả mẫu',
    summary: (n) => `${n.shortlist} chọn lọc · ${n.approve} sẽ duyệt · ${n.reject} sẽ loại · ${n.comments} nhận xét · ${n.photos} ảnh${n.note ? ' · ghi chú vòng' : ''}`,
    waiting: (n) => `${n} phản hồi đang chờ Claude: quay lại Claude Code và gõ một tin nhắn bất kỳ (ví dụ "xong").`,
    waitingShort: 'Đã gửi. Giờ hãy quay lại Claude Code và gõ một tin nhắn bất kỳ.',
    received: 'Claude đã nhận phản hồi của bạn.',
    newDesigns: 'Có mẫu thiết kế mới', showNew: 'Xem', newKeeps: 'Các đánh dấu chưa gửi vẫn được giữ.',
    unsentRound: 'có phản hồi chưa gửi',
    lastSent: 'Đã gửi', sentShortlisted: 'chọn lọc', sentWaiting: 'đang chờ Claude', lastNote: 'Ghi chú đã gửi gần nhất',
    toApprove: 'Sẽ duyệt khi gửi', toReject: 'Sẽ loại khi gửi',
    rejectedHint: 'Đã loại. Bạn vẫn có thể duyệt mẫu này.',
    approvedHint: 'Đã duyệt: không thể thay đổi. Muốn sửa, hãy nhờ Claude phát triển thành một mẫu mới.',
    confirmTitle: 'Duyệt chính thức?',
    confirmText: (n) => (n === 1 ? 'Bạn đang duyệt mẫu này:' : `Bạn đang duyệt ${n} mẫu này:`),
    confirmWarn: 'Sau khi duyệt sẽ không thể thay đổi. Mẫu đã duyệt chỉ có thể được phát triển thành một mẫu mới.',
    confirmYes: 'Duyệt và gửi', confirmNo: 'Quay lại',
    limitReached: (n) => `Nội dung đã đạt giới hạn ${n} ký tự.`,
    captions: {
      photoShot: (ids) => `Ảnh minh hoạ ý tưởng. Mặt đá dùng đúng điểm ảnh từ ảnh của bạn (${ids}); viền, cạnh, mặt sau và ánh sáng được dựng lại.`,
      photoModel: (ids) => `Mô hình 3D minh hoạ ý tưởng. Mặt đá dùng ảnh của bạn (${ids}); viền, cạnh, mặt sau và ánh sáng được dựng lại.`,
      mixed: 'Các viên đá khác là mô phỏng.',
      simulated: 'Ảnh minh hoạ ý tưởng. Viên đá được mô phỏng từ chất liệu mẫu, không lấy từ ảnh.',
      none: 'Ảnh minh hoạ ý tưởng, không phải bản vẽ chế tác.',
    },
    errors: {
      offline: 'Thư viện không còn chạy. Hãy nhờ Claude mở lại thư viện rồi tải lại trang này. Các đánh dấu chưa gửi vẫn được giữ.',
      server: 'Thư viện trả về lỗi. Hãy tải lại trang; nếu vẫn lỗi, hãy báo cho Claude.',
      project_unreadable: 'Không đọc được dự án. Hãy tải lại trang; nếu vẫn lỗi, hãy báo cho Claude.',
      refused: 'Thư viện từ chối phản hồi này. Hãy tải lại trang và thử lại.',
      too_large: 'Phản hồi quá lớn để gửi. Hãy rút ngắn nhận xét hoặc ghi chú.',
      note_too_long: 'Ghi chú vòng quá dài (tối đa 5000 ký tự).',
      comment_too_long: 'Có nhận xét quá dài (tối đa 2000 ký tự).',
      unknown_concept: 'Một mẫu trong phản hồi không còn thuộc vòng này. Trang đã được tải lại: hãy kiểm tra và gửi lại.',
      unknown_round: 'Vòng này không còn tồn tại. Trang đã được tải lại.',
      approval_final: 'Một mẫu bạn loại đã được duyệt, và duyệt là cố định. Trang đã được tải lại: hãy kiểm tra và gửi lại.',
      photo_busy: 'Một ảnh bạn yêu cầu đang được thực hiện. Trang đã được tải lại: hãy kiểm tra và gửi lại.',
      invalid_scene: 'Một bối cảnh bạn chọn không hợp với mẫu đó. Trang đã được tải lại: hãy kiểm tra và gửi lại.',
      retry: 'Hai lần gửi trùng nhau. Hãy bấm Gửi lại.',
      unknown: 'Đã có lỗi xảy ra.',
    },
    photos: 'Ảnh sản phẩm', productPhotos: 'Ảnh sản phẩm', photosHint: 'Chọn bối cảnh, đóng cửa sổ này rồi bấm Gửi cho Claude. Khoảng 2 phút mỗi ảnh. Yêu cầu ảnh không có nghĩa là chọn lọc hay duyệt mẫu.',
    photosLimit: (n) => `Mỗi lần tối đa ${n} ảnh.`, photosDropped: 'Một ảnh bạn chọn đang được thực hiện nên đã được bỏ ra.',
    scenes: { studio: 'Studio', 'bokeh-blue': 'Nền mờ xanh', 'bokeh-warm': 'Nền mờ ấm', suede: 'Nền da lộn', wrist: 'Trên cổ tay' },
    photoStates: { unsent: 'chưa gửi', undelivered: 'đang chờ: nhắn Claude bất kỳ để bắt đầu', waiting: 'Claude đã nhận, đang chờ dựng', rendering: 'đang dựng ảnh', done: 'xong', failed: 'lỗi', interrupted: 'việc dựng ảnh bị gián đoạn; chọn lại bối cảnh để thử lại' },
    photoShort: { waiting: 'đang chờ', rendering: 'đang dựng', failed: 'lỗi', unsent: 'chưa gửi' },
    final: 'Đã duyệt (cố định)', requestLabel: 'Yêu cầu', compareHint: 'Đánh dấu So sánh ở 2 đến 4 mẫu.',
    views: { 'three-quarter': '3/4', front: 'Chính diện', side: 'Bên', back: 'Sau', top: 'Trên', whole: 'Toàn bộ' },
    levels: { low: 'thấp', medium: 'trung bình', high: 'cao' },
    roles: { stone: 'đá', structure: 'tham khảo kết cấu', style: 'tham khảo phong cách', material: 'tham khảo chất liệu', element: 'tham khảo chi tiết', design: 'mẫu trước' },
  },
};

/** Server error codes that share one message. */
const ERROR_ALIAS = {
  invalid_json: 'refused', design_duplicate: 'refused', invalid_feedback: 'refused', invalid_decision: 'refused', not_found: 'refused',
  empty_feedback: 'nothing', too_many_photos: 'photosLimit', photo_duplicate: 'photo_busy',
};

/** The message for an error code in a language; `detail` (English, from the server) only for codes nobody translated. */
export function errorText(language, code, detail, maxPhotos = 8) {
  const L = T[language] ?? T.en;
  const k = ERROR_ALIAS[code] ?? code;
  if (k === 'nothing') return L.nothing;
  if (k === 'photosLimit') return L.photosLimit(maxPhotos);
  if (L.errors[k] && k !== 'unknown') return L.errors[k];
  return detail ? `${L.errors.unknown} (${detail})` : L.errors.unknown;
}

/** The caption under an image of a design. `shot` is true for a product photo, false for the model. */
export function captionText(language, d, shot) {
  const C = (T[language] ?? T.en).captions;
  if (d.kind === 'photo') {
    const main = (shot ? C.photoShot : C.photoModel)(d.sources.join(', '));
    return d.mixed ? `${main} ${C.mixed}` : main;
  }
  return d.kind === 'simulated' ? C.simulated : C.none;
}

// ---------------------------------------------------------------------------------------------
// The page

const $ = (s) => document.querySelector(s);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') e.className = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null) e.append(k);
  return e;
};

let data = null;
let lang = 'en';
let roundN = null;
let filter = 'all';
let draft = emptyDraft();
let compare = new Set(); // designs ticked for Compare: only on this page, never sent
let sending = false; // from Send until the page shows the answer: the poll keeps out
const status = { offline: false, pending: 0, received: false, fresh: false };

class ApiError extends Error {
  constructor(code, detail) {
    super(detail ?? code);
    this.code = code;
    this.detail = detail;
  }
}

/** GET or POST returning JSON; throws ApiError with `offline`, a server code, or `server`. */
async function api(path, init) {
  let res;
  try { res = await fetch(path, init); } catch { throw new ApiError('offline'); }
  let body = null;
  try { body = await res.json(); } catch { /* not JSON */ }
  if (!res.ok || body == null) throw new ApiError(body?.code ?? 'server', body?.error);
  return body;
}

const t = (k) => T[lang][k] ?? T.en[k] ?? k;
const errText = (e) => errorText(lang, e?.code ?? 'unknown', e?.detail, data?.max_photos);
const key = () => draftKey(data.project, roundN);
const round = () => data.rounds.find((r) => r.n === roundN);
const item = (id) => (draft.items[id] ??= { shortlist: false, decision: null, comment: '', scenes: [] });
const photoCount = () => draftCounts(draft).photos;
const finalDecision = (c) => c.decision; // from the project's events
const meta = (c) => [c.category, c.style, c.complexity && (lang === 'vi' ? `${t('complexity')} ${T[lang].levels[c.complexity] ?? c.complexity}` : `${c.complexity} ${t('complexity')}`)].filter(Boolean).join(' · ');
const title = (c) => (c.name ? `${c.id} · ${c.name}` : c.id);

function readDraft(k, concepts) {
  let raw = null;
  try { raw = JSON.parse(localStorage.getItem(k)); } catch { /* damaged or no storage: start empty */ }
  return pruneDraft(raw, concepts);
}

function saveDraft() {
  if (sending) return; // what was sent must not come back
  try {
    if (draftCounts(draft).total) localStorage.setItem(key(), JSON.stringify(draft));
    else localStorage.removeItem(key());
  } catch { /* storage full or refused: the marks stay on the page */ }
  updateSummary();
  renderRounds();
}

function loadDraft() {
  draft = roundN == null ? emptyDraft() : readDraft(key(), round()?.concepts);
  $('#note').value = draft.note;
}

function toast(msg, error = false) {
  const tEl = $('#toast');
  tEl.textContent = msg;
  tEl.className = error ? 'toast error' : 'toast';
  tEl.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { tEl.hidden = true; }, error ? 12000 : 6000);
}

function translateStatic() {
  document.documentElement.lang = lang;
  document.querySelectorAll('[data-t]').forEach((n) => { n.textContent = t(n.dataset.t); });
  document.querySelectorAll('[data-tp]').forEach((n) => { n.placeholder = t(n.dataset.tp); });
  document.querySelectorAll('[data-ta]').forEach((n) => { n.setAttribute(n.tagName === 'IMG' ? 'alt' : 'aria-label', t(n.dataset.ta)); });
}

/** Runs a re-render and puts the focus back on the control with the same role in the same box. */
function keepFocus(scope, render) {
  const a = document.activeElement;
  const act = a?.dataset?.act;
  const id = a?.closest?.('[data-id]')?.dataset.id;
  const pos = a?.tagName === 'TEXTAREA' ? [a.selectionStart, a.selectionEnd] : null;
  render();
  if (!act) return;
  const box = id ? document.querySelector(`${scope} [data-id="${CSS.escape(id)}"]`) : document.querySelector(scope);
  const next = box?.querySelector(`[data-act="${act}"]`);
  if (!next || next === document.activeElement) return;
  next.focus({ preventScroll: true });
  if (pos && next.setSelectionRange) next.setSelectionRange(...pos);
}

// --- status banner: feedback waiting for Claude, new designs, a stopped gallery ---------------

function renderStatus() {
  const rows = [];
  if (status.offline) rows.push(['error', t('errors').offline]);
  if (status.pending > 0) rows.push(['wait', T[lang].waiting(status.pending)]);
  else if (status.received) rows.push(['ok', t('received')]);
  if (status.fresh) rows.push(['new', `${t('newDesigns')}.${draftCounts(draft).total ? ` ${t('newKeeps')}` : ''}`, t('showNew')]);
  const box = $('#status');
  const sig = JSON.stringify(rows);
  if (box.dataset.sig === sig) return; // unchanged: do not announce it again
  box.dataset.sig = sig;
  box.hidden = rows.length === 0;
  box.replaceChildren(...rows.map(([cls, text, action]) => el('p', { class: `banner ${cls}` },
    el('span', {}, text),
    action ? el('button', { class: 'btn', id: 'show-new', onclick: showNewDesigns }, action) : null)));
}

function setPending(n) {
  if (status.pending > 0 && n === 0) {
    status.received = true;
    clearTimeout(setPending.timer);
    setPending.timer = setTimeout(() => { status.received = false; renderStatus(); }, 10000);
  }
  if (n > 0) status.received = false;
  status.pending = n;
  renderStatus();
  if (data) updateSummary();
}

function setOffline(off) {
  if (status.offline === off) return;
  status.offline = off;
  renderStatus();
}

async function showNewDesigns() {
  try {
    await refresh({ latest: true });
    window.scrollTo({ top: 0 });
  } catch (e) { fail(e); }
}

function fail(e) {
  if (e?.code === 'offline') setOffline(true);
  else console.error(e);
  toast(errText(e), true);
}

// --- grid ---------------------------------------------------------------------------------------

function renderUrl(c, view) {
  return `/files/renders/${c.id}-${view}.png`;
}

const shotUrl = (f) => `/files/showcase/${encodeURIComponent(f)}`;
/** The newest product photo (the server lists them oldest first by their recorded time). */
const newestShot = (c) => (c.showcase?.length ? c.showcase[c.showcase.length - 1] : null);

/** What the badge on a card says: the unsent decision first, else the recorded one. */
function state(c) {
  const fin = finalDecision(c);
  if (fin === 'approved') return 'approved';
  const d = draft.items[c.id]?.decision;
  return d === 'approve' ? 'draft-approved' : d === 'reject' ? 'draft-rejected' : fin ?? null;
}

function roundHasDraft(r) {
  const d = r.n === roundN ? draft : readDraft(draftKey(data.project, r.n), r.concepts);
  return draftCounts(d).total > 0;
}

function renderRounds() {
  keepFocus('#rounds', () => $('#rounds').replaceChildren(...[...data.rounds].reverse().map((r) => {
    const unsent = roundHasDraft(r);
    const b = el('button', {
      'aria-current': String(r.n === roundN),
      'aria-label': unsent ? `${t('round')} ${r.n}, ${t('unsentRound')}` : null,
      title: unsent ? t('unsentRound') : null,
      onclick: () => { roundN = r.n; compare = new Set(); loadDraft(); renderAll(); },
    }, `${t('round')} ${r.n}`, unsent ? el('span', { class: 'dot', 'aria-hidden': 'true' }) : null);
    b.dataset.act = `round-${r.n}`;
    return b;
  })));
}

/** The size of a source as text, saying when nobody measured it: " · 18 × 18 × 4 mm (assumed)". */
export function sizeText(s, assumed) {
  const mm = (s.size_mm ?? []).filter((n) => n > 0);
  return mm.length ? ` · ${mm.join(' × ')} mm${s.size_assumed ? ` (${assumed})` : ''}` : '';
}

function renderSources() {
  const list = data.sources ?? [];
  $('#sources').hidden = list.length === 0;
  $('#source-list').replaceChildren(...list.map((s) => el('button', {
    class: 'source', onclick: () => lightbox(s.url), 'aria-label': T[lang].enlarge(s.id),
  }, el('img', { src: s.cutout_url ?? s.url, alt: '' }), el('span', {}, `${s.id} · ${t('roles')[s.role] ?? s.role}${sizeText(s, t('assumed'))}`))));
}

function chip(act, label, cls, pressed, onclick, disabled = false) {
  const b = el('button', { class: `chip ${cls}`, 'aria-pressed': String(pressed), onclick, disabled }, label);
  b.dataset.act = act;
  return b;
}

function thumbOf(c) {
  const st = state(c);
  const view = c.renders?.[0];
  // The newest showcase image (a product photo) is the best thumbnail when there is one.
  const shot = newestShot(c);
  const thumb = el('button', { class: 'thumb', onclick: () => openDetail(c), 'aria-label': T[lang].openDesign(title(c)) },
    shot ? el('img', { src: shotUrl(shot), alt: '', loading: 'lazy' })
      : view ? el('img', { src: renderUrl(c, view), alt: '', loading: 'lazy' }) : el('span', { class: 'none' }, t('notRendered')),
    el('span', { class: 'badge' }, c.id));
  thumb.dataset.act = 'open';
  if (st) {
    const text = { approved: t('final'), rejected: t('rejected'), 'draft-approved': t('toApprove'), 'draft-rejected': t('toReject') }[st];
    thumb.append(el('span', { class: `state ${st.startsWith('draft') ? 'draft' : st}` }, text));
  }
  return thumb;
}

// One line on the card: how many requested photos are unsent, waiting, rendering or failed.
function photoLine(c) {
  const count = { rendering: 0, waiting: 0, failed: 0, unsent: draft.items[c.id]?.scenes?.length ?? 0 };
  for (const p of c.photos ?? []) if (p.state in count) count[p.state] += 1;
  const parts = Object.entries(count).filter(([, n]) => n).map(([k, n]) => `${n} ${t('photoShort')[k]}`);
  return el('p', { class: 'photo-line', hidden: !parts.length }, parts.length ? `${t('photos')}: ${parts.join(' · ')}` : '');
}

/** Shortlist, Approve and Reject for a design, for the card and the detail view. */
function decisionChips(c, changed) {
  const it = item(c.id);
  const fin = finalDecision(c);
  const set = (d) => () => { it.decision = it.decision === d ? null : d; saveDraft(); changed(); };
  return [
    chip('shortlist', t('shortlist'), 'sel', it.shortlist, () => { it.shortlist = !it.shortlist; saveDraft(); changed(); }),
    // A rejected design can still be approved; an approved one can change no more.
    chip('approve', fin === 'approved' ? t('final') : t('approveFinal'), 'ok', fin === 'approved' || it.decision === 'approve', set('approve'), fin === 'approved'),
    chip('reject', fin === 'rejected' ? t('rejected') : t('reject'), 'no', fin === 'rejected' || it.decision === 'reject', set('reject'), !!fin),
  ];
}

function decisionHint(c) {
  const fin = finalDecision(c);
  if (!fin) return null;
  return el('p', { class: `hint-line ${fin}` }, t(fin === 'approved' ? 'approvedHint' : 'rejectedHint'));
}

/** What the user last sent for this design, read-only. */
function sentLine(c) {
  const s = c.last_sent;
  const parts = [];
  if (s?.selected) parts.push(t('sentShortlisted'));
  if (s?.comment?.text) parts.push(`“${s.comment.text}”`);
  if (!parts.length) return null;
  const waiting = s.delivered === false || s.comment?.delivered === false;
  return el('p', { class: 'sent-line' }, el('b', {}, `${t('lastSent')}: `), parts.join(' · '), waiting ? el('i', {}, ` (${t('sentWaiting')})`) : null);
}

function limited(area, max) {
  area.maxLength = max;
  area.addEventListener('input', () => { if (area.value.length >= max) toast(T[lang].limitReached(max)); });
  return area;
}

function card(c) {
  const it = item(c.id);
  const fin = finalDecision(c);
  const again = () => (filter === 'all' ? patchCard(c, true) : keepFocus('#grid', renderGrid));
  const comment = limited(el('textarea', { rows: 2, placeholder: t('addComment'), 'aria-label': `${t('comment')} ${c.id}` }), LIMITS.comment);
  comment.dataset.act = 'comment';
  comment.value = it.comment;
  comment.addEventListener('input', () => { it.comment = comment.value; saveDraft(); });
  const classes = ['card'];
  if (it.shortlist) classes.push('is-selected');
  if (fin === 'approved') classes.push('is-approved');
  if (it.decision === 'reject' || (fin === 'rejected' && it.decision !== 'approve')) classes.push('is-rejected');
  const photos = chip('photos', t('photos'), 'photo', it.scenes.length > 0, () => { openDetail(c); $('#d-photos').scrollIntoView({ block: 'nearest' }); });
  const tick = el('input', { type: 'checkbox' });
  tick.dataset.act = 'compare';
  tick.checked = compare.has(c.id);
  tick.addEventListener('change', () => { if (tick.checked) compare.add(c.id); else compare.delete(c.id); updateSummary(); });
  return el('article', { class: classes.join(' '), 'data-id': c.id }, thumbOf(c),
    el('div', { class: 'body' },
      el('h3', {}, c.name ?? c.id),
      el('p', { class: 'meta' }, meta(c)),
      el('div', { class: 'actions' }, decisionChips(c, again), photos, el('label', { class: 'tick' }, tick, t('compare'))),
      decisionHint(c),
      photoLine(c),
      sentLine(c),
      comment));
}

function visible(c) {
  const it = draft.items[c.id];
  if (filter === 'shortlist') return it?.shortlist || c.last_sent?.selected;
  if (filter === 'approved') return c.decision === 'approved' || it?.decision === 'approve';
  if (filter === 'rejected') return (c.decision === 'rejected' && it?.decision !== 'approve') || it?.decision === 'reject';
  return true;
}

function renderGrid() {
  const r = round();
  const all = r?.concepts ?? [];
  const list = all.filter(visible);
  const empty = () => (all.length
    ? el('div', { class: 'empty' }, el('p', {}, t('noMatch')),
      el('button', { class: 'btn', onclick: () => { filter = 'all'; $('#filter').value = 'all'; renderGrid(); } }, t('showAll')))
    : el('p', { class: 'empty' }, t('noConcepts')));
  $('#grid').replaceChildren(...(list.length ? list.map(card) : [empty()]));
  $('#request').textContent = r?.request ? `${t('requestLabel')}: ${r.request}` : '';
  const note = r?.last_note;
  $('#last-note').hidden = !note?.text;
  $('#last-note').replaceChildren(...(note?.text ? [el('b', {}, `${t('lastNote')}: `), `“${note.text}”`, note.delivered === false ? el('i', {}, ` (${t('sentWaiting')})`) : null].filter(Boolean) : []));
  $('#last-note').title = note?.text ?? '';
  updateSummary();
}

function updateSummary() {
  const n = draftCounts(draft);
  $('#summary').textContent = n.total ? T[lang].summary(n) : status.pending > 0 ? t('waitingShort') : t('nothingYet');
  $('#send').disabled = sending || n.total === 0;
  $('#send').textContent = sending ? t('sending') : t('send');
  const k = compare.size;
  $('#compare').disabled = !(k >= 2 && k <= 4);
  $('#compare').textContent = k ? `${t('compare')} (${k})` : t('compare');
  $('#compare').title = t('compareHint');
}

// --- detail view --------------------------------------------------------------------------------

function listBlock(label, values) {
  if (!Array.isArray(values) || !values.length) return null;
  return [el('dt', {}, label), el('dd', {}, el('ul', {}, values.map((v) => el('li', {}, v))))];
}

const sceneName = (s) => T[lang].scenes[s] ?? s;
// "R1-02-bokeh-blue-2.png" -> "Blue bokeh 2"
function shotLabel(c, f) {
  const m = f.slice(c.id.length + 1).match(/^(.*?)(?:-(\d+))?\.png$/);
  return m ? [sceneName(m[1]), m[2]].filter(Boolean).join(' ') : f;
}

let detail = null; // the open design and the view on screen: { c, view }

/** The disclosure under the stage: which stone photo is used and what is reconstructed. */
function renderCaption() {
  const { c, view } = detail;
  const shot = view?.startsWith('showcase:') ? view.slice(9) : null;
  const d = disclosure(c, shot ? c.showcase_meta?.[shot] : null);
  $('#stage-note').textContent = captionText(lang, d, Boolean(shot));
}

function showView(v) {
  const { c } = detail;
  $('#views').querySelectorAll('button').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.v === v)));
  if (detail.view === v) { renderCaption(); return; } // keep a 3D view where the user turned it
  detail.view = v;
  $('#stage').replaceChildren(v === '3d'
    ? el('iframe', { src: `/r/render.html?concept=${encodeURIComponent(c.id)}&interactive=1&label=0`, title: `${c.name ?? c.id} 3D` })
    : v.startsWith('showcase:')
      ? el('img', { src: shotUrl(v.slice(9)), alt: `${c.name ?? c.id}, ${t('showcase')} ${shotLabel(c, v.slice(9))}` })
      : el('img', { src: renderUrl(c, v), alt: `${c.name ?? c.id}, ${T[lang].views[v] ?? v}` }));
  renderCaption();
}

function renderViews() {
  const { c } = detail;
  // Showcase images (product photos) come first: they are what the user asked for.
  const views = [...(c.showcase ?? []).map((f) => `showcase:${f}`), ...(c.renders ?? []), '3d'];
  $('#views').replaceChildren(...views.map((v) => {
    const b = el('button', { role: 'tab', onclick: () => showView(v) });
    b.dataset.v = v;
    b.textContent = v === '3d' ? t('view3d')
      : v.startsWith('showcase:') ? `${t('showcase')} · ${shotLabel(c, v.slice(9))}`
        : (T[lang].views[v] ?? v);
    return b;
  }));
  showView(views.includes(detail.view) ? detail.view : views[0]);
}

function toggleScene(c, scene) {
  const it = item(c.id);
  if (it.scenes.includes(scene)) it.scenes = it.scenes.filter((s) => s !== scene);
  else if (photoCount() >= data.max_photos) { $('#d-photo-limit').textContent = T[lang].photosLimit(data.max_photos); return; }
  else it.scenes.push(scene);
  $('#d-photo-limit').textContent = '';
  saveDraft();
  renderPhotos();
}

function photoText(p) {
  const s = t('photoStates');
  if (p.state === 'waiting') return p.delivered ? s.waiting : s.undelivered;
  // The reason of a failure comes from the renderer, in English.
  if (p.state === 'failed') return p.interrupted ? `${s.failed}: ${s.interrupted}` : `${s.failed}${p.error ? `: ${p.error}` : ''}`;
  return s[p.state] ?? p.state;
}

function renderPhotos() {
  const { c } = detail;
  const it = item(c.id);
  const focused = document.activeElement?.dataset?.scene;
  $('#d-scenes').replaceChildren(...c.scenes.map((s) => {
    const b = chip(`scene-${s}`, sceneName(s), 'photo', it.scenes.includes(s), () => toggleScene(c, s), isBusy(c, s));
    b.dataset.scene = s;
    return b;
  }));
  if (focused) $(`#d-scenes [data-scene="${CSS.escape(focused)}"]`)?.focus();
  const rows = (c.photos ?? []).filter((p) => !it.scenes.includes(p.scene)).map((p) => {
    const ready = p.state === 'done' && p.file && c.showcase.includes(p.file);
    const name = ready ? el('button', { class: 'link', onclick: () => showView(`showcase:${p.file}`) }, sceneName(p.scene)) : el('b', {}, sceneName(p.scene));
    return el('li', { class: `photo-${p.state}` }, name, ` · ${photoText(p)}`);
  });
  for (const s of it.scenes) rows.push(el('li', { class: 'photo-unsent' }, el('b', {}, sceneName(s)), ` · ${t('photoStates').unsent}`));
  $('#d-photo-status').replaceChildren(...rows);
}

function renderDecide() {
  const { c } = detail;
  keepFocus('#d-decide', () => {
    $('#d-decide').replaceChildren(...decisionChips(c, renderDecide));
    $('#d-hint').replaceChildren(...[decisionHint(c)].filter(Boolean));
  });
}

function openDetail(c) {
  const it = item(c.id);
  if (detail?.c !== c) { detail = { c, view: null }; $('#d-photo-limit').textContent = ''; }
  $('#d-id').textContent = c.id;
  $('#d-name').textContent = c.name ?? '';
  $('#d-meta').textContent = meta(c);
  const fields = el('dl', {},
    c.rationale ? [el('dt', {}, t('rationale')), el('dd', {}, c.rationale)] : null,
    listBlock(t('features'), c.features), listBlock(t('materials'), c.materials),
    listBlock(t('stoneShapes'), c.stone_shapes), listBlock(t('manufacturing'), c.manufacturing),
    listBlock(t('limitations'), c.limitations), listBlock(t('parents'), c.parents));
  $('#d-fields').replaceChildren(fields);

  renderViews();
  renderPhotos();

  // Only the stone photos this design uses, as the user gave them.
  const used = new Set(c.stone_sources ?? []);
  const stones = (data.sources ?? []).filter((s) => used.has(s.id));
  $('#stone-compare').hidden = stones.length === 0;
  $('#stone-compare').replaceChildren(...stones.map((s) => el('figure', {},
    el('img', { src: s.url, alt: `${s.id}, ${t('originalStone')}` }), el('figcaption', {}, `${s.id} · ${t('originalStone')}${sizeText(s, t('assumed'))}`))));

  renderDecide();
  const cm = $('#d-comment');
  cm.value = it.comment;
  cm.oninput = () => { it.comment = cm.value; saveDraft(); };
  $('#d-sent').replaceChildren(...[sentLine(c)].filter(Boolean));
  if (!$('#detail').open) $('#detail').showModal();
}

function openCompare() {
  const chosen = round().concepts.filter((c) => compare.has(c.id));
  $('#compare-grid').replaceChildren(...chosen.map((c) => el('figure', {},
    newestShot(c) ? el('img', { src: shotUrl(newestShot(c)), alt: c.name ?? c.id })
      : c.renders?.[0] ? el('img', { src: renderUrl(c, c.renders[0]), alt: c.name ?? c.id }) : el('div', { class: 'thumb' }, el('span', { class: 'none' }, t('notRendered'))),
    el('figcaption', {}, el('b', {}, title(c)), [c.category, c.style].filter(Boolean).join(' · '), el('br'), (c.materials ?? []).join(', ')))));
  $('#comparer').showModal();
}

function lightbox(src) {
  $('#lightbox-img').src = src;
  $('#lightbox').showModal();
}

// --- sending ------------------------------------------------------------------------------------

/** Shows the designs about to be approved; resolves true only when the user confirms. */
function confirmApprovals(approvals) {
  const dlg = $('#confirm');
  const names = new Map(round().concepts.map((c) => [c.id, title(c)]));
  $('#confirm-text').textContent = T[lang].confirmText(approvals.length);
  $('#confirm-list').replaceChildren(...approvals.map((a) => el('li', {}, names.get(a.id) ?? a.id)));
  dlg.returnValue = '';
  dlg.showModal();
  $('#confirm-no').focus();
  return new Promise((resolve) => {
    dlg.addEventListener('close', () => resolve(dlg.returnValue === 'yes'), { once: true });
  });
}

async function send() {
  if (sending || !data) return;
  draft.note = $('#note').value;
  const body = feedbackBody(roundN, draft);
  if (!body) { toast(t('nothing'), true); return; }
  // Approvals are final once the server has them: the user sees the list first.
  const approvals = body.items.filter((i) => i.decision === 'approve');
  if (approvals.length && !(await confirmApprovals(approvals))) return;
  const sentKey = key();
  sending = true;
  updateSummary();
  try {
    await api('/api/feedback', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
    // Sent: the draft goes at once, so that neither a poll nor a second Send can repeat it.
    try { localStorage.removeItem(sentKey); } catch { /* no storage */ }
    draft = emptyDraft();
    $('#note').value = '';
    status.pending += 1;
    try { await refresh(); } catch (e) { renderAll(); renderStatus(); fail(e); }
  } catch (e) {
    fail(e);
    // A refusal usually means the page is behind the project: show what is there now.
    if (e.code !== 'offline') { sending = false; await refresh().catch(() => {}); }
  } finally {
    sending = false;
    updateSummary();
  }
}

function renderAll() {
  translateStatic();
  $('#title').textContent = data.project.title;
  document.title = `${data.project.title} · ${t('eyebrow')}`;
  renderRounds();
  renderSources();
  renderGrid();
  renderStatus();
}

/** Loads the project. `latest` moves to the newest round with designs; else the round stays. */
async function refresh({ latest = false } = {}) {
  const next = await api('/api/project');
  data = next;
  lang = T[data.project.language] ? data.project.language : 'en';
  status.offline = false;
  status.fresh = false;
  const before = roundN;
  if (latest || roundN == null || !data.rounds.some((r) => r.n === roundN)) roundN = openingRound(data.rounds);
  if (roundN !== before) compare = new Set();
  loadDraft();
  $('#status').dataset.sig = ''; // the language may have changed
  renderAll();
  setPending(data.pending_feedback ?? 0);
}

const quiet = () => !document.querySelector('dialog[open]') && !['TEXTAREA', 'SELECT', 'INPUT'].includes(document.activeElement?.tagName);

// New product photos, their status, feedback delivered to Claude and new designs, without touching
// what the user is typing or looking at.
async function poll() {
  if (!data || sending || document.visibilityState !== 'visible') return;
  const current = data;
  let now;
  try { now = await api('/api/showcase'); } catch (e) { if (e.code === 'offline') setOffline(true); return; }
  if (sending || data !== current) return; // sent or reloaded meanwhile
  setOffline(false);
  let dropped = false;
  for (const c of current.rounds.flatMap((r) => r.concepts)) {
    const got = now.concepts?.[c.id];
    if (!got || JSON.stringify([got.showcase, got.photos]) === JSON.stringify([c.showcase, c.photos])) continue;
    Object.assign(c, got);
    const it = draft.items[c.id];
    if (it?.scenes?.some((s) => isBusy(c, s))) {
      it.scenes = it.scenes.filter((s) => !isBusy(c, s));
      saveDraft();
      dropped = true;
    }
    patchCard(c);
    if (detail?.c === c) { renderViews(); renderPhotos(); }
  }
  if (dropped) toast(t('photosDropped'));
  const delivered = (now.pending_feedback ?? 0) !== status.pending;
  setPending(now.pending_feedback ?? 0);
  const change = revisionChange(current.revision, now.revision);
  if (change === 'designs') {
    // Never swap the designs under the user: offer them.
    if (!status.fresh) { status.fresh = true; renderStatus(); }
  } else if ((change === 'state' || delivered) && quiet()) {
    await refresh(); // same round, same drafts; retried at the next poll while the user is busy
  }
}

/** Replaces the card's picture and photo line, or with `whole` all of it, keeping the focus. */
function patchCard(c, whole = false) {
  const box = $(`#grid [data-id="${CSS.escape(c.id)}"]`);
  if (!box) return;
  if (whole) {
    keepFocus('#grid', () => box.replaceWith(card(c)));
    updateSummary();
    return;
  }
  const old = box.querySelector('.thumb');
  const focused = document.activeElement === old;
  const thumb = thumbOf(c);
  old.replaceWith(thumb);
  if (focused) thumb.focus();
  box.querySelector('.photo-line').replaceWith(photoLine(c));
}

function start() {
  const tick = () => poll().catch((e) => console.error(e));
  setInterval(tick, 4000);
  document.addEventListener('visibilitychange', tick);

  // The page ends above the fixed bar with Send, whatever its height.
  const bar = $('.send');
  const measure = () => document.documentElement.style.setProperty('--send-h', `${Math.ceil(bar.getBoundingClientRect().height)}px`);
  new ResizeObserver(measure).observe(bar);
  measure();

  // The card shows the comment and scenes written in the detail view.
  $('#detail').addEventListener('close', () => { detail = null; $('#stage').replaceChildren(); renderGrid(); });
  $('#filter').addEventListener('change', (e) => { filter = e.target.value; renderGrid(); });
  $('#compare').addEventListener('click', openCompare);
  $('#send').addEventListener('click', send);
  limited($('#d-comment'), LIMITS.comment);
  limited($('#note'), LIMITS.note).addEventListener('input', (e) => { draft.note = e.target.value; saveDraft(); });
  $('#confirm-yes').addEventListener('click', () => $('#confirm').close('yes'));
  document.querySelectorAll('dialog').forEach((d) => {
    d.addEventListener('click', (e) => { if (e.target === d || e.target.closest('[data-close]')) d.close(); });
  });
  refresh().catch((e) => {
    fail(e);
    $('#grid').replaceChildren(el('div', { class: 'empty' }, el('p', {}, errText(e)),
      el('button', { class: 'btn', onclick: () => location.reload() }, '↻')));
  });
}

if (typeof document !== 'undefined') start();

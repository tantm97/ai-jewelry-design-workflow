// Gallery: browse rounds, inspect and compare concepts, select, approve, reject, comment, and
// send it all to Claude. Every text from a file is set with textContent, never as HTML.

const T = {
  en: {
    eyebrow: 'Design gallery', sources: 'Your stones and references', show: 'Show', all: 'All',
    selected: 'Selected', approved: 'Approved', rejected: 'Rejected', compare: 'Compare',
    note: 'Note for the whole round', notePlaceholder: 'e.g. warmer gold, fewer petals, more traditional',
    send: 'Send to Claude', comment: 'Comment', round: 'Round', select: 'Select', approve: 'Approve',
    reject: 'Reject', notRendered: 'Not rendered yet', addComment: 'Comment…', view3d: '3D', showcase: 'Product photo',
    rationale: 'Why this design', features: 'Distinctive features', materials: 'Materials',
    stoneShapes: 'Stone shapes', manufacturing: 'Construction notes (conceptual)', limitations: 'Limitations',
    parents: 'Based on', complexity: 'complexity', originalStone: 'Original', cutout: 'Cut-out',
    sent: 'Sent. Go back to Claude and type anything (for example "done"): your feedback arrives with your message.',
    nothing: 'Select, approve, reject or comment on a design first.', noConcepts: 'No concepts in this round yet.',
    summary: (s, a, r, c, p) => `${s} selected · ${a} approved · ${r} rejected · ${c} comments · ${p} photos`,
    photos: 'Photos', productPhotos: 'Product photos', photosHint: 'Pick scenes, close this and press Send to Claude. About 2 minutes per photo. Asking for a photo does not select or approve the design.',
    photosLimit: (n) => `At most ${n} photos at a time.`, photosDropped: 'A photo you picked is already on its way, so it was left out.',
    scenes: { studio: 'Studio', 'bokeh-blue': 'Blue bokeh', 'bokeh-warm': 'Warm bokeh', suede: 'Suede', wrist: 'On a wrist' },
    photoStates: { unsent: 'not sent yet', undelivered: 'waiting: write anything to Claude to start', waiting: 'Claude has it, waiting to be rendered', rendering: 'being rendered', done: 'done', failed: 'failed', interrupted: 'the render was interrupted; pick the scene again to retry' },
    photoShort: { waiting: 'waiting', rendering: 'rendering', failed: 'failed', unsent: 'to send' },
    final: 'Approved (final)', requestLabel: 'Request', compareHint: 'Select 2 to 4 designs to compare.',
    views: { 'three-quarter': '3/4', front: 'Front', side: 'Side', back: 'Back', top: 'Top' },
    levels: { low: 'low', medium: 'medium', high: 'high' },
    roles: { stone: 'stone', structure: 'structure ref.', style: 'style ref.', material: 'material ref.', element: 'element ref.', design: 'earlier design' },
  },
  vi: {
    eyebrow: 'Thư viện thiết kế', sources: 'Đá và ảnh tham khảo của bạn', show: 'Hiện', all: 'Tất cả',
    selected: 'Đã chọn', approved: 'Đã duyệt', rejected: 'Đã loại', compare: 'So sánh',
    note: 'Ghi chú chung cho vòng này', notePlaceholder: 'ví dụ: vàng ấm hơn, ít cánh hơn, truyền thống hơn',
    send: 'Gửi cho Claude', comment: 'Nhận xét', round: 'Vòng', select: 'Chọn', approve: 'Duyệt',
    reject: 'Loại', notRendered: 'Chưa có ảnh', addComment: 'Nhận xét…', view3d: '3D', showcase: 'Ảnh sản phẩm',
    rationale: 'Ý tưởng', features: 'Điểm nổi bật', materials: 'Chất liệu', stoneShapes: 'Dáng đá',
    manufacturing: 'Ghi chú chế tác (ý tưởng)', limitations: 'Giới hạn', parents: 'Dựa trên',
    complexity: 'độ phức tạp', originalStone: 'Ảnh gốc', cutout: 'Đã tách nền',
    sent: 'Đã gửi. Quay lại Claude và gõ bất kỳ (ví dụ "xong"): phản hồi sẽ đi kèm tin nhắn của bạn.',
    nothing: 'Hãy chọn, duyệt, loại hoặc nhận xét ít nhất một mẫu.', noConcepts: 'Vòng này chưa có mẫu.',
    summary: (s, a, r, c, p) => `${s} đã chọn · ${a} duyệt · ${r} loại · ${c} nhận xét · ${p} ảnh`,
    photos: 'Ảnh sản phẩm', productPhotos: 'Ảnh sản phẩm', photosHint: 'Chọn bối cảnh, đóng cửa sổ này rồi bấm Gửi cho Claude. Khoảng 2 phút mỗi ảnh. Yêu cầu ảnh không có nghĩa là chọn hay duyệt mẫu.',
    photosLimit: (n) => `Mỗi lần tối đa ${n} ảnh.`, photosDropped: 'Một ảnh bạn chọn đang được thực hiện nên đã được bỏ ra.',
    scenes: { studio: 'Studio', 'bokeh-blue': 'Nền mờ xanh', 'bokeh-warm': 'Nền mờ ấm', suede: 'Nền da lộn', wrist: 'Trên cổ tay' },
    photoStates: { unsent: 'chưa gửi', undelivered: 'đang chờ: nhắn Claude bất kỳ để bắt đầu', waiting: 'Claude đã nhận, đang chờ dựng', rendering: 'đang dựng ảnh', done: 'xong', failed: 'lỗi', interrupted: 'việc dựng ảnh bị gián đoạn; chọn lại bối cảnh để thử lại' },
    photoShort: { waiting: 'đang chờ', rendering: 'đang dựng', failed: 'lỗi', unsent: 'chưa gửi' },
    final: 'Đã duyệt (cố định)', requestLabel: 'Yêu cầu', compareHint: 'Chọn 2 đến 4 mẫu để so sánh.',
    views: { 'three-quarter': '3/4', front: 'Chính diện', side: 'Bên', back: 'Sau', top: 'Trên' },
    levels: { low: 'thấp', medium: 'trung bình', high: 'cao' },
    roles: { stone: 'đá', structure: 'tham khảo kết cấu', style: 'tham khảo phong cách', material: 'tham khảo chất liệu', element: 'tham khảo chi tiết', design: 'mẫu trước' },
  },
};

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
let draft = { items: {}, note: '' };

const t = (k) => T[lang][k] ?? T.en[k] ?? k;
const key = () => `jdw:${data.project.id}:${roundN}`;
const round = () => data.rounds.find((r) => r.n === roundN);
const item = (id) => {
  const it = (draft.items[id] ??= { selected: false, decision: null, comment: '' });
  it.scenes ??= []; // drafts saved by 0.2.0 have none
  return it;
};
const photoCount = () => Object.values(draft.items).reduce((n, i) => n + (i.scenes?.length ?? 0), 0);
const isBusy = (c, scene) => (c.photos ?? []).some((p) => p.scene === scene && p.busy);
const finalDecision = (c) => c.decision; // from the project's events
const meta = (c) => [c.category, c.style, c.complexity && (lang === 'vi' ? `${t('complexity')} ${T[lang].levels[c.complexity] ?? c.complexity}` : `${c.complexity} ${t('complexity')}`)].filter(Boolean).join(' · ');

function saveDraft() {
  localStorage.setItem(key(), JSON.stringify(draft));
  updateSummary();
}

function loadDraft() {
  try { draft = JSON.parse(localStorage.getItem(key())) ?? { items: {}, note: '' }; } catch { draft = { items: {}, note: '' }; }
  draft.items ??= {};
  for (const c of round()?.concepts ?? []) {
    const it = draft.items[c.id];
    if (!it) continue;
    // An approval is final: a reject left in an old draft would make every send fail.
    if (c.decision === 'approved') it.decision = null;
    it.scenes = (it.scenes ?? []).filter((s) => c.scenes.includes(s) && !isBusy(c, s));
  }
  $('#note').value = draft.note ?? '';
}

function toast(msg, error = false) {
  const tEl = $('#toast');
  tEl.textContent = msg;
  tEl.className = error ? 'toast error' : 'toast';
  tEl.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { tEl.hidden = true; }, 6000);
}

function translateStatic() {
  document.documentElement.lang = lang;
  document.querySelectorAll('[data-t]').forEach((n) => { n.textContent = t(n.dataset.t); });
  document.querySelectorAll('[data-tp]').forEach((n) => { n.placeholder = t(n.dataset.tp); });
}

function renderUrl(c, view) {
  return `/files/renders/${c.id}-${view}.png`;
}

function state(c) {
  const fin = finalDecision(c);
  if (fin) return fin;
  const d = draft.items[c.id]?.decision;
  return d === 'approve' ? 'draft-approved' : d === 'reject' ? 'draft-rejected' : null;
}

function renderRounds() {
  const nav = $('#rounds');
  nav.replaceChildren(...[...data.rounds].reverse().map((r) => el('button', {
    'aria-current': String(r.n === roundN),
    onclick: () => { roundN = r.n; loadDraft(); renderAll(); },
  }, `${t('round')} ${r.n}`)));
}

function renderSources() {
  const list = data.sources ?? [];
  $('#sources').hidden = list.length === 0;
  $('#source-list').replaceChildren(...list.map((s) => el('button', {
    class: 'source', onclick: () => lightbox(s.url),
  }, el('img', { src: s.cutout_url ?? s.url, alt: `${s.id}` }), el('span', {}, `${s.id} · ${t('roles')[s.role] ?? s.role}`))));
}

function chip(label, cls, pressed, onclick, disabled = false) {
  return el('button', { class: `chip ${cls}`, 'aria-pressed': String(pressed), onclick, disabled }, label);
}

function thumbOf(c) {
  const st = state(c);
  const view = c.renders?.[0];
  // The newest showcase image (a product photo) is the best thumbnail when there is one.
  const shot = c.showcase?.length ? `/files/showcase/${encodeURIComponent(c.showcase[c.showcase.length - 1])}` : null;
  const thumb = el('button', { class: 'thumb', onclick: () => openDetail(c), 'aria-label': c.name },
    shot ? el('img', { src: shot, alt: c.name, loading: 'lazy' })
      : view ? el('img', { src: renderUrl(c, view), alt: c.name, loading: 'lazy' }) : el('span', { class: 'none' }, t('notRendered')),
    el('span', { class: 'badge' }, c.id));
  if (st) {
    const text = st === 'approved' ? t('final') : st === 'rejected' ? t('rejected') : st === 'draft-approved' ? `${t('approve')}?` : `${t('reject')}?`;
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

function card(c) {
  const it = item(c.id);
  const fin = finalDecision(c);
  const sel = chip(t('select'), 'sel', it.selected, () => { it.selected = !it.selected; saveDraft(); renderGrid(); });
  const ok = chip(t('approve'), 'ok', fin === 'approved' || it.decision === 'approve', () => { it.decision = it.decision === 'approve' ? null : 'approve'; saveDraft(); renderGrid(); }, !!fin);
  const no = chip(t('reject'), 'no', fin === 'rejected' || it.decision === 'reject', () => { it.decision = it.decision === 'reject' ? null : 'reject'; saveDraft(); renderGrid(); }, fin === 'approved');
  const comment = el('textarea', { rows: 2, placeholder: t('addComment'), 'aria-label': `${t('comment')} ${c.id}` });
  comment.value = it.comment;
  comment.addEventListener('input', () => { it.comment = comment.value; saveDraft(); });
  const classes = ['card'];
  if (it.selected) classes.push('is-selected');
  if (fin === 'approved') classes.push('is-approved');
  if (fin === 'rejected' || it.decision === 'reject') classes.push('is-rejected');
  const photos = chip(t('photos'), 'photo', it.scenes.length > 0, () => { openDetail(c); $('#d-photos').scrollIntoView({ block: 'nearest' }); });
  return el('article', { class: classes.join(' '), 'data-id': c.id }, thumbOf(c),
    el('div', { class: 'body' },
      el('h3', {}, c.name ?? c.id),
      el('p', { class: 'meta' }, meta(c)),
      el('div', { class: 'actions' }, sel, ok, no, photos),
      photoLine(c),
      comment));
}

function visible(c) {
  const it = draft.items[c.id];
  if (filter === 'selected') return it?.selected;
  if (filter === 'approved') return c.decision === 'approved' || it?.decision === 'approve';
  if (filter === 'rejected') return c.decision === 'rejected' || it?.decision === 'reject';
  return true;
}

function renderGrid() {
  const r = round();
  const list = (r?.concepts ?? []).filter(visible);
  $('#grid').replaceChildren(...(list.length ? list.map(card) : [el('p', { class: 'empty' }, t('noConcepts'))]));
  $('#request').textContent = r?.request ? `${t('requestLabel')}: ${r.request}` : '';
  updateSummary();
}

function updateSummary() {
  const items = Object.values(draft.items);
  const s = items.filter((i) => i.selected).length;
  const a = items.filter((i) => i.decision === 'approve').length;
  const rj = items.filter((i) => i.decision === 'reject').length;
  const c = items.filter((i) => i.comment.trim()).length;
  $('#summary').textContent = T[lang].summary(s, a, rj, c, photoCount());
  $('#compare').disabled = !(s >= 2 && s <= 4);
  $('#compare').title = t('compareHint');
}

function listBlock(label, values) {
  if (!Array.isArray(values) || !values.length) return null;
  return [el('dt', {}, label), el('dd', {}, el('ul', {}, values.map((v) => el('li', {}, v))))];
}

const shotUrl = (f) => `/files/showcase/${encodeURIComponent(f)}`;
const sceneName = (s) => T[lang].scenes[s] ?? s;
// "R1-02-bokeh-blue-2.png" -> "Blue bokeh 2"
function shotLabel(c, f) {
  const m = f.slice(c.id.length + 1).match(/^(.*?)(?:-(\d+))?\.png$/);
  return m ? [sceneName(m[1]), m[2]].filter(Boolean).join(' ') : f;
}

let detail = null; // the open design and the view on screen: { c, view }

function showView(v) {
  const { c } = detail;
  $('#views').querySelectorAll('button').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.v === v)));
  if (detail.view === v) return; // keep a 3D view where the user turned it
  detail.view = v;
  $('#stage').replaceChildren(v === '3d'
    ? el('iframe', { src: `/r/render.html?concept=${encodeURIComponent(c.id)}&interactive=1&label=0`, title: `${c.name} 3D` })
    : v.startsWith('showcase:')
      ? el('img', { src: shotUrl(v.slice(9)), alt: `${c.name} ${shotLabel(c, v.slice(9))}` })
      : el('img', { src: renderUrl(c, v), alt: `${c.name} ${v}` }));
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
  if (p.state === 'failed') return p.interrupted ? `${s.failed}: ${s.interrupted}` : `${s.failed}${p.error ? `: ${p.error}` : ''}`;
  return s[p.state] ?? p.state;
}

function renderPhotos() {
  const { c } = detail;
  const it = item(c.id);
  const focused = document.activeElement?.dataset?.scene;
  $('#d-scenes').replaceChildren(...c.scenes.map((s) => {
    const b = chip(sceneName(s), 'photo', it.scenes.includes(s), () => toggleScene(c, s), isBusy(c, s));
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

  const stones = (data.sources ?? []).filter((s) => s.role === 'stone');
  $('#stone-compare').replaceChildren(...stones.flatMap((s) => [
    el('figure', {}, el('img', { src: s.url, alt: s.id }), el('figcaption', {}, `${s.id} · ${t('originalStone')}`)),
  ]));

  const fin = finalDecision(c);
  const ok = chip(fin === 'approved' ? t('final') : t('approve'), 'ok', fin === 'approved' || it.decision === 'approve', () => { it.decision = it.decision === 'approve' ? null : 'approve'; saveDraft(); renderGrid(); openDetail(c); }, !!fin);
  const no = chip(t('reject'), 'no', fin === 'rejected' || it.decision === 'reject', () => { it.decision = it.decision === 'reject' ? null : 'reject'; saveDraft(); renderGrid(); openDetail(c); }, fin === 'approved');
  const sel = chip(t('select'), 'sel', it.selected, () => { it.selected = !it.selected; saveDraft(); renderGrid(); openDetail(c); });
  $('#d-decide').replaceChildren(sel, ok, no);
  const cm = $('#d-comment');
  cm.value = it.comment;
  cm.oninput = () => { it.comment = cm.value; saveDraft(); };
  if (!$('#detail').open) $('#detail').showModal();
}

function openCompare() {
  const r = round();
  const chosen = r.concepts.filter((c) => draft.items[c.id]?.selected);
  $('#compare-grid').replaceChildren(...chosen.map((c) => el('figure', {},
    c.showcase?.length ? el('img', { src: `/files/showcase/${encodeURIComponent(c.showcase[c.showcase.length - 1])}`, alt: c.name })
      : c.renders?.[0] ? el('img', { src: renderUrl(c, c.renders[0]), alt: c.name }) : el('div', { class: 'thumb' }, el('span', { class: 'none' }, t('notRendered'))),
    el('figcaption', {}, el('b', {}, `${c.id} · ${c.name}`), [c.category, c.style].filter(Boolean).join(' · '), el('br'), (c.materials ?? []).join(', ')))));
  $('#comparer').showModal();
}

function lightbox(src) {
  $('#lightbox-img').src = src;
  $('#lightbox').showModal();
}

async function send() {
  const items = Object.entries(draft.items)
    .filter(([, i]) => i.selected || i.decision || i.comment.trim() || i.scenes?.length)
    .map(([id, i]) => ({ id, selected: i.selected, decision: i.decision ?? undefined, comment: i.comment.trim(), showcase: i.scenes?.length ? i.scenes : undefined }));
  const note = $('#note').value.trim();
  if (!items.length && !note) { toast(t('nothing'), true); return; }
  $('#send').disabled = true;
  try {
    const res = await fetch('/api/feedback', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ round: roundN, items, note }),
    });
    const body = await res.json();
    if (!res.ok) throw new Error(body.error ?? res.statusText);
    localStorage.removeItem(key());
    toast(t('sent'));
    await refresh();
  } catch (e) {
    toast(String(e.message ?? e), true);
  } finally {
    $('#send').disabled = false;
  }
}

function renderAll() {
  translateStatic();
  $('#title').textContent = data.project.title;
  document.title = `${data.project.title} · ${t('eyebrow')}`;
  renderRounds();
  renderSources();
  renderGrid();
}

async function refresh() {
  const res = await fetch('/api/project');
  data = await res.json();
  lang = T[data.project.language] ? data.project.language : 'en';
  if (roundN == null || !data.rounds.some((r) => r.n === roundN)) roundN = data.rounds.at(-1)?.n ?? null;
  if (roundN != null) loadDraft();
  renderAll();
}

// New product photos and their status, without touching what the user is typing or looking at.
async function poll() {
  if (!data || document.visibilityState !== 'visible') return;
  const current = data;
  const res = await fetch('/api/showcase');
  if (!res.ok) return;
  const { concepts } = await res.json();
  if (data !== current) return; // reloaded meanwhile
  let dropped = false;
  for (const c of current.rounds.flatMap((r) => r.concepts)) {
    const now = concepts[c.id];
    if (!now || JSON.stringify([now.showcase, now.photos]) === JSON.stringify([c.showcase, c.photos])) continue;
    Object.assign(c, now);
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
}

function patchCard(c) {
  const box = $(`#grid [data-id="${CSS.escape(c.id)}"]`);
  if (!box) return;
  const old = box.querySelector('.thumb');
  const focused = document.activeElement === old;
  const thumb = thumbOf(c);
  old.replaceWith(thumb);
  if (focused) thumb.focus();
  box.querySelector('.photo-line').replaceWith(photoLine(c));
}

const tick = () => poll().catch(() => {}); // the gallery may have been stopped
setInterval(tick, 4000);
document.addEventListener('visibilitychange', tick);

// The card shows the comment and scenes written in the detail view.
$('#detail').addEventListener('close', () => { detail = null; $('#stage').replaceChildren(); renderGrid(); });
$('#filter').addEventListener('change', (e) => { filter = e.target.value; renderGrid(); });
$('#compare').addEventListener('click', openCompare);
$('#send').addEventListener('click', send);
$('#note').addEventListener('input', (e) => { draft.note = e.target.value; saveDraft(); });
document.querySelectorAll('dialog').forEach((d) => {
  d.addEventListener('click', (e) => { if (e.target === d || e.target.closest('[data-close]')) d.close(); });
});
refresh().catch((e) => toast(String(e.message ?? e), true));

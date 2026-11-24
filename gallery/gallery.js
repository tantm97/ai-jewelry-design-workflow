// Gallery: browse rounds, inspect and compare concepts, select, approve, reject, comment, and
// send it all to Claude. Every text from a file is set with textContent, never as HTML.

const T = {
  en: {
    eyebrow: 'Design gallery', sources: 'Your stones and references', show: 'Show', all: 'All',
    selected: 'Selected', approved: 'Approved', rejected: 'Rejected', compare: 'Compare',
    note: 'Note for the whole round', notePlaceholder: 'e.g. warmer gold, fewer petals, more traditional',
    send: 'Send to Claude', comment: 'Comment', round: 'Round', select: 'Select', approve: 'Approve',
    reject: 'Reject', notRendered: 'Not rendered yet', addComment: 'Comment…', view3d: '3D', showcase: 'Showcase',
    rationale: 'Why this design', features: 'Distinctive features', materials: 'Materials',
    stoneShapes: 'Stone shapes', manufacturing: 'Construction notes (conceptual)', limitations: 'Limitations',
    parents: 'Based on', complexity: 'complexity', originalStone: 'Original', cutout: 'Cut-out',
    sent: 'Sent. Go back to Claude and type anything (for example "done"): your feedback arrives with your message.',
    nothing: 'Select, approve, reject or comment on a design first.', noConcepts: 'No concepts in this round yet.',
    summary: (s, a, r, c) => `${s} selected · ${a} approved · ${r} rejected · ${c} comments`,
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
    reject: 'Loại', notRendered: 'Chưa có ảnh', addComment: 'Nhận xét…', view3d: '3D', showcase: 'Ảnh trưng bày',
    rationale: 'Ý tưởng', features: 'Điểm nổi bật', materials: 'Chất liệu', stoneShapes: 'Dáng đá',
    manufacturing: 'Ghi chú chế tác (ý tưởng)', limitations: 'Giới hạn', parents: 'Dựa trên',
    complexity: 'độ phức tạp', originalStone: 'Ảnh gốc', cutout: 'Đã tách nền',
    sent: 'Đã gửi. Quay lại Claude và gõ bất kỳ (ví dụ "xong"): phản hồi sẽ đi kèm tin nhắn của bạn.',
    nothing: 'Hãy chọn, duyệt, loại hoặc nhận xét ít nhất một mẫu.', noConcepts: 'Vòng này chưa có mẫu.',
    summary: (s, a, r, c) => `${s} đã chọn · ${a} duyệt · ${r} loại · ${c} nhận xét`,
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
const item = (id) => (draft.items[id] ??= { selected: false, decision: null, comment: '' });
const finalDecision = (c) => c.decision; // from the project's events
const meta = (c) => [c.category, c.style, c.complexity && (lang === 'vi' ? `${t('complexity')} ${T[lang].levels[c.complexity] ?? c.complexity}` : `${c.complexity} ${t('complexity')}`)].filter(Boolean).join(' · ');

function saveDraft() {
  localStorage.setItem(key(), JSON.stringify(draft));
  updateSummary();
}

function loadDraft() {
  try { draft = JSON.parse(localStorage.getItem(key())) ?? { items: {}, note: '' }; } catch { draft = { items: {}, note: '' }; }
  draft.items ??= {};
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

function card(c) {
  const it = item(c.id);
  const fin = finalDecision(c);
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
  return el('article', { class: classes.join(' ') }, thumb,
    el('div', { class: 'body' },
      el('h3', {}, c.name ?? c.id),
      el('p', { class: 'meta' }, meta(c)),
      el('div', { class: 'actions' }, sel, ok, no),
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
  $('#summary').textContent = T[lang].summary(s, a, rj, c);
  $('#compare').disabled = !(s >= 2 && s <= 4);
  $('#compare').title = t('compareHint');
}

function listBlock(label, values) {
  if (!Array.isArray(values) || !values.length) return null;
  return [el('dt', {}, label), el('dd', {}, el('ul', {}, values.map((v) => el('li', {}, v))))];
}

function openDetail(c) {
  const it = item(c.id);
  $('#d-id').textContent = c.id;
  $('#d-name').textContent = c.name ?? '';
  $('#d-meta').textContent = meta(c);
  const fields = el('dl', {},
    c.rationale ? [el('dt', {}, t('rationale')), el('dd', {}, c.rationale)] : null,
    listBlock(t('features'), c.features), listBlock(t('materials'), c.materials),
    listBlock(t('stoneShapes'), c.stone_shapes), listBlock(t('manufacturing'), c.manufacturing),
    listBlock(t('limitations'), c.limitations), listBlock(t('parents'), c.parents));
  $('#d-fields').replaceChildren(fields);

  // Showcase images (product photos) come first: they are what the user asked for.
  const shots = (c.showcase ?? []).map((f) => `showcase:${f}`);
  const views = [...shots, ...(c.renders ?? []), '3d'];
  const show = (v) => {
    $('#views').querySelectorAll('button').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.v === v)));
    $('#stage').replaceChildren(v === '3d'
      ? el('iframe', { src: `/r/render.html?concept=${encodeURIComponent(c.id)}&interactive=1&label=0`, title: `${c.name} 3D` })
      : v.startsWith('showcase:')
        ? el('img', { src: `/files/showcase/${encodeURIComponent(v.slice(9))}`, alt: `${c.name} ${v.slice(9)}` })
        : el('img', { src: renderUrl(c, v), alt: `${c.name} ${v}` }));
  };
  $('#views').replaceChildren(...views.map((v) => {
    const b = el('button', { role: 'tab', onclick: () => show(v) });
    b.dataset.v = v;
    b.textContent = v === '3d' ? t('view3d')
      : v.startsWith('showcase:') ? `${t('showcase')} · ${v.slice(9).replace(/\.png$/, '').replace(`${c.id}-`, '')}`
        : (T[lang].views[v] ?? v);
    return b;
  }));
  show(views[0]);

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
    .filter(([, i]) => i.selected || i.decision || i.comment.trim())
    .map(([id, i]) => ({ id, selected: i.selected, decision: i.decision ?? undefined, comment: i.comment.trim() }));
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

$('#filter').addEventListener('change', (e) => { filter = e.target.value; renderGrid(); });
$('#compare').addEventListener('click', openCompare);
$('#send').addEventListener('click', send);
$('#note').addEventListener('input', (e) => { draft.note = e.target.value; saveDraft(); });
document.querySelectorAll('dialog').forEach((d) => {
  d.addEventListener('click', (e) => { if (e.target === d || e.target.closest('[data-close]')) d.close(); });
});
refresh().catch((e) => toast(String(e.message ?? e), true));

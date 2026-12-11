// Gallery logic that needs no page: draft keys, pruning, counts, the feedback body, the opening
// round, the revision check and the texts for captions and errors.

import test from 'node:test';
import assert from 'node:assert/strict';
import {
  LIMITS, captionText, disclosure, draftCounts, draftKey, emptyDraft, errorText, feedbackBody,
  openingRound, pruneDraft, revisionChange, sizeText,
} from '../gallery/gallery.js';

const concepts = [
  { id: 'R1-01', scenes: ['studio', 'suede'], decision: null, photos: [{ scene: 'suede', busy: true }] },
  { id: 'R1-02', scenes: ['studio'], decision: 'approved' },
  { id: 'R1-03', scenes: ['studio'], decision: 'rejected' },
];

test('the draft key tells apart projects with the same id', () => {
  const a = draftKey({ id: 'ring', created: '2026-12-01T10:00:00Z' }, 1);
  const b = draftKey({ id: 'ring', created: '2026-12-11T09:00:00Z' }, 1);
  assert.notEqual(a, b);
  assert.notEqual(a, draftKey({ id: 'ring', created: '2026-12-01T10:00:00Z' }, 2));
  assert.equal(a, 'jdw:ring:2026-12-01T10:00:00Z:1');
});

test('pruning drops designs that are not in the round and decisions no longer possible', () => {
  const raw = {
    note: 'n'.repeat(LIMITS.note + 10),
    items: {
      'R1-01': { selected: true, decision: 'approve', comment: 'x'.repeat(LIMITS.comment + 5), scenes: ['studio', 'suede', 'beach'] },
      'R1-02': { shortlist: true, decision: 'reject', comment: 'late', scenes: [] },
      'R1-03': { decision: 'reject', comment: '' },
      'R9-01': { selected: true, decision: 'approve', comment: 'gone' },
      __proto__: { decision: 'approve' },
    },
  };
  const d = pruneDraft(raw, concepts);
  assert.deepEqual(Object.keys(d.items), ['R1-01', 'R1-02', 'R1-03']);
  // A draft of the earlier page said "selected"; busy and unknown scenes go.
  assert.deepEqual(d.items['R1-01'], { shortlist: true, decision: 'approve', comment: 'x'.repeat(LIMITS.comment), scenes: ['studio'] });
  // An approval is final: the stale rejection is cleared, the comment stays.
  assert.equal(d.items['R1-02'].decision, null);
  assert.equal(d.items['R1-02'].comment, 'late');
  // Already rejected: not rejected a second time.
  assert.equal(d.items['R1-03'].decision, null);
  assert.equal(d.note.length, LIMITS.note);
  // A rejected design can still be approved.
  assert.equal(pruneDraft({ items: { 'R1-03': { decision: 'approve' } } }, concepts).items['R1-03'].decision, 'approve');
});

test('damaged drafts become empty drafts', () => {
  for (const raw of [null, 'text', 7, [], { items: 'x' }, { items: { 'R1-01': 'x' } }, { note: 5 }]) {
    assert.deepEqual(pruneDraft(raw, concepts), emptyDraft());
  }
  assert.deepEqual(pruneDraft({ items: { 'R1-01': { decision: 'maybe', scenes: 'studio', comment: 3 } } }, concepts).items['R1-01'],
    { shortlist: false, decision: null, comment: '', scenes: [] });
});

test('counts and the feedback body', () => {
  const draft = {
    note: '  warmer gold ',
    items: {
      'R1-01': { shortlist: true, decision: 'approve', comment: ' thinner bail ', scenes: ['studio'] },
      'R1-02': { shortlist: false, decision: null, comment: '   ', scenes: [] },
      'R1-03': { shortlist: false, decision: 'reject', comment: '', scenes: [] },
    },
  };
  assert.deepEqual(draftCounts(draft), { shortlist: 1, approve: 1, reject: 1, comments: 1, photos: 1, note: 1, total: 6 });
  const body = feedbackBody(1, draft);
  assert.equal(body.round, 1);
  assert.equal(body.note, 'warmer gold');
  // The untouched design is not sent; a shortlist goes as the server's "selected".
  assert.deepEqual(body.items.map((i) => i.id), ['R1-01', 'R1-03']);
  assert.deepEqual(JSON.parse(JSON.stringify(body.items[0])),
    { id: 'R1-01', selected: true, decision: 'approve', comment: 'thinner bail', showcase: ['studio'] });
  assert.deepEqual(JSON.parse(JSON.stringify(body.items[1])), { id: 'R1-03', selected: false, decision: 'reject', comment: '' });
  // Only fields the server accepts (it refuses unknown ones).
  for (const i of body.items) for (const k of Object.keys(i)) assert.ok(['id', 'selected', 'decision', 'comment', 'showcase'].includes(k), k);
});

test('an empty draft is never sent', () => {
  assert.equal(feedbackBody(1, emptyDraft()), null);
  assert.equal(feedbackBody(1, { note: '  \n', items: { 'R1-01': { shortlist: false, decision: null, comment: ' ', scenes: [] } } }), null);
  assert.equal(feedbackBody(null, { note: 'x', items: {} }), null);
  assert.equal(draftCounts(emptyDraft()).total, 0);
  assert.ok(feedbackBody(1, { note: 'x', items: {} }));
});

test('the gallery opens on the latest round that has designs', () => {
  assert.equal(openingRound([{ n: 1, concepts: [{}] }, { n: 2, concepts: [{}] }]), 2);
  assert.equal(openingRound([{ n: 1, concepts: [{}] }, { n: 2, concepts: [] }]), 1);
  assert.equal(openingRound([{ n: 1, concepts: [] }, { n: 2, concepts: [] }]), 2);
  assert.equal(openingRound([]), null);
});

test('the revision tells new designs from other changes', () => {
  const shown = { rounds: 1, concepts: 4, events: 9, last_event: 'a' };
  assert.equal(revisionChange(shown, { ...shown }), null);
  assert.equal(revisionChange(shown, { ...shown, concepts: 7, rounds: 2 }), 'designs');
  assert.equal(revisionChange(shown, { ...shown, rounds: 2 }), 'state');
  assert.equal(revisionChange(shown, { ...shown, events: 10 }), 'state');
  assert.equal(revisionChange(undefined, shown), null);
});

test('the caption follows the record of a product photo, else the design', () => {
  const c = { stone_sources: ['S2'], simulated_stones: ['diamond'] };
  assert.deepEqual(disclosure(c, null), { kind: 'photo', sources: ['S2'], mixed: true });
  assert.deepEqual(disclosure(c, { preservation: 'creative', stone_sources: [], simulated_stones: ['jade-lavender'] }),
    { kind: 'simulated', sources: [], mixed: false });
  assert.deepEqual(disclosure(c, { preservation: 'strict', stone_sources: ['S1'], simulated_stones: [] }),
    { kind: 'photo', sources: ['S1'], mixed: false });
  // A record without a known kind is not trusted.
  assert.equal(disclosure(c, { note: 'x' }).kind, 'photo');
  assert.equal(disclosure({ stone_sources: [], simulated_stones: [] }, null).kind, 'none');
  const vi = captionText('vi', disclosure(c, null), true);
  assert.match(vi, /S2/);
  assert.match(vi, /viền, cạnh, mặt sau và ánh sáng được dựng lại/);
  assert.match(vi, /mô phỏng/);
  assert.match(captionText('en', disclosure(c, null), false), /3D preview.*S2.*rim, sides, back and the lighting are reconstructed/);
  assert.match(captionText('en', { kind: 'simulated', sources: [] }, true), /simulated/);
});

test('every server error code has a message in both languages', () => {
  const codes = ['offline', 'server', 'project_unreadable', 'invalid_json', 'invalid_feedback', 'invalid_decision', 'not_found',
    'too_large', 'note_too_long', 'comment_too_long', 'unknown_concept', 'unknown_round', 'approval_final', 'too_many_photos',
    'photo_duplicate', 'photo_busy', 'invalid_scene', 'retry', 'empty_feedback'];
  for (const code of codes) {
    const [en, vi] = [errorText('en', code, 'raw english'), errorText('vi', code, 'raw english')];
    assert.ok(en && vi && en !== vi, code);
    assert.ok(!vi.includes('raw english'), code);
  }
  assert.match(errorText('vi', 'too_many_photos', null, 8), /8/);
  // A code nobody translated: the general message, with the server's text for diagnosis.
  assert.equal(errorText('vi', 'brand_new', 'raw english'), 'Đã có lỗi xảy ra. (raw english)');
  assert.equal(errorText('xx', 'offline'), errorText('en', 'offline'));
});

test('an assumed stone size is never shown as a plain size', () => {
  assert.equal(sizeText({ size_mm: [18, 18, 4], size_assumed: true }, 'assumed size'), ' · 18 × 18 × 4 mm (assumed size)');
  assert.equal(sizeText({ size_mm: [18, 18, 0] }, 'assumed size'), ' · 18 × 18 mm');
  assert.equal(sizeText({ size_mm: null }, 'assumed size'), '');
});

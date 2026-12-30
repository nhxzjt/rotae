import { invoke } from '@tauri-apps/api/core';
import { prefs, savePrefs } from './menu.js';
import { h, key } from './ui.js';

const FIELDS = {
  password: (op) => ({ key: 'password', label: 'Password', type: 'password', confirm: op === 'protect' || op === 'encrypt' }),
  text: () => ({ key: 'text', label: 'Watermark text' }),
};

const EXAMPLES = {
  image: ['under 1 MB', '1600 wide, JPG', 'remove the location, then zip'],
  video: ['under 10 MB', 'keep the first 30 seconds, 720p', 'remove the sound'],
  audio: ['MP3 under 5 MB', 'remove the noise', 'keep 1:20 to 2:00'],
  pdf: ['under 5 MB', 'keep pages 1-3', 'remove the last page, set a password'],
  office: ['to PDF', 'to PDF, then set a password'],
};

const EXAMPLES_VI = {
  image: ['dưới 1 MB', 'rộng 1600, JPG', 'xóa vị trí rồi nén zip'],
  video: ['dưới 10 MB', 'giữ 30 giây đầu, 720p', 'tắt tiếng'],
  audio: ['MP3 dưới 5 MB', 'khử ồn', 'giữ từ 1:20 đến 2:00'],
  pdf: ['dưới 5 MB', 'giữ trang 1-3', 'bỏ trang cuối, đặt mật khẩu'],
  office: ['sang PDF', 'sang PDF rồi đặt mật khẩu'],
};

export const examplesFor = (kind) => (document.documentElement.lang === 'vi' ? EXAMPLES_VI : EXAMPLES)[kind] || [];

export const understood = (plan) => plan.steps.length > 0 && !plan.unknown.length && !plan.problems.length;

export function planItem(plan, words) {
  const steps = plan.steps.map((s) => s.action);
  const ask = plan.steps.flatMap((s, at) => (s.ask ? [{ ...FIELDS[s.ask](s.action.op), at }] : []));
  return {
    label: words,
    title: words,
    said: true,
    action: steps.length === 1 ? steps[0] : { op: 'chain', steps },
    ...(ask.length ? { ask } : {}),
  };
}

export function withAnswers(action, answers) {
  if (action?.op !== 'chain') return { ...action, ...Object.assign({}, ...answers.map((a) => a.value)) };
  const steps = action.steps.map((s, i) => ({ ...s, ...Object.assign({}, ...answers.filter((a) => a.at === i).map((a) => a.value)) }));
  return { ...action, steps };
}

export function keepAsRecipe(plan, words, kind) {
  const q = prefs();
  const steps = plan.steps.map((s) => ({ name: s.label, action: s.action }));
  savePrefs({ ...q, recipes: [...(q.recipes || []), { id: Math.random().toString(36).slice(2, 9), name: words, kind, steps }] });
}

export async function planFor(words, paths) {
  const plan = await invoke('plan_words', { words, paths });
  return { ...plan, words };
}

const list = (words) => words.flatMap((w, i) => [i ? ', ' : '', h('q', { translate: 'no' }, w)]);

export function planLines(plan, { option, run, kind }) {
  const steps = h('div', { class: 'chain' }, plan.steps.map((s) => h('span', { class: 'step' }, s.label)));
  const sure = understood(plan);
  const doubts = [
    plan.unknown.length > 0 && h('p', { class: 'doubt' }, h('span', {}, 'Not understood:'), ' ', ...list(plan.unknown)),
    ...plan.problems.map((p) => h('p', { class: 'doubt' }, p)),
  ];
  const saved = key('Save as recipe', () => {
    keepAsRecipe(plan, plan.words, kind);
    saved.textContent = 'Saved';
    saved.disabled = true;
  });
  const controls = [
    !sure && plan.steps.length > 0 && !plan.problems.length && key('Run these steps anyway', run),
    sure && !plan.steps.some((s) => s.ask) && saved,
  ].filter(Boolean);
  return h(
    'div',
    { class: 'group said', role: 'group', 'aria-label': 'In your words' },
    h('b', {}, 'In your words'),
    h('div', {}, plan.steps.length > 0 && (sure ? option(steps) : h('div', { class: 'maybe' }, steps)), h('div', { role: 'status' }, doubts), controls.length > 0 && h('div', { class: 'keys' }, controls)),
  );
}

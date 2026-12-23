import { h } from '../dom.js';

const root = document.getElementById('toasts');

/** `kind` is ok, warn or bad. */
export function showToast(kind, text) {
  const toast = h('button', { class: `toast ${kind}`, onclick: () => toast.remove() }, text);
  root.append(toast);
  setTimeout(() => toast.remove(), kind === 'ok' ? 4000 : 9000);
}

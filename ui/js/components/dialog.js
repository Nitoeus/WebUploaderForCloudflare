import { h } from '../dom.js';
import { t } from '../i18n.js';

/** Opens a modal window. It is removed from the page when closed. */
export function openDialog(label, className) {
  const body = h('div', { class: 'dialog-body' });
  const dialog = h('dialog', { class: className, 'aria-label': label, onclose: () => dialog.remove() }, body);
  document.body.append(dialog);
  dialog.showModal();
  return { dialog, body };
}

/** Asks before something is removed. Resolves true only for the confirm button. */
export function confirmDialog({ title, text, confirm }) {
  return new Promise((resolve) => {
    const { dialog, body } = openDialog(title, 'narrow');
    const cancel = h('button', { onclick: () => dialog.close() }, t('action.cancel'));
    body.append(
      h('h2', {}, title),
      h('p', {}, text),
      h('div', { class: 'dialog-actions' },
        h('span', { class: 'spacer' }),
        cancel,
        h('button', { class: 'danger', onclick: () => dialog.close('yes') }, confirm)));
    dialog.addEventListener('close', () => resolve(dialog.returnValue === 'yes'));
    cancel.focus();
  });
}

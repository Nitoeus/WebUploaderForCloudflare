import { h, icon } from '../dom.js';
import { t } from '../i18n.js';

export function renderTokenNotice(actions) {
  return h('div', { class: 'notice warn' },
    h('span', {}, t('token.missingNotice')),
    h('button', { class: 'link', onclick: actions.settings }, t('token.openSettings')));
}

/** Shown instead of the sites while their file cannot be read. */
export function renderLoadError(text, retry) {
  return h('div', { class: 'notice bad' }, h('span', {}, text), h('button', { onclick: retry }, t('action.retry')));
}

export function renderEmpty(actions) {
  return h('div', { class: 'empty' },
    h('img', { src: 'assets/icon.svg', alt: '' }),
    h('h2', {}, t('empty.title')),
    h('p', {}, t('empty.text')),
    h('button', { class: 'primary', onclick: actions.add }, icon('plus'), t('header.add')));
}

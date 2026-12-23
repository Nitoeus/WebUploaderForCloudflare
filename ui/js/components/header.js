import { h, icon } from '../dom.js';
import { t } from '../i18n.js';

const button = (name, label, onclick, kind) =>
  h('button', { class: kind, title: label, 'aria-label': label, onclick }, icon(name), h('span', { class: 'label' }, label));

export function renderHeader(root, actions) {
  root.replaceChildren(
    h('div', { class: 'brand' },
      h('img', { src: 'assets/icon.svg', alt: '' }),
      h('h1', {}, 'Web Uploader ', h('span', { class: 'muted' }, 'for Cloudflare'))),
    h('span', { class: 'spacer' }),
    button('refresh', t('header.refresh'), actions.refreshAll),
    button('settings', t('header.settings'), actions.settings),
    button('plus', t('header.add'), actions.add, 'primary'),
  );
}

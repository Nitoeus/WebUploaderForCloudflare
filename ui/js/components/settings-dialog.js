import { api } from '../api.js';
import { h, icon } from '../dom.js';
import { LANGUAGES, messageText, t } from '../i18n.js';
import { store } from '../store.js';
import { update } from '../update.js';
import { confirmDialog, openDialog } from './dialog.js';
import { versionRow } from './update-panel.js';

const INTERVALS = [0, 5, 15, 30, 60];
const THEMES = ['system', 'light', 'dark'];
const PERMISSIONS = [
  ['Account · Workers Scripts · Edit', 'permission.workers'],
  ['Account · Cloudflare Pages · Edit', 'permission.pages'],
  ['Account · Account Settings · Read', 'permission.account'],
  ['Zone · Zone · Read', 'permission.zone'],
  ['Zone · Workers Routes · Read', 'permission.zone'],
];

function select(label, options, value, onpick) {
  const input = h('select', { onchange: () => onpick(input.value) },
    options.map(([key, text]) => h('option', { value: key }, text)));
  input.value = value;
  return h('label', { class: 'field' }, h('span', {}, label), input);
}

export function openSettings({ change, accessChanged, checkUpdate }) {
  const { dialog, body } = openDialog(t('settings.title'));
  /** Result of the last connection test: { accounts } or { error }. */
  let access = null;
  let working = false;

  async function test() {
    working = true;
    render();
    try {
      access = { accounts: await api.listAccounts() };
    } catch (error) {
      access = { error };
    }
    working = false;
    render();
  }

  async function saveToken(event) {
    event.preventDefault();
    const { value } = body.querySelector('input[type=password]');
    if (!value.trim()) return;
    try {
      await api.setToken(value);
    } catch (error) {
      access = { error };
      render();
      return;
    }
    await test();
    await accessChanged();
    render();
  }

  async function deleteToken() {
    const sure = await confirmDialog({ title: t('token.deleteTitle'), text: t('token.deleteText'), confirm: t('token.delete') });
    if (!sure) return;
    try {
      await api.clearToken();
      access = null;
    } catch (error) {
      access = { error };
    }
    await accessChanged();
    render();
  }

  async function apply(settings) {
    await change(settings);
    render();
  }

  async function check() {
    const done = checkUpdate();
    render();
    await done;
    render();
  }

  function accountSelect() {
    if (!access?.accounts || access.accounts.length < 2) return null;
    const options = access.accounts.map(({ id, name }) => [id, name || id]);
    return select(t('token.account'), options, store.settings.accountId ?? options[0][0], async (accountId) => {
      await apply({ accountId });
      await accessChanged();
    });
  }

  function tokenForm() {
    const { hasToken } = store;
    return h('form', { class: 'field', onsubmit: saveToken },
      h('div', { class: 'row' },
        h('input', {
          type: 'password', autocomplete: 'off', spellcheck: 'false', disabled: working,
          'aria-label': t('token.title'), placeholder: t(hasToken ? 'token.replace' : 'token.paste'),
        }),
        h('button', { class: 'primary', disabled: working }, t('action.save'))));
  }

  function permissionList() {
    return h('details', {},
      h('summary', {}, t('permission.title')),
      h('ul', { class: 'permissions' }, PERMISSIONS.map(([name, use]) =>
        h('li', {}, h('span', { class: 'mono' }, name), h('div', { class: 'muted small' }, t(use))))));
  }

  function tokenSection() {
    const { hasToken } = store;
    return h('section', { class: 'section' },
      h('h3', {}, t('token.title')),
      h('p', {},
        h('strong', { class: hasToken ? 'ok' : 'bad' }, t(hasToken ? 'token.saved' : 'token.none')),
        h('span', { class: 'muted' }, ` · ${t('token.encrypted')}`)),
      tokenForm(),
      h('div', { class: 'row' },
        hasToken && h('button', { onclick: test, disabled: working }, icon('refresh', working), t('token.test')),
        hasToken && h('button', { class: 'danger', onclick: deleteToken, disabled: working }, t('token.delete')),
        h('button', { class: 'link', onclick: () => api.openTokenPage() }, t('token.create'))),
      access?.error && h('div', { class: 'notice bad', role: 'alert' }, messageText(access.error)),
      access?.accounts && h('div', { class: 'notice ok' }, t('token.works')),
      accountSelect(),
      permissionList());
  }

  function generalSection() {
    const { settings } = store;
    const languages = [['', t('settings.system')], ...Object.entries(LANGUAGES)];
    const themes = THEMES.map((theme) => [theme, t(`theme.${theme}`)]);
    const intervals = INTERVALS.map((minutes) => [minutes, minutes ? t('settings.minutes', { minutes }) : t('settings.off')]);
    return h('section', { class: 'section' },
      h('h3', {}, t('settings.general')),
      h('div', { class: 'pair' },
        select(t('settings.language'), languages, settings.language ?? '', (language) => apply({ language: language || null })),
        select(t('settings.theme'), themes, settings.theme, (theme) => apply({ theme })),
        select(t('settings.interval'), intervals, settings.checkIntervalMin,
          (minutes) => apply({ checkIntervalMin: Number(minutes) }))),
      versionRow(update, check));
  }

  function render() {
    // Redrawing would drop the keyboard focus from the list that was just changed.
    const focused = [...body.querySelectorAll('select')].indexOf(document.activeElement);
    body.replaceChildren(
      h('h2', {}, t('settings.title')),
      generalSection(),
      tokenSection(),
      h('div', { class: 'dialog-actions' },
        h('span', { class: 'spacer' }),
        h('button', { onclick: () => dialog.close() }, t('action.close'))));
    body.querySelectorAll('select')[focused]?.focus();
  }

  render();
}

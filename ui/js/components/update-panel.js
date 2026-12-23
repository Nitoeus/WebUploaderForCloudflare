import { h } from '../dom.js';
import { messageText, t } from '../i18n.js';

const NOTES = { checking: 'update.checking', checkFailed: 'update.checkFailed', latest: 'update.latest' };
const megabytes = (bytes) => (bytes / 1_048_576).toFixed(1);

function downloading({ version, done, total }) {
  return [
    h('div', { class: 'row' },
      h('h2', {}, t('update.downloading', { version })),
      h('span', { class: 'spacer' }),
      total > 0 && h('span', { class: 'muted' }, `${megabytes(done)} / ${megabytes(total)} MB`)),
    h('progress', { value: done, max: total || 1, 'aria-label': t('update.downloading', { version }) }),
    h('p', { class: 'muted' }, t('update.downloadingNote')),
  ];
}

function offer({ phase, version, current, canInstall, error }, actions, publishing) {
  const failed = phase === 'failed';
  const install = failed ? 'update.retry' : canInstall ? 'update.install' : 'update.openPage';
  return [
    h('h2', {}, failed ? messageText(error) : t('update.available', { version })),
    h('p', { class: 'muted' }, t('update.current', { version: current })),
    h('div', { class: 'row' },
      h('button', {
        class: 'primary', disabled: publishing, title: publishing && t('update.publishing'), onclick: actions.installUpdate,
      }, t(install)),
      h('button', { onclick: actions.updateNotes }, t('update.notes')),
      h('button', { class: 'plain', onclick: actions.postponeUpdate }, t('update.later'))),
  ];
}

/** Shown above the sites, only while there is something to say. */
export function renderUpdatePanel(root, update, actions, publishing) {
  const postponed = update.later !== null && update.later === update.version;
  const content = update.phase === 'downloading' ? downloading(update)
    : ['available', 'failed'].includes(update.phase) && !postponed ? offer(update, actions, publishing)
      : [];
  root.hidden = !content.length;
  root.replaceChildren(...(content.length ? [h('div', { class: 'update-card' }, content)] : []));
}

/** The version and the check button in the settings. */
export function versionRow(update, check) {
  const note = NOTES[update.phase];
  const text = [t('update.version', { version: update.current }), note && t(note)].filter(Boolean).join(' · ');
  const busy = ['checking', 'downloading'].includes(update.phase);
  return h('div', { class: 'row' },
    h('span', {}, text),
    h('span', { class: 'spacer' }),
    h('button', { onclick: check, disabled: busy }, t('update.check')));
}

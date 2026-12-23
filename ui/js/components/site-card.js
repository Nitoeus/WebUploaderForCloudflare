import { h, icon } from '../dom.js';
import { formatDate, messageText, t } from '../i18n.js';
import { isPublishing, store } from '../store.js';

const DAY = 86_400_000;
const CERTIFICATE_WARNING_DAYS = 14;
const MAX_CHANGES = 999;

const fact = (name, value, kind = '', title) =>
  h('li', { title }, h('span', { class: 'name' }, name), h('span', { class: `value ${kind}` }, value));

/** The last two folders of a Windows path. */
function shortPath(path) {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts.length > 2 ? `…\\${parts.slice(-2).join('\\')}` : path;
}

function badge(status) {
  if (!status) return h('span', { class: 'badge' }, t('status.checking'));
  if (status.http.ok) return h('span', { class: 'badge ok' }, t('status.online'));
  const text = status.http.status ? t('status.error', { status: status.http.status }) : t('status.offline');
  return h('span', { class: 'badge bad' }, text);
}

function responseFact({ http }) {
  if (http.ok) return fact(t('fact.response'), `${http.ms} ms`);
  return fact(t('fact.response'), http.error ? messageText(http.error) : `HTTP ${http.status}`, 'bad');
}

function certificateFact({ certExpiry }) {
  const name = t('fact.certificate');
  if (!certExpiry) return fact(name, t('certificate.unknown'), 'muted');
  const days = Math.floor((new Date(certExpiry) - Date.now()) / DAY);
  if (days < 0) return fact(name, t('certificate.expired'), 'bad', formatDate(certExpiry));
  return fact(name, t('certificate.days', { days }), days < CERTIFICATE_WARNING_DAYS ? 'warn' : '', formatDate(certExpiry));
}

function deployFact(site, { lastDeploy, lastDeployError }) {
  const name = t('fact.lastPublish');
  if (lastDeploy) return fact(name, formatDate(lastDeploy.at), '', t('publish.version', { id: lastDeploy.id }));
  if (lastDeployError) return fact(name, messageText(lastDeployError), 'warn');
  if (site.lastPublishAt) return fact(name, formatDate(site.lastPublishAt));
  return fact(name, t('publish.unknown'), 'muted');
}

function changesFact({ changes }) {
  if (!changes) return null;
  const name = t('fact.changes');
  if (changes.method === 'none') return fact(name, t('changes.afterFirst'), 'muted');
  if (!changes.count) return fact(name, t('changes.none'), 'ok');
  const count = changes.count >= MAX_CHANGES ? `${MAX_CHANGES}+` : changes.count;
  return fact(name, t('changes.count', { count }), 'warn');
}

function facts(site, status) {
  if (!status) return h('ul', { class: 'facts' }, fact(t('fact.response'), '…', 'muted'));
  const publishes = site.deployKind !== 'monitor';
  return h('ul', { class: 'facts' },
    responseFact(status),
    certificateFact(status),
    publishes && deployFact(site, status),
    publishes && changesFact(status));
}

function folderLine(site, status, actions) {
  if (site.deployKind === 'monitor') return null;
  if (status?.folderMissing) {
    return h('div', { class: 'notice bad' },
      h('strong', {}, t('folder.missingTitle')),
      h('span', { class: 'mono' }, site.folder),
      h('span', {}, t('folder.missingText')),
      h('button', { 'data-action': 'folder', onclick: () => actions.changeFolder(site) }, t('folder.pickNew')));
  }
  return h('div', { class: 'folder' },
    icon('folder'),
    h('span', { class: 'mono', title: site.folder }, site.folder ? shortPath(site.folder) : t('folder.none')),
    h('button', { class: 'link', 'data-action': 'folder', onclick: () => actions.changeFolder(site) }, t('folder.change')));
}

function publishButton(site, folderMissing, actions) {
  const running = isPublishing() && store.run.siteId === site.id;
  return h('button', {
    class: 'primary',
    'data-action': 'publish',
    title: t('publish.hint'),
    disabled: isPublishing() || !site.folder || folderMissing,
    onclick: () => actions.publish(site),
  }, icon(running ? 'refresh' : 'upload', running), t(running ? 'publish.running' : 'publish.start'));
}

export function renderCard(site, actions) {
  const status = store.statuses.get(site.id);
  const checking = store.checking.has(site.id);
  const publishes = site.deployKind !== 'monitor';
  const folderMissing = !!status?.folderMissing;
  const hasFolder = !!site.folder && !folderMissing;
  const small = (action, name, label, onclick, spin) =>
    h('button', { class: 'icon-only', 'data-action': action, title: label, 'aria-label': label, onclick }, icon(name, spin));
  const place = t(`kind.${site.deployKind}`);

  return h('article', { class: 'card', 'aria-busy': String(checking) },
    h('div', { class: 'card-head' },
      h('div', {},
        h('h2', {}, site.name),
        h('div', { class: 'muted small' }, publishes ? `${place} · ${site.cfName}` : place)),
      badge(status)),
    facts(site, status),
    folderLine(site, status, actions),
    h('div', { class: 'card-actions' },
      publishes && publishButton(site, folderMissing, actions),
      h('div', { class: 'row' },
        h('button', { 'data-action': 'open', onclick: () => actions.openSite(site) }, icon('open'), t('action.openSite')),
        h('span', { class: 'spacer' }),
        hasFolder && small('explorer', 'folder', t('action.openFolder'), () => actions.openFolder(site)),
        hasFolder && small('code', 'code', t('action.openCode'), () => actions.openCode(site)),
        small('refresh', 'refresh', t('action.check'), () => actions.refresh(site), checking),
        small('edit', 'edit', t('action.edit'), () => actions.edit(site)))));
}

import { api } from './api.js';
import { h } from './dom.js';
import { messageText, setLanguage, t } from './i18n.js';
import { checkSite, isPublishing, loadState, saveSettings, store } from './store.js';
import { setTheme } from './theme.js';
import { checkUpdate, installUpdate, postponeUpdate, update, watchUpdates } from './update.js';
import { renderHeader } from './components/header.js';
import { renderCard } from './components/site-card.js';
import { renderEmpty, renderLoadError, renderTokenNotice } from './components/notices.js';
import { appendLog, renderPublishPanel } from './components/publish-panel.js';
import { confirmDialog } from './components/dialog.js';
import { openSettings } from './components/settings-dialog.js';
import { openSiteForm } from './components/site-form.js';
import { showToast } from './components/toast.js';
import { renderUpdatePanel } from './components/update-panel.js';

const MAX_LOG = 2000;
const LOG_TRIM = 200;
const main = document.getElementById('main');
const panel = document.getElementById('publish');
const updatePanel = document.getElementById('update');
const cards = new Map();
let timer;
let askingToQuit = false;

/** Runs an action and shows its error, if any. */
async function attempt(action) {
  try {
    return await action();
  } catch (error) {
    showToast('bad', messageText(error));
    return undefined;
  }
}

const formHandlers = {
  saved: async (site) => {
    await loadState();
    renderMain();
    checkSite(site.id, updateCard);
  },
  removed: async (site) => {
    store.statuses.delete(site.id);
    await loadState();
    renderMain();
  },
};

const settingsHandlers = {
  change: (change) => attempt(async () => {
    await saveSettings(change);
    if ('language' in change) await setLanguage(change.language);
    if ('checkIntervalMin' in change) scheduleChecks();
    setTheme(store.settings.theme);
    renderAll();
  }),
  checkUpdate,
  accessChanged: async () => {
    await loadState();
    renderMain();
    refreshAll();
  },
};

const actions = {
  add: () => openSiteForm(null, formHandlers),
  edit: (site) => openSiteForm(site, formHandlers),
  settings: () => attempt(async () => {
    await loadState();
    openSettings(settingsHandlers);
  }),
  refreshAll,
  refresh: (site) => checkSite(site.id, updateCard),
  openSite: (site) => attempt(() => api.openSite(site.id)),
  openFolder: (site) => attempt(() => api.openSiteFolder(site.id)),
  openCode: (site) => attempt(() => api.openInCode(site.id)),
  changeFolder: (site) => attempt(() => changeFolder(site)),
  publish,
  cancelPublish: () => attempt(() => api.cancelPublish(store.run.siteId)),
  installUpdate: () => attempt(installUpdate),
  updateNotes: () => attempt(() => api.openUpdatePage(update.version)),
  postponeUpdate,
  closePanel: () => {
    store.run = null;
    renderPanel();
  },
  toggleLog: () => {
    store.run.showLog = !store.run.showLog;
    renderPanel();
  },
};

async function changeFolder(site) {
  const picked = await api.pickFolder(t('folder.pickTitle', { name: site.name }), site.folder);
  if (!picked) return;
  const warnings = await api.changeSiteFolder(site.id, picked.folder);
  await loadState();
  checkSite(site.id, updateCard);
  if (warnings.length) showToast('warn', [t('folder.savedCheck'), ...warnings.map(messageText)].join(' '));
  else showToast('ok', t('folder.saved', { name: site.name }));
}

async function publish(site) {
  if (isPublishing()) return;
  const run = { siteId: site.id, name: site.name, hasBuild: !!site.buildCommand, steps: {}, log: [], showLog: false, done: null };
  store.run = run;
  renderAll();
  await attempt(async () => {
    try {
      await api.publish(site.id);
    } catch (error) {
      if (run.done) throw error;
      // Without this the panel would stay "publishing" forever.
      run.done = { ok: false, message: error };
    }
  });
  await attempt(loadState);
  renderAll();
  checkSite(site.id, updateCard);
}

function onPublishEvent(siteId, event) {
  const { run } = store;
  if (!run || run.siteId !== siteId) return;
  if (event.type === 'log' || event.type === 'note') {
    addLogEntry(run, event.type === 'log' ? event.line : event.message);
    return;
  }
  if (event.type === 'step') {
    run.steps[event.step] = event.state;
  } else {
    run.done = event;
    if (!event.ok) run.showLog = run.log.length > 0;
    renderMain();
  }
  renderPanel();
}

function addLogEntry(run, entry) {
  run.log.push(entry);
  if (run.log.length > MAX_LOG) {
    run.log.splice(0, LOG_TRIM);
    renderPanel();
  } else {
    appendLog(panel, entry);
  }
}

function refreshAll() {
  store.sites.forEach((site) => checkSite(site.id, updateCard));
}

function scheduleChecks() {
  clearInterval(timer);
  const minutes = store.settings.checkIntervalMin;
  if (minutes > 0) timer = setInterval(refreshAll, minutes * 60_000);
}

function updateCard(id) {
  const site = store.sites.find((known) => known.id === id);
  const old = cards.get(id);
  if (!site || !old) return;
  const card = renderCard(site, actions);
  const focused = old.contains(document.activeElement) ? document.activeElement.dataset.action : null;
  old.replaceWith(card);
  cards.set(id, card);
  if (focused) card.querySelector(`[data-action="${focused}"]`)?.focus();
}

function renderMain() {
  cards.clear();
  for (const site of store.sites) cards.set(site.id, renderCard(site, actions));
  const content = cards.size ? h('div', { class: 'grid' }, [...cards.values()]) : renderEmpty(actions);
  main.replaceChildren(...(store.hasToken ? [] : [renderTokenNotice(actions)]), content);
}

function renderPanel() {
  renderPublishPanel(panel, store.run, actions);
}

function renderUpdate() {
  renderUpdatePanel(updatePanel, update, actions, isPublishing());
}

function renderAll() {
  renderHeader(document.getElementById('header'), actions);
  renderMain();
  renderPanel();
  renderUpdate();
}

/** The window asks this instead of closing while a publish runs. */
async function confirmQuit() {
  if (askingToQuit) return;
  askingToQuit = true;
  const sure = await confirmDialog({ title: t('quit.title'), text: t('quit.text'), confirm: t('quit.confirm') });
  askingToQuit = false;
  if (sure) await attempt(api.quit);
}

async function showSites() {
  try {
    await loadState();
  } catch (error) {
    main.replaceChildren(renderLoadError(messageText(error), showSites));
    return;
  }
  await setLanguage(store.settings.language);
  setTheme(store.settings.theme);
  renderAll();
  refreshAll();
  scheduleChecks();
}

async function start() {
  setTheme('system');
  await setLanguage();
  await attempt(() => api.onPublishEvent(onPublishEvent));
  await attempt(() => api.onCloseRequested(confirmQuit));
  await showSites();
  await attempt(() => watchUpdates(renderUpdate));
}

start();

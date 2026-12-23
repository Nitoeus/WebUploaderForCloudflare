import { api } from './api.js';

/** Everything the interface shows. Views read it; only this module and main.js change it. */
export const store = {
  sites: [],
  settings: {},
  hasToken: false,
  /** Site id → last known status. Kept on screen while a new check runs. */
  statuses: new Map(),
  /** Site id → number of the running check; an older answer is ignored. */
  checking: new Map(),
  /** The publish shown in the bottom panel. */
  run: null,
};

let checkNumber = 0;

export async function loadState() {
  Object.assign(store, await api.getState());
}

export async function saveSettings(change) {
  const settings = { ...store.settings, ...change };
  await api.saveSettings(settings);
  store.settings = settings;
}

/** Checks one site; `changed` runs when the check starts and ends. */
export async function checkSite(id, changed) {
  const number = ++checkNumber;
  store.checking.set(id, number);
  changed(id);
  let status = null;
  try {
    status = await api.siteStatus(id);
  } catch {
    // The site was removed meanwhile.
  }
  if (store.checking.get(id) !== number) return;
  store.checking.delete(id);
  if (status) store.statuses.set(id, status);
  changed(id);
}

export const isPublishing = () => !!store.run && !store.run.done;

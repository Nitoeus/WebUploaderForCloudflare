import { api } from './api.js';

const DAY = 24 * 60 * 60_000;
/** The network may not be ready right after Windows starts. */
const RETRY = 10 * 60_000;

/** `phase`: unknown, checking, checkFailed, latest, available, downloading or failed. */
export const update = { phase: 'unknown', current: '', canInstall: false, version: null, done: 0, total: 0, error: null, later: null };

let changed = () => {};
let timer;

function set(change) {
  Object.assign(update, change);
  changed();
}

/** Asks GitHub for a newer version. Nothing is downloaded. */
export async function checkUpdate() {
  if (update.phase === 'checking' || update.phase === 'downloading') return;
  clearTimeout(timer);
  set({ phase: 'checking' });
  try {
    const version = await api.checkUpdate();
    set({ phase: version ? 'available' : 'latest', version });
    timer = setTimeout(checkUpdate, DAY);
  } catch {
    set({ phase: 'checkFailed' });
    timer = setTimeout(checkUpdate, RETRY);
  }
}

/** Only called by the user. The program closes when the installer starts. */
export async function installUpdate() {
  if (!update.canInstall) {
    await api.openUpdatePage(update.version);
    return;
  }
  set({ phase: 'downloading', done: 0, total: 0 });
  try {
    await api.installUpdate(update.version);
  } catch (error) {
    set({ phase: 'failed', error });
  }
}

/** Hides the panel for this version until the next start. */
export function postponeUpdate() {
  set({ later: update.version });
}

/** Checks now and once a day; `onchange` runs whenever something to show changes. */
export async function watchUpdates(onchange) {
  changed = onchange;
  const { preview, ...info } = await api.updateInfo();
  set(info);
  await api.onUpdateProgress((progress) => set(progress));
  if (preview) set({ phase: preview, version: '1.1.0', done: 3_565_158, total: 5_662_310 });
  else await checkUpdate();
}

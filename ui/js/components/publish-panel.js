import { h, icon } from '../dom.js';
import { messageText, t } from '../i18n.js';

const STEPS = ['build', 'deploy', 'verify'];
const STEP_ICON = { run: 'refresh', ok: 'check', fail: 'cross' };

const entryText = (entry) => (typeof entry === 'string' ? entry : `» ${messageText(entry)}`);

function stepLabel(step, state) {
  return h('span', { class: `step ${state ?? ''}` }, icon(STEP_ICON[state] ?? 'dot', state === 'run'), t(`step.${step}`));
}

function toolbar(run, actions) {
  const steps = STEPS.filter((step) => step !== 'build' || run.hasBuild);
  return h('div', { class: 'steps' },
    h('strong', {}, run.name),
    steps.map((step) => stepLabel(step, run.steps[step])),
    h('span', { class: 'spacer' }),
    h('button', { onclick: actions.toggleLog, 'aria-expanded': String(run.showLog) }, t(run.showLog ? 'log.hide' : 'log.show')),
    run.done
      ? h('button', { onclick: actions.closePanel }, t('action.close'))
      : h('button', { class: 'danger', onclick: actions.cancelPublish }, icon('stop'), t('publish.cancel')));
}

export function renderPublishPanel(root, run, actions) {
  root.hidden = !run;
  root.replaceChildren();
  if (!run) return;
  root.append(toolbar(run, actions));
  if (run.done) {
    root.append(h('div', { class: `notice ${run.done.ok ? 'ok' : 'bad'}`, role: 'alert' }, messageText(run.done.message)));
  }
  if (run.showLog) {
    const log = h('pre', { class: 'log', tabindex: '0', 'aria-label': t('log.title') },
      run.log.map((entry) => `${entryText(entry)}\n`));
    root.append(log);
    log.scrollTop = log.scrollHeight;
  }
}

/** Adds one entry without redrawing. Follows the end unless the user scrolled up. */
export function appendLog(root, entry) {
  const log = root.querySelector('.log');
  if (!log) return;
  const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  log.append(`${entryText(entry)}\n`);
  if (atEnd) log.scrollTop = log.scrollHeight;
}

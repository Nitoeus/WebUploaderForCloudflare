import { api } from '../api.js';
import { h, icon } from '../dom.js';
import { messageText, t } from '../i18n.js';
import { confirmDialog, openDialog } from './dialog.js';

const KINDS = ['worker', 'pages', 'monitor'];

const cleanDomain = (text) => text.toLowerCase().replace(/^https?:\/\//, '').replace(/\/.*$/, '');
const splitList = (text) => text.split(/[\s,]+/).filter(Boolean);
const withSlash = (path) => (path.startsWith('/') ? path : `/${path}`);

const field = (label, hint, input) =>
  h('label', { class: 'field' }, h('span', {}, label), input, h('span', { class: 'muted small' }, hint));

function show(box, text) {
  box.textContent = text;
  box.hidden = !text;
}

/** Adds a site, or edits `site` when given. */
export function openSiteForm(site, { saved, removed }) {
  const title = site ? t('form.editTitle', { name: site.name }) : t('form.addTitle');
  const { dialog, body } = openDialog(title);

  const text = (value, placeholder) => h('input', { value: value ?? '', placeholder, spellcheck: 'false' });
  const lines = (value, placeholder) => h('textarea', { rows: 2, value, placeholder, spellcheck: 'false' });
  const domains = lines(site?.domains.join('\n') ?? '', 'example.com');
  const name = text(site?.name);
  const folder = h('input', { readonly: true, placeholder: t('form.folderEmpty'), value: site?.folder ?? '' });
  const build = text(site?.buildCommand, 'npm run build');
  const output = text(site?.outputDir ?? 'dist', 'dist');
  const cfName = text(site?.cfName, 'my-site');
  const paths = lines(site?.checkPaths.join('\n') ?? '/', '/');
  const note = h('div', { class: 'notice', hidden: true });
  const error = h('div', { class: 'notice bad', role: 'alert', hidden: true });
  const detectButton = h('button', { type: 'button', onclick: detect }, icon('refresh'), t('form.detect'));
  const radios = KINDS.map((kind) =>
    h('input', { type: 'radio', name: 'kind', value: kind, checked: kind === (site?.deployKind ?? 'worker'), onchange: showKind }));

  const cfField = field(t('form.cfName'), t('form.cfNameHint'), cfName);
  const pathsField = field(t('form.paths'), t('form.pathsHint'), paths);
  const projectSection = h('section', { class: 'section' },
    h('h3', {}, t('form.project')),
    h('div', { class: 'field' },
      h('span', {}, t('form.folder')),
      h('div', { class: 'row' },
        folder,
        h('button', { type: 'button', onclick: pickFolder }, icon('folder'), t('form.pickFolder')))),
    h('div', { class: 'pair' },
      field(t('form.build'), t('form.buildHint'), build),
      field(t('form.output'), t('form.outputHint'), output)));

  const domainList = () => splitList(domains.value).map(cleanDomain).filter(Boolean);
  const selectedKind = () => radios.find((radio) => radio.checked).value;

  function showKind() {
    const publishes = selectedKind() !== 'monitor';
    for (const part of [cfField, pathsField, projectSection]) part.hidden = !publishes;
  }

  async function pickFolder() {
    const picked = await api.pickFolder(t('form.pickFolder'), folder.value || null);
    if (!picked) return;
    const { info } = picked;
    folder.value = picked.folder;
    if (info.outputDir) output.value = info.outputDir;
    if (info.buildCommand && !build.value) build.value = info.buildCommand;
    if (info.workerName && !cfName.value) cfName.value = info.workerName;
  }

  async function detect() {
    const [domain] = domainList();
    if (!domain) {
      show(note, t('site.noDomain'));
      return;
    }
    detectButton.disabled = true;
    show(note, t('form.detecting'));
    try {
      const found = await api.detectHosting(domain);
      show(note, messageText(found.note));
      radios.forEach((radio) => { radio.checked = radio.value === found.kind; });
      if (found.cfName) cfName.value = found.cfName;
      showKind();
    } catch (failure) {
      show(note, messageText(failure));
    }
    detectButton.disabled = false;
  }

  function collect() {
    const list = domainList();
    const checkPaths = splitList(paths.value).map(withSlash);
    return {
      id: site?.id ?? crypto.randomUUID(),
      name: name.value.trim() || list[0] || '',
      domains: list,
      folder: folder.value || null,
      buildCommand: build.value.trim() || null,
      outputDir: output.value.trim() || null,
      deployKind: selectedKind(),
      cfName: cfName.value.trim() || null,
      checkPaths: checkPaths.length ? checkPaths : ['/'],
    };
  }

  /** Closes the form when the action works, else shows why it did not. */
  async function finish(action, done) {
    show(error, '');
    try {
      await action();
      dialog.close();
      await done();
    } catch (failure) {
      show(error, messageText(failure));
      error.scrollIntoView({ block: 'nearest' });
    }
  }

  async function save(event) {
    event.preventDefault();
    const result = collect();
    await finish(() => api.saveSite(result), () => saved(result));
  }

  async function remove() {
    const sure = await confirmDialog({
      title: t('remove.title', { name: site.name }),
      text: t('remove.text'),
      confirm: t('remove.confirm'),
    });
    if (sure) await finish(() => api.removeSite(site.id), () => removed(site));
  }

  const kindChoice = (kind, index) => h('label', { class: 'choice' },
    radios[index],
    h('span', {}, t(`kind.${kind}`), h('span', { class: 'muted small' }, ` · ${t(`kind.${kind}Hint`)}`)));

  body.append(h('h2', {}, title), h('form', { class: 'site-form', onsubmit: save },
    h('section', { class: 'section' },
      field(t('form.domains'), t('form.domainsHint'), domains),
      field(t('form.name'), t('form.nameHint'), name)),
    h('section', { class: 'section' },
      h('fieldset', { class: 'choices' }, h('legend', {}, t('form.kind')), KINDS.map(kindChoice)),
      h('div', { class: 'row' }, detectButton),
      note,
      cfField,
      pathsField),
    projectSection,
    error,
    h('div', { class: 'dialog-actions' },
      site && h('button', { type: 'button', class: 'danger', onclick: remove }, t('remove.confirm')),
      h('span', { class: 'spacer' }),
      h('button', { type: 'button', onclick: () => dialog.close() }, t('action.cancel')),
      h('button', { class: 'primary' }, t('action.save')))));
  showKind();
  domains.focus();
}

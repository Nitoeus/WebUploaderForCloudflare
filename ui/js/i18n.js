export const LANGUAGES = { en: 'English', tr: 'Türkçe' };
const FALLBACK = 'en';

const tables = {};
let current = FALLBACK;

async function load(language) {
  tables[language] ??= await fetch(`locales/${language}.json`).then((response) => response.json());
}

/** Uses the chosen language, else the system's when supported, else English. */
export async function setLanguage(choice) {
  const system = navigator.language.slice(0, 2).toLowerCase();
  const wanted = [choice, system].find((language) => language in LANGUAGES) ?? FALLBACK;
  await Promise.all([load(FALLBACK), load(wanted)]);
  current = wanted;
  document.documentElement.lang = wanted;
}

export function t(key, params = {}) {
  const text = tables[current]?.[key] ?? tables[FALLBACK]?.[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (match, name) => params[name] ?? match);
}

/** Text of a message or error sent by the backend. */
export function messageText(message) {
  return message?.key ? t(message.key, message.params) : t('error.unexpected', { detail: String(message) });
}

export function formatDate(iso) {
  return new Date(iso).toLocaleString(current, { dateStyle: 'medium', timeStyle: 'short' });
}

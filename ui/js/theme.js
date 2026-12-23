const systemDark = window.matchMedia('(prefers-color-scheme: dark)');
let choice = 'system';

function apply() {
  const dark = choice === 'dark' || (choice === 'system' && systemDark.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}

export function setTheme(theme) {
  choice = theme;
  apply();
}

systemDark.addEventListener('change', apply);

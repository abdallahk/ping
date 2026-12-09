// The console's words, in the language its page is served in. The English
// text is the key: a language's catalogue says each sentence its own way,
// and where it says nothing the English stands. The server picks the
// language (the picker's cookie, or else the browser's own languages) and
// loads its catalogue before every other script, so nothing is drawn twice.
'use strict';

/// The languages the console speaks, each named in itself, and which of
/// them are written from right to left.
const LOCALES = [
  ['en', 'English'],
  ['zh', '简体中文'],
  ['hi', 'हिन्दी'],
  ['es', 'Español'],
  ['ar', 'العربية', 'rtl'],
  ['fr', 'Français'],
  ['bn', 'বাংলা'],
  ['pt', 'Português'],
  ['ru', 'Русский'],
  ['id', 'Bahasa Indonesia'],
];

const I18N = {
  lang: document.documentElement.lang || 'en',
  catalog: {},
  /// The language's catalogue, from /i18n/<lang>.js.
  use(catalog) { I18N.catalog = catalog || {}; },
};
/// The locale for dates, numbers and times: the page's language, written
/// with the digits 0–9 everywhere, as the sentences' own numbers are.
I18N.locale = ['ar', 'bn'].includes(I18N.lang) ? I18N.lang + '-u-nu-latn' : I18N.lang;
I18N.plurals = new Intl.PluralRules(I18N.lang);

/// A sentence with its {names} filled in. Where a name stands for an
/// element (a command in code, a link), the sentence comes back as a list
/// of text and elements, which `h` takes as children; otherwise as text.
I18N.fill = function (text, vars) {
  if (!vars) return text;
  const parts = String(text).split(/(\{[A-Za-z_]\w*\})/);
  let nodes = false;
  const out = [];
  for (const part of parts) {
    const name = /^\{([A-Za-z_]\w*)\}$/.exec(part);
    if (name && Object.prototype.hasOwnProperty.call(vars, name[1])) {
      const value = vars[name[1]];
      if (value != null && typeof value === 'object') nodes = true;
      out.push(value);
    } else if (part !== '') {
      out.push(part);
    }
  }
  return nodes ? out : out.map((p) => (p == null ? '' : String(p))).join('');
};

/// The sentence in the page's language: `t('Back to {name}', { name })`.
/// The key must be written out whole, as a literal: the catalogues are
/// checked against the keys the scripts use.
function t(text, vars) {
  const said = I18N.catalog[text];
  return I18N.fill(typeof said === 'string' && said !== '' ? said : text, vars);
}

/// A count in words: `t.n(n, '{n} step', '{n} steps')`. English has two
/// forms; a catalogue gives each of its language's (Arabic has six), keyed
/// by the second, as `Intl.PluralRules` names them: zero, one, two, few, many, other.
t.n = function (n, one, other, vars) {
  const said = I18N.catalog[other];
  const all = Object.assign({ n }, vars || {});
  if (said && typeof said === 'object') {
    const form = said[I18N.plurals.select(n)] || said.other;
    if (typeof form === 'string' && form !== '') return I18N.fill(form, all);
  }
  return I18N.fill(n === 1 ? one : other, all);
};

/// A sentence the server sent (Setup's notes on a tool, a component's
/// help), in the page's language: the server marks each such sentence
/// `said!` where it writes it, and the catalogues say it. A sentence with
/// names filled in is matched to its pattern, and the names it carries are
/// said in turn. Anything else, such as a program's own output, is shown
/// as it came.
t.sent = function (text, depth) {
  if (text == null || text === '' || typeof text !== 'string') return text;
  const said = I18N.catalog[text];
  if (typeof said === 'string' && said !== '') return said;
  if ((depth || 0) > 2) return text;
  if (!I18N.patterns) {
    const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    I18N.patterns = Object.entries(I18N.catalog)
      .filter(([key, value]) => typeof value === 'string' && /\{[A-Za-z_]\w*\}/.test(key))
      .map(([key, value]) => {
        const names = [];
        const source = key.split(/(\{[A-Za-z_]\w*\})/).map((part) => {
          const name = /^\{([A-Za-z_]\w*)\}$/.exec(part);
          if (!name) return escape(part);
          names.push(name[1]);
          return '([\\s\\S]+?)';
        }).join('');
        return { pattern: new RegExp('^' + source + '$'), names, value, weight: key.replace(/\{[A-Za-z_]\w*\}/g, '').length };
      })
      // A loose pattern ('{seconds}s') would match all sorts: only sentences.
      .filter((p) => p.weight >= 12)
      .sort((a, b) => b.weight - a.weight);
  }
  for (const p of I18N.patterns) {
    const found = p.pattern.exec(text);
    if (!found) continue;
    const vars = {};
    p.names.forEach((name, i) => { if (!(name in vars)) vars[name] = t.sent(found[i + 1], (depth || 0) + 1); });
    return I18N.fill(p.value, vars);
  }
  return text;
};

/// Names listed one after another, with the language's own comma:
/// `t.join(['Go', 'Node.js'])` is "Go, Node.js", or "Go、Node.js" in Chinese.
t.join = function (items) {
  const comma = { zh: '、', ar: '، ' }[I18N.lang] || ', ';
  return Array.from(items || []).join(comma);
};

/// How long ago a moment was, in the page's language: "5 minutes ago".
function agoIn(secs) {
  const say = new Intl.RelativeTimeFormat(I18N.locale, { numeric: 'auto' });
  if (secs < 45) return say.format(0, 'second');
  if (secs < 3600) return say.format(-Math.round(secs / 60), 'minute');
  if (secs < 86400) return say.format(-Math.round(secs / 3600), 'hour');
  if (secs < 86400 * 30) return say.format(-Math.round(secs / 86400), 'day');
  if (secs < 86400 * 365) return say.format(-Math.round(secs / (86400 * 30)), 'month');
  return say.format(-Math.round(secs / (86400 * 365)), 'year');
}

/// Speak another language: kept in a cookie for every console on this
/// machine, and the page is served again in it.
function chooseLanguage(lang) {
  document.cookie = 'highlevel-lang=' + encodeURIComponent(lang) + '; path=/; max-age=31536000; SameSite=Strict';
  location.reload();
}

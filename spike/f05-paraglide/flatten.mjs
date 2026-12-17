// Spike helper: flatten nested locale JSON (+ spike keys, ICU-escaped `{name}_{seq:3}`) to dotted flat keys; icu1 plugin only reads flat files.
import fs from 'node:fs';
const flat = (o, p = '', out = {}) => { for (const [k, v] of Object.entries(o)) typeof v === 'object' ? flat(v, p + k + '.', out) : (out[p + k] = v); return out; };
const spike = { vi: { 'spike.items': '{count, plural, other {# ảnh}}' }, en: { 'spike.items': '{count, plural, one {# photo} other {# photos}}' } };
fs.mkdirSync('locales-icu', { recursive: true });
for (const l of ['vi', 'en']) {
  const f = { ...flat(JSON.parse(fs.readFileSync(`locales/${l}.json`, 'utf8'))), ...spike[l] };
  for (const k in f) f[k] = f[k].replaceAll('{name}_{seq:3}', "'{'name'}'_'{'seq:3'}'");
  fs.writeFileSync(`locales-icu/${l}.flat.json`, JSON.stringify(f, null, 1));
}

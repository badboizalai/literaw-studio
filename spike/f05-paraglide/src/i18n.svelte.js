// Adapter: Paraglide message functions behind t(key, params) + Svelte 5 rune locale.
import * as m from './paraglide3/messages.js';
import { getLocale, setLocale as pgSetLocale } from './paraglide3/runtime.js';

let locale = $state(getLocale());
export const currentLocale = () => locale;
export function setLocale(l) {
  pgSetLocale(l, { reload: false }); // no page reload
  locale = l; // rune write -> dependants re-run
}
export function t(key, params) {
  const l = locale; // read rune so effects/templates track it
  const fn = m[key];
  if (!fn) return key; // fallback = key (REQ: missing key never throws)
  return fn(params, { locale: l });
}

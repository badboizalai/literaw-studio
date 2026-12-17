import { it, expect } from 'vitest';
import { flushSync } from 'svelte';
import i18next from 'i18next';
import ICU from 'i18next-icu';
import vi from '../locales/vi.json';
import en from '../locales/en.json';

it('i18next+ICU: nested, lookup, plural, changeLanguage + rune', async () => {
  vi.spike = { items: '{count, plural, other {# ảnh}}' };
  en.spike = { items: '{count, plural, one {# photo} other {# photos}}' };
  await i18next.use(ICU).init({ lng: 'vi', fallbackLng: 'vi', resources: { vi: { translation: vi }, en: { translation: en } } });
  let lng = $state('vi');
  const t = (k, p) => (lng, i18next.t(k, p));
  const seen = [];
  const stop = $effect.root(() => { $effect(() => { seen.push(t('common.button.cancel')); }); });
  flushSync();
  await i18next.changeLanguage('en'); lng = 'en';
  flushSync(); stop();
  expect(seen.length).toBe(2);
  expect(i18next.t('spike.items', { count: 1 })).toBe('1 photo');
  expect(i18next.t('common.dialog.export.progress', { done: 2, total: 9 })).toBe('Exporting 2/9 photos...');
  expect(i18next.t('export.file.naming.tooltip_long')).toContain('{name}_{seq:3}'); // check: real string
});

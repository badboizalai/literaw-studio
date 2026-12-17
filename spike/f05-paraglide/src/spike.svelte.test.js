import { describe, it, expect } from 'vitest';
import { flushSync } from 'svelte';
import fs from 'node:fs';
import { t, setLocale, currentLocale } from './i18n.svelte.js';
import * as m from './paraglide3/messages.js';

const flat = (o, p = '', out = {}) => { for (const [k, v] of Object.entries(o)) typeof v === 'object' ? flat(v, p + k + '.', out) : (out[p + k] = v); return out; };
const vi = flat(JSON.parse(fs.readFileSync('locales/vi.json', 'utf8')));

describe('F05 spike / Paraglide (icu1 plugin, flattened)', () => {
  it('(1) all 767 real nested keys compile and resolve in vi (after flatten)', () => {
    setLocale('vi');
    let miss = 0;
    for (const [k, v] of Object.entries(vi)) if (k !== 'x' && typeof m[k] !== 'function') miss++;
    expect(Object.keys(vi).length).toBe(767);
    expect(miss).toBe(0);
  });
  it('(2) dynamic lookup(key) with runtime string', () => {
    setLocale('vi');
    const key = ['common', 'button', 'cancel', ''].join('.').slice(0, -1);
    expect(t(key)).toBe(vi[key]);
    expect(t('does.not.exist')).toBe('does.not.exist');
  });
  it('(3) ICU plural + params (en one/other, vi other)', () => {
    setLocale('en');
    expect(t('spike.items', { count: 1 })).toBe('1 photo');
    expect(t('spike.items', { count: 5 })).toBe('5 photos');
    expect(t('common.dialog.export.progress', { done: 2, total: 9 })).toBe('Exporting 2/9 photos...');
    setLocale('vi');
    expect(t('spike.items', { count: 5 })).toBe('5 ảnh');
    expect(t('export.file.naming.tooltip_long')).toContain('{name}_{seq:3}'); // escape round-trips
  });
  it('(4) setLocale without reload + rune reactivity', () => {
    setLocale('vi');
    const seen = [];
    const stop = $effect.root(() => {
      $effect(() => { seen.push(t('common.button.cancel')); });
    });
    flushSync();
    setLocale('en');
    flushSync();
    stop();
    expect(currentLocale()).toBe('en');
    expect(seen.length).toBe(2);
    expect(seen[0]).not.toBe(seen[1]);
  });
});

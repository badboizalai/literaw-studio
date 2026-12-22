// Run: node --test spikes/u04-present/bench.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { pct, dist } from './bench.js';

test('percentiles', () => {
  const xs = Array.from({ length: 101 }, (_, i) => i);
  assert.equal(pct(xs, 0.5), 50);
  assert.equal(pct(xs, 0.95), 95);
  assert.equal(dist([3, 1, 2]).max, 3);
});

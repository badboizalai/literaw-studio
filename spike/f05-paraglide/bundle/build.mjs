import { build } from 'vite';
import { gzipSync } from 'node:zlib';
import fs from 'node:fs';
for (const n of ['pg-static', 'pg-dynamic', 'i18next']) {
  const r = await build({ logLevel: 'silent', configFile: false, build: { write: false, minify: true, target: 'es2022', rollupOptions: { input: `bundle/${n}.js` } } });
  const code = [].concat(r)[0].output.filter(o => o.type === 'chunk').map(o => o.code).join('');
  console.log(n, (code.length / 1024).toFixed(1) + ' KB min', (gzipSync(code).length / 1024).toFixed(1) + ' KB gzip');
}

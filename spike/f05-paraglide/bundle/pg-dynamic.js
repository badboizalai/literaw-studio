import * as m from '../src/paraglide3/messages.js';
import { setLocale } from '../src/paraglide3/runtime.js';
setLocale('en', { reload: false });
console.log(m[location.hash.slice(1)]({ count: 2 }));

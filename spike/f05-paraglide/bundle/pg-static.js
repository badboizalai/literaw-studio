import * as m from '../src/paraglide3/messages.js';
import { setLocale } from '../src/paraglide3/runtime.js';
setLocale('en', { reload: false });
console.log(m['common.button.cancel'](), m['common.button.apply'](), m['common.button.ok'](), m['spike.items']({ count: 2 }));

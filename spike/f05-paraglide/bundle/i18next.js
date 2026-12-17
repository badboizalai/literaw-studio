import i18next from 'i18next';
import ICU from 'i18next-icu';
import vi from '../locales/vi.json';
import en from '../locales/en.json';
await i18next.use(ICU).init({ lng: 'vi', fallbackLng: 'vi', resources: { vi: { translation: vi }, en: { translation: en } } });
await i18next.changeLanguage('en');
console.log(i18next.t(location.hash.slice(1), { count: 2 }));

import { initI18n } from "./index";

/** settings.locale → facade. Applies without saving: the value already came from settings, so no write-back. */
export const applyLocaleSetting = (stored: string | null | undefined) => initI18n(stored);

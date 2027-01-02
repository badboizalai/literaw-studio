// The app loads the long tooltip strings after startup; tests read them synchronously.
import { loadLongMessages } from "../src/lib/i18n/adapter.paraglide";

await loadLongMessages();

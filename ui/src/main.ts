import { mount } from "svelte";
import App from "./App.svelte";
import { installFrontendLog } from "./lib/diagnostics/frontend-log";
import { loadLongMessages } from "./lib/i18n/adapter.paraglide";

installFrontendLog();

const target = document.getElementById("app");
if (!target) throw new Error("#app not found");
// After startup, so the first long tooltip does not wait for it.
void loadLongMessages().catch(console.warn);
export default mount(App, { target });

// Settings store: the only settings code in the main bundle (REQ-U09-26).
import { helpController } from "../help/help.action";
import { applyTooltipSettings } from "../help/settings-binding";
import { ports } from "../i18n";
import { applyLocaleSetting } from "../i18n/settings-binding";
import { commands, events, type Settings_Serialize, type SettingsPatch } from "../ipc/bindings";
import { unwrap } from "../ipc/client";
import { applyTheme } from "../shell/theme/apply";

export const settings = $state<{ value: Settings_Serialize | null; section: string | null }>({
  value: null,
  /** Last section shown, reopened next time (REQ-U09-04). */
  section: null,
});

function apply(value: Settings_Serialize) {
  settings.value = value;
  applyLocaleSetting(value.locale);
  applyTooltipSettings(helpController, value);
  const scale = value.ui.font_scale;
  applyTheme(value.theme, scale === 1.25 || scale === 1.5 ? scale : 1);
}

export async function setSettings(patch: SettingsPatch) {
  apply(await unwrap(commands.settingsSet(patch)));
}

/** Loads and applies the stored settings, then follows changes; returns the cleanup. */
export function watchSettings(): () => void {
  const load = async () => {
    apply(await unwrap(commands.settingsGet()));
    // Only once the backend answers: from here on the VI|EN switch is persisted.
    ports.save = (locale) => setSettings({ locale }).catch(console.warn);
  };
  load().catch(console.warn);
  const listening = events.settingsChanged.listen(() => load().catch(console.warn));
  listening.catch(console.warn);
  return () => void listening.then((stop) => stop()).catch(console.warn);
}

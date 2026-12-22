/** Reactive locale holder: templates reading it re-render on change (no reload). */
export function localeState(initial: string) {
  let current = $state(initial);
  return {
    get current() {
      return current;
    },
    set current(id: string) {
      current = id;
    },
  };
}

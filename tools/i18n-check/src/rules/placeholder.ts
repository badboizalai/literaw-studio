// I18N-PLACEHOLDER (SPEC-F05 REQ-F05-06). ICU-lite: {name}, {name, number|date|time[, style]},
// {name, plural|selectordinal|select, sel {msg} ... other {msg}}, `'` quoting for literal braces.
// shortcut: no `plural` offset validation or CLDR category check beyond requiring `other`; upgrade if a message needs it.

export type IcuResult = { vars: string[] } | { error: string };

const NAME = /^(?:[A-Za-z_][A-Za-z0-9_]*|\d+)$/;
const SIMPLE = new Set(["number", "date", "time"]);
const BRANCH = new Set(["plural", "selectordinal", "select"]);

class Fail extends Error {}

export function parseIcu(s: string): IcuResult {
  const vars = new Set<string>();
  let i = 0;
  const fail = (m: string): never => {
    throw new Fail(`${m} at offset ${i}`);
  };
  const ws = () => {
    while (i < s.length && /\s/.test(s[i])) i++;
  };
  const word = () => {
    const st = i;
    while (i < s.length && !/[\s,{}]/.test(s[i])) i++;
    return s.slice(st, i);
  };

  function message(nested: boolean) {
    while (i < s.length) {
      const c = s[i];
      if (c === "'") {
        const n = s[i + 1];
        if (n === "'") i += 2;
        else if (n === "{" || n === "}" || (nested && n === "#")) {
          i++;
          while (i < s.length && !(s[i] === "'" && s[i + 1] !== "'")) i += s[i] === "'" ? 2 : 1;
          i++; // closing quote (or end)
        } else i++;
      } else if (c === "{") {
        i++;
        argument();
      } else if (c === "}") {
        if (nested) return;
        fail("unmatched '}'");
      } else i++;
    }
    if (nested) fail("unclosed '{'");
  }

  function argument() {
    ws();
    const name = word();
    if (!NAME.test(name)) fail(`invalid variable name '${name}'`);
    vars.add(name);
    ws();
    if (s[i] === "}") return void i++;
    if (s[i] !== ",") fail(`expected ',' or '}' after '${name}'`);
    i++;
    ws();
    const type = word();
    ws();
    if (SIMPLE.has(type)) {
      if (s[i] === ",") {
        i++;
        while (i < s.length && s[i] !== "}" && s[i] !== "{") i++;
      }
      if (s[i] !== "}") fail(`unclosed '{${name}, ${type}'`);
      return void i++;
    }
    if (!BRANCH.has(type)) fail(`unknown argument type '${type}'`);
    if (s[i] !== ",") fail(`expected ',' after '${type}'`);
    i++;
    ws();
    let other = false;
    let n = 0;
    while (i < s.length && s[i] !== "}") {
      const sel = word();
      if (!sel) fail("expected selector");
      if (sel === "other") other = true;
      ws();
      if (s[i] !== "{") fail(`expected '{' after selector '${sel}'`);
      i++;
      message(true);
      i++; // '}'
      n++;
      ws();
    }
    if (s[i] !== "}") fail(`unclosed '{${name}, ${type}'`);
    i++;
    if (!n || !other) fail(`'${type}' needs an 'other' branch`);
  }

  try {
    message(false);
  } catch (e) {
    if (e instanceof Fail) return { error: e.message };
    throw e;
  }
  return { vars: [...vars].sort() };
}

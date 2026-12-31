// The app's own words, read at build time from crates/phoecord-i18n: a guide writes
// `{gui-install-action}` and the page shows the button's name as the app has it in that language,
// so a renamed button never leaves a guide behind. `{gui-open-action|Discord}` fills in the
// message's variable.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import type { Lang } from "../i18n";

const cache = new Map<Lang, Map<string, string>>();

/** The messages of one .ftl file: id to its text, continuation lines joined. */
function parseFtl(text: string): Map<string, string> {
  const out = new Map<string, string>();
  let key: string | null = null;
  for (const line of text.split("\n")) {
    const m = /^(-?[A-Za-z][\w-]*)[ \t]*=[ \t]?(.*)$/.exec(line);
    if (m) { key = m[1]; out.set(key, m[2]); }
    else if (key && /^[ \t]/.test(line)) out.set(key, `${out.get(key)} ${line.trim()}`);
    else if (!line.trim()) continue;
    else key = null;
  }
  return out;
}

function strings(lang: Lang): Map<string, string> {
  if (!cache.has(lang)) {
    const file = resolve(process.cwd(), `../crates/phoecord-i18n/i18n/${lang}/main.ftl`);
    cache.set(lang, parseFtl(readFileSync(file, "utf8")));
  }
  return cache.get(lang)!;
}

/** The app's text for `key` in `lang`. A key the app does not have stops the build. */
export function appText(lang: Lang, key: string, value = ""): string {
  const text = strings(lang).get(key);
  if (text === undefined) throw new Error(`crates/phoecord-i18n/i18n/${lang}/main.ftl has no "${key}"`);
  return text.replace(/\{\s*\$[\w-]+\s*\}/g, value).trim();
}

/** `text` with every `{key}` and `{key|value}` replaced by the app's words. */
export function withAppText(lang: Lang, text: string): string {
  return text.replace(/\{([a-z][\w-]*)(?:\|([^{}]*))?\}/g, (_m, key: string, value?: string) => appText(lang, key, value));
}

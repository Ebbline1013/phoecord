import { appText } from "../ui.ts";
import type { Lang } from "../../i18n.ts";
import type { Block } from "../richtext.ts";
import type { T, TPage, TSection } from "./types.ts";

/** The terminal commands by topic: how each is typed, and the app's own text about it. */
export const CLI: { id: string; title: T; rows: [use: string, key: string][] }[] = [
  { id: "cli-setup", title: ["Set up and start", "Установка и запуск", "Kurma ve başlatma"], rows: [
    ["setup", "cmd-setup"], ["launch", "cmd-launch"], ["uninstall", "cmd-uninstall"],
    ["upgrade", "cmd-upgrade"], ["autostart discord on|off", "cmd-autostart-discord"], ["shortcuts discord on|off", "cmd-shortcuts-discord"],
    ["profiles", "cmd-profiles"], ["profiles add <name>", "cmd-profiles-add"], ["profiles remove <name>", "cmd-profiles-remove"],
    ["paths", "cmd-paths"], ["phoenix install", "cmd-phoenix-install"], ["log", "cmd-log"],
  ] },
  { id: "cli-themes", title: ["Themes", "Темы", "Temalar"], rows: [
    ["theme install <url>", "cmd-theme-install"], ["theme import <css>", "cmd-theme-import"], ["theme quick-css on|off|path", "cmd-theme-quick-css"],
    ["theme icons list", "cmd-theme-icons-list"], ["theme icons install <from>", "cmd-theme-icons-install"], ["theme icons use <id>", "cmd-theme-icons-use"],
    ["theme icons remove <id>", "cmd-theme-icons-remove"], ["theme elements on|off|dump|reset|tree", "cmd-theme-elements"],
  ] },
  { id: "cli-dev", title: ["For developers", "Для разработчиков", "Geliştiriciler için"], rows: [
    ["sigs <exe>", "cmd-sigs"], ["check <exe>", "cmd-check"], ["signatures install <file>", "cmd-signatures-install"], ["signatures list", "cmd-signatures-list"],
  ] },
];

/** The options worth knowing, with the command they belong to. */
export const OPTIONS: [use: string, key: string][] = [
  ["--lang <language>", "cli-arg-lang"],
  ["launch --channel <discord>", "cli-arg-channel"], ["launch --release <stable|canary>", "cli-arg-release"], ["launch --build <build>", "cli-arg-build"],
  ["launch --gate-only", "cli-arg-gate-only"],
  ["launch --profile <name>", "cli-arg-profile"], ["profiles add <name>", "cli-arg-profiles-add-name"], ["profiles remove <name>", "cli-arg-profiles-remove-name"], ["profiles remove <name> --yes", "cli-arg-profiles-remove-yes"],
  ["setup --channel <discord>", "cli-arg-setup-channel"], ["setup --accept-terms", "cli-arg-accept-terms"], ["setup --no-discord-autostart", "cli-arg-setup-no-discord-autostart"], ["setup --loader", "cli-arg-setup-loader"],
  ["autostart discord on --channel <discord>", "cli-arg-autostart-discord-channel"], ["phoenix install --release <release>", "cli-arg-phoenix-install-release"], ["phoenix install --accept-terms", "cli-arg-phoenix-install-accept_terms"],
  ["log -n <number>", "cli-arg-log-n"],
  ["theme install --yes", "cli-arg-theme-install-yes"], ["theme install --apply", "cli-arg-theme-install-apply"],
  ["theme import --out <file>", "cli-arg-theme-import-out"], ["theme import --name <name>", "cli-arg-theme-import-name"],
  ["theme elements dump --out <file>", "cli-arg-theme-elements-out"], ["theme elements tree --under <id>", "cli-arg-theme-elements-under"],
];

/** Texts of the app that explain nothing to a user: the parents of commands and what PhoeCord runs itself. */
export const NOT_SHOWN = ["cmd-about", "cmd-dev", "cmd-signatures", "cmd-theme", "cmd-theme-icons", "cmd-phoenix", "cmd-phoenix-update", "cmd-resume-launch", "cmd-warm-client", "cmd-autostart", "cmd-shortcuts",
  // What a command is given: `<file>`, `<id>` and the like stand in its own row.
  "cli-arg-check-exe", "cli-arg-signatures-install-source", "cli-arg-theme-import-css",
  "cli-arg-theme-install-url", "cli-arg-theme-icons-install-from", "cli-arg-theme-icons-use-id", "cli-arg-theme-icons-remove-id", "cli-arg-theme-elements-action", "cli-arg-autostart-discord-state", "cli-arg-shortcuts-discord-state",
  // For PhoeCord's own developers.
  "cli-arg-check-signatures", "cli-arg-check-no-addresses",
  // Removed with the plugin system, the proxy, Electron and Android. Their texts still stand in
  // main.ftl until those keys are pruned there; listing them keeps the command test honest either way.
  "cmd-run", "cmd-stop", "cmd-safe-mode", "cmd-trust", "cmd-untrust", "cmd-selftest",
  "cmd-plugins", "cmd-enable", "cmd-disable", "cmd-toggle", "cmd-plugins-export", "cmd-plugins-import", "cmd-import-vencord",
  "cmd-catalog", "cmd-install", "cmd-update", "cmd-remove", "cmd-source", "cmd-source-add", "cmd-source-list", "cmd-source-remove",
  "cmd-dev-console", "cmd-dev-watch", "cmd-dev-record-fixtures", "cmd-dev-phone", "cmd-dev-inspect-pe",
  "cli-arg-safe", "cli-arg-full", "cli-arg-transport", "cli-arg-import-path", "cli-arg-install-yes", "cli-arg-yes", "cli-arg-update-yes",
  "cli-arg-install-source", "cli-arg-source-add-name", "cli-arg-dev-console-filter", "cli-arg-dev-console-plugin",
  "cli-arg-dev-watch-once", "cli-arg-dev-phone-address", "cli-arg-dev-phone-port",
  "cli-arg-install-target", "cli-arg-update-id", "cli-arg-remove-id", "cli-arg-source-add-link", "cli-arg-source-remove-which",
  "cli-arg-dev-watch-source", "cli-arg-dev-watch-plugins_dir", "cli-arg-dev-inspect-pe-file", "cli-arg-dev-inspect-pe-functions",
  "cli-arg-dev-record-fixtures-out", "cli-arg-dev-record-fixtures-channel", "cli-arg-dev-record-fixtures-command",
];

const HEAD: Record<Lang, [string, string]> = { en: ["Command", "What it does"], ru: ["Команда", "Что делает"], tr: ["Komut", "Ne yapar"] };
const table = (rows: [string, string][]) => (lang: Lang): Block => ({
  table: { head: HEAD[lang], rows: rows.map(([use, key]) => [`\`${use.startsWith("--") ? use : `phoecord ${use}`}\``, appText(lang, key)]) },
});

export const PAGE: TPage = {
  slug: "commands",
  group: "reference",
  title: ["Commands", "Команды", "Komutlar"],
  lead: [
    "Every command for a terminal: set up, start, themes and tools.",
    "Все команды для терминала: установка, запуск, темы и инструменты.",
    "Terminal için bütün komutlar: kurma, başlatma, temalar ve araçlar.",
  ],
  description: [
    "Every phoecord command for the terminal, with options: setup, launch, profiles, themes, signatures and tools for developers.",
    "Все команды phoecord для терминала с параметрами: установка, запуск, профили, темы, подписи и инструменты для разработчиков.",
    "Terminaldeki bütün phoecord komutları, seçenekleriyle: kurma, başlatma, profiller, temalar, imzalar ve geliştirici araçları.",
  ],
  sections: [
    {
      id: "commands",
      title: ["Commands in a terminal", "Команды в терминале", "Terminaldeki komutlar"],
      blocks: [
        { p: [
          "Everything the window does can also be done with the `phoecord` program. `phoecord --help` prints the list in your language, and `--help` after a command explains that one. On Windows use a normal terminal, not one inside another app from the Store. There are no commands in Discord's chat: PhoeCord has no plugins.",
          "Всё, что делает окно, можно сделать и программой `phoecord`. `phoecord --help` выводит список на вашем языке, а `--help` после команды объясняет её. На Windows открывайте обычный терминал, а не тот, что встроен в приложение из Store. Команд в чате Discord нет: в PhoeCord нет плагинов.",
          "Pencerenin yaptığı her şey `phoecord` programıyla da yapılabilir. `phoecord --help` listeyi dilinde yazar, bir komuttan sonraki `--help` onu açıklar. Windows'ta Store'dan gelen başka bir uygulamanın içindekini değil, normal bir terminali kullan. Discord sohbetinde komut yok: PhoeCord'da eklenti yok.",
        ] },
      ],
    },
    ...CLI.map((c): TSection => ({ id: c.id, title: c.title, blocks: [table(c.rows)] })),
    { id: "options", title: ["Options", "Параметры", "Seçenekler"], blocks: [table(OPTIONS)] },
  ],
};

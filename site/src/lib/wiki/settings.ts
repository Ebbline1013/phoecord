import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "settings",
  group: "use",
  title: ["PhoeCord's pages in Discord", "Страницы PhoeCord в Discord", "Discord'daki PhoeCord sayfaları"],
  short: ["Pages in Discord", "Страницы в Discord", "Discord'daki sayfalar"],
  lead: [
    "On Discord Phoenix PhoeCord has its own section at the end of Discord's settings.",
    "В Discord Phoenix у PhoeCord свой раздел в конце настроек Discord.",
    "Discord Phoenix'te PhoeCord'un, Discord ayarlarının sonunda kendi bölümü vardır.",
  ],
  description: [
    "PhoeCord's section in Discord Phoenix's settings: its own options, Themes, and Backup & Restore.",
    "Раздел PhoeCord в настройках Discord Phoenix: свои параметры, темы и резервная копия.",
    "Discord Phoenix ayarlarındaki PhoeCord bölümü: kendi seçenekleri, temalar ve yedekleme.",
  ],
  sections: [
    {
      id: "settings-pages",
      title: ["The section", "Раздел", "Bölüm"],
      blocks: [
        { p: [
          "Open Discord's settings and scroll the list on the left to its end. There are three pages: **{phoenix-sidebar-phoecord}**, **{phoenix-sidebar-themes}** and **{phoenix-sidebar-backup}**.",
          "Откройте настройки Discord и прокрутите список слева до конца. Страниц три: **{phoenix-sidebar-phoecord}**, **{phoenix-sidebar-themes}** и **{phoenix-sidebar-backup}**.",
          "Discord ayarlarını aç ve soldaki listeyi sonuna kadar kaydır. Üç sayfa vardır: **{phoenix-sidebar-phoecord}**, **{phoenix-sidebar-themes}** ve **{phoenix-sidebar-backup}**.",
        ] },
      ],
    },
    {
      id: "page-phoecord",
      title: ["The page “{phoenix-sidebar-phoecord}”", "Страница «{phoenix-sidebar-phoecord}»", "\"{phoenix-sidebar-phoecord}\" sayfası"],
      blocks: [
        { p: [
          "Buttons: **{phoenix-pc-open-folder}**, **{phoenix-pc-restart}** and **{phoenix-pc-source}**. Under them:",
          "Кнопки: **{phoenix-pc-open-folder}**, **{phoenix-pc-restart}** и **{phoenix-pc-source}**. Ниже:",
          "Düğmeler: **{phoenix-pc-open-folder}**, **{phoenix-pc-restart}** ve **{phoenix-pc-source}**. Altında:",
        ] },
        { table: {
          head: [["Setting", "Настройка", "Ayar"], ["At first", "Сначала", "Başta"], ["What it does", "Что делает", "Ne yapar"]],
          rows: [
            ["{phoenix-pc-language}", "{phoenix-pc-language-system}", ["The language of PhoeCord's pages, menus and messages.", "Язык страниц, меню и сообщений PhoeCord.", "PhoeCord sayfalarının, menülerinin ve mesajlarının dili."]],
            ["{phoenix-pc-fingerprint}", ["Off", "Выкл", "Kapalı"], "{phoenix-pc-fingerprint-hint}"],
            ["{phoenix-pc-no-expiry}", ["Off", "Выкл", "Kapalı"], "{phoenix-pc-no-expiry-hint}"],
            ["{phoenix-pc-updates}", ["On", "Вкл", "Açık"], "{phoenix-pc-updates-hint}"],
          ],
        } },
      ],
    },
    {
      id: "page-themes",
      title: ["The page “{phoenix-sidebar-themes}”", "Страница «{phoenix-sidebar-themes}»", "\"{phoenix-sidebar-themes}\" sayfası"],
      blocks: [
        { p: [
          "A click on a theme applies it at once. The page also has **{phoenix-themes-schedule-title}**, **{phoenix-themes-backdrop-title}**, **{phoenix-themes-link-title}**, **{phoenix-quick-css-title}** and **{phoenix-icon-packs-title}**. Each is explained in [Themes](/wiki/themes).",
          "Щелчок по теме сразу её применяет. На странице есть и **{phoenix-themes-schedule-title}**, **{phoenix-themes-backdrop-title}**, **{phoenix-themes-link-title}**, **{phoenix-quick-css-title}** и **{phoenix-icon-packs-title}**. Всё это объяснено в разделе [Темы](/wiki/themes).",
          "Bir temaya tıklamak onu hemen uygular. Sayfada **{phoenix-themes-schedule-title}**, **{phoenix-themes-backdrop-title}**, **{phoenix-themes-link-title}**, **{phoenix-quick-css-title}** ve **{phoenix-icon-packs-title}** da vardır. Hepsi [Temalar](/wiki/themes) bölümünde anlatılıyor.",
        ] },
      ],
    },
    {
      id: "page-backup",
      title: ["The page “{phoenix-sidebar-backup}”", "Страница «{phoenix-sidebar-backup}»", "\"{phoenix-sidebar-backup}\" sayfası"],
      blocks: [
        { p: [
          "Saves your setup to one file and reads it back: [Backup](/wiki/updates#backup).",
          "Сохраняет ваши настройки в один файл и читает его обратно: [Резервная копия](/wiki/updates#backup).",
          "Kurulumunu tek dosyaya kaydeder ve geri okur: [Yedekleme](/wiki/updates#backup).",
        ] },
      ],
    },
  ],
};

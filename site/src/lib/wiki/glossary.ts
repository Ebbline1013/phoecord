import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "glossary",
  group: "reference",
  title: ["Glossary", "Словарь", "Sözlük"],
  lead: ["The words this wiki uses, explained in a line.", "Слова, которые встречаются в вики, каждое в одну строку.", "Bu wiki'de geçen sözcükler, birer satırla."],
  description: [
    "Short explanations of the words in PhoeCord's wiki: Phoenix, loader, gate-only, token, Gateway and more.",
    "Короткие объяснения слов из вики PhoeCord: Phoenix, загрузчик, запуск только с обходом, токен и другие.",
    "PhoeCord wiki'sindeki sözcüklerin kısa açıklamaları: Phoenix, yükleyici, gate-only, token, Gateway ve diğerleri.",
  ],
  sections: [
    { id: "glossary", title: ["Words", "Слова", "Sözcükler"], blocks: [
        { table: {
          head: [[
            "Term",
            "Термин",
            "Terim",
          ], [
            "Meaning",
            "Значение",
            "Anlamı",
          ]],
          rows: [
            ["Phoenix", [
              "Discord's new native desktop client (Rust, GPUI)",
              "Новый нативный клиент Discord для компьютера (Rust, GPUI)",
              "Discord'un yeni yerel masaüstü istemcisi (Rust, GPUI)",
            ]],
            [[
              "Electron client",
              "Electron-клиент",
              "Electron istemcisi",
            ], [
              "Today's Discord Stable, PTB and Canary",
              "Нынешние Discord Stable, PTB и Canary",
              "Bugünkü Discord Stable, PTB ve Canary",
            ]],
            [[
              "Loader",
              "Загрузчик",
              "Yükleyici (loader)",
            ], [
              "The in-process part of the UI layer: `version.dll` on Windows, `libphoecord_loader.so` on Linux, `libphoecord_loader.dylib` on macOS",
              "Часть UI-слоя внутри процесса: `version.dll` в Windows, `libphoecord_loader.so` в Linux, `libphoecord_loader.dylib` в macOS",
              "Arayüz katmanının süreç içinde çalışan kısmı: Windows'ta `version.dll`, Linux'ta `libphoecord_loader.so`, macOS'ta `libphoecord_loader.dylib`",
            ]],
            [[
              "Signature",
              "Сигнатура",
              "İmza (signature)",
            ], [
              "A byte pattern that finds a function in a given Phoenix build (the `signatures/` tables; the 2.0.x builds need none)",
              "Байтовый шаблон, находящий функцию в конкретной сборке Phoenix (таблицы `signatures/`; сборкам 2.0.x они не нужны)",
              "Belirli bir Phoenix sürümünde bir işlevi bulan bayt örüntüsü (`signatures/` tabloları; 2.0.x sürümlerinde gerekmez)",
            ]],
            [[
              "Locator",
              "Локатор",
              "Bulucu (locator)",
            ], [
              "Code that finds a function in a Phoenix build from the client's own code (structurally), so no per-build table is needed",
              "Код, который находит функцию в сборке Phoenix по коду самого клиента (структурно), без таблицы для каждой сборки",
              "Bir Phoenix sürümündeki işlevi istemcinin kendi kodundan (yapısal olarak) bulan kod; böylece her sürüm için ayrı tablo gerekmez",
            ]],
            [[
              "Gate-only",
              "Только обход (gate-only)",
              "Gate-only",
            ], [
              "Phoenix started without PhoeCord's themes, settings page or hooks, on a build PhoeCord does not support yet",
              "Phoenix, запущенный без тем, страницы настроек и хуков PhoeCord, на сборке, которую PhoeCord пока не поддерживает",
              "PhoeCord'un henüz desteklemediği bir sürümde, temalar, ayar sayfası ve hook'lar olmadan başlatılan Phoenix",
            ]],
            ["Gateway", [
              "Discord's real-time WebSocket connection",
              "Постоянное WebSocket-соединение Discord",
              "Discord'un gerçek zamanlı WebSocket bağlantısı",
            ]],
            ["REST", [
              "Discord's HTTP API",
              "HTTP API Discord",
              "Discord'un HTTP API'si",
            ]],
            [["Token", "Токен", "Token"], [
              "The secret that keeps you signed in to Discord. Whoever has it has your account: never give it to anybody",
              "Секрет, благодаря которому вы остаётесь в аккаунте Discord. У кого он есть, у того и аккаунт: никому его не давайте",
              "Discord'da oturumunu açık tutan gizli bilgi. Ona sahip olan hesabına sahiptir: kimseye verme",
            ]],
            [["Element ID", "ID элемента", "Öğe ID'si"], [
              "The name Discord gives a part of its window, for example `#sidebar-nav`. Themes and Quick CSS use it",
              "Имя, которое Discord даёт части своего окна, например `#sidebar-nav`. Его используют темы и быстрый CSS",
              "Discord'un penceresinin bir bölümüne verdiği ad, örneğin `#sidebar-nav`. Temalar ve hızlı CSS bunu kullanır",
            ]],
          ],
        } },
    ] },
  ],
};

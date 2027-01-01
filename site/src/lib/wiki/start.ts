import { CANARY, CANARY_FILES_ONLY, MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";
import { DOCS, REPO, type TPage } from "./types.ts";

const stable = [STABLE, ...STABLE_OLDER];

export const PAGE: TPage = {
  slug: "start",
  group: "start",
  title: ["What PhoeCord is and where it works", "Что такое PhoeCord и где он работает", "PhoeCord nedir ve nerede çalışır"],
  short: ["About PhoeCord", "О PhoeCord", "PhoeCord hakkında"],
  lead: [
    "What PhoeCord adds to Discord, what works on which system, and which Discord builds it supports.",
    "Что PhoeCord добавляет в Discord, что работает на какой системе и какие сборки Discord поддерживаются.",
    "PhoeCord'un Discord'a ne eklediği, hangi sistemde neyin çalıştığı ve hangi Discord sürümlerini desteklediği.",
  ],
  description: [
    "What PhoeCord adds to Discord Phoenix, what works on Windows, Linux and macOS, and the supported Discord builds.",
    "Что PhoeCord добавляет в Discord Phoenix, что работает на Windows, Linux и macOS и какие сборки Discord поддерживаются.",
    "PhoeCord'un Discord Phoenix'e ne eklediği, Windows, Linux ve macOS'ta neyin çalıştığı ve desteklenen Discord sürümleri.",
  ],
  sections: [
    {
      id: "overview",
      title: ["What PhoeCord is", "Что такое PhoeCord", "PhoeCord nedir"],
      blocks: [
        { p: [
          "PhoeCord adds themes, Quick CSS and its own settings page to Discord's native desktop client (Project Phoenix, built with Rust and GPUI). It has no plugins, never sits in your traffic, is free and open source under GPL-3.0-or-later, has no telemetry and needs no account.",
          "PhoeCord добавляет темы, Quick CSS и собственную страницу настроек в нативный клиент Discord для компьютера (Project Phoenix, написан на Rust и GPUI). Плагинов в нём нет, в ваш трафик он никогда не встаёт, бесплатно, открытый код под GPL-3.0-or-later, без телеметрии и без аккаунта.",
          "PhoeCord, Discord'un yerel masaüstü istemcisine (Project Phoenix, Rust ve GPUI ile yazılmış) temalar, Quick CSS ve kendi ayar sayfasını ekler. Eklentisi yok, trafiğine hiç girmez, ücretsiz ve açık kaynaklı (GPL-3.0-or-later), telemetrisi yok, hesap istemez.",
        ] },
        { ul: [
          [
            "**Looks:** ready themes, themes from a link, your own CSS rules, icon packs and moving backgrounds: [Themes](/wiki/themes).",
            "**Внешний вид:** готовые темы, темы по ссылке, свои правила CSS, наборы иконок и движущиеся фоны: [Темы](/wiki/themes).",
            "**Görünüm:** hazır temalar, bağlantıdan temalar, kendi CSS kuralların, simge paketleri ve hareketli arka planlar: [Temalar](/wiki/themes).",
          ],
          [
            "**A window of its own** to install, update and remove PhoeCord, and settings pages inside Discord Phoenix: [The PhoeCord window](/wiki/window), [Pages in Discord](/wiki/settings).",
            "**Своё окно** для установки, обновления и удаления PhoeCord и страницы настроек внутри Discord Phoenix: [Окно PhoeCord](/wiki/window), [Страницы в Discord](/wiki/settings).",
            "**Kendi penceresi:** PhoeCord'u kurmak, güncellemek ve kaldırmak için; ayrıca Discord Phoenix'in içinde ayar sayfaları: [PhoeCord penceresi](/wiki/window), [Discord'daki sayfalar](/wiki/settings).",
          ],
        ] },
        { p: [
          `Phoenix is a compiled program: it has no JavaScript a mod could change, so Vencord's way does not work there. PhoeCord does its job in one small layer inside Phoenix, and a Discord update can switch at most that layer off. More: [How it works](/wiki/how-it-works). What changed in each version: [releases](${REPO}/releases).`,
          `Phoenix скомпилирован: в нём нет JavaScript, который мог бы поменять мод, поэтому способ Vencord там не работает. PhoeCord делает свою работу в одном небольшом слое внутри Phoenix, и обновление Discord может отключить самое большее этот слой. Подробнее: [Как это работает](/wiki/how-it-works). Что нового в каждой версии: [релизы](${REPO}/releases).`,
          `Phoenix derlenmiş bir programdır: içinde bir modun değiştirebileceği JavaScript yoktur, Vencord'un yöntemi orada işlemez. PhoeCord işini Phoenix'in içindeki küçük tek katmanda yapar ve bir Discord güncellemesi en fazla o katmanı kapatabilir. Daha fazlası: [Nasıl çalışır](/wiki/how-it-works). Her sürümde ne değişti: [sürümler](${REPO}/releases).`,
        ] },
      ],
    },
    {
      id: "quick-start",
      title: ["Quick start", "Быстрый старт", "Hızlı başlangıç"],
      blocks: [
        { ol: [
          [
            "[Download](/download) the installer and run it, then press **{gui-install-action}** in its window. Every step, also for Linux and Mac: [Installing PhoeCord](/guides/install-phoecord).",
            "[Скачайте](/download) установщик, запустите его и нажмите в окне **{gui-install-action}**. Все шаги, в том числе для Linux и Mac: [Установка PhoeCord](/guides/install-phoecord).",
            "Kurulum dosyasını [indir](/download), çalıştır ve penceresinde **{gui-install-action}** düğmesine bas. Linux ve Mac dahil bütün adımlar: [PhoeCord'u kurmak](/guides/install-phoecord).",
          ],
          [
            "Always start Discord through PhoeCord: with the **Discord Phoenix (PhoeCord)** shortcut or the window's button.",
            "Всегда запускайте Discord через PhoeCord: ярлыком **Discord Phoenix (PhoeCord)** или кнопкой в окне.",
            "Discord'u her zaman PhoeCord üzerinden başlat: **Discord Phoenix (PhoeCord)** kısayoluyla veya penceredeki düğmeyle.",
          ],
          [
            "Pick a theme: on the window's **{gui-tab-themes}** tab or on the **{phoenix-sidebar-themes}** page in Discord's settings.",
            "Выберите тему: на вкладке **{gui-tab-themes}** в окне или на странице **{phoenix-sidebar-themes}** в настройках Discord.",
            "Bir tema seç: penceredeki **{gui-tab-themes}** sekmesinde veya Discord ayarlarındaki **{phoenix-sidebar-themes}** sayfasında.",
          ],
        ] },
        { note: [
          "Client mods break Discord's Terms of Service. Your account could be limited or banned: use PhoeCord at your own risk.",
          "Моды клиента нарушают Условия использования Discord. Аккаунт могут ограничить или забанить: используйте PhoeCord на свой риск.",
          "İstemci modları Discord'un Hizmet Koşulları'nı ihlal eder. Hesabın kısıtlanabilir veya banlanabilir: PhoeCord'u kullanmanın riski sana aittir.",
        ] },
      ],
    },
    {
      id: "systems",
      title: ["What works where", "Что где работает", "Ne nerede çalışır"],
      blocks: [
        { p: [
          "All three columns are Discord Phoenix. The ordinary Discord, Android and iPhone are not supported.",
          "Все три столбца про Discord Phoenix. Обычный Discord, Android и iPhone не поддерживаются.",
          "Üç sütun da Discord Phoenix içindir. Normal Discord, Android ve iPhone desteklenmez.",
        ] },
        { table: {
          head: ["", "Windows", "Linux (x86_64)", "macOS (Apple Silicon)"],
          rows: [
            [["PhoeCord's pages in Discord's settings", "Страницы PhoeCord в настройках Discord", "Discord ayarlarındaki PhoeCord sayfaları"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["yes", "да", "evet"]],
            [["Themes and Quick CSS", "Темы и быстрый CSS", "Temalar ve hızlı CSS"], ["yes", "да", "evet"], ["yes, without a few rules", "да, кроме нескольких правил", "evet, birkaç kural dışında"], ["yes, without a few rules", "да, кроме нескольких правил", "evet, birkaç kural dışında"]],
            [["Icon packs", "Наборы иконок", "Simge paketleri"], ["yes", "да", "evet"], ["yes", "да", "evet"], ["no", "нет", "hayır"]],
            [["Animated background", "Анимированный фон", "Hareketli arka plan"], ["yes", "да", "evet"], ["a still picture only", "только неподвижная картинка", "yalnızca hareketsiz resim"], ["a still picture only", "только неподвижная картинка", "yalnızca hareketsiz resim"]],
            [["The **{gui-logs-collect}** button", "Кнопка **{gui-logs-collect}**", "**{gui-logs-collect}** düğmesi"], ["yes", "да", "evet"], ["no", "нет", "hayır"], ["yes", "да", "evet"]],
            [["Fingerprint lock (Windows Hello / Touch ID)", "Замок по отпечатку (Windows Hello / Touch ID)", "Parmak izi kilidi (Windows Hello / Touch ID)"], ["yes", "да", "evet"], ["no", "нет", "hayır"], ["yes", "да", "evet"]],
            [["Discord opens at startup through PhoeCord", "Discord открывается при запуске системы через PhoeCord", "Sistem açılışında Discord PhoeCord üzerinden açılır"], ["yes", "да", "evet"], ["no", "нет", "hayır"], ["no", "нет", "hayır"]],
          ],
        } },
        { p: [
          "Phones: there is no PhoeCord for Android or iPhone. PhoeCord is a desktop mod for Discord Phoenix on Windows, Linux and macOS.",
          "Телефоны: PhoeCord для Android и iPhone нет. PhoeCord это десктопный мод для Discord Phoenix в Windows, Linux и macOS.",
          "Telefonlar: Android veya iPhone için PhoeCord yok. PhoeCord, Windows, Linux ve macOS'ta Discord Phoenix için bir masaüstü modudur.",
        ] },
      ],
    },
    {
      id: "requirements",
      title: ["Systems and Discord builds", "Системы и сборки Discord", "Sistemler ve Discord sürümleri"],
      blocks: [
        { table: {
          head: [[
            "System",
            "Система",
            "Sistem",
          ], [
            "Supported",
            "Поддерживается",
            "Desteklenen",
          ], [
            "Package",
            "Пакет",
            "Paket",
          ]],
          rows: [
            ["Windows", [
              "Windows 10 and 11, x64",
              "Windows 10 и 11, x64",
              "Windows 10 ve 11, x64",
            ], [
              "`PhoeCord_<version>_x64-setup.exe`",
              "`PhoeCord_<версия>_x64-setup.exe`",
              "`PhoeCord_<version>_x64-setup.exe`",
            ]],
            ["macOS", [
              "macOS 13 Ventura or later; Apple Silicon only (Intel Macs build from source since 0.10.1)",
              "macOS 13 Ventura и новее; только Apple Silicon (на Intel Mac с 0.10.1 сборка из исходников)",
              "macOS 13 Ventura veya daha yenisi; yalnızca Apple Silicon (Intel işlemcili Mac'lerde 0.10.1'den beri kaynak koddan derlemek gerekiyor)",
            ], "`..._aarch64.dmg`"],
            ["Linux", "x86_64", [
              "`..._amd64.deb` (Debian, Ubuntu, Mint), `..._x86_64.rpm` (Fedora, openSUSE), `.AppImage` or `.flatpak` (other distributions), or the CLI archive",
              "`..._amd64.deb` (Debian, Ubuntu, Mint), `..._x86_64.rpm` (Fedora, openSUSE), `.AppImage` или `.flatpak` (другие дистрибутивы) или архив CLI",
              "`..._amd64.deb` (Debian, Ubuntu, Mint), `..._x86_64.rpm` (Fedora, openSUSE), `.AppImage` ya da `.flatpak` (diğer dağıtımlar) veya komut satırı arşivi",
            ]],
          ],
        } },
        { ul: [
          [
            `**Phoenix on Windows:** Stable ${STABLE}, also the early-access one; ${list(STABLE_OLDER, "en")} work too. Canary ${list(CANARY, "en")} (${list(CANARY_FILES_ONLY, "en")} were checked in Discord's files only, not in a running client).`,
            `**Phoenix на Windows:** Stable ${STABLE}, это и ранний доступ; ${list(STABLE_OLDER, "ru")} тоже работают. Canary ${list(CANARY, "ru")} (${list(CANARY_FILES_ONLY, "ru")} проверены только по файлам Discord, в запущенном клиенте не смотрели).`,
            `**Windows'ta Phoenix:** Stable ${STABLE}, erken erişim sürümü de budur; ${list(STABLE_OLDER, "tr")} da çalışır. Canary ${list(CANARY, "tr")} (${list(CANARY_FILES_ONLY, "tr")} yalnızca Discord'un dosyalarında kontrol edildi, çalışan istemcide denenmedi).`,
          ],
          [
            `**Phoenix on Linux (x86_64):** Stable ${list(stable, "en")}.`,
            `**Phoenix на Linux (x86_64):** Stable ${list(stable, "ru")}.`,
            `**Linux'ta Phoenix (x86_64):** Stable ${list(stable, "tr")}.`,
          ],
          [
            `**Phoenix on macOS (Apple Silicon):** Stable ${list(MACOS, "en")}.`,
            `**Phoenix на macOS (Apple Silicon):** Stable ${list(MACOS, "ru")}.`,
            `**macOS'ta Phoenix (Apple Silicon):** Stable ${list(MACOS, "tr")}.`,
          ],
          [
            "**A newer build** usually works at once. Where PhoeCord does not find what it needs, Discord opens without PhoeCord's themes and settings page until PhoeCord is updated: [{gui-settings-gate-only}](/wiki/launch#gate-only). Development builds are not supported.",
            "**Более новая сборка** обычно работает сразу. Если PhoeCord не находит в ней нужное, Discord открывается без тем и страницы настроек PhoeCord до обновления PhoeCord: [{gui-settings-gate-only}](/wiki/launch#gate-only). Сборки Development не поддерживаются.",
            "**Daha yeni bir sürüm** genellikle hemen çalışır. PhoeCord gerekeni bulamazsa Discord, PhoeCord güncellenene kadar temaları ve ayar sayfası olmadan açılır: [{gui-settings-gate-only}](/wiki/launch#gate-only). Development sürümleri desteklenmez.",
          ],
          [
            "**Linux needs** `libxkbcommon-x11` for Phoenix itself.",
            "**На Linux нужен** `libxkbcommon-x11` для самого Phoenix.",
            "**Linux'ta** Phoenix'in kendisi için `libxkbcommon-x11` gerekir.",
          ],
        ] },
      ],
    },
    {
      id: "electron",
      title: ["The ordinary Discord", "Обычный Discord", "Normal Discord"],
      blocks: [
        { p: [
          "The Discord most people use is built with Electron, and PhoeCord does not work there at all: no themes, no settings page, no plugins. Everything PhoeCord does needs Discord Phoenix.",
          "Discord, которым пользуется большинство, сделан на Electron, и PhoeCord там не работает вообще: ни тем, ни страницы настроек, ни плагинов. Всему, что делает PhoeCord, нужен Discord Phoenix.",
          "Çoğu kişinin kullandığı Discord Electron ile yapılmıştır ve PhoeCord orada hiç çalışmaz: tema yok, ayar sayfası yok, eklenti yok. PhoeCord'un yaptığı her şey Discord Phoenix ister.",
        ] },
        { p: [
          "How to get Phoenix: [Getting Discord Phoenix](/guides/get-discord-phoenix).",
          "Как получить Phoenix: [Как получить Discord Phoenix](/guides/get-discord-phoenix).",
          "Phoenix nasıl alınır: [Discord Phoenix'i edinmek](/guides/get-discord-phoenix).",
        ] },
      ],
    },
    {
      id: "docs",
      title: ["Where to read more", "Где почитать ещё", "Daha fazlası nerede"],
      blocks: [
        { ul: [
          ["Steps for one task, and short answers: [Guides](/guides).", "Шаги для одной задачи и короткие ответы: [Инструкции](/guides).", "Tek bir iş için adımlar ve kısa cevaplar: [Rehberler](/guides)."],
          [`For developers, in English: [the repository's documents](${DOCS}/README.md).`, `Для разработчиков, на английском: [документы репозитория](${DOCS}/README.md).`, `Geliştiriciler için, İngilizce: [depodaki belgeler](${DOCS}/README.md).`],
        ] },
      ],
    },
  ],
};

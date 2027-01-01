import { DOCS, type TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "how-it-works",
  group: "inside",
  title: ["How it works", "Как это работает", "Nasıl çalışır"],
  lead: [
    "The one layer of PhoeCord, for the curious. You do not need this to use it.",
    "Единственный слой PhoeCord, для любопытных. Чтобы им пользоваться, это знать не нужно.",
    "PhoeCord'un tek katmanı, merak edenler için. Kullanmak için bunu bilmen gerekmez.",
  ],
  description: [
    "How PhoeCord works inside: the loader inside Discord Phoenix that draws themes and settings pages, and why there is no proxy and no plugin system.",
    "Как PhoeCord устроен внутри: загрузчик внутри Discord Phoenix, который рисует темы и страницы настроек, и почему нет прокси и системы плагинов.",
    "PhoeCord içeride nasıl çalışır: temaları ve ayar sayfalarını çizen Discord Phoenix'in içindeki yükleyici ve neden proxy ile eklenti sistemi olmadığı.",
  ],
  sections: [
    { id: "how-it-works", title: ["No network layer", "Без сетевого слоя", "Ağ katmanı yok"], blocks: [
        { p: [
          "PhoeCord never sits in your traffic: no proxy, no certificate, no trust-store change. Discord's API, Gateway, media and voice connections go exactly where they would go without PhoeCord. Everything PhoeCord does happens on your screen, inside Discord Phoenix.",
          "PhoeCord никогда не встаёт в ваш трафик: ни прокси, ни сертификата, ни изменений хранилища доверия. API, Gateway, медиа и голосовые соединения Discord идут ровно туда, куда шли бы без PhoeCord. Всё, что делает PhoeCord, происходит на вашем экране, внутри Discord Phoenix.",
          "PhoeCord trafiğine hiç girmez: proxy yok, sertifika yok, güven deposunda değişiklik yok. Discord'un API, Gateway, medya ve ses bağlantıları, PhoeCord olmasaydı nereye gidecekse oraya gider. PhoeCord'un yaptığı her şey ekranında, Discord Phoenix'in içinde olur.",
        ] },
    ] },
    { id: "ui-layer", title: ["The layer inside Discord", "Слой внутри Discord", "Discord'un içindeki katman"], blocks: [
        { p: [
          "On Windows `phoecord launch` starts Phoenix and injects the loader (`version.dll` from PhoeCord's `loader` folder), which hooks Phoenix's own functions. On the 2.0.x builds every target is found structurally from the client's own code, with no signature table. On a build where PhoeCord cannot find its hooks, Phoenix starts gate-only, without PhoeCord's themes and settings page, until a PhoeCord update supports it. On Linux the loader is a shared object (`libphoecord_loader.so`) started with `LD_PRELOAD`. On macOS (Apple Silicon) `phoecord launch` starts a re-signed copy of Phoenix with `libphoecord_loader.dylib`.",
          "В Windows `phoecord launch` запускает Phoenix и внедряет загрузчик (`version.dll` из папки `loader` PhoeCord), который перехватывает функции самого Phoenix. На сборках 2.0.x каждая цель находится структурно, по коду клиента, без таблицы сигнатур. На сборке, где PhoeCord не находит свои хуки, Phoenix запускается только с обходом, без тем и страницы настроек PhoeCord, пока обновление PhoeCord её не поддержит. В Linux загрузчик это разделяемая библиотека (`libphoecord_loader.so`), которая подгружается через `LD_PRELOAD`. В macOS (Apple Silicon) `phoecord launch` запускает переподписанную копию Phoenix с `libphoecord_loader.dylib`.",
          "Windows'ta `phoecord launch`, Phoenix'i başlatır ve yükleyiciyi (PhoeCord'un `loader` klasöründeki `version.dll`) içine enjekte eder; yükleyici Phoenix'in kendi işlevlerine hook koyar. 2.0.x sürümlerinde her hedef, imza tablosu olmadan, istemcinin kendi kodundan yapısal olarak bulunur. PhoeCord'un hook'larını bulamadığı bir sürümde Phoenix, bir PhoeCord güncellemesi onu destekleyene kadar gate-only, yani PhoeCord temaları ve ayar sayfası olmadan başlar. Linux'ta yükleyici, `LD_PRELOAD` ile başlatılan bir paylaşılan nesnedir (`libphoecord_loader.so`). macOS'ta (Apple Silicon) `phoecord launch`, Phoenix'in yeniden imzalanmış bir kopyasını `libphoecord_loader.dylib` ile başlatır.",
        ] },
    ] },
    { id: "themes-layer", title: ["Themes and settings", "Темы и настройки", "Temalar ve ayarlar"], blocks: [
        { p: [
          "The loader draws PhoeCord's section in Discord's settings, applies the active theme and your Quick CSS rules to what Phoenix draws, and reads its settings from `config.toml`. There is no plugin system and no code from other people is loaded: themes are data, not programs.",
          "Загрузчик рисует раздел PhoeCord в настройках Discord, применяет действующую тему и ваши правила Quick CSS к тому, что рисует Phoenix, и читает настройки из `config.toml`. Системы плагинов нет, и чужой код не загружается: темы это данные, а не программы.",
          "Yükleyici, Discord ayarlarında PhoeCord'un bölümünü çizer, etkin temayı ve Quick CSS kurallarını Phoenix'in çizdiklerine uygular ve ayarlarını `config.toml` dosyasından okur. Eklenti sistemi yok ve başkalarının kodu yüklenmez: temalar program değil veridir.",
        ] },
    ] },
    { id: "crates", title: ["The parts of the code", "Части кода", "Kodun bölümleri"], blocks: [
        { p: [
          `\`phoecord-core\` (shared helpers, the fingerprint lock), \`phoecord-transport\`, \`phoecord-loader\` (the in-process part), \`phoecord-sigs\` (the locators), \`phoecord-installer\` and \`-installer-gui\`, \`phoecord-i18n\`, \`phoecord-cli\`. Where every file lives: [CODE_MAP.md](${DOCS}/CODE_MAP.md); the design: [ARCHITECTURE.md](${DOCS}/ARCHITECTURE.md).`,
          `\`phoecord-core\` (конфиг, типы API), \`phoecord-transport\`, \`phoecord-loader\` (часть внутри процесса), \`phoecord-sigs\` (локаторы), \`phoecord-installer\` и \`-installer-gui\`, \`phoecord-i18n\`, \`phoecord-cli\`. Где что лежит: [CODE_MAP.md](${DOCS}/CODE_MAP.md); устройство: [ARCHITECTURE.md](${DOCS}/ARCHITECTURE.md).`,
          `\`phoecord-core\` (yapılandırma, API türleri), \`phoecord-transport\`, \`phoecord-loader\` (süreç içi kısım), \`phoecord-sigs\` (bulucular), \`phoecord-installer\` ve \`-installer-gui\`, \`phoecord-i18n\`, \`phoecord-cli\`. Her dosyanın yeri: [CODE_MAP.md](${DOCS}/CODE_MAP.md); tasarım: [ARCHITECTURE.md](${DOCS}/ARCHITECTURE.md).`,
        ] },
    ] },
  ],
};

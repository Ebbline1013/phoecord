import type { Guide } from "./types.ts";
import { MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";

const DC = "https://discord.gg/dV3pVd2aDY";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

export const ru: Guide[] = [
  {
    slug: "vencord-for-discord-phoenix",
    title: "Vencord для Discord Phoenix",
    description: "Vencord не работает в Discord Phoenix. Как перенести тему в PhoeCord, что там умеет Quick CSS и что с собой не забрать.",
    lead: "Сам Vencord в Phoenix не запускается. Рассказываем, как забрать с собой тему и чего будет не хватать.",
    sections: [
      {
        title: "Почему Vencord не работает в Phoenix",
        blocks: [
          { p: "Vencord меняет JavaScript обычного приложения Discord. Phoenix написан на Rust и собран в готовую программу. JavaScript внутри нет, и зацепиться Vencord не за что." },
          { p: "PhoeCord это отдельный бесплатный мод, сделанный под Phoenix: темы, Quick CSS и собственная страница настроек внутри клиента. Плагинов в нём нет, и в трафик он не встаёт. Его делает не команда Vencord." },
        ],
      },
      {
        title: "Как перенести тему",
        howto: true,
        blocks: [
          { ol: [
            `Откройте Discord ярлыком ${SHORTCUT} и зайдите в настройки Discord.`,
            "В конце списка слева найдите раздел PhoeCord и откройте **{phoenix-sidebar-themes}**.",
            "Нажмите **{phoenix-themes-import}** и выберите файл темы `.css`.",
            "Нажмите на тему в списке. В самом Discord в разделе **Настройки → Внешний вид** должна стоять тёмная или светлая тема: цветная тема Nitro закрашивает тему PhoeCord.",
          ] },
          { p: "Переносятся только цвета. Расположение, шрифты и другие правила CSS не переносятся, потому что Phoenix не веб-страница. Midnight, system24, ClearVision и четыре варианта Catppuccin уже есть в списке, их импортировать не нужно." },
        ],
      },
      {
        title: "Чего не будет",
        blocks: [
          { ul: [
            "Плагины Vencord не переносятся: в PhoeCord нет системы плагинов, ни в Phoenix, ни где-либо ещё.",
            "Сниппеты CSS из Vencord не работают: веб-страницы, которую они меняли, больше нет. С 1.6.0 у PhoeCord есть свой быстрый CSS с [правилами для Phoenix](/ru/wiki/themes#quick-css).",
            "Правкам веб-версии и инструментам разработчика в Phoenix делать нечего.",
            "На Mac некоторые правила тем делают меньше, чем в Windows и Linux. Подробнее: [Discord Phoenix на Mac](/ru/guides/discord-phoenix-mac).",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Можно оставить Vencord в старом Discord?", a: "Да. PhoeCord не трогает файлы Vencord, а Phoenix стоит рядом с обычным Discord." },
      { q: "PhoeCord работает и в обычном Discord?", a: "Нет. PhoeCord работает только внутри Discord Phoenix: темы, Quick CSS и его страница настроек." },
      { q: "Сторонние плагины Vencord (userplugins) работают?", a: "Нет. Их код на TypeScript в Phoenix не запустить, а PhoeCord не загружает плагины никаких видов." },
    ],
  },
  {
    slug: "get-discord-phoenix",
    title: "Как получить Discord Phoenix",
    description: "Два способа получить Discord Phoenix: переключатель в настройках Discord, если есть ранний доступ, или установка через PhoeCord, если страницы Phoenix нет.",
    lead: "Phoenix это новый нативный клиент Discord для компьютера. Если Discord вам его предлагает, хватит одного переключателя. Если нет, в Windows и Linux его может поставить PhoeCord.",
    sections: [
      {
        title: "Ранний доступ есть",
        howto: true,
        blocks: [
          { ol: [
            "Откройте Discord и зайдите в **Настройки → Phoenix**.",
            "Нажмите **Switch to Phoenix**. Discord перезапустится уже как Phoenix.",
          ] },
          { p: "Вернуться можно на той же странице. Переключатель действует только на этом компьютере. Обновляет такой Phoenix сам Discord." },
          { p: `Нужны темы? [Поставьте PhoeCord](/ru/download) и дальше открывайте Discord ярлыком ${SHORTCUT}. Собственный ярлык Discord запускает Phoenix без PhoeCord.` },
        ],
      },
      {
        title: "Страницы Phoenix в настройках нет",
        howto: true,
        blocks: [
          { p: "Способ для Windows 10 и 11 (x64) и для Linux (x86_64)." },
          { ol: [
            "[Скачайте PhoeCord](/ru/download), установите его и откройте окно программы.",
            "На вкладке **{gui-tab-install}** найдите карточку **{gui-phoenix-install-title}**.",
            "Оставьте **{gui-dbuild-channel-stable}** и нажмите **{gui-phoenix-install-action|Stable}**. PhoeCord скачает пакет с серверов Discord и сверит его SHA-256.",
            "Нажмите **{gui-install-action}**, если ещё не нажимали.",
            `Откройте Discord ярлыком ${SHORTCUT} и войдите в аккаунт.`,
          ] },
          { p: "В терминале: `phoecord phoenix install`. Для Canary добавьте `--release canary`." },
        ],
      },
      {
        title: "На Mac",
        blocks: [
          { p: "На Mac PhoeCord поставить Phoenix не может, нужен ранний доступ от Discord. Когда он есть, PhoeCord работает в Phoenix на Mac с Apple Silicon: [Discord Phoenix на Mac](/ru/guides/discord-phoenix-mac)." },
        ],
      },
      {
        title: "Stable или Canary",
        blocks: [
          { p: `Берите Stable. Этот выпуск PhoeCord проверен со Stable ${STABLE}. В Canary изменения приходят раньше, и ломается он чаще. Все поддерживаемые сборки перечислены в [требованиях](/ru/wiki/start#requirements).` },
          { p: "Если в Windows вышла сборка, которую PhoeCord ещё не знает, Discord всё равно откроется, но без тем и страницы настроек PhoeCord, пока PhoeCord не обновится." },
        ],
      },
    ],
    questions: [
      { q: "Phoenix заменит мой старый Discord?", a: "Нет. Он ставится рядом, старым можно пользоваться и дальше." },
      { q: "Discord пишет «This app isn't available for your account».", a: `Phoenix запущен без PhoeCord. Закройте его и откройте ярлыком ${SHORTCUT} или из окна PhoeCord.` },
      { q: "Discord пишет «Build expired».", a: "Сборка Discord перестаёт работать через 14 дней после выхода. Обновите её: вкладка **{gui-tab-install}**, карточка **{gui-dbuild-title}**. Если новее ничего нет, включите **{phoenix-pc-no-expiry}** на странице PhoeCord в настройках Discord. Совсем старую сборку Discord всё равно может не пустить." },
      { q: "Можно попробовать без установки?", a: "Загрузки этого форка такой нет: PhoeCord Portable это загрузка исходного проекта с его сборкой. Поставьте этот форк со [страницы скачивания](/ru/download); портативный режим (`portable.txt` рядом с программой) тогда держит данные в этой папке." },
    ],
  },
  {
    slug: "betterdiscord-on-discord-phoenix",
    title: "Темы BetterDiscord в Discord Phoenix",
    description: "Плагины BetterDiscord в Discord Phoenix не запускаются, а тема может принести свои цвета. Как её импортировать и что останется позади.",
    lead: "Файлы плагинов BetterDiscord в Phoenix не работают. Темы могут принести свои цвета, а у PhoeCord есть свой Quick CSS.",
    sections: [
      {
        title: "Что будет с файлами .plugin.js и .theme.css",
        blocks: [
          { ul: [
            "Файл `.plugin.js` это JavaScript для обычного приложения Discord. В Phoenix JavaScript нет, поэтому запустить его там нельзя ни с PhoeCord, ни без него.",
            "Файл `.theme.css` можно импортировать. Цвета перенесутся, остальной CSS нет.",
            "Список плагинов и настройки BetterDiscord не импортируются, а в PhoeCord нет плагинов, которые можно было бы включить.",
          ] },
        ],
      },
      {
        title: "Как импортировать тему BetterDiscord",
        howto: true,
        blocks: [
          { ol: [
            "В Phoenix откройте настройки Discord и в разделе PhoeCord выберите **{phoenix-sidebar-themes}**.",
            "Нажмите **{phoenix-themes-import}** и выберите файл `.theme.css`. На кнопке написано Vencord, но файлы тем у обоих модов одинаковые.",
            "Нажмите на новую тему в списке, чтобы включить её.",
          ] },
          { p: "Тема, в которой в основном цвета, будет похожа на оригинал. Тема, которая переставляет части окна, превратится в обычный Discord другого цвета." },
        ],
      },
    ],
    questions: [
      { q: "BetterDiscord и PhoeCord уживутся на одном компьютере?", a: "Да. BetterDiscord остаётся в обычном Discord, а PhoeCord работает в Phoenix. Это две разные программы." },
      { q: "Моя тема после импорта выглядит не так.", a: "Перенеслись только цвета. Для остального у Quick CSS в PhoeCord есть [правила для Phoenix](/ru/wiki/themes#quick-css); если застряли, спросите в [нашем Discord](" + DC + ")." },
    ],
  },
  {
    slug: "discord-phoenix-linux",
    title: "Discord Phoenix на Linux",
    description: "Как поставить Discord Phoenix на Debian, Ubuntu, Mint, Fedora, openSUSE и Arch через PhoeCord: пакеты, библиотеки, команды и что пока не работает.",
    lead: "У Phoenix есть версия для Linux. Здесь написано, как поставить её через PhoeCord, какие библиотеки нужны и что там пока не работает.",
    sections: [
      {
        title: "Что понадобится",
        blocks: [
          { ul: [
            "Компьютер с 64-битным процессором Intel или AMD (x86_64).",
            "`libxkbcommon-x11`, без неё Phoenix не запустится. Debian, Ubuntu и Mint: `sudo apt install libxkbcommon-x11-0`. Arch: `sudo pacman -S libxkbcommon-x11`.",
          ] },
        ],
      },
      {
        title: "Установка",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте PhoeCord](/ru/download): `.deb` для Debian, Ubuntu и Mint, `.rpm` для Fedora и openSUSE.",
            "Установите файл: `sudo apt install ./<файл>` или `sudo dnf install ./<файл>`.",
            "Откройте **PhoeCord** из меню приложений.",
            "Phoenix ещё нет? На вкладке **{gui-tab-install}** нажмите **{gui-phoenix-install-action|Stable}**. PhoeCord скачает пакет для Linux с серверов Discord.",
            "Нажмите **{gui-install-action}**.",
            `Закройте Discord, если он открыт, и запустите его из меню приложений пунктом ${SHORTCUT}.`,
          ] },
          { p: "Fedora: `.rpm` подписан ключом PhoeCord. Один раз добавьте ключ и ставьте. Fedora переходит к тому, что пакеты, подпись которых нельзя проверить, не ставятся." },
          { code: "sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc\nsudo dnf install ./PhoeCord_<version>_x86_64.rpm" },
          { p: "Без ключа, а также для релиза, вышедшего до подписи: `sudo rpm -U --nosignature ./PhoeCord_<version>_x86_64.rpm`. Сама эта команда недостающие зависимости не ставит и подпись не проверяет, поэтому сначала сверьте файл с `SHA256SUMS`." },
          { p: "Для Arch и других дистрибутивов возьмите архив `phoecord-*-linux-x86_64.tar.gz` на странице [релизов](https://github.com/Ebbline1013/phoecord/releases). Это консольная программа без окна:" },
          { code: "phoecord phoenix install             # если Phoenix ещё нет\nphoecord setup\nphoecord launch --channel phoenix" },
        ],
      },
      {
        title: "Что работает, а что нет",
        blocks: [
          { p: `PhoeCord поддерживает в Linux Phoenix Stable: ${list([STABLE, ...STABLE_OLDER], "ru")}. Темы, Quick CSS и страницы настроек работают.` },
          { p: "Чего в Linux нет:" },
          { ul: [
            "Анимированные фоны только в Windows.",
            "Несколько правил элементов тем пока ничего не делают: созданные стили при наведении, `::before` и `::after`, файлы `@font-face`.",
            "Всё, что на [странице тем](/ru/wiki/themes) названо «только Windows».",
          ] },
          { p: "Сам Discord тот же, что в Windows; отличается только экранный слой PhoeCord." },
        ],
      },
      {
        title: "Если что-то не так",
        blocks: [
          { ul: [
            "Discord не запускается: первым делом проверьте `libxkbcommon-x11`.",
            "Discord бесконечно подключается: это собственный сетевой путь Discord, которого PhoeCord не касается. Проверьте соединение и запустите Discord снова.",
            "PhoeCord нигде не видно: скорее всего, Discord запущен своим пунктом меню. Если нет, загляните в `loader.log` в папке `~/.local/share/phoecord/`.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "А с Discord из Flatpak работает?", a: "PhoeCord видит Phoenix в папке Flatpak, но запуск снаружи песочницы не проверяли. Возьмите тот Phoenix, который ставит PhoeCord." },
      { q: "Как PhoeCord обновляется в Linux?", a: "Версии из `.deb` и `.rpm` сами ищут обновления. Чтобы поставить обновление, окно PhoeCord спросит ваш пароль. Архив сам не обновляется." },
      { q: "Как его удалить?", a: "Нажмите **{gui-uninstall}** в окне PhoeCord, затем выполните `sudo apt remove phoecord` или `sudo dnf remove phoecord`." },
    ],
  },
  {
    slug: "discord-phoenix-mac",
    title: "Discord Phoenix на Mac",
    description: "Discord Phoenix с темами на Mac с Apple Silicon: что нужно, как пройти предупреждения macOS и что там работает.",
    lead: "PhoeCord работает в Phoenix на Mac с Apple Silicon. По дороге macOS попросит несколько разрешений. Здесь они разобраны по порядку.",
    sections: [
      {
        title: "Что понадобится",
        blocks: [
          { ul: [
            "Mac с чипом M1 или новее. Для Mac на Intel готовой сборки нет, только [сборка из исходников](/ru/wiki/development#build).",
            "macOS 13 Ventura или новее.",
            "Discord Phoenix от самого Discord: **Настройки → Phoenix → Switch to Phoenix**. Поставить Phoenix на Mac сам PhoeCord не может. Если такой страницы в настройках нет, остаётся ждать раннего доступа.",
          ] },
        ],
      },
      {
        title: "Установка PhoeCord",
        howto: true,
        blocks: [
          { ol: [
            "[Скачайте](/ru/download) `.dmg` для Apple Silicon и перетащите **PhoeCord** в «Программы».",
            "Откройте PhoeCord. macOS напишет, что не может проверить приложение. Нажмите **Готово**, а не «Переместить в Корзину».",
            "Откройте **Системные настройки → Конфиденциальность и безопасность**, прокрутите до строки про PhoeCord и нажмите **Всё равно открыть**. Это нужно один раз.",
            "На вкладке **{gui-tab-install}** нажмите **{gui-install-action}**.",
            "Discord Phoenix нет в списке? Значит, macOS прячет папку Discord. Нажмите **{gui-open-privacy}**, откройте «Полный доступ к диску», включите PhoeCord и нажмите **{gui-check-again}**.",
            "Полностью закройте Discord. Потом откройте его из окна PhoeCord или приложением `Discord … (PhoeCord)`, которое PhoeCord кладёт в вашу личную папку «Программы». Его легко найти через Spotlight.",
          ] },
          { p: "Discord, открытый из Dock или Finder, запускается без PhoeCord." },
        ],
      },
      {
        title: "Что работает",
        blocks: [
          { p: `На Mac PhoeCord поддерживает Phoenix Stable ${list(MACOS, "ru")}. Темы, Quick CSS и страницы настроек PhoeCord работают там, где их хуки находятся на Apple Silicon.` },
          { p: "PhoeCord запускает собственную переподписанную копию Phoenix и не меняет приложение Discord, поэтому, возможно, придётся войти ещё раз." },
        ],
      },
      {
        title: "Если что-то не так",
        blocks: [
          { ul: [
            "macOS пишет, что PhoeCord повреждён: выполните в Терминале `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` и откройте приложение снова.",
            "Discord совсем не запускается: полностью закройте его и откройте из окна PhoeCord, чтобы запустилась переподписанная копия.",
            "После обновления до 1.5.10 или новее Phoenix пропал из списка: уберите PhoeCord из «Полного доступа к диску» и добавьте ещё раз.",
            "«Build expired»: включите **{phoenix-pc-no-expiry}** на странице PhoeCord в настройках Discord.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Можно открыть Phoenix на Mac через PhoeCord без раннего доступа?", a: "Нет. Скачать Phoenix там он не может, и экран доступа самого Discord в нынешних сборках для Mac тоже не обходит." },
      { q: "Как удалить PhoeCord?", a: "Сначала нажмите **{gui-uninstall}** в окне PhoeCord, затем перенесите приложение в Корзину." },
    ],
  },
];

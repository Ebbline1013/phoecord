import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "launch",
  group: "use",
  title: ["Starting Discord", "Запуск Discord", "Discord'u başlatmak"],
  lead: [
    "How PhoeCord starts Discord, which Phoenix it starts, and gate-only, the plain start for when something is wrong.",
    "Как PhoeCord запускает Discord, какой именно Phoenix, и запуск «только с обходом» на случай проблем.",
    "PhoeCord Discord'u nasıl başlatır, hangi Phoenix'i başlatır ve bir sorun olduğunda düz başlatma olan gate-only.",
  ],
  description: [
    "Starting Discord through PhoeCord: the shortcut, Phoenix Stable and Canary builds, opening at startup and gate-only start.",
    "Запуск Discord через PhoeCord: ярлык, сборки Phoenix Stable и Canary, открытие при запуске системы и запуск только с обходом.",
    "Discord'u PhoeCord üzerinden başlatmak: kısayol, Phoenix Stable ve Canary sürümleri, sistem açılışında açılma ve gate-only başlatma.",
  ],
  sections: [
    {
      id: "launch",
      title: ["Through PhoeCord, always", "Всегда через PhoeCord", "Her zaman PhoeCord üzerinden"],
      blocks: [
        { p: [
          "Themes and PhoeCord's settings page are there only when PhoeCord started Discord. Close Discord completely first, also in the tray, then use one of these:",
          "Темы и страница настроек PhoeCord есть, только если Discord запустил PhoeCord. Сначала полностью закройте Discord, в том числе в трее, а потом выберите любой способ:",
          "Temalar ve PhoeCord ayar sayfası yalnızca Discord'u PhoeCord başlattığında vardır. Önce Discord'u sistem tepsisi dahil tamamen kapat, sonra bunlardan birini kullan:",
        ] },
        { ul: [
          [
            "**The shortcut** PhoeCord made: **Discord Phoenix (PhoeCord)**, or **Discord Canary (PhoeCord)** and so on. It is in the Start menu, in the Linux app menu, or on a Mac in your own **Applications** folder.",
            "**Ярлык**, который создал PhoeCord: **Discord Phoenix (PhoeCord)**, **Discord Canary (PhoeCord)** и так далее. Он в меню «Пуск», в меню приложений Linux или на Mac в вашей личной папке **Программы**.",
            "PhoeCord'un yaptığı **kısayol**: **Discord Phoenix (PhoeCord)**, **Discord Canary (PhoeCord)** gibi. Başlat menüsünde, Linux uygulama menüsünde veya Mac'te kendi **Uygulamalar** klasöründedir.",
          ],
          [
            "**The button** on the PhoeCord window's **{gui-tab-install}** tab.",
            "**Кнопка** на вкладке **{gui-tab-install}** в окне PhoeCord.",
            "PhoeCord penceresinin **{gui-tab-install}** sekmesindeki **düğme**.",
          ],
          [
            "**The terminal:** `phoecord launch`.",
            "**Терминал:** `phoecord launch`.",
            "**Terminal:** `phoecord launch`.",
          ],
        ] },
        { p: [
          "Restarting Discord from inside goes through PhoeCord too: Ctrl+R on Windows, or **{phoenix-pc-restart}** on PhoeCord's page in Discord's settings. Discord's own shortcut, the Dock and Finder start it without PhoeCord.",
          "Перезапуск изнутри Discord тоже идёт через PhoeCord: Ctrl+R на Windows или **{phoenix-pc-restart}** на странице PhoeCord в настройках Discord. Собственный ярлык Discord, Dock и Finder запускают его без PhoeCord.",
          "Discord'u içinden yeniden başlatmak da PhoeCord üzerinden olur: Windows'ta Ctrl+R veya Discord ayarlarındaki PhoeCord sayfasında **{phoenix-pc-restart}**. Discord'un kendi kısayolu, Dock ve Finder onu PhoeCord olmadan başlatır.",
        ] },
        { code: [
          "phoecord launch                      # one client installed\nphoecord launch --channel canary     # phoenix\nphoecord launch --channel phoenix --release canary --build latest   # Phoenix: stable (default) | canary\nphoecord phoenix install             # no Phoenix yet",
          "phoecord launch                      # установлен один клиент\nphoecord launch --channel canary     # phoenix\nphoecord launch --channel phoenix --release canary --build latest   # Phoenix: stable (по умолчанию) | canary\nphoecord phoenix install             # Phoenix ещё нет",
          "phoecord launch                      # tek bir istemci kurulu\nphoecord launch --channel canary     # phoenix\nphoecord launch --channel phoenix --release canary --build latest   # Phoenix: stable (varsayılan) | canary\nphoecord phoenix install             # henüz Phoenix yoksa",
        ] },
        { ul: [
          [
            "With several clients installed and no `--channel`, `launch` lists them and stops: it never picks silently.",
            "Если клиентов несколько и `--channel` не указан, `launch` покажет список и остановится: он никогда не выбирает молча.",
            "Birden fazla istemci kuruluysa ve `--channel` verilmemişse `launch` onları listeler ve durur: hiçbir zaman sana sormadan seçmez.",
          ],
          [
            "`phoecord setup --channel canary` adds a Start-menu shortcut \"Discord Canary (PhoeCord)\"; `uninstall` removes it.",
            "`phoecord setup --channel canary` добавляет ярлык в меню «Пуск» «Discord Canary (PhoeCord)»; `uninstall` его убирает.",
            "`phoecord setup --channel canary` Başlat menüsüne \"Discord Canary (PhoeCord)\" kısayolunu ekler, `uninstall` onu kaldırır.",
          ],
          [
            "macOS needs 13 (Ventura) or later: the client is started with `open -n -a`.",
            "В macOS нужна версия 13 (Ventura) и новее: клиент запускается через `open -n -a`.",
            "macOS 13 (Ventura) veya daha yenisi gerekir: istemci `open -n -a` ile başlatılır.",
          ],
        ] },
      ],
    },
    {
      id: "sign-in",
      title: ["When the computer starts", "При включении компьютера", "Bilgisayar açılınca"],
      blocks: [
        { p: [
          "On Windows PhoeCord takes the place of Discord's own start-up entry, so Discord opens through PhoeCord at startup. Switch it on the window's **{gui-tab-settings}** tab or with `phoecord autostart discord on|off`. Switched off, or after uninstalling, Discord's own entry is put back as it was.",
          "На Windows PhoeCord встаёт на место записи автозапуска самого Discord, поэтому при запуске Windows Discord открывается через PhoeCord. Переключается на вкладке **{gui-tab-settings}** в окне или командой `phoecord autostart discord on|off`. После выключения или удаления запись Discord возвращается такой, какой была.",
          "Windows'ta PhoeCord, Discord'un kendi başlangıç girdisinin yerine geçer; Windows açılışında Discord PhoeCord üzerinden açılır. Penceredeki **{gui-tab-settings}** sekmesinden veya `phoecord autostart discord on|off` ile değiştir. Kapatınca veya PhoeCord'u kaldırınca Discord'un girdisi eski haline döner.",
        ] },
      ],
    },
    {
      id: "phoenix-builds",
      title: ["Which Phoenix starts", "Какой Phoenix запускается", "Hangi Phoenix başlar"],
      blocks: [
        { p: [
          "PhoeCord follows one release of Phoenix, **Stable** by default or **Canary**. The **{gui-dbuild-title}** card on the window's **{gui-tab-install}** tab picks the release, shows the build that will start and updates it in a click. Nothing replaces the Discord you installed: new builds are kept beside it.",
          "PhoeCord следит за одним выпуском Phoenix: по умолчанию **Stable** или **Canary**. Карточка **{gui-dbuild-title}** на вкладке **{gui-tab-install}** выбирает выпуск, показывает сборку, которая запустится, и обновляет её одним нажатием. Установленный вами Discord ничто не заменяет: новые сборки лежат рядом.",
          "PhoeCord tek bir Phoenix sürüm kanalını takip eder: varsayılan **Stable** veya **Canary**. Penceredeki **{gui-tab-install}** sekmesinde bulunan **{gui-dbuild-title}** kartı kanalı seçer, başlayacak sürümü gösterir ve tek tıkla günceller. Kurduğun Discord'un yerine bir şey geçmez: yeni sürümler yanında durur.",
        ] },
        { ul: [
          [
            "**Early-access Phoenix** from Discord is updated by Discord itself. PhoeCord just starts the newest one.",
            "**Phoenix раннего доступа** обновляет сам Discord. PhoeCord просто запускает самый новый.",
            "Discord'un verdiği **erken erişim Phoenix'i** Discord'un kendisi günceller. PhoeCord yalnızca en yenisini başlatır.",
          ],
          [
            "**A Phoenix PhoeCord installed** (Windows): each start looks for a newer build and downloads it in the background, checked by Discord's own SHA-256. It is used once it passes PhoeCord's check. If none passes, the newest one opens without PhoeCord's themes and settings page.",
            "**Phoenix, который поставил PhoeCord** (Windows): при каждом запуске ищется более новая сборка и скачивается в фоне, с проверкой по SHA-256 самого Discord. Она включается, когда пройдёт проверку PhoeCord. Если не прошла ни одна, самая новая открывается без тем и страницы настроек PhoeCord.",
            "**PhoeCord'un kurduğu Phoenix** (Windows): her başlatmada daha yeni bir sürüm aranır ve arka planda indirilir, Discord'un kendi SHA-256 değeriyle doğrulanır. PhoeCord'un denetiminden geçince kullanılır. Hiçbiri geçmezse en yenisi PhoeCord temaları ve ayar sayfası olmadan açılır.",
          ],
          [
            "**One fixed build:** `build` under `[phoenix]` in `config.toml`, or `--build` for one start: `latest`, `installed` or a version.",
            "**Одна определённая сборка:** `build` в разделе `[phoenix]` файла `config.toml` или `--build` на один запуск: `latest`, `installed` или номер версии.",
            "**Tek bir sabit sürüm:** `config.toml` içinde `[phoenix]` altındaki `build` veya tek başlatma için `--build`: `latest`, `installed` ya da bir sürüm numarası.",
          ],
          [
            "**A build that has expired.** Discord stops a build 14 days after it was made. **{phoenix-pc-no-expiry}** on PhoeCord's page ignores that. It is off by default, and Discord may still refuse a very old build.",
            "**Сборка с истёкшим сроком.** Discord отключает сборку через 14 дней после её выпуска. Настройка **{phoenix-pc-no-expiry}** на странице PhoeCord это обходит. По умолчанию она выключена, а совсем старую сборку Discord всё равно может не пустить.",
            "**Süresi dolmuş sürüm.** Discord bir sürümü yapıldıktan 14 gün sonra durdurur. PhoeCord sayfasındaki **{phoenix-pc-no-expiry}** ayarı bunu yok sayar. Varsayılan olarak kapalıdır ve Discord çok eski bir sürümü yine reddedebilir.",
          ],
          [
            "**The access screen.** A Phoenix started through PhoeCord opens past \"This app isn't available for your account\". `access_gate = false` under `[phoenix]` leaves the screen as Discord has it. On some Mac builds there is nothing PhoeCord can answer, and the screen stays.",
            "**Экран доступа.** Phoenix, запущенный через PhoeCord, проходит мимо «This app isn't available for your account». `access_gate = false` в `[phoenix]` оставляет этот экран как у Discord. На некоторых сборках для Mac ответить за Discord не получается, и экран остаётся.",
            "**Erişim ekranı.** PhoeCord üzerinden başlatılan Phoenix, \"This app isn't available for your account\" ekranını geçer. `[phoenix]` altında `access_gate = false` bu ekranı Discord'daki gibi bırakır. Bazı Mac sürümlerinde PhoeCord'un yanıtlayabileceği bir şey yoktur ve ekran kalır.",
          ],
        ] },
        { p: [
          "No Phoenix yet? [Getting Discord Phoenix](/guides/get-discord-phoenix).",
          "Phoenix ещё нет? [Как получить Discord Phoenix](/guides/get-discord-phoenix).",
          "Henüz Phoenix yok mu? [Discord Phoenix'i edinmek](/guides/get-discord-phoenix).",
        ] },
      ],
    },
    {
      id: "profiles",
      title: ["Profiles: two accounts at once", "Профили: два аккаунта сразу", "Profiller: aynı anda iki hesap"],
      blocks: [
        { p: [
          "A profile is a second Discord Phoenix with its own account, settings, themes and data, open at the same time as the first: a main and an alt account side by side. It is the same Discord, started by PhoeCord with folders of its own.",
          "Профиль это второй Discord Phoenix со своим аккаунтом, настройками, темами и данными, открытый одновременно с первым: основной и запасной аккаунт рядом. Это тот же Discord, который PhoeCord запускает со своими папками.",
          "Profil, kendi hesabı, ayarları, temaları ve verisi olan ve ilkiyle aynı anda açık duran ikinci bir Discord Phoenix'tir: ana ve yedek hesap yan yana. Aynı Discord'dur, PhoeCord onu kendi klasörleriyle başlatır.",
        ] },
        { ul: [
          [
            "**Add one** in the window under **{gui-tab-settings}** > **{gui-profiles}**, or with `phoecord profiles add <name>`. It gets a shortcut **Discord (PhoeCord, <name>)** and a taskbar button of its own; `phoecord launch --profile <name>` starts it too.",
            "**Добавить** можно в окне: **{gui-tab-settings}** > **{gui-profiles}**, или командой `phoecord profiles add <имя>`. Появится ярлык **Discord (PhoeCord, <имя>)** и своя кнопка на панели задач; запустить можно и командой `phoecord launch --profile <имя>`.",
            "**Eklemek** için pencerede **{gui-tab-settings}** > **{gui-profiles}**, ya da `phoecord profiles add <ad>`. **Discord (PhoeCord, <ad>)** kısayolu ve görev çubuğunda kendi düğmesi olur; `phoecord launch --profile <ad>` ile de başlar.",
          ],
          [
            "**It starts signed out.** Sign in there yourself. PhoeCord copies no token and no login, only its own settings and themes as they are at that moment. Settings and themes are separate from then on.",
            "**Запускается без входа.** Войдите там сами. PhoeCord не копирует ни токен, ни вход, только свои настройки и темы на этот момент. Дальше настройки и темы у профиля отдельные.",
            "**Oturum açılmamış olarak başlar.** Orada oturumu kendin aç. PhoeCord token veya giriş kopyalamaz, yalnızca kendi ayarlarını ve temalarını o anki haliyle alır. Sonrasında ayarlar ve temalar ayrıdır.",
          ],
          [
            "**What both share:** the Discord install and its build, so the Phoenix settings of the main one count for profiles too. `discord://` links open in the main one.",
            "**Что общее:** установка Discord и её сборка, поэтому настройки Phoenix из основного действуют и в профилях. Ссылки `discord://` открываются в основном.",
            "**İkisinin ortak yanı:** Discord kurulumu ve sürümü; bu yüzden ana olanın Phoenix ayarları profillerde de geçerlidir. `discord://` bağlantıları ana olanda açılır.",
          ],
          [
            "**Removing one** deletes its sign-in data and settings. Quit its Discord first, and log out in it first if you want the session ended.",
            "**Удаление** стирает данные входа и настройки профиля. Сначала закройте его Discord, а если хотите завершить сеанс, сначала выйдите в нём из аккаунта.",
            "**Silmek** oturum verisini ve ayarlarını siler. Önce onun Discord'unu kapat; oturumun sonlanmasını istiyorsan önce orada çıkış yap.",
          ],
          [
            "**Limits:** not in PhoeCord Portable. Windows is where it was made; on Linux and macOS it has not been tried.",
            "**Ограничения:** в PhoeCord Portable профилей нет. Сделано для Windows; на Linux и macOS не проверялось.",
            "**Sınırlar:** PhoeCord Portable'da yoktur. Windows için yapıldı; Linux ve macOS'ta denenmedi.",
          ],
        ] },
      ],
    },
    {
      id: "gate-only",
      title: "{gui-settings-gate-only}",
      blocks: [
        { p: [
          "Discord Phoenix opens with PhoeCord's access-screen bypass only: no themes, no settings page. PhoeCord does this by itself on a Discord build where it does not find what it needs, for example a very new Canary, so that Discord always opens. The next PhoeCord update usually brings the themes and settings page back.",
          "Discord Phoenix открывается только с обходом экрана доступа: без тем и страницы настроек. PhoeCord сам так делает на сборке Discord, где не находит нужного, например на совсем новой Canary, чтобы Discord всегда открывался. Темы и страницу настроек обычно возвращает следующее обновление PhoeCord.",
          "Discord Phoenix yalnızca PhoeCord'un erişim ekranını geçmesiyle açılır: tema ve ayar sayfası yoktur. PhoeCord bunu, gerekeni bulamadığı bir Discord sürümünde, örneğin çok yeni bir Canary'de, Discord her zaman açılsın diye kendiliğinden yapar. Temaları ve ayar sayfasını genellikle bir sonraki PhoeCord güncellemesi geri getirir.",
        ] },
        { ul: [
          [
            "The setting on the window's **{gui-tab-settings}** tab: **{gui-settings-gate-only-auto}** (default), **{gui-settings-gate-only-on}** or **{gui-settings-gate-only-off}**.",
            "Настройка на вкладке **{gui-tab-settings}** в окне: **{gui-settings-gate-only-auto}** (по умолчанию), **{gui-settings-gate-only-on}** или **{gui-settings-gate-only-off}**.",
            "Penceredeki **{gui-tab-settings}** sekmesindeki ayar: **{gui-settings-gate-only-auto}** (varsayılan), **{gui-settings-gate-only-on}** veya **{gui-settings-gate-only-off}**.",
          ],
          [
            "For one start: `--gate-only`.",
            "На один запуск: `--gate-only`.",
            "Tek bir başlatma için: `--gate-only`.",
          ],
        ] },
      ],
    },
    {
      id: "other-mods",
      title: ["Another mod beside PhoeCord", "Другой мод рядом с PhoeCord", "PhoeCord'un yanında başka bir mod"],
      blocks: [
        { p: [
          "On Phoenix for Windows another mod's DLL can load after PhoeCord's: `--also-inject <DLL>` for one start (it can be repeated), or `also_inject` under `[phoenix]` in `config.toml`. If the file is missing, Discord is not started. PhoeCord is not tested together with other mods.",
          "В Phoenix для Windows после PhoeCord может загрузиться DLL другого мода: `--also-inject <DLL>` на один запуск (можно повторять) или `also_inject` в `[phoenix]` файла `config.toml`. Если файла нет, Discord не запустится. Вместе с другими модами PhoeCord не проверяется.",
          "Windows'taki Phoenix'te başka bir modun DLL dosyası PhoeCord'unkinden sonra yüklenebilir: tek başlatma için `--also-inject <DLL>` (tekrarlanabilir) veya `config.toml` içinde `[phoenix]` altındaki `also_inject`. Dosya yoksa Discord başlatılmaz. PhoeCord diğer modlarla birlikte denenmez.",
        ] },
      ],
    },
  ],
};

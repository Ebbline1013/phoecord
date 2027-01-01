import { DC, DOCS, type TPage } from "./types.ts";

const HEAD: [string, string, string][] = [["What you see", "Что видно", "Ne görüyorsun"], ["What to do", "Что делать", "Ne yapmalı"]];

export const PAGE: TPage = {
  slug: "troubleshooting",
  group: "reference",
  title: ["When something is wrong", "Если что-то не так", "Bir şey ters gidince"],
  short: ["Troubleshooting", "Решение проблем", "Sorun giderme"],
  lead: [
    "What you see and what helps, in short. For Discord that does not start at all there is a guide.",
    "Что вы видите и что помогает, коротко. Если Discord не запускается совсем, для этого есть инструкция.",
    "Ne gördüğün ve neyin işe yaradığı, kısaca. Discord hiç açılmıyorsa bunun için bir rehber var.",
  ],
  description: [
    "Fixes for common PhoeCord problems: no connection, themes that do nothing, updates that were refused, and missing sounds.",
    "Решения частых проблем с PhoeCord: нет соединения, не работают темы, отклонённые обновления, пропавшие звуки.",
    "Sık PhoeCord sorunlarının çözümleri: bağlantı yok, çalışmayan temalar, reddedilen güncellemeler, gelmeyen sesler.",
  ],
  sections: [
    {
      id: "troubleshooting",
      title: ["First", "Сначала", "Önce"],
      blocks: [
        { ul: [
          ["Close Discord completely, also in the tray, and open it with PhoeCord's shortcut.", "Полностью закройте Discord, в том числе в трее, и откройте его ярлыком PhoeCord.", "Discord'u sistem tepsisi dahil tamamen kapat ve PhoeCord'un kısayoluyla aç."],
          ["Update PhoeCord: many problems are already fixed in the newest version.", "Обновите PhoeCord: многое уже исправлено в новой версии.", "PhoeCord'u güncelle: çoğu sorun en yeni sürümde zaten düzeltilmiştir."],
          ["Does Discord not start, crash or stay on \"Starting\"? [Discord does not start](/guides/discord-does-not-start).", "Discord не запускается, падает или висит на «Starting»? [Discord не запускается](/guides/discord-does-not-start).", "Discord açılmıyor, çöküyor veya \"Starting\" ekranında mı kalıyor? [Discord açılmıyor](/guides/discord-does-not-start)."],
          [`Still stuck? [Collect the logs](/guides/collect-logs) and ask in our [Discord](${DC}).`, `Не помогло? [Соберите логи](/guides/collect-logs) и спросите в нашем [Discord](${DC}).`, `Hâlâ olmuyor mu? [Günlükleri topla](/guides/collect-logs) ve [Discord](${DC}) sunucumuzda sor.`],
        ] },
        { p: ["In a terminal:", "В терминале:", "Terminalde:"] },
        { code: [
          "phoecord paths        # where the config and themes are\nphoecord check        # what PhoeCord finds in your Discord build",
          "phoecord paths        # где конфиг и темы\nphoecord check        # что PhoeCord находит в вашей сборке Discord",
          "phoecord paths        # yapılandırma ve temalar nerede\nphoecord check        # PhoeCord Discord sürümünde ne buluyor",
        ] },
      ],
    },
    {
      id: "connection",
      title: ["Connection", "Соединение", "Bağlantı"],
      blocks: [
        { table: { head: HEAD, rows: [
          [[
            "Discord shows \"connecting\" forever",
            "Discord вечно «подключается»",
            "Discord durmadan \"bağlanıyor\" gösteriyor",
          ], [
            "That is Discord's own connection, which PhoeCord does not touch. Check your internet, quit Discord fully and start it with `phoecord launch`",
            "Это собственное соединение Discord, которого PhoeCord не касается. Проверьте интернет, полностью закройте Discord и запускайте через `phoecord launch`",
            "Bu, PhoeCord'un dokunmadığı Discord'un kendi bağlantısı. İnternetini denetle, Discord'dan tamamen çık ve `phoecord launch` ile başlat",
          ]],
          [[
            "Works in the browser, not in the app",
            "В браузере работает, в приложении нет",
            "Tarayıcıda çalışıyor, uygulamada çalışmıyor",
          ], [
            "The app started without PhoeCord: quit it fully and use `phoecord launch`",
            "Приложение запущено без PhoeCord: закройте его полностью и используйте `phoecord launch`",
            "Uygulama PhoeCord olmadan başlamış: tamamen çık ve `phoecord launch` kullan",
          ]],
        ] } },
        { p: [
          "**Your own VPN or zapret.** PhoeCord never sits in your traffic, so there is nothing to set: your VPN handles Discord exactly as it would without PhoeCord.",
          "**Свой VPN или zapret.** PhoeCord никогда не встаёт в ваш трафик, поэтому настраивать нечего: VPN обрабатывает Discord ровно так же, как без PhoeCord.",
          "**Kendi VPN'in veya zapret.** PhoeCord trafiğine hiç girmez, bu yüzden ayarlayacak bir şey yok: VPN'in Discord'u PhoeCord olmasaydı nasıl işleyecekse öyle işler.",
        ] },
      ],
    },
    {
      id: "theme-problems",
      title: ["Themes", "Темы", "Temalar"],
      blocks: [
        { table: { head: HEAD, rows: [
          [[
            "A new Discord build opens without themes and the settings page",
            "Новая сборка Discord открывается без тем и страницы настроек",
            "Yeni bir Discord sürümü temalar ve ayar sayfası olmadan açılıyor",
          ], [
            "Expected when the build does not pass PhoeCord's check (a build newer than the supported Stable and Canary ones): it starts gate-only until PhoeCord is updated",
            "Так и задумано, когда сборка не проходит проверку PhoeCord (сборка новее поддерживаемых Stable и Canary): она запускается только с обходом, пока PhoeCord не обновится",
            "Sürüm PhoeCord'un kontrolünden geçmediyse (desteklenen Stable ve Canary sürümlerinden daha yeniyse) bu beklenen bir durum: PhoeCord güncellenene kadar gate-only başlar",
          ]],
          [[
            "Config change ignored",
            "Изменение конфига не применилось",
            "Yapılandırma değişikliği dikkate alınmıyor",
          ], [
            "`config not reloaded` in the log means a TOML error",
            "`config not reloaded` в логе значит ошибку в TOML",
            "Günlükteki `config not reloaded`, TOML hatası demektir",
          ]],
          [["A theme is on but nearly nothing changes", "Тема включена, но почти ничего не меняется", "Tema açık ama neredeyse hiçbir şey değişmiyor"], ["Discord's own colour theme covers it: choose Dark or Light in Discord's appearance settings", "Её закрывает цветная тема самого Discord: выберите в его настройках внешнего вида тёмную или светлую", "Discord'un kendi renk teması üstünü örtüyor: Discord'un görünüm ayarlarında Koyu veya Açık seç"]],
          [["A rule of yours hid too much", "Ваше правило спрятало лишнее", "Kendi kuralın fazlasını gizledi"], "`phoecord theme quick-css off`"],
          [["A built-in theme did not change after an update", "Встроенная тема не изменилась после обновления", "Yerleşik tema güncellemeden sonra değişmedi"], ["You edited its file, so it was kept. Delete it and press **{phoenix-themes-load-missing}**", "Вы правили её файл, поэтому он сохранён. Удалите его и нажмите **{phoenix-themes-load-missing}**", "Dosyasını düzenlediğin için korundu. Sil ve **{phoenix-themes-load-missing}** düğmesine bas"]],
        ] } },
      ],
    },
    {
      id: "discord-problems",
      title: ["Discord itself", "Сам Discord", "Discord'un kendisi"],
      blocks: [
        { table: { head: HEAD, rows: [
          [[
            "Phoenix shows \"This app isn't available for your account\"",
            "Phoenix показывает «This app isn't available for your account»",
            "Phoenix \"This app isn't available for your account\" diyor",
          ], [
            "Phoenix started without PhoeCord: start it from the PhoeCord window or the **Discord Phoenix (PhoeCord)** shortcut",
            "Phoenix запущен без PhoeCord: запустите его из окна PhoeCord или ярлыком **Discord Phoenix (PhoeCord)**",
            "Phoenix, PhoeCord olmadan başlamış: PhoeCord penceresinden veya **Discord Phoenix (PhoeCord)** kısayoluyla başlat",
          ]],
          [[
            "Discord opens on a \"No Access\" screen",
            "Discord открывается с экраном «No Access»",
            "Discord \"No Access\" ekranıyla açılıyor",
          ], [
            "Update PhoeCord, then start Discord with the **Discord Phoenix (PhoeCord)** shortcut. Still there: [collect the logs](/guides/collect-logs) and send them",
            "Обновите PhoeCord и запускайте Discord ярлыком **Discord Phoenix (PhoeCord)**. Если осталось, [соберите логи](/guides/collect-logs) и пришлите их",
            "PhoeCord'u güncelle, sonra Discord'u **Discord Phoenix (PhoeCord)** kısayoluyla başlat. Hâlâ çıkıyorsa [günlükleri topla](/guides/collect-logs) ve gönder",
          ]],
          [[
            "No notification and no sound for new messages (Windows)",
            "На новые сообщения нет уведомления и звука (Windows)",
            "Yeni mesajlarda bildirim ve ses yok (Windows)",
          ], [
            "Fixed in 1.4.4 for accounts Discord has not let into Phoenix: update PhoeCord and restart Discord. Still missing: send the `message_alerts:` line of `loader.log`",
            "Исправлено в 1.4.4 для аккаунтов, которым Discord не открыл Phoenix: обновите PhoeCord и перезапустите Discord. Если не помогло, пришлите строку `message_alerts:` из `loader.log`",
            "Discord'un Phoenix'e almadığı hesaplar için 1.4.4'te düzeltildi: PhoeCord'u güncelle ve Discord'u yeniden başlat. Hâlâ yoksa `loader.log` dosyasının `message_alerts:` satırını gönder",
          ]],
          [[
            "The desktop shortcut comes back",
            "Ярлык на рабочем столе возвращается",
            "Masaüstü kısayolu geri geliyor",
          ], [
            "Turn off **{gui-settings-desktop-shortcut-switch}** on the PhoeCord window's **{gui-tab-settings}** tab (Windows). Since 1.4.0 updates and Phoenix installs honour it; the Start menu shortcut stays",
            "Выключите **{gui-settings-desktop-shortcut-switch}** на вкладке **{gui-tab-settings}** в окне PhoeCord (Windows). С 1.4.0 обновления и установка Phoenix это учитывают; ярлык в меню «Пуск» остаётся",
            "PhoeCord penceresinin **{gui-tab-settings}** sekmesinde **{gui-settings-desktop-shortcut-switch}** seçeneğini kapat (Windows). 1.4.0'dan beri güncellemeler ve Phoenix kurulumları buna uyar; Başlat menüsündeki kısayol kalır",
          ]],
          [[
            "The app offers **Update to …**",
            "Приложение предлагает **Обновить до …**",
            "Uygulama **… sürümüne güncelle** öneriyor",
          ], [
            "A newer build of the release is out: press it, or just open Discord, which downloads it in the background",
            "Вышла сборка новее: нажмите или просто откройте Discord, он скачает её в фоне",
            "Bu sürüm kanalında daha yenisi çıkmış: düğmeye bas veya yalnızca Discord'u aç, onu arka planda indirir",
          ]],
          [[
            "Loader missing after a Discord update (Windows)",
            "Загрузчик пропал после обновления Discord (Windows)",
            "Discord güncellemesinden sonra yükleyici yok (Windows)",
          ], [
            "Discord moved to a new `app-x.y.z` folder. Start Discord with `phoecord launch`: it copies `version.dll` first. Quit Discord fully if the old DLL is locked",
            "Discord переехал в новую папку `app-x.y.z`. Запустите через `phoecord launch`: он сначала скопирует `version.dll`. Если старая DLL занята, полностью закройте Discord",
            "Discord yeni bir `app-x.y.z` klasörüne geçmiş. Discord'u `phoecord launch` ile başlat: önce `version.dll` dosyasını kopyalar. Eski DLL kilitliyse Discord'dan tamamen çık",
          ]],
          [[
            "\"belongs to another program\"",
            "«belongs to another program»",
            "Dosyanın başka bir programa ait olduğu yazıyor",
          ], [
            "Another tool put its own `version.dll` there. Remove or rename it, then `phoecord launch`. PhoeCord never overwrites a file it did not write",
            "Другая программа положила свой `version.dll`. Удалите или переименуйте его, затем `phoecord launch`. PhoeCord никогда не перезаписывает файл, который не писал сам",
            "Başka bir araç oraya kendi `version.dll` dosyasını koymuş. Onu kaldır veya yeniden adlandır, sonra `phoecord launch`. PhoeCord kendi yazmadığı bir dosyanın üzerine asla yazmaz",
          ]],
          [[
            "Phoenix: a click on a member-list row does nothing",
            "Phoenix: клик по участнику в списке ничего не делает",
            "Phoenix: üye listesindeki bir satıra tıklamak hiçbir şey yapmıyor",
          ], [
            "The client's own fault, it happens gate-only too: click the author of a message or open the DM",
            "Это ошибка самого клиента, так и при запуске только с обходом: кликните по автору сообщения или откройте ЛС",
            "İstemcinin kendi hatası, gate-only iken de oluyor: bir mesajın yazarına tıkla veya DM'yi aç",
          ]],
          [["Discord says the build has expired", "Discord пишет, что срок сборки истёк", "Discord sürümün süresinin dolduğunu söylüyor"], ["Update Discord Phoenix on the window's **{gui-tab-install}** tab: [Which Phoenix starts](/wiki/launch#phoenix-builds)", "Обновите Discord Phoenix на вкладке **{gui-tab-install}** в окне: [Какой Phoenix запускается](/wiki/launch#phoenix-builds)", "Discord Phoenix'i penceredeki **{gui-tab-install}** sekmesinden güncelle: [Hangi Phoenix başlar](/wiki/launch#phoenix-builds)"]],
        ] } },
      ],
    },
    {
      id: "install-problems",
      title: ["Installing and updating", "Установка и обновление", "Kurma ve güncelleme"],
      blocks: [
        { p: [
          `**Antivirus / SmartScreen.** Check the hash against \`SHA256SUMS\`. If it matches and Defender quarantines \`version.dll\`, it is a false positive: tell us the release and the detection name in [Discord](${DC}).`,
          `**Антивирус / SmartScreen.** Сверьте хэш с \`SHA256SUMS\`. Если он совпал, а Defender помещает \`version.dll\` в карантин, это ложное срабатывание: сообщите нам релиз и название детекта в [Discord](${DC}).`,
          `**Antivirüs / SmartScreen.** Dosyanın özetini (hash) \`SHA256SUMS\` ile karşılaştır. Aynıysa ve Defender \`version.dll\` dosyasını karantinaya alıyorsa bu yanlış bir alarmdır: sürümü ve algılanan adı [Discord](${DC}) üzerinden bize yaz.`,
        ] },
        { p: [
          "**Update refused.** Messages such as \"does not match its line in SHA256SUMS\" or \"does not verify with PhoeCord's key\" mean nothing was installed. Run `phoecord upgrade` again; if the signature message persists, report it privately at once.",
          "**Обновление отклонено.** Сообщения вроде «does not match its line in SHA256SUMS» или «does not verify with PhoeCord's key» означают, что ничего не установлено. Выполните `phoecord upgrade` ещё раз; если сообщение про подпись повторяется, сразу сообщите приватно.",
          "**Güncelleme reddedildi.** \"does not match its line in SHA256SUMS\" veya \"does not verify with PhoeCord's key\" gibi mesajlar hiçbir şeyin kurulmadığı anlamına gelir. `phoecord upgrade` komutunu yeniden çalıştır; imza mesajı devam ederse hemen özel olarak bildir.",
        ] },
        { table: { head: HEAD, rows: [
          [["An update is downloaded but not installed", "Обновление скачано, но не ставится", "Güncelleme indirildi ama kurulmuyor"], ["A Discord is still open. Close all of them and start Discord from PhoeCord's shortcut", "Какой-то Discord ещё открыт. Закройте все и запустите Discord ярлыком PhoeCord", "Bir Discord hâlâ açık. Hepsini kapat ve Discord'u PhoeCord'un kısayoluyla başlat"]],
          [["Linux: the update does not install", "Linux: обновление не ставится", "Linux: güncelleme kurulmuyor"], ["Open the PhoeCord window, it asks for your password", "Откройте окно PhoeCord, оно спросит пароль", "PhoeCord penceresini aç, parolanı sorar"]],
          [["Fedora: PhoeCord older than 1.6.12 does not update itself", "Fedora: PhoeCord старше 1.6.12 не обновляется сам", "Fedora: 1.6.12'den eski PhoeCord kendini güncellemiyor"], ["Install the newest `.rpm` by hand once: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`, then `sudo dnf install ./PhoeCord_<version>_x86_64.rpm`. The next updates work by themselves", "Один раз поставьте самый новый `.rpm` вручную: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`, затем `sudo dnf install ./PhoeCord_<версия>_x86_64.rpm`. Следующие обновления ставятся сами", "En yeni `.rpm` dosyasını bir kez elle kur: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`, sonra `sudo dnf install ./PhoeCord_<version>_x86_64.rpm`. Sonraki güncellemeler kendiliğinden kurulur"]],
          [["Mac: PhoeCord cannot put the new version in place", "Mac: PhoeCord не может положить новую версию на место", "Mac: PhoeCord yeni sürümü yerine koyamıyor"], ["Your account may not write to Applications: install the new `.dmg` by hand", "У вашего аккаунта нет прав на «Программы»: поставьте новый `.dmg` вручную", "Hesabının Uygulamalar klasörüne yazma izni yok: yeni `.dmg` dosyasını elle kur"]],
          [["Setup says a file cannot be written (Windows)", "Установщик пишет, что не может записать файл (Windows)", "Kurulum bir dosyanın yazılamadığını söylüyor (Windows)"], ["PhoeCord is still running: close Discord and PhoeCord, then run the setup again", "PhoeCord ещё работает: закройте Discord и PhoeCord и запустите установщик снова", "PhoeCord hâlâ çalışıyor: Discord'u ve PhoeCord'u kapat, sonra kurulumu yeniden çalıştır"]],
        ] } },
        { p: [
          `The full list, for developers and in English: [RUNBOOK.md](${DOCS}/RUNBOOK.md).`,
          `Полный список, для разработчиков и на английском: [RUNBOOK.md](${DOCS}/RUNBOOK.md).`,
          `Tam liste, geliştiriciler için ve İngilizce: [RUNBOOK.md](${DOCS}/RUNBOOK.md).`,
        ] },
      ],
    },
  ],
};

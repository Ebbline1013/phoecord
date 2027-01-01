import type { TPage } from "./types.ts";

export const PAGE: TPage = {
  slug: "updates",
  group: "use",
  title: ["Updates, backup and moving settings", "Обновления, резервная копия и перенос настроек", "Güncellemeler, yedekleme ve ayarları taşımak"],
  short: ["Updates and backup", "Обновления и копия", "Güncelleme ve yedek"],
  lead: [
    "How PhoeCord keeps itself new, how to save your setup, and how to bring a theme over from Vencord.",
    "Как PhoeCord обновляется, как сохранить свои настройки и как перенести тему из Vencord.",
    "PhoeCord kendini nasıl güncel tutar, kurulumunu nasıl kaydedersin ve Vencord'dan temayı nasıl getirirsin.",
  ],
  description: [
    "PhoeCord's automatic updates and how they are checked, backup and restore, and importing a theme from Vencord or BetterDiscord.",
    "Автоматические обновления PhoeCord и их проверка, резервная копия и восстановление и перенос темы из Vencord или BetterDiscord.",
    "PhoeCord'un otomatik güncellemeleri ve nasıl doğrulandıkları, yedekleme ve geri yükleme, Vencord veya BetterDiscord'dan tema aktarma.",
  ],
  sections: [
    {
      id: "auto-updates",
      title: ["Automatic updates", "Автоматические обновления", "Otomatik güncellemeler"],
      blocks: [
        { p: [
          "At most once an hour an installed PhoeCord asks GitHub for a newer release. It downloads the installer in the background, checks it, and installs it when no Discord is open: when you start Discord with the shortcut, when the PhoeCord window opens, or after you close Discord. Never while you use Discord. A note in Discord says when an update is ready, and another one after it links to what is new.",
          "Не чаще раза в час установленный PhoeCord спрашивает GitHub о новом релизе. Установщик скачивается в фоне, проверяется и ставится, когда Discord закрыт: при запуске Discord ярлыком, при открытии окна PhoeCord или после закрытия Discord. Пока вы пользуетесь Discord, никогда. Уведомление в Discord говорит, что обновление готово, а второе, уже после него, даёт ссылку на список изменений.",
          "Kurulu PhoeCord en çok saatte bir GitHub'a yeni sürüm olup olmadığını sorar. Kurulum dosyasını arka planda indirir, denetler ve hiçbir Discord açık değilken kurar: Discord'u kısayolla başlattığında, PhoeCord penceresi açıldığında veya Discord'u kapattıktan sonra. Sen Discord'u kullanırken asla. Güncelleme hazır olunca Discord'da bir not çıkar, güncellemeden sonraki ikinci not yeniliklere bağlantı verir.",
        ] },
        { ul: [
          [
            "**What it accepts:** only a published release, newer than yours, whose list of files is signed with PhoeCord's key and whose installer matches that list. Anything else is refused and nothing is installed.",
            "**Что принимается:** только опубликованный релиз новее вашего, у которого список файлов подписан ключом PhoeCord, а установщик совпадает с этим списком. Всё остальное отклоняется, и ничего не ставится.",
            "**Neyi kabul eder:** yalnızca seninkinden yeni, yayımlanmış, dosya listesi PhoeCord'un anahtarıyla imzalı ve kurulum dosyası bu listeyle eşleşen bir sürüm. Gerisi reddedilir ve hiçbir şey kurulmaz.",
          ],
          [
            "**On Linux** the PhoeCord window asks for your password, so open the window to install.",
            "**На Linux** пароль спрашивает окно PhoeCord, поэтому для установки откройте его.",
            "**Linux'ta** parolanı PhoeCord penceresi sorar, kurmak için pencereyi aç.",
          ],
          [
            "**Switch it off:** **{gui-settings-update-switch}** in the window or on PhoeCord's page, or `[update] auto = false` in `config.toml`. `phoecord upgrade` still checks when you ask.",
            "**Выключить:** **{gui-settings-update-switch}** в окне или на странице PhoeCord либо `[update] auto = false` в `config.toml`. Команда `phoecord upgrade` проверит, когда вы попросите.",
            "**Kapatmak:** pencerede veya PhoeCord sayfasında **{gui-settings-update-switch}** ya da `config.toml` içinde `[update] auto = false`. `phoecord upgrade` istediğinde yine denetler.",
          ],
          [
            "**Not updated by itself:** the command-line archives and copies built from source.",
            "**Сами не обновляются:** архивы с консольной программой и сборки из исходников.",
            "**Kendiliğinden güncellenmeyenler:** komut satırı arşivleri ve kaynak koddan derlenen kopyalar.",
          ],
          [
            "**Discord's own builds** are another thing: [Which Phoenix starts](/wiki/launch#phoenix-builds).",
            "**Сборки самого Discord** это другое: [Какой Phoenix запускается](/wiki/launch#phoenix-builds).",
            "**Discord'un kendi sürümleri** ayrı bir konudur: [Hangi Phoenix başlar](/wiki/launch#phoenix-builds).",
          ],
        ] },
        { p: ["By hand, step by step: [Updating PhoeCord](/guides/update-phoecord).", "Вручную, по шагам: [Обновление PhoeCord](/guides/update-phoecord).", "Elle, adım adım: [PhoeCord'u güncellemek](/guides/update-phoecord)."] },
      ],
    },
    {
      id: "backup",
      title: "{phoenix-backup-title}",
      blocks: [
        { p: [
          "The **{phoenix-sidebar-backup}** page in Discord's settings writes one file, `phoecord-backup.toml`, and reads it back. Before anything changes you see what will.",
          "Страница **{phoenix-sidebar-backup}** в настройках Discord записывает один файл, `phoecord-backup.toml`, и читает его обратно. Прежде чем что-то поменяется, вы видите, что именно.",
          "Discord ayarlarındaki **{phoenix-sidebar-backup}** sayfası tek bir dosya, `phoecord-backup.toml` yazar ve geri okur. Bir şey değişmeden önce nelerin değişeceğini görürsün.",
        ] },
        { ul: [
          ["**In it:** your settings, the active theme and PhoeCord's language.", "**Внутри:** ваши настройки, действующая тема и язык PhoeCord.", "**İçinde:** ayarların, etkin tema ve PhoeCord'un dili."],
          ["**Never in it:** tokens, the fingerprint lock and `also_inject`. Also not: your other themes, Quick CSS and icon packs.", "**Чего там нет никогда:** токенов, замка по отпечатку и `also_inject`. Нет и других ваших тем, быстрого CSS и наборов иконок.", "**İçinde asla olmayanlar:** token'lar, parmak izi kilidi ve `also_inject`. Diğer temaların, hızlı CSS ve simge paketleri de yoktur."],
          ["**On import** a setting that the file does not mention goes back to its default.", "**При импорте** настройка, о которой в файле ничего нет, возвращается к значению по умолчанию.", "**İçe aktarırken** dosyada geçmeyen bir ayar varsayılanına döner."],
        ] },
        { p: ["To move everything to another computer: [Moving your settings](/guides/move-settings).", "Перенести всё на другой компьютер: [Перенос настроек](/guides/move-settings).", "Her şeyi başka bir bilgisayara taşımak: [Ayarlarını taşımak](/guides/move-settings)."] },
      ],
    },
    {
      id: "vencord-migration",
      title: ["Coming from Vencord", "Переход с Vencord", "Vencord'dan geçiş"],
      blocks: [
        { ul: [
          [
            "**Themes:** a CSS theme keeps its colours and its rules on Discord's main parts: [A theme from a link](/wiki/themes#from-link).",
            "**Темы:** от темы CSS остаются цвета и правила для основных частей Discord: [Тема по ссылке](/wiki/themes#from-link).",
            "**Temalar:** bir CSS temasından renkleri ve Discord'un ana bölümlerine ait kuralları kalır: [Bağlantıdan tema](/wiki/themes#from-link).",
          ],
        ] },
        { p: [
          "Step by step: [Vencord on Discord Phoenix](/guides/vencord-for-discord-phoenix) and [BetterDiscord on Discord Phoenix](/guides/betterdiscord-on-discord-phoenix).",
          "По шагам: [Vencord в Discord Phoenix](/guides/vencord-for-discord-phoenix) и [BetterDiscord в Discord Phoenix](/guides/betterdiscord-on-discord-phoenix).",
          "Adım adım: [Discord Phoenix'te Vencord](/guides/vencord-for-discord-phoenix) ve [Discord Phoenix'te BetterDiscord](/guides/betterdiscord-on-discord-phoenix).",
        ] },
      ],
    },
  ],
};

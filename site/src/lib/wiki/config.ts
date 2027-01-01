import type { TPage } from "./types.ts";

const HEAD: [string, string, string][] = [["Key", "Ключ", "Anahtar"], ["Default", "По умолчанию", "Varsayılan"], ["What it does", "Что делает", "Ne yapar"]];
const EMPTY: [string, string, string] = ["not set", "не задан", "ayarlı değil"];

export const PAGE: TPage = {
  slug: "config",
  group: "reference",
  title: ["The settings file, config.toml", "Файл настроек config.toml", "Ayar dosyası config.toml"],
  short: "config.toml",
  lead: [
    "Every key of config.toml with its default. You rarely need it: nearly all of this has a switch in the window or in Discord.",
    "Все ключи config.toml со значениями по умолчанию. Он нужен редко: почти для всего есть переключатель в окне или в Discord.",
    "config.toml dosyasının bütün anahtarları ve varsayılanları. Nadiren gerekir: neredeyse hepsinin pencerede veya Discord'da bir anahtarı vardır.",
  ],
  description: [
    "Every key of PhoeCord's config.toml with defaults: language, Phoenix, updates, themes, background and environment variables.",
    "Все ключи config.toml в PhoeCord и значения по умолчанию: язык, Phoenix, обновления, темы, фон и переменные среды.",
    "PhoeCord config.toml dosyasının bütün anahtarları ve varsayılanları: dil, Phoenix, güncellemeler, temalar, arka plan ve ortam değişkenleri.",
  ],
  sections: [
    {
      id: "config",
      title: ["Where it is and how it is read", "Где он лежит и как читается", "Nerede ve nasıl okunur"],
      blocks: [
        { table: {
          head: [["System", "Система", "Sistem"], ["File", "Файл", "Dosya"]],
          rows: [["Windows", "`%APPDATA%\\phoecord\\config.toml`"], ["Linux", "`~/.config/phoecord/config.toml`"], ["macOS", "`~/Library/Application Support/phoecord/config.toml`"]],
        } },
        { p: [
          "`phoecord paths` prints the exact place, and **{phoenix-pc-open-folder}** in Discord opens it. Changes are read when you save the file. Old `[plugins.*]` sections from earlier versions are removed when the file is next written. If the file has a mistake, the old settings stay and the log says `config not reloaded`. Keys PhoeCord does not know are left as they are. The file is written back by PhoeCord, so your own comments may be lost.",
          "`phoecord paths` печатает точное место, а **{phoenix-pc-open-folder}** в Discord открывает папку. Изменения читаются, когда вы сохраняете файл. Старые разделы `[plugins.*]` от прежних версий удаляются при следующей записи файла. Если в файле ошибка, остаются прежние настройки, а в логе появляется `config not reloaded`. Незнакомые ключи PhoeCord не трогает. Файл перезаписывает и сам PhoeCord, поэтому ваши комментарии могут пропасть.",
          "`phoecord paths` tam yerini yazar, Discord'daki **{phoenix-pc-open-folder}** klasörü açar. Değişiklikler dosyayı kaydedince okunur. Eski sürümlerden kalan `[plugins.*]` bölümleri dosya bir sonraki yazılışta silinir. Dosyada hata varsa eski ayarlar kalır ve günlükte `config not reloaded` yazar. PhoeCord bilmediği anahtarlara dokunmaz. Dosyayı PhoeCord da yazar, bu yüzden kendi yorumların kaybolabilir.",
        ] },
      ],
    },
    {
      id: "config-general",
      title: ["At the top of the file", "В начале файла", "Dosyanın başında"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`language`", EMPTY, ["`en`, `ru`, `pl`, `es`, `tr`, `id`, `ar` or `ja`; not set means the system's language", "`en`, `ru`, `pl`, `es`, `tr`, `id`, `ar` или `ja`; если не задан, язык системы", "`en`, `ru`, `pl`, `es`, `tr`, `id`, `ar` veya `ja`; ayarlı değilse sistemin dili"]],
          ["`font`", EMPTY, ["The installer window's font; not set means automatic (SF Pro when the system has it, else Fluxer Sans), with a system Japanese font behind it for Japanese", "Шрифт окна установщика; если не задан, автоматический (SF Pro, если есть в системе, иначе Fluxer Sans), а для японского за ним системный японский шрифт", "Kurulum penceresinin yazı tipi; ayarlı değilse otomatik (sistemde varsa SF Pro, yoksa Fluxer Sans), Japonca için arkasında sistemin Japonca yazı tipi"]],
          ["`clients`", "`[]`", ["Folders of Discords installed in unusual places; the window's **{gui-choose-folder}** writes it", "Папки Discord, установленных в необычных местах; их записывает кнопка **{gui-choose-folder}** в окне", "Alışılmadık yerlere kurulmuş Discord'ların klasörleri; penceredeki **{gui-choose-folder}** yazar"]],
        ] } },
      ],
    },
    {
      id: "config-phoenix",
      title: "[phoenix]",
      blocks: [
        { table: { head: HEAD, rows: [
          ["`release`", "`\"stable\"`", ["Which Phoenix to start and update: `stable` or `canary`", "Какой Phoenix запускать и обновлять: `stable` или `canary`", "Hangi Phoenix başlatılıp güncellensin: `stable` veya `canary`"]],
          ["`build`", EMPTY, ["Stay on one build: `latest`, `installed` or a version such as `2.0.102170`", "Держаться одной сборки: `latest`, `installed` или версия, например `2.0.102170`", "Tek bir sürümde kal: `latest`, `installed` veya `2.0.102170` gibi bir sürüm"]],
          ["`gate_only`", "`\"auto\"`", ["`auto`, `on` or `off`: start without themes and the settings page on a build PhoeCord does not know", "`auto`, `on` или `off`: запуск без тем и страницы настроек на незнакомой сборке", "`auto`, `on` veya `off`: PhoeCord'un bilmediği sürümde temalar ve ayar sayfası olmadan başlat"]],
          ["`access_gate`", "`true`", ["Opens past Discord's access screen", "Проходит мимо экрана доступа Discord", "Discord'un erişim ekranını geçer"]],
          ["`also_inject`", "`[]`", ["DLLs of other mods to load after PhoeCord's (Windows), each pinned by SHA-256 in `also_inject_hashes`; a changed file is refused", "DLL других модов, которые загрузятся после PhoeCord (Windows); каждая закреплена по SHA-256 в `also_inject_hashes`, изменённый файл отклоняется", "PhoeCord'unkinden sonra yüklenecek başka modların DLL dosyaları (Windows); her biri `also_inject_hashes` içinde SHA-256 ile sabitlenir, değişen dosya reddedilir"]],
          ["`no_expiry`", "`false`", ["Keeps using a build Discord has let expire", "Продолжает работать со сборкой, срок которой истёк", "Discord'un süresini doldurduğu sürümü kullanmaya devam eder"]],
          ["`no_tray`", "`false`", ["Starts Discord Phoenix without its own tray icon (`--no-tray`); a closed window then goes to the taskbar", "Запускает Discord Phoenix без собственного значка в трее (`--no-tray`); закрытое окно тогда уходит на панель задач", "Discord Phoenix'i kendi tepsi simgesi olmadan başlatır (`--no-tray`); kapatılan pencere o zaman görev çubuğuna gider"]],
          ["`fingerprint_lock`", "`false`", ["Asks for Windows Hello or Touch ID before Discord opens through PhoeCord (a PIN or the password works too); cannot be turned on where no verification is available, Linux included for now. Editing this line by hand turns it off", "Спрашивает Windows Hello или Touch ID перед открытием Discord через PhoeCord (PIN или пароль тоже подходят); нельзя включить там, где проверка недоступна, пока включая Linux. Ручная правка этой строки его выключает", "Discord, PhoeCord üzerinden açılmadan önce Windows Hello veya Touch ID ister (PIN veya parola da olur); doğrulamanın olmadığı yerde, şimdilik Linux dahil, açılamaz. Bu satırı elle düzenlemek onu kapatır"]],
          ["`share_data`", "`false`", ["Lets builds kept beside the installed one use its data folder", "Разрешает сборкам, которые лежат рядом с установленной, пользоваться её папкой данных", "Kurulu olanın yanında duran sürümlerin onun veri klasörünü kullanmasına izin verir"]],
        ] } },
        { p: ["What these do in practice: [Starting Discord](/wiki/launch).", "Что это значит на деле: [Запуск Discord](/wiki/launch).", "Bunlar pratikte ne yapar: [Discord'u başlatmak](/wiki/launch)."] },
      ],
    },
    {
      id: "config-looks",
      title: ["Updates, looks and background", "Обновления, внешний вид и фон", "Güncellemeler, görünüm ve arka plan"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`[update] auto`", "`true`", ["Installs new PhoeCord versions by itself", "Сам ставит новые версии PhoeCord", "Yeni PhoeCord sürümlerini kendiliğinden kurar"]],
          ["`[looks] quick_css`", "`true`", ["Uses the rules in `quick.css`", "Использует правила из `quick.css`", "`quick.css` içindeki kuralları kullanır"]],
          ["`[looks] icon_pack`", EMPTY, ["The id of the icon pack in use", "id включённого набора иконок", "Kullanılan simge paketinin id'si"]],
          ["`[theme_schedule] mode`", "`\"off\"`", ["`off`, `time` or `system` (Windows)", "`off`, `time` или `system` (Windows)", "`off`, `time` veya `system` (Windows)"]],
          ["`[theme_schedule] day`, `night`", "`\"light\"`, `\"default\"`", ["The two themes", "Две темы", "İki tema"]],
          ["`[theme_schedule] day_from`", "`\"07:00\"`", ["When the day theme starts", "Когда включается дневная тема", "Gündüz temasının başladığı saat"]],
          ["`[theme_schedule] night_from`", "`\"20:00\"`", ["When the night theme starts", "Когда включается ночная тема", "Gece temasının başladığı saat"]],
          ["`[background_effect] effect`", "`\"theme\"`", ["`theme`, `none`, `gradient`, `waves`, `stars` or `aurora` (Windows)", "`theme`, `none`, `gradient`, `waves`, `stars` или `aurora` (Windows)", "`theme`, `none`, `gradient`, `waves`, `stars` veya `aurora` (Windows)"]],
          ["`[background_effect] fps`", "`30`", ["The most frames a second, 10 to 60", "Предел кадров в секунду, от 10 до 60", "Saniyedeki en çok kare, 10 ile 60 arası"]],
          ["`[background_effect] panels`", "`65`", ["How solid Discord's panels are over it, in percent", "Насколько плотные панели Discord поверх него, в процентах", "Üstündeki Discord panellerinin doluluğu, yüzde olarak"]],
          ["`[background_effect] pause_unfocused`", "`true`", ["Stands still while you use another program", "Замирает, пока вы в другой программе", "Başka bir program kullanırken durur"]],
        ] } },
      ],
    },
    {
      id: "environment",
      title: ["Environment variables", "Переменные среды", "Ortam değişkenleri"],
      blocks: [
        { table: { head: [["Variable", "Переменная", "Değişken"], ["What it does", "Что делает", "Ne yapar"]], rows: [
          ["`PHOECORD_CONFIG`", ["Another settings file", "Другой файл настроек", "Başka bir ayar dosyası"]],
          ["`PHOECORD_DATA`", ["Another data folder", "Другая папка данных", "Başka bir veri klasörü"]],
          ["`PHOECORD_LOG`", ["How much is logged, for example `phoecord=debug`", "Насколько подробный лог, например `phoecord=debug`", "Günlüğün ayrıntısı, örneğin `phoecord=debug`"]],
          ["`PHOECORD_SKIP`", ["Leaves parts of PhoeCord out of one start, to find which one causes a problem: [the list](https://github.com/Ebbline1013/phoecord/blob/main/docs/RUNBOOK.md#2-is-it-a-phoecord-hook-phoecord_skip)", "Отключает части PhoeCord на один запуск, чтобы найти виновную: [список](https://github.com/Ebbline1013/phoecord/blob/main/docs/RUNBOOK.md#2-is-it-a-phoecord-hook-phoecord_skip)", "Soruna hangisinin yol açtığını bulmak için bir başlatmada PhoeCord'un bölümlerini dışarıda bırakır: [liste](https://github.com/Ebbline1013/phoecord/blob/main/docs/RUNBOOK.md#2-is-it-a-phoecord-hook-phoecord_skip)"]],
        ] } },
      ],
    },
  ],
};

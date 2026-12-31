import type { TPage } from "./types.ts";

const DATA: [string, string, string] = ["data folder", "папка данных", "veri klasörü"];
const CONF: [string, string, string] = ["settings folder", "папка настроек", "ayar klasörü"];
const LOCAL: [string, string, string] = ["`%LOCALAPPDATA%\\PhoeCord` on Windows, else the data folder", "`%LOCALAPPDATA%\\PhoeCord` на Windows, иначе папка данных", "Windows'ta `%LOCALAPPDATA%\\PhoeCord`, yoksa veri klasörü"];
const HEAD: [string, string, string][] = [["File", "Файл", "Dosya"], ["Where", "Где", "Nerede"], ["What it is", "Что это", "Nedir"]];

export const PAGE: TPage = {
  slug: "files",
  group: "reference",
  title: ["Files and logs", "Файлы и логи", "Dosyalar ve günlükler"],
  lead: [
    "Where PhoeCord keeps its settings, themes and logs on each system, and how to read a log.",
    "Где PhoeCord хранит настройки, темы и логи на каждой системе и как читать лог.",
    "PhoeCord'un ayarlarını, temalarını ve günlüklerini her sistemde nerede tuttuğu ve bir günlüğün nasıl okunduğu.",
  ],
  description: [
    "PhoeCord's folders on Windows, Linux and macOS, every file it creates, which log is which, and what the common lines in the logs mean.",
    "Папки PhoeCord на Windows, Linux и macOS, все файлы, которые он создаёт, какой лог за что отвечает и что значат частые строки.",
    "PhoeCord'un Windows, Linux ve macOS'taki klasörleri, oluşturduğu dosyalar, hangi günlüğün ne olduğu ve sık görülen satırların anlamı.",
  ],
  sections: [
    {
      id: "folders",
      title: ["The folders", "Папки", "Klasörler"],
      blocks: [
        { table: {
          head: ["", "Windows", "Linux", "macOS"],
          rows: [
            [["Settings folder", "Папка настроек", "Ayar klasörü"], "`%APPDATA%\\phoecord`", "`~/.config/phoecord`", "`~/Library/Application Support/phoecord`"],
            [["Data folder", "Папка данных", "Veri klasörü"], "`%APPDATA%\\phoecord`", "`~/.local/share/phoecord`", "`~/Library/Application Support/phoecord`"],
            [["The program and its loader", "Программа и её загрузчик", "Program ve yükleyicisi"], "`%LOCALAPPDATA%\\PhoeCord`", ["the system's program folders", "системные папки программ", "sistemin program klasörleri"], "`/Applications/PhoeCord.app`"],
          ],
        } },
        { p: [
          "Only on Linux are settings and data in two places. `phoecord paths` prints the folders of your computer; the window's **{gui-tab-settings}** tab opens them. PhoeCord Portable keeps all of it in its own folder.",
          "Настройки и данные лежат в разных местах только на Linux. `phoecord paths` печатает папки вашего компьютера, а вкладка **{gui-tab-settings}** в окне их открывает. PhoeCord Portable держит всё в своей папке.",
          "Ayarlar ve veriler yalnızca Linux'ta iki ayrı yerdedir. `phoecord paths` bilgisayarındaki klasörleri yazar, penceredeki **{gui-tab-settings}** sekmesi onları açar. PhoeCord Portable hepsini kendi klasöründe tutar.",
        ] },
      ],
    },
    {
      id: "data",
      title: ["What PhoeCord creates", "Что создаёт PhoeCord", "PhoeCord'un oluşturdukları"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`config.toml`", CONF, ["Your settings: [config.toml](/wiki/config)", "Ваши настройки: [config.toml](/wiki/config)", "Ayarların: [config.toml](/wiki/config)"]],
          ["`theme.toml`", CONF, ["The theme in use", "Действующая тема", "Kullanılan tema"]],
          ["`quick.css`", CONF, ["Your own rules over the theme", "Ваши правила поверх темы", "Temanın üstündeki kendi kuralların"]],
          ["`themes/`", DATA, ["The list of themes; `.links.json` in it remembers where a theme from a link came from", "Список тем; `.links.json` внутри помнит, откуда взята тема по ссылке", "Tema listesi; içindeki `.links.json` bağlantıdan gelen temanın nereden geldiğini hatırlar"]],
          ["`icon-packs/`", DATA, ["Installed icon packs", "Установленные наборы иконок", "Kurulu simge paketleri"]],
          ["`install.log`", DATA, ["Every step the setup made, so that uninstalling can undo it", "Каждый шаг установки, чтобы удаление могло его отменить", "Kaldırırken geri alınabilsin diye kurulumun her adımı"]],
          ["`updates/`", DATA, ["The state of PhoeCord's updates and a downloaded installer", "Состояние обновлений PhoeCord и скачанный установщик", "PhoeCord güncellemelerinin durumu ve indirilmiş kurulum dosyası"]],
          ["`profiles/<name>/`", DATA, ["A [profile](/wiki/launch#profiles): its settings, themes and its Discord's data, the sign-in included", "[Профиль](/ru/wiki/launch#profiles): его настройки, темы и данные его Discord, включая вход", "Bir [profil](/tr/wiki/launch#profiles): ayarları, temaları ve Discord verisi, oturum dahil"]],
          ["`phoenix-check.json`", DATA, ["What PhoeCord found out about your Phoenix build. Delete it to check again", "Что PhoeCord узнал о вашей сборке Phoenix. Удалите, чтобы проверить заново", "PhoeCord'un Phoenix sürümün hakkında öğrendikleri. Yeniden denetlemek için sil"]],
          ["`element-ids.json`", DATA, ["Names of Discord's parts, only after `phoecord theme elements on`", "Названия частей Discord, только после `phoecord theme elements on`", "Discord bölümlerinin adları, yalnızca `phoecord theme elements on` sonrasında"]],
          ["`locators.json`", LOCAL, ["Where things are inside your Discord build, found once per build", "Где что находится в вашей сборке Discord, ищется один раз на сборку", "Discord sürümünün içinde neyin nerede olduğu, sürüm başına bir kez bulunur"]],
        ] } },
        { p: [
          "Uninstalling removes what PhoeCord made, including old plugin data and certificates from earlier versions, and keeps `config.toml` and themes: [Uninstalling](/guides/uninstall-phoecord).",
          "Удаление убирает то, что создал PhoeCord, включая старые данные плагинов и сертификаты прежних версий, и оставляет `config.toml` и темы: [Удаление](/guides/uninstall-phoecord).",
          "Kaldırma, eski eklenti verileri ve eski sürümlerin sertifikaları dahil PhoeCord'un oluşturduklarını siler; `config.toml` ve temalar kalır: [Kaldırma](/guides/uninstall-phoecord).",
        ] },
      ],
    },
    {
      id: "logs",
      title: ["The logs", "Логи", "Günlükler"],
      blocks: [
        { table: { head: HEAD, rows: [
          ["`phoecord.log`", DATA, ["What the PhoeCord window and the command line did", "Что делали окно PhoeCord и командная строка", "PhoeCord penceresinin ve komut satırının yaptıkları"]],
          ["`loader.log`", LOCAL, ["What the part inside Discord Phoenix did: pages and themes on screen", "Что делала часть внутри Discord Phoenix: страницы и темы на экране", "Discord Phoenix'in içindeki bölümün yaptıkları: sayfalar ve ekrandaki temalar"]],
          ["`launch.log`", DATA, ["The last start of Discord from the PhoeCord window", "Последний запуск Discord из окна PhoeCord", "Discord'un PhoeCord penceresinden son başlatılışı"]],
          ["`phoenix-update.log`", DATA, ["Downloads of Discord Phoenix builds", "Загрузки сборок Discord Phoenix", "Discord Phoenix sürümlerinin indirilmesi"]],
        ] } },
        { p: [
          "**{gui-logs-collect}** in the window puts them in one zip and hides tokens, cookies, e-mails and IDs: [Collecting logs](/guides/collect-logs). Common lines:",
          "**{gui-logs-collect}** в окне складывает их в один zip и скрывает токены, cookie, почту и ID: [Как собрать логи](/guides/collect-logs). Частые строки:",
          "Penceredeki **{gui-logs-collect}** bunları tek bir zip'e koyar ve token'ları, çerezleri, e-postaları ve kimlikleri gizler: [Günlükleri toplamak](/guides/collect-logs). Sık görülen satırlar:",
        ] },
        { table: { head: [["Line", "Строка", "Satır"], ["What it means", "Что значит", "Anlamı"]], rows: [
          ["`config not reloaded`", ["A mistake in `config.toml`, the old settings are used", "Ошибка в `config.toml`, работают прежние настройки", "`config.toml` dosyasında hata var, eski ayarlar kullanılıyor"]],
        ] } },
      ],
    },
  ],
};

# KeywordNotify: 通知と `/phoecord keywords`。
keyword_notify-plugin-title = KeywordNotify
keyword_notify-invalid = { $count }件のキーワードが有効な正規表現ではないため、スキップされます。
keyword_notify-title = { $place } の「{ $text }」
keyword_notify-header = **最近のキーワード一致**
keyword_notify-line = { $place } の「{ $text }」、{ $author }: { $link }
keyword_notify-none = キーワードの一致はまだありません。

# 設定タブのラベル（2.4.2）
setting-keyword-notify-keywords = キーワード（1件ずつ入力。正規表現は /regex/flags 形式）
setting-keyword-notify-whole-words = 単語全体に一致する場合のみ
setting-keyword-notify-scope = 監視するサーバー
setting-keyword-notify-scope-option-picked = 選択したサーバー
setting-keyword-notify-scope-option-all = すべてのサーバー
setting-keyword-notify-servers = 選択したサーバー（ID）

# `/phoecord keyword`（Android、5.4.2）
keyword_notify-server = サーバー { $id }
keyword_notify-words = キーワード: { $words }
keyword_notify-no-words = キーワードはまだありません。`/phoecord keyword action:add word:phoecord` を使ってください。
keyword_notify-missing = `{ $word }` はリストにありません。
keyword_notify-bad = `{ $word }` はキーワードにできません。#で始まるか、有効な正規表現ではありません。
keyword_notify-usage = `word` と一緒に `action:add` または `action:remove` を使うか、`action:list`、あるいは参加中のサーバーに対して `action:watch` と `action:unwatch` を使ってください。
keyword_notify-not-saved = リストを保存できませんでした: { $error }
keyword_notify-no-server = DMではなく、サーバーで使ってください。
keyword_notify-watch-all = すべてのサーバーを監視しています。
keyword_notify-watch-some = 監視中のサーバー: { $count }
keyword_notify-watch-none = 監視中のサーバーはまだありません。サーバーで `/phoecord keyword action:watch` を使うか、KeywordNotifyの設定で「すべてのサーバー」を選んでください。

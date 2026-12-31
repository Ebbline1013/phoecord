# Translate：`/phoecord translate` と `/phoecord autotranslate` の応答です。
translate-result = { $text }
    -# { $language } から翻訳
translate-auto-on = 自動翻訳は**オン**です：メッセージは送信前に翻訳されます。
translate-auto-off = 自動翻訳は**オフ**です。
translate-auto-failed-title = メッセージは翻訳されませんでした
translate-bad-language = 不明な言語 `{ $language }` です。`de` のようなコードか、`German` のような名前を使ってください。
translate-bad-message = メッセージIDまたはリンクではないか、探すチャンネルがありません。
translate-no-text = そのメッセージには翻訳するテキストがありません。
translate-busy = そのメッセージはすでに翻訳中です。
translate-need-text = `text` か `message` を指定してください。
translate-failed = 翻訳できませんでした：{ $error }
menu-auto-translate = 自分のメッセージを自動翻訳する
menu-translate = メッセージを翻訳
menu-dismiss-translation = 翻訳を隠す
menu-show-translation-inline = メッセージ内に翻訳を表示
window-channel = このチャンネルの翻訳先
window-guild = このサーバーの翻訳先
window-scope-hint = メッセージの翻訳には、チャンネル、次にサーバー、次に全体の設定が使われます。上書きをリセットするには - を入力してください。

# 設定タブのラベル（2.4.2）
setting-sent-input = 自分のメッセージの言語
setting-sent-output = 自分のメッセージの翻訳先
setting-received-input = 受信したメッセージの言語
setting-received-output = 受信したメッセージの翻訳先

# ウィンドウ（2.4.10）
menu-translate-window = 翻訳設定
window-title = 翻訳
window-auto-on = 自動翻訳はオンです：メッセージは送信前に翻訳されます。
window-auto-off = 自動翻訳はオフです。
window-hint = コードまたは英語名を入力してください。翻訳元には auto、翻訳先には interface、既定値にはハイフンを使ってください。プラグイン設定にも同じ言語が表示されます。空欄のままにすると現在の値が維持されます。
language-interface = Discordの表示言語
window-save = 保存
window-close = 閉じる
window-not-here = 翻訳ウィンドウにはPhoenix内のPhoeCordが必要です。代わりに設定タブか /phoecord translate を使ってください。
setting-replace-text = 対応している場合、他の人のメッセージに翻訳を表示する
setting-quick-translate = ホバー時に翻訳ボタンを表示する
setting-show-button = チャットバーにボタンを表示する

# 入力欄のボタン（Vencordのチャットバーボタン）
chat-bar-translate = 翻訳

# ウィンドウの言語ドロップダウン
window-received-input = 受信メッセージの翻訳元の言語
window-received-output = 受信メッセージの翻訳先の言語
window-sent-input = 送信メッセージの翻訳元の言語
window-sent-output = 送信メッセージの翻訳先の言語

# チャットの新しいメッセージを翻訳する（#1582）
menu-translate-new-on = ここで新しいメッセージを翻訳する（すべてGoogleに送信されます）
menu-translate-new-off = ここでの新しいメッセージの翻訳を停止する
new-chat-confirm-title = ここで新しいメッセージを翻訳しますか？
new-chat-confirm-body = このチャットの新しいメッセージのテキストは、1件ごとに確認することなく、翻訳のためにGoogleへ送信されます。
new-chat-confirm-yes = 翻訳する
new-chat-confirm-no = キャンセル
window-new-chats = これらのチャットで新しいメッセージを翻訳しています（テキストはGoogleへ送信されます）。クリックするとオフになります。
translate-new-failed-title = 新しいメッセージは翻訳されませんでした
translate-new-failed = Googleが応答しませんでした（{ $error }）。PhoeCordが後でもう一度試します。

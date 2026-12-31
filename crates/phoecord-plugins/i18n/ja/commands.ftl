# /phoecordコマンド。`/phoecord <name>` サブコマンドの本文の中で組み立てられる文はこの
# プラグインとして実行されるため、他のプラグインのそうした文は、プラグインIDをキーの接頭辞としてここに置かれます。
plugins-header = PhoeCordプラグイン
plugin-off = `{ $id }` プラグインはオフです。`/phoecord toggle { $id }` でオンにしてください。
unknown-command = 不明なコマンド `{ $name }` です。
toggle-unknown = `{ $id }` という名前のプラグインはありません。`/phoecord plugins` を試してください。
toggle-self = `{ $id }` はここで自分自身をオフにできません。`phoecord disable { $id }` を使ってください。
toggle-on = `{ $id }` をオンにしました。
toggle-off = `{ $id }` をオフにしました。
toggle-reconnect = Discordが再接続したときに反映されます（Ctrl+R）。
toggle-failed = `{ $id }` を切り替えられませんでした：{ $error }
owned-no-reply = `/phoecord { $name }` コマンドが実行されませんでした。プラグインはオンになっていますか？`/phoecord toggle { $id }` でオンにしてください。
# fake_deafen
fake_deafen-on = Fake Deafenは**オン**です。他の人には、あなたがミュートとスピーカーミュートの状態に見えます。
fake_deafen-off = Fake Deafenは**オフ**です。
fake_deafen-unknown-state = 不明な状態 `{ $state }` です。`on` または `off` を使ってください。

# AntiRickroll：`/phoecord rickrolls`。
anti_rickroll-none = rickrollリンクはまだ見つかっていません。
anti_rickroll-header = rickrollリンクを含むメッセージ：{ $count }件
anti_rickroll-line-known = { $channel } のメッセージ { $message }：`{ $url }` は既知のrickrollです。
anti_rickroll-line-custom = { $channel } のメッセージ { $message }：`{ $url }` はあなたのrickroll用フィルターのいずれかに一致しています。

# rmcord：プラグインがインタラクションを処理せずにコマンドが実行された場合（コマンドプラグインが表示）。
rmcord-no-reply = rmcordコマンドが実行されませんでした。プラグインはオンになっていますか？`/phoecord toggle rmcord` でオンにしてください。

# SilentDelete：プラグインがインタラクションを処理せずにコマンドが実行された場合（コマンドプラグインが表示）。
silent_delete-no-reply = SilentDeleteコマンドが実行されませんでした。プラグインはオンになっていますか？`/phoecord toggle silent_delete` でオンにしてください。
voice_chat_utilities-no-reply = 表示するものはありません。`/phoecord vcu` として実行してください。
# QuestMaster：`/phoecord quests`。
quest_master-opening = QuestMasterウィンドウを開いています。
quest_master-starting = QuestMasterを起動しています。進捗はPhoeCordのログに出力されます。
quest_master-already = QuestMasterは既に実行中です。`/phoecord quests status` で状態を表示し、`/phoecord quests retry` で再起動できます。
quest_master-stopping = QuestMasterを停止しています。
quest_master-not-running = QuestMasterは実行されていません。
quest_master-retry = QuestMasterはまもなく再起動します。その後、`/phoecord quests start` でクエストを選択してください。
quest_master-claiming = `{ $id }` の報酬を受け取っています。結果はログに出力されます。
quest_master-claim-none = `{ $id }` には受け取る報酬がありません。
quest_master-claim-missing = クエストを指定してください：`/phoecord quests claim <quest id>`
quest_master-unknown-action = 不明なアクション `{ $action }` です。open、list、start、stop、status、claim、retryのいずれかを使ってください。
quest_master-list-empty = クエストはまだ読み込まれていません。今読み込んでいます。少し待ってからコマンドをもう一度実行してください。
quest_master-list-header = クエスト：{ $count }件
quest_master-list-line = `{ $id }` { $name }：{ $type }、{ $label }：{ $reward }
quest_master-status-header = QuestMaster：{ $phase }、ループ #{ $loop }
quest_master-status-empty = タスクはまだありません。
quest_master-status-line = `{ $id }` { $name }：{ $type }、{ $state }、{ $cur }/{ $max }
quest_master-phase-idle = 実行されていません
quest_master-phase-loading = クエストを読み込み中
quest_master-phase-picker = `/phoecord quests start` を待っています
quest_master-phase-running = 実行中
quest_master-phase-finished = サイクルが完了しました
quest_master-st-queue = キュー内
quest_master-st-pending = 保留中
quest_master-st-running = 実行中
quest_master-st-completed = 完了
quest_master-st-claimed = 受け取り済み
quest_master-st-failed = 中止
quest_master-st-enroll = 操作が必要です：Discordでクエストを受け入れてください
quest_master-st-claimable = 完了しました。`/phoecord quests claim { $id }` で受け取ってください
quest_master-st-claim-waiting = 受け取り中...
quest_master-st-claim-failed = 操作が必要です：Discordでcaptchaを確認してください
quest_master-consent-none = 回答を待っている承認はありません。
quest_master-consent-other = 回答を待っている承認はアプリ `{ $id }` に対するものです。
quest_master-consent-yes = 実績クエストのためにアプリ `{ $id }` を承認しています。
quest_master-consent-no = アプリ `{ $id }` を承認しません。

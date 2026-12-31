# rmcord: `/phoecord rmcord` の応答とスクリプトの進捗行。
rmcord-warning = 警告: ユーザーアカウントでの操作の自動化は Discord の利用規約に違反する可能性があります。アカウントがレート制限、一時停止、BAN の対象になることがあり、削除したメッセージは元に戻せません。自己責任でご利用ください。作者は Discord と提携しておらず、一切の責任を負いません。
rmcord-help = **rmcord**: 自分のメッセージを一括削除します。`action` で操作を選んでください:
    `start` は `channels`（ID をカンマまたはスペース区切りで指定）で削除します。フィルター: `from` と `to`（ローカル時刻の YYYY-MM-DDTHH:MM、または YYYY-MM-DD）、`types`（text、image、video、link、embed、sound、file、sticker。既定はすべて）、`mode` 付きの `regex`（`include` は一致したものを削除、`exclude` はそれ以外を削除）。
    `schedule` は同じオプションに `at` を加えたもので、その時刻に開始します。`cancel` は予約を取り消します。
    `pause`、`resume`、`stop` で実行を制御し、`status` で件数、チャンネル、残り時間の目安を表示し、`log` で最新の進捗行を表示します。
    メッセージは 1 件ずつ処理します。検索ページは 10 秒ごと、削除は 0.6 秒ごとで、Discord のレート制限後はさらに遅くなります。
rmcord-not-signed-in = まだサインインしていません。ゲートウェイが接続するまで待ってから、もう一度お試しください。
rmcord-no-channels = `channels` にチャンネル ID を 1 つ以上指定してください。
rmcord-already-running = 削除がすでに実行中です。まず `/phoecord rmcord stop` で停止してください。
rmcord-started = { $count } 件のチャンネルでメッセージの削除を開始しました。`/phoecord rmcord status` で進捗を確認できます。
rmcord-schedule-failed = タイマーを設定できませんでした: { $error }
rmcord-need-at = `at`（YYYY-MM-DDTHH:MM、ローカル時刻）を指定してください。
rmcord-schedule-past = その時刻はすでに過ぎています。
rmcord-scheduled = { $when } に予約しました。
rmcord-schedule-cancelled = 予約を取り消しました。
rmcord-nothing-scheduled = 予約はありません。
rmcord-nothing-running = 実行中の削除はありません。
rmcord-paused = 一時停止しました。
rmcord-resumed = 再開しました。
rmcord-stopped = 停止しました。
rmcord-bad-date = 有効な日付ではありません: `{ $value }`。YYYY-MM-DDTHH:MM（ローカル時刻）または YYYY-MM-DD を使ってください。
rmcord-bad-type = 不明なメッセージタイプ `{ $type }` です。タイプ: text、image、video、link、embed、sound、file、sticker。
rmcord-bad-mode = 不明なモード `{ $mode }` です。`include` または `exclude` を使ってください。
rmcord-bad-action = 不明な操作 `{ $action }` です。start、schedule、cancel、pause、resume、stop、status、log、help のいずれかを使ってください。
rmcord-bad-regex = `regex` がここではコンパイルできないため（{ $error }）、何も開始されず、何も削除されていません。先読み・後読みと後方参照には対応していません。
rmcord-empty-filter = フィルター `{ $filter }` が空のため、何も開始されず、何も削除されていません。値を指定するか、省略してください。
rmcord-mode-alone = `mode` は `regex` と一緒にしか使えないため、何も開始されず、何も削除されていません。`regex` を追加するか、`mode` を省略してください。
rmcord-sched-busy = 予約された削除はスキップされました。別の削除がまだ実行中です。
rmcord-unknown = 不明
rmcord-status-idle = 削除はまだ実行されていません。
rmcord-state-running = 実行中
rmcord-state-paused = 一時停止中
rmcord-state-stopped = 停止済み
rmcord-state-done = 完了
rmcord-status = rmcord は{ $state }です。{ $total } 件中 { $deleted } 件を削除、{ $failed } 件が失敗しました。検索の間隔は { $search } ms、削除の間隔は { $delete } ms です。
rmcord-status-channel = チャンネル: { $channel }
rmcord-status-eta = このチャンネルの残り時間の目安: { $eta }
rmcord-status-scheduled = { $when } に予約済みです（{ $count } 件のチャンネル）。
rmcord-log-empty = 進捗行はまだありません。
rmcord-log-searching = { $label } を検索中…
rmcord-log-not-found = チャンネル { $id } が見つからないため、スキップします。
rmcord-log-archived = スレッドがアーカイブされており再度開けなかったため、メッセージをスキップします。
rmcord-log-delete-limited = レート制限のため、{ $wait } 秒待機します。削除の間隔を { $delay } ms に上げました。
rmcord-log-delete-retry = 削除に失敗しました（{ $status }）。再試行中…（{ $n }/{ $max }）
rmcord-log-search-limited = 検索がレート制限されたため、{ $wait } 秒待機します。検索の間隔を { $delay } ms に上げました。
rmcord-log-not-indexed = チャンネルがまだインデックスされていないため、待機中…
rmcord-log-search-error = 検索エラー（{ $status }）。{ $label } をスキップします。
rmcord-log-index-updating = 検索インデックスを更新中です（{ $total } 件の結果が保留中）。待機中…
rmcord-log-no-more = { $label } にこれ以上メッセージはありません。
rmcord-log-skipped = フィルター対象／削除不可のメッセージ { $count } 件をスキップしました。次のページへ…
rmcord-log-paused = 一時停止しました。
rmcord-log-resumed = 再開しました。
rmcord-log-stopped = ユーザーが停止しました。
rmcord-log-done = すべて完了しました！
rmcord-log-deleted = { $channel } で削除済み（{ $when }）: { $content }
rmcord-log-failed = { $channel } で削除できませんでした（{ $when }）、{ $reason }: { $content }

# チャンネルメニューの項目とそのウィンドウ
menu-rmcord-delete = 自分のメッセージを削除
rmcord-confirm = { $channel }（とそのスレッド）にある自分のメッセージをすべて削除しますか？この操作は取り消せません。
rmcord-window-delete = 削除
rmcord-window-cancel = キャンセル
rmcord-window-stop = 停止
rmcord-window-close = 閉じる
rmcord-no-window = ウィンドウを表示できなかったため、何も削除されていません。

# 実行後に残ったものとその理由 (#541)
rmcord-log-gone = すでに削除済みです（検索インデックスが遅れています）。次へ進みます。
rmcord-log-index-stuck = 検索では { $label } にまだ { $total } 件のメッセージが表示されますが、1 件も返ってこないため、諦めます。
rmcord-log-threads = { $label } のスレッドを探しています…
rmcord-log-threads-found = { $label } で検索するスレッドが { $count } 件あります。
rmcord-log-threads-error = { $label } のアーカイブ済みスレッドを一覧できませんでした（{ $status }）。
rmcord-log-unarchived = 削除のため、アーカイブ済みスレッド { $id } を再度開きました。
rmcord-log-unarchive-failed = アーカイブ済みスレッド { $id } を再度開けませんでした（ロックされているか、権限がありません）。
rmcord-kept-system = クライアント自身のお知らせ { $count } 件（システムメッセージは削除できません）
rmcord-kept-archived = アーカイブ済みスレッド内の { $count } 件
rmcord-kept-no-access = Discord に拒否された { $count } 件（アクセス権または権限がありません）
rmcord-kept-failed = エラー { $status } で失敗した { $count } 件
rmcord-kept-no-answer = Discord から応答がなく失敗した { $count } 件
rmcord-kept-unreachable = 検索に表示されたのに返ってこなかった { $count } 件
rmcord-report = メッセージ { $deleted } 件を削除しました（{ $gone } 件はすでに削除済みでした）。
rmcord-report-all = あなたのメッセージは残っていません。
rmcord-report-kept = { $count } 件が残りました: { $reasons }。
rmcord-report-filtered = フィルターで { $count } 件をスキップしました。

# タイトルバーのボタン (#541)
rmcord-title-button = 🗑 rmcord
rmcord-title-idle = チャンネルを開いてこのボタンをもう一度クリックすると、そこで自分のメッセージを削除できます。または、チャンネルを右クリックして「自分のメッセージを削除」を選んでください。フィルターと予約は `/phoecord rmcord` にあります。
rmcord-title-running = 🗑 rmcord: 削除中（一時停止／停止）
rmcord-title-paused = 🗑 rmcord: 一時停止中（再開／停止）
menu-rmcord-running = 自分のメッセージを削除: 一時停止／停止
rmcord-window-pause = 一時停止
rmcord-window-resume = 再開
rmcord-progress = { $total } 件中 { $deleted } 件を削除しました。

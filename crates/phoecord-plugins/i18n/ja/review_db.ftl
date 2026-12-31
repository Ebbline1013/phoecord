# ReviewDB: `/phoecord reviews` の応答。
review_db-header = **{ $user } のレビュー: { $count } 件**
review_db-line = { $who }{ $when }: { $text }
review_db-notice = -# { $text }
review_db-none = まだレビューはありません。
review_db-next = 続き: `/phoecord reviews user:{ $user } page:{ $page }`
review_db-cut = （Discord の 2000 文字制限に合わせて切り捨てました）
review_db-opted-out = このユーザーは ReviewDB をオプトアウトしています。
review_db-too-fast = リクエストの送信が速すぎます。数秒待ってからもう一度お試しください。
review_db-failed = レビューの取得中にエラーが発生しました。後でもう一度お試しください。
review_db-bad-user = ユーザー ID でもメンションでもありません。
review_db-bad-page = `page` は 1 以上の数値で指定してください。

# 設定タブのラベル (2.4.2)
setting-show-warning = ReviewDB のお知らせを表示
setting-hide-blocked-users = ブロックしたユーザーのレビューを非表示
setting-hide-timestamps = タイムスタンプを非表示
review_db-menu = レビューを表示
review_db-close = 閉じる
review_db-more = ほか { $count } 件: /phoecord reviews user:{ $user }

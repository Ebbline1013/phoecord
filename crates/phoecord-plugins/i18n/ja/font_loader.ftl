# FontLoader: サイドバーのページラベル、設定ラベル、モーダルUI、READY通知。
menu-page = フォント

setting-selected-font = UIフォントファミリー
setting-apply-on-code-blocks = UIフォントをコードブロックにも適用
setting-mono-font = コードブロック用フォントファミリー

font_loader-window-title = FontLoader
font_loader-active-ui = UIフォント: { $font }
font_loader-active-code = コード用フォント: { $font }
font_loader-code-blocks-state = UIフォントをコードブロックにも適用: { $state }
font_loader-value-default = テーマのデフォルト
font_loader-value-on = オン
font_loader-value-off = オフ
font_loader-target-label = 適用先: { $target }
font_loader-target-ui = UIフォント
font_loader-target-code = コード用フォント
font_loader-query-field = Google Fontsの検索クエリ、または正確なファミリー名
font_loader-privacy-note = リクエストは、検索または適用したときだけGoogle Fontsへ送られます。使わないフォントを恒久的に読み込まないよう、フォントのプレビューは表示されません。

font_loader-btn-search = 検索
font_loader-btn-apply-exact = その名前で適用
font_loader-btn-toggle-code = コードブロックへの適用を切り替え
font_loader-btn-reset-ui = UIをリセット
font_loader-btn-reset-code = コード用をリセット
font_loader-btn-reset-all = すべてリセット

font_loader-by-authors = { $authors } 作
font_loader-category-id = カテゴリー { $id }

font_loader-status-found = { $count } 件のフォントが見つかりました。下のカードを選ぶとダウンロードして適用します。
font_loader-status-no-results = 「{ $query }」に一致するフォントはありませんでした。ファミリー名が分かる場合は「その名前で適用」をお試しください。
font_loader-status-applied = { $family } を { $target } に適用しました。
font_loader-status-code-toggled = UIフォントをコードブロックにも適用: { $state }。
font_loader-status-reset-ui = UIフォントをテーマのデフォルトにリセットしました。
font_loader-status-reset-code = コード用フォントをテーマのデフォルトにリセットしました。
font_loader-status-reset-all = すべてのフォント上書きをクリアしました。

font_loader-err-empty-query = まずフォント名を入力してください。
font_loader-err-search = 検索に失敗しました: { $error }
font_loader-err-apply = { $family } を適用できませんでした: { $error }
font_loader-err-reset = フォントをリセットできませんでした: { $error }
font_loader-err-toggle = コードブロック用フォントを更新できませんでした: { $error }
font_loader-err-save-setting = フォントは適用しましたが、設定の保存に失敗しました: { $error }
font_loader-err-missing-cached = { $families } のキャッシュ済みフォントがありません。まず再適用するか、「すべてリセット」を使用してください。
font_loader-missing-cached = { $families } のキャッシュ済みフォントがありません。FontLoaderの設定を開いて「その名前で適用」をクリックしてください。

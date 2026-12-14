# 長文・多コメントの課題で比較：JSON・Markdown・TOON

2026年12月14日。今回のデータでは、**TOONはJSONよりレスポンス本文のトークン数が約4.4〜4.7%少なかった**。Markdownは約2%多かった。

## 結果

20課題の全コメントを取得した合計。3形式とも40 HTTPリクエスト。

| 形式 | 本文バイト数（非圧縮） | o200k_base | JSON比 | cl100k_base | JSON比 |
| --- | ---: | ---: | ---: | ---: | ---: |
| JSON | 298,742 | 67,918 | 基準 | 68,148 | 基準 |
| Markdown | 297,362 | 69,418 | +2.2% | 69,498 | +2.0% |
| TOON | 282,982 | 64,938 | −4.4% | 64,978 | −4.7% |

- TOONは20課題すべてでJSONより少なかった（o200k_baseでは各149トークン減）。コメント一覧の列名を行ごとに繰り返さない形式なので、このように同じフィールドを持つ行が多いと差が出る。
- Markdownは今回、バイト数ではわずかに減ったがトークン数では増えた。バイト数だけでモデル入力の量は判断できない。
- ここで数えたのはHTTP本文のみ。Lunaを含むモデルの実入力、正答率、キャッシュ、応答時間、料金は測っていない。実データや他のモデルでも同じ差が出るという意味ではない。

## 測定条件と再現手順

- 英語の合成課題20件（本文2,948〜3,248文字、コメント各24件、1件あたり244〜282文字）。一時SQLite DBを使い、既存DBは変更しない。
- 同じ `GET /issues/{key}/bundle` を使い、`include_comments=true&limit=20` で20件と4件の2ページを取得。変更したのは `format` だけ。両ページで課題本文も返るため、その重複を含めて計上。
- 実際のレスポンスを1件ずつ `tiktoken 0.13.0` の2種類のエンコーディングで数え、その合計を比較。HTTPヘッダーと質問文は含まない。
- TOONは `toon-format 0.7.0`。RustのHTTPテストで、TOONから復元した値がJSONと一致することを確認した。改行・引用符付きコメント、ページ送り、コメントなしと未要求も含む。

```sh
cargo build --locked
python3 -m venv /tmp/issue-bundle-token-env
/tmp/issue-bundle-token-env/bin/python -m pip install tiktoken==0.13.0
/tmp/issue-bundle-token-env/bin/python evals/compare_bundle_formats.py
```

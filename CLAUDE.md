# AgentCAD — 引き継ぎメモ（新しいセッションは最初にこれを読む）

フィーチャーベースのパラメトリック 3D CAD を自作している。利用者は 1 人（このリポジトリの持ち主）、ローカル実行のみ。
**主目的は機械系 3D CAD の中核機能（スケッチ拘束ソルバ、フィーチャーツリー、アセンブリ合致、形状カーネル）を自前で実装すること**。
形状演算（BRep）も自前の `core/agentcad_brep`（D119・D131、`docs/KERNEL.md`）。以前の外部カーネル（文書では「前のカーネル」）は 2026-12-25 に外した。
**本体はすべて Rust**（実行ファイル 1 つ）。Python は AI アシスタントのプラグイン・テスト・作例のスクリプトだけ（D98・D100）。
**操作感は一般的な機械系 3D CAD の流れ・既定値に合わせる**（利用者の希望。具体的な手本は `CLAUDE.local.md`（公開しない）にある）。

最終更新: 2026-12-29（D1〜D182 まで実装。確認は下の「Mac で確認済み」。カーネルの自前化が済んだ。`docs/PLAN.md` 6.1 章）

## 作業環境（利用者の Windows PC の Claude Code）
- リポジトリの場所で直接作業し、git もそこで管理する（ブランチ main。大きな作業はブランチを切って main に取り込む）
- Rust 1.100 以上（古ければ `rustup update stable`）。ビルドはリポジトリの場所で `cargo build`（開発用。依存は最適化する）か `cargo build --release`。結果は `target/`
- Python 3.12 の venv（numpy・pytest・ruff・playwright、AI には `plugins/ai/requirements.txt`）。以下の `python` はその venv のもの。
  場所は PC ごとに違うので、最初に利用者に聞くか探す
- Tauri: `cd app` → `pnpm install` → `pnpm tauri dev`。Rust の変更はその場でビルドして確かめる
- 公開しない手元のもの（.gitignore 済み）: `Data/` の中の作業データ（写真から作った装置のモデルなど。作例の `Data/RadialEngine`・`PocketWatch`・`Locomotive`・`Orrery`・`Mansion`・`Unit`・`Robot`・`Gearbox`・`GrandPiano`・`SportsCar`・`FighterJet`・`Rocket` と `sample_kit.py`・`render_blender.py`・`take_feature_screenshots.py` だけは公開する）、`memo.txt`、
  `*.bundle`、`*.lnk`、`agentcad.config.json`、`app/package-lock.json`
- Git Bash の注意: ヒアドキュメント（`<<'EOF'`）の中でも `\\` が `\` に縮むことがある。バックスラッシュを含む Python は
  Write ツールでファイルに書いてから実行する（Windows のパス・正規表現・JSON で事故が起きた）

## 引き継ぎ（2026-12-25 の区切り）
- 状態: 計画した作業は全部済み（N1〜N8、中核の Rust 化、カーネルの自前化 K1〜K9、一般の縁に沿う丸み F1〜F5、壁を使い切る丸み、外形の壁どうしが食い込むシェルと抜き勾配、分かれた面・エッジの名前、抜き勾配で使い切る丸み、くさびの切れ端をなくす直し。D1〜D159）。作りかけは無い。
  テストは Mac と Windows の両方で全部通る（`-m slow` と ui_smoke も）。`Data/` の 314 個の CAD データは、エラーなしで開き、開いただけで「変更あり」にならない
- **Mac で確認済み**（Rust 1.100.1。2026-12-26〜27）:
  - D182（画面を AI と共有する）まで: core・brep・app・photo・tape・frame・walk の `cargo test`（456 件）・`core/tests`（254 件）・`-m slow`（25 件）・AI のテスト（21 件）・`walk/tests`（8 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke（全 43 シナリオ。順番どおりの 4 つの区間に分けて並列に流した。前のシナリオの続きから始まるものがあるので、1 つおきには分けられない）・`pnpm release`。
    できたデスクトップ版（WebKit）の画面を `screen.look` で受け取って見た。画面収録の許可が無くても、デスクトップ版の画面を確かめられる（ポートは `--port` で決めて起動するか、`lsof -nP -iTCP -sTCP:LISTEN` で探す）。
    **ボタンをデスクトップ版で実際に押すこと、実際の AI の API、Windows（WebView2）は未確認**
  - D181（写真に合わせる）まで: core・brep・app・photo・tape・frame・walk の `cargo test`（453 件）・`core/tests`（254 件）・`-m slow`（25 件）・AI のテスト（20 件）・`walk/tests`（8 件）・clippy（警告なし）・ruff・`cargo fmt`・
    ui_smoke（全 42 シナリオ。5 組に分けて並列に流した。画像は、写真の 3 枚を見た）・殻のビルド。`bench_regen.py` は、前の版と交互に測って差なし。自転車のスタンドの写真 2 枚で、合わせる・正面から見る・下絵を通した。`Data/` の 343 個の CAD データは、エラーも「変更あり」も無く開く。カーネルは変えていない。
    **WebKit とデスクトップ版の画面（写真を選ぶ OS のダイアログも）、実際の AI の API、Windows は未確認**
  - D180（部屋の中を歩くアプリ）: `vision/Room` の `swift test`（13 件）・visionOS の 2 つのアプリのビルド。シミュレータで、部屋に入る・移る・ソファに座る・向きを変える・メニュー・ドアを、
    写しに足したコードから呼んで見た。**つまむ操作（床・ドア・家具・両手）と、実機での見え方・酔い・重さは未確認**。本体（Rust）は変えていない
  - D179（両手で持ち上げて回す）とアプリのアイコンまで: `vision/Motion` の `swift test`（50 件）・visionOS のアプリのビルド・シミュレータのホーム画面にアイコンが出ること（背景を青空色にする前の版）。
    Vision Pro の実機で動くことを、利用者が確認した（2026-12-27。項目ごとの細かい記録は無い）。本体（Rust）は変えていない
  - D178（合致のまま Vision Pro で動かす）まで: core・brep・app の `cargo test`・`core/tests`（242 件）・`-m slow`（25 件）・AI のテスト（19 件）・`vision/Motion` の `swift test`（49 件）・clippy（警告なし）・ruff・`cargo fmt`・
    ui_smoke の scenario_motions と scenario_howto・visionOS のアプリのビルドと、シミュレータでロボット・マンション・ピアノが部屋に出ること、受け取ったファイルが一覧のフォルダに残ること。作例の冷蔵庫とクレーンゲームの動きは、
    前の版と同じ（重さの丸めだけ違う）。カーネルは変えていない。Vision Pro の実機で動くことを、利用者が確認した
    （2026-12-27。`vision/App/Models/` に作例を入れてビルドした版。項目ごとの細かい記録は無い）。**AirDrop での受け取り、Windows は未確認**
  - D177（指・手・コイン）まで: core・app の `cargo test`・`core/tests`（240 件）・`-m slow`（25 件）・AI のテスト（19 件）・`vision/Motion` の `swift test`（44 件）・clippy（警告なし）・ruff・`cargo fmt`・
    ui_smoke の scenario_motions と scenario_howto・殻のビルド・visionOS のアプリのビルドと、シミュレータでクレーンゲームが部屋に出ること。カーネルは変えていない。
    Vision Pro の実機では、利用者が、前の版の指摘（ボタン・つかむ・爪・置き場所と高さ・コイン）が改善したことを確認した（2026-12-27。項目ごとの細かい記録は無い）
    そのあと、出した直後からつまんで配置する形に変え、リセットを読み直しにした。実機で、クレーンゲームの表示・配置・リセット・冷蔵庫との切り替えが問題なく動くことを、利用者が確認した。
    作例が出ないときは、まず実機用のアプリに `.cadscene` が入っているかを見る（Xcode を開いたままプロジェクトのファイルを書き換えると、反映されないことがある）
  - D175（仕上げ・手順・物理）まで: core・brep・app・tape・frame・walk の `cargo test`（432 件）・`core/tests`（237 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（8 件）・
    `vision/Motion` の `swift test`（34 件）・clippy（警告なし）・ruff・`cargo fmt`・ui_smoke（全 40 シナリオ。画像は、手順と仕上げの 4 枚を見た）・殻のビルド・visionOS のアプリのビルド。
    シミュレータで冷蔵庫の操作パネルと、クレーンゲームが部屋に出ることを見た。`bench_regen.py` は車の作成 0.019 秒・再生成 0.019 秒・板 0.001 秒。318 個の CAD データの結果は D171 の版と同じ。
    **Vision Pro の実機（手の操作・物理・見え方）、デスクトップ版の画面、Windows、`pnpm release` は未確認**
  - `21dc78e`（D171 まで）: core・brep・app・tape・frame・walk の `cargo test`（427 件。Windows より、unix だけの `paths.rs` の 2 件多い）・`core/tests`（227 件）・`-m slow`（25 件）・
    AI のテスト（19 件）・`walk/tests`（8 件）・clippy（警告なし）・ruff・`cargo fmt`・ui_smoke（全 38 シナリオ。4 組に分けて並列に流した。画像は、フレームの 5 枚を見た）・`pnpm release` と、
    できたデスクトップ版の起動（ウィンドウが開くことだけ見た。終了は外から止めた）。`bench_regen.py` は車の作成 0.019 秒・再生成 0.018〜0.019 秒・板 0.001 秒で、D169 の版と差なし。
    314 個の CAD データの結果も D169 の版と同じ。種を増やした検査（`draft` 3000・`blend_round` 600・`boolean` 40）で不合格・断った組は、`641ddd3` と同じ。
    **デスクトップ版の画面の見え方と操作（フレームも）、フレームの寸法・切断リストと実際の材との比較は未確認**
  - `641ddd3`（D169 まで）: core・brep・app・tape・walk の `cargo test`（411 件。Windows より、unix だけの `paths.rs` の 2 件多い）・`core/tests`（214 件）・`-m slow`（25 件）・
    AI のテスト（19 件）・`walk/tests`（8 件）・clippy（警告なし）・ruff・`cargo fmt`・ui_smoke（画像は、テープの 3 枚を見た）・`pnpm release` と、できたデスクトップ版の起動
    （ウィンドウが開くことだけ見た。終了は外から止めた）。`bench_regen.py` は車の作成 0.018 秒・再生成 0.018 秒・板 0.001 秒。314 個の CAD データの結果は D167 の版と同じ。
    種を増やした検査（`draft` 3000・`blend_round` 600・`boolean` 40）で不合格・断った組は、`79642bc` と同じ。
    **デスクトップ版の画面の見え方と操作（テープも）、テープの計算と実際の装置との比較は未確認**
  - `79642bc`（D167 まで）: core・brep・app・walk の `cargo test`（400 件。Windows より、unix だけの `paths.rs` の 2 件多い）・`core/tests`（209 件）・`-m slow`（25 件）・
    AI のテスト（19 件）・`walk/tests`（8 件）・clippy（警告なし）・ruff・`cargo fmt`・ui_smoke（画像は、小窓・配置・簡易レンダリングなど 5 枚を見た）・`pnpm release` と、
    できたデスクトップ版の起動と終了。`bench_regen.py` は車の作成 0.018 秒・再生成 0.018 秒・板 0.001 秒。314 個の CAD データの結果は D159 の版と同じ。
    種を増やした検査（`draft` 3000・`blend_round` 600・`boolean` 40）で不合格・断った組は、`d8b729a` と同じ。
    **デスクトップ版の画面の見え方と操作（WebKit での小窓・簡易レンダリングなど）は未確認**（ウィンドウが開くことだけ見た）
  - `d8b729a`（D159 まで）: `cargo test`（387 件）・`core/tests`（205 件）・`-m slow`（23 件）・AI のテスト（19 件）・ui_smoke。種を増やした検査は、下の目安と、Windows の結果のとおり
  - 長いテストの途中でスリープすると、通信が切れたり、止まったように見えたりする。`caffeinate -i -s <コマンド>` で流す
- **Windows で確認済み**（Windows 11、Rust の MSVC、Python 3.12、Edge。2026-12-25）:
  - `bf5a357`（D172 まで。本体のコードは D171 と同じ）: core・brep・app・tape・frame・walk の `cargo test`（425 件）・`core/tests`（227 件）・`-m slow`（25 件）・AI のテスト（19 件）・
    `walk/tests`（8 件）・clippy（警告なし）・ruff・`cargo fmt`・ui_smoke（全 38 シナリオ）・`pnpm release` と、できたデスクトップ版での立体の辺のフレーム。`bench_regen.py` は車の作成 0.023 秒・
    再生成 0.022 秒・板 0.002 秒。`vision/` は、作例の冷蔵庫の CAD データが開くことと、そこから変換した形が `model.usdz` と同じこと（部品ごとの三角形の数・外形・体積）を見た。
    `build_fridge.py` は、USDZ にする所で Mac の `usdcat` が無くて止まる。**`vision/` のアプリと `swift test`、本物の内蔵 GPU は未確認。種を増やした検査は流していない**
  - D171（立体の辺にフレーム）まで: core・brep・app・tape・frame・walk の `cargo test`（425 件）・`core/tests`（227 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（8 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。できたデスクトップ版でも、押し出した箱の辺に材を付けて奥行を変えた。`bench_regen.py` は車の作成 0.023 秒・
    再生成 0.022 秒・板 0.002 秒。カーネル（`core/agentcad_brep`）は変えていない。**本物の内蔵 GPU、Mac、実際の材との比較は未確認**
  - D170（3D スケッチとフレーム）まで: core・brep・app・tape・frame・walk の `cargo test`（425 件）・`core/tests`（223 件）・`-m slow`（25 件）・AI のテスト（19 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。できたデスクトップ版でもフレームを作り、接続部を留めにした。種を増やした検査（`draft` 3000・`blend_round` 600・
    `boolean` 40）は目安どおり。`bench_regen.py` は車の作成 0.023 秒・再生成 0.023 秒・板 0.002 秒。**本物の内蔵 GPU、Mac、実際の材との比較は未確認**
  - D169（テープを送る）まで: core・brep・app・tape・walk の `cargo test`（409 件）・`core/tests`（214 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（8 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。できたデスクトップ版でもテープを送った。**本物の内蔵 GPU、Mac、実際の装置との比較は未確認**
  - D168（プーリーに掛けたテープ）まで: core・brep・app・tape・walk の `cargo test`（406 件）・`core/tests`（213 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（8 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。**本物の内蔵 GPU、Mac、実際の装置との比較は未確認**
  - D167（簡易レンダリングの輪郭線）まで: core・brep・app・walk の `cargo test`（398 件）・`core/tests`（209 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（8 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。1 画素以上の線の太さは、画面の画素で測って指定との差が 0.1 画素以内。
    **本物の内蔵 GPU、Mac は未確認**
  - D166（簡易レンダリング、配置のファイル）まで: core・brep・app・walk の `cargo test`（398 件）・`core/tests`（209 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（8 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。できたデスクトップ版で、書き出し → exe で家具を動かして保存 → 読み込み、の往復を通した。
    **保存と読み込みの OS のダイアログ、本物の内蔵 GPU、Mac は未確認**
  - D164（ウォークスルーの書き出し）まで: core・brep・app・walk の `cargo test`（395 件）・`core/tests`（208 件）・`-m slow`（25 件）・AI のテスト（19 件）・`walk/tests`（7 件）・
    clippy（警告なし）・ruff・`cargo fmt`・ui_smoke・`pnpm release`。できたデスクトップ版で 4LDK を書き出し、その exe をリポジトリの外で開いて操作した。
    **本物の内蔵 GPU、ほかの PC（SmartScreen）、Mac でのビルドは未確認**
  - D163（小窓）まで: core・brep・app の `cargo test`・`core/tests`（208 件）・`-m slow`（24 件）・AI のテスト（19 件）・clippy（1.101.0。警告なし）・ruff・`cargo fmt`・
    ui_smoke（画像も見た。小窓と AI の確認は WebKit でも）・殻のビルド。デスクトップ版（開発用のビルド）を起動し、WebView2 の中で小窓を 3 つ並べた。`bench_regen.py` は
    車の作成 0.030 秒・再生成 0.023 秒・板 0.002 秒（ui_smoke と同時に測った値）。**本物の内蔵 GPU、Mac の実機、`pnpm release` は未確認**
  - D162（部品の配置）まで: core と app の `cargo test`（175 件。カーネルは変えていない）・`core/tests`（208 件）・`-m slow`（23 件）・AI のテスト（19 件）・clippy（1.101.0。警告なし）・
    ruff・`cargo fmt`・ui_smoke（画像も見た）・殻のビルド。4LDK（`Data/Unit/Layout_asm.usda`）に家具 11 個をマウスで置き、位置とすき間を寸法と比べた。
    **本物の内蔵 GPU と Mac（WebKit）、デスクトップ版の画面では未確認**
  - D161（描画モード）まで: `cargo test`（388 件）・`core/tests`（207 件）・`-m slow`（23 件）・AI のテスト（19 件）・clippy（1.101.0 と 1.100.1。警告なし）・ruff・`cargo fmt`・
    ui_smoke（画像も見た）・殻のビルド。`blend_round`（種 600）は合格、`boolean`（種 40）で断った組は前と同じ 6 組と 11 組。`bench_regen.py` は車の作成 0.022 秒・再生成 0.022 秒・板 0.002 秒。
    隠れた部品を省いた絵と全部描いた絵の比較（3 作例 × 6 視点）は違い 0。**本物の内蔵 GPU と Mac（WebKit）、デスクトップ版の画面では未確認**
  - D160（弱い GPU のための描き方）まで: core と app の `cargo test`（173 件。カーネルは変えていない）・`core/tests`（205 件）・`-m slow`（23 件）・AI のテスト（19 件）・
    clippy（1.101.0。警告なし）・ruff・`cargo fmt`・ui_smoke（画像も見た）・殻のビルド。前の版との画素の比較も。**本物の内蔵 GPU と Mac（WebKit）では未確認**
  - D159（くさびどうしが 1 枚の壁を共有）まで: `cargo test`（385 件）・`core/tests`（205 件）・`-m slow`（23 件）・AI のテスト（19 件）・clippy（1.101.0 と 1.100.1。警告なし）・
    ruff・`cargo fmt`・ui_smoke（画像も見た）・殻のビルド。`blend_round`（種 600）は合格、`boolean`（種 40）で断った組は前と同じ 6 組と 11 組。`bench_regen.py` は
    車の作成 0.022 秒・再生成 0.022 秒・板 0.002 秒。`pnpm release` と、できたデスクトップ版の起動・終了も確かめた。画面で、ほとんどまっすぐな角と
    丸みのある柱の壁を 1 枚ずつクリックして抜き勾配を付け、角度を変えながら体積を理論値と比べ、STEP の往復も見た。そのとき見つけた、平らな面に暗い点の線が出る不具合も直した
    （`docs/USABILITY.md` の 2026-12-26）
  - D158（使い切る丸み）まで: `cargo test`（382 件）・`core/tests`（205 件）・`-m slow`（23 件）・AI のテスト（19 件）・clippy（1.101.0 と 1.100.1。警告なし）・ruff・`cargo fmt`・
    ui_smoke（画像も見た）・殻のビルド。画面で、角の丸い箱の抜き勾配と STEP の往復を理論値と比べた。`blend_round`（種 600）は合格、`boolean`（種 40）で断った組は前と同じ 6 組と 11 組。
    `bench_regen.py` は車の作成 0.023 秒・再生成 0.022 秒・板 0.002 秒。`pnpm release` は、この版では試していない
  - `a36a421`（D157 まで）に、確認中に見つけた 2 つの直し（clippy の警告、ツリーの折りたたみ）を足した版。Rust 1.101.0（clippy は 1.100.1 でも）:
    `cargo build --release`・`clippy --workspace --all-targets`（警告なし）・`cargo test`（373 件。Mac の 375 件との差は、unix だけの `paths.rs` の 2 件）・
    `core/tests`（205 件）・`-m slow`（23 件）・AI のテスト（19 件）・ruff・`cargo fmt`・ui_smoke（全シナリオ。画像も見た）・`pnpm release`・デスクトップ版の起動と終了。
    `bench_regen.py` は車の作成 0.023 秒・再生成 0.023 秒・板 0.002 秒
  - 同じ版で `AGENTCAD_SEEDS=3000` の `--test draft`: 断られたのは既知の 4 組（407・1416・1602・2690）だけ。体積の食い違いは無い
  - 同じ版で、画面に出して体積を理論値と比べた: 溝で分かれた縁の丸み（D154）、ずれた円のロフトの STEP の往復とシェル（D155）、細い足の勾配付き押し出し（D157）。
    `139575f` の作例の CAD データを全部開いて、エラーも「変更あり」も無い（D154）
  - 以下の 3 つは Rust 1.100.1（利用者）
  - `139575f`（D145 まで）: `cargo build --release`・`clippy --all-targets`（警告なし）・`cargo test`（core・brep・app の 309 件）・`core/tests`（194 件）・`-m slow`（23 件）・
    AI のテスト（偽の API。19 件）・ruff・`cargo fmt`・ui_smoke（全 30 シナリオ）・`pnpm release`・デスクトップ版の起動と終了。
    `bench_regen.py` は車の作成 0.034 秒・再生成 0.033 秒・板 0.002 秒
  - 同じ版で種を増やした検査: `blend_round`（`AGENTCAD_SEEDS=600`）は合格。`boolean`（40。丸い形・スプライン各 1,200 組）は誤り・内部エラーとも 0 で、
    断った組（6 組と 11 組）は `e791f3c` と同じ
  - `3d82fa9`: Gearbox の `g1_hero` の描画
- **Windows で未確認**: デスクトップ版の画面の中の操作、実際の AI の API、Gearbox 以外の作例の描画。問題が出たら、上の確認済みの版と比べて切り分ける
- 種を増やした検査の目安（D159）: `AGENTCAD_SEEDS=3000` の `--test draft` で不合格になるのは、使い切る丸みの種 2594 の 3 組と、ほとんどまっすぐな角と短い弧の試験の
  種 704・787・1722・2119 の 4 組だけ。どれも断る（`Unsupported`）。箱を積んだ形とへこんだ多角形は、全部合格する。
  `Err(…)` でなく、体積の数値どうしが食い違う行が出たら、それは新しい不具合
- 書式の版が上がった（D154。`agentcad.part/2` など）。`7c9c082` 以前の版は、今の版で保存した CAD データも断らずに開くが、分かれた面・エッジの名前（`{…}`）が分からず、参照が切れる。
  古い版と比べるときは、CAD データの写しを使う
- ui_smoke の `ui_fillet_pick.png` で、ツリーの Extrude1 が開いていたりいなかったりした件は、原因が分かり直した。スケッチからフィーチャーを作ったあと、
  選択が移ってもツリーを描き直さず、1 秒ごとの見張り（`pollOthers`）が描き直すまで開いたままだった。撮影時は、いつも開いているのが正しい（テストが開く）
- ui_smoke の `scenario_appearance_open` が 1 回だけ失敗した件（Windows、`3d82fa9`）は、そのころ残っていた「前の CAD データで画面が上書きされる」不具合（`3863185` と D143 で
  直した）が有力な原因。失敗そのものは再現していない。待ち方も、決め打ちの時間から、題名が変わるのを待つ形に替えた
- **利用者の確認待ち**: DXF の日本語（D60）、実際の AI の API（D67）、デスクトップ版での「動かしてみる」の体感と「その他の色…」（D69・D70）、
  書き出した STL・3MF・OBJ・STEP を実際のスライサ・Blender・ほかの CAD で開けるか、手元の STL を開いたときの面の分かれ方（D71・D89）
- 次の作業: 決まっていない。候補は `docs/PLAN.md` 7 章（バックログ。弱い所は 7.1）
- Python のモジュールのビルド（maturin）は要らない。`agentcad.config.json` は AI が使う Python を指定するときだけ

## まず読む資料
| ファイル | 内容 |
|---|---|
| `docs/PLAN.md` | 進め方の原則、フェーズと状態、**次の作業（6 章）**、バックログ、変更履歴（8 章） |
| `docs/SPEC.md` | 仕様（ソルバ、スケッチ、フィーチャー、命名、カーネル、アセンブリ、API（9 章）、UI） |
| `docs/DECISIONS.md` | 設計判断 D1〜D182 と理由、未解決の課題 |
| `docs/PHASE0.md` | 以前のカーネル usd-brep の調査結果（記録として残す） |
| `docs/KERNEL.md` | 自前の形状カーネルの設計（決まり・演算・手本・難所・理想と今の差・失敗から決めたこと）。しくみは読み物 `docs/kernel-book/`（13 章と付録） |
| `docs/HANDOFF_kernel.md` | カーネルの置き換えの経緯（記録）。前のカーネルとの最後の答え合わせも |
| `docs/PHOTO.md` | 写真に合わせて形を作る手順（D181。**利用者に写真から作るよう頼まれたら、これに従う**） |
| `docs/USABILITY.md` | 使い勝手の確認項目と調査結果（手本の CAD との比較。セッションをまたいで積み上げる） |

## 現在の状態（2026-11-14 の区切り）
- 揃っているもの: 拘束ソルバ、スケッチ（作図ツール一式・スマート寸法・作図中の推測とスナップ・パターン・ミラー・オフセット・トリム・スプライン・楕円・文字・
  エンティティ変換・外部参照）、フィーチャー（押し出し / カット・回転・スイープ・穴ウィザード・フィレット・面取り・シェル・
  ロフト・リブ・抜き勾配・共通部分（積。D116）・3D スケッチとフレーム（アルミフレーム。立体の辺にも付く。D170・D171）・参照平面・直線 / 円形パターン・ミラー）、式と変数、アセンブリ（サブアセンブリ・合致と式・干渉チェック・部品のパターン。D109〜D112）、評価（計測・質量特性）、
  2 次元図面（PDF・DXF。用紙に直接描く 2 次元 CAD も。D115）、USD（.usda）保存、STL・3MF・OBJ の書き出しと読み込み（参照用のボディ。D71）、Blender でのレンダリング用の GLB の書き出し（D74）、STEP の読み書き（D89）、Tauri のデスクトップ版（CAD データごとのウィンドウ）、断面表示（ハンドル付き）、
  デモ部品（板・車）
- 利用者の確認待ちは **DXF の日本語（Shift-JIS にした版。D60）** だけ
- 性能の今の値（Mac、release、API 越し。`bench_regen.py` は毎回新しい寸法）: 車のデモの作成 0.015 秒・全体の再生成 0.015 秒・板 0.001 秒（前のカーネルでは 0.30・0.30・0.02 秒）。以下は以前のカーネルのころの記録
- アセンブリを開くと部品を並列に再生成する（D95）。マンションを開く時間 50.8 → 9.3 秒（Mac）
- 性能（この PC、usd-brep）: 車のデモの作成 1.43 秒・全体の再生成 1.28 秒。残りの約 8 割はカーネルの中（D64・D65）。
  前のカーネルはクラウド（4 コア）で 1.82 秒・1.71 秒。同じ Mac で比べると usd-brep 0.68 秒・0.61 秒 → 前のカーネル 0.62 秒・0.56 秒 → 押し出しの高速化（D81）で 0.32 秒・0.25 秒（2026-12-22）。
  この再生成は `bench_regen.py`（同じ 2 つの寸法の往復）の値で、毎回新しい寸法にすると 0.37 秒 → ブーリアンの高速化（D83）で 0.33 秒 → カーネル層の Rust 化（D84）で 0.29 秒
- 外観（色と、つやなし・つやあり・金属・ガラスの仕上げ）: パート・フィーチャー・面。右クリックの「外観」、API `appearance.set`（D69・D174）
- 体積など普段使わない計算は既定でオフ（ステータスバーの「体積」で切り替え。D66）
- AI エージェント（D67）: 標準ツールバーの「AI」。Claude（既定 claude-opus-5-5、公式 SDK `anthropic`。`plugins/ai` のプラグイン）と
  OpenAI 互換。テストは偽のモデル・偽の API サーバで確かめ、**実際の API では利用者のキーで確認待ち**。
  AI の道具やシステムプロンプトを変えたら `plugins/ai/tests` と ui_smoke の scenario_agent を流す

## フィーチャーを足すとき（D59）
（パスは `core/agentcad_app/src` から）
1. `part/features/` に構造体を書いて `Behavior` を実装し（`info()` に画面の名前と設定、必要なら hidden_dims / option_changed / dim_edited）、
   `part/feature.rs` の `Kind` に足す
2. `api/features.rs`: 作るときの既定値と検査、新しい設定・寸法の画面の名前（`option_label`・`dim_label`）。引数の説明は `api/help.txt`
3. カーネルの新しい操作が要るなら `core/agentcad_brep/src/op/` に 1 ファイル足し、`kernel/brep.rs` → `kernel/mod.rs` でつなぐ。面の由来（`Origin`）も返す。
   できない形は `Unsupported` で断り、黙って違う形を返さない
4. UI: `app/web/toolbar.js`（ボタンとアイコン）、`app.js`（押したときの `addFeature`）。右のパネルは設定から自動で出る。操作のしかたの説明には `class="howto"` を付ける（ヘルプのメニューで消せるように。D176）
5. テスト: カーネルの条件は `kernel/tests.rs`、API からの使い方は `core/tests/test_part_real_kernel.py`

## 構成（どこに何があるか）
```
core/agentcad_core 拘束ソルバ（Rust。D94）: kinds.rs（残差の式の表）、dual.rs（自動微分）、linalg.rs、system.rs（求解・継続法（D113）・ドラッグ・診断）。ほかに hlr.rs（隠線処理）・polyline.rs（折れ線の当てはめ）・loops.rs・interference.rs（干渉チェック。D97）・usd.rs（D96）・bezier.rs（スプライン・楕円。D104）。必ず要る
core/agentcad_brep  自前の形状カーネル（依存なし。D119）: 層ごとのフォルダ geom/（曲線・曲面。種類ごとに 1 ファイル）・topo/（位相と検査）・query/（メッシュ・体積・位置）・op/（演算。boolean/ は 1 段 = 1 ファイル。D120）。本体との接続は agentcad_app の kernel/brep.rs
core/agentcad_app  本体（src/）
  sketch/          スケッチ（entities.rs: 要素、constraints.rs: 拘束の種類の表、ops/: 作図・スマート寸法・トリム・ミラー・パターン・オフセット）
  curves2.rs       平面の線分・円弧・スプライン（スケッチの編集とカーネルで共用）
  lettering.rs     文字の輪郭（PC のフォントから。D105）
  part/            フィーチャー（feature.rs: 種類と決まりごと、features/: 種類ごとの実装、holes.rs: 穴の規格、document.rs: 差分再生成・ロールバック・
                   抑制・エラー隔離、appearance.rs: 色）
  naming/          トポロジカルネーミング（永続名）と参照の解決（D154）: mod.rs（由来・解決）、condition.rs（分かれたものを見分ける条件）、
                   numbered.rs（以前の番号の名前。古い CAD データの読み替えだけに使う）
  kernel/          カーネルの入口（mod.rs）、brep.rs（自前のカーネルとの接続）、prism.rs（押し出しのみの簡易形状）、meshbody.rs（取り込んだメッシュ。D71）
  assembly/        アセンブリと合致（mates.rs: 種類と残差、mod.rs: 求解・ドラッグ・D99）
  drawing/         2 次元図面（D60）: view.rs（投影・隠線）、section.rs（断面。D92）、draft.rs（用紙に描く線。D115）、region.rs（ハッチングの領域）、document.rs（シート・ビュー・寸法）、render.rs（描く要素の一覧）、pdf.rs・dxf.rs
  history.rs・expr.rs・workspace.rs・usd.rs・exchange.rs・meshio/
                   Undo/Redo、式・変数、開いている CAD データ・保存、.usda、取り込み・書き出し（STEP は D89）、STL・3MF・OBJ・GLB
  api/             API（mod.rs: メソッドの表、documents.rs・features.rs・sketch.rs・assembly.rs・drawing.rs、state.rs: 返す状態、help.txt: 説明、dialogs.rs）
  screen.rs          画面を AI と共有する（D182。画面の絵を作るのは app/web/share.js）
  recovery.rs        自動の回復用の保存（D114）
  preferences.rs     画面の設定を残すファイル（D176）
  server.rs・launch.rs・plugins.rs
                   HTTP サーバ、起動のしかた（ブラウザ版と殻で共用）、プラグイン
core/tests         本体を起動して HTTP の API で確かめるテスト（Python）
plugins/ai         AI アシスタント（D67）: agent/（設定・接続先・道具・会話、modeling.py: 形を Python で書く道具。作例と共用。D103）、web/（画面のパネル）、tests/
app/package.json   tauri-cli（pnpm tauri dev / build）
app/src-tauri      Tauri 2 の殻（src/main.rs: ウィンドウ、本体は同じプロセスの中で動く。D100、src/close.rs: 閉じる前の確認（D86）、起動画面 dist/index.html、icons。gen/ は生成物で無視）
app/web            UI（外部ライブラリなし）。部品: desk.html・desk.js（起動すると開く、小窓を並べる外側の画面。D163）、inner.js（小窓側のつなぎ）、gpu.js（WebGL の口と形の置き場所。小窓で分け合う）、
                   viewer.js（自作 WebGL2。断面表示とハンドルも）、scene.js（描く形の置き場所と、部品をまとめて描くしくみ。D160）、render_mode.js・occlusion.js（描画モード・隠れた部品の省略。D161）、render.js（簡易レンダリングと輪郭線。D165・D167）、sketch.js・asm.js（編集器）、place.js（部品の配置。D162）、
                   sketch_dims.js・sketch_tools.js・sketch_curves.js・vec2.js（スケッチの寸法の形・ツールの表・要素の折れ線・平面の計算。状態なし）、
                   shortcuts.js（S のバー・Enter・スペース。D101）、tree_order.js（ツリーの入れ子とドラッグ。D102）、
                   dim_label.js（寸法の描画と値の入力欄。スケッチと 3D の寸法で共用）、feature_dims.js（フィーチャーの寸法を 3D に出す。D88）、
                   select.js（選択・計測の計算）、toolbar.js（ツールバーの DOM とアイコン）。画面: core.js（土台: DOM・RPC・状態 app・
                   編集器の実体・ui 表）← save.js（保存と閉じる前の確認。D86）/ evaluate.js / sketch_ui.js / props.js / windows.js ← asm_ui.js・drawing_ui.js（図面。
                   キャンバスは drawing.js）・agent_ui.js（AI パネル）← app.js（パートの画面・断面のパネル・起動）。下の層から上の層の関数を呼ぶときは core.js の ui 表を通す
core/agentcad_frame 3D スケッチとフレーム（アルミフレーム）の点と線・接続部・断面・切断リスト（ソルバだけに依存。D170）。本体を直すときは読まなくてよい。直すときは core/agentcad_frame/README.md から（つなぎは wire.rs・frame.rs・api/wire.rs・api/frame.rs・app/web/wire.js・frame.js）
core/agentcad_tape  プーリーに掛けたテープの経路・形・送った様子（依存なし。D168・D169）。本体を直すときは読まなくてよい。直すときは core/agentcad_tape/README.md から（つなぎは tape.rs・api/tape.rs・app/web/tape.js）
core/agentcad_photo 写真の位置合わせの計算（依存なし。D181）。本体を直すときは読まなくてよい。直すときは core/agentcad_photo/README.md から（つなぎは photo/・api/photo.rs・app/web/photo.js）
walk               部屋のウォークスルーを exe に書き出す別のクレート（D164。Windows だけ）。本体を直すときは読まなくてよい。直すときは walk/README.md から
vision             Vision Pro で手で動かすアプリと作例（D172・D173・D175・D177〜D179。Mac だけ）。本体を直すときは読まなくてよい。直すときは vision/README.md から（本体の側は assembly/motion.rs・sequence.rs・cadscene.rs・meshio/usdz.rs・api/motion.rs・app/web/motions.js・motion_steps.js）
vision/WalkApp・vision/Room
                   Vision Pro で部屋の中を歩くアプリ（D180。Mac だけ）。直すときは vision/WalkApp/README.md から（データの形は walk/src/scene.rs）
scripts            ui_smoke.py（ヘッドレス Chrome で UI を操作して検証）、agentcad.py（本体を起動して API を呼ぶ。テスト・作例で共用）、bench_regen.py（性能）、
                   *_probe_*.py（カーネルの調査。以前のカーネル・Python 版の記録で、今は動かない）
Data               公開する作例（RadialEngine・PocketWatch・Locomotive・Orrery・Mansion・Unit・Robot・Gearbox・GrandPiano・SportsCar・FighterJet・Rocket）と、作るための共通の道具
                   sample_kit.py（D85。形を書く部分は plugins/ai/agent/modeling.py）、写真のように描く render_blender.py（Blender の中で動く。D90）、
                   README の機能の画面を撮る take_feature_screenshots.py（画面を変えたら撮り直す。`SCALE=1` で下見、名前を渡すと一部だけ）
run.bat            利用者用の起動（cargo run --release --）
```
設計の要点: CAD データ・操作・計算は本体（Rust）、UI は状態を持たず API の返す状態を描くだけ（D1・D98）。
編集系 API は 1 回 = 1 トランザクション（Undo 1 回分）で CAD データの状態を返す。

## カーネルの注意
- 必要な Rust は 1 か所で決める（ルートの `Cargo.toml` の `workspace.package.rust-version`）
- 面の由来は演算が答える（`Origin`）。重なった面・まとまった面は先のフィーチャーの名前になり、残らなかった名前でも引ける
- 広く調べるとき: `AGENTCAD_SEEDS=40 cargo test -p agentcad-brep --test boolean volumes_add_up_for -- --nocapture`。
  断ってよいのは、テストに名前を挙げた組だけ（種を増やすと、ほかにも 0.2〜0.8 % 出る。出たら内部エラーでないことを見る）。断る形の一覧（宿題）は `docs/PLAN.md` 7.1 章

## 作業の決まり
- 実在する物の作例を作るときは、先に実物の形と寸法を検索して合わせる。独自の形や仕様を足し続けない（利用者の指示。2026-12-27）
- 確認方法（リポジトリの場所で。Python は上の venv）
  - `cargo test -p agentcad-core -p agentcad-brep -p agentcad-app`（`cargo test` だけではソルバとカーネルのテストが流れない）。体裁は `cargo fmt`、`cargo clippy --all-targets`
  - `cargo build` してから `cd core && python -m pytest -q`（作例をすべて開くのは `-m slow`。作例ごとに `-k Orrery` のように分けて並列に流す）。
    使う実行ファイルは Cargo の出力先（`cargo metadata` に聞く）の release と debug の新しいほう（環境変数 `AGENTCAD_EXE` で選べる）
  - AI: `python -m pytest -q plugins/ai/tests`
  - 3D スケッチ・フレーム（D170）: `cargo test -p agentcad-frame`、`core/tests/test_frame.py`
  - 写真（D181）: `cargo test -p agentcad-photo`、`core/tests/test_photo.py`
  - テープ（D168）: `cargo test -p agentcad-tape`、`core/tests/test_tape.py`
  - 手で動かすときの動き・手順・自由な部品（D173・D175）: `core/tests/test_motion.py`。Vision Pro のアプリ（`vision/`。Mac だけ）: `cd vision/Motion && swift test`。部屋を歩くアプリ（D180）: `cd vision/Room && swift test`
  - ウォークスルー（`walk/` か、書き出しの口を変えたとき）: `cargo test -p agentcad-walk`、`cargo build -p agentcad-walk --example unpack` してから `python -m pytest -q walk/tests`
  - `ruff format . && ruff check .`（設定は `pyproject.toml`。D79）
  - `python scripts/ui_smoke.py <出力先>`（画面操作の検証と撮影。撮った画像は目で見て確かめる）
  - 殻: `cargo build -p agentcad-desktop`
  - 性能: ドラッグ 100ms 以内は `cargo test` で監視。再生成は `cargo build --release` のあと `python scripts/bench_regen.py`
- テストの正解は、寸法から計算できるものは理論値にする。ほかの実装との一致は目安（D133）
- テストを通すために条件をゆるめる・例外にする・飛ばす所には、理由を付けて `特例:` とコメントに書く（2026-12-25 は 1 箇所。ブーリアンの乱数の組のうち、まだ作れない 3 組。一覧は `git grep -n '特例:' -- core`）。
  製品のコードには、テストのためだけの分岐を書かない
- git: 1 論点 1 コミット。仕様・判断・計画が変わるときは同じ変更で `docs/` も更新する。
  コミットメッセージは英語、ドキュメントとコード内コメントは日本語
- 新しい判断は `docs/DECISIONS.md` に D 番号を振って追記。計画と変更履歴は `docs/PLAN.md`
- 使い勝手を調べた・直したら `docs/USABILITY.md` の表と「調査の記録」を更新する
- 利用者への説明は日本語で簡潔に（利用者の希望）。報告には「確認できたこと / できていないこと」を明記する
- 起動・ビルド用のバッチファイルや便利スクリプト・インストーラは作らない（利用者がコマンドを打つ。手順は README に書く）
- README は英語版（`README.md`。GitHub で最初に出る）と日本語版（`README.ja.md`）の 2 つ。片方を変えたらもう片方も同じ内容に直す
- 利用者に試してもらう手順は Windows のコマンドで書く。画面出力を `>` でファイルに向けない（スクリプトは自分でレポートを書く）

## よく使う入口
- 起動（利用者）: `run.bat --demo`（板のデモ）/ `run.bat --demo car`（車のデモ）。デスクトップ版は `cd app` → `pnpm tauri dev`
- 起動（開発で画面だけ見る）: `cargo run -- --no-browser`
- 保存形式: `docs/SPEC.md` 8 章（`.usda`。定義は `agentcad:definition` の JSON 文字列。旧 `.ucpart/.ucasm` は開くだけ）
- API の一覧: `docs/SPEC.md` 9 章、実装は `core/agentcad_app/src/api/`、引数の説明は `api/help.txt`
- API を画面の外（スクリプト・curl）から呼ぶときは `Content-Type: application/json` を付ける（無いと 403。D75）
- 画面: 起動すると `/desk.html`（小窓）。`/?doc=<ID>` は CAD データ 1 つの画面で、ui_smoke と作例の撮影はこちらを使う（小窓の確認は `scenario_desk`）
- 画面のデバッグ用フック（CAD データの画面ごと。小窓では iframe の中）: `window.__agentcad = { viewer, sketch, asm, drawing, app, refresh, ... }`
- ツールバー（D53）: 画面の自動操作でタブ内のボタンを押すときは `scripts/ui_smoke.py` の `cmd()` を使う

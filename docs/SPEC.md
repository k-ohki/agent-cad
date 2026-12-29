# 仕様

最終更新: 2026-12-23（D98: 本体をすべて Rust に移した。「未実装」と書いた節は設計のみ）

## 1. 全体構成
```
app/web              Web UI（自作の WebGL2）。表示と入力だけを担当し、状態は持たない（本体の写し）
  │                  HTTP（localhost）: JSON-RPC。メッシュは base64
core/agentcad_app    本体。CAD データと操作のすべて。UI 無しでテストできる
  sketch/            2D スケッチ
  part/              フィーチャーツリー・再生成
  naming/            トポロジカルネーミング・参照の解決
  kernel/            形状カーネルの入口（brep / prism）
  assembly/          アセンブリ・合致
  drawing/           2 次元図面
  history.rs・expr.rs・workspace.rs・usd.rs・exchange.rs・meshio/
                     Undo/Redo、式、開いている CAD データ、USD 保存、ほかの形式
  api/・server.rs    API と HTTP サーバ
  plugins.rs         プラグイン（9.5 節）
core/agentcad_core   形状カーネルに依存しない計算（拘束ソルバ・隠線処理・干渉など）。何にも依存しない
core/agentcad_brep   自前の形状カーネル（`docs/KERNEL.md`）。何にも依存しない
core/agentcad_tape・agentcad_frame
                     テープ（依存なし。D168）と、3D スケッチ・フレーム（ソルバだけに依存。D170）の計算
core/agentcad_photo  写真の位置合わせの計算（依存なし。D181）
app/src-tauri        デスクトップ版の殻
plugins/ai           AI アシスタント（Python のプラグイン）
```
依存の向き: `agentcad_core ← sketch ← part → kernel, naming` / `agentcad_core ← assembly → part`。
UI・通信は `api` より内側に入れない。どのクレートもリポジトリ直下の `Cargo.toml` の 1 つのワークスペースにあり、ビルド結果は `target/`。

起動は 2 通り（本体は同じ。UI と本体の間はどちらも HTTP）:
- ブラウザ: `run.bat`（= `cargo run --release --`）
- デスクトップ（Tauri の殻、`app/src-tauri`、9.4 節）: `app` で `pnpm install` → `pnpm tauri dev`（ビルドは `pnpm tauri build`）

## 2. 拘束ソルバ（agentcad_core）
### 2.1 モデル
- 変数は 1 本のベクトル `x`（固定フラグつき）
- 拘束 = 種類 `Kind` + 変数の番号 + 定数。残差の式は `agentcad_core/src/kinds.rs` の表に 1 つずつ書く
  （スケッチの拘束と、`mate.` で始まる合致）。種類は名前で選ぶ
- 前進型自動微分（`dual.rs`）で正確なヤコビアンを得る

### 2.2 求解
双対形式の Levenberg-Marquardt:

    dx = W⁻¹Jᵀ (J W⁻¹ Jᵀ + λI)⁻¹ (−r)

- λ→0 で「重み付き最小ノルム Newton」。自由度が残る系では、今の形からの移動が最小の解に動く
  （触っていない部分はなるべく動かない）
- ステップで残差が減らなければ λ を上げる（最急降下に近づく）。冗長な拘束があっても λ が正則化する
- 正規方程式は、つながりの近い順（逆 Cuthill-McKee）に並べたスカイラインのコレスキー分解で解く（`linalg.rs`）
- 収束判定: 最大残差 < 1e-7 × スケール（スケール = max(1, |x| の最大)）で `ok`、それ以外は `inconsistent`

- スケッチの求解（`follow`。D113）: 残差の目標を今の値から 0 へ動かしながら解き、寸法を大きく変えても今の形とつながった解に着く。
  1 歩で素直に収束すれば（修正の長さが毎回 0.3 倍より小さくなる）そのまま終わり、しなければ歩幅を半分にする

### 2.3 ドラッグ
掴んだ変数を目標値に置き、その変数の移動コスト W を大きく（1e3）して解く。
掴んだ点はカーソルに留まろうとし、他が追従する。拘束上届かないときは満たせる近い点で止まる。
解けなければ元の状態に戻す。

### 2.4 診断（`diagnose`）
- ヤコビアンの行を正規化し、追加順にグラム・シュミット直交化してランクを求める（つながっていない変数の組は別々に）
- 自由度 = 自由変数の数 − ランク
- 冗長: 満たされていて、かつ自由度を 1 つも奪わない拘束（一部だけ従属するものは正常扱い。D7）
- 矛盾: 解けないとき、残差が残った拘束のうち後から追加したものから順に外し、解けるようになる
  最小の組を原因として返す
- 動ける変数: 零空間に成分を持つ変数。`dof_of(変数群)` でその部分だけの自由度（部品ごとの DOF）
- `x` は変更しない

### 2.5 性能の基準
400 変数・399 拘束のスケッチで、求解・診断・ドラッグとも約 1ms（Mac の実測）。
予算はドラッグ 1 回 100ms 以内（テストで監視）。

## 3. スケッチ（sketch/）
- エンティティ: 点、線、円（中心 + 半径変数）、円弧（中心・始点・終点 + 半径変数。両端が円上にある
  ことは暗黙拘束）、作図線フラグ
  - スプライン（通る点の列、閉じるか）、楕円（中心・長軸の端・短軸の端。軸の直角は暗黙拘束）、文字（置く点、中身・書体・
    大文字の高さ・向き・そろえ方と、保存した輪郭）。形は 3 次ベジェの列（D104・D105）。拘束・寸法は点に付ける
- 幾何拘束: 一致、水平、垂直（線または 2 点）、平行、直角、等しい（線の長さ / 半径）、点-線上、
  点-円上、中点、正接（線-円/円弧、円/円弧同士の外接・内接）、同心、対称（2 点と線）、固定
- 寸法拘束: 距離（点-点 / 点-線）、水平距離、垂直距離、長さ、半径、直径、角度（線 1→線 2 の符号付き、度）
  - 寸法の文字の位置 `label`（既定の位置からのずれ、スケッチ座標。None なら自動）。形が変わっても相対位置を保つ
- エッジ上（`on_edge`、エンティティ変換）: 線・円・円弧を、モデルのエッジ（永続名 `source`）の投影に固定する。
  線は両端、円は中心と半径、円弧は中心・始点と終点の向き（半径は暗黙拘束で決まる）。再生成のたびに投影し直す（3.2）
  - 値を省略すると現在の形状から測った値で作る（一般的な 3D CAD の寸法挿入と同じ）
- 参照の型は作成時に検査する（不正なら `ValueError`、何も追加されない）
- 解の枝: 正接の側、点-線距離の側、水平/垂直距離の向きは作成時の形状から符号として記録する
- 接点が分かっている正接: 2 要素が点を共有している場合（円弧の端点、一致拘束、点-円上拘束）は
  接点を使って定式化する（線: 半径方向 ⟂ 線 / 円同士: 2 つの中心と接点が一直線）。
  「距離 = 半径」型の式は重根になり自由度を誤判定するため
- 円同士の正接は、作成時の形状に近い方（外接 / 内接）を選んで保持する
- `solve()` の結果: 状態（ok / inconsistent）、自由度、全体の定義状態（under / full / over）、
  冗長・矛盾拘束、エンティティごとの状態（UI の色分け）。解けないときは形状を変えない
- `drag(点, x, y, diagnose=False)`: マウス移動ごとは診断を省き、離したときに診断する
- `delete(id)`: 依存するエンティティ・拘束も削除
- プロファイル: 非作図要素の閉ループ（端点座標で接続）と、単独の円・楕円・閉じたスプライン・文字の輪郭
  - 頂点や辺を共有する輪郭（端点の次数が 4 以上の偶数）は、互いに交わらない最小の輪に分ける（D118）
  - 次数が奇数の端点（開いた端、輪郭を線 1 本で仕切った所）につながる組は使わない。ほかに輪郭があって枝分かれした組を使わなかったときは、
    スケッチの警告で要素を知らせる

### 3.1 編集操作（sketch/ops/）
定義を書き換えるだけで求解はしない（呼び出し側が続けて `solve()`）。
- `fillet(線1, 線2, 半径)`: 角を共有する 2 線を円弧でつなぐ。線を接点まで縮め、正接 ×2 と半径寸法を付ける。
  元の角の点は、寸法などから参照されていれば仮想交点として残す（両線の延長上に拘束）。
  線の長さ寸法は「仮想交点から反対側の端点までの距離」に付け替える（寸法の意味が変わらない）
- `trim(要素, x, y)`: (x, y) 付近の区間を、他の要素との交点まで切り取る（パワートリム相当）。
  交点なし → 要素を削除 / 片側だけ → 端点を移動 / 両側 → 2 つに分割（線は同一直線上、円弧は同心・等半径）/
  円は交点 2 つ以上で円弧になる（ID は同じ）。新しい端点は切った相手の上に拘束する。
  切られた線の長さ寸法は削除する

- 中心矩形（`Sketch.center_rect`）: 矩形 + 対角の作図線 2 本 + 中心点が対角線の中点（一般的な 3D CAD と同じ作り）
- ミラー（`ops.mirror`）: 線（軸）について鏡映コピーし、点ごとに対称拘束でつなぐ。軸上の点は共有、円は半径が等しい、
  円弧は始点と終点を入れ替える（反時計回りを保つ）。自分自身に重なる要素は作らない

- 追加の作図（U3）: 中心線（作図線の線）、3 点円弧、正接円弧（線・円弧の端点から。正接拘束つき）、
  スロット（中心線 + 半円 2 つ + 線 2 本。正接 ×4 と「半径が等しい」）、正多角形（外接円の作図線 + 頂点が円上 + 辺が等しい）
- 面取り（`ops.chamfer`）: 角を距離 d1 / d2 で切り落とす。元の角は仮想交点として残し、そこからの距離寸法 2 つで決める
- 延長（`ops.extend`）: 線の端を、その先で最初に当たる要素まで伸ばし、端点を相手の上に拘束する（長さ寸法は外す）
- オフセット（`ops.offset`、D45）: つながった線・円弧は鎖として同じ側へ。線は「平行 + 元の線からの距離」、
  円・円弧は中心を共有して「半径の差」（`offset` 拘束）。正接でつながる所は新しい端点を「元の端点と中心を結ぶ線上」
  （`collinear` 拘束）に置き、その線からは距離（両端とも正接なら平行も）を外す。寸法は最初の 1 つが親で、
  残りは式で親に従う（親を消すと子は今の値で独立する）。つながっていない端は未定義のまま

### 3.2 エンティティ変換（part/features の sketch・external）
- エッジの折れ線（カーネルの `edge_polyline`）をスケッチ平面に投影し、つなげて 直線 / 円（閉じている）/ 円弧（反時計回り）に当てはめる。
  表示用の折れ線は弦の中点も含むので、円の半径は外側の点で取り、ずれは半径の 0.5% まで許す
- 直線・円・円弧にならないもの（自由曲線、傾いた面の円 = 楕円、平面に垂直な線 = 点）は変換しない（理由を返す）
- 投影した点は要素ごとに別（共有すると固定が重なって冗長になる）。輪郭は端点の座標でつながる
- 再生成: 投影元のエッジを探し直して形を合わせる（一般的な 3D CAD の「エッジ上」と同じく追従）。
  見つからない・形の種類が変わったときは前の位置のまま警告。投影を持つスケッチはボディに依存する（uses_body）

### 3.3 外部参照（ほかのスケッチ。D52）
- `ext_point`（点を、ほかのスケッチの点に一致）/ `ext_line`（点を、ほかのスケッチの直線の上に）。`source = "スケッチID:要素ID"`
- `data` は参照先を今のスケッチ平面に投影した座標（点 [u, v] / 線 [u1, v1, u2, v2]）。再生成で `external_geometry` が計算し直す。
  参照先が無効・見つからないときは前の位置のまま警告。参照先はツリーで前にあるスケッチだけ（`sketch.add` の点 `{"ext": source, x?, y?}`）
- D54 で広げた source: `"S:L@mid"`（線の中点）、`"edge:名前@vertex|mid|center"`（モデルのエッジの端点 / 中点 / 円・円弧の中心）、
  `"edge:名前"`（モデルの直線エッジの上）。@vertex は、作るときはクリック位置に近い端。モデルが動いても同じ側の端のまま
  （拘束の `other` に反対の端を覚える。D132）
- `sketch.reference {doc, source, x?, y?}`: スマート寸法の相手になる参照の要素を作る（点 → 固定点、ほかのスケッチの線 → 作図線、
  円 → 中心、モデルのエッジ → 投影した作図線・作図円）。created に要素 ID
- `doc.state.sketches`: スケッチごとに id・名前・平面・used（フィーチャーに使われたか）・visible・shown（表示するか）と、
  ワールド座標の点・曲線（折れ線）。UI はこれを 3D に描き、スナップ先にする。`sketch.visible {doc, feature, visible}` で表示を切り替える

## 4. フィーチャーツリー（part/）

- ロフト `loft`（D106）: `sections`（断面のスケッチの ID を、つなぐ順に。輪郭は 1 つずつ。平面は平行でなくてよく、角の数も違ってよい。D137）、`straight`（直線でつなぐ）、`op`。
- リブ `rib`（D108）: `sketch`（壁から壁へ渡した開いた線）、`thickness`（スケッチ平面の両側に半分ずつ）、`reverse`（材料の側）。
- 抜き勾配 `draft`（D107）: `faces`、`neutral`（中立面。平面の参照）、`angle`（度、80 まで）、`reverse`（離れるほど広げる）。
- 押し出しの勾配（D107）: `draft`（度。0 なら無し）、`draft_outward`（スケッチ平面から離れるほど広げる）。中間平面・両側では、両方へ勾配が付く。
- 倒した壁どうしが途中で出会うと、そこが尾根になる（D157）。角の丸みは、半径を使い切った高さから先は角になり、丸穴は途中で閉じてよい（D158）。平らな上の面（下の面）が残らず、頼まれた高さまで届かない角度は断る。
- スイープ `sweep`（D58）: profile・path（スケッチ ID）・op。`feature.add {type: "sweep", sketch: 断面, path?: 経路, op}`（path を省くと自動で選ぶ）。
  カーネル: `Kernel.sweep(profile, path)`（path は始点から順・向きをそろえた線・円弧。"arc_cw" は時計回り）
- 穴ウィザード `hole`（D57）: sketch（位置のスケッチ）・kind（cbore / csink / clearance / tap / simple）・size（M2〜M20 / custom）・end（blind / through）・
  depth・diameter・cbore_diameter・cbore_depth・csink_diameter・csink_angle・tip_angle・reverse。`feature.add {type: "hole", sketch, kind, size, depth, end}`
- 3D スケッチ `wire`（D170）: 空間の点と線。線の向き（X・Y・Z に沿う）、線に乗る点、原点への固定、寸法 D1, D2, …（2 点の間。まっすぐか、軸の向き）で決まる。ボディは作らない
- フレーム `frame`（D170）: sketch（線。3D スケッチか、平面のスケッチの直線。省くと直前の立体のまっすぐな辺。D171）・angle（断面の角度）・through（接続部で先に通す材の向き）・brackets（金具）・plain（溝を省く）と、
  断面・接続部ごとの決まり（通す順・留め）・材ごとの設定（断面・角度・置かない線）。スケッチの線ならパートの最初のボディだけ、立体の辺なら立体と置き換わる。材と金具は、触れたままの別々の固まりになる。しくみ・面の名前は `core/agentcad_frame/README.md`

- フィーチャー = シリアライズできる定義 + `build(ctx)` + `deps()`
- 面上スケッチの座標系: 原点 = 部品原点の面への投影、x = 世界 X の面への投影（D22）
- 実装済み: スケッチ（基準平面 / 面上 / 参照平面）、押し出し、回転（作図線が軸）、フィレット、面取り、シェル、参照平面、
  直線パターン、円形パターン、ミラー（4.2 節）
- 再生成の規則:
  - 上から順に評価する。ボディを使うフィーチャーは直前のボディ出力フィーチャーに依存
  - 差分再生成: 定義（JSON）と依存先の結果バージョンが前回と同じなら結果を再利用
  - ロールバックバー: それ以降は評価しない。新しいフィーチャーはバーの位置に入る
  - 抑制: 飛ばす（ボディは素通し）
  - エラー隔離: 失敗したフィーチャーはエラーを表示し、ボディは素通しで続行。
    エラーのフィーチャーを参照するものは「参照先が無効」
  - 警告: スケッチが未定義、参照を付け替えた、形が変わらなかった（追加・カットの結果にそのフィーチャーの面が無い。D68）など。
    ツリーでは未定義・過剰定義のスケッチは ⚠ でなく名前の前の (-) / (+)
- Undo/Redo: `with doc.transaction(label):` 単位（`cad.doc.History`、スナップショット方式）

### 4.2 フィーチャーの定義（part/features/。種類ごとに `Behavior` を実装する。D59）
- 参照の書式: 平面 `{"plane": "Front"|"Top"|"Right"}` / `{"face": 面の永続名}` / `{"feature": 参照平面の ID}`、
  向き `{"axis": "X"|"Y"|"Z"}` / `{"edge": 直線エッジの永続名}`、回転軸は向きに加えて `{"face": 円筒面の永続名}`
- 押し出し（`extrude`）: `op`（new / add / cut / common = 今のボディと重なった所だけを残す。D116）、`reverse`、`end`（押し出し状態）
  - 向き: 追加は平面の法線、カットはその逆（材料の中へ）。`reverse` で反転
  - `blind`: 距離 / `mid`（中間平面）: 平面の両側に距離の半分ずつ / `through`（全貫通）: 向きの側のボディを抜けるまで /
    `through_both`: 両側。全貫通は直前のボディの範囲（法線方向）を測り、1% 余分に突き抜ける。その向きにボディが無ければエラー
  - 中間平面・全貫通は「スケッチ平面を法線方向へずらして押し出す」だけで作る（カーネルの追加機能は不要）
- 参照平面（`plane`）: `base`（平面の参照）から法線方向へ `offset`（`reverse` で逆）。結果は `data["plane"]`。
  スケッチの `plane` やミラーの平面から `{"feature": ID}` で参照する（依存関係に入る）
- 直線パターン（`lpattern`）: `seeds`（押し出し・回転の ID）、`direction`、`spacing`、`count`（元を含む個数）、`reverse`、
  2 方向目 `direction2`（None なら 1 方向）/ `spacing2` / `count2` / `reverse2`
- 円形パターン（`cpattern`）: `seeds`、`axis`、`count`（元を含む）、`angle`（360 なら 1 周に等間隔、それ以外はその範囲に等間隔）、`reverse`
- ミラー（`mirror`）: `seeds`、`plane`
- パターン・ミラーの作り方（D43）: 元のフィーチャーの「ツール形状を作る処理」（`tool(ctx, placement)`）を、
  置き直したスケッチ平面でもう一度実行し、元と同じ操作（追加 / カット）で重ねる。鏡映では平面内の v を反転して
  法線を鏡映する（平面が左手系にならないように。円弧は始点と終点を入れ替え、回転は軸の向きを逆にする）。
  カーネルに必要なのは押し出し・回転とブーリアンだけ。面の名前は `<パターンのID>~<番号>/…`、500 インスタンスまで。
  同じ操作が続く複製は 1 回のブーリアンでまとめて合成する（穴ウィザードの複数の穴も。D80）
- 面取り（`chamfer`）: `edges`（永続エッジ名）、`distance`（API の既定は画面と同じ 1 mm）。
  円のフィレットが面に接する線どうしを平らにつなぐので、90° のエッジでは distance が各面の後退量（一般的な 3D CAD の「距離」）。
  90° でないエッジでは後退量が少し違う。新しい面の名前は `<ID>/chamfer/<元のエッジ>`
- シェル（`shell`）: `faces`（取り除く面の永続名。空なら閉じた中空）、`thickness`、`outward`（既定は内側）。
  壁の面の名前は `<ID>/wall/<厚さだけ離れた元の面>`（`nearest_offset_face`）
- フィーチャーの移動（`PartDocument.move`）: 順番を入れ替える。依存が逆転したものは再生成でエラー表示になる
- インポート（`import`。D71・D89）: `source`（取り込んだファイル・部品の名前）と、`mesh`（頂点と三角形を zlib + base64）か `step`（部品 1 つの STEP を zlib + base64。
  こちらは普通の立体で、形を変える演算もできる）。メッシュのほうは次のとおり。
  パートの最初のボディだけ。面は三角形の向きから作り（`kernel/meshbody.rs`）、名前は `<ID>/F<番号>`。
  形を変える演算の相手にはできない（カーネルがエラー）。`doc.open` でメッシュのファイルを開くと作られる（feature.add では作らない）

### 4.1 式（expr.rs）
- グローバル変数: `doc.variables.exprs["width"] = "100"`。変数同士は参照でき、循環はエラー
- 寸法の連動: フィーチャーは `exprs["distance"] = "height * 2"`、スケッチ寸法は `constraint.expr`。
  再生成のたびに評価して値を上書きする
- 参照できるもの: 変数、`フィーチャーID.パラメータ`、`スケッチID.拘束ID`。
  寸法は自分より上のフィーチャーのもの（と、同じスケッチ内で先に決まるもの）だけ
- 構文: 数値、+ − * / ** %、括弧、関数（sin cos tan asin acos atan atan2 sqrt abs min max
  floor ceil round rad deg）、pi。三角関数はラジアン。ast で解釈し eval は使わない
- 式のエラーはそのフィーチャーのエラーになる（ツリー全体は止まらない）
- アセンブリ: `assembly.variables` と `mate.expr`。エラー時は前回の値のまま解き、`expr_errors` に載せる

## 5. トポロジカルネーミングと参照（naming/）
名前は「由来」と、同じ由来のものが複数あるときの「条件」でできている（D154）。

- 面の由来: `<F>/side/<スケッチ要素ID>`、`<F>/start`、`<F>/end`、変形して残った面は元の由来、`<F>/fillet/<エッジの由来>`、`<F>/wall/<面の由来>`
- エッジの由来: `E[<面の由来 a>|<面の由来 b>]`。由来の中に条件は入らない
- 条件は `<由来>{<条件>,…}#<順番>/<個数><軸>` と、後ろに付ける。同じ由来のものが 1 つだけなら付かない

| 条件 | 意味 |
|---|---|
| `{A}` / `{!A}` | 面 A に接する / 接しない（エッジは、どちらかの端で） |
| `{<A}` / `{>A}` | エッジの始まり / 終わりが面 A に接する。向きは、名前の小さいほうの面を左に見て進む向き |
| `{=A}` | まとまった面の縁のうち、A を作ったフィーチャーの部分にある |
| `#2/3z` | ほかでは見分けられない 3 つを、z の小さい順に並べた 2 つ目 |

- 使う条件は、確かなものから足す: 自分を作ったフィーチャーの面に接する → ほかのフィーチャーの面に接する → 接しない → エッジの向き → 位置の順番。
  丸み・面取りの面の向こう側の面も「隣」とみなす（縁を丸めても名前が変わらない）
- 参照は、今の形で条件を確かめて解決する（`naming/mod.rs` に集約）:
  1. 由来が同じもののうち、条件に合うもの全部。**条件を付けない参照は、分かれた全部を指す**（フィレットなら全部を丸める）。
     1 つでなければならない所（スケッチの面・軸・合致）では、どれも同じ平面・直線・円筒の上にあれば使い、違えば断る
  2. 由来が無ければ、1 枚にまとまって使われなくなった由来を探す
  3. 合うものが無く、条件に出てくる面がモデルから消えていれば、その条件を外す。1 つに決まれば採用（警告「参照を付け替えました」）
  4. それ以外は、候補つきのエラー（UI で付け直す）。似たものを黙って選ばない
- 1 枚にまとまった面の縁や部分は、参照と関係の無い所を含むことがある。複数見つかったら、フィレット・シェルなどでは候補を示して断る
- スケッチ平面・フィレット対象・合致・図面の寸法・面の色は、すべてこの名前で保存し、ここで解決する
- 以前の番号の名前（`#2`。書式の版が 1）は、CAD データを開くときに今の名前へ読み替える（`naming/numbered.rs`）。「変更あり」にはしない

## 6. カーネル（kernel/）
要件:

| | 内容 |
|---|---|
| R1 | 平面プロファイル（線・円弧・円）の押し出し・回転 |
| R2 | ブーリアン（和・差・積）。複数のツールを 1 回で（D80） |
| R3 | エッジ指定のフィレット |
| R4 | 面・エッジの列挙、エッジの隣接 2 面 |
| R5 | 履歴: 結果の各面の由来（側面↔スケッチ要素 / 端面 / 変形元 / フィレット元エッジ） |
| R6 | メッシュ化（三角形 → 面） |
| R7 | 面の平面・円筒軸の取得、`sort_key` |
| R8 | 速度 |

- 受け入れ: `agentcad_app/src/kernel/tests.rs`（どのカーネルにも同じ条件を課す。簡易カーネルにできない演算は省く）
- 選び方: `--kernel auto|brep|prism`。auto は brep
- 実装:
  - `brep`: 実カーネル。自前の `core/agentcad_brep`（D119・D131、`docs/KERNEL.md`）。形状は不変。線・円弧・スプラインの断面の押し出し・回転・スイープ・ロフトと、
    それでできる面どうしのブーリアン・フィレット・面取り・シェル・抜き勾配（カット・追加・共通部分・パターン・ミラー）、STEP の読み書き。できない形は理由を付けて断る
  - `prism`: 押し出しだけの簡易カーネル（開発・画面の確認用）
  - `meshbody`: 取り込んだメッシュ（D71）。どちらのカーネルでも使える

### 6.1 形状と面の由来
- 断面のループは領域 (外形, 穴) に分けて渡す（入れ子の深さの偶奇）
- 押し出しは、輪郭が互いに離れていればそのまま立体にし、重なり・接触があれば整理してから合わせる。
  1 点だけで接する輪郭は、縁の線で触れ合う 2 つの固まりになる
- 輪の始まりと、領域・穴の並びは、場所だけで決める（描いた順によらない）。まとまった面にどの名前が残るかが、これで決まる（D131）
- 面・エッジは番号で指す（フィレット対象のエッジ・シェルで開ける面も）。永続名は `naming/` が付ける
- 面の由来（R5。D77）:
  - 押し出し・回転・スイープ・ロフト: 演算が、面を作るときに由来も一緒に答える（`agentcad_brep/src/op/outline.rs` の `Origin`）
  - ブーリアン・フィレット・面取り・シェル: カーネルが「結果の面ごとの、由来の入力の面の番号」を返す。空なら演算が作った面。
    重なった面・同じ曲面でつながって 1 枚になった面は由来が複数になり、番号の小さい方（先にあった形 → 先のフィーチャー）の名前になる
- 許容値: 弦誤差 = モデル寸法の 0.1%。曲面の判定は弦誤差の数倍、平面の判定はモデル寸法の 1e-6

### 6.2 分担
| モジュール | 内容 |
|---|---|
| `agentcad_app/src/curves2.rs` | 平面の線分・円弧・スプライン（向き付き）。点・接線・標本化・交点 |
| `agentcad_app/src/kernel` | `mod.rs`（カーネルの型と演算）、`profile.rs`（断面のループと領域）、`facemesh.rs`（面のメッシュ・平面の当てはめ・隣接）、`brep.rs`・`prism.rs`・`meshbody.rs` |
| `agentcad_brep/src` | 自前の形状カーネル（`docs/KERNEL.md`）。本体からは `kernel/brep.rs` で使う |
| `agentcad_core/src` | 形状カーネルに依存しない計算（D94・D96）: 拘束ソルバ（2 章）、`hlr.rs`（隠線処理）、`polyline.rs`（エッジの折れ線・直線と円の当てはめ）、`loops.rs`（スケッチの閉じた輪）、`interference.rs`（干渉チェック）、`usd.rs`、`bezier.rs`（スプライン・楕円） |

## 7. アセンブリ（assembly/）
- 部品 = 参照元 + 姿勢（位置 3 + 四元数 4。|q|=1 を拘束に入れて自由度 6）
- 最初に追加した部品は固定
- 合致に使う形: 面の永続名 → 平面 / 円筒軸、`Origin`、`Front/Top/Right`
- 合致（引数の順は自由。作成時に組み合わせを検査）:

  | 合致 | 組み合わせ → 外す自由度 |
  |---|---|
  | 一致 | 平面-平面 3 / 平面-点 1 / 平面-軸 2 / 点-点 3 / 軸-点 2 / 軸-軸 4 |
  | 距離 | 平面-平面 3 / 平面-点 1 / 平面-軸 2 / 点-点 1 / 軸-点 1 / 軸-軸 3（平行にして離す） |
  | 平行 | 平面・軸 同士 2 |
  | 直角 | 平面・軸 同士 1 |
  | 角度 | 平面・軸 同士 1 |
  | 同心 | 軸-軸 4 |
  | 正接 | 平面-円筒 2（軸が平面に平行で、距離 = 半径。半径はパートから毎回取る） |
  | ロック | 2 部品の相対姿勢を固定 6（幾何は指定しない） |

- 向き（`aligned`）: 平面-平面でのみ意味を持つ。一致の既定は逆向き（面を突き合わせる）。
  求解前に、動かせる側の部品を最小回転で正しい側へ回す（事前位置合わせ）。求解後に確認し、
  逆なら `flipped` に載せる。軸には向きがないので同心・平行では問わない
- 距離の側（`sign`）は作成時の配置から決める
- 結果: 状態、全体の自由度、部品ごとの自由度、冗長・矛盾・flipped。解けないときは姿勢を変えない
- ドラッグ: 部品位置を目標にして解く
- 部品がちょうど直角・平行に置いてあって解けないときは、合致の求める向きへ回してから解き直す（D99）
- 合致は永続名で参照するので、パートを再生成して解き直すと部品が追従する
- 未実装: 円筒同士の正接、幅、ギア等の機械的合致、中の部品が動くサブアセンブリ
- 部品の元はパートかアセンブリ（D109）。サブアセンブリは 1 つの剛体で、中の面は `<中の部品 ID>/<面の名前>`。循環は断る
- 距離・角度の値は式でもよい（`expr`。D110）。部品は隠せる（`hidden`。表示だけ。D112）
- 「動かしてみる」の動き（`joints`。D111）: 部品ごとに、合致が残している回転・直線の向き
- 手で動かすときの動き（`motions`。D173）: 扉（回る）・引き出し（滑る）・ボタン（押す）。動く部品、軸、範囲（今の位置が 0）、載っている相手、光る部品、ボタンで開け閉めする相手を持つ。
  軸は面で決める: 円筒 1 つ = その軸、平面 1 つ = 法線（ボタンは奥向き）、平面 2 つ = 交わる線。面が無ければ合致が残している動き。部品の姿勢・合致には影響しない

## 8. 保存形式（usd.rs、S）
USD のテキスト形式（`.usda`）。pxr を使わず自前で書き、読む（D32）。単位 mm（`metersPerUnit = 0.001`）、`upAxis = "Y"`。
`customLayerData` の `agentcad:format` に `agentcad.part/2` / `agentcad.assembly/2`（図面は `agentcad.drawing/2`）。版 2 は、面・エッジの名前を条件で見分ける（5 章）。版 1 も開ける。

- 手順（`sequence`）と自由な部品（`loose`。部品 → 密度 g/cm³）（D175）: 手順は `coin`（コインを待つ。残りの数を映す平らな面 `display` = [部品, 面] を持てる。D177）・`press`・`hold`・`move`・`wait` を上から順に進み、最後まで行くと初めに戻る。動きには、ひとりでに動く速さ `speed` と、
  扉だけに付く力の上限 `force`（N·mm）も持てる。動きや部品を消すと、それを使う手順・自由な部品も消える
- パート `名前.usda`（defaultPrim `/Part`, kind=component）
  - `/Part/FeatureTree.agentcad:definition`: `PartDocument.to_dict()` の JSON 文字列。**開くときはこれだけを読む**（形状は再生成）
  - `/Part/Display`（Mesh）: 表示メッシュ。`primvars:agentcad:faceIndex`（uniform、三角形 → 面番号）、`agentcad:faceNames`（面の永続名）、`primvars:displayColor`（uniform、外観の色。D69）。
    `orientation` は三角形の向きから決める（体積の符号）
  - 写真（D181）: 定義の `photos`（写真ごとのファイル・焦点距離・合わせた結果・下絵と、写真どうしの点）。写真が無ければ書かない。ファイルは隣の `<名前>_photos/` に、撮影場所などの情報を除いた写しを置き、相対パスで参照する
  - `/Part/Edges`（BasisCurves, linear）: エッジの線分。`primvars:agentcad:edgeIndex`、`agentcad:edgeNames`
  - BRep は書かない（D76。usd-brep の頃は `/Part/Body` から `名前_body.usda` を参照していた。D33）
- アセンブリ `名前.usda`（defaultPrim `/Assembly`, kind=assembly）
  - `/Assembly.agentcad:definition`: `Assembly.to_dict()` の JSON。部品の `source` はパートファイルの相対パス（`./parts/pin.usda`）
  - `/Assembly/<部品>`（Xform）: パートを `prepend references`、姿勢を `xformOp:transform`（行ベクトル規約）、`agentcad:component` に部品 ID
  - USD の prim は他のツールで見るための写し。開くときは JSON だけを読み、参照先のパートも開く（開いていればそれを使う）
- 保存の規則（`Workspace.save`）
  - 一時ファイルに書いてから置き換える。拡張子が無ければ `.usda` を付け、`.ucpart` / `.ucasm` は `.usda` に替える
  - アセンブリの保存では、使っているパートのうち「未保存」「変更あり」「旧形式」のものも保存する（D34）。
    未保存のパートはアセンブリと同じフォルダに `パート名.usda`（既存のファイルがあれば `_2`…）
  - 別の CAD データとして開いているファイルには保存しない。同じファイルを開くと既に開いている CAD データに切り替わる
  - 変更の有無: 保存（読み込み）時の `to_dict()` と比べる（Undo で戻れば「変更なし」）
- 旧形式（E4 まで）: `.ucpart`（JSON）/ `.ucasm`（パート定義を中に含む JSON。D30）は開くことだけできる

### 8.1 ほかのソフトとのやりとり（exchange.rs・meshio/。D71）
| 形式 | 書き出し（`doc.export`） | 読み込み（`doc.open`） |
|---|---|---|
| STL | バイナリ。全部の物体を 1 つに | バイナリ・テキスト |
| 3MF | 単位 mm、部品ごとの object、色は basematerials（三角形ごと） | unit を mm に直す。build の item・components の transform を反映 |
| OBJ | 部品ごとの `o`、色ごとの `usemtl`、同じ名前の `.mtl`（Kd） | v / f（多角形は扇形に分割、負の番号も可）、o / g ごとに分ける |
| GLB | glTF 2.0 のバイナリ。単位 m・+Y が上。部品ごとのノード、色ごとのプリミティブと PBR マテリアル、面ごとになめらかな法線（D74） | 読まない |
| USDZ | .usda 1 つを入れた、圧縮しない zip。単位 m・+Y が上。部品ごとの Mesh、色ごとの UsdPreviewSurface、面ごとになめらかな法線（D173） | 読まない |
| cadscene | 圧縮しない zip に、形の `model.usdz` と動きの `motion.json`（書き方は `vision/README.md`）。サブアセンブリの中の動きも入る。動きの設定がどこにも無ければ、合致が残している動き。Vision Pro のアプリ用（D173・D178） | 読まない |
| STEP（`.step` / `.stp`。D89） | AP242。曲面のまま、部品の共有・配置・色つき | 部品が 1 つならパート、いくつもあればアセンブリ。形を変えられる立体になる |
| exe | 部屋のウォークスルー（Windows のデスクトップ版だけ。`walk/README.md`。D164） | 読まない |
| layout | ウォークスルーの exe が保存する | 開いているアセンブリに家具の配置を反映（デスクトップ版だけ。D166） |

- 単位は mm（STL・OBJ は単位を持たないので mm とみなす）。読み込んだ物体は 1 つのメッシュにまとめ、インポートのフィーチャーだけの
  未保存のパートにする。色は読まない
- 細かさ（`quality`）: `coarse` / `standard`（表示と同じメッシュ）/ `fine`。曲面はどれでも 15° 以下に分ける。アセンブリは部品の姿勢（`Component.matrix()`）を掛ける

## 9. Workspace・API・UI（E1 で実装）
### 9.1 起動
`run.bat [--demo [car]] [--kernel auto|brep|prism] [--port 8710] [--no-browser] [--exit-with-stdin]`
（= `cargo run --release -- …`）。localhost の HTTP サーバが UI（`app/web`）と API を提供し、ブラウザが `desk.html`（小窓を並べる画面。D163）を開く。`/?doc=<ID>` は CAD データ 1 つだけの画面。
`--exit-with-stdin` は、標準入力が閉じたら終わる（スクリプト・テストから起動するとき。`scripts/agentcad.py`）。
場所の解決: リポジトリのルートは 環境変数 `AGENTCAD_ROOT` → 実行ファイルから上へ → 作業フォルダから上へ（`app/web/index.html` がある所）。
POST /rpc は Content-Type: application/json・Host が 127.0.0.1 / localhost の自分のポート・Origin（あれば）が自分のときだけ受ける（ほかは 403。D75）。

### 9.2 Workspace（workspace.rs）
開いている CAD データ（パート・アセンブリ）とカーネルを持つ。保存・読み込みは 8 章。

### 9.3 API（api/。`POST /rpc`、JSON-RPC 風 `{id, method, params}` → `{id, result | error}`）
| メソッド | 内容 |
|---|---|
| `kernel.info` | 使用中・使えるカーネル、殻が足した書き出しの形式 `exporters`（D164）と読み込みの形式 `importers`（D166） |
| `doc.list / new / demo / open / save / close` | CAD データの操作。`doc.list` は `modified` も返す |
| `doc.faces {doc}` | パートの面の形（平面の原点と法線、円筒の軸と半径。カーネルの正確な値） |
| `ui.settings {show_volume?}` | 表示の設定を変えて全部を返す。show_volume = 状態に体積を載せるか（既定 false。D66） |
| `ui.preferences {change?}` | 画面の設定（操作の説明を出すか、描画モードなど）を変えて全部を返す。null は消す。利用者ごとのファイルに残る（D176） |
| `agent.settings {provider?, api_key?, model?, base_url?, effort?, web_search?, max_steps?}` | AI の設定を変えて返す（キーは末尾だけ。D67）。`agent.*` はプラグインが受け持つ（9.5 節） |
| `agent.chat {text, images?, doc?}` / `agent.poll {since, wait?, talk?}` / `agent.stop` / `agent.reset` | AI に依頼（裏で動く）/ 経過のイベント（ロックの外で最大 wait 秒待つ。`talk` は会話の番号で、替わっていたら最初から返す）/ 止める / 新しい会話（D67） |
| `doc.demo {kind?}` | デモ部品を作る。kind = plate（板・ボス・穴・フィレット。既定）/ car（車。D63） |
| `doc.open {path}` | `.usda`（旧形式も可）を開く。アセンブリなら部品のパートも開く。`.stl / .3mf / .obj` は取り込んだパートにする（D71）。`.step / .stp` はパートかアセンブリにする（D89）。`warnings` = 読めなかったもの |
| `doc.export {doc, path, quality?}` | パート・アセンブリを STEP / STL / 3MF / OBJ / GLB / USDZ / cadscene に書き出す（拡張子で形式。quality = coarse / standard / fine）。戻り値 `{path, files, objects, triangles, movable}`（D71。`movable` は手で動かせる所の数で、cadscene だけ） |
| `asm.joints {doc}` | 「動かしてみる」の回転軸: 固定でない部品ごとに同心円の合致の相手の軸 `[{comp, origin, dir}]`（世界座標。CAD データは変えない。D70） |
| `ui.progress` | 開いている途中の進み具合 `{title, step, done, total}` か null（HTTP のロックの外。D69） |
| `appearance.set {doc, color, feature?/features?/face?/faces?}` | 外観（色 "#rrggbb"、仕上げを付けるなら "#rrggbb/metal" のように matte・gloss・metal・glass（D174）。null で解除）。対象なしはパート全体。面 > フィーチャー > パート（D69） |
| `doc.save {doc, path?}` | USD で保存。戻り値 `{path, saved（書いたファイル）}` |
| `doc.unsaved {doc?}` | 閉じる前に保存するか聞く CAD データ `[{doc, name, path, kind}]`（アセンブリ → 図面 → パートの順。作っただけの CAD データは入らない。D86） |
| `doc.dont_ask {docs}` | 「保存しない」とした CAD データ。次に変更するまで `doc.unsaved` に入れない（D86） |
| `recovery.list` / `recovery.restore` / `recovery.discard` | 前に保存されずに終わった CAD データ `[{time, name, path, kind}]` / 全部戻す（`{docs, notes}`）/ 捨てる（D114） |
| `ui.pick_path {mode: "open"\|"save", doc?, ext?}` | OS のファイルダイアログ（ext = usda / pdf / dxf / stl / 3mf / obj）。戻り値 `{path（取り消しは null）, available}`。出せない環境では `available=false` |
| `doc.import {doc, path}` | 開いているアセンブリに、ウォークスルーの配置（`.layout`）を読み込む（デスクトップ版だけ。D166）。戻り値 `{summary, notes}` |
| `ui.save_picture {path, png}` | 画面で描いた絵（base64 の PNG）をファイルに保存。戻り値 `{path}`（D165） |
| `doc.state {doc, mesh=true}` | CAD データの状態（下記） |
| `doc.mesh {doc, detail}` | 細かさを替えた表示メッシュ（detail = far / rough / fine。中身は `doc.state` の mesh と同じで、面・エッジの番号も同じ）。替えられない形は null（D161） |
| `feature.params {doc, id}` | 編集できる寸法（スケッチは寸法拘束、他は数値パラメータ）と式・状態 |
| `feature.dims {doc, id}` | 3D に出す寸法（D88）。dims = 自分の寸法（`feature.params` の params + 測っている 2 点 a・b。無いものは文字だけ）、sketches = 使っているスケッチ（plane・entities・値のある constraints） |
| `feature.edit {doc, id, key, value? , expr?}` | 数値か式で変更（式 "" で解除）。式の構文はその場で検査 |
| `feature.suppress / feature.rename` | 抑制・名前 |
| `feature.set {doc, id, key, value}` | 数値以外の設定（押し出し・回転の op: add/cut/new、押し出しの reverse） |
| `feature.delete {doc, id}` | 削除（Undo で戻せる） |
| `rollback.set {doc, index}` | ロールバックバー（null で最後まで） |
| `variable.set {doc, name, expr}` | グローバル変数（expr 空で削除） |
| `edit.undo / edit.redo` | Undo / Redo |
| `edit.group {doc, label?}` | ここから先の編集を Undo 1 回分にまとめる（`label` を省くと終わる。D103） |
| `doc.clear {doc}` | 中身を空にする（スクリプトでの作り直し用。Undo できる。D103） |

- 編集系は 1 回 = 1 トランザクションで、結果として `doc.state` を返す（UI は状態を持たない）
- 状態: `modified`（保存後に変更あり）, `unsaved`（閉じる前に聞くか。D86）, `tree`（id, name, type, state, message）, `rollback`, `variables`, `undo`/`redo`（次に戻す操作名）,
  `volume`, `mesh`
- `mesh`: `positions`(float32), `indices`(uint32), `face_of_triangle`(uint32), `face_names`（永続名）,
  `edges`(float32 の線分), `edge_of_segment`, `edge_names`, `edge_faces`（隣接 2 面の番号）, `bbox`, `closed`（隙間の無い立体で、三角形が外を向いているか。取り込んだメッシュは false）。配列は base64（リトルエンディアン）
- 失敗は `error.message`（日本語）。フィーチャーの失敗は例外ではなくツリーの状態（error）として返る

画面の共有（D182。利用者が画面のボタンで始めた間だけ）: `screen.look {path?}` = 利用者が見ている画面の PNG と、CAD データ・選んでいるもの。
`screen.share {on}`・`screen.wait {page, used}`・`screen.give {ask, png, about / error}` は画面のためのもの（`screen.rs`。説明に載せず、AI からは使わない）。`ws.rev` の `sharing` で、全部のウィンドウのボタンをそろえる。

写真（D181。パートだけ。引数の詳しい説明は `api/help.txt`、使い方は `docs/PHOTO.md`）:

| メソッド | 内容 |
|---|---|
| `photo.add {doc, path / from, name?, focal35?}` / `photo.delete {doc, id}` | 写真を付ける（`from` はほかのパートから、合わせた結果ごと写す）/ 外す |
| `photo.look {doc, id, flat?, plane?, offset?, box?, show?, model?, bright?, path?}` | 目盛・印・形の線を重ねた PNG。平面を渡すと、真正面から見た形に直す（目盛はスケッチの座標） |
| `photo.align {doc, id, points, plane?, offset?}` | 1 枚の写真を平面に合わせる（2 点、または 4 点以上） |
| `photo.match {doc, points}` | 2 枚以上の写真から、カメラと点の位置を求める |
| `photo.locate {doc, points, plane?, offset?}` | 写真の点をモデルの座標に直す |
| `photo.underlay {doc, id, shown?, plane?, offset?, opacity?, box?}` / `photo.data {doc, id}` | 下絵を出す・消す / 画像の中身（画面用） |

パートの状態の `photos`: `list`（写真。`fit` に合わせた結果）、`points`（点。`found` に `at`・`deviation`・`errors`・`doubtful`）、`error`（平均の差。画素）。

### 9.3.1 スケッチ編集と作成の API（api/sketch.rs、E2）
| メソッド | 内容 |
|---|---|
| `sketch.new {doc, plane}` | 新しいスケッチ（`{"plane": "Front"\|"Top"\|"Right"}` か `{"face": 面の永続名}`）を作って編集に入る |
| `sketch.begin {doc, id}` / `sketch.end {doc}` | 既存のスケッチの編集開始 / 終了 |
| `sketch.add {doc, kind, points, radius?, relations?}` | 点・線・矩形・円・円弧。点は `[u, v]` か既存の点 ID（共有＝一致）か `"ORIGIN"`（原点の固定点）。線はほぼ水平・垂直（誤差 1e-5×長さ以内）なら拘束を自動で付ける。円弧は描いた向きに関係なく反時計回りに直す。relations（線）: 作図中の推測 [[perpendicular|parallel|tangent, 相手], ...]（D61） |
| `sketch.constrain {doc, type, refs}` | 参照の順は自由。一致は相手に応じて 点-線上 / 点-円上 / 同心 に、固定は線なら両端に、水平・垂直は複数の線にまとめて付ける |
| `sketch.dimension {doc, refs, value?, type?, label?}` | スマート寸法（線→長さ、円→直径、円弧→半径、点と点→距離、点と線→距離、円と線→中心と線の距離、線と線→角度、円の中心どうし→距離）。`type`: 線・2 点（円は中心）に `hdistance` / `vdistance`、円に `radius`、平行な 2 線に `distance`。`label`: 文字の位置 |
| `sketch.add` の points | 各点は `[x, y]` / 既存の点 ID / `"ORIGIN"` / スナップ `{"mid": 線}`（中点拘束）・`{"on": 線か円, x, y}`（点-線上 / 点-円上）。点として使わない位置（円の半径）のスナップは座標だけ使う。矩形の角は、合わせた点をそのまま使う。kind に `crect`（中心, 角） |
| `sketch.mirror {doc, ids, axis?}` | ミラー。axis を省くと ids の中の作図線（1 本）が軸 |
| `sketch.pattern {doc, ids, kind, count, spacing?, angle?, total?, center?}` | 直線（linear: 間隔・向き°）/ 円形（circular: 角度°・中心 = 点 ID か [x, y]、既定は原点）のスケッチパターン（D61） |
| `sketch.add` の追加 | kind に `polyline`（点の列。`closed` 既定 true。点を共有する線。D67）/ `arc3`（始点, 終点, 通る点）/ `tarc`（端点の ID, 終点）/ `slot`（中心 1, 中心 2, 幅の点）/ `polygon`（中心, 頂点。`sides`）。`construction=true` で作図線。`dims`: 作る要素の寸法（線 `[長さ]`、円 `[直径]`、`rect`・`crect` は `[横, 縦]`。D101） |
| `sketch.fillet {doc, radius, l1, l2 \| point}` / `sketch.chamfer {doc, distance, distance2?, l1, l2 \| point}` | 角のフィレット / 面取り。線 2 本か、角の点で指定 |
| `sketch.offset {doc, ids, distance, x?, y?, reverse?}` | オフセット。(x, y) の側へ |
| `sketch.text {doc, id, text?, font?, height?, angle?, align?}`・`sketch.fonts {}` | 文字の要素を変える・使える書体の一覧（D105） |
| `sketch.extend {doc, id, x, y}` | 延長（(x, y) に近い端） |
| `feature.add` | type に `plane`（base, offset）/ `lpattern`（seeds, direction, spacing, count）/ `cpattern`（seeds, axis, count, angle）/ `mirror`（seeds, plane）、押し出しに `end` |
| `feature.set {doc, id, key, value, keep_view?}` | 数値以外の設定（選択肢・bool・参照・seeds・faces・edges）。keep_view = `view.rollback` の表示のまま変える（面・エッジを続けて選ぶとき。D87）。`feature.params` の `option_meta`（key, label, kind, value, choices）に従って UI が描く |
| `feature.move {doc, id, index}` | ツリーの中で移動 |
| `feature.reorder {doc, ids, before?}` | まとめて `before` の前（省くと最後）へ移動。並びは今の順のまま（D102） |
| `wire.state {doc, id}` / `wire.draw {doc, id, from, to, axis?, length?}` / `wire.box {doc, id, size, at?}` / `wire.measure {doc, id, between, axis?, value?, expr?}` / `wire.align {doc, id, line, axis}` / `wire.drag`・`wire.try_drag {doc, id, point, to}` / `wire.delete {doc, id, ids}` | 3D スケッチの点・線・寸法・自由度 / 線を引く / 箱の 12 本と 3 つの寸法 / 寸法を付ける（もう決まっていれば断る）/ 線の向き / 点を動かす（try は読むだけ）/ 消す（D170） |
| `frame.box {doc, size?}` / `frame.state {doc, id}` / `frame.set {doc, id, path?, section?, joints?, without?, own?}` / `frame.export {doc, id, path}` | 箱の線とフレームを一度に作る / 材・接続部・切断リスト・選べる断面 / 設定（渡したものを丸ごと置き換える。組めない設定は断る）/ 切断リストの CSV（D170） |
| `feature.add` の追加（面取り・シェル） | `chamfer`（edges, distance）/ `shell`（faces, thickness）。フィレット・面取りの edges は空の一覧でもよい（あとから `feature.set` で入れる。それまでエラーの状態。D87） |
| `view.rollback {doc, id?}` | 表示だけをフィーチャー id の直前まで巻き戻す（省略で解除）。参照を選び直すときに使う（D44）。保存・Undo の対象外。`feature.set` で自動的に解除 |
| `doc.state` の追加 | `planes`（標準平面と参照平面: ref, name, origin, x, y, normal）、ツリーの各項目に `op`（押し出し）・`seeds`（パターン） |
| `sketch.dim_label {doc, id, label}` | 寸法の文字の位置を変える（null で既定の位置） |
| `sketch.drag {doc, x, y, point? \| entity?, grab?, final}` | ドラッグ。点はその位置へ、線は掴んだ位置 `grab` からの移動量だけ平行移動、円・円弧は (x, y) を通る大きさに。途中は形だけ返し、final=true で 1 操作として Undo に記録 |
| `sketch.convert {doc, edges}` | エンティティ変換（3.2）。変換できないエッジは `warnings` に理由 |
| `sketch.delete / sketch.construction / sketch.trim / sketch.fillet` | 削除、作図線の切り替え、トリム、スケッチフィレット |
| `feature.add {doc, type, …}` | 押し出し（op: add / cut / common / new）、回転（作図線 1 本を軸に）、フィレット（エッジの永続名） |

- 編集中は表示用の一時ロールバック（`view_rollback`、保存・Undo の対象外）でスケッチの直後までに戻す
- `doc.state` の `sketch` に、平面の座標系・要素・拘束・求解結果（状態、自由度、冗長・矛盾、要素ごとの定義状態）・閉じた輪郭の数を載せる

### 9.3.2 アセンブリの API（api/assembly.rs、E4）
| メソッド | 内容 |
|---|---|
| `asm.new {name?}` | 新しいアセンブリ |
| `asm.add {doc, part \| path, position?}` | 開いているパート・アセンブリ（CAD データの ID）か、ファイル（開いて置く）を部品として置く。位置を省くと既存の部品の右隣。最初の部品は固定 |
| `asm.mate {doc, type, a, b, value? \| expr?, aligned?}` | 合致。a, b は `[部品 ID, 面の永続名]`。ロックは面の名前を問わない |
| `asm.edit {doc, id, value? \| expr?, flip?, suppressed?}` | 合致の値・式（空なら式をやめる）・向きの反転・抑制 |
| `asm.hide {doc, comps, value?}` / `asm.joints {doc}` | 部品を隠す・出す / 「動かしてみる」の動き `[{comp, origin, dir, slides}]` |
| `asm.place {doc, comp, shift?, axis?, angle?, about?}` / `asm.group {doc, comp}` | 部品の配置: 点 about の軸 axis（既定は Y）のまわりに angle 度回し、shift だけ動かす。合致でつながった部品もいっしょに動く / いっしょに動く部品 `comps` と、その中の固定の部品 `fixed`（D162） |
| `asm.interference {doc}` / `asm.copy {doc, comp, offset?}` / `asm.pattern {doc, comp, kind, ref? \| axis?, count, spacing, angle, flip}` | 干渉チェック（近似）・部品の複製・部品のパターン（種にロック。D56） |
| `asm.tape {doc, id?, stops, width?, thickness?}` / `asm.tape_try {…}` | プーリーに掛けたテープを作る・変える / 何も変えずに試す（D168）。stops = 通る順の円筒の面 `[{comp, face, side?, turns?, flip?, wound?}]`（両端がリール）。詳しくは `core/agentcad_tape/README.md` |
| `asm.tape_run {doc, id, by}` | テープ `id` を `by`（mm。負なら逆）だけ送った様子: 送れる範囲 `range`、両端の巻いた長さ `wound`、軸ごとの回転 `turns`、テープの形 `mesh`。CAD データは変えない（D169） |
| `asm.motion {doc, kind, parts, name?, axis?, flip?, min?, max?, speed?, force?, on?, latching?, lamps?, drives?, id?}` / `asm.motion_try {…}` | 手で動かすときの動きを付ける・変える（消すのは `asm.delete`）/ 軸だけを調べる `{origin, dir, error}`。状態の `motions` に、内容と軸（D173） |
| `asm.sequence {doc, steps}` / `asm.loose {doc, parts, density}` | 手順を入れ替える（空で無くす）/ 部品を自由にする（g/cm³。null で戻す）。状態の `sequence`・`loose`（D175） |
| `asm.mate_options {doc, a, b}` | 付けられる合致の種類と既定の種類、今の距離・角度（D51） |
| `asm.mate {…, pending: true}` / `asm.mate_set {doc, id, type, a, b, value?, expr?, aligned?}` / `asm.mate_cancel {doc, id}` | 合致の PropertyManager: 付けて見せる / 種類・値・整列を変える（Undo は作成とまとめて 1 つ）/ 取り消す（部品も元の位置へ） |
| `asm.fix {doc, comp, value}` / `asm.delete {doc, ids}` | 固定の切り替え / 部品・合致の削除（部品を消すと関係する合致も消える） |
| `asm.drag {doc, comp, position, final}` | 部品のドラッグ。途中は各部品の変換行列だけ返し、final で 1 操作として記録 |

- `doc.state`（アセンブリ）: `kind: "assembly"`, `components`（id, 元の CAD データと種類 `kind`, 固定, `hidden`, 位置, 変換行列（行優先 4×4）, 残りの自由度、テープなら `tape`: 通り道・長さ・巻き付き角など・`error`）,
  `mates`（種類, 参照, 値, 式 `expr` と `error`, 状態: ok / conflict / redundant / flipped / suppressed）, `solve`（状態・自由度）, `variables`, `parts`（部品の元の CAD データのメッシュ）,
  `part_docs`（部品にできるパートとアセンブリ）。状態を返すたびに解き直すので、パートを編集すると部品が追従する
- 保存: `.usda`（8 章）。パートを reference し、未保存・変更ありのパートも一緒に保存する
- `doc.list` は `kind`（part / assembly / drawing）と `uses`（直接使っている CAD データ）を返す
- `doc.close {doc, keep}`: keep（画面に出したままの CAD データ）を付けると、doc だけが使っていた部品も閉じ、ほかの CAD データが使っている間は doc も閉じない（D163）。`doc.unsaved` の keep も同じ

- ウィンドウ（D50）: RPC の params の `_client` はウィンドウの ID（サーバが取り除く）。`ws.rev {since, me, doc}` → `{rev, others, own, parts}`
  （since より後に自分以外が CAD データを変えたか。own = 画面の CAD データ doc そのもの、parts = doc が中で使っている部品。D163）。`ui.open_window {doc}` → `{opened}`（殻が開いたか。false ならブラウザが開く）。
- どのメソッドにも `_mesh: false` を付けられる: 返す状態のメッシュ（図面では各ビューの items・snaps・edges）を省く（続けて何度も呼ぶスクリプト用）

### 9.3.2 図面の API（api/drawing.rs、D60）
| メソッド | 内容 |
|---|---|
| `drw.new {model?, size?, landscape?, scale?, standard?}` | パートかアセンブリ model の図面を作る。model を省くと白紙（D115）（既定: A3 横、縮尺は自動、標準 3 面図）。アセンブリは部品を姿勢どおりに置いて投影し、エッジの名前は `<部品 ID>/<パートでの名前>`（D72） |
| `drw.sheet {doc, size?, landscape?, scale?, title?, number?, material?, author?, centers?}` | 用紙（A4〜A0）・向き・縮尺（"1:2" か [1, 2]）・名称・図番・材質・作成者、描いた円の中心マーク |
| `drw.view_add {doc, orient \| parent + side, x?, y?}` / `{doc, standard: true}` | モデルビュー / 投影図（side: right・left・up・down）/ 標準 3 面図。(x, y) = 図の中心 |
| `drw.view_add {doc, parent, side, section: {line: [[x, y], [x, y]], uncut?, hatch?}}` | 断面図（D92）。親の図の切断線を side の側から見る。座標は親の図の座標（モデルの mm）。uncut = 切らない部品の ID |
| `drw.view_add {doc, parent, detail: {center: [x, y], r}, x?, y?}` | 詳細図（D92）。親の図の円の中を拡大する |
| `drw.view_set {doc, id, x?, y?, scale?, hidden?, centers?, plane?, uncut?, hatch?, radius?}` | 位置・ビューの縮尺（null = シートの縮尺）・隠線・中心線の表示。断面図は plane = 切る位置・uncut・hatch = ハッチングの間隔（用紙の mm、既定 2.5、0 で描かない）、詳細図は radius。`view_add` の centers は、省くとパートの図面なら真 |
| `drw.dim_add {doc, view, a, b?, pos, dir?}` / `drw.dim_set {doc, id, pos}` | 寸法（a・b = `{src, hint}`。b なしで a が円なら直径・半径。`@vertex` は hint に近い端に付き、モデルが動いても同じ側の端のまま。D132）/ 文字の位置 |
| `drw.dim_text {doc, id, prefix?, suffix?, tolerance?}` | 寸法の値の前後の文字と公差 [上, 下]（[] で消す）。描いた寸法にも使う |
| `drw.note_add {doc, text, view?, pos?, h?, leader?}` / `drw.note_set {doc, id, text?, h?, leader?}` | 注記（自由な文字。室名など。D73）。view を省くと用紙に付く。leader = 引出線の先（`note_set` で null なら消す）。pos = 文字の中心（ビューの位置からの用紙の mm）、h = 文字の高さ（mm、既定 3.5）。寸法と同じ一覧（`dims`、kind = "note"）に入り、移動は `drw.dim_set`、削除は `drw.delete` |
| `drw.delete {doc, ids}` / `drw.export {doc, format: pdf \| dxf, path, scale: sheet \| model}` | 削除 / 書き出し |

`doc.state`（kind = "drawing"）: sheet（size・scale・width・height・items）、views（id・label・x・y・bbox・items・snaps・edges）、
dims（id・view・text・box・items）。items は描く要素（render.rs）で、ビュー・寸法のものはビューの位置からの相対座標。
components はアセンブリの部品の一覧（断面図で切らない部品を選ぶため）。

**用紙に直接描く（D115）**: `sketch.*` を図面の CAD データに使う（始める・終える操作は要らない）。座標は実寸の mm、原点は用紙の中央。
| メソッド | 内容 |
|---|---|
| `sketch.add {…, style?}` / `sketch.style {doc, ids, style}` | 線の種類: visible 外形線 / thin 細線 / hidden かくれ線 / center 中心線 / phantom 想像線。construction は印刷しない |
| `sketch.dim_set {doc, id, value}` | 描いた寸法の値を変える（形が変わる）。参照寸法（`driven`）は変えられない |
| `sketch.hatch {doc, id?, x?, y?, angle?, pitch?}` | (x, y) を囲む領域のハッチング。領域は毎回探し直すので、線を動かすと付いてくる |

状態には sketch（パートのスケッチと同じ形。拘束に driven・mark（前後の文字と公差）・look（紙に出る見た目）、hatches）と、
draft（origin = 原点の用紙の位置、k = 縮尺、items = 描く要素、marks = 中心マーク、centers）が入る。
保存は図面の定義の `draft` と `block`（表題欄）。パートのスケッチだけの操作（変換・外部参照・始める / 終える）は断る。

### 9.4 UI（app/web、外部ライブラリなし）
モジュール（D59）: core.js（土台）← evaluate.js・sketch_ui.js・props.js・windows.js ← asm_ui.js ← app.js。
import は下の層へだけ。上の層の関数は core.js の `ui` 表を通して呼ぶ（render・updateButtons・showPick など。app.js が登録）。
操作は一般的な 3D CAD に合わせる（D42・D46）。
- 小窓（D163）: 起動すると開く `desk.html` / `desk.js` が、CAD データごとの小窓（`index.html?doc=<ID>` の iframe）を並べる。タブ・重ねて表示・上下 / 左右に並べて表示・最大化・最小化・
  別のウィンドウに出す。小窓側のつなぎは `inner.js`、描画の共有は `gpu.js`。並びは sessionStorage に覚え、読み直すと戻る
- アセンブリの更新（D163）: 部品がほかの小窓で変わったら `app.stale`。戻ったとき（`windows.js` の `arrive`）に聞くか、設定 `asm_update`（ask / always / never）に従う
- ツールバーは `overflow` を付けない（付けるとドロップダウンのメニューが切れる。WebView2 で起きた）
- ツールバー（D53。`toolbar.js` が組み立てる）: 標準ツールバー（新規 ▾・開く・保存・元に戻す・やり直し・再構築・CAD データ・別ウィンドウ・右端にヘルプ ▾。アイコンだけ）、
  CommandManager（タブ: フィーチャー = 押し出し・回転・カット・スイープ・ロフト・穴ウィザード・フィレット / 面取り・シェル / リブ・抜き勾配・直線パターン / 円形パターン・ミラー・参照平面・3D スケッチ・フレーム（D170）、
  スケッチ = スケッチ（中は終了）・スマート寸法・作図ツール・スケッチのフィレット / 面取り・エンティティ変換・オフセット・トリム・延長・ミラー・直線 / 円形スケッチパターン（D61）、
  アセンブリ = 部品の挿入・合致）。スケッチを始める / 終えるとタブが切り替わる。表示はヘッドアップ ツールバー
  （3D ビューの上の中央: 選択フィルタ ▾・全体表示・正対・断面表示（D62）・表示方向 ▾・表示スタイル ▾・透視）。評価のタブ = 計測・質量特性（D55、select.js）
- 写真（D181。`photo.js`）: スケッチのタブの「写真」で、3D ビューの上にパネルを開く。点をクリックして座標を入れ、平面に合わせるか、写真どうしで合わせる。合わない点は赤。
  下絵は 3D の形より先に描く（形に隠れる）。「形を写真に重ねて見る」は `photo.look` の絵を出す
- 画面の共有（D182。`share.js`）: 標準ツールバーの「AI と画面を共有」。押している間だけ点き、AI が画面を見られる。起動するとオフ。絵はいちばん外側の画面（小窓を並べた画面か、単独の画面）が作る
- ヘルプ ▾（D176）: 「操作の説明を表示」を外すと、右のパネルなどの操作の説明（`class="howto"`）が消える。値・状態・注意は残る
- 画面の設定（D176）: 利用者ごとのデータのフォルダの `preferences.json`（回復用の保存の隣。環境変数 `AGENTCAD_PREFERENCES` で変えられる）。スクリプトから起動したときは残さない
- 左: フィーチャーツリー。原点、基準面（正面 / 平面 / 右側面）、フィーチャー（状態の色・アイコン、エラー文）、ロールバックバー、グローバル変数
  - 平面をクリックで選ぶと 3D に半透明の四角で出る。選んで「スケッチ」でその平面に描く（ダブルクリックでも）
  - 右クリックメニュー: スケッチを編集 / フィーチャーを編集 / 名前を変更（F2）/ 抑制 / ここまでロールバック / 上へ・下へ移動 / 削除（Del）
- 中央: 3D ビュー（自作 WebGL2）
  - 投影: 平行投影が既定（透視に切り替え可）。左下に座標軸（トライアド）
  - マウス: 中ドラッグ = 回転、Ctrl+中ドラッグ・右ドラッグ・Shift+左ドラッグ = パン、Shift+中ドラッグ = ズーム、
    ホイール = カーソルの位置を中心にズーム、何もない所の左ドラッグ = 回転、右クリック = メニュー
  - 表示方向: Ctrl+1〜7（正面・背面・左・右・平面・底面・等角）、Ctrl+8 = 正対（選んだ面・平面、スケッチ中はスケッチ平面）。
    矢印キー = 15° 回転（Shift で 90°）、Z / Shift+Z = 縮小 / 拡大、F = 全体表示。視点はなめらかに動く
  - 表示スタイル: エッジ付きシェーディング / シェーディング / 隠線なし / ワイヤーフレーム
  - 簡易レンダリング（表示スタイルの 1 つ。D165）: 柔らかい光と影で描き、視点を止めると仕上がる。影は「影を付ける」で外せる。「輪郭線」で、外形・手前と奥の境目・折れ目・部品の境目に線を引く（なし・細い・普通・太い・極太か、0.1 画素刻みの数値。既定は「普通」= 0.5 画素。D167）。どちらも画面の設定に覚える。「レンダリング画像を保存…」で、今の視点を画面の 2 倍の細かさ（長い辺は 4096 画素まで）の PNG にする
  - 描画モード（表示スタイルのメニューの下。D161）: 自動 / 品質優先 / 速度優先。選んだものは画面の設定に覚える
  - 面・エッジにカーソルを置くと強調し、ステータスバーに名前と大きさ（面積・長さ。選択中のエッジは合計）を出す。
    面をクリックすると、その面を作ったフィーチャーをツリーで選ぶ。エッジは近く（6px 以内）をクリック、Ctrl で複数
  - 右クリック（面の上）: この面にスケッチ / 正対 / 参照平面を作成 / フィーチャーを編集 / フィレット（エッジ選択中）/ 表示方向
- 右: プロパティ（一般的な 3D CAD の PropertyManager に当たる）
  - 寸法の数値と式、数値以外の設定（押し出し状態、操作、反転、基準の平面、方向、回転軸、ミラーの平面、シェルの取り除く面）、抑制、ロールバック、削除
  - シェルの取り除く面: 一覧（× で外す）+「面を選ぶ」で 3D の面をクリックするたびに足す / 外す（Esc で終了）
  - 作ったばかりのフィーチャーには ✓ OK（Enter）/ ✗ キャンセル（Esc = 作ったフィーチャーを削除）を出す。
    ほかのものを選んだり 3D をクリックしたりすると確定したことにする
  - 平面・方向・軸は、一覧から選ぶか「面を選ぶ / エッジを選ぶ」で 3D をクリックして指定する。
    選ぶ間は、そのフィーチャーの直前の形を表示する（`view.rollback`。後のフィーチャーで面の名前が変わるため）
- スケッチの開始: 面か平面を選んで「スケッチ」→ そこにすぐ描ける。何も選んでいなければ平面を選ぶメニュー
- パターン・ミラー: 元にする押し出し・カット・回転をツリーで選んでボタンを押す。エッジ（1 本）を選んであれば向き・軸に、
  平面を選んであればミラーの平面に使う。省いたときの既定は、元のスケッチ平面の x 方向 / 法線に近い世界の軸、ミラーは右側面
- キー: Ctrl+Z / Ctrl+Y / Ctrl+S（保存）/ Ctrl+Shift+S / Ctrl+O（開く）/ Ctrl+B（再構築）/ F2 / Del / Enter / Esc
  - S = ショートカットバー（カーソルの近く）、Enter = 確定。確定するものが無ければ直前のコマンドの繰り返し、スペース = 表示方向のメニュー（D101）
- ツリー: スケッチは最初に使うフィーチャーの下に折りたたむ（▸ で開く）。行のドラッグで順番を入れ替える（スケッチごと。D102）
- 保存・開く: OS のファイルダイアログ（`ui.pick_path`）。出せない環境では画面内のパスの入力欄。保存先が未定か旧形式なら聞く。
  題名に変更ありの印（*）、未保存なら「（未保存）」
- 書き出し（D71）: 保存の横の ▾ のメニュー（名前を付けて保存・STEP / STL / 3MF / GLB / OBJ / USDZ / cadscene で書き出し・細かさ）。細かさは選んだものを覚える
  （画面の設定）。開くのダイアログはメッシュのファイルも選べる
- 押し出し・カット・回転の対象: 編集中のスケッチ → ツリーで選択中のスケッチ → ツリー末尾の未使用スケッチ（編集中のまま押せる）
- スケッチ編集（app/web/sketch.js。寸法の形は sketch_dims.js、ツールの表と下描きは sketch_tools.js）
  - 平面に正対し、2D オーバーレイに描く。色は定義状態（青=未定義、黒=完全定義、赤=過剰・矛盾）、作図線は破線
  - ツール: 選択(S) / 線(L、連続。Esc・ダブルクリック・既存の点で終了) / 矩形(R) / 円(C、中心→半径) /
    円弧(A、中心→始点→終点) / 点(P) / 寸法(D、1 つ目→2 つ目か何もない所) / トリム(T)
  - スナップ: 既存の点、原点、水平・垂直（3° 以内）、線の中点、線上、円上（確定すると 中点 / 一致 の拘束が付く。カーソルに種類を表示）
  - 中心矩形（中心→角）。ミラー: 軸の作図線を含めて選び、右パネルの「ミラー」
  - 範囲選択: 何もない所からドラッグ。左→右は枠に完全に入ったもの、右→左（破線の緑の枠）はかかったものも。Ctrl で追加
  - 選択: クリック、Ctrl+クリックで追加。ドラッグで動かす（点はその位置へ、線は平行移動、円・円弧は大きさ。
    ドラッグ中は求解だけ、離したら記録）。拘束で動けない方向には動かない
  - スマート寸法（一般的な 3D CAD と同じ流れ）: 要素をクリック（2 つまで）→ 寸法がカーソルについてくる → 何もない所をクリックして置く
    → 値の入力欄。線・2 点は置く位置で変わる（両端の x の範囲内で上下 → 水平、y の範囲内で左右 → 垂直、それ以外 → 平行）。
    円は直径（⌀）、円弧は半径（R）。平行な 2 線は間隔、交わる 2 線は角度
  - 寸法の表示: 補助線・寸法線・矢印・文字。文字はドラッグで移動、ダブルクリックで値を編集（`=` で始めると式）
  - ツール（下段のツールバー）: 選択、線、中心線、矩形、中心矩形、円、円弧、3 点円弧、正接円弧、スロット、多角形、点、寸法、
    トリム、延長、フィレット、面取り、オフセット、エンティティ変換。使い方はステータスバーに出る
  - 原点（赤い点）も選択・寸法・拘束の相手にできる。スケッチに原点の固定点がまだ無いときは、UI は仮の "ORIGIN" を送り、
    サーバが原点の固定点を作って使う（`_resolve_origin`）。範囲選択では原点を選ばない
  - 右パネルの選択欄: 何も選んでいないときは拘束・寸法の付け方。選ぶと、その組み合わせに付けられる拘束のボタンだけ
    （`applicableConstraints`）と、寸法を付けられるなら「寸法を付ける (D)」。先に選んでから D でも寸法になる（一般的な 3D CAD と同じ）
  - フィレット・面取り・オフセット・多角形は、ツールを選んだときに値（半径・距離・辺の数）を聞く。
    フィレット・面取りは角の点（か線 2 本）をクリック、オフセットは要素をクリックして選び、オフセットする側をクリック
  - 右上に「スケッチ終了」と拘束記号の切り替え。右クリックでメニュー（選択 / 寸法 / 線 / 作図線 / 削除 / 正対 / スケッチ終了）
  - トリム・延長・オフセットのクリックは、点や拘束記号ではなく線・円を拾う
  - エンティティ変換: 選択ツールでモデルのエッジ（クリック）や面（その面のエッジ全部）を選び、ツールバーの「エンティティ変換」。
    作った要素は黒（完全定義）、拘束一覧に「エッジ上」
  - 拘束記号（H, V, ∥, ⊡ など）の表示切り替え
  - 右パネル: 定義状態と自由度、拘束ボタン、作図線・削除、拘束と寸法の一覧（矛盾・冗長を赤で表示、× で削除）
- CAD データ: ツールバーの選択欄で開いている CAD データ（パート / アセンブリ）を切り替え。新規パート・新規アセンブリ
- アセンブリ（app/web/asm.js）
  - 部品のメッシュに変換をかけて 1 つにまとめて表示（面番号 → [部品, 面の永続名]）
  - 左: 部品（固定 / 自由度、隠す・出す、固定の切り替え、削除）、部品を追加（開いている CAD データかファイル）、合致の一覧（状態、値か式の変更、向きの反転、抑制、削除）、グローバル変数
  - Tab でカーソルの下の部品を隠し、Shift+Tab で全部出す（D112）。「動かしてみる」はドラッグで回転か直線（Alt で別の動き。D111）
  - 動きの設定（D173）: 扉・引き出し・ボタンを足し、動く部品と軸の面を 3D で選ぶ。一覧のつまみ・ボタンで試せる（画面の中だけ。終わると元の姿勢）。軸は橙の線・矢印
    同じパネルに、手順（足す・並べ替える・値を変える。コインの残りを映す面は 3D で選ぶ）と自由な部品（3D でクリックし、密度を入れる）の欄（D175）。画面の試しでは手順と物理は動かない
  - 面をクリックで選択（2 つまで。別々の部品）→ 右パネルの合致ボタン。距離・角度は値の欄から
  - 配置モード（D162）: 部品を選ぶとピボットに矢印と輪が出る。部品かピボットの丸をドラッグ = 床・台・壁に沿って置く、矢印 = 軸に沿って動かす、輪 = 回す（15° きざみ）、
    R / Shift+R = 90° 回す、Alt = スナップなし、Esc = やめる、Enter = 終了。右のパネルで位置の数値・ピボットの場所・きざみ・下に載せる
  - 部品の面を左ドラッグで部品を動かす（視線に垂直な平面内で引っ張り、合致で許される方向にだけ動く）。固定部品は動かない
  - 何もない所の左ドラッグで回転
- 確認: `scripts/ui_smoke.py`（ヘッドレス Chrome で操作して画面を撮る。開発用）

### 9.4 デスクトップ用の殻（app/src-tauri、T）
Tauri 2。本体（`agentcad_app`）のサーバを同じプロセスの中で動かし、ウィンドウに `http://127.0.0.1:<空いているポート>/desk.html` を出す。
UI と本体の間には入らない（IPC・Tauri のプラグイン・capability を使わない。D41・D100）。
- 起動: 引数（`--demo` など）はブラウザ版と同じ。本体を始められなければ、起動画面（`dist/index.html`、実行ファイルに埋め込み）に理由を出す
- 終了: ウィンドウをすべて閉じると、本体もプラグインも終わる
- 閉じる前の確認（D86）: `src/close.rs`。未保存の変更があれば画面が聞く
- 開発・ビルド: `app/package.json` の tauri-cli（`pnpm tauri dev` / `pnpm tauri build`）。`build.devUrl` は無く、
  起動画面は `frontendDist`（`./dist`）。アイコン `icons/icon.ico`（BMP 形式の ico。Windows のリソースに必要）。インストーラは作らない（`bundle.active: false`）
- ファイルダイアログ（api/dialogs.rs）: 本体が OS のダイアログを出す（D40）。ブラウザでも同じに動く
- CAD データを別のウィンドウに出す（D50・D163）: `ui.open_window` で `http://127.0.0.1:<p>/?doc=<ID>` のウィンドウ（ラベル `doc-<ID>`）を作る。あれば前に出す

### 9.5 プラグイン（plugins/、D98）
本体に機能を足す、別のプロセスのプログラム。`plugins/<ID>/plugin.json` に `name`・`command`（`{python}` は使う Python）・
`methods`（受け持つ API のメソッド）・`panel`（画面に足す JavaScript。`web/` の中のファイル）を書く。
- 受け持つメソッドが初めて呼ばれたときに起動する。使わなければ Python は要らない
- 本体は標準入力に 1 行 1 つの依頼 `{"id", "method", "params"}` を書き、プラグインは標準出力に 1 行 1 つの返事 `{"id", "result"}` か
  `{"id", "error": {"message"}}` を書く（順は問わない）。標準入力が閉じたら終わる
- CAD の操作は画面と同じ API で行う（環境変数 `AGENTCAD_URL` の `/rpc`）
- 使う Python: 環境変数 `AGENTCAD_PYTHON` → `<ルート>/agentcad.config.json` の `python` → PATH の `python`
- `plugins/ai`: AI アシスタント（D67）

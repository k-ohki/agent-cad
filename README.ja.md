# AgentCAD

[English](README.md) | **日本語**

フィーチャーベースのパラメトリック 3D CAD。スケッチからアセンブリ、図面、データの書き出しまでをローカル環境で完結。

- **自前の中核**：拘束ソルバ、フィーチャーツリー、アセンブリ合致、形状カーネル（BRep）
- **本体**：Rust 製、実行ファイル 1 つ
- **画面**：WebGL2 による自作 UI（外部ライブラリなし）。ブラウザ版と Tauri のデスクトップ版
- **保存形式**：OpenUSD（`.usda`）
- **AI アシスタント**：自然言語によるモデリング（Claude、OpenAI 互換 API）
- **対応環境**：Windows、macOS

> 個人開発の実験的プロジェクト。完成度は低く、更新・不具合修正・Issue や Pull Request への対応は保証なし。利用は自己責任、非商用限定。

## 目次
[機能](#機能) ・ [作例](#作例) ・ [導入](#導入) ・ [操作一覧](#操作一覧) ・ [AI アシスタント](#ai-アシスタント) ・ [ファイル形式](#ファイル形式) ・ [開発](#開発) ・ [謝辞](#謝辞) ・ [ライセンス](#ライセンス)

## 機能

### スケッチ
線・円・円弧・矩形・多角形・スロット・スプライン・楕円・文字。幾何拘束と寸法拘束、作図中の推測線とスナップ、トリム・オフセット・ミラー・パターン。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_sketch.webp"><img src="docs/images/thumbs/basic_sketch.webp" width="400" loading="lazy" alt="スマート寸法：要素のクリックで寸法を配置。値または =14 * 2 などの式を入力"></a><br><b>スマート寸法</b><br>要素のクリックで寸法を配置。値または <code>=14 * 2</code> などの式を入力</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_sketch.webp"><img src="docs/images/thumbs/watch_sketch.webp" width="400" loading="lazy" alt="拘束と自由度：拘束の一覧と残り自由度の表示（ガンギ車の歯形）"></a><br><b>拘束と自由度</b><br>拘束の一覧と残り自由度の表示（ガンギ車の歯形）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_sketch.webp"><img src="docs/images/thumbs/gearbox_sketch.webp" width="400" loading="lazy" alt="面上のスケッチ：モデルの面を基準にした作図（内歯車のインボリュート歯形）"></a><br><b>面上のスケッチ</b><br>モデルの面を基準にした作図（内歯車のインボリュート歯形）</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_text.webp"><img src="docs/images/thumbs/jet_text.webp" width="400" loading="lazy" alt="モデルに重ねた作図：尾翼の番号の輪郭"></a><br><b>モデルに重ねた作図</b><br>尾翼の番号の輪郭</td>
</tr>
</table>

**制限**：単位は mm のみ。矛盾した拘束は表示のみで、自動修正なし。エッジの変換は直線・円・円弧のみ。文字の形は PC のフォントに依存。

### フィーチャー
押し出し・カット・回転・スイープ・ロフト・穴ウィザード・フィレット・面取り・シェル・リブ・抜き勾配・共通部分・参照平面・直線 / 円形パターン・ミラー・3D スケッチ・フレーム。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_gear.webp"><img src="docs/images/thumbs/orrery_gear.webp" width="400" loading="lazy" alt="押し出し：輪郭への厚み付け（歯車）"></a><br><b>押し出し</b><br>輪郭への厚み付け（歯車）</td>
<td valign="top" width="50%"><a href="docs/images/features/orrery_revolve.webp"><img src="docs/images/thumbs/orrery_revolve.webp" width="400" loading="lazy" alt="回転：断面 1 つからの回転体（台座）"></a><br><b>回転</b><br>断面 1 つからの回転体（台座）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/engine_sweep.webp"><img src="docs/images/thumbs/engine_sweep.webp" width="400" loading="lazy" alt="スイープ：経路に沿った断面（排気管）"></a><br><b>スイープ</b><br>経路に沿った断面（排気管）</td>
<td valign="top" width="50%"><a href="docs/images/features/car_loft.webp"><img src="docs/images/thumbs/car_loft.webp" width="400" loading="lazy" alt="ロフト：20 断面をつないだ車体（作成直前までロールバックした状態）"></a><br><b>ロフト</b><br>20 断面をつないだ車体（作成直前までロールバックした状態）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_hole.webp"><img src="docs/images/thumbs/basic_hole.webp" width="400" loading="lazy" alt="穴ウィザード：ザグリ・皿・キリ・ねじ下穴。M2〜M20"></a><br><b>穴ウィザード</b><br>ザグリ・皿・キリ・ねじ下穴。M2〜M20</td>
<td valign="top" width="50%"><a href="docs/images/features/basic_shell.webp"><img src="docs/images/thumbs/basic_shell.webp" width="400" loading="lazy" alt="シェル：取り除く面と厚さの指定による薄肉化"></a><br><b>シェル</b><br>取り除く面と厚さの指定による薄肉化</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_fillet.webp"><img src="docs/images/thumbs/piano_fillet.webp" width="400" loading="lazy" alt="フィレット：対象エッジと半径の一覧編集"></a><br><b>フィレット</b><br>対象エッジと半径の一覧編集</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_pattern.webp"><img src="docs/images/thumbs/engine_pattern.webp" width="400" loading="lazy" alt="円形パターン：軸まわりの等間隔配置（シリンダー穴 9 個）"></a><br><b>円形パターン</b><br>軸まわりの等間隔配置（シリンダー穴 9 個）</td>
</tr>
</table>

**制限**：可変半径フィレット、ガイドカーブ、らせん、ねじ山、板金、溶接ビード、サーフェスは非対応。パターンとミラーの対象は押し出し・カット・回転のみ。複雑な角の丸みなど、一部の形状は作成不可（[一覧](docs/PLAN.md#71-自前のカーネルの弱い所宿題)）。

### 写真に合わせたモデリング
実物の写真（JPEG・PNG）の位置を合わせ、下絵・寸法の読み取り・出来上がりの確認に使う機能。平面 1 つなら写真 1 枚と 2〜4 点、立体なら 2 枚以上と共通の点 8 つ以上。点ごとのずれと誤差の表示。寸法が不明でも、比は再現可能。AI への依頼にも対応（[使い方](docs/PHOTO.md)）。

**制限**：輪郭の自動抽出、写真からの自動の立体化、共通の点の自動検出はなし。下絵が正しいのは選んだ平面の上のみ。HEIC は非対応。AI が写真を見るときは、設定した AI のサービスに画像を送信。

### アルミフレーム
箱の 12 本の辺、作った立体の辺、または 3D スケッチの線に断面を当てはめ、接続部ごとに切り方を選ぶフィーチャー。L 形の金具と、切断リストの CSV 書き出し付き。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/frame_box.webp"><img src="docs/images/thumbs/frame_box.webp" width="400" loading="lazy" alt="1. 箱：「フレーム」のボタンで、12 本の辺に材。幅・高さ・奥行は寸法で変更"></a><br><b>1. 箱</b><br>「フレーム」のボタンで、12 本の辺に材。幅・高さ・奥行は寸法で変更</td>
<td valign="top" width="50%"><a href="docs/images/features/frame_lines.webp"><img src="docs/images/thumbs/frame_lines.webp" width="400" loading="lazy" alt="2. 線の追加：箱にない材を 3D スケッチに描画。支柱の途中から引く筋交い"></a><br><b>2. 線の追加</b><br>箱にない材を 3D スケッチに描画。支柱の途中から引く筋交い</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/frame_joint.webp"><img src="docs/images/thumbs/frame_joint.webp" width="400" loading="lazy" alt="3. 接続部の選択：橙は通す材、青の矢印は突き当てる材と向き"></a><br><b>3. 接続部の選択</b><br>橙は通す材、青の矢印は突き当てる材と向き</td>
<td valign="top" width="50%"><a href="docs/images/features/frame_miter.webp"><img src="docs/images/thumbs/frame_miter.webp" width="400" loading="lazy" alt="45° の留め：右上・右下・左下は留め、左上は突き当て"></a><br><b>45° の留め</b><br>右上・右下・左下は留め、左上は突き当て</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/frame_swap.webp"><img src="docs/images/thumbs/frame_swap.webp" width="400" loading="lazy" alt="断面の差し替え：同じ線に 30×30・40×80・角パイプ 50×50"></a><br><b>断面の差し替え</b><br>同じ線に 30×30・40×80・角パイプ 50×50</td>
<td valign="top" width="50%"><a href="docs/images/features/frame_solid.webp"><img src="docs/images/thumbs/frame_solid.webp" width="400" loading="lazy" alt="立体の辺：押し出しで作った立体と、その辺への材。立体の寸法の変更に材が追従"></a><br><b>立体の辺</b><br>押し出しで作った立体と、その辺への材。立体の寸法の変更に材が追従</td>
</tr>
</table>

- **線**：箱への線の追加・削除と、斜めの線に対応。寸法には式と変数を使用可。平面のスケッチの直線も使用可
- **立体の辺**：押し出しなどで作った立体の、まっすぐな辺すべてに材。立体はフレームに置き換わり、寸法や形の変更に材が追従。不要な辺は 1 本ずつ除外
- **接続部**：角の丸印のクリックで、先に通す材、突き当て、45° の留めを選択。斜めの材の端は相手の面に沿って切断
- **標準の断面**：溝付きアルミ 30×30・30×60（溝 8）、20×20・20×40（溝 6）、40×40・40×80（溝 10）、角パイプ 30×30・50×50、角棒 30×30。ほかに同じパートのスケッチ
- **差し替え**：全体または 1 本ごと。長さと切り口は自動で更新、取り付けた部品の合致は維持

**制限**：線は材の中心で、外形は断面の分だけ外側。曲がった材、パネル、扉、ボルト、アジャスタ、キャスター、溶接ビードは非対応。金具は直角の接続部に付く L 形の 1 種類。立体の曲がった辺には材なし（本数を警告に表示）。たわみ・強度の計算なし。断面と金具は特定メーカーの製品ではない一般的な寸法で、発注前に実際の材の図面との照合が必要。

### 編集
寸法・式・グローバル変数による形状変更、履歴の並べ替え、抑制、ロールバック、元に戻す / やり直し。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_dims.webp"><img src="docs/images/thumbs/rocket_dims.webp" width="400" loading="lazy" alt="3D 上の寸法編集：フィーチャーのダブルクリックで寸法を表示"></a><br><b>3D 上の寸法編集</b><br>フィーチャーのダブルクリックで寸法を表示</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_rollback.webp"><img src="docs/images/thumbs/watch_rollback.webp" width="400" loading="lazy" alt="ロールバック：履歴の途中の形状の表示と編集"></a><br><b>ロールバック</b><br>履歴の途中の形状の表示と編集</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_face.webp"><img src="docs/images/thumbs/robot_face.webp" width="400" loading="lazy" alt="右クリックメニュー：面からのスケッチ・参照平面・編集・外観"></a><br><b>右クリックメニュー</b><br>面からのスケッチ・参照平面・編集・外観</td>
<td valign="top" width="50%"><a href="docs/images/features/car_appearance.webp"><img src="docs/images/thumbs/car_appearance.webp" width="400" loading="lazy" alt="外観：フィーチャー・面・パート単位の色"></a><br><b>外観</b><br>フィーチャー・面・パート単位の色</td>
</tr>
</table>

**制限**：矢印のドラッグによる寸法変更、コンフィギュレーション、質感や模様の設定は非対応。

### アセンブリ
合致 8 種（一致・距離・平行・直角・角度・同心・正接・ロック）、サブアセンブリ、部品のパターン、部品の配置、動作の確認。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_mate.webp"><img src="docs/images/thumbs/piano_mate.webp" width="400" loading="lazy" alt="合致と式：角度に式 =open を使った大屋根の開閉"></a><br><b>合致と式</b><br>角度に式 <code>=open</code> を使った大屋根の開閉</td>
<td valign="top" width="50%"><a href="docs/images/features/robot_drag.webp"><img src="docs/images/thumbs/robot_drag.webp" width="400" loading="lazy" alt="ドラッグ：合致で許された向きだけの移動"></a><br><b>ドラッグ</b><br>合致で許された向きだけの移動</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_variable.webp"><img src="docs/images/thumbs/car_variable.webp" width="400" loading="lazy" alt="グローバル変数：steer による前輪の操舵角"></a><br><b>グローバル変数</b><br><code>steer</code> による前輪の操舵角</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_motion.webp"><img src="docs/images/thumbs/engine_motion.webp" width="400" loading="lazy" alt="動かしてみる：ピストンのドラッグによるクランクと全気筒の連動"></a><br><b>動かしてみる</b><br>ピストンのドラッグによるクランクと全気筒の連動</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_subassembly.webp"><img src="docs/images/thumbs/piano_subassembly.webp" width="400" loading="lazy" alt="サブアセンブリ：アクションと鍵盤の組み込み"></a><br><b>サブアセンブリ</b><br>アクションと鍵盤の組み込み</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_hide.webp"><img src="docs/images/thumbs/watch_hide.webp" width="400" loading="lazy" alt="部品の非表示：受け板 2 枚を隠した輪列の表示"></a><br><b>部品の非表示</b><br>受け板 2 枚を隠した輪列の表示</td>
</tr>
</table>

**配置**：合致を使わない部品の位置決め。床・壁・台・隣の部品への吸着、90° / 15° 単位の回転、周囲とのすき間の表示。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_before.png"><img src="docs/images/thumbs/unit_ui_layout_before.webp" width="400" loading="lazy" alt="配置前：断面表示で手前の壁を切った 4LDK"></a><br><b>配置前</b><br>断面表示で手前の壁を切った 4LDK</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_wall.png"><img src="docs/images/thumbs/unit_ui_layout_wall.webp" width="400" loading="lazy" alt="壁への吸着：テレビ台の壁付け"></a><br><b>壁への吸着</b><br>テレビ台の壁付け</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_gap.png"><img src="docs/images/thumbs/unit_ui_layout_gap.webp" width="400" loading="lazy" alt="すき間の表示：周囲との距離を mm で表示"></a><br><b>すき間の表示</b><br>周囲との距離を mm で表示</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_done.png"><img src="docs/images/thumbs/unit_ui_layout_done.webp" width="400" loading="lazy" alt="配置後：家具 11 点の配置例"></a><br><b>配置後</b><br>家具 11 点の配置例</td>
</tr>
</table>

配置の手順（`Data/Unit/Layout_asm.usda`）：

1. 「断面表示」で「正面」、「距離」-190 を指定し、手前の壁を非表示
2. 「配置」を選択し、家具をドラッグ
3. R キーで 90° 回転、輪のハンドルで 15° 単位の回転、矢印で 1 方向の移動
4. Ctrl+Z で 1 手ずつ取り消し

**テープ**：リール・プーリーの円筒面を通る順に選択し、薄いテープを掛ける機能。平行でない軸でのひねり、ドラムへのらせん巻きに対応。プーリーの移動への追従、長さ・巻き付き角・巻き径・中央からのずれの表示。テープ送りに合わせたリール・プーリーの回転、巻き径の変化、各軸の回転数の表示。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/tape_twist.webp"><img src="docs/images/thumbs/tape_twist.webp" width="400" loading="lazy" alt="ひねり：90° 向きの違う軸へのテープ掛け。通る順・回る向き・巻いた長さの編集"></a><br><b>ひねり</b><br>90° 向きの違う軸へのテープ掛け。通る順・回る向き・巻いた長さの編集</td>
<td valign="top" width="50%"><a href="docs/images/features/tape_helix.webp"><img src="docs/images/thumbs/tape_helix.webp" width="400" loading="lazy" alt="らせん巻き：ドラムに 3 周余分に巻いた例（簡易レンダリング）"></a><br><b>らせん巻き</b><br>ドラムに 3 周余分に巻いた例（簡易レンダリング）</td>
</tr>
</table>

**制限**：ギア・カム・可動範囲の合致は非対応。サブアセンブリ内の部品は固定。動作の確認に衝突判定・力の計算なし。配置は 1 部品ずつ。テープは張力・たるみ・蛇行の計算なし。輪になったベルトと、テープを含むアセンブリの STEP 書き出しは非対応。

### ウォークスルー
部屋・建物のアセンブリを、室内を歩ける 1 つの exe に書き出す機能。Windows のデスクトップ版のみ。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/walk_room.webp"><img src="docs/images/thumbs/walk_room.webp" width="400" loading="lazy" alt="室内：人の目の高さからの表示"></a><br><b>室内</b><br>人の目の高さからの表示</td>
<td valign="top" width="50%"><a href="docs/images/features/walk_over.webp"><img src="docs/images/thumbs/walk_over.webp" width="400" loading="lazy" alt="見取り図：家具の選択と移動"></a><br><b>見取り図</b><br>家具の選択と移動</td>
</tr>
</table>

- **書き出し**：保存ボタン右の ▾ →「ウォークスルー（exe）で書き出し…」。実行する PC に AgentCAD は不要
- **移動**：W A S D で歩行、ドラッグで視点の回転、Tab で見取り図との切り替え。ドアは接近で開閉
- **家具の移動**：クリックで選択、ドラッグで移動、R で 15°・T で 90° 回転、C で複製、Delete で片付け。配置は 3 案まで保存
- **配置の受け取り**：「配置を保存…」で作成したファイル（.layout）を、保存ボタン右の ▾ →「ウォークスルーの配置を読み込む…」で元のアセンブリに反映
- **例**：`Data/Unit/Layout_asm.usda`（4LDK と家具 12 点）
- **決まり**：固定していない部品が家具、ドア・ガラス・照明・床材はフィーチャー名で判別（[詳細](walk/README.md)）

**制限**：光は書き出し時の計算で固定。日光・家具の影の移動・鏡の像なし。家具どうしの重なりは許容。署名なしのため、別の PC では SmartScreen の警告が出る場合あり。

### 評価と表示
断面表示、干渉チェック、計測、質量特性、表示スタイル、簡易レンダリング、描画モード。

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/jet_section.webp"><img src="docs/images/thumbs/jet_section.webp" width="400" loading="lazy" alt="断面表示：数値またはハンドルによる位置と向きの指定"></a><br><b>断面表示</b><br>数値またはハンドルによる位置と向きの指定</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_section.webp"><img src="docs/images/thumbs/mansion_section.webp" width="400" loading="lazy" alt="水平断面：マンション 1 フロアの間取り"></a><br><b>水平断面</b><br>マンション 1 フロアの間取り</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_interference.webp"><img src="docs/images/thumbs/gearbox_interference.webp" width="400" loading="lazy" alt="干渉チェック：部品の重なりの検出（しめしろ）"></a><br><b>干渉チェック</b><br>部品の重なりの検出（しめしろ）</td>
<td valign="top" width="50%"><a href="docs/images/features/loco_measure.webp"><img src="docs/images/thumbs/loco_measure.webp" width="400" loading="lazy" alt="計測：距離・角度・長さ・面積"></a><br><b>計測</b><br>距離・角度・長さ・面積</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_mass.webp"><img src="docs/images/thumbs/orrery_mass.webp" width="400" loading="lazy" alt="質量特性：体積・表面積・重心・外形寸法"></a><br><b>質量特性</b><br>体積・表面積・重心・外形寸法</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_modes.webp"><img src="docs/images/thumbs/mansion_modes.webp" width="400" loading="lazy" alt="描画モード：自動・品質優先・速度優先"></a><br><b>描画モード</b><br>自動・品質優先・速度優先</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_style.webp"><img src="docs/images/thumbs/robot_style.webp" width="400" loading="lazy" alt="表示スタイル：シェーディング・隠線なし・ワイヤーフレーム"></a><br><b>表示スタイル</b><br>シェーディング・隠線なし・ワイヤーフレーム</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_shortcuts.webp"><img src="docs/images/thumbs/unit_shortcuts.webp" width="400" loading="lazy" alt="ショートカットバー：S キーによるコマンドの呼び出し"></a><br><b>ショートカットバー</b><br>S キーによるコマンドの呼び出し</td>
</tr>
</table>

**制限**：強度・熱・流体などの解析は非対応。密度の設定がなく、質量は算出不可。干渉チェックは静止状態のみ。

### 図面
標準 3 面図・投影図・断面図・詳細図、寸法・公差・注記・引出線、ハッチング。PDF・DXF 出力。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_drawing.png"><img src="docs/images/thumbs/gearbox_ui_drawing.webp" width="400" loading="lazy" alt="組立図：断面図・詳細図・公差・引出線"></a><br><b>組立図</b><br>断面図・詳細図・公差・引出線</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_drawing.webp"><img src="docs/images/thumbs/unit_drawing.webp" width="400" loading="lazy" alt="平面詳細図：部屋の寸法と面積表"></a><br><b>平面詳細図</b><br>部屋の寸法と面積表</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_drawing.webp"><img src="docs/images/thumbs/rocket_drawing.webp" width="400" loading="lazy" alt="外形図：モデルの変更に追従する投影図"></a><br><b>外形図</b><br>モデルの変更に追従する投影図</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_drawing.webp"><img src="docs/images/thumbs/mansion_drawing.webp" width="400" loading="lazy" alt="一般図：平面図・立面図・断面図"></a><br><b>一般図</b><br>平面図・立面図・断面図</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/ui_drawing.png"><img src="docs/images/thumbs/locomotive_ui_drawing.webp" width="400" loading="lazy" alt="全体図：三面図と等角投影図"></a><br><b>全体図</b><br>三面図と等角投影図</td>
<td valign="top" width="50%"><a href="docs/images/drafting_ui.png"><img src="docs/images/thumbs/drafting_ui.webp" width="400" loading="lazy" alt="2 次元 CAD：白紙の図面への直接作図"></a><br><b>2 次元 CAD</b><br>白紙の図面への直接作図</td>
</tr>
</table>

**制限**：部品表・部品番号の自動作成、幾何公差・表面粗さ・溶接記号、階段状断面・半断面・部分断面、レイヤー、DXF の読み込みは非対応。作例の部品表は線と文字による作図。

### 複数のモデル・図面の表示
1 つのウィンドウ内での複数のモデル・図面の表示。共通メニュー、重ねて表示、上下 / 左右に並べて表示、アセンブリごとのタブの色分け。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows.png"><img src="docs/images/thumbs/gearbox_ui_windows.webp" width="400" loading="lazy" alt="並べて表示：アセンブリ・部品・図面"></a><br><b>並べて表示</b><br>アセンブリ・部品・図面</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_ask.png"><img src="docs/images/thumbs/gearbox_ui_windows_ask.webp" width="400" loading="lazy" alt="更新の確認：部品の変更後、アセンブリに戻ったときの確認"></a><br><b>更新の確認</b><br>部品の変更後、アセンブリに戻ったときの確認</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_updated.png"><img src="docs/images/thumbs/gearbox_ui_windows_updated.webp" width="400" loading="lazy" alt="変更の反映：カバーの延長による図面寸法の変化（266 → 286）"></a><br><b>変更の反映</b><br>カバーの延長による図面寸法の変化（266 → 286）</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_windows.png"><img src="docs/images/thumbs/unit_ui_windows.webp" width="400" loading="lazy" alt="平面図と 3D：寸法を見ながらの家具の配置"></a><br><b>平面図と 3D</b><br>寸法を見ながらの家具の配置</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_windows.webp"><img src="docs/images/thumbs/rocket_windows.webp" width="400" loading="lazy" alt="アセンブリと図面：発射台・宇宙船・図面"></a><br><b>アセンブリと図面</b><br>発射台・宇宙船・図面</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_compare.webp"><img src="docs/images/thumbs/jet_compare.webp" width="400" loading="lazy" alt="アセンブリの比較：駐機時と飛行時"></a><br><b>アセンブリの比較</b><br>駐機時と飛行時</td>
</tr>
</table>

**制限**：アセンブリ内での部品編集、複数人での同時編集は非対応。

### 書き出しとレンダリング
STEP・STL・3MF・GLB・OBJ・USDZ の書き出し。部屋の exe への書き出しは[ウォークスルー](#ウォークスルー)を参照。

**Apple Vision Pro**：アセンブリのタブの「動きの設定」で、扉・引き出し・ボタンの軸・向き・範囲・ランプを設定。.cadscene で書き出すと、部屋に実寸（縮小・拡大も可能）で置いて手で操作可能。何も設定しなければ、合致が残す動き（回転・直線）でそのまま動く。手順・自由な部品・力の上限を設定すると、コインを入れるクレーンゲームのようなものも物理付きで遊べる。ボタンは指で押し、物は手でつかむ。アプリは Mac の Xcode でビルド（[詳細](vision/README.md)）

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_render.webp"><img src="docs/images/thumbs/car_render.webp" width="400" loading="lazy" alt="簡易レンダリング：柔らかい光と影による表示"></a><br><b>簡易レンダリング</b><br>柔らかい光と影による表示</td>
<td valign="top" width="50%"><a href="docs/images/features/car_lines.webp"><img src="docs/images/thumbs/car_lines.webp" width="400" loading="lazy" alt="輪郭線：影なしと輪郭線の組み合わせ"></a><br><b>輪郭線</b><br>影なしと輪郭線の組み合わせ</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_lines.webp"><img src="docs/images/thumbs/gearbox_lines.webp" width="400" loading="lazy" alt="輪郭線と影：外形・折れ目・部品の境目への線"></a><br><b>輪郭線と影</b><br>外形・折れ目・部品の境目への線</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_render.webp"><img src="docs/images/thumbs/unit_render.webp" width="400" loading="lazy" alt="簡易レンダリング（4LDK）：視点の停止後に自動で仕上げ"></a><br><b>簡易レンダリング（4LDK）</b><br>視点の停止後に自動で仕上げ</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/unit_export.webp"><img src="docs/images/thumbs/unit_export.webp" width="400" loading="lazy" alt="書き出し：STEP・STL・3MF・GLB・OBJ"></a><br><b>書き出し</b><br>STEP・STL・3MF・GLB・OBJ</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g1_hero.jpg"><img src="docs/images/thumbs/gearbox_g1_hero.webp" width="400" loading="lazy" alt="Blender でのレンダリング：GLB を Cycles で描画"></a><br><b>Blender でのレンダリング</b><br>GLB を Cycles で描画</td>
</tr>
</table>

**簡易レンダリング**：表示スタイルのメニューから選択。影の有無、アニメ調の輪郭線（太さは 0.1 画素刻み）、画面の 2 倍の細かさの PNG 保存に対応。

**制限**：簡易レンダリングは光の跳ね返り・写り込み・透明な材質に非対応。写真のような画像の作成には [Blender](https://www.blender.org/) が必要。

## 作例
`Data/` に収録した 13 点。モデル・図面・生成スクリプト付き。画像は Blender（Cycles）によるレンダリング。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Rocket/screenshots/r1_pad.jpg"><img src="docs/images/thumbs/rocket_r1_pad.webp" width="400" loading="lazy" alt="再利用ロケットと発射台：全高 48.5 m の 2 段式。打ち上げ・着陸・飛行の各姿勢と、整備塔付き発射台変更例：機体名は build_rocket.py の &quot;TSUBAME&quot;、差し色は accent"></a><br><b>再利用ロケットと発射台</b><br>全高 48.5 m の 2 段式。打ち上げ・着陸・飛行の各姿勢と、整備塔付き発射台<br><b>変更例</b>：機体名は <code>build_rocket.py</code> の <code>&quot;TSUBAME&quot;</code>、差し色は <code>accent</code></td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/c1_hero.jpg"><img src="docs/images/thumbs/sportscar_c1_hero.webp" width="400" loading="lazy" alt="スポーツカー：全長 4.5 m のミッドシップ。20 断面のロフトによる車体、操舵できる前輪変更例：操舵角は変数 steer。色は色の変更を参照"></a><br><b>スポーツカー</b><br>全長 4.5 m のミッドシップ。20 断面のロフトによる車体、操舵できる前輪<br><b>変更例</b>：操舵角は変数 <code>steer</code>。色は<a href="#スポーツカーの色の変更">色の変更</a>を参照</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/FighterJet/screenshots/j1_flight.jpg"><img src="docs/images/thumbs/fighterjet_j1_flight.webp" width="400" loading="lazy" alt="戦闘機：全長 19 m の双発機。駐機と飛行の 2 つのアセンブリ変更例：build_jet.py の skin（機体色）、DIGITS（尾翼の番号）"></a><br><b>戦闘機</b><br>全長 19 m の双発機。駐機と飛行の 2 つのアセンブリ<br><b>変更例</b>：<code>build_jet.py</code> の <code>skin</code>（機体色）、<code>DIGITS</code>（尾翼の番号）</td>
<td valign="top" width="50%"><a href="Data/GrandPiano/screenshots/p1_hero.jpg"><img src="docs/images/thumbs/grandpiano_p1_hero.webp" width="400" loading="lazy" alt="コンサートグランドピアノ：長さ 2.74 m、88 鍵、弦 230 本。鍵盤・アクション・大屋根などのサブアセンブリ構成変更例：大屋根の角度は変数 open（5〜34、10 程度ずつ変更）、椅子の高さは Bench_asm の height、塗装は build_piano.py の BLACK"></a><br><b>コンサートグランドピアノ</b><br>長さ 2.74 m、88 鍵、弦 230 本。鍵盤・アクション・大屋根などのサブアセンブリ構成<br><b>変更例</b>：大屋根の角度は変数 <code>open</code>（5〜34、10 程度ずつ変更）、椅子の高さは <code>Bench_asm</code> の <code>height</code>、塗装は <code>build_piano.py</code> の <code>BLACK</code></td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/RadialEngine/screenshots/e1_hero.jpg"><img src="docs/images/thumbs/radialengine_e1_hero.webp" width="400" loading="lazy" alt="星型 9 気筒航空エンジン：主・副コンロッドを含むクランク機構。1 か所のドラッグで全気筒が連動変更例：build_engine.py の CRANK（クランク角）、blade（プロペラの色）"></a><br><b>星型 9 気筒航空エンジン</b><br>主・副コンロッドを含むクランク機構。1 か所のドラッグで全気筒が連動<br><b>変更例</b>：<code>build_engine.py</code> の <code>CRANK</code>（クランク角）、<code>blade</code>（プロペラの色）</td>
<td valign="top" width="50%"><a href="Data/PocketWatch/screenshots/w1_hero.jpg"><img src="docs/images/thumbs/pocketwatch_w1_hero.webp" width="400" loading="lazy" alt="スケルトン懐中時計：香箱から脱進機・てんぷまでの輪列。歯車どうしの連動なし変更例：build_watch.py の gold・case（地金の色）"></a><br><b>スケルトン懐中時計</b><br>香箱から脱進機・てんぷまでの輪列。歯車どうしの連動なし<br><b>変更例</b>：<code>build_watch.py</code> の <code>gold</code>・<code>case</code>（地金の色）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/l1_hero.jpg"><img src="docs/images/thumbs/locomotive_l1_hero.webp" width="400" loading="lazy" alt="4-6-2 蒸気機関車：動輪・連結棒・主連棒・クロスヘッドの連動機構変更例：build_locomotive.py の green（塗装）、CRANK（動輪の角度）"></a><br><b>4-6-2 蒸気機関車</b><br>動輪・連結棒・主連棒・クロスヘッドの連動機構<br><b>変更例</b>：<code>build_locomotive.py</code> の <code>green</code>（塗装）、<code>CRANK</code>（動輪の角度）</td>
<td valign="top" width="50%"><a href="Data/Orrery/screenshots/o1_hero.jpg"><img src="docs/images/thumbs/orrery_o1_hero.webp" width="400" loading="lazy" alt="太陽系儀：8 惑星の腕と歯車。惑星ごとに個別に回転、歯車どうしの連動なし変更例：build_orrery.py の PLANETS（軌道半径・大きさ・歯数・位置）"></a><br><b>太陽系儀</b><br>8 惑星の腕と歯車。惑星ごとに個別に回転、歯車どうしの連動なし<br><b>変更例</b>：<code>build_orrery.py</code> の <code>PLANETS</code>（軌道半径・大きさ・歯数・位置）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Mansion/screenshots/m1_south.jpg"><img src="docs/images/thumbs/mansion_m1_south.webp" width="400" loading="lazy" alt="5 階建てマンション：全 20 戸。下記 2 種類の住戸を家具ごと積層変更例：build_mansion.py の FLOORS（階数）。図面の表の文字は手動修正"></a><br><b>5 階建てマンション</b><br>全 20 戸。下記 2 種類の住戸を家具ごと積層<br><b>変更例</b>：<code>build_mansion.py</code> の <code>FLOORS</code>（階数）。図面の表の文字は手動修正</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/u1_isometric.jpg"><img src="docs/images/thumbs/unit_u1_isometric.webp" width="400" loading="lazy" alt="住戸（3LDK）：中央の住戸。収納・水まわり・家具付き変更例：build_unit.py の oak（床の色）、sofa（ソファの色）、WALLS・OPENINGS（間取り）"></a><br><b>住戸（3LDK）</b><br>中央の住戸。収納・水まわり・家具付き<br><b>変更例</b>：<code>build_unit.py</code> の <code>oak</code>（床の色）、<code>sofa</code>（ソファの色）、<code>WALLS</code>・<code>OPENINGS</code>（間取り）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/c1_isometric.jpg"><img src="docs/images/thumbs/unit_c1_isometric.webp" width="400" loading="lazy" alt="角部屋（4LDK）：両端の住戸。側面の窓とバルコニー付き変更例：Layout_asm と「配置」による家具の移動"></a><br><b>角部屋（4LDK）</b><br>両端の住戸。側面の窓とバルコニー付き<br><b>変更例</b>：<code>Layout_asm</code> と「配置」による家具の移動</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g2_cutaway.jpg"><img src="docs/images/thumbs/gearbox_g2_cutaway.webp" width="400" loading="lazy" alt="2 段遊星減速機：サーボモータ付き、減速比 20。インボリュート歯形、歯車どうしの連動なし変更例：後ろカバーの長さは RearCover の変数 cover、歯数は build_gearbox.py の STAGES（太陽 + 遊星 × 2 = 72、太陽 + 72 が遊星の個数の倍数）"></a><br><b>2 段遊星減速機</b><br>サーボモータ付き、減速比 20。インボリュート歯形、歯車どうしの連動なし<br><b>変更例</b>：後ろカバーの長さは <code>RearCover</code> の変数 <code>cover</code>、歯数は <code>build_gearbox.py</code> の <code>STAGES</code>（太陽 + 遊星 × 2 = 72、太陽 + 72 が遊星の個数の倍数）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Robot/screenshots/r1_hero.jpg"><img src="docs/images/thumbs/robot_r1_hero.webp" width="400" loading="lazy" alt="人型ロボット：全高 約 1.6 m、可動関節 16変更例：手足のドラッグ、build_robot.py の POSE（姿勢）、accent（差し色）"></a><br><b>人型ロボット</b><br>全高 約 1.6 m、可動関節 16<br><b>変更例</b>：手足のドラッグ、<code>build_robot.py</code> の <code>POSE</code>（姿勢）、<code>accent</code>（差し色）</td>
</tr>
</table>

作例はすべて AI による生成。人間は指示だけ。寸法や構造は外観用の仮のもので、実用設計としての検証なし。

### カスタマイズ
- **画面での変更**：モデルを開き、変数・寸法・色を編集。「名前を付けて保存」で元の作例を保持
- **スクリプトでの変更**：`build_*.py` 冒頭の色・寸法の表を編集し、再実行。同じフォルダの `.usda` を上書き。`git checkout -- Data/<フォルダ>` で復元

値によっては形状の作成に失敗し、エラーを表示。

### スポーツカーの色の変更

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_paint.webp"><img src="docs/images/thumbs/car_paint.webp" width="400" loading="lazy" alt="一色の変更：車体と屋根の色替え、アセンブリへの反映"></a><br><b>一色の変更</b><br>車体と屋根の色替え、アセンブリへの反映</td>
<td valign="top" width="50%"><a href="docs/images/features/car_paint_face.webp"><img src="docs/images/thumbs/car_paint_face.webp" width="400" loading="lazy" alt="面ごとの色：面の右クリックから「この面の色」"></a><br><b>面ごとの色</b><br>面の右クリックから「この面の色」</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/s1_multicolor.jpg"><img src="docs/images/thumbs/sportscar_s1_multicolor.webp" width="400" loading="lazy" alt="配色の失敗例：12 色を順に割り当てた車体"></a><br><b>配色の失敗例</b><br>12 色を順に割り当てた車体</td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/s2_multicolor_rear.jpg"><img src="docs/images/thumbs/sportscar_s2_multicolor_rear.webp" width="400" loading="lazy" alt="配色の失敗例（後方）"></a><br><b>配色の失敗例（後方）</b></td>
</tr>
</table>

**画面での変更**

1. `Data/SportsCar/Car_asm.usda` と `Body.usda` を開く
2. Body のツリーで「車体」を右クリックし、「外観: 車体 の色…」から色を選択。「屋根」も同様
3. ミラーは `MirrorL.usda`・`MirrorR.usda` の「ミラーの外装」
4. Car_asm に戻り、更新の確認で「はい」を選択

**スクリプトでの変更**：[build_car.py](Data/SportsCar/build_car.py) の `COLORS`。`paint`（車体とミラー）、`rim`（ホイール）、`caliper`（ブレーキ）、`leather`（内装）。Blender での光沢は [render_pictures.py](Data/SportsCar/render_pictures.py) の `LOOK` で設定。

**塗り分け**：色は面単位。幅 2 mm の溝による面の分割後、面ごとに着色。失敗例は `Car_multicolor.usda`、生成スクリプトは [build_multicolor.py](Data/SportsCar/build_multicolor.py)。

**制限**：画像や模様の貼り付け、グラデーションは非対応。溝の追加により読み込み時間が増加（約 20 秒 → 約 40 秒）。

### 作例の再生成
Python 3.12 と numpy が必要。

```
cargo build --release
python Data/RadialEngine/build_engine.py       :: モデル
python Data/RadialEngine/build_drawing.py      :: 図面と PDF
python Data/RadialEngine/take_screenshots.py   :: 画面の撮影（playwright）
python Data/RadialEngine/render_pictures.py    :: レンダリング（Blender 5）
python Data/take_feature_screenshots.py        :: 機能紹介の画面（playwright、pillow）
```

ほかの作例も各フォルダの `build_*.py` で生成。

## 導入

### 必要なもの
- [Rust](https://rustup.rs/) 1.100 以上
- C コンパイラ（Windows：Visual Studio C++ ビルドツール、macOS：Xcode コマンドラインツール）
- Python 3.12（AI アシスタント・テスト・作例の生成に使用。本体の動作には不要）

Linux は動作未確認。

### 起動
Windows：

```
run.bat --demo
```

macOS：

```
cargo run --release -- --demo
```

初回はビルド後に起動。ブラウザにデモ部品を表示。`--demo car` で車のデモ部品。終了はコンソールで Ctrl+C。

### デスクトップ版
追加で Node.js と [pnpm](https://pnpm.io/ja/) が必要。

```
cd app
pnpm install
pnpm tauri dev      :: 開発用の起動
pnpm tauri build    :: 実行ファイルの作成 → target\release\agentcad-desktop.exe
pnpm release        :: ビルドと dist\ へのコピー
```

実行ファイルはリポジトリ内に配置。別の場所に置く場合は、環境変数 `AGENTCAD_ROOT` にリポジトリのパスを設定。

## 操作一覧

### 表示
| 操作 | 方法 |
|---|---|
| 回転 / 移動 / 拡大縮小 | 中ドラッグ / Ctrl+中ドラッグまたは右ドラッグ / ホイール |
| 表示方向 | Ctrl+1〜7（正面・背面・左・右・平面・底面・等角）、Ctrl+8（選択面に正対）、スペース（メニュー） |
| 全体表示 | F |
| 表示スタイル・描画モード | 3D ビュー上部のメニュー |
| 選択フィルタ | 3D ビュー上部の左端。面・エッジ・頂点 |

ブラウザ版では、Ctrl+1〜8 がブラウザのタブ切り替えに割り当てられている場合あり。

### 共通
| 操作 | 方法 |
|---|---|
| コマンドバー | S（カーソル位置に表示） |
| 確定 / 直前のコマンドの繰り返し | Enter |
| 取り消し | Esc |
| 元に戻す / 保存 / 開く / 再構築 | Ctrl+Z / Ctrl+S / Ctrl+O / Ctrl+B |
| 名前の変更 / 削除 | F2 / Del |
| メニュー | ツリーまたは 3D ビューの右クリック |

### スケッチ
| 操作 | 方法 |
|---|---|
| 開始 | 面または平面を選択 → 「スケッチ」 |
| 寸法 | 「スマート寸法」（D）→ 要素をクリック → 配置 → 値または式 |
| 数値での作図 | 1 点目の後に数値と Enter。線は長さ、円は直径、矩形は「40, 25」 |
| 拘束 | 要素を選択（Ctrl で追加）→ 右パネルのボタン |
| スナップ | 端点・中点・中心・線上に自動吸着、拘束を付与。ほかのスケッチとモデルのエッジも対象 |
| スプライン | 通過点をクリック。Enter で終了、始点のクリックで閉じる |
| 文字 | 位置をクリックして入力。書体と高さは右パネル |

### フィーチャー
| 操作 | 方法 |
|---|---|
| 作成 | ボタン → 右パネルで設定 → ✓（Enter）/ ✗（Esc） |
| フィレット・面取り | エッジを選択。面の選択で周囲の全エッジ |
| 穴ウィザード | 面を選択 → 点を配置 → スケッチ終了 → 種類とサイズ |
| スイープ | 経路と、始点に垂直な断面のスケッチ |
| ロフト | 離れた参照平面上の断面スケッチ → 右パネルで順序を指定 |
| リブ | 壁の間の開いた線 → 厚さ |
| 抜き勾配 | 面と中立面を指定。押し出しの「勾配」でも設定可 |
| アルミフレーム | 「フレーム」→ 幅・高さ・奥行の寸法をダブルクリック。「線を足す・直す」→ 線を描く。角の丸印をクリック → 通す材・留め |
| 写真に合わせる | スケッチのタブの「写真」→ 追加 → 点をクリックして座標を入力 → 合わせる → 「3D に下絵を出す」 |
| 3D スケッチ | 「3D スケッチ」→ 続けてクリック。数字の入力で長さ、Tab で描く平面の切り替え |
| パターン・ミラー | 元のフィーチャーを選択 → 向き・軸・平面を指定 |
| 寸法の変更 | フィーチャーまたは面をダブルクリック → 寸法をダブルクリック |
| 順序の変更 | ツリーでドラッグ |

### アセンブリ
| 操作 | 方法 |
|---|---|
| 部品の追加 | 部品一覧の下の「部品を追加」または「ファイル…」 |
| 合致 | 「合致」→ 2 面をクリック → 種類・値・向き → ✓ |
| 配置 | 「配置」→ 部品をドラッグ。R で 90° 回転、Alt で吸着なし |
| 動かしてみる | 部品をドラッグ。Alt で別の動き、Esc で元の位置 |
| 非表示 / 全表示 | Tab / Shift+Tab |
| 更新 | 部品の変更後、アセンブリに戻ったときに確認。設定は「再構築」の ▾ |

### 図面・ウィンドウ
| 操作 | 方法 |
|---|---|
| 図面の作成 | パートまたはアセンブリを開き、新規 ▾ → 図面 |
| 断面図・詳細図 | 元のビュー上に切断線または円を指定 |
| 2 次元 CAD | 新規 ▾ → 図面（白紙）→ 「作図」タブ |
| 公差・文字の追加 | 寸法を選択 → 右パネル |
| 開いているファイルの切り替え | タブ、Ctrl+Tab（ブラウザ版は Ctrl+F6） |
| 並べて表示 / 別ウィンドウ | タブ右端のボタン / 「⧉」 |
| 操作の説明を消す | 右上のヘルプ ▾ →「操作の説明を表示」を外す |

## AI アシスタント
ツールバーの「AI」から起動。Python によるモデリングと、画像による確認・修正。1 回の実行は 1 回の「元に戻す」で取り消し可能。

```
pip install -r plugins\ai\requirements.txt
```

- **接続先**：Claude（既定は claude-opus-5-5）、OpenAI 互換（ChatGPT、Ollama、LM Studio など）
- **設定**：⚙ から API キー・モデル・接続先 URL を入力。保存先は `~/.agentcad/agent.json`
- **画面の共有**：ツールバーの「AI と画面を共有」がオンの間だけ、AI が AgentCAD の画面を確認可能。起動時は常にオフ。ほかのアプリと API キーの欄は写らない。外部の AI からは API の `screen.look` で利用
- **Python の指定**：PATH 以外の Python は `agentcad.config.json` で指定（例：`agentcad.config.example.json`）

**制限**：API キーまたはローカルモデルが必要。AI が共有中の画面を見るたびに、使用中の AI のサービスへ画像を送信。利用料は接続先の規定による。生成結果の正確さは保証なし。

## ファイル形式
| 形式 | 読み込み | 書き出し | 備考 |
|---|:-:|:-:|---|
| USD（`.usda`） | ○ | ○ | 標準の保存形式。フィーチャーの履歴を保持 |
| STEP | ○ | ○ | AP242。曲面・配置・色。履歴なし、サブアセンブリの階層なし |
| STL・3MF・OBJ | ○ | ○ | 読み込んだ形状は編集不可（表示・計測・合致・図面に使用可） |
| GLB | － | ○ | Blender 用。単位は m |
| USDZ | － | ○ | iPhone・iPad・Mac・Vision Pro で開ける。動きは含まない |
| cadscene | － | ○ | Vision Pro のアプリ用。形と動き |
| PDF・DXF | － | ○ | 図面 |
| exe | － | ○ | ウォークスルー。Windows のデスクトップ版のみ |

- **細かさ**：曲面の分割は粗い・標準・細かいの 3 段階
- **Blender での利用**：「細かい」で GLB を書き出し、glTF 2.0 としてインポート。部品・色・法線を保持
- **自動回復**：未保存の変更を 10 秒ごとに別の場所へ保存、異常終了後の次回起動時に復元

**制限**：SOLIDWORKS・Parasolid などの独自形式、IGES、DWG は非対応。

## 開発

### テスト
```
cargo test -p agentcad-core -p agentcad-brep -p agentcad-app -p agentcad-tape -p agentcad-frame -p agentcad-photo -p agentcad-walk
cargo build
cargo build -p agentcad-walk --example unpack
pip install numpy pytest ruff
cd core
python -m pytest                        :: API
python -m pytest -m slow                :: 全作例の読み込み
python -m pytest ..\plugins\ai\tests    :: AI アシスタント
python -m pytest ..\walk\tests          :: ウォークスルー（playwright と Chrome が必要）
ruff check .. && ruff format --check ..
```

画面のテストは `python scripts\ui_smoke.py <出力先>`（playwright と Chrome が必要）。性能測定は `python scripts\bench_regen.py`。

### 資料
- [仕様](docs/SPEC.md)
- [形状カーネルの設計](docs/KERNEL.md)
- [形状カーネルの解説](docs/kernel-book/README.md)
- [設計判断](docs/DECISIONS.md)
- [計画と既知の課題](docs/PLAN.md)
- [開発メモ](CLAUDE.md)

## 謝辞

### Blender
掲載したレンダリング画像は、すべて [Blender](https://www.blender.org/) の Cycles によるもの。優れた制作環境を自由に使える形で提供し続ける Blender の開発者、Blender Foundation、コミュニティの皆様に、深く感謝します。

### 参考にしたソフトウェアと文献
設計と検証の参考にした以下のプロジェクトと著者の皆様に、心より感謝します。

| 名称 | 参考にした内容 |
|---|---|
| [solidcore](https://github.com/tangency-labs/solidcore) | 開発途中の形状カーネル、自前カーネルの検証 |
| [usd-brep](https://github.com/NVIDIA-Omniverse/usd-brep) | 初期の形状カーネル |
| [truck](https://github.com/ricosjp/truck) | カーネルの層構成、曲面の表現、ブーリアンの段構成 |
| [Open CASCADE Technology](https://github.com/Open-Cascade-SAS/OCCT) | STEP 出力の検証、面・エッジの識別 |
| [FreeCAD](https://github.com/FreeCAD/FreeCAD)、[realthunder 版](https://github.com/realthunder/FreeCAD) | 面・エッジの永続的な命名 |
| Cascaval et al., *A Lineage-Based Referencing DSL for Computer-Aided Design*（PLDI 2023） | 条件による参照 |
| Marcheix, *A Persistent Naming of Shells*（2006） | 命名方式の比較 |
| [Linux](https://www.kernel.org/)、[Git](https://git-scm.com/)、[SQLite](https://www.sqlite.org/) | ソースコードの構成 |
| [OpenUSD](https://openusd.org/) | 保存形式 |
| [Tauri](https://tauri.app/) | デスクトップ版 |
| SOLIDWORKS | 操作体系 |

記載の製品名は各社の商標。本プロジェクトは各社と無関係。

## ライセンス
[PolyForm Noncommercial 1.0.0](LICENSE)。個人利用・研究・教育などの非商用目的に限定。商用利用は不可。依存ライブラリは各ライセンスに準拠。

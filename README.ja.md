# AgentCAD

[English](README.md) | **日本語**

> **注意:** 個人用に作っているプロジェクトで、完成度は低いです。今後の更新・不具合修正・Issue や Pull Request への対応は
> 期待しないでください。フォークは止めませんが、お勧めもしません。
> コードの利用など、本プロジェクトに関して作者は一切の責任を負いません。

パラメトリック 3D CAD（個人で開発している実験的なプロジェクト）。
スケッチの拘束ソルバ・フィーチャーツリー・アセンブリの合致・形状カーネル（BRep）を、すべて自前で実装しています
（[カーネルの設計](docs/KERNEL.md)、[しくみの読み物](docs/kernel-book/README.md)）。本体はすべて Rust で、実行ファイル 1 つになります。
UI は自作の WebGL2（外部ライブラリなし）、デスクトップ版は Tauri。AI アシスタントは Python のプラグインで、それ以外は Python 無しで
動きます。保存形式は OpenUSD（`.usda`）。

主な機能: スケッチ（拘束・スマート寸法・推測とスナップ）、スプライン・文字、押し出し / カット・回転・スイープ・ロフト・穴ウィザード・フィレット・面取り・
シェル・リブ・抜き勾配・共通部分（積）・パターン・ミラー、式と変数、外観（色）、断面表示、アセンブリ（サブアセンブリ・合致と式・干渉チェック・動かしてみる）、2 次元図面（PDF・DXF。モデルからの投影のほか、用紙に直接描く 2 次元 CAD としても使えます）、STEP の読み書き、
AI アシスタント（Claude / OpenAI 互換の API で、自然な言葉でモデルを作る・操作する）。

## 使い方の流れ
部品を作り、組み立て、図面にするまでを、使う順に並べた。個人開発なのでできないことも多く、節ごとに「できないこと」を書いた。画面はどれも、下の作例をアプリで開いたもの。画像をクリックすると大きく表示する。
自分の PC で動かすには、[起動](#起動windows)へ。

### 1. スケッチを描く

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_sketch.webp"><img src="docs/images/thumbs/basic_sketch.webp" width="400" loading="lazy" alt="スケッチとスマート寸法: 要素をクリックして置き、値か =14 * 2 のような式を入れる"></a><br><b>スケッチとスマート寸法</b>: 要素をクリックして置き、値か <code>=14 * 2</code> のような式を入れる</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_sketch.webp"><img src="docs/images/thumbs/watch_sketch.webp" width="400" loading="lazy" alt="拘束と自由度: ガンギ車の歯形。付いた拘束と、残りの自由度が右に出る"></a><br><b>拘束と自由度</b>: ガンギ車の歯形。付いた拘束と、残りの自由度が右に出る</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_sketch.webp"><img src="docs/images/thumbs/gearbox_sketch.webp" width="400" loading="lazy" alt="面の上のスケッチ: 内歯車のインボリュート歯形"></a><br><b>面の上のスケッチ</b>: 内歯車のインボリュート歯形</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_text.webp"><img src="docs/images/thumbs/jet_text.webp" width="400" loading="lazy" alt="モデルに重ねて描く: 尾翼の番号の輪郭"></a><br><b>モデルに重ねて描く</b>: 尾翼の番号の輪郭</td>
</tr>
</table>

> **できないこと**: 単位は mm だけ。矛盾した拘束は赤で示すだけで、直し方は提案しない。モデルのエッジの写し取り（エンティティ変換）は、直線・円・円弧だけ。文字の形は PC に入っているフォントで変わる（保存した文書は、作ったときの形のまま）。

### 2. 立体にする

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_gear.webp"><img src="docs/images/thumbs/orrery_gear.webp" width="400" loading="lazy" alt="押し出し: 歯車の輪郭に厚みを付ける"></a><br><b>押し出し</b>: 歯車の輪郭に厚みを付ける</td>
<td valign="top" width="50%"><a href="docs/images/features/orrery_revolve.webp"><img src="docs/images/thumbs/orrery_revolve.webp" width="400" loading="lazy" alt="回転: ろくろ引きの台を、断面 1 つから作る"></a><br><b>回転</b>: ろくろ引きの台を、断面 1 つから作る</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/engine_sweep.webp"><img src="docs/images/thumbs/engine_sweep.webp" width="400" loading="lazy" alt="スイープ: 断面を経路に沿わせて、排気管を作る"></a><br><b>スイープ</b>: 断面を経路に沿わせて、排気管を作る</td>
<td valign="top" width="50%"><a href="docs/images/features/car_loft.webp"><img src="docs/images/thumbs/car_loft.webp" width="400" loading="lazy" alt="ロフト: 20 の断面をつないで車体にする（つなぐ直前まで履歴を戻したところ）"></a><br><b>ロフト</b>: 20 の断面をつないで車体にする（つなぐ直前まで履歴を戻したところ）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_hole.webp"><img src="docs/images/thumbs/basic_hole.webp" width="400" loading="lazy" alt="穴ウィザード: 面に点を置いて、種類とサイズ（M2〜M20）を選ぶ"></a><br><b>穴ウィザード</b>: 面に点を置いて、種類とサイズ（M2〜M20）を選ぶ</td>
<td valign="top" width="50%"><a href="docs/images/features/basic_shell.webp"><img src="docs/images/thumbs/basic_shell.webp" width="400" loading="lazy" alt="シェル: 開ける面を選んで、厚さを決める"></a><br><b>シェル</b>: 開ける面を選んで、厚さを決める</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_fillet.webp"><img src="docs/images/thumbs/piano_fillet.webp" width="400" loading="lazy" alt="フィレット: フレームの桟の付け根。対象のエッジと半径は右のパネルで直す"></a><br><b>フィレット</b>: フレームの桟の付け根。対象のエッジと半径は右のパネルで直す</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_pattern.webp"><img src="docs/images/thumbs/engine_pattern.webp" width="400" loading="lazy" alt="円形パターン: シリンダーの穴を 9 個並べる"></a><br><b>円形パターン</b>: シリンダーの穴を 9 個並べる</td>
</tr>
</table>

> **できないこと**: 半径が途中で変わるフィレット、ガイドカーブ付きのロフトやスイープ、らせん、ねじ山（穴ウィザードは穴だけ）、板金・溶接・サーフェス。パターンとミラーの元にできるのは、押し出し・カット・回転だけ。
> 形状カーネルも自作なので、込み入った角の丸み、球やトーラスの面の抜き勾配などは「できません」と断ることがある（[断る形の一覧](docs/PLAN.md#71-自前のカーネルの弱い所宿題)）。

### 3. 部品を直す

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_dims.webp"><img src="docs/images/thumbs/rocket_dims.webp" width="400" loading="lazy" alt="寸法を 3D で直す: 格子フィンの押し出しをダブルクリックすると、寸法が形の上に出る"></a><br><b>寸法を 3D で直す</b>: 格子フィンの押し出しをダブルクリックすると、寸法が形の上に出る</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_rollback.webp"><img src="docs/images/thumbs/watch_rollback.webp" width="400" loading="lazy" alt="ロールバック: 地板の履歴を途中まで戻して、作り方をたどる"></a><br><b>ロールバック</b>: 地板の履歴を途中まで戻して、作り方をたどる</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_face.webp"><img src="docs/images/thumbs/robot_face.webp" width="400" loading="lazy" alt="右クリックのメニュー: 面から、スケッチ・参照平面・フィーチャーの編集・色へ"></a><br><b>右クリックのメニュー</b>: 面から、スケッチ・参照平面・フィーチャーの編集・色へ</td>
<td valign="top" width="50%"><a href="docs/images/features/car_appearance.webp"><img src="docs/images/thumbs/car_appearance.webp" width="400" loading="lazy" alt="外観: フィーチャー・面・パートごとに色を付ける"></a><br><b>外観</b>: フィーチャー・面・パートごとに色を付ける</td>
</tr>
</table>

> **できないこと**: 値を変えるとすぐ反映され、まとめて取り消すボタンは無い（Ctrl+Z で 1 つずつ戻す）。3D の矢印を引いて寸法を変えること、寸法違いを 1 つの文書に持つこと（コンフィギュレーション）もできない。外観は色だけで、質感や模様は付けられない。

### 4. 組み立てる

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_mate.webp"><img src="docs/images/thumbs/piano_mate.webp" width="400" loading="lazy" alt="合致と式: 大屋根の角度は =open。変数 1 つで開き具合が決まる"></a><br><b>合致と式</b>: 大屋根の角度は <code>=open</code>。変数 1 つで開き具合が決まる</td>
<td valign="top" width="50%"><a href="docs/images/features/robot_drag.webp"><img src="docs/images/thumbs/robot_drag.webp" width="400" loading="lazy" alt="合致とドラッグ: 手をつかむと、関節が許す向きにだけ腕が動く"></a><br><b>合致とドラッグ</b>: 手をつかむと、関節が許す向きにだけ腕が動く</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_variable.webp"><img src="docs/images/thumbs/car_variable.webp" width="400" loading="lazy" alt="変数: 車の steer を 30 にすると、合致の角度が変わって前輪が切れる"></a><br><b>変数</b>: 車の <code>steer</code> を 30 にすると、合致の角度が変わって前輪が切れる</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_motion.webp"><img src="docs/images/thumbs/engine_motion.webp" width="400" loading="lazy" alt="動かしてみる: ピストンを 1 つ引くと、クランクと残りの 8 本もつながって動く（断面表示）"></a><br><b>動かしてみる</b>: ピストンを 1 つ引くと、クランクと残りの 8 本もつながって動く（断面表示）</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_subassembly.webp"><img src="docs/images/thumbs/piano_subassembly.webp" width="400" loading="lazy" alt="サブアセンブリ: アクションと鍵盤を別々に作って、本体に組み込む"></a><br><b>サブアセンブリ</b>: アクションと鍵盤を別々に作って、本体に組み込む</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_hide.webp"><img src="docs/images/thumbs/watch_hide.webp" width="400" loading="lazy" alt="部品を隠す: 受け板を 2 枚隠して、歯車列を見る"></a><br><b>部品を隠す</b>: 受け板を 2 枚隠して、歯車列を見る</td>
</tr>
</table>

**合致を付けずに置く（「配置」）**<br>
家具や設備の置き場所は、合致を付けなくても決められる。角部屋の LD に、テレビ台・ソファ・食卓・椅子など 11 個を、マウスと R キーだけで置いた例。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_before.png"><img src="docs/images/thumbs/unit_ui_layout_before.webp" width="400" loading="lazy" alt="運び込んだところ。手前の壁は断面表示で切ってある"></a><br>運び込んだところ。手前の壁は断面表示で切ってある</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_wall.png"><img src="docs/images/thumbs/unit_ui_layout_wall.webp" width="400" loading="lazy" alt="テレビ台を壁へ。近づけると、ぴったり付く"></a><br>テレビ台を壁へ。近づけると、ぴったり付く</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_gap.png"><img src="docs/images/thumbs/unit_ui_layout_gap.webp" width="400" loading="lazy" alt="食卓を台所のカウンターへ。まわりとのすき間が mm で出る"></a><br>食卓を台所のカウンターへ。まわりとのすき間が mm で出る</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_done.png"><img src="docs/images/thumbs/unit_ui_layout_done.webp" width="400" loading="lazy" alt="置き終わったところ。テレビは台に、花瓶は食卓に載っている"></a><br>置き終わったところ。テレビは台に、花瓶は食卓に載っている</td>
</tr>
</table>

試すには:

1. 「開く」で `Data/Unit/Layout_asm.usda` を開く。「断面表示」で「正面」を選び、「距離」を -190 にして ✓ OK を押すと、手前の壁が切れて中が見える
2. アセンブリのタブの「配置」を押し、家具をつかんでドラッグする。床やラグの上をなぞり、台の上へ持っていけば載り、壁や隣の家具に近づけると付く
3. 向きは R で 90° ずつ、輪で 15° ずつ変える。矢印は 1 方向だけに動かす。右の欄に数値を入れてもよい
4. 茶色の数字が、壁や隣の家具までのすき間。通路の幅を見ながら決められる。Ctrl+Z で 1 手ずつ戻る

上に載せた物は、台を動かしてもついてこない（合致の「ロック」でつなぐと、いっしょに動く）。家具どうしの食い込みは「干渉チェック」で調べる。

> **できないこと**: 合致は標準の 8 種（一致・距離・平行・直角・角度・同心・正接・ロック）だけ。ギア・カム・動く範囲の制限は無いので、歯車どうしは連動しない。サブアセンブリの中の部品は動かせない。「動かしてみる」は当たりを見ず、力や速さの計算も無い。「配置」は一度に 1 つずつ。

### 5. 見て確かめる

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/jet_section.webp"><img src="docs/images/thumbs/jet_section.webp" width="400" loading="lazy" alt="断面表示: 戦闘機の胴体。数値かハンドルで、切る位置と向きを変える"></a><br><b>断面表示</b>: 戦闘機の胴体。数値かハンドルで、切る位置と向きを変える</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_section.webp"><img src="docs/images/thumbs/mansion_section.webp" width="400" loading="lazy" alt="断面表示（水平）: マンションの 1 つの階を切って、4 戸の間取りを見る"></a><br><b>断面表示（水平）</b>: マンションの 1 つの階を切って、4 戸の間取りを見る</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_interference.webp"><img src="docs/images/thumbs/gearbox_interference.webp" width="400" loading="lazy" alt="干渉チェック: 前ハウジングとオイルシールの、しめしろの重なりを見つける"></a><br><b>干渉チェック</b>: 前ハウジングとオイルシールの、しめしろの重なりを見つける</td>
<td valign="top" width="50%"><a href="docs/images/features/loco_measure.webp"><img src="docs/images/thumbs/loco_measure.webp" width="400" loading="lazy" alt="計測: クランクピンと車軸の縁をクリックすると、中心間の距離が出る"></a><br><b>計測</b>: クランクピンと車軸の縁をクリックすると、中心間の距離が出る</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_mass.webp"><img src="docs/images/thumbs/orrery_mass.webp" width="400" loading="lazy" alt="質量特性: 体積・表面積・重心・外形の大きさ"></a><br><b>質量特性</b>: 体積・表面積・重心・外形の大きさ</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_modes.webp"><img src="docs/images/thumbs/mansion_modes.webp" width="400" loading="lazy" alt="表示スタイルと描画モード: 自動・品質優先・速度優先を、PC の性能に合わせて選ぶ"></a><br><b>表示スタイルと描画モード</b>: 自動・品質優先・速度優先を、PC の性能に合わせて選ぶ</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_style.webp"><img src="docs/images/thumbs/robot_style.webp" width="400" loading="lazy" alt="隠線なし: 線画で見る"></a><br><b>隠線なし</b>: 線画で見る</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_shortcuts.webp"><img src="docs/images/thumbs/unit_shortcuts.webp" width="400" loading="lazy" alt="S キー: よく使うコマンドを、カーソルのそばに出す"></a><br><b>S キー</b>: よく使うコマンドを、カーソルのそばに出す</td>
</tr>
</table>

> **できないこと**: 強度・熱・流れなどの解析。材料の密度を持たないので、質量も出ない（体積まで）。干渉チェックは、止まった状態の重なりだけを見る。

### 6. 図面にする

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_drawing.png"><img src="docs/images/thumbs/gearbox_ui_drawing.webp" width="400" loading="lazy" alt="組立図: 断面図（ハッチング）・詳細図・公差・部品番号・部品表"></a><br><b>組立図</b>: 断面図（ハッチング）・詳細図・公差・部品番号・部品表</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_drawing.webp"><img src="docs/images/thumbs/unit_drawing.webp" width="400" loading="lazy" alt="平面詳細図: 住戸を水平に切った図に、部屋の寸法と面積表を付ける"></a><br><b>平面詳細図</b>: 住戸を水平に切った図に、部屋の寸法と面積表を付ける</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_drawing.webp"><img src="docs/images/thumbs/rocket_drawing.webp" width="400" loading="lazy" alt="外形図: 向きの違う図を並べる。モデルを変えると追従する"></a><br><b>外形図</b>: 向きの違う図を並べる。モデルを変えると追従する</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_drawing.webp"><img src="docs/images/thumbs/mansion_drawing.webp" width="400" loading="lazy" alt="一般図: 平面図・立面図・断面図を 1 枚に"></a><br><b>一般図</b>: 平面図・立面図・断面図を 1 枚に</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/ui_drawing.png"><img src="docs/images/thumbs/locomotive_ui_drawing.webp" width="400" loading="lazy" alt="全体図: 三面図と等角投影図"></a><br><b>全体図</b>: 三面図と等角投影図</td>
<td valign="top" width="50%"><a href="docs/images/drafting_ui.png"><img src="docs/images/thumbs/drafting_ui.webp" width="400" loading="lazy" alt="2 次元 CAD: 白紙の図面に、スケッチと同じ道具で直接描く"></a><br><b>2 次元 CAD</b>: 白紙の図面に、スケッチと同じ道具で直接描く</td>
</tr>
</table>

> **できないこと**: 部品表と部品番号の自動作成（上の組立図のものは、スクリプトで線と文字を描いた）。幾何公差・表面粗さ・溶接の記号、階段状の断面・半断面・部分断面、レイヤー、DXF の読み込みも無い。

### 7. 部品・アセンブリ・図面を並べて直す
開いた文書は、1 つのウィンドウの中の小窓になる。上のメニューは共通で、手前の文書（パート・アセンブリ・図面）に合わせて替わる。タブは、アセンブリごとに色が付く。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows.png"><img src="docs/images/thumbs/gearbox_ui_windows.webp" width="400" loading="lazy" alt="減速機のアセンブリ（断面表示）・後ろカバー・組立図。手前は後ろカバー"></a><br>減速機のアセンブリ（断面表示）・後ろカバー・組立図。手前は後ろカバー</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_ask.png"><img src="docs/images/thumbs/gearbox_ui_windows_ask.webp" width="400" loading="lazy" alt="カバーを 20 mm 長くしてアセンブリに戻ると、更新するかを聞く"></a><br>カバーを 20 mm 長くしてアセンブリに戻ると、更新するかを聞く</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_updated.png"><img src="docs/images/thumbs/gearbox_ui_windows_updated.webp" width="400" loading="lazy" alt="「はい」で、アセンブリもカバーが伸びる。図面の寸法は 266 から 286 に変わっている"></a><br>「はい」で、アセンブリもカバーが伸びる。図面の寸法は 266 から 286 に変わっている</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_windows.png"><img src="docs/images/thumbs/unit_ui_windows.webp" width="400" loading="lazy" alt="4LDK の平面図の寸法を見ながら、家具を置く"></a><br>4LDK の平面図の寸法を見ながら、家具を置く</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_windows.webp"><img src="docs/images/thumbs/rocket_windows.webp" width="400" loading="lazy" alt="組み立てと図面を見比べる: 発射台のアセンブリ・宇宙船・図面"></a><br><b>組み立てと図面を見比べる</b>: 発射台のアセンブリ・宇宙船・図面</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_compare.webp"><img src="docs/images/thumbs/jet_compare.webp" width="400" loading="lazy" alt="2 つのアセンブリを見比べる: 脚を下ろした姿と飛んでいる姿。タブの色も分かれる"></a><br><b>2 つのアセンブリを見比べる</b>: 脚を下ろした姿と飛んでいる姿。タブの色も分かれる</td>
</tr>
</table>

試すには:

1. 「開く」で `Data/Gearbox/Gearbox_drawing.usda`（組立図）を開き、続けて同じフォルダの `Gearbox_asm.usda` と `RearCover.usda` を開く
2. タブの右端のボタンで「左右に並べる」か「上下に並べる」。小窓は、題名の帯で動かし、端で大きさを変えられる
3. RearCover の左の欄の「グローバル変数」で、`cover` を 32 から 52 にする
4. Gearbox_asm の小窓をクリックし、「はい」を押す。図面は、聞かずに追従する

> **できないこと**: アセンブリの中で、まわりの部品を見ながら部品の形を直すこと（部品は自分の小窓で直す）。複数の人で同時に編集すること。

### 8. 書き出す

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/unit_export.webp"><img src="docs/images/thumbs/unit_export.webp" width="400" loading="lazy" alt="書き出し: STEP・STL・3MF・GLB・OBJ"></a><br><b>書き出し</b>: STEP・STL・3MF・GLB・OBJ</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g1_hero.jpg"><img src="docs/images/thumbs/gearbox_g1_hero.webp" width="400" loading="lazy" alt="写真のような絵: 書き出した GLB を Blender（Cycles）で描いたもの"></a><br><b>写真のような絵</b>: 書き出した GLB を Blender（Cycles）で描いたもの</td>
</tr>
</table>

> **できないこと**: ほかの CAD の独自形式（SOLIDWORKS・Parasolid など）と IGES・DWG の読み書き。STEP には作り方の履歴が入らない。読み込んだ STL・3MF・OBJ は形を変えられない。
> **アプリだけでは、写真のような絵は描けない**。レンダリングは Blender 頼みで、このアプリがするのは GLB の書き出しまで（[謝辞](#謝辞)）。

## 作例

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Rocket/screenshots/r1_pad.jpg"><img src="docs/images/thumbs/rocket_r1_pad.webp" width="400" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）全高 48.5 m・直径 4.2 m の 2 段式。1 段目は格子フィンと 4 本の脚で、宇宙船は耐熱タイルとフラップで宇宙から戻り、どちらも垂直に着陸する。打ち上げ・着陸・飛行の姿と、整備塔のある発射台のアセンブリがある。"></a><br><b>再利用ロケットと発射台（オリジナルのデザイン）</b><br>全高 48.5 m・直径 4.2 m の 2 段式。1 段目は格子フィンと 4 本の脚で、宇宙船は耐熱タイルとフラップで宇宙から戻り、どちらも垂直に着陸する。打ち上げ・着陸・飛行の姿と、整備塔のある発射台のアセンブリがある。<br><b>変え方</b>: <code>build_rocket.py</code> の <code>"TSUBAME"</code> が機体の名前、<code>COLORS</code> の <code>accent</code> が差し色</td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/c1_hero.jpg"><img src="docs/images/thumbs/sportscar_c1_hero.webp" width="400" loading="lazy" alt="スポーツカー（オリジナルのデザイン）全長 4.5 m のミッドシップ。ボンネット・フェンダー・肩・裾の線を先に決め、20 の断面をロフトして車体にしている。窓とライトのカバーは、同じ面を「共通部分」で切り抜いたもの。4 輪が回り、変数で前輪の向きが変わる。"></a><br><b>スポーツカー（オリジナルのデザイン）</b><br>全長 4.5 m のミッドシップ。ボンネット・フェンダー・肩・裾の線を先に決め、20 の断面をロフトして車体にしている。窓とライトのカバーは、同じ面を「共通部分」で切り抜いたもの。4 輪が回り、変数で前輪の向きが変わる。<br><b>変え方</b>: アセンブリの変数 <code>steer</code> で前輪の向き。色は<a href="#スポーツカーの色を変える">下</a>で</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/FighterJet/screenshots/j1_flight.jpg"><img src="docs/images/thumbs/fighterjet_j1_flight.webp" width="400" loading="lazy" alt="戦闘機（オリジナルのデザイン）全長 19 m の双発機。機首から翼の付け根まで流れる稜線で胴体をロフトし、吸気口は四角から丸へ変わる。脚を下ろした姿と飛んでいる姿の 2 つのアセンブリがある。"></a><br><b>戦闘機（オリジナルのデザイン）</b><br>全長 19 m の双発機。機首から翼の付け根まで流れる稜線で胴体をロフトし、吸気口は四角から丸へ変わる。脚を下ろした姿と飛んでいる姿の 2 つのアセンブリがある。<br><b>変え方</b>: <code>build_jet.py</code> の <code>COLORS</code> の <code>skin</code> が機体の色、<code>DIGITS</code> が尾翼の番号の輪郭</td>
<td valign="top" width="50%"><a href="Data/GrandPiano/screenshots/p1_hero.jpg"><img src="docs/images/thumbs/grandpiano_p1_hero.webp" width="400" loading="lazy" alt="コンサートグランドピアノ長さ 2.74 m、88 鍵・230 本の弦。鍵盤・アクション・大屋根などはサブアセンブリで、大屋根の角度を変えると突上棒が追従する。"></a><br><b>コンサートグランドピアノ</b><br>長さ 2.74 m、88 鍵・230 本の弦。鍵盤・アクション・大屋根などはサブアセンブリで、大屋根の角度を変えると突上棒が追従する。<br><b>変え方</b>: <code>GrandPiano_asm</code> の変数 <code>open</code> で大屋根の角度（5〜34。一度に大きく変えると解けないので、10 くらいずつ）、<code>Bench_asm</code> の <code>height</code> で椅子の高さ。<code>build_piano.py</code> の <code>BLACK</code> を白にすると白いピアノ</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/RadialEngine/screenshots/e1_hero.jpg"><img src="docs/images/thumbs/radialengine_e1_hero.webp" width="400" loading="lazy" alt="星型 9 気筒の航空エンジン親子コンロッドまで合致でつながり、クランクを回すと 9 本のピストンが動く。"></a><br><b>星型 9 気筒の航空エンジン</b><br>親子コンロッドまで合致でつながり、クランクを回すと 9 本のピストンが動く。<br><b>変え方</b>: <code>Engine_core</code> を開いて「動かしてみる」で回す。<code>build_engine.py</code> の <code>CRANK</code> が初めのクランク角、<code>COLORS</code> の <code>blade</code> がプロペラの色</td>
<td valign="top" width="50%"><a href="Data/PocketWatch/screenshots/w1_hero.jpg"><img src="docs/images/thumbs/pocketwatch_w1_hero.webp" width="400" loading="lazy" alt="スケルトンの懐中時計香箱から脱進機・てんぷまで歯車列が入っている。"></a><br><b>スケルトンの懐中時計</b><br>香箱から脱進機・てんぷまで歯車列が入っている。<br>歯車どうしは連動せず、1 つずつ回る。<br><b>変え方</b>: <code>build_watch.py</code> の <code>COLORS</code> の <code>gold</code> と <code>case</code> を銀色にすると、銀時計</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/l1_hero.jpg"><img src="docs/images/thumbs/locomotive_l1_hero.webp" width="400" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車動輪・連結棒・主連棒・クロスヘッドが連動する。"></a><br><b>4-6-2 テンダー式の蒸気機関車</b><br>動輪・連結棒・主連棒・クロスヘッドが連動する。<br><b>変え方</b>: <code>build_locomotive.py</code> の <code>COLORS</code> の <code>green</code> が塗装、<code>CRANK</code> が動輪の角度</td>
<td valign="top" width="50%"><a href="Data/Orrery/screenshots/o1_hero.jpg"><img src="docs/images/thumbs/orrery_o1_hero.webp" width="400" loading="lazy" alt="太陽系儀惑星ごとの歯車。"></a><br><b>太陽系儀</b><br>惑星ごとに、柱のまわりを回せる。<br>歯数の比は決めてあるが、歯車どうしは連動しない。<br><b>変え方</b>: <code>build_orrery.py</code> の <code>PLANETS</code> が、惑星ごとの軌道の半径・大きさ・歯数・位置の表</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Mansion/screenshots/m1_south.jpg"><img src="docs/images/thumbs/mansion_m1_south.webp" width="400" loading="lazy" alt="5 階建て・20 戸のマンション下の 2 種類の住戸を家具ごと実際に積んである（各階の両端が 4LDK の角部屋、中央の 2 戸が 3LDK で、左右対称）。階段・廊下・部屋を歩いて通れることは check_walk.py で確かめている。"></a><br><b>5 階建て・20 戸のマンション</b><br>下の 2 種類の住戸を家具ごと実際に積んである（各階の両端が 4LDK の角部屋、中央の 2 戸が 3LDK で、左右対称）。階段・廊下・部屋を歩いて通れることは <a href="Data/Mansion/check_walk.py">check_walk.py</a> で確かめている。<br><b>変え方</b>: <code>build_mansion.py</code> の <code>FLOORS</code> が階数（7 階建てでも作れることを確認済み）。図面の表の文字（階数・戸数）は手で直す</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/u1_isometric.jpg"><img src="docs/images/thumbs/unit_u1_isometric.webp" width="400" loading="lazy" alt="マンションの中央の住戸（3LDK）収納・水まわり・家具まで入っている。"></a><br><b>マンションの中央の住戸（3LDK）</b><br>収納・水まわり・家具まで入っている。<br><b>変え方</b>: <code>build_unit.py</code> の <code>COLORS</code> の <code>oak</code> が床、<code>sofa</code> がソファの色。間取りは <code>WALLS</code>（壁）と <code>OPENINGS</code>（窓・扉）の表だが、家具は自動では付いてこない</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/c1_isometric.jpg"><img src="docs/images/thumbs/unit_c1_isometric.webp" width="400" loading="lazy" alt="マンションの角部屋（4LDK）各階の両端の住戸。横にも窓と小さなバルコニーがある。"></a><br><b>マンションの角部屋（4LDK）</b><br>各階の両端の住戸。横にも窓と小さなバルコニーがある。<br><b>変え方</b>: <code>Layout_asm</code> を開き、「配置」で家具を好きな所へ（<a href="#4-組み立てる">4 章</a>）</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g2_cutaway.jpg"><img src="docs/images/thumbs/gearbox_g2_cutaway.webp" width="400" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機減速比 20、インボリュート歯形。軸受とモータの中まで作ってある。"></a><br><b>サーボモータ付きの 2 段遊星減速機</b><br>減速比 20、インボリュート歯形。軸受とモータの中まで作ってある。<br>歯車どうしは連動しない。<br><b>変え方</b>: <code>RearCover</code> の変数 <code>cover</code> で後ろカバーの長さ。<code>build_gearbox.py</code> の <code>STAGES</code> で歯数（太陽 + 遊星 × 2 = 72、太陽 + 72 が遊星の数で割り切れること）。1 段目を 24・24 にすると減速比 16</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Robot/screenshots/r1_hero.jpg"><img src="docs/images/thumbs/robot_r1_hero.webp" width="400" loading="lazy" alt="等身大の人型ロボット全高 約 1.6 m。16 の関節を合致で動かせる。"></a><br><b>等身大の人型ロボット</b><br>全高 約 1.6 m。16 の関節を合致で動かせる。<br><b>変え方</b>: <code>Robot_asm</code> で手足をドラッグ。<code>build_robot.py</code> の <code>POSE</code> が初めの姿勢（関節の角度）、<code>COLORS</code> の <code>accent</code> が差し色</td>
</tr>
</table>

### 作例を変えるには
13 点とも、モデル・図面・作るスクリプトが [Data/](Data/) に入っている。変え方は 2 通り。

- **画面で変える**: 「開く」で文書を開き、変数・寸法・色を直す。元のファイルを残すなら「名前を付けて保存」
- **スクリプトで変える**: `build_*.py` の初めのほうにある色や寸法の表を書き換えて、実行し直す（要るものと実行のしかたは[下](#作例を作り直す)）。
  同じフォルダの `.usda` が上書きされる。元に戻すには `git checkout -- Data/<フォルダ>`

見た目のための作例なので、どんな値でも形になるわけではない。無理な値では、フィーチャーがエラーになって止まる。

### スポーツカーの色を変える

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_paint.webp"><img src="docs/images/thumbs/car_paint.webp" width="400" loading="lazy" alt="一色に塗り替える: 屋根と車体を青にして、アセンブリに反映したところ。ミラーは別の部品なので、まだ赤い"></a><br><b>一色に塗り替える</b>: 屋根と車体を青にして、アセンブリに反映したところ。ミラーは別の部品なので、まだ赤い</td>
<td valign="top" width="50%"><a href="docs/images/features/car_paint_face.webp"><img src="docs/images/thumbs/car_paint_face.webp" width="400" loading="lazy" alt="面ごとに塗り分ける: 面を右クリックして「この面の色」"></a><br><b>面ごとに塗り分ける</b>: 面を右クリックして「この面の色」</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/s1_multicolor.jpg"><img src="docs/images/thumbs/sportscar_s1_multicolor.webp" width="400" loading="lazy" alt="配色の失敗例: 全部の面に違う色を付けると、こうなる"></a><br><b>配色の失敗例</b>: 全部の面に違う色を付けると、こうなる</td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/s2_multicolor_rear.jpg"><img src="docs/images/thumbs/sportscar_s2_multicolor_rear.webp" width="400" loading="lazy" alt="配色の失敗例（後ろ）: 後ろから見ても、失敗している"></a><br><b>配色の失敗例（後ろ）</b>: 後ろから見ても、失敗している</td>
</tr>
</table>

**一色に塗り替える（画面で）**

1. `Data/SportsCar/Car_asm.usda` と `Body.usda` を開く
2. Body のツリーで「車体」を右クリック →「外観: 車体 の色…」→ 色を選ぶ（「その他の色…」で自由な色）。「屋根」も同じように
3. ミラーは `MirrorL.usda`・`MirrorR.usda` の「ミラーの外装」。ホイールはスポーク 1 本ずつに色が付いているので、まとめて変えるなら次のスクリプトで
4. Car_asm に戻って「はい」を押すと、組み立てた車の色も変わる

**一色に塗り替える（スクリプトで）**: [build_car.py](Data/SportsCar/build_car.py) の `COLORS` の `"paint"` を書き換えて実行すると、車体とミラーがまとめて変わる。
`rim`（ホイール）・`caliper`（ブレーキ）・`leather`（内装）も同じ。Blender の絵のつやは色ごとに決めているので、
[render_pictures.py](Data/SportsCar/render_pictures.py) の `LOOK` にも新しい色を足す。

**塗り分ける（失敗例）**: 塗り分けはできるが、似合う色を選んでくれるわけではない。12 色を順に付けただけの失敗作が `Car_multicolor.usda`。作り方は [build_multicolor.py](Data/SportsCar/build_multicolor.py)。
色は面ごとにしか付かないので、色の変わる所に幅 2 mm の溝を切って面を分けてから、面ごとに塗っている。
色の表（`PALETTE`）を 2〜3 色に減らすだけでも、ずっと落ち着く。

> **できないこと**: 絵や模様を貼ること、色のぼかし。溝は塗装の線でなく本物のすき間で、溝を足した分だけ開くのも遅い（開発に使っている PC で、元の車が約 20 秒、塗り分けた車が約 40 秒）。

写真のような絵は、アプリから書き出した GLB を Blender（Cycles）で描いたものです。ほかの向きの絵と図面は、各作例の `screenshots` フォルダにあります。

ちなみに、ここの作例は設計も色選びも全部 AI の仕事です。人間は注文だけして、お茶を飲んでいました。配色の失敗例も、もちろん AI の作品です。

※ 作例はすべて AI エージェントがこのアプリの API を使って生成したもので、**設計として実用レベルではありません**
（寸法・構造・部品の構成は見た目のための仮のもので、強度・可動範囲・施工などは検討していません）。

### 作例を作り直す
モデル（`.usda`）・図面・生成スクリプト・スクリーンショットは、すべてサンプルとして [Data/](Data/) に付属しています
（`RadialEngine`・`PocketWatch`・`Locomotive`・`Orrery`・`Mansion`・`Unit`・`Robot`・`Gearbox`・`GrandPiano`・`SportsCar`・`FighterJet`・`Rocket`）。本体をビルドしてから（`cargo build --release`）、リポジトリ直下で次のように
実行すると、どれも 1 から作り直せます（numpy を入れた Python が要ります。共通の道具は [Data/sample_kit.py](Data/sample_kit.py)。画面の撮影には playwright も）:
```
python Data/RadialEngine/build_engine.py       :: モデル
python Data/RadialEngine/build_drawing.py      :: 図面と PDF
python Data/RadialEngine/take_screenshots.py   :: 画面の撮影
python Data/take_feature_screenshots.py        :: この README の、機能を紹介する画面（pillow も要る）
python Data/RadialEngine/render_pictures.py    :: 写真のような絵（Blender 5 が要る）
```
ほかの作例も、それぞれのフォルダの `build_*.py` で作れます。

- 計画: [docs/PLAN.md](docs/PLAN.md)
- 仕様: [docs/SPEC.md](docs/SPEC.md)
- 設計判断: [docs/DECISIONS.md](docs/DECISIONS.md)
- 開発の引き継ぎ: [CLAUDE.md](CLAUDE.md)

## 謝辞
### Blender
この README の写真のような絵は、**すべて [Blender](https://www.blender.org/) の Cycles が描いたもの**です。このアプリは形と色を渡しているだけで、
光・反射・ガラス・影の美しさは、Blender の力です。これほどの道具を、長年にわたって自由に使える形で作り続けている Blender の開発者・Blender Foundation・
支えているコミュニティの皆さんに、深く感謝します。フィーチャーの再生成のしくみを考えるときも、Blender の Depsgraph の設計を手本として挙げています。

### 参考にしたコードと文献
コードは写していませんが、考え方・設計・答え合わせで、次のものに助けられました。作った方々に感謝します。

| 参考にしたもの | 助けられた所 |
|---|---|
| [solidcore](https://github.com/tangency-labs/solidcore) | 自作の形状カーネルができるまで、形状の計算を任せていた。置き換えのときは、答えを比べる目安にした |
| [usd-brep](https://github.com/NVIDIA-Omniverse/usd-brep) | いちばん初めの形状カーネル。このアプリの土台は、これの上で作った |
| [truck](https://github.com/ricosjp/truck) | カーネルの層の分け方、曲線を包んで面にする考え、ブーリアンの段の分け方 |
| [Open CASCADE Technology](https://github.com/Open-Cascade-SAS/OCCT) | 書き出した STEP の答え合わせ。面やエッジを、隣の要素で見分ける考え |
| [FreeCAD](https://github.com/FreeCAD/FreeCAD) と [realthunder 氏](https://github.com/realthunder/FreeCAD)の設計文書 | 形が変わっても、面・エッジの名前を保つ考え |
| Cascaval ほか「A Lineage-Based Referencing DSL for Computer-Aided Design」（PLDI 2023） | 参照を「条件」とみなす考え |
| Marcheix「A Persistent Naming of Shells」（2006） | 名前の対応のさせ方の比較 |
| [Linux](https://www.kernel.org/)・[Git](https://git-scm.com/)・[SQLite](https://www.sqlite.org/) | ソースの分け方、段ごとに 1 ファイルにする形、成り立つはずのことをその場で確かめる習慣 |
| [OpenUSD](https://openusd.org/) | 保存形式 |

デスクトップ版は [Tauri](https://tauri.app/) に、文字・圧縮・JSON などは Rust のライブラリ（[Cargo.toml](core/agentcad_app/Cargo.toml)）に支えられています。
操作の流れは SOLIDWORKS を手本にしました（本プロジェクトは Dassault Systèmes 社とは関係ありません。製品名は各社の商標です）。
詳しくは [カーネルの設計](docs/KERNEL.md) の 5 章と [設計判断](docs/DECISIONS.md) に書いています。

## 必要なもの
- [Rust](https://rustup.rs/) 1.100 以上（古ければ `rustup update stable`）と C コンパイラ（Windows は Visual Studio の C++ ビルドツール、macOS は Xcode のコマンドラインツール）
- Python 3.12 は、AI アシスタント・テスト・作例を作るスクリプトを使うときだけ
- Windows と macOS で開発しています。Linux では確かめていませんが、同じ手順のはずです

## 起動（Windows）
リポジトリ直下で:
```
run.bat --demo
```
初めてのとき（とコードを変えたとき）はビルドしてから、ブラウザが開き、デモ部品（板・ボス・穴・フィレット）が表示されます。
`run.bat --demo car` なら車のデモ部品（新規 ▾ →「デモ（車）」でも作れます）。終了はコンソールで Ctrl+C。
中身は `cargo run --release -- --demo` で、macOS・Linux でも同じように動きます。

## AI アシスタント
標準ツールバーの「AI」（または 新規 ▾ →「AI で作成…」）で右にパネルが開きます。初回は ⚙ で API キーを入れてください
（Claude なら Anthropic の API キー。既定のモデルは claude-opus-5-5）。接続先を「OpenAI 互換」にすると ChatGPT や、
Ollama・LM Studio などの手元のモデルも使えます（接続先 URL を設定）。設定は `~/.agentcad/agent.json` に保存されます。

AI は、公開している作例と同じ Python の道具（[modeling.py](plugins/ai/agent/modeling.py)）で形を書き、画像で確かめながら直します。
1 回の実行は、1 回の「元に戻す」で取り消せます。

> **できないこと**: API キー（または手元のモデル）が無いと動きません。利用料は接続先に直接かかります。できた形が正しいか・使えるかは保証されないので、
> 寸法は人が確かめてください。

AI アシスタントはプラグイン（[plugins/ai](plugins/ai)）で、Python 3.12 の別のプロセスとして動きます:
```
pip install -r plugins\ai\requirements.txt
```
PATH の `python` と違うものを使うなら、リポジトリ直下に `agentcad.config.json` を作ります（例: `agentcad.config.example.json`）:
```json
{ "python": "C:\\path\\to\\venv\\Scripts\\python.exe" }
```
Python が無くても、ほかの機能はそのまま使えます。

## テスト
リポジトリ直下で:
```
cargo test -p agentcad-core -p agentcad-brep -p agentcad-app  :: ソルバ・スケッチ・合致・カーネル・図面
cargo build                             :: Python のテストが話す相手の実行ファイル
pip install numpy pytest ruff
cd core
python -m pytest                        :: HTTP 越しの API
python -m pytest -m slow                :: 作例をすべて開く
python -m pytest ..\plugins\ai\tests    :: AI アシスタント（偽のモデルで）
ruff check .. && ruff format --check ..
```
画面の確認 `python scripts\ui_smoke.py <出力先>` は playwright と Chrome も要ります。

再生成の速度を測る: `cargo build --release` のあと `python scripts\bench_regen.py`

## 操作
| 操作 | 方法 |
|---|---|
| ツールバー | 1 段目 = 新規・開く・保存・元に戻す。2 段目 = タブ（フィーチャー / スケッチ / アセンブリ）。表示の切り替えは 3D ビューの上の中央 |
| 回転 / パン / ズーム | 中ドラッグ / Ctrl+中ドラッグ（または右ドラッグ）/ ホイール（Shift+中ドラッグ） |
| 表示方向 | Ctrl+1〜7（正面・背面・左・右・平面・底面・等角）、Ctrl+8 = 選んだ面・平面に正対、F = 全体表示 |
| 描画モード | 表示スタイルのメニューの下。自動・品質優先・速度優先（PC の性能に合わせて選ぶ） |
| よく使うキー | S = カーソルの近くにコマンドのバー、Enter = 確定 / 直前のコマンドの繰り返し、スペース = 表示方向のメニュー、Esc = やめる |
| スケッチを始める | 面かツリーの平面を選んで「スケッチ」 |
| フィーチャーを作る | ボタンを押す → 右のパネルで値を変える → ✓（Enter）で確定 / ✗（Esc）で取り消し |
| 対象の選び方 | 先に選んでからボタンでも、ボタンを押してから選んでもよい。押し出しなどは、平面か平らな面を選ぶとスケッチから始まる。フィレット・面取りは面を選ぶとまわりのエッジ全部 |
| 寸法を 3D で直す | 面かツリーのフィーチャーをダブルクリック → 寸法が 3D に出る → 寸法をダブルクリックして値か式。Esc で消す |
| パターン・ミラー | 元の押し出し・カットをツリーで選んでボタン。向き・軸・平面は右のパネルで選ぶ |
| スケッチの拘束 | 要素をクリック（Ctrl で追加。赤い点の原点も選べる）→ 右のパネルに付けられる拘束のボタンが出る |
| スケッチの寸法 | スケッチのタブの「スマート寸法」（D）→ 要素をクリック → 置く所をクリック → 値。例: 原点と矩形の辺 → 置く → 20 |
| 大きさを打って描く | 1 点目を置いて数字を打ち Enter（線 = 長さ、円 = 直径、矩形 = 「40, 25」）。寸法も付く |
| スナップ | 描くとき、線の中点・円の中心・端点（自分・ほかのスケッチ・モデルのエッジ）に自動で吸い付き、拘束が付く。既存の点と縦・横に揃うと青い点線（推測線） |
| 寸法の相手 | スマート寸法で、ほかのスケッチやモデルの点・エッジ（角・中点・円の中心・直線エッジ）もクリックできる。モデルが変わると追従 |
| 選択フィルタ | 3D ビューの上の左端。面だけ / エッジだけ / 頂点だけ にできる |
| ループ・別の選択 | エッジを右クリック → ループを選択 / 正接の連続を選択。面を右クリック → 別の選択（奥の面を選ぶ） |
| 計測・質量特性 | 評価のタブ。計測は面・エッジ・頂点をクリック（2 つで距離・角度）、Esc で終了 |
| 配置 | アセンブリのタブの「配置」: 部品をつかむと、床・台の上をなぞり、壁や隣の部品にぴったり付く。矢印でずらす、輪で回す、R で 90°。まわりとのすき間（mm）も出る。家具や設備の置き場所を決めるのに使う |
| アセンブリの道具 | アセンブリのタブ: 直線 / 円形パターン（部品）・干渉チェック。部品の一覧の ⧉ で複製、合致の一覧で名前をクリックすると合致を編集。Tab でカーソルの下の部品を隠し、Shift+Tab ですべて出す |
| サブアセンブリ・ファイル | 部品の一覧の下で、開いているパートかアセンブリを選んで「部品を追加」。保存したファイルは「ファイル…」。置いたアセンブリは 1 つの固まりとして動き、中の面にも合致を付けられる |
| 動かしてみる | アセンブリのタブの「動かしてみる」: 部品をドラッグで、軸のまわりに回すか、合致が残している向きに滑らせる（Alt で別の動き）。当たりは無視。Esc で元に戻る |
| スイープ | 経路のスケッチ（つながった線・円弧）と、経路の始点に垂直な断面のスケッチ（閉じた輪郭）を描く → 断面のスケッチを選んで「スイープ」→ ✓。カットは右のパネルの操作で |
| ロフト | つなぐ形（閉じた輪郭を 1 つずつ）を、離れた参照平面に描く →「ロフト」→ 右のパネルで順番を直して ✓ |
| リブ | 壁と壁の間に開いた線を描く →「リブ」→ 厚さを決めて ✓。線の両端は壁まで自動で延びる |
| 勾配 | 押し出しの右のパネルの「勾配」、または「抜き勾配」で面と中立面（大きさの変わらない平面）を選ぶ |
| スプライン・文字 | スプラインは通る点を順にクリック（Enter で終了、最初の点で閉じる）。文字は置く所をクリックして打つ。書体・高さは右のパネルで。押し出すと浮き彫り、カットで彫り込み |
| 図面 | パートかアセンブリを開いて 新規 ▾ → 図面（標準 3 面図つき）。図面のタブ: モデルビュー・投影図・断面図（ハッチング付き）・詳細図・スマート寸法・注記・PDF 出力・DXF（用紙どおり / 実寸 1:1）。断面図・詳細図は元のビューの上をクリックして切断線・円を描く。縮尺・用紙・中心線の表示・切らない部品は右のパネル。ビューはドラッグで移動、ホイールで拡大 |
| 2 次元 CAD | 新規 ▾ → 図面（白紙）。「作図」のタブで、スケッチと同じ道具（直線・円・矩形・トリム・オフセット・パターンなど）を使い、実寸の mm で描く（縮尺はシートの設定）。スマート寸法（D）の値を直すと形も変わる。線の種類（外形線・細線・かくれ線・中心線・想像線）、ハッチング（囲まれた所をクリック）、注記・引出線。寸法を選ぶと、右のパネルで「4×」「H7」などの文字と公差を付けられる。モデルの図面に描き足すこともできる |
| 穴ウィザード | 面を選んで「穴ウィザード」→ 穴の位置に点を置く → スケッチ終了 → 右のパネルで種類（ザグリ・皿・キリ・ねじ下穴・ドリル）とサイズ（M2〜M20）→ ✓ |
| ほかのスケッチ | 使っていないスケッチは表示、ツリーで選んだスケッチは必ず表示。右クリックで表示 / 非表示。スケッチ中はその点・線にスナップ（参照先に追従） |
| 合致 | アセンブリで「📎 合致」→ 面を 2 つクリック → 部品が動く → ポップアップで種類・値・整列 → ✓（続けて次）/ ✗。終わるときは右の ✓。距離・角度には `=gap * 2` のような式も使える（アセンブリのグローバル変数） |
| 小窓とタブ | 開いた文書は、1 つのウィンドウの中の小窓になる（部品の「開く」も）。上のメニューは共通で、手前の文書に合わせて替わる。タブで切り替え、右端のボタンで重ねる・上下 / 左右に並べる・元の大きさに戻す。Ctrl+Tab（ブラウザでは Ctrl+F6）で次の小窓。タブの右クリックか「⧉」で別のウィンドウに出せる |
| アセンブリの更新 | 部品を変えてアセンブリに戻ると、更新するかを聞く。「いいえ」なら前の形のままで、「再構築」（Ctrl+B）を押すと更新する。聞かずに更新する設定は「再構築」の右の ▾ |
| メニュー | ツリーや 3D で右クリック（編集・名前の変更・抑制・削除・この面にスケッチ など） |
| 順番の入れ替え | ツリーでフィーチャーをドラッグ（使っているスケッチも一緒に動く）。スケッチはフィーチャーの ▸ を開くと出る |
| 名前の変更 / 削除 | F2 / Del |

ブラウザで開いた場合、Ctrl+1〜8 はブラウザのタブ切り替えに取られることがあります（デスクトップ版では使えます。
ツールバーの「表示方向」からも選べます）。

## デスクトップ版（Tauri）
ブラウザの代わりに専用のウィンドウで動かせます。必要なもの: Node.js、[pnpm](https://pnpm.io/ja/)、[Rust](https://rustup.rs/) 1.100 以上、Visual Studio の C++ ビルドツール。

```
cd app
pnpm install
pnpm tauri dev      :: 開発用に起動
pnpm tauri build    :: 実行ファイルを作る → target\release\agentcad-desktop.exe
pnpm release        :: ビルドして、実行ファイルをリポジトリ直下の dist\ にコピー
```

実行ファイルはリポジトリの中に置いたまま使います（`app/web` と `plugins` を探します）。
別の場所に置くときは環境変数 `AGENTCAD_ROOT` にリポジトリの場所を設定してください。

## macOS
リポジトリ直下で:
```
cargo run --release -- --demo
```
デスクトップ版は上の「デスクトップ版（Tauri）」と同じ手順です。

## ほかのソフトとのやりとり（STEP・STL・3MF・GLB・OBJ）
- **ほかの CAD と（STEP）**: 保存ボタンの横の ▾ →「STEP で書き出し…」（AP242。曲面のまま、部品の配置と色つき）。「開く」で `.step` / `.stp` を選ぶと、
  部品が 1 つならパート、いくつもあればアセンブリになります。取り込んだ形は普通の立体で、カットやフィレットもできます
  （元のフィーチャーの履歴は入っていません。サブアセンブリの段は平らになります）
- **書き出し**: 保存ボタンの横の ▾ →「STL / 3MF / GLB / OBJ で書き出し…」。パートもアセンブリも書き出せます（単位 mm。
  GLB は glTF の決まりでメートル）。3D プリンタには 3MF（部品ごと・色つき）か STL、Blender でのレンダリングには GLB（下記）。
  OBJ はほかのソフト向け（色は同じ名前の `.mtl`）。
  同じメニューの「細かさ」で曲面の三角形の細かさ（粗い / 標準 / 細かい）を選べます
- **写真のようなレンダリング（Blender）**: 細かさを「細かい」にして GLB で書き出し、Blender の ファイル → インポート →
  glTF 2.0 で読みます。部品ごとのオブジェクトになり、色はマテリアルに、曲面はなめらか・稜線は角が立った状態で入るので、
  手直しは要りません。照明・カメラ・質感を Blender で付けて Cycles でレンダリングします
- **読み込み**: 「開く」で `.stl` / `.3mf` / `.obj` を選ぶと、取り込んだ形（インポート）の新しいパートになります。
  表示・計測・面へのスケッチ・アセンブリの部品と合致・図面に使えますが、形を変える操作（押し出しの追加・カット・フィレットなど）はできません

## 保存形式

保存していない変更は 10 秒ごとに別の場所へ控えを取り、アプリが落ちたときは次の起動で戻せます（元のファイルは変わりません）。
USD のテキスト形式（`.usda`）。パートはフィーチャー定義・表示メッシュ（BRep は書かない。開くとフィーチャーから作り直す）、
アセンブリはパートを reference します（詳細: [docs/SPEC.md](docs/SPEC.md) 8 章）。旧形式の `.ucpart` / `.ucasm` も開けます。

## ライセンス
[PolyForm Noncommercial 1.0.0](LICENSE)。個人の利用・研究・教育などの非商用の目的に限って使えます。**商用利用はできません。**
依存ライブラリは、それぞれのライセンスに従います。

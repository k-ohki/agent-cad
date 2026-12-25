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

**1 つのウィンドウに、アセンブリ・部品・図面を並べる**<br>
開いた文書は、1 つのウィンドウの中の小窓になる。上のメニューは共通で、手前の文書（パート・アセンブリ・図面）に合わせて替わる。タブは、アセンブリごとに色が付く。

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows.png"><img src="docs/images/thumbs/gearbox_ui_windows.webp" width="400" loading="lazy" alt="1 つのウィンドウに、アセンブリ・部品・図面を並べる: 減速機のアセンブリ（断面表示）・後ろカバー・組立図。手前は後ろカバー"></a><br>減速機のアセンブリ（断面表示）・後ろカバー・組立図。手前は後ろカバー</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_ask.png"><img src="docs/images/thumbs/gearbox_ui_windows_ask.webp" width="400" loading="lazy" alt="1 つのウィンドウに、アセンブリ・部品・図面を並べる: カバーを 20 mm 長くしてアセンブリに戻ると、更新するかを聞く"></a><br>カバーを 20 mm 長くしてアセンブリに戻ると、更新するかを聞く</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_updated.png"><img src="docs/images/thumbs/gearbox_ui_windows_updated.webp" width="400" loading="lazy" alt="1 つのウィンドウに、アセンブリ・部品・図面を並べる: 「はい」で、アセンブリもカバーが伸びる。図面の寸法は 266 から 286 に変わっている"></a><br>「はい」で、アセンブリもカバーが伸びる。図面の寸法は 266 から 286 に変わっている</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_windows.png"><img src="docs/images/thumbs/unit_ui_windows.webp" width="400" loading="lazy" alt="1 つのウィンドウに、アセンブリ・部品・図面を並べる: 4LDK の平面図の寸法を見ながら、家具を置く"></a><br>4LDK の平面図の寸法を見ながら、家具を置く</td>
</tr>
</table>

試すには:

1. 「開く」で `Data/Gearbox/Gearbox_drawing.usda`（組立図）を開き、続けて同じフォルダの `Gearbox_asm.usda` と `RearCover.usda` を開く
2. タブの右端のボタンで「左右に並べる」か「上下に並べる」。小窓は、題名の帯で動かし、端で大きさを変えられる
3. RearCover の左の欄の「グローバル変数」で、`cover` を 32 から 52 にする
4. Gearbox_asm の小窓をクリックし、「はい」を押す。図面は、聞かずに追従する

作例（画像をクリックすると大きく表示）:

**再利用ロケットと発射台（オリジナルのデザイン）**<br>
全高 48.5 m・直径 4.2 m の 2 段式。1 段目は格子フィンと 4 本の脚で、宇宙船は耐熱タイルとフラップで宇宙から戻り、どちらも垂直に着陸する。打ち上げ・着陸・飛行の姿と、整備塔のある発射台のアセンブリがある。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r1_pad.jpg"><img src="docs/images/thumbs/rocket_r1_pad.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 発射台に立つ"></a><br>発射台に立つ</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r2_dusk.jpg"><img src="docs/images/thumbs/rocket_r2_dusk.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 夕景"></a><br>夕景</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r4_touchdown.jpg"><img src="docs/images/thumbs/rocket_r4_touchdown.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 1 段目の着陸噴射"></a><br>1 段目の着陸噴射</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r3_landing_pads.jpg"><img src="docs/images/thumbs/rocket_r3_landing_pads.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 着陸場に戻った 2 機"></a><br>着陸場に戻った 2 機</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r5_entry.jpg"><img src="docs/images/thumbs/rocket_r5_entry.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 宇宙船の耐熱タイル"></a><br>宇宙船の耐熱タイル</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r6_table.jpg"><img src="docs/images/thumbs/rocket_r6_table.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 発射架台と炎の偏向板"></a><br>発射架台と炎の偏向板</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r7_arm.jpg"><img src="docs/images/thumbs/rocket_r7_arm.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 乗り込みの通路"></a><br>乗り込みの通路</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r8_engines.jpg"><img src="docs/images/thumbs/rocket_r8_engines.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 着陸脚とエンジン 9 基"></a><br>着陸脚とエンジン 9 基</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_assembly.png"><img src="docs/images/thumbs/rocket_ui_assembly.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: アプリで開いた発射台"></a><br>アプリで開いた発射台</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_ship.png"><img src="docs/images/thumbs/rocket_ui_ship.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: アプリで開いた宇宙船"></a><br>アプリで開いた宇宙船</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/drawing.png"><img src="docs/images/thumbs/rocket_drawing.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: ロケットの全体図（三面図・部品表）"></a><br>ロケットの全体図（三面図・部品表）</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_drawing.png"><img src="docs/images/thumbs/rocket_ui_drawing.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: アプリの図面の画面"></a><br>アプリの図面の画面</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/pad_drawing.png"><img src="docs/images/thumbs/rocket_pad_drawing.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: 発射台の全体図（断面・架台の詳細・部品表）"></a><br>発射台の全体図（断面・架台の詳細・部品表）</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_pad_drawing.png"><img src="docs/images/thumbs/rocket_ui_pad_drawing.webp" width="200" loading="lazy" alt="再利用ロケットと発射台（オリジナルのデザイン）: アプリで開いた発射台の図面"></a><br>アプリで開いた発射台の図面</td>
</tr>
</table>

**スポーツカー（オリジナルのデザイン）**<br>
全長 4.5 m のミッドシップ。ボンネット・フェンダー・肩・裾の線を先に決め、20 の断面をロフトして車体にしている。窓とライトのカバーは、同じ面を「共通部分」で切り抜いたもの。4 輪が回り、変数で前輪の向きが変わる。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c1_hero.jpg"><img src="docs/images/thumbs/sportscar_c1_hero.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 斜め前から"></a><br>斜め前から</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c2_rear.jpg"><img src="docs/images/thumbs/sportscar_c2_rear.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 斜め後ろから"></a><br>斜め後ろから</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c3_side.jpg"><img src="docs/images/thumbs/sportscar_c3_side.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 真横から"></a><br>真横から</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c4_front.jpg"><img src="docs/images/thumbs/sportscar_c4_front.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 前から"></a><br>前から</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c5_above.jpg"><img src="docs/images/thumbs/sportscar_c5_above.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 後ろの窓から見えるエンジン"></a><br>後ろの窓から見えるエンジン</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c6_wheel.jpg"><img src="docs/images/thumbs/sportscar_c6_wheel.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 前輪とブレーキ"></a><br>前輪とブレーキ</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c7_cockpit.jpg"><img src="docs/images/thumbs/sportscar_c7_cockpit.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 内装（車体を外したところ）"></a><br>内装（車体を外したところ）</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c8_inside.jpg"><img src="docs/images/thumbs/sportscar_c8_inside.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: エンジン・床・足まわり"></a><br>エンジン・床・足まわり</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/ui_assembly.png"><img src="docs/images/thumbs/sportscar_ui_assembly.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/ui_body.png"><img src="docs/images/thumbs/sportscar_ui_body.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 車体のパート"></a><br>車体のパート</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/ui_wheel.png"><img src="docs/images/thumbs/sportscar_ui_wheel.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 車輪のパート"></a><br>車輪のパート</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/drawing.png"><img src="docs/images/thumbs/sportscar_drawing.webp" width="200" loading="lazy" alt="スポーツカー（オリジナルのデザイン）: 四面図（断面・部品表）"></a><br>四面図（断面・部品表）</td>
</tr>
</table>

**戦闘機（オリジナルのデザイン）**<br>
全長 19 m の双発機。機首から翼の付け根まで流れる稜線で胴体をロフトし、吸気口は四角から丸へ変わる。脚を下ろした姿と飛んでいる姿の 2 つのアセンブリがある。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j1_flight.jpg"><img src="docs/images/thumbs/fighterjet_j1_flight.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 雲の上を飛ぶ"></a><br>雲の上を飛ぶ</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j4_burner.jpg"><img src="docs/images/thumbs/fighterjet_j4_burner.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 推力を上げたところ"></a><br>推力を上げたところ</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j3_above.jpg"><img src="docs/images/thumbs/fighterjet_j3_above.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 上から"></a><br>上から</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j2_hangar.jpg"><img src="docs/images/thumbs/fighterjet_j2_hangar.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 脚を下ろした姿"></a><br>脚を下ろした姿</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j6_front.jpg"><img src="docs/images/thumbs/fighterjet_j6_front.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 正面"></a><br>正面</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j5_cockpit.jpg"><img src="docs/images/thumbs/fighterjet_j5_cockpit.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 操縦席"></a><br>操縦席</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j7_nozzle.jpg"><img src="docs/images/thumbs/fighterjet_j7_nozzle.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 推力の出口と尾翼"></a><br>推力の出口と尾翼</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j8_gear.jpg"><img src="docs/images/thumbs/fighterjet_j8_gear.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 吸気口と脚"></a><br>吸気口と脚</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/ui_assembly.png"><img src="docs/images/thumbs/fighterjet_ui_assembly.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/ui_body.png"><img src="docs/images/thumbs/fighterjet_ui_body.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 機体のパート"></a><br>機体のパート</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/drawing.png"><img src="docs/images/thumbs/fighterjet_drawing.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: 四面図（断面・部品表）"></a><br>四面図（断面・部品表）</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/ui_drawing.png"><img src="docs/images/thumbs/fighterjet_ui_drawing.webp" width="200" loading="lazy" alt="戦闘機（オリジナルのデザイン）: アプリの図面の画面"></a><br>アプリの図面の画面</td>
</tr>
</table>

**コンサートグランドピアノ**<br>
長さ 2.74 m、88 鍵・230 本の弦。鍵盤・アクション・大屋根などはサブアセンブリで、大屋根の角度を変えると突上棒が追従する。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p1_hero.jpg"><img src="docs/images/thumbs/grandpiano_p1_hero.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p2_plate.jpg"><img src="docs/images/thumbs/grandpiano_p2_plate.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: 弦と鋳物のフレーム（大屋根を外したところ）"></a><br>弦と鋳物のフレーム（大屋根を外したところ）</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p4_strings.jpg"><img src="docs/images/thumbs/grandpiano_p4_strings.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: 交差する弦とダンパー"></a><br>交差する弦とダンパー</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p3_keys.jpg"><img src="docs/images/thumbs/grandpiano_p3_keys.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: 鍵盤（和音を弾いているところ）"></a><br>鍵盤（和音を弾いているところ）</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p5_action.jpg"><img src="docs/images/thumbs/grandpiano_p5_action.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: ハンマーとアクション"></a><br>ハンマーとアクション</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p7_desk.jpg"><img src="docs/images/thumbs/grandpiano_p7_desk.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: 透かし彫りの譜面台"></a><br>透かし彫りの譜面台</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p6_pedals.jpg"><img src="docs/images/thumbs/grandpiano_p6_pedals.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: ペダルと脚"></a><br>ペダルと脚</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_assembly.png"><img src="docs/images/thumbs/grandpiano_ui_assembly.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_plate.png"><img src="docs/images/thumbs/grandpiano_ui_plate.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: フレームのパート"></a><br>フレームのパート</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_action.png"><img src="docs/images/thumbs/grandpiano_ui_action.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: アクションのサブアセンブリ"></a><br>アクションのサブアセンブリ</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/drawing.png"><img src="docs/images/thumbs/grandpiano_drawing.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: 組立図（断面・アクションの詳細図）"></a><br>組立図（断面・アクションの詳細図）</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_drawing.png"><img src="docs/images/thumbs/grandpiano_ui_drawing.webp" width="200" loading="lazy" alt="コンサートグランドピアノ: アプリの図面の画面"></a><br>アプリの図面の画面</td>
</tr>
</table>

**星型 9 気筒の航空エンジン**<br>
親子コンロッドまで合致でつながり、クランクを回すと 9 本のピストンが動く。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e1_hero.jpg"><img src="docs/images/thumbs/radialengine_e1_hero.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e2_closeup.jpg"><img src="docs/images/thumbs/radialengine_e2_closeup.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: シリンダーとプッシュロッド"></a><br>シリンダーとプッシュロッド</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e3_rear.jpg"><img src="docs/images/thumbs/radialengine_e3_rear.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: 後ろ側"></a><br>後ろ側</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e4_cutaway.jpg"><img src="docs/images/thumbs/radialengine_e4_cutaway.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: カットモデル"></a><br>カットモデル</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/ui_section.png"><img src="docs/images/thumbs/radialengine_ui_section.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: アプリの断面表示"></a><br>アプリの断面表示</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/ui_cylinder.png"><img src="docs/images/thumbs/radialengine_ui_cylinder.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: シリンダーのパート"></a><br>シリンダーのパート</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/drawing.png"><img src="docs/images/thumbs/radialengine_drawing.webp" width="200" loading="lazy" alt="星型 9 気筒の航空エンジン: 組立図（クランクまで切った断面図）"></a><br>組立図（クランクまで切った断面図）</td>
</tr>
</table>

**スケルトンの懐中時計**<br>
香箱から脱進機・てんぷまで歯車列が入っている。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/w1_hero.jpg"><img src="docs/images/thumbs/pocketwatch_w1_hero.webp" width="200" loading="lazy" alt="スケルトンの懐中時計: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/w2_movement.jpg"><img src="docs/images/thumbs/pocketwatch_w2_movement.webp" width="200" loading="lazy" alt="スケルトンの懐中時計: ムーブメント"></a><br>ムーブメント</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/w3_balance.jpg"><img src="docs/images/thumbs/pocketwatch_w3_balance.webp" width="200" loading="lazy" alt="スケルトンの懐中時計: てんぷ・ひげぜんまいと受け"></a><br>てんぷ・ひげぜんまいと受け</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/ui_movement.png"><img src="docs/images/thumbs/pocketwatch_ui_movement.webp" width="200" loading="lazy" alt="スケルトンの懐中時計: アプリで開いたムーブメント"></a><br>アプリで開いたムーブメント</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/ui_balance.png"><img src="docs/images/thumbs/pocketwatch_ui_balance.webp" width="200" loading="lazy" alt="スケルトンの懐中時計: てんぷのパート"></a><br>てんぷのパート</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/drawing.png"><img src="docs/images/thumbs/pocketwatch_drawing.webp" width="200" loading="lazy" alt="スケルトンの懐中時計: 組立図（断面・脱進機の詳細図）"></a><br>組立図（断面・脱進機の詳細図）</td>
</tr>
</table>

**4-6-2 テンダー式の蒸気機関車**<br>
動輪・連結棒・主連棒・クロスヘッドが連動する。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l1_hero.jpg"><img src="docs/images/thumbs/locomotive_l1_hero.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l2_running_gear.jpg"><img src="docs/images/thumbs/locomotive_l2_running_gear.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: 動輪と弁装置まわり"></a><br>動輪と弁装置まわり</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l3_front.jpg"><img src="docs/images/thumbs/locomotive_l3_front.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: 正面"></a><br>正面</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l4_cab.jpg"><img src="docs/images/thumbs/locomotive_l4_cab.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: 運転室とテンダー"></a><br>運転室とテンダー</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/ui_assembly.png"><img src="docs/images/thumbs/locomotive_ui_assembly.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/ui_boiler.png"><img src="docs/images/thumbs/locomotive_ui_boiler.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: ボイラーのパート"></a><br>ボイラーのパート</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/drawing.png"><img src="docs/images/thumbs/locomotive_drawing.webp" width="200" loading="lazy" alt="4-6-2 テンダー式の蒸気機関車: 形式図（部品表・軸距）"></a><br>形式図（部品表・軸距）</td>
</tr>
</table>

**太陽系儀**<br>
惑星ごとの歯車で公転の速さが変わる。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/o1_hero.jpg"><img src="docs/images/thumbs/orrery_o1_hero.webp" width="200" loading="lazy" alt="太陽系儀: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/o2_gears.jpg"><img src="docs/images/thumbs/orrery_o2_gears.webp" width="200" loading="lazy" alt="太陽系儀: 惑星を回す歯車の塔"></a><br>惑星を回す歯車の塔</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/o3_planets.jpg"><img src="docs/images/thumbs/orrery_o3_planets.webp" width="200" loading="lazy" alt="太陽系儀: 太陽と惑星"></a><br>太陽と惑星</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/ui_assembly.png"><img src="docs/images/thumbs/orrery_ui_assembly.webp" width="200" loading="lazy" alt="太陽系儀: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/ui_saturn.png"><img src="docs/images/thumbs/orrery_ui_saturn.webp" width="200" loading="lazy" alt="太陽系儀: 土星のパート"></a><br>土星のパート</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/drawing.png"><img src="docs/images/thumbs/orrery_drawing.webp" width="200" loading="lazy" alt="太陽系儀: 組立図（軌道・歯車の塔の詳細図）"></a><br>組立図（軌道・歯車の塔の詳細図）</td>
</tr>
</table>

**5 階建て・20 戸のマンション**<br>
下の 2 種類の住戸を家具ごと実際に積んである（各階の両端が 4LDK の角部屋、中央の 2 戸が 3LDK で、左右対称）。階段・廊下・部屋を歩いて通れることは <a href="Data/Mansion/check_walk.py">check_walk.py</a> で確かめている。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m1_south.jpg"><img src="docs/images/thumbs/mansion_m1_south.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 南側"></a><br>南側</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m2_north.jpg"><img src="docs/images/thumbs/mansion_m2_north.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 北側（外廊下と駐車場）"></a><br>北側（外廊下と駐車場）</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m3_floor.jpg"><img src="docs/images/thumbs/mansion_m3_floor.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 3 階で切ったところ"></a><br>3 階で切ったところ</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m4_dusk.jpg"><img src="docs/images/thumbs/mansion_m4_dusk.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 夕景"></a><br>夕景</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m5_stair.jpg"><img src="docs/images/thumbs/mansion_m5_stair.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 階段の断面"></a><br>階段の断面</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m6_entrance.jpg"><img src="docs/images/thumbs/mansion_m6_entrance.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: エントランス"></a><br>エントランス</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m7_parking.jpg"><img src="docs/images/thumbs/mansion_m7_parking.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 駐車場に停めた戦闘機とスポーツカー（遊び心）"></a><br>駐車場に停めた戦闘機とスポーツカー（遊び心）</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m8_neighbors.jpg"><img src="docs/images/thumbs/mansion_m8_neighbors.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 区画 8 台分のお隣さん"></a><br>区画 8 台分のお隣さん</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m9_launch_pad.jpg"><img src="docs/images/thumbs/mansion_m9_launch_pad.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 東隣に建てた再利用ロケットの発射台（遊び心）"></a><br>東隣に建てた再利用ロケットの発射台（遊び心）</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m10_launch_dusk.jpg"><img src="docs/images/thumbs/mansion_m10_launch_dusk.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 夕景（発射台のある街）"></a><br>夕景（発射台のある街）</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/ui_assembly.png"><img src="docs/images/thumbs/mansion_ui_assembly.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/drawing.png"><img src="docs/images/thumbs/mansion_drawing.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 一般図（通り芯つきの平面図・階段の断面図・立面図）"></a><br>一般図（通り芯つきの平面図・階段の断面図・立面図）</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m11_plan.jpg"><img src="docs/images/thumbs/mansion_m11_plan.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 1 フロアの部屋だけを真上から"></a><br>1 フロアの部屋だけを真上から</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m12_isometric.jpg"><img src="docs/images/thumbs/mansion_m12_isometric.webp" width="200" loading="lazy" alt="5 階建て・20 戸のマンション: 1 フロアの部屋だけの見取り図"></a><br>1 フロアの部屋だけの見取り図</td>
</tr>
</table>

**マンションの中央の住戸（3LDK）**<br>
収納・水まわり・家具まで入っている。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u1_isometric.jpg"><img src="docs/images/thumbs/unit_u1_isometric.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: 見取り図"></a><br>見取り図</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u7_plan.jpg"><img src="docs/images/thumbs/unit_u7_plan.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: 真上から"></a><br>真上から</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u2_living.jpg"><img src="docs/images/thumbs/unit_u2_living.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: LDK"></a><br>LDK</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u3_north.jpg"><img src="docs/images/thumbs/unit_u3_north.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: 洋室と水まわり"></a><br>洋室と水まわり</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u4_living_room.jpg"><img src="docs/images/thumbs/unit_u4_living_room.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: リビングからバルコニー"></a><br>リビングからバルコニー</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u5_kitchen.jpg"><img src="docs/images/thumbs/unit_u5_kitchen.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: キッチンと玄関への廊下"></a><br>キッチンと玄関への廊下</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u6_bedroom.jpg"><img src="docs/images/thumbs/unit_u6_bedroom.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: 洋室"></a><br>洋室</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_shell.png"><img src="docs/images/thumbs/unit_ui_shell.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: 躯体のパート"></a><br>躯体のパート</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/drawing.png"><img src="docs/images/thumbs/unit_drawing.webp" width="200" loading="lazy" alt="マンションの中央の住戸（3LDK）: 平面詳細図（部屋の寸法・面積表）"></a><br>平面詳細図（部屋の寸法・面積表）</td>
</tr>
</table>

**マンションの角部屋（4LDK）**<br>
各階の両端の住戸。横にも窓と小さなバルコニーがある。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c1_isometric.jpg"><img src="docs/images/thumbs/unit_c1_isometric.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: 見取り図"></a><br>見取り図</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c4_plan.jpg"><img src="docs/images/thumbs/unit_c4_plan.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: 真上から"></a><br>真上から</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c2_living.jpg"><img src="docs/images/thumbs/unit_c2_living.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: LD と台所"></a><br>LD と台所</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c3_bedrooms.jpg"><img src="docs/images/thumbs/unit_c3_bedrooms.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: 横に並ぶ洋室"></a><br>横に並ぶ洋室</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c5_living_room.jpg"><img src="docs/images/thumbs/unit_c5_living_room.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: LD"></a><br>LD</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c6_kitchen.jpg"><img src="docs/images/thumbs/unit_c6_kitchen.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: 対面の台所"></a><br>対面の台所</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/corner_drawing.png"><img src="docs/images/thumbs/unit_corner_drawing.webp" width="200" loading="lazy" alt="マンションの角部屋（4LDK）: 平面詳細図（部屋の寸法・面積表）"></a><br>平面詳細図（部屋の寸法・面積表）</td>
</tr>
</table>

**4LDK に家具を置く（「配置」）**<br>
家具や設備の置き場所は、合致を付けなくても決められる。角部屋の LD に、テレビ台・ソファ・食卓・椅子など 11 個を、マウスと R キーだけで置いた例。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_before.png"><img src="docs/images/thumbs/unit_ui_layout_before.webp" width="200" loading="lazy" alt="4LDK に家具を置く（「配置」）: 運び込んだところ。手前の壁は断面表示で切ってある"></a><br>運び込んだところ。手前の壁は断面表示で切ってある</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_wall.png"><img src="docs/images/thumbs/unit_ui_layout_wall.webp" width="200" loading="lazy" alt="4LDK に家具を置く（「配置」）: テレビ台を壁へ。近づけると、ぴったり付く"></a><br>テレビ台を壁へ。近づけると、ぴったり付く</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_gap.png"><img src="docs/images/thumbs/unit_ui_layout_gap.webp" width="200" loading="lazy" alt="4LDK に家具を置く（「配置」）: 食卓を台所のカウンターへ。まわりとのすき間が mm で出る"></a><br>食卓を台所のカウンターへ。まわりとのすき間が mm で出る</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_done.png"><img src="docs/images/thumbs/unit_ui_layout_done.webp" width="200" loading="lazy" alt="4LDK に家具を置く（「配置」）: 置き終わったところ。テレビは台に、花瓶は食卓に載っている"></a><br>置き終わったところ。テレビは台に、花瓶は食卓に載っている</td>
</tr>
</table>

試すには:

1. 「開く」で `Data/Unit/Layout_asm.usda` を開く。「断面表示」で「正面」を選び、「距離」を -190 にして ✓ OK を押すと、手前の壁が切れて中が見える
2. アセンブリのタブの「配置」を押し、家具をつかんでドラッグする。床やラグの上をなぞり、台の上へ持っていけば載り、壁や隣の家具に近づけると付く
3. 向きは R で 90° ずつ、輪で 15° ずつ変える。矢印は 1 方向だけに動かす。右の欄に数値を入れてもよい
4. 茶色の数字が、壁や隣の家具までのすき間。通路の幅を見ながら決められる。Ctrl+Z で 1 手ずつ戻る

上に載せた物は、台を動かしてもついてこない（合致の「ロック」でつなぐと、いっしょに動く）。家具どうしの食い込みは「干渉チェック」で調べる。

**サーボモータ付きの 2 段遊星減速機**<br>
減速比 20、インボリュート歯形。軸受とモータの中まで作ってある。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g1_hero.jpg"><img src="docs/images/thumbs/gearbox_g1_hero.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g2_cutaway.jpg"><img src="docs/images/thumbs/gearbox_g2_cutaway.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: カットモデル"></a><br>カットモデル</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g3_gears.jpg"><img src="docs/images/thumbs/gearbox_g3_gears.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: 歯車と軸受"></a><br>歯車と軸受</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g4_motor.jpg"><img src="docs/images/thumbs/gearbox_g4_motor.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: モータの中"></a><br>モータの中</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g5_stage1.jpg"><img src="docs/images/thumbs/gearbox_g5_stage1.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: 1 段目の噛み合い"></a><br>1 段目の噛み合い</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g6_exploded.jpg"><img src="docs/images/thumbs/gearbox_g6_exploded.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: 分解図"></a><br>分解図</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/ui_section.png"><img src="docs/images/thumbs/gearbox_ui_section.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: アプリの断面表示"></a><br>アプリの断面表示</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/ui_carrier.png"><img src="docs/images/thumbs/gearbox_ui_carrier.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: 遊星キャリアのパート"></a><br>遊星キャリアのパート</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/drawing.png"><img src="docs/images/thumbs/gearbox_drawing.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: 組立図（公差・部品番号・詳細図）"></a><br>組立図（公差・部品番号・詳細図）</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/ui_drawing.png"><img src="docs/images/thumbs/gearbox_ui_drawing.webp" width="200" loading="lazy" alt="サーボモータ付きの 2 段遊星減速機: アプリの図面の画面"></a><br>アプリの図面の画面</td>
</tr>
</table>

**等身大の人型ロボット**<br>
全高 約 1.6 m。16 の関節を合致で動かせる。

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r1_hero.jpg"><img src="docs/images/thumbs/robot_r1_hero.webp" width="200" loading="lazy" alt="等身大の人型ロボット: 全体"></a><br>全体</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r3_back.jpg"><img src="docs/images/thumbs/robot_r3_back.webp" width="200" loading="lazy" alt="等身大の人型ロボット: 後ろ姿"></a><br>後ろ姿</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r2_portrait.jpg"><img src="docs/images/thumbs/robot_r2_portrait.webp" width="200" loading="lazy" alt="等身大の人型ロボット: 頭と胸"></a><br>頭と胸</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r4_hand.jpg"><img src="docs/images/thumbs/robot_r4_hand.webp" width="200" loading="lazy" alt="等身大の人型ロボット: 手"></a><br>手</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r5_leg.jpg"><img src="docs/images/thumbs/robot_r5_leg.webp" width="200" loading="lazy" alt="等身大の人型ロボット: ひざと足首"></a><br>ひざと足首</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/ui_assembly.png"><img src="docs/images/thumbs/robot_ui_assembly.webp" width="200" loading="lazy" alt="等身大の人型ロボット: アプリで開いたアセンブリ"></a><br>アプリで開いたアセンブリ</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/ui_torso.png"><img src="docs/images/thumbs/robot_ui_torso.webp" width="200" loading="lazy" alt="等身大の人型ロボット: 胴のパート"></a><br>胴のパート</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/drawing.png"><img src="docs/images/thumbs/robot_drawing.webp" width="200" loading="lazy" alt="等身大の人型ロボット: 外形図（関節の表・手の詳細図）"></a><br>外形図（関節の表・手の詳細図）</td>
</tr>
</table>

写真のような絵は、アプリから書き出した GLB を Blender（Cycles）で描いたものです。

※ 作例はすべて AI エージェントがこのアプリの API を使って生成したもので、**設計として実用レベルではありません**
（寸法・構造・部品の構成は見た目のための仮のもので、強度・可動範囲・施工などは検討していません）。
**2 次元 CAD（白紙の図面に直接描く）**<br>
<a href="docs/images/drafting_ui.png"><img src="docs/images/thumbs/drafting_ui.webp" width="400" loading="lazy" alt="フランジの 2 次元図面"></a>

モデル（`.usda`）・図面・生成スクリプト・スクリーンショットはサンプルとして [Data/](Data/) に置いています
（`RadialEngine`・`PocketWatch`・`Locomotive`・`Orrery`・`Mansion`・`Unit`・`Robot`・`Gearbox`・`GrandPiano`・`SportsCar`・`FighterJet`・`Rocket`）。本体をビルドしてから（`cargo build --release`）、リポジトリ直下で次のように
実行すると、どれも 1 から作り直せます（numpy を入れた Python が要ります。共通の道具は [Data/sample_kit.py](Data/sample_kit.py)。画面の撮影には playwright も）:
```
python Data/RadialEngine/build_engine.py       :: モデル
python Data/RadialEngine/build_drawing.py      :: 図面と PDF
python Data/RadialEngine/take_screenshots.py   :: 画面の撮影
python Data/RadialEngine/render_pictures.py    :: 写真のような絵（Blender 5 が要る）
```
ほかの作例も、それぞれのフォルダの `build_*.py` で作れます。

- 計画: [docs/PLAN.md](docs/PLAN.md)
- 仕様: [docs/SPEC.md](docs/SPEC.md)
- 設計判断: [docs/DECISIONS.md](docs/DECISIONS.md)
- 開発の引き継ぎ: [CLAUDE.md](CLAUDE.md)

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

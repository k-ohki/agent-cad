# Vision Pro で手で動かす（D172・D173・D175・D177）

AgentCAD で作ったものを Apple Vision Pro の部屋に実寸で置き、扉を開けたりボタンを押したりするアプリと、そのためのファイルの形。

本体がこのアプリについて知っているのは、`.cadscene` の書き方だけ（`core/agentcad_app/src/cadscene.rs`）。それ以外で**本体を直すときに、ここを読む必要はない**。Mac と Xcode（visionOS の SDK）が要る。

| 場所 | 内容 |
|---|---|
| `Motion/Sources/Motion` | `.cadscene` と `motion.json` の読み取りと検査（`CadScene`・`MotionFile`）、開き具合・ボタンの状態とその変わり方（`Machine`）。画面に依存しない |
| `Motion/Sources/MotionScene` | RealityKit の物体とのつなぎ（`MachineScene`）、物理（`PhysicsWorld`）、動く部品の当たり判定（`Plates`）、指で押す・手でつかむ判定（`Hand`）、クレジットの表示（`CreditDisplay`）、置き場所（`Placement`）。Mac の RealityKit でも動く |
| `App`・`AgentCADVision.xcodeproj` | visionOS のアプリ。手の動きを `MachineScene` に渡し、頭・手の関節・床を ARKit から読む（`RoomSensing`）だけ |
| `samples/Fridge` | 作例の冷蔵庫（6 ドア。食べ物は手で取り出せる）。CAD データを作る `build_fridge.py` と、アプリで開く `Fridge.cadscene` |
| `samples/Crane` | 作例のクレーンゲーム。`build_crane.py` と `Crane.cadscene` |
| `samples/motions.py` | 作例で、アセンブリに動きを付ける道具 |

## 使い方
1. `vision/Local.xcconfig` を作り、`DEVELOPMENT_TEAM = <自分のチーム ID>` と書く（git の対象外）。Signing & Capabilities の画面で選ぶと、ID が公開するプロジェクトのファイルに入るので、使わない
2. Xcode で `AgentCADVision.xcodeproj` を開き、Vision Pro で実行する
3. 冷蔵庫を読み込んだ状態で始まる（左上の「作例」でクレーンゲームに替えられる）。「部屋に置く」を押すと、そのとき着けている人の真正面（手前の端まで 35 cm。ボタンに手が届く近さ）に出る。ウィンドウは閉じ、操作パネルが左手側に出る。部屋に出したまま別のものに替えても、真正面に出る。「片付ける」とウィンドウに戻る。初めてのときに出る、手と部屋の認識の許可は「許可」にする（しなくても、つまむ操作で使える）
4. ボタンは指で押す。指を上げるまで押したままになる。扉・引き出し・食べ物・景品は、親指とほかの指で挟むように握るとつかめ、開くと離れる。どれも、離れた所から見てつまんでもよい。手首を回すと物も回り、動かしながら離すと、その速さのまま飛ぶ（秒速 4 m まで）。
   両手で別々のものを持つことも、片手で扉を開けたまま物を取ることも、もう片方の手に持ち替えることもできる
   - クレーンゲーム: 投入口のボタンを押すと、コインが 1 枚入る（1 枚で 1 回。続けて押すと 99 まで貯まる）。あとは光っているボタンを押し続ける。① で右へ、② で奥へ動き、離すと爪が下りてつかみ、取り出し口まで運ぶ
5. 置き場所を変えるときは「つまんで動かす」を入にして、全体をつまむ。人が替わったときや見失ったときは「目の前に置き直す」。床に埋まる・浮くときは「高さ」で直す（床を読めれば、床の高さには自動で合う）

ほかのものは `.cadscene` を AirDrop や iCloud Drive などで送り、開くか、アプリのフォルダのボタンで選ぶ。

### 自分のものを動かす（Windows でも Mac でも）
1. AgentCAD でアセンブリを開き、「動きの設定」で扉・引き出し・ボタンを足す。動く部品と、軸になる面を 3D でクリックする
   - 扉の軸: 蝶番などの円筒の面 1 つか、平らな面 2 つ（交わる線。側面と裏の面など）
   - 引き出し・ボタン: 前の面をクリックすれば、向きも決まる
   - 扉に付いたボタンは「載っている相手」で扉を選ぶ
2. つまみで試し、逆に開くなら「向きを反転」
3. 転がるもの・手で持つものは「自由な部品」に、ボタンの順番待ちと自動の動きは「手順」に足す。つかむ爪は、扉（回る）の「押しつける力の上限」を入れる
4. 保存の右の ▾ →「Vision Pro（cadscene）で書き出し…」

## `.cadscene` の中身
圧縮しない zip に、2 つのファイルを入れたもの。AgentCAD が書く。

- `model.usdz`: 形と色。部品ごとに 1 つの物体で、名前は部品の名前の英数字以外を `_` にしたもの（`Door<1>` は `Door_1`）
- `motion.json`: 動き。座標はアセンブリと同じ（mm、上が +Y）

```json
{
  "format": "agentcad.motion/1",
  "name": "冷蔵庫",
  "joints": [
    { "id": "door", "name": "扉", "kind": "hinge", "parts": ["Door_1", "Panel_1"],
      "origin": [338, 0, 282], "axis": [0, 1, 0], "min": 0, "max": 110 },
    { "id": "cool", "name": "急冷", "kind": "button", "parts": ["KeyCool_1"], "on": "door",
      "axis": [0, 0, -1], "min": 0, "max": 4, "latching": true }
  ],
  "lights": [{ "part": "LampCool_1", "color": "#4db8ff", "when": { "button": "cool" } }],
  "actions": [{ "button": "auto", "joint": "door" }]
}
```

| 項目 | 内容 |
|---|---|
| `joints` の `kind` | `hinge`（`origin` を通る `axis` のまわりに回る。度、右ねじの向き）/ `slide`（`axis` の向きに滑る。mm）/ `button`（`axis` の向きに `max` まで押し込め、離すと戻る） |
| `parts` | いっしょに動く部品 |
| `on` | 載っている相手の `id`。扉に付いたボタンなら、その扉 |
| `min`・`max` | 動く範囲。書き出したときの位置が 0 |
| `latching` | `button` だけ。true なら、押すたびに入・切が替わる |
| `speed` | ひとりでに動く速さ（1 秒に進む量）。無ければ、端から端まで 0.8 秒 |
| `force` | `hinge` だけ。押しつける力の上限（N·mm）。付けると力で動き、物に当たると止まる |
| `lights` | `when` のとき `color` で光る部品。`{"button": id}` = 入っている、`{"open": id}` = 開いている、`{"turn": id}` = 手順がそのボタンを待っている |
| `actions` | ボタンを押すと、扉・引き出しが開く。開いていれば閉じる |

手順と自由な部品もあるとき:

```json
{
  "steps": [
    { "do": "coin", "button": "slot", "display": { "part": "Credit_1", "origin": [-120, 798, 540], "normal": [0, 1, 0] } },
    { "do": "hold", "button": "one", "motion": "right" },
    { "do": "move", "to": { "left_claw": 38, "right_claw": 38 } },
    { "do": "wait", "seconds": 0.3 }
  ],
  "bodies": [{ "parts": ["Bear_1"], "mass": 0.05 }]
}
```

| 項目 | 内容 |
|---|---|
| `steps` | 上から順に進み、最後まで行くと初めに戻る。`coin`（コインを待ち、1 つ使って次へ。`button` を押すと、いつでもコインが 1 つ増える。`display` を付けると、残りの数を 2 桁で映す: `{"part": 部品, "origin": 面の上の点, "normal": 外を向く向き}`）/ `press`（`button` が押されるのを待つ）/ `hold`（`button` を押している間だけ `motion` を `max` へ動かす。離すか端に着くと次へ）/ `move`（`to` の値へ同時に動かし、全部着くまで待つ）/ `wait`（`seconds` だけ待つ） |
| `bodies` | 自由に動く部品。`parts` が 1 つの塊として、`mass`（kg）の重さで落ち、転がる。手で持てる |

書き間違い（無い部品、重なった `id` など）は、開くときに理由を出して断る。

## 確かめ方
```
cd vision/Motion && swift test        # PICTURES=<フォルダ> を付けると、動かした様子の画像も置く
cd vision && xcodebuild -project AgentCADVision.xcodeproj -target AgentCADVision -sdk xrsimulator build
python vision/samples/Fridge/build_fridge.py   # 作例を作り直す（リポジトリの場所で。クレーンゲームは Crane/build_crane.py）
```

シミュレータでは手の関節と床が読めない。指で押す・手でつかむ・床の高さは、`swift test`（形を与えて計算を確かめる）と実機で見る。

## Xcode の AI エージェントと分担するとき
- 部屋に出すもの・動きの計算・ファイルの形は、本体（Rust）と作例とテストにまたがるので、リポジトリ全体を開いているほうが直す。Xcode の側は `App/` の画面と、実機のログ・性能の調査に向く
- 始める前に、ルートの `CLAUDE.md` とこのファイルを読む。同じファイルを 2 つのエージェントで同時に直さない。1 つの作業を、コミットしてから渡す
- `Local.xcconfig`（署名のチーム ID）は、読んでも写さない・コミットしない

## まだできないこと
- サブアセンブリの中の動き（サブアセンブリは 1 つの部品として動く）
- 手のひらに載せる、手で押しのける（手そのものには当たらない。指で押せるのはボタンだけ）
- 扉や引き出しが、物に当たって止まること（動く範囲は `min`・`max` だけで決まる。物のほうが押される）
- くぼんだ形の自由な部品（ぶつかる形は凸包なので、へこみは埋まる）
- 部屋の壁や机に当たること（床だけがある）
- 庫内灯がまわりを照らすこと（灯りの色が変わるだけ）

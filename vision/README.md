# Vision Pro で手で動かす（D172・D173）

AgentCAD で作ったものを Apple Vision Pro の部屋に実寸で置き、扉を開けたりボタンを押したりするアプリと、そのためのファイルの形。

本体がこのアプリについて知っているのは、`.cadscene` の書き方だけ（`core/agentcad_app/src/cadscene.rs`）。それ以外で**本体を直すときに、ここを読む必要はない**。Mac と Xcode（visionOS の SDK）が要る。

| 場所 | 内容 |
|---|---|
| `Motion/Sources/Motion` | `.cadscene` と `motion.json` の読み取りと検査（`CadScene`・`MotionFile`）、開き具合・ボタンの状態とその変わり方（`Machine`）。画面に依存しない |
| `Motion/Sources/MotionScene` | RealityKit の物体とのつなぎ（`MachineScene`）。Mac の RealityKit でも動く |
| `App`・`AgentCADVision.xcodeproj` | visionOS のアプリ。手の動きを `MachineScene` に渡すだけ |
| `samples/Fridge` | 作例の冷蔵庫。CAD データを作る `build_fridge.py` と、アプリで開く `Fridge.cadscene` |

## 使い方
1. `vision/Local.xcconfig` を作り、`DEVELOPMENT_TEAM = <自分のチーム ID>` と書く（git の対象外）。Signing & Capabilities の画面で選ぶと、ID が公開するプロジェクトのファイルに入るので、使わない
2. Xcode で `AgentCADVision.xcodeproj` を開き、Vision Pro で実行する
3. 冷蔵庫が開いた状態で始まる。「部屋に置く」を押す
4. 扉・引き出しは、見てつまむか、直接つまんで動かす。ボタンは、指で触れるか、見てつまむ
5. 置き場所を変えるときは「つまんで動かす」を入にして、全体をつまむ

ほかのものは `.cadscene` を AirDrop や iCloud Drive などで送り、開くか、アプリのフォルダのボタンで選ぶ。

### 自分のものを動かす（Windows でも Mac でも）
1. AgentCAD でアセンブリを開き、「動きの設定」で扉・引き出し・ボタンを足す。動く部品と、軸になる面を 3D でクリックする
   - 扉の軸: 蝶番などの円筒の面 1 つか、平らな面 2 つ（交わる線。側面と裏の面など）
   - 引き出し・ボタン: 前の面をクリックすれば、向きも決まる
   - 扉に付いたボタンは「載っている相手」で扉を選ぶ
2. つまみで試し、逆に開くなら「向きを反転」
3. 保存の右の ▾ →「Vision Pro（cadscene）で書き出し…」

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
| `lights` | `when` のとき `color` で光る部品。`{"button": id}` = 入っている、`{"open": id}` = 開いている |
| `actions` | ボタンを押すと、扉・引き出しが開く。開いていれば閉じる |

書き間違い（無い部品、重なった `id` など）は、開くときに理由を出して断る。

## 確かめ方
```
cd vision/Motion && swift test        # PICTURES=<フォルダ> を付けると、動かした様子の画像も置く
cd vision && xcodebuild -project AgentCADVision.xcodeproj -target AgentCADVision -sdk xrsimulator build
python vision/samples/Fridge/build_fridge.py   # 作例を作り直す（リポジトリの場所で）
```

## まだできないこと
- サブアセンブリの中の動き（サブアセンブリは 1 つの部品として動く）
- 両手で別々の所を同時に動かすこと
- 物どうしが当たって止まること（動く範囲は `min`・`max` だけで決まる）
- 庫内灯がまわりを照らすこと（灯りの色が変わるだけ）

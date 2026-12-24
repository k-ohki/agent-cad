# 形状カーネルを読む

3D CAD は、立体をどう覚え、どう作り、どう確かめているのか。AgentCAD の自前のカーネル
[`core/agentcad_brep`](../../core/agentcad_brep) を題材に、下から順に組み立てて学ぶ読み物です。

**前に要るもの**: 三角関数とベクトルの内積・外積、プログラムを読んだ経験。Rust は知らなくても、図と文章だけで筋は追えます。

## 章
| 章 | 問い | 読むコード |
|---|---|---|
| [1 立体の覚え方](01-representation.md) | 「穴のあいた板」を、コンピュータの中でどう表すか | `topo/mod.rs`・`geom/mod.rs` |
| [2 押し出し](02-extrude.md) | 平面の絵から、どう立体を組み立てるか | `geom/section.rs`・`op/extrude.rs` |
| [3 検査](03-check.md) | できた立体が正しいと、どう確かめるか | `topo/check.rs`・`error.rs` |
| [4 体積とメッシュ](04-measure.md) | 立体から、体積と画面の三角形をどう取り出すか | `query/mass.rs`・`query/mesh.rs`・`query/triangulate.rs` |
| [5 ブーリアン](05-boolean.md) | 立体どうしを、どう足し引きするか | `op/boolean/`・`geom/meet.rs`・`geom/saddle.rs` |
| [6 回転と曲面](06-revolve.md) | 円すい・球・トーラスで何が変わるか | `op/revolve.rs`・`geom/coaxial.rs`・`geom/traced.rs`・`query/unroll.rs` |
| [7 スイープ](07-sweep.md) | 曲がった経路と、その角を、どうつなぐか | `op/sweep.rs`・`geom/mitre.rs` |
| [8 スプライン](08-spline.md) | 決まった形の無い曲線を、どう扱うか | `geom/chain.rs`・`geom/extruded.rs`・`geom/revolved.rs` |
| [9 フィレットと面取り](09-blend.md) | 角を、どう丸めるか | `op/blend/` |
| [10 ロフト](10-loft.md) | 断面から断面へ、どうつなぐか | `op/loft.rs`・`geom/lofted.rs`・`geom/across.rs` |
| [11 シェルと抜き勾配](11-reface.md) | つながりを変えずに、面だけを動かすには | `op/reface/`・`op/shell.rs`・`op/taper.rs` |
| [12 ほかの CAD とのやりとり](12-step.md) | 曲面のまま、どう形を渡し合うか | `step/`・`geom/nurbs.rs`・`geom/fit.rs` |

このあとの章は、[計画](../KERNEL.md)の段階が済むたびに増えます。

## 地図
ソースは、層ごとにフォルダに分かれています。上の層は下の層だけを使います。

| フォルダ | 中身 | 1 つのファイルは |
|---|---|---|
| `op/` | 形を作る演算 | 演算 1 つ（ブーリアンは段 1 つ） |
| `step/` | STEP の読み書き | 段 1 つ |
| `query/` | できた形への問い合わせ | 問い 1 つ |
| `topo/` | つながりと、その検査 | |
| `geom/` | 曲線・曲面 | 曲面の種類 1 つ |

曲面の種類（平面・円筒・円すい・球・トーラスと、スプラインを掃いた面・回した面・断面を混ぜた面）を見分けるのは、`geom/` の中と、規格の名前に訳す `step/` だけです。外からは、どの曲面も同じ「関数の表」（trait `Form`）に見えます。
Linux カーネルで、どのファイルシステムも同じ `file_operations` に見えるのと同じ組み立て方です。

## 手を動かす
依存するものが無いので、数秒でビルドできます。

```
cargo run -p agentcad-brep --example tour
cargo test -p agentcad-brep
```

`tour` は、10 × 6 × 2 の板に半径 2 の穴をあけて、中身を全部書き出します。続けて、右半分を 1 mm 削ります（5 章）。どの章もこの板を例に使います。
各章の終わりに練習があります。答えは折りたたんであるので、先に考えてみてください。

# 引き継ぎ: AgentCAD の usd-brep → solidcore 置き換え

> 2026-12-25 追記: solidcore は自前のカーネルに置き換えて外した（D131）。以下は記録

> 2026-12-23 追記: 本体がすべて Rust になり（D98・D100）、PyO3・maturin は使わなくなった。以下は置き換えたときの記録。今のビルドの手順は README。

> 記録。この後、履歴による MeshTopo の置き換え（下で「今回やらないこと」とした分）も行った（D77）。今の構成は SPEC.md 6 章

## 方針（決定済み）
- カーネルを切り替える仕組みは作らず、直接置き換える。上の層（スケッチ・フィーチャーツリー・アセンブリ・UI）は変えない
- テストは新しく書かない。確認は既存の2本だけ: `tests/test_kernel_conformance.py`、`tests/test_part_real_kernel.py`
- 今回やらないこと: 履歴による MeshTopo の置き換え、STEP、ほかの層の Rust 化
- 保存は A: BRep は書かない（パートの .usda に表示用メッシュが入る。開くときはフィーチャーから作り直す）

## 変更点（solidcore-migration.patch、AgentCAD の main 4259… ではなく AgentCAD の最新に `git apply`）
- `core/agentcad_kernel/`（新規、PyO3 + maturin）: extrude / revolve / sweep / boolean_op / fillet（chamfer）/ shell / bounds / volume / mesh
  - solidcore は git の依存、rev `4259cbefd255ba7c016455e6b6748419eec2fad6` に固定（上げると全体の再ビルド）
  - 使う crate: solidcore-ops, solidcore-tess, cad-values
- `core/cad/kernel/solidcore.py`（新規）: `SolidcoreKernel(MeshTopoKernel)`。usd_brep.py と同じ構造
- `core/cad/kernel/usd_brep.py` を削除。`available_kernels`・Workspace の auto を solidcore に
- テスト: usd-brep 専用の確認（`ub.usd.import_breps`）を外し、保存 → 開き直しの体積だけに

## ビルド（重要: メモリ）
- solidcore-kernel は1 crate で約120万行。opt-level 3 で並列ビルドすると 7GB で OOM になった
- 対策: スワップ 8GB を追加し、`cargo build -j 1`。依存は `[profile.dev.package."*"] opt-level = 3`
- 環境変数: `RUSTC_WRAPPER=sccache CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<共有の target>`
- solidcore の rust-toolchain.toml は 1.99.1 を指定しているが、git の依存なので無視される。手元の 1.97 で通るかは未確認
- 前の環境では solidcore-kernel のコンパイル中（20分以上）で中断。lib.rs はまだ一度もコンパイルしていない

## 次の手順
1. パッチを当て、`cd core/agentcad_kernel && maturin develop -r`（またはビルドしてから pip install）
2. lib.rs のコンパイルエラーを直す（API は solidcore-ops の sweep.rs / blend.rs / pick.rs / offset.rs / prism.rs、solidcore-tess の plan を読んで合わせた。型名は未確認）
3. `cd core && python -m pytest tests/test_kernel_conformance.py tests/test_part_real_kernel.py`、失敗したものだけ直す
4. README / DECISIONS に1行ずつ書き足す。依存から usd-brep を外す

## 未確認の点
- `extrude_planar_regions` が外形・穴の向きを自分でそろえるか（Python 側で外形は反時計回り、穴は時計回りにそろえてから渡している）
- 時計回りの円弧を `Curve::Arc` にするとき、軸を逆にして角度の符号を変えている部分が正しいか
- `pick::edges` / `pick::faces` の許容値（大きさの 1e-3 / 5e-3 倍）
- `Body` が Send でなければ `#[pyclass(frozen)]` に `unsendable` が要る

## 結果（2026-12-16、クラウドのセッション）
- 手順 1〜4 は完了。lib.rs は Rust 1.97 でそのまま型が通った（`cargo check` 約 4 分）。release ビルドは並列 2 で約 21 分、メモリ最大約 8 GB（4 コア・15 GB）
- 合格条件の 2 本: 27 passed, 3 skipped（スキップは形状を計算しないカーネル用）。全体: 243 passed, 5 skipped。ui_smoke も OK
- 直したもの（詳細は DECISIONS.md の D76）
  - 円柱の側面が半分 2 枚・円が半円 2 本で来る → lib.rs の `mesh` で同じ曲面の面・つながるエッジをまとめる
  - 角のある経路のスイープを solidcore が受けない → solidcore.py で留め継ぎに組み立てる
  - 図面の重なった線の除き方（hlr.py）
  - ビルド前のソースのフォルダが名前空間パッケージとして import されてしまう
- 未確認の点（上）のうち: 時計回りの円弧の変換は計算で確かめた（正しい）。押し出しは領域を平面の中で正規化してから押し出す実装。
  `Body` は Send でなくても PyO3 0.25 で通った。pick の許容値は既存のテスト（フィレット・面取り・シェル）が通る範囲で問題なし
- 利用者の確認待ち: Windows でのビルドとテスト、デスクトップ版での見た目、車のデモの速さ

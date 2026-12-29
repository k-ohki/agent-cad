//! AgentCAD の本体（D98）。
//!
//! - [`api`] … 画面・スクリプト・AI から呼ぶ API と、それを HTTP で出す [`server`]
//! - [`launch`] … 起動のしかた（引数・画面のファイルの場所）
//! - [`error`] … 利用者に見せるエラー
//! - [`expr`] … 式（グローバル変数と寸法の連動）
//! - [`history`] … 元に戻す・やり直す
//! - [`curves2`] … 平面の曲線（線分・円弧・スプライン）
//! - [`lettering`] … 文字の輪郭
//! - [`geom`] … 空間の点・平面・置き直し
//! - [`kernel`] … 形状カーネル
//! - [`naming`] … 面・エッジの永続名
//! - [`part`] … パート（フィーチャーツリーと再生成）
//! - [`assembly`] … アセンブリと合致
//! - [`wire`]・[`frame`] … 3D スケッチと、それに沿って組むフレーム（計算は別のクレート `agentcad_frame`）
//! - [`cadscene`] … Vision Pro のアプリで手で動かすためのファイル
//! - [`tape`] … プーリーに掛けたテープ（計算は別のクレート `agentcad_tape`）
//! - [`photo`] … 写真の下絵（計算は別のクレート `agentcad_photo`）
//! - [`quat`] … 回転
//! - [`sketch`] … スケッチ（要素・拘束・作図と編集の操作）
//! - [`workspace`] … 開いている CAD データと、開く・保存（[`usd`]・[`paths`]）
//! - [`preferences`] … 画面の設定を残すファイル
//! - [`recovery`] … 自動の回復用の保存
//! - [`display`] … 表示用のメッシュ
//! - [`drawing`] … 2 次元図面
//! - [`exchange`] … ほかのソフトとのやりとり（[`meshio`]・STEP）

pub mod api;
pub mod assembly;
pub mod cadscene;
pub mod curves2;
pub mod display;
pub mod drawing;
pub mod error;
pub mod exchange;
pub mod expr;
pub mod frame;
pub mod geom;
pub mod history;
pub mod kernel;
pub mod launch;
pub mod lettering;
pub mod meshio;
pub mod naming;
pub mod part;
pub mod paths;
pub mod photo;
pub mod plugins;
pub mod preferences;
pub mod quat;
pub mod recovery;
pub mod screen;
pub mod server;
pub mod sketch;
pub mod tape;
pub mod usd;
pub mod wire;
pub mod workspace;

/// 形状の演算は小さな確保と解放が多いので、メモリの確保を速いものに替える（D83）。
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

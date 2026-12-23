//! AgentCAD の中核の計算（D94）。形状カーネル（agentcad_kernel）には依存せず、数秒でビルドできる。
//!
//! - [`dual`] … 前進型自動微分の数
//! - [`kinds`] … 拘束の種類ごとの残差（スケッチの拘束・アセンブリの合致）
//! - [`linalg`] … ソルバの線形計算（スカイラインのコレスキー分解、ランク）
//! - [`system`] … 拘束ソルバ（求解・ドラッグ・診断）
//! - [`bezier`] … スプライン・楕円（3 次ベジェの列）
//! - [`loops`] … スケッチの輪郭（閉じた輪）
//! - [`polyline`] … エッジの折れ線（つなぐ、直線・円の当てはめ）
//! - [`hlr`] … 図面の隠線処理
//! - [`interference`] … アセンブリの干渉チェック
//! - [`naming`] … 永続名の番号付け
//! - [`usd`] … USD のテキスト形式の文字列
//! - [`nodes`] … 近い点を同じ点とみなす番号付け

pub mod bezier;
mod dual;
pub mod hlr;
pub mod interference;
pub mod kinds;
mod linalg;
pub mod loops;
pub mod naming;
mod nodes;
pub mod polyline;
pub mod system;
pub mod usd;

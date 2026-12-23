// pnpm release: デスクトップ版をビルドし、実行ファイルをリポジトリ直下の dist/ にコピーする。
// Cargo の出力先は PC の設定（target-dir）で変わるので、cargo metadata に聞く。
import { execFileSync, execSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const app = dirname(fileURLToPath(import.meta.url));
const root = dirname(app);
const name = process.platform === "win32" ? "agentcad-desktop.exe" : "agentcad-desktop";

try {
  execSync("pnpm tauri build", { cwd: app, stdio: "inherit" });
  const metadata = execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  const source = join(JSON.parse(metadata).target_directory, "release", name);
  const target = join(root, "dist", name);
  mkdirSync(dirname(target), { recursive: true });
  copyFileSync(source, target);
  console.log(`コピーしました: ${source} → ${target}`);
} catch (e) {
  console.error(`release に失敗しました: ${e.message}`);
  if (e.code === "EBUSY" || e.code === "EPERM") console.error("dist の AgentCAD が起動中なら、閉じてからやり直してください");
  process.exit(1);
}

// Copies the release executable to dist/ under its display name.
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const win = process.platform === "win32";
const built = join(root, "src-tauri", "target", "release", `pinkpelican${win ? ".exe" : ""}`);
if (!existsSync(built)) {
  console.error(`Not found: ${built}\nRun "npm run build" first.`);
  process.exit(1);
}
const out = join(root, "dist");
mkdirSync(out, { recursive: true });
const dest = join(out, `PinkPelican${win ? ".exe" : ""}`);
copyFileSync(built, dest);
console.log(`Standalone app: ${dest}`);

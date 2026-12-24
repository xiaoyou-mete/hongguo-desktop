import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const sourceIcon = path.join(rootDir, "assets", "app-icon.png");
const iconsDir = path.join(rootDir, "src-tauri", "icons");
const localTauriBin = path.join(
  rootDir,
  "node_modules",
  ".bin",
  process.platform === "win32" ? "tauri.cmd" : "tauri"
);

// Only keep macOS & Windows desktop icons (referenced by tauri.conf.json / default_window_icon)
const KEEP_FILES = [
  "icon.icns",
  "icon.ico",
  "icon.png",
  "32x32.png",
  "128x128.png",
  "128x128@2x.png",
];

// Clean up any leftover mobile / unused Appx / extra PNG icons
const REMOVE_ENTRIES = [
  "android",
  "ios",
  "64x64.png",
  "StoreLogo.png",
  "Square30x30Logo.png",
  "Square44x44Logo.png",
  "Square71x71Logo.png",
  "Square89x89Logo.png",
  "Square107x107Logo.png",
  "Square142x142Logo.png",
  "Square150x150Logo.png",
  "Square284x284Logo.png",
  "Square310x310Logo.png",
];

if (!fs.existsSync(sourceIcon)) {
  console.error(`Source icon not found: ${sourceIcon}`);
  process.exit(1);
}

const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "hongguo-tauri-icons-"));
try {
  const command = fs.existsSync(localTauriBin) ? localTauriBin : "tauri";
  const result = spawnSync(
    command,
    ["icon", sourceIcon, "--output", tempDir],
    {
      cwd: rootDir,
      stdio: "inherit",
      shell: process.platform === "win32",
    }
  );
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }

  fs.mkdirSync(iconsDir, { recursive: true });
  for (const name of KEEP_FILES) {
    const src = path.join(tempDir, name);
    const dst = path.join(iconsDir, name);
    if (!fs.existsSync(src)) {
      throw new Error(`Expected generated icon missing: ${src}`);
    }
    fs.copyFileSync(src, dst);
  }

  for (const entry of REMOVE_ENTRIES) {
    const target = path.join(iconsDir, entry);
    if (fs.existsSync(target)) {
      fs.rmSync(target, { recursive: true, force: true });
    }
  }

  console.log(`Updated desktop icons in ${iconsDir}: ${KEEP_FILES.join(", ")}`);
} finally {
  fs.rmSync(tempDir, { recursive: true, force: true });
}

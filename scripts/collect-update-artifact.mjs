#!/usr/bin/env node
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i];
    if (key.startsWith("--")) {
      const next = argv[i + 1];
      const val = next !== undefined && !next.startsWith("--") ? argv[++i] : "true";
      args[key.slice(2)] = val;
    }
  }
  return args;
}

function sha256File(filePath) {
  const hash = createHash("sha256");
  const data = fs.readFileSync(filePath);
  hash.update(data);
  return {
    sha256: hash.digest("hex"),
    size: data.length,
  };
}

function findFirstByExt(dir, ext) {
  if (!fs.existsSync(dir)) return null;
  const entries = fs.readdirSync(dir);
  const found = entries.find((name) => name.toLowerCase().endsWith(ext.toLowerCase()));
  return found ? path.join(dir, found) : null;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  const platform = args.platform;
  const target = args.target || "";
  const outDir = path.resolve(args.out || "update-artifacts");

  if (!platform) {
    throw new Error("Missing required --platform argument");
  }

  const confPath = path.resolve("src-tauri/tauri.conf.json");
  const conf = JSON.parse(fs.readFileSync(confPath, "utf8"));
  const version = conf.version;
  const productName = conf.productName || "HongguoDesktop";

  fs.mkdirSync(outDir, { recursive: true });

  const bundleBase = target
    ? path.resolve("src-tauri/target", target, "release/bundle")
    : path.resolve("src-tauri/target/release/bundle");

  if (platform === "darwin-aarch64" || platform === "darwin-x86_64") {
    const archLabel = platform === "darwin-aarch64" ? "arm64" : "x64";
    const appDir = path.join(bundleBase, "macos", `${productName}.app`);
    if (!fs.existsSync(appDir)) {
      throw new Error(`Expected macOS app bundle not found: ${appDir}`);
    }

    const zipName = `hongguo-desktop_${version}_macos_${archLabel}.app.zip`;
    const zipPath = path.join(outDir, zipName);
    if (fs.existsSync(zipPath)) {
      fs.rmSync(zipPath, { force: true });
    }

    execFileSync(
      "/usr/bin/ditto",
      ["-c", "-k", "--sequesterRsrc", "--keepParent", appDir, zipPath],
      { stdio: "inherit" }
    );

    const zipDigest = sha256File(zipPath);
    const dmgPath = findFirstByExt(path.join(bundleBase, "dmg"), ".dmg");
    const dmgInfo = dmgPath
      ? {
          localName: path.basename(dmgPath),
          ext: ".dmg",
          archHint: archLabel,
          ...sha256File(dmgPath),
        }
      : null;

    const meta = {
      platform,
      version,
      kind: "macos-zip",
      uploadFile: zipName,
      primary: {
        filename: zipName,
        ext: ".app.zip",
        archHint: archLabel,
        ...zipDigest,
      },
      installer: dmgInfo,
    };

    fs.writeFileSync(
      path.join(outDir, `meta-${platform}.json`),
      `${JSON.stringify(meta, null, 2)}\n`,
      "utf8"
    );
    console.log(`[collect-update-artifact] Prepared ${zipName} (${zipDigest.size} bytes)`);
    return;
  }

  if (platform === "windows-x86_64") {
    const exePath = findFirstByExt(path.join(bundleBase, "nsis"), ".exe");
    const msiPath = findFirstByExt(path.join(bundleBase, "msi"), ".msi");
    if (!exePath && !msiPath) {
      throw new Error(`No Windows installer (.exe/.msi) found under ${bundleBase}`);
    }

    const primaryPath = exePath || msiPath;
    const primaryExt = exePath ? ".exe" : ".msi";
    const primaryKind = exePath ? "windows-nsis" : "windows-msi";
    const primaryDigest = sha256File(primaryPath);

    const fallbackInfo =
      exePath && msiPath
        ? {
            localName: path.basename(msiPath),
            ext: ".msi",
            archHint: "x64",
            ...sha256File(msiPath),
          }
        : null;

    const meta = {
      platform,
      version,
      kind: primaryKind,
      uploadFile: null,
      primary: {
        localName: path.basename(primaryPath),
        ext: primaryExt,
        archHint: "x64",
        ...primaryDigest,
      },
      fallback: fallbackInfo,
    };

    fs.writeFileSync(
      path.join(outDir, `meta-${platform}.json`),
      `${JSON.stringify(meta, null, 2)}\n`,
      "utf8"
    );
    console.log(
      `[collect-update-artifact] Recorded Windows installer ${path.basename(primaryPath)} (${primaryDigest.size} bytes)`
    );
    return;
  }

  throw new Error(`Unsupported platform: ${platform}`);
}

main();

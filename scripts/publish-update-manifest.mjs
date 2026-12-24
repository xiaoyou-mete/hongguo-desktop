#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const API_BASE = "https://api.github.com";

export function matchReleaseAsset(assets, descriptor) {
  if (!descriptor || !Array.isArray(assets)) return null;
  if (descriptor.filename) {
    const exact = assets.find((a) => a.name === descriptor.filename);
    if (exact) return exact;
  }
  const ext = String(descriptor.ext || "").toLowerCase();
  const size = Number(descriptor.size) || 0;
  const archHint = String(descriptor.archHint || "").toLowerCase();

  // Exact size + extension match guarantees exact correspondence even with renamed patterns
  if (ext && size > 0) {
    const bySizeAndExt = assets.find(
      (a) => a.name.toLowerCase().endsWith(ext) && Number(a.size) === size
    );
    if (bySizeAndExt) return bySizeAndExt;
  }
  if (ext && archHint) {
    const byExtAndArch = assets.find(
      (a) =>
        a.name.toLowerCase().endsWith(ext) &&
        a.name.toLowerCase().includes(archHint)
    );
    if (byExtAndArch) return byExtAndArch;
  }
  if (ext) {
    return assets.find((a) => a.name.toLowerCase().endsWith(ext)) || null;
  }
  return null;
}

export function buildCanonicalAssetUrl(repo, tag, filename) {
  return `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(filename)}`;
}

export function buildCanonicalReleaseUrl(repo, tag) {
  return `https://github.com/${repo}/releases/tag/${encodeURIComponent(tag)}`;
}

export function buildUpdateManifest({ repo, version, tag, release, metas, assets }) {
  const platforms = {};
  const checksumEntries = [];

  for (const meta of metas) {
    const primaryAsset = matchReleaseAsset(assets, meta.primary);
    if (!primaryAsset) {
      throw new Error(
        `Could not match release asset for ${meta.platform} (${JSON.stringify(meta.primary)})`
      );
    }

    const installerAsset = meta.installer
      ? matchReleaseAsset(assets, meta.installer)
      : null;
    const fallbackAsset = meta.fallback
      ? matchReleaseAsset(assets, meta.fallback)
      : null;

    // Draft releases return temporary `/releases/download/untagged-.../` URLs from GitHub API,
    // which turn into HTTP 404 once published. Always emit canonical tag-based download URLs.
    const primaryUrl = buildCanonicalAssetUrl(repo, tag, primaryAsset.name);
    const installerUrl = installerAsset
      ? buildCanonicalAssetUrl(repo, tag, installerAsset.name)
      : primaryUrl;

    platforms[meta.platform] = {
      filename: primaryAsset.name,
      url: primaryUrl,
      sha256: meta.primary.sha256,
      size: Number(primaryAsset.size) || meta.primary.size,
      kind: meta.kind,
      installer_url: installerUrl,
    };

    checksumEntries.push({
      sha256: meta.primary.sha256,
      name: primaryAsset.name,
    });
    if (installerAsset && meta.installer?.sha256) {
      checksumEntries.push({
        sha256: meta.installer.sha256,
        name: installerAsset.name,
      });
    }
    if (fallbackAsset && meta.fallback?.sha256) {
      checksumEntries.push({
        sha256: meta.fallback.sha256,
        name: fallbackAsset.name,
      });
    }
  }

  const dedupChecksums = [];
  const seen = new Set();
  for (const item of checksumEntries) {
    if (!item.sha256 || !item.name || seen.has(item.name)) continue;
    seen.add(item.name);
    dedupChecksums.push(`${item.sha256}  ${item.name}`);
  }
  dedupChecksums.sort((a, b) => a.localeCompare(b));

  const manifest = {
    schema_version: 1,
    repo,
    version,
    tag,
    published_at: release.published_at || release.created_at || new Date().toISOString(),
    notes: String(release.body || "").trim(),
    release_url: buildCanonicalReleaseUrl(repo, tag),
    platforms,
  };

  return {
    manifest,
    checksumsText: `${dedupChecksums.join("\n")}\n`,
  };
}

async function ghRequest(token, url, init = {}) {
  const headers = {
    Authorization: `Bearer ${token}`,
    Accept: "application/vnd.github+json",
    "X-GitHub-Api-Version": "2022-11-28",
    "User-Agent": "hongguo-desktop-release-bot",
    ...(init.headers || {}),
  };
  const resp = await fetch(url, { ...init, headers });
  if (!resp.ok) {
    const body = await resp.text().catch(() => "");
    throw new Error(`GitHub API ${resp.status} for ${url}: ${body.slice(0, 400)}`);
  }
  if (resp.status === 204) return null;
  return resp.json();
}

async function findReleaseByTag(token, repo, tag) {
  // List releases instead of /releases/tags/{tag} because Draft releases return 404 on /tags/{tag}
  const releases = await ghRequest(
    token,
    `${API_BASE}/repos/${repo}/releases?per_page=30`
  );
  const found = releases.find((r) => r.tag_name === tag);
  if (!found) {
    throw new Error(`Release not found for tag ${tag} in ${repo}`);
  }
  return found;
}

async function uploadOrReplaceAsset(token, repo, release, filePath, contentType) {
  const name = path.basename(filePath);
  const existing = (release.assets || []).find((a) => a.name === name);
  if (existing) {
    await ghRequest(
      token,
      `${API_BASE}/repos/${repo}/releases/assets/${existing.id}`,
      { method: "DELETE" }
    );
  }
  const uploadBase = release.upload_url.replace(/\{[^}]+\}$/, "");
  const uploadUrl = `${uploadBase}?name=${encodeURIComponent(name)}`;
  const buf = fs.readFileSync(filePath);
  const uploaded = await ghRequest(token, uploadUrl, {
    method: "POST",
    headers: {
      "Content-Type": contentType,
      "Content-Length": String(buf.length),
    },
    body: buf,
  });
  console.log(`[publish-update-manifest] Uploaded ${name} (${buf.length} bytes)`);
  return uploaded;
}

async function main() {
  const token = process.env.GITHUB_TOKEN;
  if (!token) {
    throw new Error("GITHUB_TOKEN environment variable is required");
  }
  const repo = process.env.GITHUB_REPOSITORY || "xiaoyou-mete/hongguo-desktop";
  const artifactsDir = path.resolve(process.argv[2] || "update-artifacts");
  const conf = JSON.parse(
    fs.readFileSync(path.resolve("src-tauri/tauri.conf.json"), "utf8")
  );
  const version = conf.version;
  const tag = `v${version}`;

  const metaFiles = fs
    .readdirSync(artifactsDir)
    .filter((f) => f.startsWith("meta-") && f.endsWith(".json"))
    .sort();
  if (metaFiles.length === 0) {
    throw new Error(`No meta-*.json files found in ${artifactsDir}`);
  }
  const metas = metaFiles.map((f) =>
    JSON.parse(fs.readFileSync(path.join(artifactsDir, f), "utf8"))
  );

  let release = await findReleaseByTag(token, repo, tag);

  // 1. Upload macOS .app.zip updater archives first
  for (const meta of metas) {
    if (meta.uploadFile) {
      const zipPath = path.join(artifactsDir, meta.uploadFile);
      if (!fs.existsSync(zipPath)) {
        throw new Error(`Expected upload archive not found: ${zipPath}`);
      }
      await uploadOrReplaceAsset(token, repo, release, zipPath, "application/zip");
    }
  }

  // 2. Reload release to get exact asset names and download URLs
  release = await ghRequest(
    token,
    `${API_BASE}/repos/${repo}/releases/${release.id}`
  );

  const { manifest, checksumsText } = buildUpdateManifest({
    repo,
    version,
    tag,
    release,
    metas,
    assets: release.assets || [],
  });

  const manifestPath = path.join(artifactsDir, "latest-update.json");
  const sumsPath = path.join(artifactsDir, "SHA256SUMS.txt");
  fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
  fs.writeFileSync(sumsPath, checksumsText, "utf8");

  // 3. Upload latest-update.json and SHA256SUMS.txt
  await uploadOrReplaceAsset(
    token,
    repo,
    release,
    manifestPath,
    "application/json"
  );
  await uploadOrReplaceAsset(
    token,
    repo,
    release,
    sumsPath,
    "text/plain; charset=utf-8"
  );

  console.log(
    `[publish-update-manifest] Published latest-update.json for ${tag} with platforms: ${Object.keys(
      manifest.platforms
    ).join(", ")}`
  );
}

const isDirectRun =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));

if (isDirectRun) {
  main().catch((err) => {
    console.error("[publish-update-manifest] ERROR:", err);
    process.exit(1);
  });
}

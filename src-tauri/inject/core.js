export const IS_MAC = /Mac|iPhone|iPad/i.test(
  typeof navigator !== "undefined" ? navigator.platform || navigator.userAgent : ""
);

export const PURIFY_KEY = "hg_desktop_purify_v1";
export const PREFERRED_DEF_KEY = "hg_desktop_preferred_def_v1";
export const HG_SESSION_DEF_KEY = "hg_pc_playback_definition_v1";
export const VALID_DEFS = new Set(["360p", "480p", "720p", "1080p"]);
export const SPEEDS = [0.75, 1, 1.25, 1.5, 2, 3];

export const PROGRESS_KEY = "hg_desktop_progress_v1";
export const AUTO_NEXT_KEY = "hg_desktop_autonext_v1";
export const FULLPLAY_QUALITY_KEY = "hg_desktop_fullplay_quality_v1";
export const AUDIO_MUTED_KEY = "hg_desktop_muted_v1";
export const AUDIO_VOLUME_KEY = "hg_desktop_volume_v1";
export const DANMAKU_PREFS_KEY = "hg_desktop_danmaku_v1";
export const VALID_FULLPLAY_QUALITIES = new Set(["auto", "1080p", "720p", "540p", "480p", "360p"]);

/**
 * 红果网页端仅用 sessionStorage 记忆画质且默认 720p；
 * 在页面脚本运行前将持久化偏好（默认 1080p，未登录时网页端会自动回退到 720p）写入 sessionStorage
 */
export function initSessionQualityHook() {
  try {
    const savedDef = (localStorage.getItem(PREFERRED_DEF_KEY) || "1080p").toLowerCase();
    if (!sessionStorage.getItem(HG_SESSION_DEF_KEY) && VALID_DEFS.has(savedDef)) {
      sessionStorage.setItem(HG_SESSION_DEF_KEY, savedDef);
    }
    const origSetItem = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key, value) {
      if (this === window.sessionStorage && key === HG_SESSION_DEF_KEY) {
        const normalized = String(value || "").trim().toLowerCase();
        if (VALID_DEFS.has(normalized)) {
          try {
            origSetItem.call(window.localStorage, PREFERRED_DEF_KEY, normalized);
          } catch (_) {}
        }
      }
      return origSetItem.call(this, key, value);
    };
  } catch (_) {}
}

export function safeGetStorage(key, fallback = null) {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : v;
  } catch (_) {
    return fallback;
  }
}

export const desktopState = {
  always_on_top: false,
  mini_mode: false,
  mini_landscape: false,
  mini_autohide: true,
  purify: safeGetStorage(PURIFY_KEY) !== "0",
};

export function invoke(cmd, args) {
  const tauriInvoke =
    window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke;
  if (typeof tauriInvoke !== "function") {
    return Promise.reject(new Error("Tauri IPC unavailable"));
  }
  return tauriInvoke(cmd, args);
}

export function applyRootClasses() {
  const root = document.documentElement;
  if (!root) return;
  root.classList.toggle("hg-macos", IS_MAC);
  root.classList.toggle("hg-purify", desktopState.purify);
  root.classList.toggle("hg-mini-mode", desktopState.mini_mode);
}

let toastTimer = null;
export function showToast(msg, duration = 1700) {
  if (!document.body) return;
  let el = document.getElementById("hg-desktop-toast");
  if (!el) {
    el = document.createElement("div");
    el.id = "hg-desktop-toast";
    document.body.appendChild(el);
  }
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    el.classList.remove("show");
  }, duration);
}

export function readSavedMuted() {
  const raw = safeGetStorage(AUDIO_MUTED_KEY, null);
  return raw === null ? true : raw !== "0";
}

export function readSavedVolume() {
  const v = Number(safeGetStorage(AUDIO_VOLUME_KEY, "1"));
  return Number.isFinite(v) && v > 0 && v <= 1 ? v : 1;
}

export function saveAudioPrefs(muted, volume) {
  try {
    localStorage.setItem(AUDIO_MUTED_KEY, muted ? "1" : "0");
    if (Number.isFinite(volume) && volume > 0) {
      localStorage.setItem(AUDIO_VOLUME_KEY, String(Math.min(1, volume)));
    }
  } catch (_) {}
}

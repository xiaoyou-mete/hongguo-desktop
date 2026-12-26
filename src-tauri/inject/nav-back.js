import { IS_MAC, desktopState, invoke } from "./core.js";
import { fullPlayer } from "./state.js";

const TOP_LEVEL_EXACT_PATHS = new Set([
  "/",
  "/home",
  "/index",
  "/index.html",
  "/live",
  "/download",
]);

const TOP_LEVEL_PREFIX_PATHS = ["/category", "/rank"];

const OWN_MODAL_SELECTOR =
  "#hg-full-player-overlay, #hg-history-modal, #hg-shortcut-modal, #hg-update-modal";

let backFallbackTimer = null;
let backSpinTimer = null;
let backPendingResetTimer = null;
let backPending = false;

function setBackPendingUi(pending, spinning = false) {
  const el = document.getElementById("hg-nav-back");
  if (!el) return;
  el.classList.toggle("is-pending", !!pending);
  el.classList.toggle("is-spinning", !!(pending && spinning));
  el.setAttribute("aria-busy", pending ? "true" : "false");
}

export function clearBackFallbackTimer() {
  if (backFallbackTimer) {
    clearTimeout(backFallbackTimer);
    backFallbackTimer = null;
  }
  if (backSpinTimer) {
    clearTimeout(backSpinTimer);
    backSpinTimer = null;
  }
  if (backPendingResetTimer) {
    clearTimeout(backPendingResetTimer);
    backPendingResetTimer = null;
  }
  if (backPending) {
    backPending = false;
    setBackPendingUi(false, false);
  }
}

function isLogoOrHomeLink(a) {
  if (!a || !a.getAttribute) return false;
  const href = (a.getAttribute("href") || "").trim();
  if (href === "/" || href.startsWith("/?")) return true;
  const img = a.querySelector && a.querySelector("img");
  if (img) {
    const alt = (img.getAttribute("alt") || "").trim();
    const src = (img.getAttribute("src") || "").toLowerCase();
    if (alt.includes("红果") || src.includes("logo")) return true;
  }
  return false;
}

export function findTopHeader() {
  const legacy = document.querySelector('header[class*="pc-container-"]');
  if (legacy) return legacy;

  const headers = document.querySelectorAll("header");
  for (const h of headers) {
    if (h.closest(OWN_MODAL_SELECTOR)) continue;
    if (h.closest("section, article")) continue;
    const links = h.querySelectorAll("a[href]");
    for (const a of links) {
      if (isLogoOrHomeLink(a)) return h;
    }
    const imgs = h.querySelectorAll("img");
    for (const img of imgs) {
      const alt = (img.getAttribute("alt") || "").trim();
      const src = (img.getAttribute("src") || "").toLowerCase();
      if (alt.includes("红果") || src.includes("logo")) return h;
    }
  }
  return null;
}

export function syncTopHeader() {
  if (window !== window.top) return;
  const header = findTopHeader();
  if (!header) return;
  if (header.getAttribute("data-hg-top-header") !== "true") {
    header.setAttribute("data-hg-top-header", "true");
  }
  if (IS_MAC && !header.hasAttribute("data-tauri-drag-region")) {
    header.setAttribute("data-tauri-drag-region", "");
  }
}

export function isSubPageRoute(loc = window.location) {
  if (!loc) return false;
  const host = String(loc.hostname || "").toLowerCase();
  const isOfficialHost =
    !host || host === "hongguoduanju.com" || host.endsWith(".hongguoduanju.com");
  if (!isOfficialHost) {
    return true;
  }

  const rawPath = typeof loc.pathname === "string" ? loc.pathname : "/";
  const path = rawPath.toLowerCase().replace(/\/+$/, "") || "/";

  if (TOP_LEVEL_EXACT_PATHS.has(path)) {
    return false;
  }
  for (const prefix of TOP_LEVEL_PREFIX_PATHS) {
    if (path === prefix || path.startsWith(`${prefix}/`)) {
      return false;
    }
  }
  return true;
}

export function shouldShowBackButton() {
  if (window !== window.top) return false;
  if (fullPlayer.open || desktopState.mini_mode) return false;
  return isSubPageRoute(window.location);
}

function fallbackNavigateHome() {
  clearBackFallbackTimer();
  const host = String(window.location.hostname || "").toLowerCase();
  if (host === "hongguoduanju.com" || host.endsWith(".hongguoduanju.com")) {
    const homeLink = findTopHeader()?.querySelector('a[href="/?tab=home"], a[href="/"]');
    if (homeLink && typeof homeLink.click === "function") {
      homeLink.click();
      return;
    }
  }
  invoke("navigate_home").catch(() => {
    window.location.assign("https://hongguoduanju.com/");
  });
}

export function navigateBack() {
  if (backPending) return;
  clearBackFallbackTimer();
  const beforeHref = window.location.href;

  backPending = true;
  setBackPendingUi(true, false);
  backSpinTimer = setTimeout(() => {
    backSpinTimer = null;
    if (backPending) setBackPendingUi(true, true);
  }, 120);
  backPendingResetTimer = setTimeout(() => {
    backPendingResetTimer = null;
    if (backPending) {
      backPending = false;
      setBackPendingUi(false, false);
    }
  }, 2200);

  const navApi = typeof window !== "undefined" ? window.navigation : null;
  if (navApi && typeof navApi.canGoBack === "boolean") {
    if (navApi.canGoBack) {
      window.history.back();
    } else {
      fallbackNavigateHome();
    }
    return;
  }

  if (window.history.length > 1) {
    window.history.back();
    backFallbackTimer = setTimeout(() => {
      backFallbackTimer = null;
      if (window.location.href === beforeHref) {
        fallbackNavigateHome();
      }
    }, 1500);
    return;
  }

  fallbackNavigateHome();
}

export function ensureNavBackButton() {
  if (window !== window.top || !document.body) return null;
  let el = document.getElementById("hg-nav-back");
  if (!el) {
    el = document.createElement("button");
    el.id = "hg-nav-back";
    el.type = "button";
    el.setAttribute("aria-label", "返回上一页");
    el.title = IS_MAC ? "返回上一页 (⌘[)" : "返回上一页 (Alt+←)";
    el.innerHTML = `
      <svg class="hg-nav-back-arrow" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="15 18 9 12 15 6"/></svg>
      <span class="hg-nav-back-spin" aria-hidden="true"></span>
      <span class="hg-nav-back-label">返回</span>
    `;
    el.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      navigateBack();
    });
    document.body.appendChild(el);
  }
  return el;
}

export function syncNavBackButton() {
  if (window !== window.top) return;
  syncTopHeader();
  const show = shouldShowBackButton();
  if (document.documentElement) {
    document.documentElement.classList.toggle("hg-back-visible", show);
  }
  const btn = ensureNavBackButton();
  if (btn) {
    btn.classList.toggle("show", show);
  }
}

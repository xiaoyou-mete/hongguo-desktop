import { desktopState } from "./core.js";
import { fullPlayer } from "./state.js";
import { isElementVisible } from "./page-utils.js";
import {
  detectCurrentSeriesId,
  getVisibleActiveFeedSlide,
  getVisibleFeedContainer,
} from "./series-detect.js";
import { openFullPlayer, syncFullPlayerHeaderButtons } from "./full-player.js";
import { toggleHistoryModal } from "./history.js";
import { toggleHelpModal } from "./help-modal.js";
import { openUpdateModal } from "./updater.js";
import { makeHeaderDraggable } from "./shortcuts.js";

export function isDramaRoute() {
  const p = window.location.pathname || "";
  return p.startsWith("/player") || p.startsWith("/detail") || p.startsWith("/video/");
}

export function isRecommendFeedPage() {
  if (fullPlayer.open || desktopState.mini_mode || isDramaRoute()) return false;
  if (getVisibleActiveFeedSlide() || getVisibleFeedContainer()) return true;
  const videos = document.querySelectorAll("video");
  for (const v of videos) {
    if (!v.classList.contains("hg-native-video") && isElementVisible(v)) {
      return true;
    }
  }
  return false;
}

export function ensureRecommendHint() {
  if (!document.body) return null;
  let el = document.getElementById("hg-recommend-hint");
  if (!el) {
    el = document.createElement("div");
    el.id = "hg-recommend-hint";
    el.innerHTML = `
      <button class="hg-hint-action" id="hg-hint-open-player" type="button" title="按 U 键或点击进入全集播放器">
        <span>按</span><kbd>U</kbd><span>进入播放器</span>
      </button>
      <span class="hg-hint-sep"></span>
      <button class="hg-hint-action" id="hg-hint-open-history" type="button" title="按 H 键查看播放记录">
        <kbd>H</kbd><span>播放记录</span>
      </button>
      <span class="hg-hint-sep"></span>
      <button class="hg-hint-action" id="hg-hint-open-help" type="button" title="按 ? 查看全部快捷键">
        <kbd>?</kbd><span>快捷键</span>
      </button>
      <span class="hg-hint-sep"></span>
      <button class="hg-hint-action" id="hg-hint-check-update" type="button" title="检查在线更新">
        <span>更新</span>
      </button>
    `;
    el.querySelector("#hg-hint-open-player").addEventListener("click", () => {
      openFullPlayer();
    });
    el.querySelector("#hg-hint-open-history").addEventListener("click", () => {
      toggleHistoryModal();
    });
    el.querySelector("#hg-hint-open-help").addEventListener("click", () => {
      toggleHelpModal();
    });
    el.querySelector("#hg-hint-check-update").addEventListener("click", () => {
      openUpdateModal(true);
    });
    document.body.appendChild(el);
  }
  return el;
}

export function ensureHistoryFab() {
  if (!document.body) return null;
  let el = document.getElementById("hg-history-fab");
  if (!el) {
    el = document.createElement("button");
    el.id = "hg-history-fab";
    el.type = "button";
    el.title = "打开播放记录 (H)";
    el.innerHTML = `
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></svg>
      <span>播放记录</span>
      <kbd>H</kbd>
    `;
    el.addEventListener("click", () => {
      toggleHistoryModal();
    });
    document.body.appendChild(el);
  }
  return el;
}

export function syncHistoryFab() {
  const fab = ensureHistoryFab();
  if (!fab) return;
  const show = !fullPlayer.open && !desktopState.mini_mode && !isRecommendFeedPage();
  fab.classList.toggle("show", show);
}

export function syncRecommendHint() {
  const el = ensureRecommendHint();
  if (el) {
    el.classList.toggle("show", isRecommendFeedPage());
  }
  syncHistoryFab();
}

export function silenceUnderlyingWebVideos() {
  if (!fullPlayer.open) return;
  document.querySelectorAll("video").forEach((v) => {
    if (!v.classList.contains("hg-native-video") && !v.paused) {
      try {
        v.pause();
        v.muted = true;
      } catch (_) {}
    }
  });
}

export function maybeAutoOpenFullPlayer() {
  if (!isDramaRoute()) {
    fullPlayer.dismissedSeriesId = null;
    return;
  }
  const sid = detectCurrentSeriesId();
  if (!sid) return;
  if (fullPlayer.dismissedSeriesId && fullPlayer.dismissedSeriesId !== sid) {
    fullPlayer.dismissedSeriesId = null;
  }
  if (fullPlayer.open) {
    if (fullPlayer.seriesId !== sid) {
      openFullPlayer(sid);
    }
    return;
  }
  if (fullPlayer.dismissedSeriesId !== sid) {
    openFullPlayer(sid);
  }
}

export function hookHistoryNavigation() {
  const wrap = (method) => {
    const orig = history[method];
    if (typeof orig !== "function") return;
    history[method] = function (...args) {
      const ret = orig.apply(this, args);
      setTimeout(() => {
        syncFullPlayerHeaderButtons();
        maybeAutoOpenFullPlayer();
        syncRecommendHint();
      }, 0);
      return ret;
    };
  };
  wrap("pushState");
  wrap("replaceState");
  window.addEventListener("popstate", () => {
    setTimeout(() => {
      syncFullPlayerHeaderButtons();
      maybeAutoOpenFullPlayer();
      syncRecommendHint();
    }, 0);
  });
}

let observerStarted = false;
let lastHref = "";
let observer = null;

export function startObserver() {
  if (observerStarted || !document.documentElement) return;
  observerStarted = true;
  lastHref = window.location.href;
  observer = new MutationObserver(() => {
    makeHeaderDraggable();
    if (window.location.href !== lastHref) {
      lastHref = window.location.href;
      syncFullPlayerHeaderButtons();
      maybeAutoOpenFullPlayer();
    }
    syncRecommendHint();
    silenceUnderlyingWebVideos();
  });
  observer.observe(document.documentElement, {
    childList: true,
    subtree: true,
  });
}

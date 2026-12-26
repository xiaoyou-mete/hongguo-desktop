import { desktopState } from "./core.js";
import { fullPlayer } from "./state.js";
import { isElementVisible } from "./page-utils.js";
import {
  detectCurrentSeriesId,
  extractSeriesIdFromUrlString,
  getVisibleActiveFeedSlide,
  getVisibleFeedContainer,
} from "./series-detect.js";
import { openFullPlayer, syncFullPlayerHeaderButtons } from "./full-player.js";
import { toggleHistoryModal } from "./history.js";
import { toggleHelpModal } from "./help-modal.js";
import { openUpdateModal } from "./updater.js";
import { clearBackFallbackTimer, syncNavBackButton, syncTopHeader } from "./nav-back.js";

const PLAYER_HREF_RE = /\/(?:player|video)\/\d{6,30}(?:\/|$|\?)/;
const DETAIL_PLAY_BUTTON_RE = /^(播放正片|立即播放|开始播放|免费播放|继续播放)$/;
const OWN_UI_SELECTOR =
  "#hg-full-player-overlay, #hg-history-drawer, #hg-shortcut-modal, #hg-update-modal, #hg-recommend-hint, #hg-history-fab, #hg-nav-back";

let pendingEpisodeHint = null;
let playTriggersBound = false;
let historyHooked = false;

export function isDetailRoute() {
  const p = window.location.pathname || "";
  return p.startsWith("/detail");
}

export function isPlayerRoute() {
  const p = window.location.pathname || "";
  return p.startsWith("/player") || p.startsWith("/video/");
}

export function isDramaRoute() {
  return isPlayerRoute() || isDetailRoute();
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
  if (fab) {
    const show = !fullPlayer.open && !desktopState.mini_mode && !isRecommendFeedPage();
    fab.classList.toggle("show", show);
  }
  syncNavBackButton();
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

function extractEpisodeNumberFromTrigger(el) {
  if (!el) return null;
  const attrs = [
    el.getAttribute && el.getAttribute("title"),
    el.getAttribute && el.getAttribute("aria-label"),
  ];
  for (const raw of attrs) {
    if (!raw) continue;
    const m = raw.match(/第\s*(\d{1,4})\s*集/);
    if (m) {
      const n = parseInt(m[1], 10);
      if (n >= 1) return n;
    }
  }
  const text = (el.textContent || "").trim();
  if (/^\d{1,4}$/.test(text)) {
    const n = parseInt(text, 10);
    if (n >= 1) return n;
  }
  const mText = text.match(/^第\s*(\d{1,4})\s*集$/);
  if (mText) {
    const n = parseInt(mText[1], 10);
    if (n >= 1) return n;
  }
  return null;
}

function isDetailEpisodeGridContainer(container, currentSid) {
  if (!container || container === document.body || container === document.documentElement) {
    return false;
  }
  const links = container.querySelectorAll('a[href*="/player/"], a[href*="/video/"]');
  for (const a of links) {
    if (a.parentElement !== container) continue;
    if (extractSeriesIdFromUrlString(a.getAttribute("href")) === currentSid) {
      return true;
    }
  }
  return false;
}

function findLockedDetailEpisodeNumber(target, currentSid) {
  let node = target;
  for (
    let depth = 0;
    depth < 4 && node && node !== document.body && node !== document.documentElement;
    depth += 1
  ) {
    if (node.tagName === "A" || node.tagName === "INPUT" || node.tagName === "TEXTAREA") {
      return null;
    }
    const epNum = extractEpisodeNumberFromTrigger(node);
    if (epNum && isDetailEpisodeGridContainer(node.parentElement, currentSid)) {
      return epNum;
    }
    node = node.parentElement;
  }
  return null;
}

function consumePendingEpisodeHint(seriesId) {
  if (!pendingEpisodeHint) return null;
  const hint = pendingEpisodeHint;
  pendingEpisodeHint = null;
  if (hint.seriesId === String(seriesId) && Date.now() - hint.ts < 5000 && hint.vidIndex >= 1) {
    return { vidIndex: hint.vidIndex, time: 0 };
  }
  return null;
}

export function bindPlayTriggerClicks() {
  if (playTriggersBound) return;
  playTriggersBound = true;
  document.addEventListener(
    "click",
    (e) => {
      if (
        e.defaultPrevented ||
        e.button !== 0 ||
        e.metaKey ||
        e.ctrlKey ||
        e.shiftKey ||
        e.altKey
      ) {
        return;
      }
      if (fullPlayer.open) return;
      const rawTarget = e.target;
      const target =
        rawTarget && typeof rawTarget.closest === "function"
          ? rawTarget
          : rawTarget && rawTarget.parentElement;
      if (!target || typeof target.closest !== "function") return;
      if (target.closest(OWN_UI_SELECTOR)) return;

      const anchor = target.closest("a[href]");
      if (anchor) {
        const href = anchor.getAttribute("href") || "";
        const hrefSid = PLAYER_HREF_RE.test(href) ? extractSeriesIdFromUrlString(href) : null;
        if (!hrefSid) return;

        const epNum = extractEpisodeNumberFromTrigger(anchor);
        if (isDetailRoute()) {
          const detailSid = detectCurrentSeriesId();
          if (detailSid && hrefSid === detailSid) {
            e.preventDefault();
            e.stopPropagation();
            pendingEpisodeHint = null;
            openFullPlayer(detailSid, epNum ? { vidIndex: epNum, time: 0 } : null);
            return;
          }
        }

        // Preserve clicked episode index when navigating to /player/<sid>/<vid> from non-detail pages
        pendingEpisodeHint = epNum
          ? { seriesId: hrefSid, vidIndex: epNum, ts: Date.now() }
          : null;
        return;
      }

      if (!isDetailRoute()) return;
      const detailSid = detectCurrentSeriesId();
      if (!detailSid) return;

      const btn = target.closest("button");
      if (btn) {
        const label = (btn.textContent || "").replace(/\s+/g, "").trim();
        if (DETAIL_PLAY_BUTTON_RE.test(label)) {
          e.preventDefault();
          e.stopPropagation();
          pendingEpisodeHint = null;
          openFullPlayer(detailSid);
          return;
        }
      }

      const lockedEpNum = findLockedDetailEpisodeNumber(target, detailSid);
      if (lockedEpNum) {
        e.preventDefault();
        e.stopPropagation();
        pendingEpisodeHint = null;
        openFullPlayer(detailSid, { vidIndex: lockedEpNum, time: 0 });
      }
    },
    true
  );
}

export function maybeAutoOpenFullPlayer() {
  if (!isPlayerRoute()) {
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
      openFullPlayer(sid, consumePendingEpisodeHint(sid));
    }
    return;
  }
  if (fullPlayer.dismissedSeriesId !== sid) {
    openFullPlayer(sid, consumePendingEpisodeHint(sid));
  }
}

export function hookHistoryNavigation() {
  if (historyHooked) return;
  historyHooked = true;
  const onRouteMutated = () => {
    clearBackFallbackTimer();
    setTimeout(() => {
      syncFullPlayerHeaderButtons();
      maybeAutoOpenFullPlayer();
      syncRecommendHint();
    }, 0);
  };
  const wrap = (method) => {
    const orig = history[method];
    if (typeof orig !== "function") return;
    history[method] = function (...args) {
      const ret = orig.apply(this, args);
      onRouteMutated();
      return ret;
    };
  };
  wrap("pushState");
  wrap("replaceState");
  window.addEventListener("popstate", onRouteMutated);
  window.addEventListener("hashchange", onRouteMutated);
  window.addEventListener("pagehide", clearBackFallbackTimer);
  window.addEventListener("pageshow", () => {
    clearBackFallbackTimer();
    syncFullPlayerHeaderButtons();
    maybeAutoOpenFullPlayer();
    syncRecommendHint();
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
    syncTopHeader();
    if (window.location.href !== lastHref) {
      lastHref = window.location.href;
      clearBackFallbackTimer();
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

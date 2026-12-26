import {
  applyRootClasses,
  desktopState,
  initSessionQualityHook,
  invoke,
  showToast,
} from "./core.js";
import { fullPlayer } from "./state.js";
import { injectStyles } from "./styles/index.js";
import { bossPause, pauseVideo, toggleMute } from "./page-utils.js";
import {
  danmakuState,
  dmStopLoop,
  ensureCurrentEpisodeDanmaku,
  initDanmakuVisibilityListener,
} from "./danmaku.js";
import {
  closeFullPlayer,
  openFullPlayer,
  syncFullPlayerHeaderButtons,
} from "./full-player.js";
import {
  pauseForMini,
  requestOpenMini,
  resumeFromMini,
  syncLocalProgress,
} from "./mini-bridge.js";
import { toggleHistoryModal } from "./history.js";
import { toggleHelpModal } from "./help-modal.js";
import { onUpdateState, openUpdateModal, syncUpdatePill } from "./updater.js";
import { bindKeyboardShortcuts, makeHeaderDraggable } from "./shortcuts.js";
import { navigateBack, syncNavBackButton } from "./nav-back.js";
import {
  bindPlayTriggerClicks,
  hookHistoryNavigation,
  maybeAutoOpenFullPlayer,
  startObserver,
  syncHistoryFab,
  syncRecommendHint,
} from "./page-chrome.js";

function mountDesktopBridge() {
  window.__HONGGUO_DESKTOP__ = {
    pauseVideo,
    bossPause,
    toggleMute,
    showToast,
    toggleHelp: toggleHelpModal,
    toggleHistory: toggleHistoryModal,
    openUpdateModal,
    onUpdateState,
    openFullPlayer,
    closeFullPlayer,
    requestOpenMini,
    pauseForMini,
    resumeFromMini,
    syncLocalProgress,
    navigateBack,
    syncState(snapshot) {
      if (!snapshot) return;
      desktopState.always_on_top = !!snapshot.always_on_top;
      desktopState.mini_mode = !!snapshot.mini_mode;
      desktopState.mini_landscape = !!snapshot.mini_landscape;
      if (typeof snapshot.mini_autohide === "boolean") {
        desktopState.mini_autohide = snapshot.mini_autohide;
      }
      applyRootClasses();
      syncFullPlayerHeaderButtons();
      syncHistoryFab();
      syncNavBackButton();
      syncUpdatePill();
      if (desktopState.mini_mode) {
        dmStopLoop();
      } else if (fullPlayer.open && danmakuState.settings.enabled) {
        ensureCurrentEpisodeDanmaku();
      }
    },
  };
}

let mainReadyNotified = false;

function isPageVisuallyReady() {
  if (!document.body) return false;
  const textLen = (document.body.innerText || "").trim().length;
  if (textLen >= 24) return true;
  if (
    document.querySelector(
      "img, video, canvas, [class*='card'], [class*='player'], [class*='feed'], [class*='list']"
    )
  ) {
    return true;
  }
  return false;
}

function watchMainWindowReady() {
  if (mainReadyNotified || window !== window.top) return;

  let observer = null;
  let pollTimer = null;
  let fallbackTimer = null;

  const notify = () => {
    if (mainReadyNotified) return;
    mainReadyNotified = true;
    if (observer) {
      observer.disconnect();
      observer = null;
    }
    if (pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
    if (fallbackTimer) {
      clearTimeout(fallbackTimer);
      fallbackTimer = null;
    }
    invoke("main_window_ready").catch(() => {});
  };

  const checkAndNotify = () => {
    if (isPageVisuallyReady()) {
      setTimeout(notify, 40);
      return true;
    }
    return false;
  };

  const startWatching = () => {
    if (checkAndNotify()) return;
    if (document.body && typeof MutationObserver !== "undefined") {
      observer = new MutationObserver(() => {
        checkAndNotify();
      });
      observer.observe(document.body, { childList: true, subtree: true });
    }
    // Avoid requestAnimationFrame here because macOS throttles rAF in hidden windows.
    pollTimer = setInterval(checkAndNotify, 60);
    fallbackTimer = setTimeout(notify, 1200);
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", startWatching, { once: true });
  } else {
    startWatching();
  }
  window.addEventListener("load", () => setTimeout(notify, 60), { once: true });
}

function boot() {
  injectStyles();
  applyRootClasses();
  makeHeaderDraggable();
  hookHistoryNavigation();
  bindPlayTriggerClicks();
  startObserver();
  maybeAutoOpenFullPlayer();
  syncRecommendHint();
  syncNavBackButton();

  invoke("get_desktop_state")
    .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
    .catch(() => {});

  invoke("get_update_state")
    .then((snap) => onUpdateState(snap))
    .catch(() => {});
}

function initInject() {
  initSessionQualityHook();
  initDanmakuVisibilityListener();
  mountDesktopBridge();
  injectStyles();
  applyRootClasses();
  bindKeyboardShortcuts();
  watchMainWindowReady();

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
    window.addEventListener("load", boot, { once: true });
  } else {
    boot();
  }
}

if (!window.__HONGGUO_DESKTOP_INJECTED__) {
  window.__HONGGUO_DESKTOP_INJECTED__ = true;
  initInject();
}

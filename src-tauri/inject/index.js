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
  dmStartLoop,
  dmStopLoop,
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
import {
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
      syncUpdatePill();
      if (desktopState.mini_mode) {
        dmStopLoop();
      } else if (fullPlayer.open && danmakuState.settings.enabled) {
        dmStartLoop();
      }
    },
  };
}

function boot() {
  injectStyles();
  applyRootClasses();
  makeHeaderDraggable();
  hookHistoryNavigation();
  startObserver();
  maybeAutoOpenFullPlayer();
  syncRecommendHint();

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

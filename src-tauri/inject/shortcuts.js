import { IS_MAC, SPEEDS, desktopState, showToast } from "./core.js";
import { fullPlayer, historyDrawer, updateUi } from "./state.js";
import { stepPlaybackRate, switchEpisode, toggleEpisodePanel, toggleMute } from "./page-utils.js";
import { danmakuState, toggleDanmakuEnabled, toggleDanmakuPopover } from "./danmaku.js";
import {
  closeFullPlayer,
  openFullPlayer,
  playFullEpisodeByIndex,
  setFullPlayerSpeed,
  toggleFullPlayerDrawer,
  toggleQualityMenu,
  toggleSeriesFavorite,
  toggleSeriesLike,
} from "./full-player.js";
import { toggleHistoryModal } from "./history.js";
import { toggleHelpModal } from "./help-modal.js";
import { closeUpdateModal } from "./updater.js";
import { navigateBack, shouldShowBackButton, syncTopHeader } from "./nav-back.js";

export function makeHeaderDraggable() {
  syncTopHeader();
}

export function bindKeyboardShortcuts() {
  window.addEventListener(
    "keydown",
    (e) => {
      const target = e.target;
      const isTyping =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable);

      if (e.key === "Escape") {
        if (updateUi.open) {
          closeUpdateModal();
          e.preventDefault();
          return;
        }
        const helpModal = document.getElementById("hg-shortcut-modal");
        if (helpModal && helpModal.classList.contains("open")) {
          helpModal.classList.remove("open");
          e.preventDefault();
          return;
        }
        if (historyDrawer.open) {
          toggleHistoryModal(false);
          e.preventDefault();
          return;
        }
        if (fullPlayer.open) {
          e.preventDefault();
          if (danmakuState.popoverOpen) {
            toggleDanmakuPopover(false);
          } else if (fullPlayer.qualityMenuOpen) {
            toggleQualityMenu(false);
          } else if (desktopState.mini_mode && fullPlayer.drawerOpen) {
            toggleFullPlayerDrawer(false);
          } else {
            closeFullPlayer();
          }
          return;
        }
        return;
      }

      const isBackCombo = IS_MAC
        ? e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && (e.key === "[" || e.code === "BracketLeft")
        : e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && e.key === "ArrowLeft";
      if (isBackCombo && !isTyping && !fullPlayer.open && !historyDrawer.open && !updateUi.open) {
        const helpModal = document.getElementById("hg-shortcut-modal");
        if ((!helpModal || !helpModal.classList.contains("open")) && shouldShowBackButton()) {
          e.preventDefault();
          navigateBack();
          return;
        }
      }

      if (isTyping || e.metaKey || e.ctrlKey || e.altKey) return;

      if (e.key === "?" || (e.shiftKey && e.code === "Slash")) {
        e.preventDefault();
        toggleHelpModal();
        return;
      }

      if (e.code === "KeyH") {
        e.preventDefault();
        toggleHistoryModal();
        return;
      }

      if (e.code === "KeyU") {
        e.preventDefault();
        if (fullPlayer.open) closeFullPlayer();
        else openFullPlayer();
        return;
      }

      if (fullPlayer.open && !historyDrawer.open) {
        const video = document.getElementById("hg-native-video");
        switch (e.code) {
          case "Space":
            if (video) {
              e.preventDefault();
              e.stopPropagation();
              if (video.paused) video.play().catch(() => {});
              else video.pause();
            }
            return;
          case "ArrowLeft":
            if (video) {
              e.preventDefault();
              video.currentTime = Math.max(0, (video.currentTime || 0) - 5);
            }
            return;
          case "ArrowRight":
            if (video) {
              e.preventDefault();
              video.currentTime = Math.min(video.duration || Infinity, (video.currentTime || 0) + 5);
            }
            return;
          case "ArrowDown":
          case "KeyJ":
            e.preventDefault();
            playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
            return;
          case "ArrowUp":
          case "KeyK":
            e.preventDefault();
            playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
            return;
          case "BracketLeft": {
            e.preventDefault();
            const idx = Math.max(0, SPEEDS.indexOf(fullPlayer.playbackRate) - 1);
            setFullPlayerSpeed(SPEEDS[idx]);
            return;
          }
          case "BracketRight": {
            e.preventDefault();
            const idx = Math.min(SPEEDS.length - 1, SPEEDS.indexOf(fullPlayer.playbackRate) + 1);
            setFullPlayerSpeed(SPEEDS[idx]);
            return;
          }
          case "KeyM":
            if (video) {
              e.preventDefault();
              video.muted = !video.muted;
              showToast(video.muted ? "🔇 已静音" : "🔊 已取消静音");
            }
            return;
          case "KeyE":
            e.preventDefault();
            toggleFullPlayerDrawer();
            return;
          case "KeyD":
            e.preventDefault();
            toggleDanmakuEnabled(false);
            return;
          case "KeyL":
            e.preventDefault();
            toggleSeriesLike();
            return;
          case "KeyB":
            e.preventDefault();
            toggleSeriesFavorite();
            return;
          case "KeyF":
            if (video) {
              e.preventDefault();
              const fpOverlay = document.getElementById("hg-full-player-overlay");
              if (document.fullscreenElement) {
                document.exitFullscreen().catch(() => {});
              } else if (fpOverlay && fpOverlay.requestFullscreen) {
                fpOverlay.requestFullscreen().catch(() => {});
              } else if (video.requestFullscreen) {
                video.requestFullscreen().catch(() => {});
              } else if (video.webkitEnterFullscreen) {
                try {
                  video.webkitEnterFullscreen();
                } catch (_) {}
              }
            }
            return;
          default:
            return;
        }
      }

      const isPlayerPage = window.location.pathname.startsWith("/player");
      if (!isPlayerPage) return;

      switch (e.code) {
        case "ArrowDown":
        case "KeyJ":
          e.preventDefault();
          switchEpisode(1);
          break;
        case "ArrowUp":
        case "KeyK":
          e.preventDefault();
          switchEpisode(-1);
          break;
        case "KeyM":
          e.preventDefault();
          toggleMute();
          break;
        case "BracketLeft":
          e.preventDefault();
          stepPlaybackRate(-1);
          break;
        case "BracketRight":
          e.preventDefault();
          stepPlaybackRate(1);
          break;
        case "KeyF": {
          const fsBtn = document.querySelector("xg-icon.xgplayer-fullscreen");
          if (fsBtn) {
            e.preventDefault();
            fsBtn.click();
          }
          break;
        }
        case "KeyC": {
          const cleanBtn = document.querySelector('button[data-testid="player-clean-screen-switch"]');
          if (cleanBtn) {
            e.preventDefault();
            cleanBtn.click();
          }
          break;
        }
        case "KeyE":
          e.preventDefault();
          toggleEpisodePanel();
          break;
        default:
          break;
      }
    },
    true
  );
}

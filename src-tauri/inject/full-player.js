import {
  AUTO_NEXT_KEY,
  FULLPLAY_QUALITY_KEY,
  IS_MAC,
  SPEEDS,
  VALID_FULLPLAY_QUALITIES,
  desktopState,
  invoke,
  readSavedMuted,
  readSavedVolume,
  saveAudioPrefs,
  showToast,
} from "./core.js";
import { fullPlayer } from "./state.js";
import { getCurrentEpisodeNumber } from "./page-utils.js";
import { detectCurrentSeriesId } from "./series-detect.js";
import { readProgressMap, reportCloudProgress, saveSeriesProgress } from "./progress.js";
import {
  DEFAULT_DANMAKU_SETTINGS,
  danmakuState,
  dmClearActiveNodes,
  dmResetEpisode,
  dmResizeLayer,
  dmStartLoop,
  dmStopLoop,
  loadEpisodeDanmaku,
  syncDanmakuUi,
  toggleDanmakuEnabled,
  toggleDanmakuPopover,
  updateDanmakuSettings,
} from "./danmaku.js";
import { toggleHistoryModal } from "./history.js";
import { toggleHelpModal } from "./help-modal.js";
import { requestOpenMini } from "./mini-bridge.js";
import { syncHistoryFab } from "./page-chrome.js";
import {
  bindPlayerMediaActions,
  clearPlayerMediaSession,
  syncPlayerPlaybackState,
  syncPlayerPositionState,
  updatePlayerMediaSession,
} from "./media-session.js";

// ---- 双 <video> 无缝连播切换引擎 ----
const videoDeck = {
  active: null,
  standby: null,
  syncUi: null,
  syncSeekBar: null,
  statusTimer: 0,
  preloadTimer: 0,
  recycleRaf: 0,
  abortTransition: null,
  standbyMeta: {
    seq: 0,
    seriesId: "",
    vid: "",
    preferredQuality: "",
    streamInfo: null,
    primed: false,
    loading: false,
    error: false,
    abort: null,
  },
};

function getActiveVideoEl() {
  return videoDeck.active || document.getElementById("hg-native-video");
}

function getStandbyVideoEl() {
  return videoDeck.standby || document.getElementById("hg-native-video-standby");
}

function clearStatusTimer() {
  if (videoDeck.statusTimer) {
    clearTimeout(videoDeck.statusTimer);
    videoDeck.statusTimer = 0;
  }
}

function clearPreloadTimer() {
  if (videoDeck.preloadTimer) {
    clearTimeout(videoDeck.preloadTimer);
    videoDeck.preloadTimer = 0;
  }
}

function scheduleStatusOverlay(message, delayMs = 260) {
  clearStatusTimer();
  if (delayMs <= 0) {
    setFullPlayerStatus(true, message, false);
    return;
  }
  videoDeck.statusTimer = setTimeout(() => {
    videoDeck.statusTimer = 0;
    if (fullPlayer.open) {
      setFullPlayerStatus(true, message, false);
    }
  }, delayMs);
}

function resetVideoElement(el) {
  if (!el) return;
  try {
    el.pause();
    if (el !== videoDeck.active) {
      el.muted = true;
    }
    el.removeAttribute("src");
    el.load();
  } catch (_) {}
}

function cancelActiveTransition() {
  if (typeof videoDeck.abortTransition === "function") {
    const fn = videoDeck.abortTransition;
    videoDeck.abortTransition = null;
    try {
      fn();
    } catch (_) {}
  }
  clearStatusTimer();
}

export function clearStandbyPreload({ unload = true } = {}) {
  clearPreloadTimer();
  if (videoDeck.recycleRaf) {
    cancelAnimationFrame(videoDeck.recycleRaf);
    videoDeck.recycleRaf = 0;
  }
  const sm = videoDeck.standbyMeta;
  sm.seq += 1;
  if (typeof sm.abort === "function") {
    const fn = sm.abort;
    sm.abort = null;
    try {
      fn();
    } catch (_) {}
  }
  sm.seriesId = "";
  sm.vid = "";
  sm.preferredQuality = "";
  sm.streamInfo = null;
  sm.primed = false;
  sm.loading = false;
  sm.error = false;
  if (unload) {
    resetVideoElement(getStandbyVideoEl());
  }
}

function swapDeckVideos(desiredMuted, desiredVolume, playbackRate, { recycleOld = true } = {}) {
  if (videoDeck.recycleRaf) {
    cancelAnimationFrame(videoDeck.recycleRaf);
    videoDeck.recycleRaf = 0;
  }
  const prev = getActiveVideoEl();
  const next = getStandbyVideoEl();
  if (!prev || !next) return prev;

  // Configure `next` before promoting so `volumechange` doesn't race and `prev`'s
  // subsequent pause/mute events are ignored once `prev` becomes standby.
  next.muted = !!desiredMuted;
  if (Number.isFinite(desiredVolume) && desiredVolume > 0 && desiredVolume <= 1) {
    next.volume = desiredVolume;
  }
  next.playbackRate = playbackRate;

  videoDeck.active = next;
  videoDeck.standby = prev;
  prev.id = "hg-native-video-standby";
  prev.classList.remove("is-active");
  next.id = "hg-native-video";
  next.classList.add("is-active");

  try {
    prev.pause();
    prev.muted = true;
  } catch (_) {}

  if (recycleOld) {
    const oldEl = prev;
    const expectedStandbySeq = videoDeck.standbyMeta.seq;
    videoDeck.recycleRaf = requestAnimationFrame(() => {
      videoDeck.recycleRaf = 0;
      if (oldEl === videoDeck.standby && videoDeck.standbyMeta.seq === expectedStandbySeq) {
        resetVideoElement(oldEl);
      }
    });
  }

  return next;
}

function applyResolvedStreamMeta(res) {
  fullPlayer.activeQuality = String(res?.quality || "").toLowerCase();
  fullPlayer.availableQualities = Array.isArray(res?.available_qualities) ? res.available_qualities : [];
  syncFullPlayerHeaderButtons();

  const codecTag = document.getElementById("hg-fp-codec-tag");
  const codecLabel = String(res?.codec || "mp4").toUpperCase();
  const qualityLabel = String(
    res?.quality || (res?.height ? `${Math.min(res.width || 0, res.height)}p` : "HD")
  ).toUpperCase();
  if (codecTag) codecTag.textContent = `${qualityLabel} · ${codecLabel} 硬解`;
}

function isStandbyReadyOrLoadingFor(seriesId, vid, quality) {
  const sm = videoDeck.standbyMeta;
  return (
    sm.seriesId === String(seriesId) &&
    sm.vid === String(vid) &&
    sm.preferredQuality === String(quality) &&
    !sm.error &&
    (sm.loading || !!sm.streamInfo)
  );
}

async function preloadNextEpisodeInStandby() {
  if (!fullPlayer.open || desktopState.mini_mode || !fullPlayer.seriesId || !fullPlayer.episodes.length) return;
  if (videoDeck.abortTransition) return;

  const nextEp = fullPlayer.episodes[fullPlayer.currentIndex + 1];
  if (!nextEp || !nextEp.vid) return;

  const sid = String(fullPlayer.seriesId);
  const nextVid = String(nextEp.vid);
  const prefQ = fullPlayer.preferredQuality;
  if (isStandbyReadyOrLoadingFor(sid, nextVid, prefQ)) return;

  const standby = getStandbyVideoEl();
  if (!standby) return;

  clearStandbyPreload({ unload: true });
  const sm = videoDeck.standbyMeta;
  const pSeq = ++sm.seq;
  sm.seriesId = sid;
  sm.vid = nextVid;
  sm.preferredQuality = prefQ;
  sm.loading = true;
  sm.primed = false;
  sm.error = false;

  // Warm next episode's danmaku in Rust's in-memory cache while video preloads.
  if (danmakuState.settings.enabled && !desktopState.mini_mode) {
    invoke("fetch_episode_danmaku", { seriesId: sid, vid: nextVid, fresh: false }).catch(() => {});
  }

  try {
    const res = await invoke("prepare_episode_stream", {
      seriesId: sid,
      vid: nextVid,
      quality: prefQ,
    });
    if (
      pSeq !== sm.seq ||
      !fullPlayer.open ||
      desktopState.mini_mode ||
      videoDeck.abortTransition ||
      standby !== videoDeck.standby
    ) {
      return;
    }
    if (!res?.stream_url) {
      sm.error = true;
      sm.loading = false;
      return;
    }

    sm.streamInfo = res;
    let primeTimer = 0;

    const detach = () => {
      if (primeTimer) {
        clearTimeout(primeTimer);
        primeTimer = 0;
      }
      standby.removeEventListener("loadedmetadata", onMeta);
      standby.removeEventListener("loadeddata", onData);
      standby.removeEventListener("canplay", onCanPlay);
      standby.removeEventListener("error", onErr);
    };

    const onMeta = () => {
      if (pSeq !== sm.seq || standby !== videoDeck.standby) return;
      if (standby.readyState >= 3) {
        sm.primed = true;
        sm.loading = false;
        return;
      }
      // On WKWebView / Safari, preload="auto" occasionally stops at HAVE_METADATA until
      // a muted play/pause nudge warms the VideoToolbox hardware decoder and frame 0.
      primeTimer = setTimeout(() => {
        primeTimer = 0;
        if (pSeq !== sm.seq || standby !== videoDeck.standby || standby.readyState >= 3) return;
        standby.muted = true;
        const p = standby.play();
        if (p && typeof p.then === "function") {
          p.then(() => {
            if (standby === videoDeck.active || pSeq !== sm.seq) return;
            try {
              standby.pause();
              if (standby.currentTime > 0.02) standby.currentTime = 0;
            } catch (_) {}
            sm.primed = true;
          }).catch(() => {});
        }
      }, 180);
    };

    const onData = () => {
      if (pSeq !== sm.seq || standby !== videoDeck.standby) return;
      sm.loading = false;
      if (standby.readyState >= 3) sm.primed = true;
    };

    const onCanPlay = () => {
      if (pSeq !== sm.seq || standby !== videoDeck.standby) return;
      sm.loading = false;
      sm.primed = true;
      detach();
    };

    const onErr = () => {
      if (pSeq !== sm.seq || standby !== videoDeck.standby) return;
      detach();
      sm.error = true;
      sm.loading = false;
      sm.streamInfo = null;
      resetVideoElement(standby);
    };

    sm.abort = detach;
    standby.addEventListener("loadedmetadata", onMeta);
    standby.addEventListener("loadeddata", onData);
    standby.addEventListener("canplay", onCanPlay);
    standby.addEventListener("error", onErr);
    standby.muted = true;
    standby.preload = "auto";
    standby.src = res.stream_url;
    standby.load();
  } catch (_) {
    if (pSeq === sm.seq) {
      sm.error = true;
      sm.loading = false;
    }
  }
}

export function scheduleStandbyPreload(delayMs = 1200) {
  clearPreloadTimer();
  if (!fullPlayer.open || desktopState.mini_mode || !fullPlayer.seriesId || !fullPlayer.episodes.length) return;
  const nextEp = fullPlayer.episodes[fullPlayer.currentIndex + 1];
  if (!nextEp || !nextEp.vid) return;
  if (isStandbyReadyOrLoadingFor(fullPlayer.seriesId, nextEp.vid, fullPlayer.preferredQuality)) return;

  if (delayMs <= 0) {
    preloadNextEpisodeInStandby();
    return;
  }
  videoDeck.preloadTimer = setTimeout(() => {
    videoDeck.preloadTimer = 0;
    preloadNextEpisodeInStandby();
  }, delayMs);
}

function maybeTriggerStandbyPreload(activeEl) {
  if (!activeEl || !fullPlayer.open || desktopState.mini_mode || videoDeck.abortTransition) return;
  const nextEp = fullPlayer.episodes[fullPlayer.currentIndex + 1];
  if (!nextEp || !nextEp.vid) return;
  if (isStandbyReadyOrLoadingFor(fullPlayer.seriesId, nextEp.vid, fullPlayer.preferredQuality)) return;

  const dur = activeEl.duration || 0;
  const cur = activeEl.currentTime || 0;
  let bufferedEnd = 0;
  if (activeEl.buffered && activeEl.buffered.length > 0) {
    bufferedEnd = activeEl.buffered.end(activeEl.buffered.length - 1);
  }
  const fullyBuffered = dur > 0 && bufferedEnd >= dur - 1.5;
  const nearEndOrPastThird = dur > 0 && (cur >= dur * 0.3 || dur - cur <= 15);
  if (fullyBuffered || nearEndOrPastThird) {
    scheduleStandbyPreload(0);
  }
}

export function ensureFullPlayerOverlay() {
  let overlay = document.getElementById("hg-full-player-overlay");
  if (overlay || !document.body) return overlay;

  overlay = document.createElement("div");
  overlay.id = "hg-full-player-overlay";
  overlay.innerHTML = `
    <div class="hg-fp-header" ${IS_MAC ? "data-tauri-drag-region" : ""}>
      <div class="hg-fp-meta" ${IS_MAC ? "data-tauri-drag-region" : ""}>
        <span class="hg-fp-title" id="hg-fp-title">加载中...</span>
        <span class="hg-fp-ep-tag" id="hg-fp-ep-tag">-</span>
        <span class="hg-fp-codec-tag" id="hg-fp-codec-tag">原生硬解</span>
      </div>
      <div class="hg-fp-actions">
        <button class="hg-fp-btn hg-fp-history-btn" id="hg-fp-history" type="button" title="播放记录 (H)">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></svg>
          <span>记录</span>
        </button>
      </div>
    </div>
    <div class="hg-fp-body">
      <div class="hg-fp-stage">
        <button class="hg-fp-btn" id="hg-fp-close" type="button" title="返回官网 (Esc)">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6"/></svg>
        </button>
        <video id="hg-native-video" class="hg-native-video is-active" playsinline muted preload="auto" disablepictureinpicture></video>
        <video id="hg-native-video-standby" class="hg-native-video" playsinline muted preload="auto" disablepictureinpicture></video>
        <div id="hg-fp-danmaku" class="hg-fp-danmaku" aria-hidden="true"></div>
        <div id="hg-fp-mini-placeholder">
          <div class="hg-mini-ph-icon">
            <svg width="36" height="36" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="2"/><rect x="12" y="11" width="7" height="6" rx="1" fill="currentColor" fill-opacity="0.2"/></svg>
          </div>
          <div>正在独立小窗中播放</div>
          <div class="hg-mini-ph-sub" id="hg-fp-mini-ph-sub">播放进度已实时同步</div>
          <button class="hg-fp-btn is-on" id="hg-fp-mini-return" type="button">回到此处继续播放</button>
        </div>
        <div class="hg-fp-status" id="hg-fp-status">
          <div class="hg-fp-spinner" id="hg-fp-spinner"></div>
          <div id="hg-fp-status-text">正在获取全集片源...</div>
          <button class="hg-fp-btn" id="hg-fp-retry" type="button" style="display:none">重试本集</button>
        </div>
      </div>
      <aside class="hg-fp-drawer" id="hg-fp-drawer">
        <div class="hg-fp-drawer-head">
          <span id="hg-fp-drawer-count">选集</span>
        </div>
        <div class="hg-fp-grid" id="hg-fp-grid"></div>
      </aside>
    </div>
    <div class="hg-fp-footer">
      <div class="hg-fp-seek-row">
        <span class="hg-fp-time" id="hg-fp-time-cur">00:00</span>
        <div class="hg-fp-seek-track" id="hg-fp-seek-track">
          <div class="hg-fp-seek-tip" id="hg-fp-seek-tip">00:00</div>
          <div class="hg-fp-seek-bg">
            <div class="hg-fp-seek-buf" id="hg-fp-seek-buf"></div>
            <div class="hg-fp-seek-fill" id="hg-fp-seek-fill"></div>
            <div class="hg-fp-seek-thumb" id="hg-fp-seek-thumb"></div>
          </div>
        </div>
        <span class="hg-fp-time" id="hg-fp-time-dur">00:00</span>
      </div>
      <div class="hg-fp-ctrl-row">
        <div class="hg-fp-footer-left">
          <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-prev" type="button" title="上一集 (↑ / K)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="19 20 9 12 19 4 19 20" fill="currentColor"/><line x1="5" y1="19" x2="5" y2="5"/></svg>
          </button>
          <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-play" type="button" title="播放 / 暂停 (Space)"></button>
          <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-next" type="button" title="下一集 (↓ / J)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="5 4 15 12 5 20 5 4" fill="currentColor"/><line x1="19" y1="5" x2="19" y2="19"/></svg>
          </button>
          <div class="hg-fp-vol-wrap" id="hg-fp-vol-wrap">
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-mute" type="button" title="静音 / 取消静音 (M)，悬浮滚轮调音量"></button>
            <div class="hg-fp-vol-popover">
              <div class="hg-fp-vol-card">
                <span class="hg-fp-vol-pct" id="hg-fp-vol-pct">0%</span>
                <div class="hg-fp-vol-track" id="hg-fp-vol-track">
                  <div class="hg-fp-vol-rail">
                    <div class="hg-fp-vol-fill" id="hg-fp-vol-fill"></div>
                    <div class="hg-fp-vol-thumb" id="hg-fp-vol-thumb"></div>
                  </div>
                </div>
              </div>
            </div>
          </div>
          <button class="hg-fp-btn" id="hg-fp-autonext" type="button" title="播完自动切下一集">连播</button>
          <div class="hg-fp-dm-wrap" id="hg-fp-dm-wrap">
            <button class="hg-fp-btn" id="hg-fp-dm-toggle" type="button" title="开启 / 关闭弹幕 (D)">弹幕 开</button>
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-dm-settings-btn" type="button" title="弹幕设置">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
            </button>
            <div class="hg-fp-dm-popover" id="hg-fp-dm-popover" role="dialog" aria-label="弹幕设置">
              <div class="hg-fp-dm-head">
                <strong>时间轴弹幕</strong>
                <button class="hg-fp-dm-close" id="hg-fp-dm-close" type="button" aria-label="关闭弹幕设置">✕</button>
              </div>
              <div class="hg-fp-dm-status-row" id="hg-fp-dm-status-row">
                <span id="hg-fp-dm-status">准备加载弹幕…</span>
                <button class="hg-fp-dm-retry-btn" id="hg-fp-dm-retry" type="button" style="display:none">刷新</button>
              </div>
              <div class="hg-fp-dm-section">
                <label class="hg-fp-dm-range">
                  <span class="hg-fp-dm-range-head"><span>不透明度</span><output id="hg-dm-opacity-val">85%</output></span>
                  <input id="hg-dm-opacity" type="range" min="20" max="100" step="5" value="85" />
                </label>
                <label class="hg-fp-dm-range">
                  <span class="hg-fp-dm-range-head"><span>字号</span><output id="hg-dm-fontsize-val">22px</output></span>
                  <input id="hg-dm-fontsize" type="range" min="16" max="32" step="2" value="22" />
                </label>
                <label class="hg-fp-dm-range">
                  <span class="hg-fp-dm-range-head"><span>滚动速度</span><output id="hg-dm-speed-val">1×</output></span>
                  <input id="hg-dm-speed" type="range" min="0.5" max="2" step="0.25" value="1" />
                </label>
                <label class="hg-fp-dm-row">
                  <span>显示区域</span>
                  <select id="hg-dm-area">
                    <option value="quarter">四分之一屏</option>
                    <option value="half">半屏</option>
                    <option value="full">全屏</option>
                  </select>
                </label>
                <label class="hg-fp-dm-row">
                  <span>弹幕密度</span>
                  <select id="hg-dm-density">
                    <option value="sparse">稀疏</option>
                    <option value="normal">适中</option>
                    <option value="dense">密集</option>
                  </select>
                </label>
                <label class="hg-fp-dm-row">
                  <span>展示方式</span>
                  <select id="hg-dm-motion">
                    <option value="scroll">滚动弹幕</option>
                    <option value="system">跟随系统减少动态</option>
                    <option value="static">静态轮换</option>
                  </select>
                </label>
              </div>
              <div class="hg-fp-dm-section">
                <label class="hg-fp-dm-check">
                  <span>过滤常见敏感词</span>
                  <input id="hg-dm-sensitive" type="checkbox" checked />
                </label>
                <textarea class="hg-fp-dm-textarea" id="hg-dm-blocked" placeholder="自定义屏蔽词（逗号或换行分隔）"></textarea>
              </div>
              <div class="hg-fp-dm-actions">
                <button class="hg-fp-btn" id="hg-dm-reset" type="button">恢复默认</button>
              </div>
            </div>
          </div>
        </div>
        <div class="hg-fp-footer-right">
          <button class="hg-fp-btn hg-fp-reaction-btn" id="hg-fp-like" type="button" aria-pressed="false" title="点赞当前剧集 (L)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"/></svg>
            <span class="hg-fp-reaction-label" id="hg-fp-like-label">点赞</span>
          </button>
          <button class="hg-fp-btn hg-fp-reaction-btn" id="hg-fp-fav" type="button" aria-pressed="false" title="收藏当前剧集 (B)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>
            <span class="hg-fp-reaction-label" id="hg-fp-fav-label">收藏</span>
          </button>
          <div class="hg-fp-quality-wrap">
            <button class="hg-fp-btn" id="hg-fp-quality-btn" type="button" title="切换清晰度">自动 ▾</button>
            <div class="hg-fp-quality-menu" id="hg-fp-quality-menu" role="menu"></div>
          </div>
          <button class="hg-fp-btn" id="hg-fp-speed" type="button" title="切换倍速 ([ / ])">1x</button>
          <button class="hg-fp-btn" id="hg-fp-mini" type="button" title="打开独立小窗播放 (⌘⇧M)">小窗</button>
          <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-pin" type="button" title="窗口置顶 (${IS_MAC ? "⌘" : "Ctrl"}+Shift+T)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/></svg>
          </button>
          <button class="hg-fp-btn" id="hg-fp-drawer-btn" type="button" title="选集列表 (E)">选集</button>
          <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-fullscreen" type="button" title="全屏 / 退出全屏">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
          </button>
          <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-help" type="button" title="快捷键说明 (?)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/></svg>
          </button>
        </div>
      </div>
    </div>
  `;

  const videoA = overlay.querySelector("#hg-native-video");
  const videoB = overlay.querySelector("#hg-native-video-standby");
  videoDeck.active = videoA;
  videoDeck.standby = videoB;

  const FP_SVG = {
    play: '<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>',
    pause: '<svg viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>',
    volHigh: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>',
    volLow: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>',
    volMute: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>',
  };
  const fpFmtTime = (sec) => {
    if (!Number.isFinite(sec) || sec < 0) return "00:00";
    const s = Math.floor(sec);
    return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  };
  const fpPlayBtn = overlay.querySelector("#hg-fp-play");
  const fpMuteBtn = overlay.querySelector("#hg-fp-mute");
  const fpVolWrap = overlay.querySelector("#hg-fp-vol-wrap");
  const fpVolTrack = overlay.querySelector("#hg-fp-vol-track");
  const fpVolFill = overlay.querySelector("#hg-fp-vol-fill");
  const fpVolThumb = overlay.querySelector("#hg-fp-vol-thumb");
  const fpVolPct = overlay.querySelector("#hg-fp-vol-pct");
  const fpTimeCur = overlay.querySelector("#hg-fp-time-cur");
  const fpTimeDur = overlay.querySelector("#hg-fp-time-dur");
  const fpSeekTrack = overlay.querySelector("#hg-fp-seek-track");
  const fpSeekTip = overlay.querySelector("#hg-fp-seek-tip");
  const fpSeekBuf = overlay.querySelector("#hg-fp-seek-buf");
  const fpSeekFill = overlay.querySelector("#hg-fp-seek-fill");
  const fpSeekThumb = overlay.querySelector("#hg-fp-seek-thumb");

  let fpSeeking = false;

  const syncFpPlaybackUi = () => {
    const v = getActiveVideoEl();
    if (!v) return;
    if (fpPlayBtn) fpPlayBtn.innerHTML = v.paused ? FP_SVG.play : FP_SVG.pause;
    const eff = v.muted ? 0 : Math.max(0, Math.min(1, v.volume || 0));
    const pct = Math.round(eff * 100);
    if (fpMuteBtn) {
      fpMuteBtn.innerHTML = eff === 0 ? FP_SVG.volMute : eff < 0.5 ? FP_SVG.volLow : FP_SVG.volHigh;
    }
    if (fpVolPct) fpVolPct.textContent = `${pct}%`;
    if (fpVolFill) fpVolFill.style.height = `${pct}%`;
    if (fpVolThumb) fpVolThumb.style.bottom = `${pct}%`;
  };

  const syncFpSeekBar = (v = getActiveVideoEl()) => {
    if (!v) return;
    const cur = v.currentTime || 0;
    const dur = v.duration || 0;
    if (fpTimeCur) fpTimeCur.textContent = fpFmtTime(cur);
    if (fpTimeDur) fpTimeDur.textContent = fpFmtTime(dur);
    if (!fpSeeking) {
      const pct = dur > 0 ? Math.max(0, Math.min(100, (cur / dur) * 100)) : 0;
      if (fpSeekFill) fpSeekFill.style.width = `${pct}%`;
      if (fpSeekThumb) fpSeekThumb.style.left = `${pct}%`;
    }
    if (fpSeekBuf) {
      if (v.buffered && v.buffered.length > 0 && dur > 0) {
        const end = v.buffered.end(v.buffered.length - 1);
        fpSeekBuf.style.width = `${Math.max(0, Math.min(100, (end / dur) * 100))}%`;
      } else {
        fpSeekBuf.style.width = "0%";
      }
    }
  };

  videoDeck.syncUi = syncFpPlaybackUi;
  videoDeck.syncSeekBar = syncFpSeekBar;

  videoA.muted = readSavedMuted();
  videoA.volume = readSavedVolume();
  videoB.muted = true;
  videoB.volume = readSavedVolume();
  syncFpPlaybackUi();

  const bindDeckVideoEvents = (el) => {
    el.addEventListener("click", () => {
      if (el !== videoDeck.active) return;
      if (el.paused) el.play().catch(() => {});
      else el.pause();
    });
    el.addEventListener("dblclick", () => {
      if (el !== videoDeck.active) return;
      if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
      else overlay.requestFullscreen?.().catch(() => {});
    });
    el.addEventListener("play", () => {
      if (el !== videoDeck.active) return;
      syncFpPlaybackUi();
      dmStartLoop();
      if (fullPlayer.open) syncPlayerPlaybackState(el);
    });
    el.addEventListener("volumechange", () => {
      if (el !== videoDeck.active || !fullPlayer.open) return;
      saveAudioPrefs(el.muted, el.volume);
      syncFpPlaybackUi();
    });
    el.addEventListener("ended", () => {
      if (el !== videoDeck.active) return;
      dmStopLoop();
      if (fullPlayer.open && fullPlayer.autoNext) {
        playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
      }
    });
    el.addEventListener("loadedmetadata", () => {
      if (el !== videoDeck.active) return;
      if (fpTimeDur) fpTimeDur.textContent = fpFmtTime(el.duration);
      if (fullPlayer.open) syncPlayerPositionState(el);
    });
    el.addEventListener("timeupdate", () => {
      if (el !== videoDeck.active || !fullPlayer.open || !fullPlayer.seriesId) return;
      syncFpSeekBar(el);
      maybeTriggerStandbyPreload(el);
      const now = Date.now();
      if (now - fullPlayer.lastProgressSavedAt >= 3000) {
        fullPlayer.lastProgressSavedAt = now;
        const ep = fullPlayer.episodes[fullPlayer.currentIndex];
        if (ep && Number.isFinite(el.currentTime) && el.currentTime > 1) {
          saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, el.currentTime, {
            duration: el.duration,
          });
        }
      }
      reportCloudProgress(false);
    });
    el.addEventListener("pause", () => {
      if (el !== videoDeck.active) return;
      syncFpPlaybackUi();
      dmStopLoop();
      if (fullPlayer.open) {
        reportCloudProgress(true);
        syncPlayerPlaybackState(el);
      }
    });
    el.addEventListener("playing", () => {
      if (el !== videoDeck.active) return;
      clearStatusTimer();
      setFullPlayerStatus(false);
      dmStartLoop();
      scheduleStandbyPreload(1800);
      if (fullPlayer.open) syncPlayerPlaybackState(el);
    });
    el.addEventListener("canplay", () => {
      if (el !== videoDeck.active) return;
      if (fullPlayer.open && el.getAttribute("src")) {
        clearStatusTimer();
        setFullPlayerStatus(false);
        dmStartLoop();
      }
    });
    el.addEventListener("canplaythrough", () => {
      if (el !== videoDeck.active) return;
      scheduleStandbyPreload(350);
    });
    el.addEventListener("seeking", () => {
      if (el !== videoDeck.active) return;
      danmakuState.anim.lastTime = undefined;
      dmStartLoop();
    });
    el.addEventListener("seeked", () => {
      if (el !== videoDeck.active) return;
      if (fullPlayer.open && el.getAttribute("src")) {
        clearStatusTimer();
        setFullPlayerStatus(false);
        danmakuState.anim.lastTime = undefined;
        dmStartLoop();
        syncPlayerPositionState(el);
      }
    });
    el.addEventListener("emptied", () => {
      if (el !== videoDeck.active) return;
      dmStopLoop();
      dmClearActiveNodes();
    });
    el.addEventListener("error", () => {
      if (el !== videoDeck.active) return;
      if (!fullPlayer.open || !el.getAttribute("src")) return;
      clearStatusTimer();
      setFullPlayerStatus(true, "视频播放失败，请点击重试或切换集数", true);
    });
  };

  bindDeckVideoEvents(videoA);
  bindDeckVideoEvents(videoB);

  overlay.querySelector("#hg-fp-prev").addEventListener("click", () => {
    playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
  });
  fpPlayBtn.addEventListener("click", () => {
    const v = getActiveVideoEl();
    if (!v) return;
    if (v.paused) v.play().catch(() => {});
    else v.pause();
  });
  overlay.querySelector("#hg-fp-next").addEventListener("click", () => {
    playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
  });

  // Seek bar hover timestamp + drag & click
  const updateFpSeekTip = (clientX) => {
    const v = getActiveVideoEl();
    if (!fpSeekTip || !v || !Number.isFinite(v.duration) || v.duration <= 0) {
      if (fpSeekTip) fpSeekTip.classList.remove("ready");
      return;
    }
    const rect = fpSeekTrack.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    const clampedPx = Math.max(22, Math.min(rect.width - 22, ratio * rect.width));
    fpSeekTip.style.left = `${clampedPx}px`;
    fpSeekTip.textContent = fpFmtTime(ratio * v.duration);
    fpSeekTip.classList.add("ready");
  };
  const seekFpFromX = (clientX) => {
    const v = getActiveVideoEl();
    const rect = fpSeekTrack.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    const pct = ratio * 100;
    fpSeekFill.style.width = `${pct}%`;
    fpSeekThumb.style.left = `${pct}%`;
    updateFpSeekTip(clientX);
    if (v && Number.isFinite(v.duration) && v.duration > 0) {
      v.currentTime = ratio * v.duration;
    }
  };
  fpSeekTrack.addEventListener("pointerdown", (e) => {
    e.stopPropagation();
    fpSeeking = true;
    fpSeekTrack.classList.add("dragging");
    fpSeekTrack.setPointerCapture(e.pointerId);
    seekFpFromX(e.clientX);
  });
  fpSeekTrack.addEventListener("pointermove", (e) => {
    updateFpSeekTip(e.clientX);
    if (!fpSeeking) return;
    seekFpFromX(e.clientX);
  });
  fpSeekTrack.addEventListener("pointerup", (e) => {
    if (!fpSeeking) return;
    fpSeeking = false;
    fpSeekTrack.classList.remove("dragging");
    try {
      fpSeekTrack.releasePointerCapture(e.pointerId);
    } catch (_) {}
  });

  // Vertical volume popover + wheel adjust
  const setFpVolume = (val, toast = false) => {
    const v = getActiveVideoEl();
    if (!v) return;
    const clamped = Math.max(0, Math.min(1, Math.round(val * 100) / 100));
    v.volume = clamped;
    v.muted = clamped === 0;
    saveAudioPrefs(v.muted, v.volume);
    syncFpPlaybackUi();
    if (toast) showToast(`音量 ${Math.round(clamped * 100)}%`);
  };
  fpMuteBtn.addEventListener("click", () => {
    const v = getActiveVideoEl();
    if (!v) return;
    v.muted = !v.muted;
    if (!v.muted && v.volume === 0) v.volume = readSavedVolume();
    saveAudioPrefs(v.muted, v.volume);
    syncFpPlaybackUi();
  });
  let fpVolDragging = false;
  const updateFpVolFromY = (clientY) => {
    const rect = fpVolTrack.getBoundingClientRect();
    setFpVolume(1 - (clientY - rect.top) / Math.max(1, rect.height));
  };
  fpVolTrack.addEventListener("pointerdown", (e) => {
    e.stopPropagation();
    fpVolDragging = true;
    fpVolWrap.classList.add("dragging");
    fpVolTrack.setPointerCapture(e.pointerId);
    updateFpVolFromY(e.clientY);
  });
  fpVolTrack.addEventListener("pointermove", (e) => {
    if (!fpVolDragging) return;
    updateFpVolFromY(e.clientY);
  });
  fpVolTrack.addEventListener("pointerup", (e) => {
    if (!fpVolDragging) return;
    fpVolDragging = false;
    fpVolWrap.classList.remove("dragging");
    try {
      fpVolTrack.releasePointerCapture(e.pointerId);
    } catch (_) {}
  });
  fpVolWrap.addEventListener(
    "wheel",
    (e) => {
      if (Math.abs(e.deltaY) < 2) return;
      e.preventDefault();
      e.stopPropagation();
      const v = getActiveVideoEl();
      if (!v) return;
      const cur = v.muted ? 0 : v.volume || 0;
      setFpVolume(cur + (e.deltaY < 0 ? 0.05 : -0.05), true);
    },
    { passive: false }
  );

  overlay.querySelector("#hg-fp-like").addEventListener("click", () => {
    toggleSeriesLike();
  });
  overlay.querySelector("#hg-fp-fav").addEventListener("click", () => {
    toggleSeriesFavorite();
  });
  overlay.querySelector("#hg-fp-pin").addEventListener("click", () => {
    invoke("toggle_always_on_top")
      .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
      .catch(() => {});
  });
  overlay.querySelector("#hg-fp-fullscreen").addEventListener("click", () => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    else overlay.requestFullscreen?.().catch(() => {});
  });
  overlay.querySelector("#hg-fp-help").addEventListener("click", () => {
    toggleHelpModal();
  });
  overlay.querySelector("#hg-fp-quality-btn").addEventListener("click", (e) => {
    e.stopPropagation();
    toggleDanmakuPopover(false);
    toggleQualityMenu();
  });
  overlay.querySelector("#hg-fp-dm-toggle").addEventListener("click", (e) => {
    e.stopPropagation();
    toggleDanmakuEnabled(false);
  });
  overlay.querySelector("#hg-fp-dm-settings-btn").addEventListener("click", (e) => {
    e.stopPropagation();
    toggleDanmakuPopover();
  });
  overlay.querySelector("#hg-fp-dm-close").addEventListener("click", (e) => {
    e.stopPropagation();
    toggleDanmakuPopover(false);
  });
  overlay.querySelector("#hg-fp-dm-popover").addEventListener("click", (e) => {
    e.stopPropagation();
  });
  overlay.querySelector("#hg-fp-dm-popover").addEventListener("wheel", (e) => {
    e.stopPropagation();
  });
  overlay.querySelector("#hg-fp-dm-retry").addEventListener("click", (e) => {
    e.stopPropagation();
    const ep = fullPlayer.episodes[fullPlayer.currentIndex];
    if (fullPlayer.seriesId && ep) {
      loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, true);
    }
  });
  overlay.querySelector("#hg-dm-opacity").addEventListener("input", (e) => {
    updateDanmakuSettings({ opacity: Number(e.target.value) });
  });
  overlay.querySelector("#hg-dm-fontsize").addEventListener("input", (e) => {
    updateDanmakuSettings({ fontSize: Number(e.target.value) }, { relayout: true });
  });
  overlay.querySelector("#hg-dm-speed").addEventListener("input", (e) => {
    updateDanmakuSettings({ speed: Number(e.target.value) });
  });
  overlay.querySelector("#hg-dm-area").addEventListener("change", (e) => {
    updateDanmakuSettings({ area: e.target.value }, { relayout: true });
  });
  overlay.querySelector("#hg-dm-density").addEventListener("change", (e) => {
    updateDanmakuSettings({ density: e.target.value }, { relayout: true });
  });
  overlay.querySelector("#hg-dm-motion").addEventListener("change", (e) => {
    updateDanmakuSettings({ motionMode: e.target.value }, { relayout: true });
  });
  overlay.querySelector("#hg-dm-sensitive").addEventListener("change", (e) => {
    updateDanmakuSettings({ sensitiveFilter: !!e.target.checked }, { filterActive: true });
  });
  overlay.querySelector("#hg-dm-blocked").addEventListener("input", (e) => {
    updateDanmakuSettings({ blockedWords: e.target.value }, { filterActive: true });
  });
  overlay.querySelector("#hg-dm-reset").addEventListener("click", () => {
    const keepEnabled = danmakuState.settings.enabled;
    updateDanmakuSettings({ ...DEFAULT_DANMAKU_SETTINGS, enabled: keepEnabled }, { relayout: true });
    showToast("已恢复默认弹幕设置");
  });
  overlay.addEventListener("click", (e) => {
    if (fullPlayer.qualityMenuOpen && !e.target.closest(".hg-fp-quality-wrap")) {
      toggleQualityMenu(false);
    }
    if (danmakuState.popoverOpen && !e.target.closest("#hg-fp-dm-wrap")) {
      toggleDanmakuPopover(false);
    }
  });
  overlay.querySelector("#hg-fp-mini-return").addEventListener("click", () => {
    invoke("close_mini_player")
      .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
      .catch(() => {});
  });
  overlay.querySelector("#hg-fp-mini").addEventListener("click", () => {
    if (desktopState.mini_mode) {
      invoke("close_mini_player")
        .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
        .catch(() => {});
    } else {
      requestOpenMini();
    }
  });
  overlay.querySelector("#hg-fp-speed").addEventListener("click", () => {
    const idx = SPEEDS.indexOf(fullPlayer.playbackRate);
    const next = SPEEDS[(idx + 1) % SPEEDS.length];
    setFullPlayerSpeed(next);
  });
  overlay.querySelector("#hg-fp-autonext").addEventListener("click", () => {
    fullPlayer.autoNext = !fullPlayer.autoNext;
    localStorage.setItem(AUTO_NEXT_KEY, fullPlayer.autoNext ? "1" : "0");
    syncFullPlayerHeaderButtons();
    showToast(fullPlayer.autoNext ? "🔁 已开启自动连播" : "已关闭自动连播");
  });
  overlay.querySelector("#hg-fp-drawer-btn").addEventListener("click", () => {
    toggleFullPlayerDrawer();
  });
  overlay.querySelector("#hg-fp-history").addEventListener("click", () => {
    toggleHistoryModal();
  });
  overlay.querySelector("#hg-fp-close").addEventListener("click", () => {
    closeFullPlayer();
  });
  overlay.querySelector("#hg-fp-retry").addEventListener("click", () => {
    playFullEpisodeByIndex(fullPlayer.currentIndex, { forceReload: true });
  });

  // Mouse wheel / trackpad vertical scroll on video stage switches previous/next episode
  let lastWheelSwitchAt = 0;
  const stageEl = overlay.querySelector(".hg-fp-stage");
  const dmLayerEl = overlay.querySelector("#hg-fp-danmaku");
  if (dmLayerEl && typeof ResizeObserver === "function") {
    danmakuState.width = dmLayerEl.clientWidth;
    danmakuState.height = dmLayerEl.clientHeight;
    danmakuState.resizeObserver = new ResizeObserver(() => {
      dmResizeLayer(dmLayerEl.clientWidth, dmLayerEl.clientHeight);
    });
    danmakuState.resizeObserver.observe(dmLayerEl);
  }
  stageEl.addEventListener(
    "wheel",
    (e) => {
      if (!fullPlayer.open || fullPlayer.qualityMenuOpen || danmakuState.popoverOpen) return;
      if (Math.abs(e.deltaY) < 18 || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      e.preventDefault();
      const now = Date.now();
      if (now - lastWheelSwitchAt < 450) return;
      lastWheelSwitchAt = now;
      if (e.deltaY > 0) {
        playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
      } else {
        playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
      }
    },
    { passive: false }
  );

  document.body.appendChild(overlay);
  syncFullPlayerHeaderButtons();
  syncDanmakuUi();
  return overlay;
}

export function setFullPlayerStatus(visible, message = "", isError = false) {
  const box = document.getElementById("hg-fp-status");
  const spinner = document.getElementById("hg-fp-spinner");
  const text = document.getElementById("hg-fp-status-text");
  const retry = document.getElementById("hg-fp-retry");
  if (!box) return;
  box.classList.toggle("show", !!visible);
  if (text && message) text.textContent = message;
  if (spinner) spinner.style.display = isError ? "none" : "block";
  if (retry) retry.style.display = isError ? "inline-flex" : "none";
}

export function setFullPlayerSpeed(rate) {
  fullPlayer.playbackRate = rate;
  const video = document.getElementById("hg-native-video");
  if (video) {
    video.playbackRate = rate;
    if (fullPlayer.open) syncPlayerPositionState(video);
  }
  syncFullPlayerHeaderButtons();
  showToast(`⚡ 倍速 ${rate}x`);
}

export function syncFullPlayerMediaSession() {
  if (!fullPlayer.open || desktopState.mini_mode) return;
  const ep = fullPlayer.episodes[fullPlayer.currentIndex];
  const total = fullPlayer.episodes.length || fullPlayer.seriesTotal || 0;
  const artist = ep
    ? total > 0
      ? `第 ${ep.vid_index} / ${total} 集`
      : `第 ${ep.vid_index} 集`
    : "红果短剧";
  updatePlayerMediaSession({
    title: fullPlayer.seriesTitle || "红果短剧",
    artist,
    album: "红果短剧",
    coverUrl: fullPlayer.seriesCover || "",
  });
  bindPlayerMediaActions({
    play: () => {
      const v = getActiveVideoEl();
      if (v) v.play().catch(() => {});
    },
    pause: () => {
      const v = getActiveVideoEl();
      if (v) v.pause();
    },
    previoustrack: () => {
      if (fullPlayer.open) playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
    },
    nexttrack: () => {
      if (fullPlayer.open) playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
    },
    seekbackward: (details) => {
      const v = getActiveVideoEl();
      if (!v || !Number.isFinite(v.duration)) return;
      const offset = Number(details?.seekOffset) || 10;
      v.currentTime = Math.max(0, (v.currentTime || 0) - offset);
      syncPlayerPositionState(v);
    },
    seekforward: (details) => {
      const v = getActiveVideoEl();
      if (!v || !Number.isFinite(v.duration)) return;
      const offset = Number(details?.seekOffset) || 10;
      v.currentTime = Math.min(v.duration, (v.currentTime || 0) + offset);
      syncPlayerPositionState(v);
    },
    seekto: (details) => {
      const v = getActiveVideoEl();
      if (!v || !Number.isFinite(v.duration) || typeof details?.seekTime !== "number") return;
      v.currentTime = Math.max(0, Math.min(v.duration, details.seekTime));
      syncPlayerPositionState(v);
    },
  });
}

export function toggleFullPlayerDrawer(force) {
  const drawer = document.getElementById("hg-fp-drawer");
  if (!drawer) return;
  fullPlayer.drawerOpen = typeof force === "boolean" ? force : !fullPlayer.drawerOpen;
  drawer.classList.toggle("collapsed", !fullPlayer.drawerOpen);
  syncFullPlayerHeaderButtons();
}

export function toggleQualityMenu(force) {
  const menu = document.getElementById("hg-fp-quality-menu");
  if (!menu) return;
  fullPlayer.qualityMenuOpen = typeof force === "boolean" ? force : !fullPlayer.qualityMenuOpen;
  if (fullPlayer.qualityMenuOpen) renderQualityMenu();
  menu.classList.toggle("open", fullPlayer.qualityMenuOpen);
}

export function formatQualityLabel(id) {
  if (!id || id === "auto") return "自动";
  return String(id).toUpperCase();
}

export function renderQualityMenu() {
  const menu = document.getElementById("hg-fp-quality-menu");
  if (!menu) return;
  menu.innerHTML = "";

  const options = [
    {
      id: "auto",
      label: "自动（最高画质）",
      sub: fullPlayer.activeQuality ? formatQualityLabel(fullPlayer.activeQuality) : "",
    },
  ];
  const tiers =
    Array.isArray(fullPlayer.availableQualities) && fullPlayer.availableQualities.length
      ? fullPlayer.availableQualities
      : [
          { id: "1080p", label: "1080P", codec: "" },
          { id: "720p", label: "720P", codec: "" },
          { id: "540p", label: "540P", codec: "" },
          { id: "360p", label: "360P", codec: "" },
        ];
  tiers.forEach((tier) => {
    options.push({
      id: String(tier.id || "").toLowerCase(),
      label: tier.label || formatQualityLabel(tier.id),
      sub: tier.codec ? String(tier.codec).toUpperCase() : "",
    });
  });

  options.forEach((opt) => {
    const btn = document.createElement("button");
    btn.type = "button";
    const isSelected = fullPlayer.preferredQuality === opt.id;
    btn.className = "hg-fp-quality-item" + (isSelected ? " active" : "");
    btn.innerHTML = `<span>${opt.label}</span><span class="hg-fp-quality-sub">${isSelected ? "✓ " : ""}${opt.sub || ""}</span>`;
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      selectFullPlayerQuality(opt.id);
    });
    menu.appendChild(btn);
  });
}

export function selectFullPlayerQuality(qualityId) {
  const normalized = VALID_FULLPLAY_QUALITIES.has(qualityId) ? qualityId : "auto";
  toggleQualityMenu(false);
  if (fullPlayer.preferredQuality === normalized) return;
  fullPlayer.preferredQuality = normalized;
  try {
    localStorage.setItem(FULLPLAY_QUALITY_KEY, normalized);
  } catch (_) {}
  clearStandbyPreload({ unload: true });
  syncFullPlayerHeaderButtons();

  const video = getActiveVideoEl();
  const curTime = video && Number.isFinite(video.currentTime) ? video.currentTime : 0;
  const wasPaused = video ? video.paused : false;
  showToast(`🎞 正在切换清晰度：${normalized === "auto" ? "自动最高" : formatQualityLabel(normalized)}`);
  playFullEpisodeByIndex(fullPlayer.currentIndex, {
    resumeTime: curTime,
    autoPlay: !wasPaused,
  });
}

export function syncFullPlayerHeaderButtons() {
  const speedBtn = document.getElementById("hg-fp-speed");
  const qualityBtn = document.getElementById("hg-fp-quality-btn");
  const autoBtn = document.getElementById("hg-fp-autonext");
  const drawerBtn = document.getElementById("hg-fp-drawer-btn");
  if (speedBtn) speedBtn.textContent = `${fullPlayer.playbackRate}x`;
  if (qualityBtn) {
    const shown =
      fullPlayer.preferredQuality === "auto"
        ? fullPlayer.activeQuality
          ? `自动·${formatQualityLabel(fullPlayer.activeQuality)}`
          : "自动"
        : formatQualityLabel(fullPlayer.activeQuality || fullPlayer.preferredQuality);
    qualityBtn.textContent = `${shown} ▾`;
  }
  const pinFpBtn = document.getElementById("hg-fp-pin");
  if (pinFpBtn) {
    pinFpBtn.classList.toggle("is-on", !!desktopState.always_on_top);
  }
  const miniFpBtn = document.getElementById("hg-fp-mini");
  if (miniFpBtn) {
    miniFpBtn.classList.toggle("is-on", !!desktopState.mini_mode);
    miniFpBtn.textContent = desktopState.mini_mode ? "关小窗" : "小窗";
  }
  if (autoBtn) autoBtn.classList.toggle("is-on", fullPlayer.autoNext);
  if (drawerBtn) drawerBtn.classList.toggle("is-on", fullPlayer.drawerOpen);
  syncReactionButtons();
}

export function syncReactionButtons() {
  const likeBtn = document.getElementById("hg-fp-like");
  const likeLabel = document.getElementById("hg-fp-like-label");
  if (likeBtn) {
    const liked = !!fullPlayer.liked;
    likeBtn.classList.toggle("is-liked", liked);
    likeBtn.setAttribute("aria-pressed", liked ? "true" : "false");
    likeBtn.title = liked ? "取消点赞 (L)" : "点赞当前剧集 (L)";
    const svg = likeBtn.querySelector("svg");
    if (svg) svg.setAttribute("fill", liked ? "currentColor" : "none");
    if (likeLabel) likeLabel.textContent = liked ? "已赞" : "点赞";
  }
  const favBtn = document.getElementById("hg-fp-fav");
  const favLabel = document.getElementById("hg-fp-fav-label");
  if (favBtn) {
    const favorited = !!fullPlayer.favorited;
    favBtn.classList.toggle("is-favorited", favorited);
    favBtn.setAttribute("aria-pressed", favorited ? "true" : "false");
    favBtn.title = favorited ? "取消收藏 (B)" : "收藏当前剧集 (B)";
    const svg = favBtn.querySelector("svg");
    if (svg) svg.setAttribute("fill", favorited ? "currentColor" : "none");
    if (favLabel) favLabel.textContent = favorited ? "已藏" : "收藏";
  }
}

export async function loadSeriesReactionStatus(seriesId) {
  const sid = String(seriesId || "").trim();
  const seq = ++fullPlayer.reactionSeq;
  const likeEpoch = ++fullPlayer.likeSeq;
  const favEpoch = ++fullPlayer.favSeq;
  fullPlayer.reactionSeriesId = sid;
  fullPlayer.liked = false;
  fullPlayer.favorited = false;
  fullPlayer.reactionSignedIn = null;
  fullPlayer.likeBusy = false;
  fullPlayer.favoriteBusy = false;
  syncReactionButtons();
  if (!sid) return;
  try {
    const res = await invoke("get_series_reaction_status", { seriesId: sid });
    if (seq !== fullPlayer.reactionSeq || fullPlayer.seriesId !== sid) return;
    fullPlayer.reactionSignedIn = !!res?.signed_in;
    if (res?.signed_in) {
      // Never let a slower initial status fetch overwrite a newer user click.
      if (res.like_known && likeEpoch === fullPlayer.likeSeq) {
        fullPlayer.liked = !!res.liked;
      }
      if (res.favorite_known && favEpoch === fullPlayer.favSeq) {
        fullPlayer.favorited = !!res.favorited;
      }
    }
    syncReactionButtons();
  } catch (err) {
    console.warn("[HG] get_series_reaction_status failed:", err);
  }
}

export async function toggleSeriesLike() {
  if (!fullPlayer.open || !fullPlayer.seriesId || fullPlayer.likeBusy) return;
  if (fullPlayer.reactionSignedIn === false) {
    showToast("请先登录红果账号后再点赞");
    return;
  }
  const sid = String(fullPlayer.seriesId);
  const ep = fullPlayer.episodes[fullPlayer.currentIndex];
  const prev = !!fullPlayer.liked;
  const next = !prev;
  const seq = fullPlayer.reactionSeq;
  const likeEpoch = ++fullPlayer.likeSeq;
  fullPlayer.likeBusy = true;
  // Optimistic update: reflect the new state immediately and revert on failure.
  fullPlayer.liked = next;
  syncReactionButtons();
  try {
    const res = await invoke("set_series_like", {
      seriesId: sid,
      videoId: ep?.vid || null,
      liked: next,
    });
    if (seq !== fullPlayer.reactionSeq || likeEpoch !== fullPlayer.likeSeq || fullPlayer.seriesId !== sid) return;
    if (res && res.signed_in === false) {
      fullPlayer.reactionSignedIn = false;
      fullPlayer.liked = prev;
      showToast("请先登录红果账号后再点赞");
      return;
    }
    if (!res?.ok) {
      console.warn("[HG] set_series_like failed:", res);
      fullPlayer.liked = typeof res?.active === "boolean" ? res.active : prev;
      showToast(res?.error || (next ? "点赞失败，已恢复状态" : "取消点赞失败，已恢复状态"), 2600);
      return;
    }
    fullPlayer.reactionSignedIn = true;
    fullPlayer.liked = !!res.active;
  } catch (err) {
    if (seq !== fullPlayer.reactionSeq || likeEpoch !== fullPlayer.likeSeq || fullPlayer.seriesId !== sid) return;
    console.warn("[HG] set_series_like threw:", err);
    fullPlayer.liked = prev;
    const msg = typeof err === "string" ? err : err?.message || "点赞操作失败";
    showToast(`${msg}，已恢复状态`, 2600);
  } finally {
    if (seq === fullPlayer.reactionSeq && fullPlayer.seriesId === sid) {
      fullPlayer.likeBusy = false;
      syncReactionButtons();
    }
  }
}

export async function toggleSeriesFavorite() {
  if (!fullPlayer.open || !fullPlayer.seriesId || fullPlayer.favoriteBusy) return;
  if (fullPlayer.reactionSignedIn === false) {
    showToast("请先登录红果账号后再收藏");
    return;
  }
  const sid = String(fullPlayer.seriesId);
  const prev = !!fullPlayer.favorited;
  const next = !prev;
  const seq = fullPlayer.reactionSeq;
  const favEpoch = ++fullPlayer.favSeq;
  fullPlayer.favoriteBusy = true;
  // Optimistic update: reflect the new state immediately and revert on failure.
  fullPlayer.favorited = next;
  syncReactionButtons();
  try {
    const res = await invoke("set_account_favorite", {
      seriesId: sid,
      favorite: next,
    });
    if (seq !== fullPlayer.reactionSeq || favEpoch !== fullPlayer.favSeq || fullPlayer.seriesId !== sid) return;
    if (res && res.signed_in === false) {
      fullPlayer.reactionSignedIn = false;
      fullPlayer.favorited = prev;
      showToast("请先登录红果账号后再收藏");
      return;
    }
    if (!res?.ok) {
      console.warn("[HG] set_account_favorite failed:", res);
      fullPlayer.favorited = typeof res?.active === "boolean" ? res.active : prev;
      showToast(res?.error || (next ? "收藏失败，已恢复状态" : "取消收藏失败，已恢复状态"), 2600);
      return;
    }
    fullPlayer.reactionSignedIn = true;
    fullPlayer.favorited = !!res.active;
  } catch (err) {
    if (seq !== fullPlayer.reactionSeq || favEpoch !== fullPlayer.favSeq || fullPlayer.seriesId !== sid) return;
    console.warn("[HG] set_account_favorite threw:", err);
    fullPlayer.favorited = prev;
    const msg = typeof err === "string" ? err : err?.message || "收藏操作失败";
    showToast(`${msg}，已恢复状态`, 2600);
  } finally {
    if (seq === fullPlayer.reactionSeq && fullPlayer.seriesId === sid) {
      fullPlayer.favoriteBusy = false;
      syncReactionButtons();
    }
  }
}

export function renderFullEpisodeGrid() {
  const grid = document.getElementById("hg-fp-grid");
  const count = document.getElementById("hg-fp-drawer-count");
  if (!grid) return;
  if (count) count.textContent = `全集选集（共 ${fullPlayer.episodes.length} 集）`;
  grid.innerHTML = "";
  const frag = document.createDocumentFragment();
  fullPlayer.episodes.forEach((ep, idx) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "hg-ep-item" + (idx === fullPlayer.currentIndex ? " active" : "");
    btn.textContent = String(ep.vid_index || idx + 1);
    btn.title = ep.title || `第 ${ep.vid_index || idx + 1} 集`;
    btn.dataset.epIdx = String(idx);
    btn.addEventListener("click", () => {
      playFullEpisodeByIndex(idx);
      if (desktopState.mini_mode) toggleFullPlayerDrawer(false);
    });
    frag.appendChild(btn);
  });
  grid.appendChild(frag);
  const activeEl = grid.querySelector(".hg-ep-item.active");
  if (activeEl) activeEl.scrollIntoView({ block: "nearest" });
}

export function highlightActiveEpisodeButton() {
  const grid = document.getElementById("hg-fp-grid");
  if (!grid) return;
  grid.querySelectorAll(".hg-ep-item").forEach((el) => {
    const active = Number(el.dataset.epIdx) === fullPlayer.currentIndex;
    el.classList.toggle("active", active);
    if (active) el.scrollIntoView({ block: "nearest" });
  });
}

export async function playFullEpisodeByIndex(
  index,
  { resumeTime = 0, autoPlay = true, forceReload = false } = {}
) {
  if (!fullPlayer.open || !fullPlayer.episodes.length) return;
  if (index < 0) {
    showToast("已经是第 1 集了");
    return;
  }
  if (index >= fullPlayer.episodes.length) {
    reportCloudProgress(true);
    showToast("🎉 已看完最后一集");
    return;
  }

  reportCloudProgress(true);
  cancelActiveTransition();
  clearPreloadTimer();

  const seq = ++fullPlayer.requestSeq;
  fullPlayer.currentIndex = index;
  const ep = fullPlayer.episodes[index];
  const nextEp = fullPlayer.episodes[index + 1] || null;
  const nextEp2 = fullPlayer.episodes[index + 2] || null;

  const epTag = document.getElementById("hg-fp-ep-tag");
  const codecTag = document.getElementById("hg-fp-codec-tag");
  if (epTag) epTag.textContent = `第 ${ep.vid_index} / ${fullPlayer.episodes.length} 集`;
  highlightActiveEpisodeButton();
  syncFullPlayerMediaSession();

  // Reset danmaku for this episode and fetch immediately (hits warm cache if preloaded)
  const sameEpisodeLoaded =
    danmakuState.seriesId === String(fullPlayer.seriesId) &&
    danmakuState.vid === String(ep.vid) &&
    danmakuState.loaded &&
    !danmakuState.error;
  if (sameEpisodeLoaded) {
    dmStopLoop();
    dmClearActiveNodes();
  } else {
    dmResetEpisode(fullPlayer.seriesId, ep.vid);
    if (danmakuState.settings.enabled && !desktopState.mini_mode) {
      loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, false);
    }
  }

  const activeVideo = getActiveVideoEl();
  const standbyVideo = getStandbyVideoEl();
  const desiredMuted = activeVideo ? !!activeVideo.muted : readSavedMuted();
  const desiredVolume =
    activeVideo && Number.isFinite(activeVideo.volume) && activeVideo.volume > 0
      ? activeVideo.volume
      : readSavedVolume();

  const kickBackendPrefetch = () => {
    const nextVids = [nextEp?.vid, nextEp2?.vid].filter(Boolean).map(String);
    if (!nextVids.length) return;
    invoke("prefetch_episodes", {
      seriesId: String(fullPlayer.seriesId),
      currentVid: String(ep.vid),
      quality: fullPlayer.preferredQuality,
      nextVids,
    }).catch(() => {});
  };

  const promoteStandbyAndStart = (res, { triggerBackendPrefetch = false, preloadDelay = 500 } = {}) => {
    clearStatusTimer();
    setFullPlayerStatus(false);
    if (res) applyResolvedStreamMeta(res);
    if (standbyVideo && resumeTime <= 1 && standbyVideo.currentTime > 0.08) {
      try {
        standbyVideo.currentTime = 0;
      } catch (_) {}
    }
    const promoted = swapDeckVideos(desiredMuted, desiredVolume, fullPlayer.playbackRate);
    videoDeck.syncSeekBar?.(promoted);
    saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, resumeTime > 1 ? resumeTime : 0, {
      duration: promoted?.duration,
    });
    if (autoPlay && promoted) {
      const p = promoted.play();
      if (p && typeof p.catch === "function") {
        p.catch(() => {
          videoDeck.syncUi?.();
        });
      }
    } else if (promoted) {
      promoted.pause();
    }
    videoDeck.syncUi?.();
    if (triggerBackendPrefetch) kickBackendPrefetch();
    scheduleStandbyPreload(preloadDelay);
  };

  const sm = videoDeck.standbyMeta;
  const standbyMatches =
    !forceReload &&
    resumeTime <= 1 &&
    sm.seriesId === String(fullPlayer.seriesId) &&
    sm.vid === String(ep.vid) &&
    sm.preferredQuality === fullPlayer.preferredQuality &&
    !!sm.streamInfo &&
    !sm.error &&
    !!standbyVideo &&
    !!standbyVideo.getAttribute("src");

  // Fast Path 1: standby already decoded frame 0 -> synchronous zero-stutter swap!
  if (standbyMatches && standbyVideo.readyState >= 2) {
    const res = sm.streamInfo;
    clearStandbyPreload({ unload: false });
    promoteStandbyAndStart(res, { triggerBackendPrefetch: true, preloadDelay: 350 });
    return;
  }

  // Fast Path 2: standby is already loading the target episode -> keep current frame visible
  // until standby reaches HAVE_CURRENT_DATA, then swap cleanly.
  if (standbyMatches) {
    const res = sm.streamInfo;
    clearStandbyPreload({ unload: false });
    applyResolvedStreamMeta(res);
    if (activeVideo) {
      try {
        activeVideo.pause();
      } catch (_) {}
    }
    scheduleStatusOverlay(`正在准备第 ${ep.vid_index} 集（原生硬解）...`, 280);

    let fallbackTimer = 0;
    const onReady = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      cancelActiveTransition();
      promoteStandbyAndStart(res, { triggerBackendPrefetch: true, preloadDelay: 450 });
    };
    const onFail = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      cancelActiveTransition();
      resetVideoElement(standbyVideo);
      playFullEpisodeByIndex(index, { resumeTime, autoPlay, forceReload: true });
    };
    const cleanup = () => {
      if (fallbackTimer) {
        clearTimeout(fallbackTimer);
        fallbackTimer = 0;
      }
      standbyVideo.removeEventListener("loadeddata", onReady);
      standbyVideo.removeEventListener("canplay", onReady);
      standbyVideo.removeEventListener("error", onFail);
    };
    videoDeck.abortTransition = cleanup;
    standbyVideo.addEventListener("loadeddata", onReady, { once: true });
    standbyVideo.addEventListener("canplay", onReady, { once: true });
    standbyVideo.addEventListener("error", onFail, { once: true });
    if (standbyVideo.readyState >= 2) {
      onReady();
    } else if (standbyVideo.readyState >= 1) {
      fallbackTimer = setTimeout(onReady, 150);
    }
    return;
  }

  // Path 3: Cold / seek / quality-change transition -> keep current frame on screen (no black flash),
  // resolve & buffer into standby, then swap cleanly once frame 0 / seek target is ready.
  clearStandbyPreload({ unload: true });
  const hasActiveFrame = !!(activeVideo && activeVideo.getAttribute("src") && activeVideo.readyState >= 2);
  if (activeVideo) {
    try {
      activeVideo.pause();
    } catch (_) {}
  }
  if (!hasActiveFrame) {
    if (codecTag) codecTag.textContent = "解析中...";
    scheduleStatusOverlay(`正在准备第 ${ep.vid_index} 集（原生硬解）...`, 0);
  } else {
    scheduleStatusOverlay(`正在准备第 ${ep.vid_index} 集（原生硬解）...`, 280);
  }

  try {
    const res = await invoke("resolve_episode_stream", {
      seriesId: fullPlayer.seriesId,
      vid: ep.vid,
      quality: fullPlayer.preferredQuality,
      nextVid: nextEp ? nextEp.vid : null,
      nextVid2: nextEp2 ? nextEp2.vid : null,
    });
    if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;

    applyResolvedStreamMeta(res);

    if (!res?.stream_url || !standbyVideo) {
      throw new Error("未返回有效播放流地址");
    }

    saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, resumeTime);
    const targetUrl = forceReload ? `${res.stream_url}&_r=${seq}` : res.stream_url;
    standbyVideo.muted = true;
    standbyVideo.preload = "auto";
    standbyVideo.playbackRate = fullPlayer.playbackRate;

    let seekRequested = false;
    let fallbackTimer = 0;

    const finishSwap = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      cancelActiveTransition();
      promoteStandbyAndStart(res, { triggerBackendPrefetch: false, preloadDelay: 1200 });
    };

    const waitFrameOrSwap = () => {
      if (standbyVideo.readyState >= 2) {
        finishSwap();
      } else {
        standbyVideo.addEventListener("loadeddata", onFrameReady, { once: true });
        standbyVideo.addEventListener("canplay", onFrameReady, { once: true });
        if (!fallbackTimer) {
          fallbackTimer = setTimeout(() => {
            fallbackTimer = 0;
            onFrameReady();
          }, 150);
        }
      }
    };

    const onFrameReady = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      if (seekRequested) return;
      finishSwap();
    };

    const onSeeked = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      seekRequested = false;
      waitFrameOrSwap();
    };

    const onMeta = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      standbyVideo.playbackRate = fullPlayer.playbackRate;
      const shouldSeek =
        resumeTime > 1 && Number.isFinite(standbyVideo.duration) && resumeTime < standbyVideo.duration - 1;
      if (shouldSeek) {
        seekRequested = true;
        standbyVideo.addEventListener("seeked", onSeeked, { once: true });
        standbyVideo.currentTime = resumeTime;
      } else {
        waitFrameOrSwap();
      }
    };

    const onErr = () => {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      cancelActiveTransition();
      resetVideoElement(standbyVideo);
      if (codecTag) codecTag.textContent = "加载失败";
      setFullPlayerStatus(true, "视频播放失败，请点击重试或切换集数", true);
    };

    const cleanup = () => {
      if (fallbackTimer) {
        clearTimeout(fallbackTimer);
        fallbackTimer = 0;
      }
      standbyVideo.removeEventListener("loadedmetadata", onMeta);
      standbyVideo.removeEventListener("loadeddata", onFrameReady);
      standbyVideo.removeEventListener("canplay", onFrameReady);
      standbyVideo.removeEventListener("seeked", onSeeked);
      standbyVideo.removeEventListener("error", onErr);
    };
    videoDeck.abortTransition = cleanup;
    standbyVideo.addEventListener("loadedmetadata", onMeta, { once: true });
    standbyVideo.addEventListener("error", onErr, { once: true });
    standbyVideo.src = targetUrl;
    standbyVideo.load();
  } catch (err) {
    if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
    cancelActiveTransition();
    const msg = typeof err === "string" ? err : err?.message || "解析片源失败";
    if (codecTag) codecTag.textContent = "加载失败";
    setFullPlayerStatus(true, `第 ${ep.vid_index} 集加载失败：${msg}`, true);
  }
}

export async function openFullPlayer(explicitSeriesId, resumeOverride = null) {
  const seriesId = explicitSeriesId || detectCurrentSeriesId();
  if (!seriesId) {
    showToast("请先点进一部短剧的详情页或播放页");
    return;
  }

  const overlay = ensureFullPlayerOverlay();
  if (!overlay) return;

  // Pause underlying official web video so audio never doubles
  document.querySelectorAll("video").forEach((v) => {
    if (!v.classList.contains("hg-native-video")) {
      try {
        v.pause();
      } catch (_) {}
    }
  });

  cancelActiveTransition();
  clearStandbyPreload({ unload: true });
  resetVideoElement(getActiveVideoEl());
  const activeV = getActiveVideoEl();
  if (activeV) {
    activeV.muted = readSavedMuted();
    activeV.volume = readSavedVolume();
  }
  videoDeck.syncUi?.();

  fullPlayer.open = true;
  fullPlayer.seriesId = String(seriesId);
  fullPlayer.seriesCover = "";
  fullPlayer.seriesTotal = 0;
  fullPlayer.lastCloudSyncKey = "";
  document.documentElement.classList.add("hg-fullplay-open");
  overlay.classList.add("open");
  toggleFullPlayerDrawer(!desktopState.mini_mode);
  syncFullPlayerHeaderButtons();
  syncHistoryFab();
  loadSeriesReactionStatus(seriesId);

  const titleEl = document.getElementById("hg-fp-title");
  if (titleEl) titleEl.textContent = "正在加载全集目录...";
  setFullPlayerStatus(true, "正在拉取 App 全集目录...", false);

  const seq = ++fullPlayer.requestSeq;
  const webEpNum = resumeOverride ? null : getCurrentEpisodeNumber();
  const shouldCheckCloud = !resumeOverride && !(webEpNum && webEpNum > 1);
  const cloudProgressPromise = shouldCheckCloud
    ? Promise.race([
        invoke("get_cloud_progress", { seriesId: String(seriesId) }).catch(() => null),
        new Promise((resolve) => setTimeout(() => resolve(null), 1500)),
      ])
    : Promise.resolve(null);

  try {
    const [data, cloudProg] = await Promise.all([
      invoke("fetch_full_episodes", { seriesId: String(seriesId) }),
      cloudProgressPromise,
    ]);
    if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;

    const episodes = Array.isArray(data?.episodes) ? data.episodes : [];
    if (!episodes.length) throw new Error("未获取到该剧集的分集列表");

    fullPlayer.seriesTitle = data.series_title || "红果短剧";
    fullPlayer.seriesCover = typeof data.cover === "string" ? data.cover : "";
    fullPlayer.seriesTotal = Number(data.total) || episodes.length;
    fullPlayer.episodes = episodes;
    if (titleEl) titleEl.textContent = fullPlayer.seriesTitle;

    // Determine starting episode: explicit history click > web current episode > newer(cloud, local) > episode 1
    const localSaved = readProgressMap()[String(seriesId)];
    let bestSaved = null;
    if (resumeOverride) {
      bestSaved = {
        vid: resumeOverride.vid ? String(resumeOverride.vid) : "",
        vid_index: Number(resumeOverride.vidIndex ?? resumeOverride.vid_index) || 1,
        time: Math.max(0, Number(resumeOverride.time ?? resumeOverride.current_time) || 0),
      };
    } else if (cloudProg && localSaved) {
      const cloudTs = Number(cloudProg.updated_at) || 0;
      const localTs = Number(localSaved.updatedAt) || 0;
      bestSaved =
        cloudTs >= localTs
          ? {
              vid: String(cloudProg.vid || ""),
              vid_index: Number(cloudProg.vid_index) || 1,
              time: Number(cloudProg.current_time) || 0,
            }
          : localSaved;
    } else if (cloudProg) {
      bestSaved = {
        vid: String(cloudProg.vid || ""),
        vid_index: Number(cloudProg.vid_index) || 1,
        time: Number(cloudProg.current_time) || 0,
      };
    } else if (localSaved) {
      bestSaved = localSaved;
    }

    let startIdx = 0;
    let resumeTime = 0;
    if (webEpNum && webEpNum > 1) {
      const found = episodes.findIndex((e) => Number(e.vid_index) === webEpNum);
      if (found >= 0) startIdx = found;
    } else if (bestSaved) {
      const found = episodes.findIndex(
        (e) =>
          (bestSaved.vid && String(e.vid) === String(bestSaved.vid)) ||
          (bestSaved.vid_index && Number(e.vid_index) === Number(bestSaved.vid_index))
      );
      if (found >= 0) {
        startIdx = found;
        resumeTime = Number(bestSaved.time) || 0;
      }
    }

    fullPlayer.currentIndex = startIdx;
    renderFullEpisodeGrid();
    await playFullEpisodeByIndex(startIdx, { resumeTime });
  } catch (err) {
    if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
    const msg = typeof err === "string" ? err : err?.message || "拉取全集失败";
    if (titleEl) titleEl.textContent = "加载失败";
    setFullPlayerStatus(true, `拉取全集目录失败：${msg}`, true);
  }
}

export function closeFullPlayer() {
  if (!fullPlayer.open) return;
  reportCloudProgress(true);
  cancelActiveTransition();
  clearStandbyPreload({ unload: true });
  toggleQualityMenu(false);
  toggleDanmakuPopover(false);
  dmResetEpisode("", "");
  fullPlayer.dismissedSeriesId = fullPlayer.seriesId;
  fullPlayer.open = false;
  fullPlayer.requestSeq += 1;
  fullPlayer.reactionSeq += 1;
  fullPlayer.likeBusy = false;
  fullPlayer.favoriteBusy = false;
  document.documentElement.classList.remove("hg-fullplay-open");
  const overlay = document.getElementById("hg-full-player-overlay");
  if (overlay) overlay.classList.remove("open");
  const video = getActiveVideoEl();
  if (video) {
    try {
      const ep = fullPlayer.episodes[fullPlayer.currentIndex];
      if (fullPlayer.seriesId && ep && Number.isFinite(video.currentTime) && video.currentTime > 1) {
        saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, video.currentTime, {
          duration: video.duration,
        });
      }
      resetVideoElement(video);
    } catch (_) {}
  }
  resetVideoElement(getStandbyVideoEl());
  clearPlayerMediaSession();
  syncFullPlayerHeaderButtons();
  syncHistoryFab();
}

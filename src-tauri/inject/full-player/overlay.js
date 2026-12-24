import {
  AUTO_NEXT_KEY,
  IS_MAC,
  SPEEDS,
  desktopState,
  invoke,
  readSavedMuted,
  readSavedVolume,
  saveAudioPrefs,
  showToast,
} from "../core.js";
import { fullPlayer } from "../state.js";
import {
  DEFAULT_DANMAKU_SETTINGS,
  danmakuState,
  dmClearActiveNodes,
  dmResizeLayer,
  dmStartLoop,
  dmStopLoop,
  ensureCurrentEpisodeDanmaku,
  loadEpisodeDanmaku,
  syncDanmakuUi,
  toggleDanmakuEnabled,
  toggleDanmakuPopover,
  updateDanmakuSettings,
} from "../danmaku.js";
import { reportCloudProgress, saveSeriesProgress } from "../progress.js";
import { toggleHistoryModal } from "../history.js";
import { toggleHelpModal } from "../help-modal.js";
import { requestOpenMini } from "../mini-bridge.js";
import {
  syncPlayerPlaybackState,
  syncPlayerPositionState,
} from "../media-session.js";
import {
  clearStatusTimer,
  getActiveVideoEl,
  maybeTriggerStandbyPreload,
  scheduleStandbyPreload,
  videoDeck,
} from "./deck.js";
import {
  setFullPlayerSpeed,
  setFullPlayerStatus,
  syncFullPlayerHeaderButtons,
  toggleFullPlayerDrawer,
  toggleQualityMenu,
  toggleSeriesFavorite,
  toggleSeriesLike,
} from "./controls.js";
import { closeFullPlayer, playFullEpisodeByIndex } from "./playback.js";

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
      ensureCurrentEpisodeDanmaku();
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
      if (danmakuState.settings.enabled && !desktopState.mini_mode && !danmakuState.rafId && danmakuState.grouped.length) {
        dmStartLoop();
      }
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
      ensureCurrentEpisodeDanmaku();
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
      loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, true, { manual: true });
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


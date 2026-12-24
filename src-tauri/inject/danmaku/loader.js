import { desktopState, invoke, showToast } from "../core.js";
import { fullPlayer } from "../state.js";
import { toggleQualityMenu } from "../full-player.js";
import {
  danmakuState,
  dmGroupItems,
  dmIsBlocked,
  dmResolveReducedMotion,
  normalizeDanmakuSettings,
  saveDanmakuSettings,
} from "./model.js";
import { dmClearActiveNodes, dmStartLoop, dmStopLoop } from "./renderer.js";

const DM_RETRY_BASE_DELAYS_MS = [2000, 4000, 8000, 15000, 30000];
const DM_RETRY_MAX_ATTEMPTS = DM_RETRY_BASE_DELAYS_MS.length;
const DM_RETRY_JITTER_RATIO = 0.15;
const DM_NON_RETRYABLE_ERRORS = ["仅红果来源的剧集支持弹幕", "弹幕响应过大"];

function dmIsRetryableError(error) {
  if (!error || typeof error !== "string") return false;
  return !DM_NON_RETRYABLE_ERRORS.some((msg) => error.includes(msg));
}

function dmComputeRetryDelayMs(attemptIndex) {
  const base = DM_RETRY_BASE_DELAYS_MS[Math.min(attemptIndex, DM_RETRY_BASE_DELAYS_MS.length - 1)];
  const factor = 1 + (Math.random() * 2 - 1) * DM_RETRY_JITTER_RATIO;
  return Math.max(1000, Math.round(base * factor));
}

export function dmClearRetryTimer() {
  if (danmakuState.retryTimer) {
    clearTimeout(danmakuState.retryTimer);
    danmakuState.retryTimer = 0;
  }
  danmakuState.retryNextAt = 0;
}

function dmResetRetryState() {
  dmClearRetryTimer();
  danmakuState.retryAttempt = 0;
  danmakuState.retryPending = false;
  danmakuState.retryExhausted = false;
}

function dmScheduleRetry(sid, eid) {
  dmClearRetryTimer();
  if (!dmIsRetryableError(danmakuState.error)) {
    danmakuState.retryPending = false;
    danmakuState.retryExhausted = true;
    return false;
  }
  if (danmakuState.retryAttempt >= DM_RETRY_MAX_ATTEMPTS) {
    danmakuState.retryPending = false;
    danmakuState.retryExhausted = true;
    return false;
  }

  const delayMs = dmComputeRetryDelayMs(danmakuState.retryAttempt);
  danmakuState.retryAttempt += 1;
  danmakuState.retryPending = true;
  danmakuState.retryExhausted = false;
  danmakuState.retryNextAt = Date.now() + delayMs;
  const expectedSeq = danmakuState.fetchSeq;

  danmakuState.retryTimer = setTimeout(() => {
    danmakuState.retryTimer = 0;
    danmakuState.retryNextAt = 0;
    if (
      expectedSeq !== danmakuState.fetchSeq ||
      danmakuState.seriesId !== sid ||
      danmakuState.vid !== eid
    ) {
      return;
    }
    if (!fullPlayer.open || !danmakuState.settings.enabled) {
      danmakuState.retryPending = false;
      return;
    }
    const video = document.getElementById("hg-native-video");
    if (desktopState.mini_mode || document.hidden || video?.ended) {
      // Defer without burning a retry slot until playback/visibility resumes.
      danmakuState.retryAttempt = Math.max(0, danmakuState.retryAttempt - 1);
      danmakuState.retryPending = true;
      syncDanmakuUi();
      return;
    }
    danmakuState.retryPending = false;
    loadEpisodeDanmaku(sid, eid, true, { isAutoRetry: true });
  }, delayMs);

  return true;
}

export function dmResetEpisode(seriesId = "", vid = "") {
  dmStopLoop();
  dmClearActiveNodes();
  dmResetRetryState();
  danmakuState.fetchSeq += 1;
  danmakuState.seriesId = String(seriesId || "");
  danmakuState.vid = String(vid || "");
  danmakuState.rawItems = [];
  danmakuState.grouped = [];
  danmakuState.loaded = false;
  danmakuState.loading = false;
  danmakuState.error = "";
  danmakuState.notice = "";
  danmakuState.partial = false;
  danmakuState.truncated = false;
  syncDanmakuUi();
}

function dmStatusText() {
  if (!danmakuState.settings.enabled) return "弹幕已关闭（按 D 开启）";
  if (!danmakuState.seriesId || !danmakuState.vid) return "播放剧集后自动载入弹幕";
  if (danmakuState.loading) {
    return danmakuState.retryAttempt > 0
      ? `正在重试加载弹幕（第 ${danmakuState.retryAttempt}/${DM_RETRY_MAX_ATTEMPTS} 次）…`
      : "正在加载时间轴弹幕…";
  }
  if (danmakuState.error) {
    if (danmakuState.retryTimer || danmakuState.retryPending) {
      const prefix = danmakuState.rawItems.length
        ? `已载入 ${danmakuState.rawItems.length} 条（部分），`
        : `${danmakuState.error}，`;
      const sec = danmakuState.retryNextAt
        ? Math.max(1, Math.ceil((danmakuState.retryNextAt - Date.now()) / 1000))
        : 0;
      return sec > 0
        ? `${prefix}${sec} 秒后自动重试（${danmakuState.retryAttempt}/${DM_RETRY_MAX_ATTEMPTS}）`
        : `${prefix}将自动重试`;
    }
    if (danmakuState.rawItems.length) {
      return `已载入 ${danmakuState.rawItems.length} 条弹幕（${danmakuState.notice || danmakuState.error}）`;
    }
    return danmakuState.error;
  }
  if (!danmakuState.loaded) return "准备加载弹幕…";
  const count = danmakuState.rawItems.length;
  if (!count) return danmakuState.notice || "本集暂无弹幕";
  return `已载入 ${count} 条弹幕${danmakuState.notice ? `（${danmakuState.notice}）` : ""}`;
}

export function syncDanmakuLayerStyle() {
  const layer = document.getElementById("hg-fp-danmaku");
  if (!layer) return;
  const s = danmakuState.settings;
  const reduced = dmResolveReducedMotion(s);
  layer.style.opacity = String(s.opacity / 100);
  layer.style.fontSize = `${s.fontSize}px`;
  layer.style.display = s.enabled ? "" : "none";
  layer.classList.toggle("is-static", reduced);
}

export function syncDanmakuUi() {
  syncDanmakuLayerStyle();
  const toggleBtn = document.getElementById("hg-fp-dm-toggle");
  if (toggleBtn) {
    toggleBtn.classList.toggle("is-on", !!danmakuState.settings.enabled);
    toggleBtn.textContent = danmakuState.settings.enabled ? "弹幕 开" : "弹幕 关";
  }
  const statusRow = document.getElementById("hg-fp-dm-status-row");
  const statusText = document.getElementById("hg-fp-dm-status");
  const retryBtn = document.getElementById("hg-fp-dm-retry");
  if (statusText) statusText.textContent = dmStatusText();
  if (statusRow) statusRow.classList.toggle("is-error", !!danmakuState.error);
  if (retryBtn) {
    const canRetry = !!danmakuState.seriesId && !!danmakuState.vid && !danmakuState.loading;
    retryBtn.style.display = canRetry ? "inline-flex" : "none";
    retryBtn.textContent = danmakuState.error ? "重试" : "刷新";
  }
  const s = danmakuState.settings;
  const setVal = (id, val) => {
    const el = document.getElementById(id);
    if (el && el.value !== String(val)) el.value = String(val);
  };
  const setOut = (id, text) => {
    const el = document.getElementById(id);
    if (el) el.textContent = text;
  };
  setVal("hg-dm-opacity", s.opacity);
  setOut("hg-dm-opacity-val", `${s.opacity}%`);
  setVal("hg-dm-fontsize", s.fontSize);
  setOut("hg-dm-fontsize-val", `${s.fontSize}px`);
  setVal("hg-dm-speed", s.speed);
  setOut("hg-dm-speed-val", `${s.speed}×`);
  setVal("hg-dm-area", s.area);
  setVal("hg-dm-density", s.density);
  setVal("hg-dm-motion", s.motionMode);
  const sens = document.getElementById("hg-dm-sensitive");
  if (sens) sens.checked = !!s.sensitiveFilter;
  const blocked = document.getElementById("hg-dm-blocked");
  if (blocked && document.activeElement !== blocked && blocked.value !== s.blockedWords) {
    blocked.value = s.blockedWords;
  }
}

export function toggleDanmakuPopover(force) {
  const pop = document.getElementById("hg-fp-dm-popover");
  if (!pop) return;
  danmakuState.popoverOpen = typeof force === "boolean" ? force : !danmakuState.popoverOpen;
  if (danmakuState.popoverOpen) {
    toggleQualityMenu(false);
    syncDanmakuUi();
  }
  pop.classList.toggle("open", danmakuState.popoverOpen);
}

export function ensureCurrentEpisodeDanmaku({ forceRetry = false } = {}) {
  if (!fullPlayer.open || desktopState.mini_mode || !danmakuState.settings.enabled) return;
  const ep = fullPlayer.episodes[fullPlayer.currentIndex];
  if (!ep || !fullPlayer.seriesId || !ep.vid) return;
  const sid = String(fullPlayer.seriesId);
  const eid = String(ep.vid);

  if (danmakuState.seriesId !== sid || danmakuState.vid !== eid) {
    loadEpisodeDanmaku(sid, eid, false);
    return;
  }
  if (danmakuState.loading) return;
  if (!danmakuState.loaded && !danmakuState.error) {
    loadEpisodeDanmaku(sid, eid, false);
    return;
  }
  if (danmakuState.error) {
    if (forceRetry) {
      loadEpisodeDanmaku(sid, eid, true);
      return;
    }
    const video = document.getElementById("hg-native-video");
    if (danmakuState.retryPending && !danmakuState.retryTimer && !document.hidden && !video?.ended) {
      danmakuState.retryPending = false;
      danmakuState.retryAttempt = Math.min(DM_RETRY_MAX_ATTEMPTS, danmakuState.retryAttempt + 1);
      loadEpisodeDanmaku(sid, eid, true, { isAutoRetry: true });
      return;
    }
    if (!danmakuState.retryTimer && !danmakuState.retryExhausted && dmIsRetryableError(danmakuState.error)) {
      dmScheduleRetry(sid, eid);
      syncDanmakuUi();
      return;
    }
  }
  dmStartLoop();
}

export function updateDanmakuSettings(patch, { relayout = false, filterActive = false } = {}) {
  const prev = danmakuState.settings;
  const next = normalizeDanmakuSettings({ ...prev, ...patch });
  danmakuState.settings = next;
  saveDanmakuSettings(next);

  if (!next.enabled) {
    dmClearRetryTimer();
    danmakuState.retryPending = false;
    dmStopLoop();
    dmClearActiveNodes();
  } else if (relayout) {
    dmClearActiveNodes();
  } else if (filterActive) {
    const kept = [];
    for (const item of danmakuState.anim.items) {
      if (dmIsBlocked(item.content, next)) {
        const node = danmakuState.nodes.get(item.id);
        if (node) {
          try {
            node.remove();
          } catch (_) {}
          danmakuState.nodes.delete(item.id);
        }
      } else {
        kept.push(item);
      }
    }
    danmakuState.anim.items = kept;
  }

  syncDanmakuUi();

  if (next.enabled) {
    ensureCurrentEpisodeDanmaku({ forceRetry: !prev.enabled });
  }
}

export function toggleDanmakuEnabled(silent = false) {
  const nextEnabled = !danmakuState.settings.enabled;
  updateDanmakuSettings({ enabled: nextEnabled });
  if (!silent) {
    showToast(nextEnabled ? "💬 已开启弹幕" : "已关闭弹幕");
  }
}

export async function loadEpisodeDanmaku(
  seriesId,
  vid,
  fresh = false,
  { isAutoRetry = false, manual = false } = {}
) {
  const sid = String(seriesId || "").trim();
  const eid = String(vid || "").trim();
  if (!sid || !eid) return;

  dmClearRetryTimer();
  danmakuState.retryPending = false;
  if (!isAutoRetry) {
    danmakuState.retryAttempt = 0;
    danmakuState.retryExhausted = false;
  }

  const seq = ++danmakuState.fetchSeq;
  const episodeChanged = danmakuState.seriesId !== sid || danmakuState.vid !== eid;
  if (episodeChanged) {
    dmStopLoop();
    dmClearActiveNodes();
    danmakuState.rawItems = [];
    danmakuState.grouped = [];
    danmakuState.loaded = false;
    danmakuState.error = "";
    danmakuState.notice = "";
    danmakuState.partial = false;
    danmakuState.truncated = false;
  }
  danmakuState.seriesId = sid;
  danmakuState.vid = eid;
  danmakuState.loading = true;
  if (fresh && !isAutoRetry && !episodeChanged) {
    danmakuState.error = "";
    danmakuState.notice = "";
    danmakuState.loaded = false;
    dmClearActiveNodes();
  }
  syncDanmakuUi();

  try {
    const data = await invoke("fetch_episode_danmaku", {
      seriesId: sid,
      vid: eid,
      fresh: !!fresh || isAutoRetry,
    });
    if (seq !== danmakuState.fetchSeq || !fullPlayer.open) return;

    if (!data || typeof data !== "object") {
      danmakuState.loaded = danmakuState.rawItems.length > 0;
      danmakuState.error = "弹幕接口不可用，可稍后重试";
      const scheduled = danmakuState.settings.enabled && dmScheduleRetry(sid, eid);
      if ((manual || !scheduled) && !danmakuState.rawItems.length && danmakuState.settings.enabled) {
        showToast(`💬 ${danmakuState.error}`);
      }
      return;
    }

    const incoming = Array.isArray(data.items) ? data.items : [];
    const seen = new Set();
    const cleaned = [];
    for (const item of incoming) {
      if (!item || typeof item.text !== "string" || !Number.isFinite(item.time)) continue;
      const key = `${item.time.toFixed(3)}|${item.text}`;
      if (seen.has(key)) continue;
      seen.add(key);
      cleaned.push({
        time: item.time,
        text: item.text,
        color: typeof item.color === "string" && item.color ? item.color : "#FFFFFF",
        mode: typeof item.mode === "string" ? item.mode : "scroll",
      });
    }
    cleaned.sort((a, b) => a.time - b.time);

    if (data.success !== false) {
      danmakuState.rawItems = cleaned;
      danmakuState.grouped = dmGroupItems(cleaned);
      danmakuState.loaded = true;
      danmakuState.truncated = data.truncated === true;
      danmakuState.partial = false;
      danmakuState.error = "";
      danmakuState.notice =
        (typeof data.notice === "string" ? data.notice : "") ||
        (danmakuState.truncated ? "已达到本次读取限制，仅展示部分弹幕" : "");
      dmResetRetryState();
      danmakuState.anim.lastTime = undefined;
      danmakuState.anim.replayQueue = [];
      if (danmakuState.settings.enabled && !desktopState.mini_mode) {
        dmStartLoop();
      }
      return;
    }

    // Failure or partial failure: preserve/upgrade any partial items we received.
    if (cleaned.length > 0 && cleaned.length >= danmakuState.rawItems.length) {
      danmakuState.rawItems = cleaned;
      danmakuState.grouped = dmGroupItems(cleaned);
      danmakuState.anim.lastTime = undefined;
      danmakuState.anim.replayQueue = [];
    }
    danmakuState.loaded = danmakuState.rawItems.length > 0;
    danmakuState.truncated = data.truncated === true;
    danmakuState.partial = danmakuState.rawItems.length > 0;
    danmakuState.error =
      typeof data.error === "string" && data.error ? data.error : "弹幕加载失败";
    danmakuState.notice =
      (typeof data.notice === "string" ? data.notice : "") ||
      (danmakuState.partial ? "仅取得部分弹幕，可重试加载" : "");

    if (danmakuState.rawItems.length > 0 && danmakuState.settings.enabled && !desktopState.mini_mode) {
      dmStartLoop();
    }

    const scheduled = danmakuState.settings.enabled && dmScheduleRetry(sid, eid);
    if ((manual || !scheduled) && !danmakuState.rawItems.length && danmakuState.settings.enabled) {
      showToast(`💬 ${danmakuState.error}`);
    }
  } catch (err) {
    if (seq !== danmakuState.fetchSeq || !fullPlayer.open) return;
    danmakuState.loaded = danmakuState.rawItems.length > 0;
    danmakuState.error = `弹幕加载失败（${err?.message || err || "IPC 异常"}）`;
    const scheduled = danmakuState.settings.enabled && dmScheduleRetry(sid, eid);
    if ((manual || !scheduled) && !danmakuState.rawItems.length && danmakuState.settings.enabled) {
      showToast(`💬 ${danmakuState.error}`);
    }
  } finally {
    if (seq === danmakuState.fetchSeq) {
      danmakuState.loading = false;
      syncDanmakuUi();
    }
  }
}

export function initDanmakuVisibilityListener() {
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) dmStopLoop();
    else ensureCurrentEpisodeDanmaku();
  });
}

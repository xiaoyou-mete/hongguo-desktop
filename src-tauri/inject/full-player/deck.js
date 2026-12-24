import { desktopState, invoke } from "../core.js";
import { fullPlayer } from "../state.js";
import { danmakuState } from "../danmaku.js";
import {
  setFullPlayerStatus,
  syncFullPlayerHeaderButtons,
} from "./controls.js";

// ---- 双 <video> 无缝连播切换引擎 ----
export const videoDeck = {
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

export function getActiveVideoEl() {
  return videoDeck.active || document.getElementById("hg-native-video");
}

export function getStandbyVideoEl() {
  return videoDeck.standby || document.getElementById("hg-native-video-standby");
}

export function clearStatusTimer() {
  if (videoDeck.statusTimer) {
    clearTimeout(videoDeck.statusTimer);
    videoDeck.statusTimer = 0;
  }
}

export function clearPreloadTimer() {
  if (videoDeck.preloadTimer) {
    clearTimeout(videoDeck.preloadTimer);
    videoDeck.preloadTimer = 0;
  }
}

export function scheduleStatusOverlay(message, delayMs = 260) {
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

export function resetVideoElement(el) {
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

export function cancelActiveTransition() {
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

export function swapDeckVideos(desiredMuted, desiredVolume, playbackRate, { recycleOld = true } = {}) {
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

export function applyResolvedStreamMeta(res) {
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

export function isStandbyReadyOrLoadingFor(seriesId, vid, quality) {
  const sm = videoDeck.standbyMeta;
  return (
    sm.seriesId === String(seriesId) &&
    sm.vid === String(vid) &&
    sm.preferredQuality === String(quality) &&
    !sm.error &&
    (sm.loading || !!sm.streamInfo)
  );
}

export async function preloadNextEpisodeInStandby() {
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

export function maybeTriggerStandbyPreload(activeEl) {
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


import {
  desktopState,
  invoke,
  readSavedMuted,
  readSavedVolume,
  showToast,
} from "../core.js";
import { fullPlayer } from "../state.js";
import { getCurrentEpisodeNumber } from "../page-utils.js";
import { detectCurrentSeriesId } from "../series-detect.js";
import { readProgressMap, reportCloudProgress, saveSeriesProgress } from "../progress.js";
import {
  danmakuState,
  dmClearActiveNodes,
  dmResetEpisode,
  dmStopLoop,
  loadEpisodeDanmaku,
  toggleDanmakuPopover,
} from "../danmaku.js";
import { syncHistoryFab } from "../page-chrome.js";
import { clearPlayerMediaSession } from "../media-session.js";
import {
  applyResolvedStreamMeta,
  cancelActiveTransition,
  clearPreloadTimer,
  clearStandbyPreload,
  clearStatusTimer,
  getActiveVideoEl,
  getStandbyVideoEl,
  resetVideoElement,
  scheduleStandbyPreload,
  scheduleStatusOverlay,
  swapDeckVideos,
  videoDeck,
} from "./deck.js";
import { ensureFullPlayerOverlay } from "./overlay.js";
import {
  highlightActiveEpisodeButton,
  loadSeriesReactionStatus,
  renderFullEpisodeGrid,
  setFullPlayerStatus,
  syncFullPlayerHeaderButtons,
  syncFullPlayerMediaSession,
  toggleFullPlayerDrawer,
  toggleQualityMenu,
} from "./controls.js";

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
      loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, !!forceReload);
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

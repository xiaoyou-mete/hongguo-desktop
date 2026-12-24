import {
  AUTO_NEXT_KEY,
  FULLPLAY_QUALITY_KEY,
  VALID_FULLPLAY_QUALITIES,
  invoke,
  readSavedMuted,
  readSavedVolume,
  saveAudioPrefs,
  showToast,
} from "./core.js";
import { fullPlayer } from "./state.js";
import { dmStopLoop, ensureCurrentEpisodeDanmaku } from "./danmaku.js";
import { readProgressMap, saveSeriesProgress } from "./progress.js";
import { detectCurrentSeriesId } from "./series-detect.js";
import {
  clearStandbyPreload,
  openFullPlayer,
  playFullEpisodeByIndex,
  scheduleStandbyPreload,
  setFullPlayerStatus,
  syncFullPlayerHeaderButtons,
  syncFullPlayerMediaSession,
} from "./full-player.js";
import { clearPlayerMediaSession } from "./media-session.js";

// ---- 独立小窗播放器联动 ----
export function syncLocalProgress(update) {
  if (!update || !update.series_id || !update.vid) return;
  saveSeriesProgress(
    String(update.series_id),
    String(update.vid),
    Number(update.vid_index) || 1,
    Number(update.current_time) || 0
  );
  if (update.preferred_quality && VALID_FULLPLAY_QUALITIES.has(String(update.preferred_quality).toLowerCase())) {
    fullPlayer.preferredQuality = String(update.preferred_quality).toLowerCase();
    localStorage.setItem(FULLPLAY_QUALITY_KEY, fullPlayer.preferredQuality);
  }
  if (typeof update.playback_rate === "number" && Number.isFinite(update.playback_rate)) {
    fullPlayer.playbackRate = update.playback_rate;
  }
  if (typeof update.auto_next === "boolean") {
    fullPlayer.autoNext = update.auto_next;
    localStorage.setItem(AUTO_NEXT_KEY, fullPlayer.autoNext ? "1" : "0");
  }
  if (typeof update.muted === "boolean") {
    const vol =
      typeof update.volume === "number" && Number.isFinite(update.volume) ? update.volume : readSavedVolume();
    saveAudioPrefs(update.muted, vol);
    const mainVideo = document.getElementById("hg-native-video");
    if (mainVideo) {
      mainVideo.muted = update.muted;
      if (vol > 0 && vol <= 1) mainVideo.volume = vol;
    }
  }
  // Keep main player's episode indicator in sync while mini window is playing
  if (fullPlayer.open && fullPlayer.seriesId === String(update.series_id) && fullPlayer.episodes.length) {
    const idx = fullPlayer.episodes.findIndex(
      (e) => String(e.vid) === String(update.vid) || Number(e.vid_index) === Number(update.vid_index)
    );
    if (idx >= 0) {
      const ep = fullPlayer.episodes[idx];
      const epTag = document.getElementById("hg-fp-ep-tag");
      if (epTag) epTag.textContent = `第 ${ep.vid_index} / ${fullPlayer.episodes.length} 集`;
      const phSub = document.getElementById("hg-fp-mini-ph-sub");
      if (phSub) {
        const sec = Math.max(0, Math.floor(Number(update.current_time) || 0));
        const mm = Math.floor(sec / 60);
        const ss = String(sec % 60).padStart(2, "0");
        phSub.textContent = `第 ${ep.vid_index} 集 · ${mm}:${ss}`;
      }
    }
  }
  syncFullPlayerHeaderButtons();
}

export function pauseForMini() {
  dmStopLoop();
  clearStandbyPreload({ unload: true });
  clearPlayerMediaSession();
  document.querySelectorAll("video").forEach((v) => {
    try {
      v.pause();
    } catch (_) {}
  });
}

export function requestOpenMini() {
  const video = document.getElementById("hg-native-video");
  let session = null;

  if (fullPlayer.open && fullPlayer.seriesId && fullPlayer.episodes.length) {
    const ep = fullPlayer.episodes[fullPlayer.currentIndex];
    const curTime = video && Number.isFinite(video.currentTime) ? video.currentTime : 0;
    if (ep) {
      saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, curTime);
    }
    session = {
      series_id: String(fullPlayer.seriesId),
      series_title: fullPlayer.seriesTitle || "红果短剧",
      series_cover: fullPlayer.seriesCover || "",
      episodes: fullPlayer.episodes,
      current_index: fullPlayer.currentIndex,
      current_time: curTime,
      preferred_quality: fullPlayer.preferredQuality || "auto",
      playback_rate: fullPlayer.playbackRate || 1,
      auto_next: !!fullPlayer.autoNext,
      muted: video ? !!video.muted : readSavedMuted(),
      volume: video && Number.isFinite(video.volume) ? video.volume : readSavedVolume(),
    };
    pauseForMini();
  } else {
    const sid = detectCurrentSeriesId();
    if (!sid) {
      showToast("请先点进一部短剧或打开播放器再开小窗");
      return;
    }
    const saved = readProgressMap()[sid];
    session = {
      series_id: String(sid),
      series_title: (saved && typeof saved.series_title === "string" ? saved.series_title : "") || "",
      series_cover: (saved && typeof saved.cover === "string" ? saved.cover : "") || "",
      episodes: [],
      current_index: saved ? Math.max(0, (Number(saved.vid_index) || 1) - 1) : 0,
      current_time: saved ? Number(saved.time) || 0 : 0,
      preferred_quality: fullPlayer.preferredQuality || "auto",
      playback_rate: fullPlayer.playbackRate || 1,
      auto_next: !!fullPlayer.autoNext,
      muted: readSavedMuted(),
      volume: readSavedVolume(),
    };
  }

  invoke("open_mini_player", { session })
    .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
    .catch((err) => {
      showToast(`打开小窗失败：${err?.message || err}`);
    });
}

export async function resumeFromMini(update, openIfClosed = false) {
  if (!update || !update.series_id) return;
  const prevQuality = fullPlayer.preferredQuality;
  syncLocalProgress(update);
  const sid = String(update.series_id);
  const targetVid = String(update.vid || "");
  const targetIdx = Math.max(0, (Number(update.vid_index) || 1) - 1);
  const resumeTime = Number(update.current_time) || 0;

  if (!fullPlayer.open) {
    if (openIfClosed) {
      await openFullPlayer(sid);
    }
    return;
  }

  if (fullPlayer.seriesId !== sid || !fullPlayer.episodes.length) {
    await openFullPlayer(sid);
    return;
  }

  const found = targetVid
    ? fullPlayer.episodes.findIndex(
        (e) => String(e.vid) === targetVid || Number(e.vid_index) === Number(update.vid_index)
      )
    : -1;
  const nextIdx = found >= 0 ? found : targetIdx;
  const video = document.getElementById("hg-native-video");
  const qualityChanged = prevQuality !== fullPlayer.preferredQuality;

  // Fast path: same episode & quality already loaded in main video -> instant seek + play
  if (
    nextIdx === fullPlayer.currentIndex &&
    !qualityChanged &&
    video &&
    video.getAttribute("src") &&
    video.readyState >= 1
  ) {
    video.playbackRate = fullPlayer.playbackRate;
    if (Number.isFinite(video.duration) && resumeTime > 0 && resumeTime < video.duration - 0.5) {
      video.currentTime = resumeTime;
    }
    setFullPlayerStatus(false);
    syncFullPlayerMediaSession();
    ensureCurrentEpisodeDanmaku();
    video.play().catch(() => {});
    scheduleStandbyPreload(600);
    return;
  }

  await playFullEpisodeByIndex(nextIdx, {
    resumeTime,
    autoPlay: true,
  });
}

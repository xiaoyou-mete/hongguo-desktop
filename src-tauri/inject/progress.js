import { PROGRESS_KEY, invoke } from "./core.js";
import { fullPlayer, historyDrawer } from "./state.js";
import { renderHistoryList } from "./history.js";

export function reportCloudProgress(force = false) {
  if (!fullPlayer.open || !fullPlayer.seriesId || !fullPlayer.episodes.length) return;
  const ep = fullPlayer.episodes[fullPlayer.currentIndex];
  const video = document.getElementById("hg-native-video");
  if (!ep || !video) return;
  const cur = Number(video.currentTime);
  const dur = Number(video.duration);
  if (!Number.isFinite(cur) || !Number.isFinite(dur) || dur <= 0) return;
  if (cur < (force ? 0.5 : 1.0)) return;

  const now = Date.now();
  if (!force && now - fullPlayer.lastCloudSyncAt < 15000) return;
  const key = `${fullPlayer.seriesId}:${ep.vid}:${Math.floor(cur)}`;
  if (key === fullPlayer.lastCloudSyncKey && now - fullPlayer.lastCloudSyncAt < 60000) return;

  fullPlayer.lastCloudSyncAt = now;
  fullPlayer.lastCloudSyncKey = key;
  const episodeCount = Math.max(Number(fullPlayer.seriesTotal) || 0, fullPlayer.episodes.length);
  invoke("sync_cloud_progress", {
    seriesId: String(fullPlayer.seriesId),
    vid: String(ep.vid),
    vidIndex: Number(ep.vid_index) || 1,
    currentSec: cur,
    durationSec: dur,
    episodeCount,
  }).catch((err) => {
    console.warn("[HG] sync_cloud_progress failed:", err);
  });
}

export function readProgressMap() {
  try {
    const raw = JSON.parse(localStorage.getItem(PROGRESS_KEY) || "{}");
    return raw && typeof raw === "object" ? raw : {};
  } catch (_) {
    return {};
  }
}

export function saveSeriesProgress(seriesId, vid, vidIndex, time, meta = null) {
  if (!seriesId || !vid) return;
  const sid = String(seriesId);
  try {
    const map = readProgressMap();
    const prev = map[sid] && typeof map[sid] === "object" ? map[sid] : {};
    const nextTitle =
      (meta && typeof meta.series_title === "string" && meta.series_title.trim()) ||
      (fullPlayer.seriesId === sid && fullPlayer.seriesTitle) ||
      prev.series_title ||
      "";
    const nextCover =
      (meta && typeof meta.cover === "string" && meta.cover.trim()) ||
      (fullPlayer.seriesId === sid && fullPlayer.seriesCover) ||
      prev.cover ||
      "";
    const nextTotal =
      Math.max(
        Number(meta?.total) || 0,
        fullPlayer.seriesId === sid ? Number(fullPlayer.seriesTotal) || fullPlayer.episodes.length || 0 : 0,
        Number(prev.total) || 0
      ) || 0;
    const nextDuration =
      (Number.isFinite(Number(meta?.duration)) && Number(meta.duration) > 0
        ? Math.floor(Number(meta.duration))
        : 0) ||
      (Number(prev.vid) === Number(vid) && Number(prev.duration) > 0 ? Number(prev.duration) : 0);

    map[sid] = {
      vid: String(vid),
      vid_index: Number(vidIndex) || 1,
      time: Math.max(0, Math.floor(Number(time) || 0)),
      duration: nextDuration,
      series_title: nextTitle,
      cover: nextCover,
      total: nextTotal,
      updatedAt: Date.now(),
    };
    const keys = Object.keys(map);
    if (keys.length > 100) {
      keys
        .sort((a, b) => (map[a]?.updatedAt || 0) - (map[b]?.updatedAt || 0))
        .slice(0, keys.length - 100)
        .forEach((k) => delete map[k]);
    }
    localStorage.setItem(PROGRESS_KEY, JSON.stringify(map));
    if (historyDrawer.open) renderHistoryList();
  } catch (_) {}
}

export function removeLocalSeriesProgress(seriesId) {
  const sid = String(seriesId || "").trim();
  if (!sid) return false;
  try {
    const map = readProgressMap();
    if (!Object.prototype.hasOwnProperty.call(map, sid)) return false;
    delete map[sid];
    localStorage.setItem(PROGRESS_KEY, JSON.stringify(map));
    return true;
  } catch (_) {
    return false;
  }
}

export function clearLocalSeriesProgress() {
  try {
    localStorage.removeItem(PROGRESS_KEY);
    return true;
  } catch (_) {
    return false;
  }
}

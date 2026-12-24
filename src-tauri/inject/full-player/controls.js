import {
  FULLPLAY_QUALITY_KEY,
  VALID_FULLPLAY_QUALITIES,
  desktopState,
  invoke,
  showToast,
} from "../core.js";
import { fullPlayer } from "../state.js";
import {
  bindPlayerMediaActions,
  syncPlayerPositionState,
  updatePlayerMediaSession,
} from "../media-session.js";
import {
  clearStandbyPreload,
  getActiveVideoEl,
} from "./deck.js";
import { playFullEpisodeByIndex } from "./playback.js";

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


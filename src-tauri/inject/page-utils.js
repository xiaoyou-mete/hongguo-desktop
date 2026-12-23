import { SPEEDS, showToast } from "./core.js";

export function getActiveVideo() {
  const videos = Array.from(document.querySelectorAll("video"));
  if (videos.length === 0) return null;
  const playing = videos.find((v) => !v.paused && !v.ended && v.readyState > 1);
  return playing || videos[0];
}

export function pauseVideo() {
  document.querySelectorAll("video").forEach((v) => {
    try {
      if (!v.paused) v.pause();
    } catch (_) {}
  });
}

export function bossPause() {
  document.querySelectorAll("video").forEach((v) => {
    try {
      v.pause();
      v.muted = true;
    } catch (_) {}
  });
}

export function toggleMute() {
  const muteBtn = document.querySelector("xg-icon.xgplayer-volume");
  if (muteBtn) {
    muteBtn.click();
    const isMuted = muteBtn.getAttribute("data-state") === "mute";
    showToast(isMuted ? "🔇 已静音" : "🔊 已取消静音");
    return;
  }
  const video = getActiveVideo();
  if (video) {
    video.muted = !video.muted;
    showToast(video.muted ? "🔇 已静音" : "🔊 已取消静音");
  }
}

export function isElementVisible(el) {
  if (!el || !el.getBoundingClientRect) return false;
  if (el.closest && el.closest("[hidden]")) return false;
  const r = el.getBoundingClientRect();
  if (r.width <= 0 || r.height <= 0) return false;
  try {
    const style = window.getComputedStyle ? window.getComputedStyle(el) : null;
    if (style && (style.display === "none" || style.visibility === "hidden" || style.opacity === "0")) {
      return false;
    }
  } catch (_) {}
  return true;
}

export function isElementInViewport(el) {
  if (!isElementVisible(el)) return false;
  const r = el.getBoundingClientRect();
  return r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
}

export function getCurrentEpisodeNumber() {
  const btns = Array.from(document.querySelectorAll('button[class*="pc-episode-active-"]'));
  const activeBtn = btns.find((b) => isElementInViewport(b)) || btns.find((b) => isElementVisible(b));
  if (activeBtn) {
    const label = activeBtn.getAttribute("aria-label") || activeBtn.textContent || "";
    const m = label.match(/(\d+)/);
    if (m) return parseInt(m[1], 10);
  }
  return null;
}

export function switchEpisode(delta) {
  if (delta > 0) {
    const nextBtn = document.querySelector("xg-icon.xgplayer-pc-next");
    if (nextBtn) {
      nextBtn.click();
      showToast("⏭ 下一集");
      return;
    }
  }

  const cur = getCurrentEpisodeNumber();
  if (cur !== null) {
    const target = cur + delta;
    if (target >= 1) {
      const targetBtn = document.querySelector(`button[aria-label="第${target}集"]`);
      if (targetBtn) {
        targetBtn.click();
        showToast(delta > 0 ? `⏭ 第 ${target} 集` : `⏮ 第 ${target} 集`);
        return;
      }
    }
  }

  // Fallback: trigger vertical swiper wheel navigation on player page
  const swiper = document.querySelector(".swiper-vertical");
  if (swiper) {
    swiper.dispatchEvent(
      new WheelEvent("wheel", {
        deltaY: delta > 0 ? 180 : -180,
        bubbles: true,
        cancelable: true,
      })
    );
    showToast(delta > 0 ? "⏭ 下一集" : "⏮ 上一集");
  }
}

export function stepPlaybackRate(delta) {
  const video = getActiveVideo();
  if (!video) return;
  const cur = video.playbackRate || 1;
  let idx = SPEEDS.reduce((best, rate, i) => {
    return Math.abs(rate - cur) < Math.abs(SPEEDS[best] - cur) ? i : best;
  }, 1);
  idx = Math.max(0, Math.min(SPEEDS.length - 1, idx + delta));
  const nextRate = SPEEDS[idx];
  video.playbackRate = nextRate;

  // Sync xgplayer speed menu radio if available in DOM
  const radio = document.querySelector(`button[role="menuitemradio"][data-value="${nextRate}x"]`);
  if (radio) {
    try {
      radio.click();
    } catch (_) {}
  }
  showToast(`⚡ 倍速 ${nextRate}x`);
}

export function toggleEpisodePanel() {
  const closeBtn = document.querySelector('button[aria-label="关闭侧栏"]');
  if (closeBtn && closeBtn.offsetParent !== null) {
    closeBtn.click();
    return;
  }
  const openBtn = document.querySelector('button[class*="pc-collection-"]');
  if (openBtn) {
    openBtn.click();
  }
}

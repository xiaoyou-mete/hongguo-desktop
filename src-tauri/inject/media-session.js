import APP_ARTWORK_DATA_URL from "../../src/app-artwork.png";

const COVER_CACHE = new Map();
const HANDLER_NAMES = [
  "play",
  "pause",
  "previoustrack",
  "nexttrack",
  "seekbackward",
  "seekforward",
  "seekto",
];

let mediaSessionSeq = 0;

function normalizeCoverUrl(url) {
  if (typeof url !== "string") return "";
  const trimmed = url.trim();
  return /^https?:\/\//i.test(trimmed) ? trimmed : "";
}

function buildFallbackArtwork() {
  return [{ src: APP_ARTWORK_DATA_URL, sizes: "256x256", type: "image/png" }];
}

function applyMetadata(title, artist, album, artwork) {
  if (typeof navigator === "undefined" || !("mediaSession" in navigator) || typeof MediaMetadata !== "function") {
    return;
  }
  try {
    navigator.mediaSession.metadata = new MediaMetadata({
      title: title || "红果短剧",
      artist: artist || "红果短剧",
      album: album || "红果短剧",
      artwork,
    });
  } catch (_) {}
}

export function updatePlayerMediaSession({ title, artist, album = "红果短剧", coverUrl = "" }) {
  if (typeof navigator === "undefined" || !("mediaSession" in navigator) || typeof MediaMetadata !== "function") {
    return;
  }
  const safeTitle = (typeof title === "string" && title.trim()) || "红果短剧";
  const safeArtist = (typeof artist === "string" && artist.trim()) || "红果短剧";
  const cleanCover = normalizeCoverUrl(coverUrl);
  const seq = ++mediaSessionSeq;

  if (!cleanCover) {
    applyMetadata(safeTitle, safeArtist, album, buildFallbackArtwork());
    return;
  }

  const cached = COVER_CACHE.get(cleanCover);
  if (cached) {
    const artwork = cached.ok
      ? [{ src: cached.src, sizes: cached.sizes }]
      : buildFallbackArtwork();
    applyMetadata(safeTitle, safeArtist, album, artwork);
    return;
  }

  // Immediately show app logo so macOS Now Playing never flashes an empty gray box
  applyMetadata(safeTitle, safeArtist, album, buildFallbackArtwork());

  const img = new Image();
  img.onload = () => {
    const w = img.naturalWidth || 0;
    const h = img.naturalHeight || 0;
    if (w > 0 && h > 0) {
      const sizes = `${w}x${h}`;
      COVER_CACHE.set(cleanCover, { ok: true, src: cleanCover, sizes });
      if (seq === mediaSessionSeq) {
        applyMetadata(safeTitle, safeArtist, album, [{ src: cleanCover, sizes }]);
      }
    } else {
      COVER_CACHE.set(cleanCover, { ok: false });
    }
  };
  img.onerror = () => {
    COVER_CACHE.set(cleanCover, { ok: false });
  };
  img.src = cleanCover;
}

export function syncPlayerPlaybackState(video) {
  if (typeof navigator === "undefined" || !("mediaSession" in navigator)) return;
  try {
    navigator.mediaSession.playbackState = !video || video.paused ? "paused" : "playing";
  } catch (_) {}
  syncPlayerPositionState(video);
}

export function syncPlayerPositionState(video) {
  if (typeof navigator === "undefined" || !("mediaSession" in navigator)) return;
  if (typeof navigator.mediaSession.setPositionState !== "function") return;
  if (!video || !Number.isFinite(video.duration) || video.duration <= 0) return;
  const duration = video.duration;
  const position = Math.max(0, Math.min(duration, Number.isFinite(video.currentTime) ? video.currentTime : 0));
  const playbackRate =
    Number.isFinite(video.playbackRate) && video.playbackRate > 0 ? video.playbackRate : 1;
  try {
    navigator.mediaSession.setPositionState({ duration, playbackRate, position });
  } catch (_) {}
}

export function bindPlayerMediaActions(handlers) {
  if (typeof navigator === "undefined" || !("mediaSession" in navigator)) return;
  for (const name of HANDLER_NAMES) {
    try {
      navigator.mediaSession.setActionHandler(name, handlers && handlers[name] ? handlers[name] : null);
    } catch (_) {}
  }
}

export function clearPlayerMediaSession() {
  mediaSessionSeq += 1;
  if (typeof navigator === "undefined" || !("mediaSession" in navigator)) return;
  try {
    navigator.mediaSession.playbackState = "none";
  } catch (_) {}
  try {
    navigator.mediaSession.metadata = null;
  } catch (_) {}
  bindPlayerMediaActions(null);
}

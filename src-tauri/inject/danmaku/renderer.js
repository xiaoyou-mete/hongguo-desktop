import { desktopState } from "../core.js";
import { fullPlayer } from "../state.js";
import {
  DANMAKU_EMOJI_CDN,
  danmakuState,
  dmBuildLine,
  dmIsBlocked,
  dmIsSeek,
  dmLayout,
  dmLowerBoundTime,
  dmResolveReducedMotion,
} from "./model.js";

const DM_EMIT_INTERVAL = Object.freeze({ sparse: 0.4, normal: 0.15, dense: 0.05 });
const DM_LANE_HEAD_GAP = 24;
const DM_MAX_EMIT_PER_FRAME = 4;
const DM_STALE_SECONDS = 5;
const DM_STATIC_READ_SECONDS = 6;
const dmLoadedEmojiIds = new Set();

function dmCreateNode(item) {
  const el = document.createElement("span");
  el.className = "hg-fp-dm-item";
  if (item.color && item.color !== "#FFFFFF") {
    el.style.color = item.color;
  }
  el.style.transform = `translate3d(${item.x}px, ${item.y}px, 0)`;
  const images = item.images;
  if (!images || !images.length) {
    el.textContent = item.text;
    return el;
  }
  let start = 0;
  for (const { offset, id, emoji } of images) {
    if (offset > start) {
      el.appendChild(document.createTextNode(item.text.slice(start, offset)));
    }
    const wrap = document.createElement("span");
    wrap.className = "hg-dm-emoji" + (dmLoadedEmojiIds.has(id) ? " loaded" : "");
    const fallback = document.createElement("span");
    fallback.className = "hg-dm-emoji-fallback";
    fallback.textContent = emoji;
    const img = document.createElement("img");
    img.src = `${DANMAKU_EMOJI_CDN}/emoji_dr_${id}.png`;
    img.alt = emoji;
    img.referrerPolicy = "no-referrer";
    img.addEventListener(
      "load",
      () => {
        dmLoadedEmojiIds.add(id);
        wrap.classList.add("loaded");
      },
      { once: true }
    );
    img.addEventListener(
      "error",
      () => {
        wrap.classList.remove("loaded");
      },
      { once: true }
    );
    wrap.appendChild(fallback);
    wrap.appendChild(img);
    el.appendChild(wrap);
    start = offset + emoji.length;
  }
  if (start < item.text.length) {
    el.appendChild(document.createTextNode(item.text.slice(start)));
  }
  return el;
}

export function dmClearActiveNodes() {
  danmakuState.anim.items = [];
  danmakuState.anim.replayQueue = [];
  danmakuState.anim.lastTime = undefined;
  danmakuState.anim.cooldown = 0;
  danmakuState.nodes.forEach((node) => {
    try {
      node.remove();
    } catch (_) {}
  });
  danmakuState.nodes.clear();
}

export function dmStopLoop() {
  if (danmakuState.rafId) {
    cancelAnimationFrame(danmakuState.rafId);
    danmakuState.rafId = 0;
  }
  danmakuState.lastFrame = undefined;
}

function dmCanAnimate(video) {
  return (
    fullPlayer.open &&
    !desktopState.mini_mode &&
    danmakuState.settings.enabled &&
    !document.hidden &&
    video &&
    !video.paused &&
    !video.ended
  );
}

function dmTakeReplay(state, width, height, settings, reducedMotion, pending, currentTime) {
  if (reducedMotion) return null;
  const { lanes } = dmLayout(height, settings, reducedMotion);
  const target = { sparse: 1, normal: 3, dense: Math.max(6, lanes * 2) }[settings.density] ?? 3;
  if (state.items.length + pending >= target) return null;
  const idx = state.replayQueue.findIndex(
    (item) =>
      (!item.entry || item.entry.time <= currentTime) &&
      !dmIsBlocked(item.content, settings) &&
      !state.items.some((active) => active.content === item.content)
  );
  return idx < 0 ? null : state.replayQueue.splice(idx, 1)[0];
}

function dmTick(now) {
  danmakuState.rafId = 0;
  const video = document.getElementById("hg-native-video");
  const layer = document.getElementById("hg-fp-danmaku");
  if (!layer || !dmCanAnimate(video)) {
    danmakuState.lastFrame = undefined;
    return;
  }

  let width = danmakuState.width;
  let height = danmakuState.height;
  if (!(width >= 40) || !(height >= 60)) {
    width = layer.clientWidth;
    height = layer.clientHeight;
    if (width >= 40 && height >= 60) {
      danmakuState.width = width;
      danmakuState.height = height;
    }
  }
  if (width < 40 || height < 60) {
    danmakuState.lastFrame = now;
    danmakuState.rafId = requestAnimationFrame(dmTick);
    return;
  }

  const rate = Number.isFinite(video.playbackRate) && video.playbackRate > 0 ? video.playbackRate : 1;
  const rawElapsed =
    danmakuState.lastFrame === undefined ? 0 : Math.max(0, (now - danmakuState.lastFrame) / 1000) * rate;
  danmakuState.lastFrame = now;
  const delta = Math.min(rawElapsed, 0.25);

  const state = danmakuState.anim;
  const settings = danmakuState.settings;
  const reducedMotion = dmResolveReducedMotion(settings);
  const list = danmakuState.grouped;
  const currentTime = Number.isFinite(video.currentTime) ? video.currentTime : 0;
  const emitting = !video.seeking && video.readyState >= 2;

  if (emitting && dmIsSeek(state.lastTime, currentTime, rawElapsed)) {
    state.cursor = dmLowerBoundTime(list, currentTime);
    state.cooldown = 0;
    if (!reducedMotion && !state.items.length && !state.replayQueue.length) {
      for (let i = state.cursor - 1; i >= 0 && state.replayQueue.length < 6; i -= 1) {
        const entry = list[i];
        if (!dmIsBlocked(entry.text, settings) && !state.replayQueue.some((r) => r.content === entry.text)) {
          state.replayQueue.push({ entry, content: entry.text });
        }
      }
    }
  }
  if (emitting) state.lastTime = currentTime;

  // Advance and retire existing items
  const kept = [];
  for (const item of state.items) {
    item.age += delta;
    if (!reducedMotion) item.x -= 85 * settings.speed * delta;
    const alive = reducedMotion ? item.age < DM_STATIC_READ_SECONDS : item.x + item.width > 0;
    if (alive) {
      kept.push(item);
      const node = danmakuState.nodes.get(item.id);
      if (node) node.style.transform = `translate3d(${item.x}px, ${item.y}px, 0)`;
    } else {
      const node = danmakuState.nodes.get(item.id);
      if (node) {
        try {
          node.remove();
        } catch (_) {}
        danmakuState.nodes.delete(item.id);
      }
      if (!reducedMotion && !state.replayQueue.some((old) => old.content === item.content)) {
        state.replayQueue.push(item);
      }
    }
  }
  state.items = kept;
  state.cooldown = Math.max(0, state.cooldown - delta);

  const { top, lineHeight, lanes } = dmLayout(height, settings, reducedMotion);
  const laneFree = (laneIdx) => {
    let rightmost = null;
    for (const item of state.items) {
      if (item.lane !== laneIdx) continue;
      if (!rightmost || item.x > rightmost.x) rightmost = item;
    }
    if (!rightmost) return true;
    return rightmost.x + rightmost.width + DM_LANE_HEAD_GAP <= width;
  };

  let emitted = 0;
  const staleAfter = reducedMotion ? DM_STATIC_READ_SECONDS : DM_STALE_SECONDS;
  while (emitting && emitted < DM_MAX_EMIT_PER_FRAME) {
    let entry = list[state.cursor];
    const timed = !!(entry && entry.time <= currentTime);
    const stale = timed && currentTime - entry.time > staleAfter;
    const blocked = timed && dmIsBlocked(entry.text, settings);
    const visible =
      timed &&
      state.items.some(
        (item) =>
          item.entry === entry ||
          (entry.count && item.content === entry.text && item.entry?.time === entry.time)
      );
    if (blocked || stale || visible) {
      state.cursor += 1;
      continue;
    }
    if (state.cooldown > 0) break;

    let chosenLane = -1;
    for (let i = 0; i < lanes; i += 1) {
      if (laneFree(i)) {
        chosenLane = i;
        break;
      }
    }
    if (chosenLane < 0) break;

    if (!timed) {
      if (!(delta > 0) || !list.length) break;
      const pending = Math.max(0, dmLowerBoundTime(list, currentTime + 2) - state.cursor);
      const replayed = dmTakeReplay(state, width, height, settings, reducedMotion, pending, currentTime);
      if (!replayed || !replayed.entry) break;
      entry = list.find((it) => it.time === replayed.entry.time && it.text === replayed.entry.text) || replayed.entry;
    }

    const line = dmBuildLine(entry.text, entry.count || 1, settings.fontSize);
    const item = {
      id: state.nextId++,
      ...line,
      content: entry.text,
      entry,
      color: entry.color || "#FFFFFF",
      mode: entry.mode || "scroll",
      lane: chosenLane,
      x: reducedMotion ? 12 : width,
      y: top + chosenLane * lineHeight,
      age: 0,
    };
    state.items.push(item);
    const node = dmCreateNode(item);
    danmakuState.nodes.set(item.id, node);
    layer.appendChild(node);

    state.cooldown = reducedMotion
      ? DM_STATIC_READ_SECONDS
      : (DM_EMIT_INTERVAL[settings.density] ?? DM_EMIT_INTERVAL.normal);
    if (timed) state.cursor += 1;
    emitted += 1;
  }

  if ((emitting && list.length) || state.items.length) {
    danmakuState.rafId = requestAnimationFrame(dmTick);
  }
}

export function dmStartLoop() {
  const video = document.getElementById("hg-native-video");
  if (!danmakuState.rafId && (danmakuState.grouped.length || danmakuState.anim.items.length) && dmCanAnimate(video)) {
    danmakuState.rafId = requestAnimationFrame(dmTick);
  }
}

export function dmResizeLayer(nextWidth, nextHeight) {
  if (nextWidth < 40 || nextHeight < 60) return;
  const prevWidth = danmakuState.width;
  const prevHeight = danmakuState.height;
  danmakuState.width = nextWidth;
  danmakuState.height = nextHeight;
  if (!prevWidth || !prevHeight || (prevWidth === nextWidth && prevHeight === nextHeight)) return;

  const settings = danmakuState.settings;
  const reducedMotion = dmResolveReducedMotion(settings);
  const { top, lineHeight, lanes } = dmLayout(nextHeight, settings, reducedMotion);
  const placed = [];
  for (const item of danmakuState.anim.items) {
    const x = reducedMotion
      ? 12
      : nextWidth - ((prevWidth - item.x) / (prevWidth + item.width)) * (nextWidth + item.width);
    let chosenLane = -1;
    for (let off = 0; off < lanes; off += 1) {
      const idx = (item.lane + off) % lanes;
      const collides = placed.some(
        (other) => other.lane === idx && x < other.x + other.width + 24 && x + item.width + 24 > other.x
      );
      if (!collides) {
        chosenLane = idx;
        break;
      }
    }
    if (chosenLane < 0) {
      const node = danmakuState.nodes.get(item.id);
      if (node) {
        try {
          node.remove();
        } catch (_) {}
        danmakuState.nodes.delete(item.id);
      }
      continue;
    }
    item.x = x;
    item.lane = chosenLane;
    item.y = top + chosenLane * lineHeight;
    const node = danmakuState.nodes.get(item.id);
    if (node) node.style.transform = `translate3d(${item.x}px, ${item.y}px, 0)`;
    placed.push(item);
  }
  danmakuState.anim.items = placed;
}

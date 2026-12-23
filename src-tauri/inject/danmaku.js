import { DANMAKU_PREFS_KEY, desktopState, invoke, showToast } from "./core.js";
import { fullPlayer } from "./state.js";
import { toggleQualityMenu } from "./full-player.js";

// ---- 官方时间轴弹幕（含红果官方 PNG 表情）----
export const DANMAKU_EMOJI_CDN =
  "https://lf3-static.bytednsdoc.com/obj/eden-cn/ukj-slcvu-oadvyn/ljhwZthlaukjlkulzlp/share/emoji/8662";

export const DEFAULT_DANMAKU_SETTINGS = Object.freeze({
  enabled: true,
  opacity: 85,
  fontSize: 22,
  speed: 1,
  area: "half",
  density: "normal",
  motionMode: "scroll",
  sensitiveFilter: true,
  blockedWords: "",
});

const DANMAKU_BUILTIN_BLOCKED = [
  "习近平", "習近平", "共产党", "共產黨", "中国共产党", "中共", "国民党", "國民黨", "民进党", "民進黨",
  "毛泽东", "毛澤東", "邓小平", "鄧小平", "江泽民", "江澤民", "胡锦涛", "胡錦濤", "李克强", "李克強", "蔡英文", "赖清德", "賴清德",
  "台独", "台獨", "港独", "港獨", "藏独", "藏獨", "疆独", "疆獨", "六四", "天安门事件", "天安門事件", "法轮功", "法輪功", "反共", "反华", "反華",
  "文革", "文化大革命", "政治局", "颠覆政权", "顛覆政權", "操你妈", "操你媽", "傻逼", "傻屄",
];

const DANMAKU_EMOJI = Object.freeze({
  大笑: "😄", 捂脸: "🤦", 爱慕: "😍", 赞: "👍", 点赞: "👍", 笑哭: "😂", 笑: "😄",
  狗头: "🐶", doge: "🐶", 666: "🙌", 灵光一闪: "💡", 灵机一动: "💡", 滑稽: "🤪",
  看: "👀", 盯: "👀", what: "😲", 星星眼: "🤩", 打脸: "🤕", 思考: "🤔",
  疑问: "❓", 什么: "❓", 憨笑: "😁", 呲牙: "😁", 奸笑: "😏", 坏笑: "😏",
  酷拽: "😎", 酷: "😎", 得意: "😌", 偷笑: "🤭", 捂嘴笑: "🤭", 小鼓掌: "👏",
  鼓掌: "👏", 比心: "🫰", 爱心: "❤️", 心: "❤️", 送心: "💗", 生气: "😠",
  怒: "😠", 发怒: "😡", 咒骂: "🤬", 流泪: "😢", 哭: "😭", 泣不成声: "😭",
  泪奔: "😭", 大哭: "😭", 快哭了: "🥹", 晕: "😵", 困: "😪", 睡: "😴",
  衰: "😩", 绝望: "😩", 擦汗: "😓", 汗: "😓", 抠鼻: "😤", 抓狂: "😫",
  震惊: "😱", 惊讶: "😮", ok: "👌", 耶: "✌️", 胜利: "✌️", 微笑: "🙂",
  害羞: "😊", 抱抱: "🤗", 拥抱: "🤗", 抱拳: "🙏", 拜托: "🙏", 握手: "🤝",
  白眼: "🙄", 翻白眼: "🙄", 鲜花: "🌹", 玫瑰: "🌹", 花: "🌸", 送花: "🌹",
  加油: "💪", 强: "💪", 厉害: "👍", 无语: "😑", 叹气: "😮‍💨", 吃瓜: "🍉",
  柠檬: "🍋", 尴尬: "😅", 暗中观察: "🕵️", 心碎: "💔", 伤心: "💔", 礼物: "🎁", 饱了: "😋",
  可爱: "🥰", 可怜: "🥺", 委屈: "🥺", 没看够: "🥺", 爽: "😆", 开心: "😄",
  亲亲: "😘", 飞吻: "😘", 色: "😍", 舔屏: "🤤", 吐血: "🤮", 再见: "👋",
  拜拜: "👋", 鄙视: "😒", 难过: "😞", 撇嘴: "😕", 调皮: "😜", 做鬼脸: "😜",
  吐舌: "😛", 皱眉: "😣", 恐惧: "😨", 惊呆: "😮", 探究: "🧐", 机智: "🤓",
  顶帖: "🔝", 破涕为笑: "😂",
  尬笑: "😅", 吐: "🤮", 敬礼: "🫡", 石化: "🗿", kiss: "💋", 懂了: "💡", 重拳出击: "👊",
  你细品: "🧐", 赶稿中: "✍️", 注意: "⚠️", 码住: "📌", 学会了: "📚", 求爆更: "📣", 求关注: "🙏", 马上有福: "🐎",
});

const HONGGUO_EMOJI = Object.freeze({
  微笑: 1, 偷笑: 2, 笑: 3, 什么: 4, 害羞: 5, 爱慕: 6, 飞吻: 7, 奸笑: 8, 尬笑: 9, 思考: 10,
  撇嘴: 11, 做鬼脸: 12, 酷: 13, 翻白眼: 14, 惊呆: 15, 震惊: 16, 送心: 17, 委屈: 18, 快哭了: 19, 笑哭: 20,
  哭: 21, 大笑: 22, 舔屏: 23, 怒: 24, 捂脸: 25, 吐: 26, 恐惧: 27, 抓狂: 28, 敬礼: 29, 石化: 30,
  ok: 31, 赞: 32, 爱心: 33, 伤心: 34, kiss: 35, 懂了: 36, 探究: 37, 重拳出击: 38, 吃瓜: 39, 盯: 40,
  你细品: 41, 赶稿中: 42, 注意: 43, 饱了: 44, 码住: 45, 学会了: 46, 顶帖: 47, 求爆更: 48, 求关注: 49, 爽: 50,
  鼓掌: 51, 没看够: 52, 送花: 53,
});

const DM_EMIT_INTERVAL = Object.freeze({ sparse: 0.4, normal: 0.15, dense: 0.05 });
const DM_LANE_HEAD_GAP = 24;
const DM_MAX_EMIT_PER_FRAME = 4;
const DM_STALE_SECONDS = 5;
const DM_STATIC_READ_SECONDS = 6;
const dmLoadedEmojiIds = new Set();

export function normalizeDanmakuSettings(raw) {
  const num = (key, min, max) =>
    typeof raw?.[key] === "number" && Number.isFinite(raw[key])
      ? Math.max(min, Math.min(max, raw[key]))
      : DEFAULT_DANMAKU_SETTINGS[key];
  return {
    enabled: typeof raw?.enabled === "boolean" ? raw.enabled : DEFAULT_DANMAKU_SETTINGS.enabled,
    opacity: num("opacity", 20, 100),
    fontSize: num("fontSize", 16, 32),
    speed: num("speed", 0.5, 2),
    area: ["quarter", "half", "full"].includes(raw?.area) ? raw.area : DEFAULT_DANMAKU_SETTINGS.area,
    density: ["sparse", "normal", "dense"].includes(raw?.density) ? raw.density : DEFAULT_DANMAKU_SETTINGS.density,
    motionMode: ["scroll", "system", "static"].includes(raw?.motionMode)
      ? raw.motionMode
      : DEFAULT_DANMAKU_SETTINGS.motionMode,
    sensitiveFilter: raw?.sensitiveFilter !== false,
    blockedWords: typeof raw?.blockedWords === "string" ? raw.blockedWords.slice(0, 10000) : "",
  };
}

export function readDanmakuSettings() {
  try {
    const parsed = JSON.parse(localStorage.getItem(DANMAKU_PREFS_KEY) || "null");
    return normalizeDanmakuSettings(parsed || {});
  } catch (_) {
    return { ...DEFAULT_DANMAKU_SETTINGS };
  }
}

export function saveDanmakuSettings(settings) {
  try {
    localStorage.setItem(DANMAKU_PREFS_KEY, JSON.stringify(settings));
  } catch (_) {}
}

export function dmComparable(text) {
  return String(text || "")
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[\s\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, "");
}

export function dmIsBlocked(content, settings) {
  const words = (settings.blockedWords || "")
    .split(/[\n,，;；]+/)
    .map(dmComparable)
    .filter(Boolean);
  if (settings.sensitiveFilter) words.push(...DANMAKU_BUILTIN_BLOCKED);
  if (!words.length) return false;
  const text = dmComparable(content);
  return words.some((w) => text.includes(w));
}

export function dmResolveReducedMotion(settings) {
  if (settings.motionMode === "static") return true;
  if (settings.motionMode === "system") {
    return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches === true;
  }
  return false;
}

export function dmDisplayText(value, options) {
  let removed = 0;
  return String(value ?? "").replace(/\[([^\[\]\r\n]{1,16})\]/g, (token, code, index) => {
    const name = code.toLowerCase();
    if (!Object.prototype.hasOwnProperty.call(DANMAKU_EMOJI, name)) return token;
    const emoji = DANMAKU_EMOJI[name];
    const id = HONGGUO_EMOJI[name];
    if (id && options?.images) options.images.push({ offset: index - removed, id, emoji });
    removed += token.length - emoji.length;
    return emoji;
  });
}

export function dmGroupItems(items) {
  const groups = [];
  const latest = new Map();
  for (const item of items) {
    const content = item.text;
    const prev = latest.get(content);
    if (prev && (!Number.isFinite(item.time) || item.time - prev.time <= 5)) {
      prev.count += 1;
    } else {
      const group = { ...item, count: 1 };
      groups.push(group);
      latest.set(content, group);
    }
  }
  return groups;
}

export function dmBuildLine(content, count, fontSize) {
  const raw = String(content ?? "");
  const line = raw.includes("[") ? { images: [] } : {};
  const display = dmDisplayText(raw, line);
  const chars = Array.from(display);
  const baseText = chars.length > 80 ? `${chars.slice(0, 79).join("")}…` : display;
  line.text = count > 1 ? `${baseText} × ${count}` : baseText;
  if (line.images) {
    line.images = line.images.filter(({ emoji, offset }) => line.text.startsWith(emoji, offset));
  }
  let width = (Array.from(line.text).length + 1) * fontSize;
  for (const { emoji } of line.images || []) {
    width += (16 / 14 - Array.from(emoji).length) * fontSize + 2;
  }
  line.width = width;
  return line;
}

export function dmLayout(height, settings, reducedMotion) {
  const top = 12;
  const bottomInset = 14;
  const lineHeight = settings.fontSize + 12;
  const ratio = { quarter: 0.25, half: 0.5, full: 1 }[settings.area] ?? 0.5;
  const bottom = Math.min(height - bottomInset, height * ratio);
  return {
    top,
    lineHeight,
    lanes: reducedMotion ? 1 : Math.max(1, Math.floor((bottom - top) / lineHeight)),
  };
}

export function dmLowerBoundTime(list, currentTime) {
  let low = 0;
  let high = list.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (list[mid].time < currentTime) low = mid + 1;
    else high = mid;
  }
  return low;
}

export function dmIsSeek(lastTime, currentTime, elapsed) {
  if (lastTime === undefined) return true;
  const jump = currentTime - lastTime;
  if (jump < 0) return true;
  return jump > elapsed * 3 + 1;
}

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

export const danmakuState = {
  settings: readDanmakuSettings(),
  popoverOpen: false,
  seriesId: "",
  vid: "",
  rawItems: [],
  grouped: [],
  loaded: false,
  loading: false,
  error: "",
  notice: "",
  partial: false,
  truncated: false,
  fetchSeq: 0,
  anim: {
    items: [],
    nextId: 0,
    cursor: 0,
    cooldown: 0,
    lastTime: undefined,
    replayQueue: [],
  },
  nodes: new Map(),
  rafId: 0,
  lastFrame: undefined,
  width: 0,
  height: 0,
  resizeObserver: null,
};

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

export function dmResetEpisode(seriesId = "", vid = "") {
  dmStopLoop();
  dmClearActiveNodes();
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
  if (danmakuState.error) return danmakuState.error;
  if (danmakuState.loading) return "正在加载时间轴弹幕…";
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

export function updateDanmakuSettings(patch, { relayout = false, filterActive = false } = {}) {
  const prev = danmakuState.settings;
  const next = normalizeDanmakuSettings({ ...prev, ...patch });
  danmakuState.settings = next;
  saveDanmakuSettings(next);

  if (!next.enabled) {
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

  if (next.enabled && fullPlayer.open && !desktopState.mini_mode) {
    const ep = fullPlayer.episodes[fullPlayer.currentIndex];
    if (ep && fullPlayer.seriesId) {
      if (
        danmakuState.seriesId !== String(fullPlayer.seriesId) ||
        danmakuState.vid !== String(ep.vid) ||
        (!danmakuState.loaded && !danmakuState.loading)
      ) {
        loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, false);
      } else {
        dmStartLoop();
      }
    }
  }
}

export function toggleDanmakuEnabled(silent = false) {
  const nextEnabled = !danmakuState.settings.enabled;
  updateDanmakuSettings({ enabled: nextEnabled });
  if (!silent) {
    showToast(nextEnabled ? "💬 已开启弹幕" : "已关闭弹幕");
  }
}

export async function loadEpisodeDanmaku(seriesId, vid, fresh = false) {
  const sid = String(seriesId || "").trim();
  const eid = String(vid || "").trim();
  if (!sid || !eid) return;

  const seq = ++danmakuState.fetchSeq;
  danmakuState.seriesId = sid;
  danmakuState.vid = eid;
  danmakuState.loading = true;
  if (fresh) {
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
      fresh: !!fresh,
    });
    if (seq !== danmakuState.fetchSeq || !fullPlayer.open) return;
    if (!data || typeof data !== "object") {
      danmakuState.loaded = true;
      danmakuState.error = "弹幕接口不可用，可稍后重试";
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
    danmakuState.rawItems = cleaned;
    danmakuState.grouped = dmGroupItems(cleaned);
    danmakuState.loaded = true;
    danmakuState.truncated = data.truncated === true;
    danmakuState.partial = data.partial === true;
    danmakuState.notice =
      (typeof data.notice === "string" ? data.notice : "") ||
      (danmakuState.partial
        ? "仅取得部分弹幕，可重试加载"
        : danmakuState.truncated
          ? "已达到本次读取限制，仅展示部分弹幕"
          : "");
    danmakuState.error =
      data.success === false
        ? typeof data.error === "string" && data.error
          ? data.error
          : "弹幕加载失败"
        : "";
    danmakuState.anim.lastTime = undefined;
    if (danmakuState.error && !danmakuState.rawItems.length && danmakuState.settings.enabled) {
      showToast(`💬 ${danmakuState.error}`);
    }
    if (danmakuState.settings.enabled && !desktopState.mini_mode) {
      dmStartLoop();
    }
  } catch (err) {
    if (seq !== danmakuState.fetchSeq || !fullPlayer.open) return;
    danmakuState.loaded = true;
    danmakuState.error = `弹幕加载失败（${err?.message || err || "IPC 异常"}）`;
    if (danmakuState.settings.enabled) {
      showToast(`💬 ${danmakuState.error}`);
    }
  } finally {
    if (seq === danmakuState.fetchSeq) {
      danmakuState.loading = false;
      syncDanmakuUi();
    }
  }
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

  if (emitting || state.items.length) {
    danmakuState.rafId = requestAnimationFrame(dmTick);
  }
}

export function dmStartLoop() {
  const video = document.getElementById("hg-native-video");
  if (!danmakuState.rafId && dmCanAnimate(video)) {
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

export function initDanmakuVisibilityListener() {
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) dmStopLoop();
    else dmStartLoop();
  });
}

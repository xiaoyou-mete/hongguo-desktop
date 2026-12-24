import { DANMAKU_PREFS_KEY } from "../core.js";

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
  retryAttempt: 0,
  retryTimer: 0,
  retryNextAt: 0,
  retryPending: false,
  retryExhausted: false,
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

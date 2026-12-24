// Barrel module re-exporting danmaku submodules so existing imports stay stable.
export {
  DANMAKU_EMOJI_CDN,
  DEFAULT_DANMAKU_SETTINGS,
  danmakuState,
  dmBuildLine,
  dmComparable,
  dmDisplayText,
  dmGroupItems,
  dmIsBlocked,
  dmIsSeek,
  dmLayout,
  dmLowerBoundTime,
  dmResolveReducedMotion,
  normalizeDanmakuSettings,
  readDanmakuSettings,
  saveDanmakuSettings,
} from "./danmaku/model.js";
export {
  dmClearActiveNodes,
  dmResizeLayer,
  dmStartLoop,
  dmStopLoop,
} from "./danmaku/renderer.js";
export {
  dmClearRetryTimer,
  dmResetEpisode,
  ensureCurrentEpisodeDanmaku,
  initDanmakuVisibilityListener,
  loadEpisodeDanmaku,
  syncDanmakuLayerStyle,
  syncDanmakuUi,
  toggleDanmakuEnabled,
  toggleDanmakuPopover,
  updateDanmakuSettings,
} from "./danmaku/loader.js";

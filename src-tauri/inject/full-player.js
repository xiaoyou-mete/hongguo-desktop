// Barrel module re-exporting full-player submodules so existing imports stay stable.
export { clearStandbyPreload, scheduleStandbyPreload } from "./full-player/deck.js";
export { ensureFullPlayerOverlay } from "./full-player/overlay.js";
export {
  formatQualityLabel,
  loadSeriesReactionStatus,
  renderFullEpisodeGrid,
  renderQualityMenu,
  selectFullPlayerQuality,
  setFullPlayerSpeed,
  setFullPlayerStatus,
  syncFullPlayerHeaderButtons,
  syncFullPlayerMediaSession,
  syncReactionButtons,
  toggleFullPlayerDrawer,
  toggleQualityMenu,
  toggleSeriesFavorite,
  toggleSeriesLike,
  highlightActiveEpisodeButton,
} from "./full-player/controls.js";
export { closeFullPlayer, openFullPlayer, playFullEpisodeByIndex } from "./full-player/playback.js";

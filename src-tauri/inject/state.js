import {
  AUTO_NEXT_KEY,
  FULLPLAY_QUALITY_KEY,
  VALID_FULLPLAY_QUALITIES,
  safeGetStorage,
} from "./core.js";

const savedFpQuality = (safeGetStorage(FULLPLAY_QUALITY_KEY, "auto") || "auto").toLowerCase();

export const fullPlayer = {
  open: false,
  seriesId: null,
  seriesTitle: "",
  seriesCover: "",
  seriesTotal: 0,
  episodes: [],
  currentIndex: 0,
  drawerOpen: true,
  autoNext: safeGetStorage(AUTO_NEXT_KEY) !== "0",
  playbackRate: 1,
  preferredQuality: VALID_FULLPLAY_QUALITIES.has(savedFpQuality) ? savedFpQuality : "auto",
  activeQuality: "",
  availableQualities: [],
  qualityMenuOpen: false,
  dismissedSeriesId: null,
  requestSeq: 0,
  lastProgressSavedAt: 0,
  lastCloudSyncAt: 0,
  lastCloudSyncKey: "",
  reactionSeriesId: "",
  liked: false,
  favorited: false,
  reactionSignedIn: null,
  likeBusy: false,
  favoriteBusy: false,
  reactionSeq: 0,
  likeSeq: 0,
  favSeq: 0,
};

export const historyDrawer = {
  open: false,
  tab: "all", // "all" | "cloud" | "local"
  query: "",
  loading: false,
  signedIn: null,
  cloudItems: [],
  cloudWarning: "",
  cloudError: "",
  fetchSeq: 0,
  confirmClearUntil: 0,
};

export const updateUi = {
  open: false,
  snapshot: null,
};

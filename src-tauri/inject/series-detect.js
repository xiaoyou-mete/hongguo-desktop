import { isElementInViewport, isElementVisible } from "./page-utils.js";

export function extractSeriesIdFromUrlString(raw) {
  if (!raw || typeof raw !== "string") return null;
  const m1 = raw.match(/\/(?:player|video|drama)\/(\d{6,30})(?:\/|$|\?)/);
  if (m1) return m1[1];
  const m2 = raw.match(/[?&](?:video_series_id|series_id)=(\d{6,30})(?:&|$)/);
  if (m2) return m2[1];
  return null;
}

export function extractSeriesIdFromObject(obj, depth = 0, seen = null) {
  if (!obj || typeof obj !== "object" || depth > 5) return null;
  if (typeof Node !== "undefined" && obj instanceof Node) return null;
  if (typeof window !== "undefined" && obj === window) return null;
  if (typeof document !== "undefined" && obj === document) return null;
  const visited = seen || new Set();
  if (visited.has(obj)) return null;
  visited.add(obj);

  const idKeys = ["series_id", "seriesId", "video_series_id", "book_id", "bookId"];
  for (const key of idKeys) {
    const val = obj[key];
    if (val != null && /^\d{10,30}$/.test(String(val))) {
      return String(val);
    }
  }

  // Generic bounded traversal of nested plain objects (skipping DOM/React internals & large arrays)
  const keys = Object.keys(obj);
  const limit = Math.min(keys.length, 40);
  for (let i = 0; i < limit; i += 1) {
    const k = keys[i];
    if (
      k.startsWith("_") ||
      k === "children" ||
      k === "return" ||
      k === "child" ||
      k === "sibling" ||
      k === "stateNode" ||
      k === "alternate" ||
      k === "ref" ||
      k === "style"
    ) {
      continue;
    }
    const v = obj[k];
    if (!v || typeof v !== "object" || Array.isArray(v)) continue;
    const nested = extractSeriesIdFromObject(v, depth + 1, visited);
    if (nested) return nested;
  }
  return null;
}

export function extractSeriesIdFromFeedItem(item) {
  if (!item || typeof item !== "object") return null;
  const direct = [
    item.series_id,
    item.seriesId,
    item.video_series_id,
    item.book_id,
    item.bookId,
    item.detail && item.detail.series_id,
    item.detail && item.detail.seriesId,
    item.detail && item.detail.video_series_id,
    item.detail && item.detail.book_id,
    item.detail && item.detail.bookId,
  ];
  for (const val of direct) {
    if (val != null && /^\d{10,30}$/.test(String(val))) {
      return String(val);
    }
  }
  return extractSeriesIdFromObject(item);
}

export function getFeedItemTitle(item) {
  if (!item || typeof item !== "object") return "";
  const raw =
    (item.detail &&
      (item.detail.series_name || item.detail.seriesName || item.detail.series_title || item.detail.title)) ||
    item.series_name ||
    item.seriesName ||
    item.series_title ||
    item.title ||
    "";
  return typeof raw === "string" ? raw.trim() : "";
}

export function getVisibleActiveFeedSlide() {
  const slides = Array.from(document.querySelectorAll(".swiper-slide-active"));
  return slides.find((el) => isElementInViewport(el)) || slides.find((el) => isElementVisible(el)) || null;
}

export function getVisibleFeedContainer() {
  const feeds = Array.from(document.querySelectorAll("[data-home-feed]"));
  return feeds.find((el) => isElementVisible(el)) || null;
}

export function detectActiveFeedSeriesId() {
  const activeSlide = getVisibleActiveFeedSlide();
  const feedContainer =
    (activeSlide && activeSlide.closest && activeSlide.closest("[data-home-feed]")) ||
    getVisibleFeedContainer();
  const startEl = activeSlide || feedContainer;
  if (!startEl) return null;

  // 1. Collect active slide identity signals (index, data-feed-item, visible panel title)
  const activeFeedAttr =
    (activeSlide &&
      activeSlide.querySelector &&
      activeSlide.querySelector("[data-feed-item]")?.getAttribute("data-feed-item")) ||
    (activeSlide && activeSlide.getAttribute && activeSlide.getAttribute("data-feed-item")) ||
    null;

  let swiperIndex = null;
  if (activeSlide) {
    const attrIdx = activeSlide.getAttribute && activeSlide.getAttribute("data-swiper-slide-index");
    if (attrIdx != null && /^\d+$/.test(attrIdx.trim())) {
      swiperIndex = parseInt(attrIdx.trim(), 10);
    }
    if (swiperIndex == null) {
      try {
        const fk = Object.keys(activeSlide).find((k) => k.startsWith("__reactFiber$"));
        let f = fk ? activeSlide[fk] : null;
        for (let step = 0; step < 5 && f; step += 1) {
          const idx = f.memoizedProps?.swiperSlideIndex;
          if (typeof idx === "number" && Number.isInteger(idx) && idx >= 0) {
            swiperIndex = idx;
            break;
          }
          f = f.return;
        }
      } catch (_) {}
    }
    if (swiperIndex == null) {
      const swiperEl = activeSlide.closest ? activeSlide.closest(".swiper") : null;
      const sw = swiperEl && swiperEl.swiper;
      if (sw) {
        if (typeof sw.realIndex === "number" && sw.realIndex >= 0) {
          swiperIndex = sw.realIndex;
        } else if (typeof sw.activeIndex === "number" && sw.activeIndex >= 0) {
          swiperIndex = sw.activeIndex;
        }
      }
    }
    if (swiperIndex == null && activeSlide.parentElement) {
      const domIdx = Array.from(activeSlide.parentElement.children).indexOf(activeSlide);
      if (domIdx >= 0) swiperIndex = domIdx;
    }
  }

  const scopeRoot = feedContainer || (activeSlide && activeSlide.closest && activeSlide.closest("main")) || document;
  const titleCandidates = Array.from(
    scopeRoot.querySelectorAll('h2[class*="panelTitle"], h2, [class*="panelTitle"]')
  );
  const visibleTitleEl = titleCandidates.find((el) => {
    if (!isElementInViewport(el)) return false;
    const t = (el.textContent || "").trim();
    return t.length > 0 && !/^(红果短剧|简介|选集|推荐短剧|热播)/.test(t);
  });
  const visibleTitle = visibleTitleEl ? (visibleTitleEl.textContent || "").trim() : "";

  // 2. Walk React fiber from activeSlide / feedContainer to find feed items array or direct slide item
  try {
    const fiberKey = Object.keys(startEl).find(
      (k) => k.startsWith("__reactFiber$") || k.startsWith("__reactInternalInstance$")
    );
    if (!fiberKey) return null;

    let fiber = startEl[fiberKey];
    let feedItems = null;
    let selectedEntryId = null;

    for (let step = 0; step < 26 && fiber; step += 1) {
      const props = fiber.memoizedProps || fiber.pendingProps;
      if (props && typeof props === "object") {
        // If an intermediate slide component receives the current item directly, use it
        if (step <= 6 && !Array.isArray(props.items) && !props.view) {
          const directId =
            extractSeriesIdFromFeedItem(props.item) ||
            extractSeriesIdFromFeedItem(props.detail) ||
            extractSeriesIdFromObject(props);
          if (directId) return directId;
        }

        if (props.view && Array.isArray(props.view.items) && props.view.items.length > 0) {
          feedItems = props.view.items;
          selectedEntryId = props.view.selectedEntryId || null;
          break;
        }
        if (Array.isArray(props.items) && props.items.length > 0 && extractSeriesIdFromFeedItem(props.items[0])) {
          feedItems = props.items;
          selectedEntryId = props.selectedEntryId || null;
          break;
        }
      }

      // Backup: check hook ref records (e.g. hook0.current.records)
      let hook = fiber.memoizedState;
      let hi = 0;
      while (hook && typeof hook === "object" && hi < 12) {
        const rec = hook.memoizedState?.current?.records;
        if (Array.isArray(rec) && rec.length > 0 && extractSeriesIdFromFeedItem(rec[0])) {
          feedItems = rec;
          break;
        }
        hook = hook.next;
        hi += 1;
      }
      if (feedItems) break;

      fiber = fiber.return;
    }

    if (!feedItems || !feedItems.length) return null;

    const byIdx =
      swiperIndex != null && swiperIndex >= 0 && swiperIndex < feedItems.length
        ? feedItems[swiperIndex]
        : null;
    const byAttr = activeFeedAttr
      ? feedItems.find(
          (it) =>
            it &&
            (it.recommend_group_id === activeFeedAttr ||
              it.entry_id === activeFeedAttr ||
              it.item_id === activeFeedAttr ||
              it.detail?.recommend_group_id === activeFeedAttr ||
              it.detail?.vid === activeFeedAttr ||
              it.detail?.item_id === activeFeedAttr)
        ) || null
      : null;
    const byTitle = visibleTitle
      ? feedItems.find((it) => getFeedItemTitle(it) === visibleTitle) || null
      : null;

    let chosen = null;
    if (byIdx && (!visibleTitle || byIdx === byTitle || byIdx === byAttr)) {
      chosen = byIdx;
    } else if (byAttr) {
      chosen = byAttr;
    } else if (byTitle) {
      chosen = byTitle;
    } else if (byIdx) {
      chosen = byIdx;
    } else if (selectedEntryId) {
      chosen = feedItems.find((it) => it && it.entry_id === selectedEntryId) || null;
    }

    if (chosen) {
      return extractSeriesIdFromFeedItem(chosen);
    }
  } catch (_) {}

  return null;
}

export function extractSeriesIdFromElement(el, { allowDescendantLinks = false } = {}) {
  if (!el) return null;
  if (el.getAttribute) {
    const href = el.getAttribute("href");
    const fromHref = extractSeriesIdFromUrlString(href);
    if (fromHref) return fromHref;
    for (const attr of ["data-series-id", "data-seriesid", "data-book-id", "data-id"]) {
      const v = el.getAttribute(attr);
      if (v && /^\d{10,30}$/.test(v)) return v;
    }
  }
  if (allowDescendantLinks && el.querySelectorAll) {
    const links = el.querySelectorAll('a[href*="/player/"], a[href*="series_id="], a[href*="video_series_id="]');
    for (const a of links) {
      if (!isElementVisible(a)) continue;
      const id = extractSeriesIdFromUrlString(a.getAttribute("href"));
      if (id) return id;
    }
  }
  try {
    const keys = Object.keys(el);
    for (const k of keys) {
      if (k.startsWith("__reactProps$")) {
        const id = extractSeriesIdFromObject(el[k]);
        if (id) return id;
      }
    }
    for (const k of keys) {
      if (k.startsWith("__reactFiber$")) {
        let fiber = el[k];
        for (let step = 0; step < 18 && fiber; step += 1) {
          const id =
            extractSeriesIdFromObject(fiber.memoizedProps) ||
            extractSeriesIdFromObject(fiber.pendingProps);
          if (id) return id;
          fiber = fiber.return;
        }
      }
    }
  } catch (_) {}
  return null;
}

export function detectCurrentSeriesId() {
  const path = window.location.pathname || "";
  const playerMatch = path.match(/^\/(?:player|video|drama)\/(\d{6,30})(?:\/|$)/);
  if (playerMatch) return playerMatch[1];

  const params = new URLSearchParams(window.location.search || "");
  const qid = params.get("series_id") || params.get("video_series_id");
  if (qid && /^\d{6,30}$/.test(qid)) return qid;

  // 1. Active recommendation feed (?tab=feed / visible swiper feed)
  const activeSlide = getVisibleActiveFeedSlide();
  const visibleFeed = getVisibleFeedContainer();
  if (activeSlide || visibleFeed) {
    const feedId = detectActiveFeedSeriesId();
    if (feedId) return feedId;
    // On a live recommendation feed, only check the visible active slide's own props —
    // never fall through to document-wide links (which belong to the hidden 首页 tab).
    if (activeSlide) {
      const directSlideId = extractSeriesIdFromElement(activeSlide, { allowDescendantLinks: false });
      if (directSlideId) return directSlideId;
    }
    return null;
  }

  // 2. Active visible episode button in right-hand panel
  const epBtns = Array.from(
    document.querySelectorAll('button[class*="pc-episode-active-"], button[aria-label="第1集"]')
  );
  const activeEpBtn = epBtns.find((b) => isElementInViewport(b)) || epBtns.find((b) => isElementVisible(b));
  if (activeEpBtn) {
    const id = extractSeriesIdFromElement(activeEpBtn, { allowDescendantLinks: false });
    if (id) return id;
  }

  // 3. Currently playing (or visible) web <video> element and its local ancestors
  const webVideos = Array.from(document.querySelectorAll("video")).filter(
    (v) => !v.classList.contains("hg-native-video") && isElementVisible(v)
  );
  const activeVideo =
    webVideos.find((v) => !v.paused && !v.ended && v.readyState > 1) ||
    webVideos[0];
  if (activeVideo) {
    let node = activeVideo;
    for (let i = 0; i < 10 && node && node !== document.body && node !== document.documentElement; i += 1) {
      // Stop before climbing into the whole page shell that may contain hidden tabs/nav
      if (node.querySelector && node.querySelector("header")) break;
      const id = extractSeriesIdFromElement(node, { allowDescendantLinks: false });
      if (id) return id;
      node = node.parentElement;
    }
  }

  // 4. Visible "查看更多 · 全XX集" button on the current view
  const moreBtn = Array.from(document.querySelectorAll("button, a")).find(
    (el) => isElementInViewport(el) && /查看更多/.test(el.textContent || "")
  );
  if (moreBtn) {
    const id = extractSeriesIdFromElement(moreBtn, { allowDescendantLinks: false });
    if (id) return id;
  }

  return null;
}

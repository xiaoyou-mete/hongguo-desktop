import { invoke, showToast } from "./core.js";
import { fullPlayer, historyDrawer } from "./state.js";
import {
  clearLocalSeriesProgress,
  readProgressMap,
  removeLocalSeriesProgress,
  saveSeriesProgress,
} from "./progress.js";
import { openFullPlayer } from "./full-player.js";

// ---- 播放记录抽屉（本机 + 红果账号云端同步）----
export function formatClockSec(sec) {
  if (!Number.isFinite(sec) || sec <= 0) return "";
  const s = Math.floor(sec);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

export function formatRelativeTs(ts) {
  const t = Number(ts) || 0;
  if (!t) return "";
  const diff = Date.now() - t;
  if (diff < 60 * 1000) return "刚刚";
  if (diff < 60 * 60 * 1000) return `${Math.floor(diff / 60000)} 分钟前`;
  if (diff < 24 * 60 * 60 * 1000) return `${Math.floor(diff / 3600000)} 小时前`;
  const d = new Date(t);
  const now = new Date();
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  if (
    d.getFullYear() === yesterday.getFullYear() &&
    d.getMonth() === yesterday.getMonth() &&
    d.getDate() === yesterday.getDate()
  ) {
    return `昨天 ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return d.getFullYear() === now.getFullYear() ? `${mm}-${dd}` : `${d.getFullYear()}-${mm}-${dd}`;
}

export function getLocalHistoryItems() {
  const map = readProgressMap();
  return Object.entries(map)
    .map(([sid, rec]) => {
      if (!rec || typeof rec !== "object") return null;
      return {
        series_id: String(sid),
        series_title: typeof rec.series_title === "string" && rec.series_title.trim() ? rec.series_title.trim() : "",
        cover: typeof rec.cover === "string" ? rec.cover : "",
        vid: String(rec.vid || ""),
        vid_index: Number(rec.vid_index) || 1,
        current_time: Math.max(0, Number(rec.time) || 0),
        duration: Math.max(0, Number(rec.duration) || 0),
        total: Math.max(0, Number(rec.total) || 0),
        updated_at: Number(rec.updatedAt) || 0,
        inLocal: true,
        inCloud: false,
      };
    })
    .filter(Boolean)
    .sort((a, b) => b.updated_at - a.updated_at);
}

export function buildVisibleHistoryItems() {
  const localItems = getLocalHistoryItems();
  const cloudItems = (historyDrawer.cloudItems || []).map((row) => ({
    series_id: String(row.series_id),
    series_title: typeof row.series_title === "string" ? row.series_title.trim() : "",
    cover: typeof row.cover === "string" ? row.cover : "",
    vid: String(row.vid || ""),
    vid_index: Number(row.vid_index) || 1,
    current_time: Math.max(0, Number(row.current_time) || 0),
    duration: Math.max(0, Number(row.duration) || 0),
    total: Math.max(0, Number(row.total) || 0),
    updated_at: Number(row.updated_at) || 0,
    inLocal: false,
    inCloud: true,
  }));

  let combined;
  if (historyDrawer.tab === "local") {
    combined = localItems;
  } else if (historyDrawer.tab === "cloud") {
    combined = cloudItems;
  } else {
    const byId = new Map();
    for (const item of cloudItems) {
      byId.set(item.series_id, { ...item });
    }
    for (const item of localItems) {
      const existing = byId.get(item.series_id);
      if (!existing) {
        byId.set(item.series_id, { ...item });
      } else {
        const preferLocal = item.updated_at >= existing.updated_at;
        byId.set(item.series_id, {
          series_id: item.series_id,
          series_title: existing.series_title || item.series_title,
          cover: existing.cover || item.cover,
          vid: preferLocal ? item.vid || existing.vid : existing.vid || item.vid,
          vid_index: preferLocal ? item.vid_index || existing.vid_index : existing.vid_index || item.vid_index,
          current_time: preferLocal ? item.current_time : existing.current_time,
          duration: preferLocal ? item.duration || existing.duration : existing.duration || item.duration,
          total: Math.max(existing.total || 0, item.total || 0),
          updated_at: Math.max(existing.updated_at || 0, item.updated_at || 0),
          inLocal: true,
          inCloud: true,
        });
      }
    }
    combined = Array.from(byId.values()).sort((a, b) => b.updated_at - a.updated_at);
  }

  const q = historyDrawer.query.trim().toLowerCase();
  if (!q) return combined;
  return combined.filter(
    (item) => (item.series_title || "").toLowerCase().includes(q) || item.series_id.includes(q)
  );
}

export function ensureHistoryModal() {
  let modal = document.getElementById("hg-history-modal");
  if (modal || !document.body) return modal;

  modal = document.createElement("div");
  modal.id = "hg-history-modal";
  modal.innerHTML = `
    <div class="hg-hist-drawer" role="dialog" aria-label="播放记录">
      <div class="hg-hist-head">
        <div class="hg-hist-title-group">
          <div class="hg-hist-title-row">
            <span class="hg-hist-title">播放记录</span>
            <span class="hg-hist-count" id="hg-hist-count">0</span>
          </div>
          <div class="hg-hist-sub" id="hg-hist-sub">正在检查账号同步状态...</div>
        </div>
        <div class="hg-hist-head-actions">
          <button class="hg-hist-icon-btn" id="hg-hist-refresh" type="button" title="刷新云端记录">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg>
          </button>
          <button class="hg-hist-icon-btn" id="hg-hist-clear-local" type="button" title="清空本机缓存的播放记录">清空本机</button>
          <button class="hg-hist-icon-btn hg-hist-close" id="hg-hist-close" type="button" aria-label="关闭">✕</button>
        </div>
      </div>
      <div class="hg-hist-controls">
        <div class="hg-hist-tabs" id="hg-hist-tabs">
          <button class="hg-hist-tab active" data-tab="all" type="button">全部</button>
          <button class="hg-hist-tab" data-tab="cloud" type="button">云端同步</button>
          <button class="hg-hist-tab" data-tab="local" type="button">本机记录</button>
        </div>
        <input class="hg-hist-search" id="hg-hist-search" type="search" placeholder="搜索剧名..." autocomplete="off" />
      </div>
      <div class="hg-hist-list" id="hg-hist-list"></div>
    </div>
  `;

  modal.addEventListener("click", (e) => {
    if (e.target === modal || e.target.closest("#hg-hist-close")) {
      toggleHistoryModal(false);
    }
  });
  modal.querySelector("#hg-hist-refresh").addEventListener("click", () => {
    refreshCloudWatchHistory(true);
  });
  modal.querySelector("#hg-hist-clear-local").addEventListener("click", () => {
    const btn = modal.querySelector("#hg-hist-clear-local");
    const now = Date.now();
    if (now > historyDrawer.confirmClearUntil) {
      historyDrawer.confirmClearUntil = now + 3500;
      if (btn) {
        btn.textContent = "确认清空?";
        btn.classList.add("is-danger");
      }
      setTimeout(() => {
        if (Date.now() > historyDrawer.confirmClearUntil && btn) {
          btn.textContent = "清空本机";
          btn.classList.remove("is-danger");
        }
      }, 3600);
      return;
    }
    historyDrawer.confirmClearUntil = 0;
    if (btn) {
      btn.textContent = "清空本机";
      btn.classList.remove("is-danger");
    }
    clearLocalSeriesProgress();
    renderHistoryList();
    showToast("已清空本机播放记录");
  });
  modal.querySelectorAll("#hg-hist-tabs .hg-hist-tab").forEach((tabBtn) => {
    tabBtn.addEventListener("click", () => {
      const nextTab = tabBtn.getAttribute("data-tab") || "all";
      if (historyDrawer.tab === nextTab) return;
      historyDrawer.tab = nextTab;
      modal.querySelectorAll("#hg-hist-tabs .hg-hist-tab").forEach((b) => {
        b.classList.toggle("active", b === tabBtn);
      });
      renderHistoryList();
    });
  });
  modal.querySelector("#hg-hist-search").addEventListener("input", (e) => {
    historyDrawer.query = e.target.value || "";
    renderHistoryList();
  });

  document.body.appendChild(modal);
  return modal;
}

export async function refreshCloudWatchHistory(showFeedback = false) {
  const seq = ++historyDrawer.fetchSeq;
  historyDrawer.loading = true;
  historyDrawer.cloudError = "";
  renderHistoryHeaderStatus();
  try {
    const snap = await invoke("get_cloud_watch_history");
    if (seq !== historyDrawer.fetchSeq) return;
    historyDrawer.signedIn = !!snap?.signed_in;
    historyDrawer.cloudItems = Array.isArray(snap?.items) ? snap.items : [];
    historyDrawer.cloudWarning = typeof snap?.warning === "string" ? snap.warning : "";
    if (showFeedback) {
      showToast(
        historyDrawer.signedIn ? `已刷新 ${historyDrawer.cloudItems.length} 条云端记录` : "未登录红果账号，仅展示本机记录"
      );
    }
  } catch (err) {
    if (seq !== historyDrawer.fetchSeq) return;
    const msg = typeof err === "string" ? err : err?.message || "云端记录加载失败";
    historyDrawer.cloudError = msg;
    if (showFeedback) showToast(`刷新云端记录失败：${msg}`);
  } finally {
    if (seq === historyDrawer.fetchSeq) {
      historyDrawer.loading = false;
      renderHistoryList();
    }
  }
}

export function renderHistoryHeaderStatus() {
  const sub = document.getElementById("hg-hist-sub");
  const refreshBtn = document.getElementById("hg-hist-refresh");
  if (refreshBtn) {
    refreshBtn.classList.toggle("is-spinning", !!historyDrawer.loading);
  }
  if (!sub) return;
  sub.className = "hg-hist-sub";
  if (historyDrawer.loading) {
    sub.textContent = "正在同步红果云端观看记录...";
  } else if (historyDrawer.cloudError) {
    sub.classList.add("is-warn");
    sub.textContent = `云端同步暂不可用：${historyDrawer.cloudError}`;
  } else if (historyDrawer.signedIn === false) {
    sub.textContent = "仅本机记录 · 登录红果账号可与手机 App 自动同步";
  } else if (historyDrawer.signedIn === true) {
    if (historyDrawer.cloudWarning) {
      sub.classList.add("is-warn");
      sub.textContent = historyDrawer.cloudWarning;
    } else {
      sub.classList.add("is-cloud");
      sub.textContent = `已同步红果账号云端记录（${historyDrawer.cloudItems.length} 部）`;
    }
  } else {
    sub.textContent = "本机与云端观看进度自动合并";
  }
}

export async function deleteHistoryEntry(item) {
  const sid = item.series_id;
  const shouldDeleteCloud = historyDrawer.tab !== "local" && item.inCloud;
  const prevCloudItems = historyDrawer.cloudItems.slice();

  if (item.inLocal || historyDrawer.tab !== "cloud") {
    removeLocalSeriesProgress(sid);
  }

  if (!shouldDeleteCloud) {
    renderHistoryList();
    showToast("已移除本机播放记录");
    return;
  }

  // Optimistic removal from cloud list
  historyDrawer.cloudItems = historyDrawer.cloudItems.filter((r) => String(r.series_id) !== sid);
  renderHistoryList();

  try {
    const res = await invoke("delete_cloud_watch_history", { seriesIds: [sid] });
    if (!res?.ok) {
      historyDrawer.cloudItems = Array.isArray(res?.items) && res.items.length ? res.items : prevCloudItems;
      renderHistoryList();
      showToast(res?.error || "删除云端播放记录失败");
      return;
    }
    if (Array.isArray(res.items)) {
      historyDrawer.cloudItems = res.items;
      renderHistoryList();
    }
  } catch (err) {
    historyDrawer.cloudItems = prevCloudItems;
    renderHistoryList();
    const msg = typeof err === "string" ? err : err?.message || "删除云端播放记录失败";
    showToast(msg);
  }
}

export function renderHistoryList() {
  renderHistoryHeaderStatus();
  const listEl = document.getElementById("hg-hist-list");
  const countEl = document.getElementById("hg-hist-count");
  if (!listEl) return;

  const items = buildVisibleHistoryItems();
  if (countEl) countEl.textContent = String(items.length);

  listEl.innerHTML = "";
  if (!items.length) {
    const empty = document.createElement("div");
    empty.className = "hg-hist-empty";
    const title = document.createElement("div");
    title.className = "hg-hist-empty-title";
    const desc = document.createElement("div");

    if (historyDrawer.query.trim()) {
      title.textContent = "未找到匹配的播放记录";
      desc.textContent = "试试更换剧名关键词或切换筛选标签";
    } else if (historyDrawer.tab === "cloud" && historyDrawer.signedIn === false) {
      title.textContent = "尚未登录红果账号";
      desc.textContent = "在官网右上角登录后，即可在此查看并同步手机 App 观看记录";
    } else if (historyDrawer.tab === "cloud" && historyDrawer.loading) {
      title.textContent = "正在读取云端记录...";
      desc.textContent = "请稍候";
    } else {
      title.textContent = "暂无播放记录";
      desc.textContent = "点开任意短剧播放后，会自动记录集数与观看进度";
    }
    empty.appendChild(title);
    empty.appendChild(desc);
    listEl.appendChild(empty);
    return;
  }

  const frag = document.createDocumentFragment();
  for (const item of items) {
    const row = document.createElement("div");
    const isCurrent = fullPlayer.open && String(fullPlayer.seriesId) === item.series_id;
    row.className = "hg-hist-item" + (isCurrent ? " is-playing" : "");

    const displayTitle = item.series_title || `短剧 ${item.series_id}`;
    const coverBox = document.createElement("div");
    coverBox.className = "hg-hist-cover";
    const fallbackChar = displayTitle.slice(0, 1) || "剧";
    if (item.cover && /^https?:\/\//i.test(item.cover)) {
      const img = document.createElement("img");
      img.src = item.cover;
      img.alt = "";
      img.loading = "lazy";
      img.referrerPolicy = "no-referrer";
      img.onerror = () => {
        coverBox.textContent = fallbackChar;
      };
      coverBox.appendChild(img);
    } else {
      coverBox.textContent = fallbackChar;
    }

    const info = document.createElement("div");
    info.className = "hg-hist-info";

    const nameEl = document.createElement("div");
    nameEl.className = "hg-hist-name";
    nameEl.textContent = displayTitle;
    nameEl.title = displayTitle;
    info.appendChild(nameEl);

    const progEl = document.createElement("div");
    progEl.className = "hg-hist-progress";
    const epText = item.total > 0 ? `第 ${item.vid_index} / ${item.total} 集` : `看到第 ${item.vid_index} 集`;
    const timeText = formatClockSec(item.current_time);
    progEl.textContent = timeText ? `${epText} · ${timeText}` : epText;
    info.appendChild(progEl);

    if (item.duration > 0 && item.current_time > 0) {
      const bar = document.createElement("div");
      bar.className = "hg-hist-bar";
      const fill = document.createElement("div");
      fill.className = "hg-hist-bar-fill";
      const pct = Math.max(4, Math.min(100, Math.round((item.current_time / item.duration) * 100)));
      fill.style.width = `${pct}%`;
      bar.appendChild(fill);
      info.appendChild(bar);
    }

    const meta = document.createElement("div");
    meta.className = "hg-hist-meta";
    if (isCurrent) {
      const nowBadge = document.createElement("span");
      nowBadge.className = "hg-hist-badge is-now";
      nowBadge.textContent = "播放中";
      meta.appendChild(nowBadge);
    }
    const badge = document.createElement("span");
    if (item.inCloud && item.inLocal) {
      badge.className = "hg-hist-badge is-both";
      badge.textContent = "已同步";
    } else if (item.inCloud) {
      badge.className = "hg-hist-badge is-cloud";
      badge.textContent = "云端";
    } else {
      badge.className = "hg-hist-badge";
      badge.textContent = "本机";
    }
    meta.appendChild(badge);
    const timeAgo = formatRelativeTs(item.updated_at);
    if (timeAgo) {
      const tsEl = document.createElement("span");
      tsEl.className = "hg-hist-time";
      tsEl.textContent = timeAgo;
      meta.appendChild(tsEl);
    }
    info.appendChild(meta);

    const actions = document.createElement("div");
    actions.className = "hg-hist-row-actions";
    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "hg-hist-del";
    delBtn.title = historyDrawer.tab !== "local" && item.inCloud ? "删除此条记录（同步移除云端历史）" : "删除此条本机记录";
    delBtn.innerHTML =
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/></svg>';
    delBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      deleteHistoryEntry(item);
    });
    actions.appendChild(delBtn);

    row.appendChild(coverBox);
    row.appendChild(info);
    row.appendChild(actions);

    row.addEventListener("click", () => {
      toggleHistoryModal(false);
      openFullPlayer(item.series_id, {
        vid: item.vid,
        vidIndex: item.vid_index,
        time: item.current_time,
      });
    });

    frag.appendChild(row);
  }
  listEl.appendChild(frag);
}

export function toggleHistoryModal(forceState) {
  const modal = ensureHistoryModal();
  if (!modal) return;
  const nextOpen = typeof forceState === "boolean" ? forceState : !historyDrawer.open;
  historyDrawer.open = nextOpen;
  modal.classList.toggle("open", nextOpen);
  if (nextOpen) {
    if (fullPlayer.open) {
      const video = document.getElementById("hg-native-video");
      const ep = fullPlayer.episodes[fullPlayer.currentIndex];
      if (video && ep && fullPlayer.seriesId && Number.isFinite(video.currentTime) && video.currentTime > 1) {
        saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, video.currentTime, {
          duration: video.duration,
        });
      }
    }
    renderHistoryList();
    refreshCloudWatchHistory(false);
  }
}

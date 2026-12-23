(() => {
  if (window.__HONGGUO_DESKTOP_INJECTED__) return;
  window.__HONGGUO_DESKTOP_INJECTED__ = true;

  const IS_MAC = /Mac|iPhone|iPad/i.test(navigator.platform || navigator.userAgent);
  const PURIFY_KEY = "hg_desktop_purify_v1";
  const PREFERRED_DEF_KEY = "hg_desktop_preferred_def_v1";
  const HG_SESSION_DEF_KEY = "hg_pc_playback_definition_v1";
  const VALID_DEFS = new Set(["360p", "480p", "720p", "1080p"]);
  const SPEEDS = [0.75, 1, 1.25, 1.5, 2, 3];

  // 红果网页端仅用 sessionStorage 记忆画质且默认 720p；
  // 在页面脚本运行前将持久化偏好（默认 1080p，未登录时网页端会自动回退到 720p）写入 sessionStorage
  try {
    const savedDef = (localStorage.getItem(PREFERRED_DEF_KEY) || "1080p").toLowerCase();
    if (!sessionStorage.getItem(HG_SESSION_DEF_KEY) && VALID_DEFS.has(savedDef)) {
      sessionStorage.setItem(HG_SESSION_DEF_KEY, savedDef);
    }
    const origSetItem = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key, value) {
      if (this === window.sessionStorage && key === HG_SESSION_DEF_KEY) {
        const normalized = String(value || "").trim().toLowerCase();
        if (VALID_DEFS.has(normalized)) {
          try {
            origSetItem.call(window.localStorage, PREFERRED_DEF_KEY, normalized);
          } catch (_) {}
        }
      }
      return origSetItem.call(this, key, value);
    };
  } catch (_) {}

  function safeGetStorage(key, fallback = null) {
    try {
      const v = localStorage.getItem(key);
      return v === null ? fallback : v;
    } catch (_) {
      return fallback;
    }
  }

  const desktopState = {
    always_on_top: false,
    mini_mode: false,
    mini_landscape: false,
    mini_autohide: true,
    purify: safeGetStorage(PURIFY_KEY) !== "0",
  };

  function invoke(cmd, args) {
    const tauriInvoke =
      window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke;
    if (typeof tauriInvoke !== "function") {
      return Promise.reject(new Error("Tauri IPC unavailable"));
    }
    return tauriInvoke(cmd, args);
  }

  function injectStyles() {
    if (document.getElementById("hg-desktop-style")) return;
    const style = document.createElement("style");
    style.id = "hg-desktop-style";
    style.textContent = `
      /* macOS 沉浸式标题栏：给红绿灯留出空间 */
      html.hg-macos header[class*="pc-container-"] {
        padding-left: 78px !important;
      }

      /* 净化模式：隐藏下载 App 引导浮层、顶栏下载入口与悬浮二维码 */
      html.hg-purify header [class*="pc-download-"],
      html.hg-purify header a[href="/download"],
      html.hg-purify [class*="pc-guide-box-"],
      html.hg-purify #desktop-download-popover,
      html.hg-purify [aria-label="扫码下载红果短剧App"],
      html.hg-purify [aria-label="下载红果短剧App"],
      html.hg-purify button[class*="pc-hero-download-"],
      html.hg-purify button[class*="pc-hero-btn-download-"] {
        display: none !important;
      }

      /* 9:16 迷你小窗模式优化 */
      html.hg-mini-mode nav[data-desktop-quick-actions="true"] {
        display: none !important;
      }
      html.hg-mini-mode footer[class*="pc-container-"] {
        display: none !important;
      }

      /* 精致深色滚动条 */
      ::-webkit-scrollbar {
        width: 7px;
        height: 7px;
      }
      ::-webkit-scrollbar-track {
        background: transparent;
      }
      ::-webkit-scrollbar-thumb {
        background: rgba(255, 255, 255, 0.22);
        border-radius: 999px;
      }
      ::-webkit-scrollbar-thumb:hover {
        background: rgba(255, 255, 255, 0.38);
      }

      /* 轻量全集硬解播放浮层 */
      #hg-full-player-overlay {
        position: fixed;
        inset: 0;
        z-index: 2147483630;
        display: none;
        flex-direction: column;
        background: #0a0a0d;
        color: #f3f4f6;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      }
      #hg-full-player-overlay.open {
        display: flex;
      }
      .hg-fp-header {
        height: 44px;
        flex: 0 0 44px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 0 14px;
        background: rgba(18, 18, 22, 0.92);
        border-bottom: 1px solid rgba(255, 255, 255, 0.08);
        user-select: none;
      }
      html.hg-macos .hg-fp-header {
        padding-left: 84px;
      }
      .hg-fp-footer {
        flex: 0 0 auto;
        display: flex;
        flex-direction: column;
        gap: 6px;
        padding: 6px 14px 10px;
        background: rgba(18, 18, 22, 0.96);
        border-top: 1px solid rgba(255, 255, 255, 0.08);
        user-select: none;
      }
      .hg-fp-seek-row {
        display: flex;
        align-items: center;
        gap: 10px;
      }
      .hg-fp-time {
        font-size: 11px;
        color: #cbd5e1;
        font-variant-numeric: tabular-nums;
        min-width: 38px;
        text-align: center;
        flex: 0 0 auto;
      }
      .hg-fp-seek-track {
        position: relative;
        flex: 1;
        height: 16px;
        display: flex;
        align-items: center;
        cursor: pointer;
        touch-action: none;
      }
      .hg-fp-seek-bg {
        position: relative;
        width: 100%;
        height: 4px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.2);
        transition: height 0.14s ease;
      }
      .hg-fp-seek-track:hover .hg-fp-seek-bg,
      .hg-fp-seek-track.dragging .hg-fp-seek-bg {
        height: 6px;
      }
      .hg-fp-seek-buf {
        position: absolute;
        left: 0;
        top: 0;
        bottom: 0;
        width: 0%;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.3);
      }
      .hg-fp-seek-fill {
        position: absolute;
        left: 0;
        top: 0;
        bottom: 0;
        width: 0%;
        border-radius: 999px;
        background: #ff3b5c;
      }
      .hg-fp-seek-thumb {
        position: absolute;
        top: 50%;
        left: 0%;
        width: 12px;
        height: 12px;
        margin-left: -6px;
        border-radius: 50%;
        background: #fff;
        box-shadow: 0 1px 4px rgba(0, 0, 0, 0.6);
        transform: translateY(-50%) scale(0);
        transition: transform 0.14s ease;
        pointer-events: none;
      }
      .hg-fp-seek-track:hover .hg-fp-seek-thumb,
      .hg-fp-seek-track.dragging .hg-fp-seek-thumb {
        transform: translateY(-50%) scale(1);
      }
      .hg-fp-seek-tip {
        position: absolute;
        bottom: calc(100% + 6px);
        left: 0;
        transform: translateX(-50%);
        padding: 3px 7px;
        border-radius: 6px;
        background: rgba(16, 16, 22, 0.94);
        border: 1px solid rgba(255, 255, 255, 0.16);
        color: #f8fafc;
        font-size: 11px;
        font-variant-numeric: tabular-nums;
        line-height: 1.2;
        white-space: nowrap;
        pointer-events: none;
        opacity: 0;
        transition: opacity 0.12s ease;
        z-index: 30;
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.5);
      }
      .hg-fp-seek-track:hover .hg-fp-seek-tip.ready,
      .hg-fp-seek-track.dragging .hg-fp-seek-tip.ready {
        opacity: 1;
      }
      .hg-fp-ctrl-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }
      .hg-fp-footer-left,
      .hg-fp-footer-right {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      .hg-fp-btn.hg-fp-icon-btn {
        width: 32px;
        height: 30px;
        padding: 0;
        justify-content: center;
      }
      .hg-fp-btn.hg-fp-icon-btn svg {
        width: 16px;
        height: 16px;
        display: block;
        flex: 0 0 auto;
      }
      .hg-fp-vol-wrap {
        position: relative;
        display: inline-flex;
        align-items: center;
      }
      .hg-fp-vol-popover {
        position: absolute;
        bottom: 100%;
        left: 50%;
        transform: translateX(-50%);
        padding-bottom: 8px;
        display: none;
        z-index: 45;
      }
      .hg-fp-vol-wrap:hover .hg-fp-vol-popover,
      .hg-fp-vol-wrap.dragging .hg-fp-vol-popover {
        display: block;
      }
      .hg-fp-vol-card {
        width: 36px;
        padding: 8px 0 9px;
        border-radius: 10px;
        background: rgba(18, 18, 24, 0.95);
        backdrop-filter: blur(16px);
        -webkit-backdrop-filter: blur(16px);
        border: 1px solid rgba(255, 255, 255, 0.16);
        box-shadow: 0 10px 24px rgba(0, 0, 0, 0.65);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 7px;
      }
      .hg-fp-vol-pct {
        font-size: 10px;
        color: #e2e8f0;
        font-variant-numeric: tabular-nums;
        line-height: 1;
      }
      .hg-fp-vol-track {
        position: relative;
        width: 18px;
        height: 80px;
        display: flex;
        justify-content: center;
        cursor: pointer;
        touch-action: none;
      }
      .hg-fp-vol-rail {
        position: relative;
        width: 4px;
        height: 100%;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.24);
      }
      .hg-fp-vol-fill {
        position: absolute;
        left: 0;
        right: 0;
        bottom: 0;
        height: 0%;
        border-radius: 999px;
        background: #ff3b5c;
      }
      .hg-fp-vol-thumb {
        position: absolute;
        left: 50%;
        bottom: 0%;
        width: 10px;
        height: 10px;
        border-radius: 50%;
        background: #fff;
        box-shadow: 0 1px 4px rgba(0, 0, 0, 0.6);
        transform: translate(-50%, 50%);
        pointer-events: none;
      }
      .hg-fp-meta {
        display: flex;
        align-items: center;
        gap: 8px;
        min-width: 0;
        flex: 1;
      }
      .hg-fp-title {
        font-size: 14px;
        font-weight: 600;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .hg-fp-ep-tag,
      .hg-fp-codec-tag {
        flex: 0 0 auto;
        font-size: 11px;
        padding: 2px 8px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.09);
        color: #d1d5db;
      }
      .hg-fp-codec-tag {
        background: rgba(255, 59, 92, 0.18);
        color: #ff8fa3;
      }
      .hg-fp-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex: 0 0 auto;
      }
      .hg-fp-btn {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.12);
        background: rgba(255, 255, 255, 0.06);
        color: #e5e7eb;
        height: 28px;
        padding: 0 10px;
        border-radius: 999px;
        font-size: 12px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 4px;
        transition: background 0.15s ease, border-color 0.15s ease;
      }
      .hg-fp-btn:hover {
        background: rgba(255, 255, 255, 0.14);
        color: #fff;
      }
      .hg-fp-btn.is-on {
        background: rgba(255, 59, 92, 0.85);
        border-color: rgba(255, 59, 92, 0.9);
        color: #fff;
      }
      @keyframes hg-reaction-pop {
        0% { transform: scale(1); }
        40% { transform: scale(1.28); }
        75% { transform: scale(0.94); }
        100% { transform: scale(1); }
      }
      .hg-fp-btn.hg-fp-reaction-btn {
        font-size: 12px !important;
        line-height: 1 !important;
        font-weight: 500 !important;
        height: 28px;
        padding: 0 10px;
        gap: 4px;
        transition: background 0.14s ease, border-color 0.14s ease, color 0.14s ease;
      }
      .hg-fp-btn.hg-fp-reaction-btn .hg-fp-reaction-label {
        font-size: 12px !important;
        line-height: 1 !important;
        font-weight: 500 !important;
        color: inherit !important;
      }
      .hg-fp-btn.hg-fp-reaction-btn svg {
        width: 14px;
        height: 14px;
        display: block;
        flex: 0 0 auto;
        transition: transform 0.14s ease;
      }
      .hg-fp-btn.hg-fp-reaction-btn:active svg {
        transform: scale(0.86);
      }
      .hg-fp-btn.is-liked svg,
      .hg-fp-btn.is-favorited svg {
        animation: hg-reaction-pop 0.28s cubic-bezier(0.22, 1, 0.36, 1);
      }
      .hg-fp-btn.is-liked {
        background: rgba(255, 59, 92, 0.22);
        border-color: rgba(255, 77, 106, 0.68);
        color: #ff8fa3;
      }
      .hg-fp-btn.is-liked:hover:not(:disabled) {
        background: rgba(255, 59, 92, 0.32);
        color: #ffb3c1;
      }
      .hg-fp-btn.is-liked svg {
        color: #ff4d6a;
      }
      .hg-fp-btn.is-favorited {
        background: rgba(245, 158, 11, 0.2);
        border-color: rgba(251, 191, 36, 0.62);
        color: #fde68a;
      }
      .hg-fp-btn.is-favorited:hover:not(:disabled) {
        background: rgba(245, 158, 11, 0.3);
        color: #fef3c7;
      }
      .hg-fp-btn.is-favorited svg {
        color: #fbbf24;
      }
      @media (max-width: 820px) {
        .hg-fp-btn.hg-fp-reaction-btn .hg-fp-reaction-label {
          display: none;
        }
        .hg-fp-btn.hg-fp-reaction-btn {
          width: 30px;
          padding: 0;
          justify-content: center;
        }
      }
      .hg-fp-quality-wrap {
        position: relative;
        display: inline-flex;
      }
      .hg-fp-quality-menu {
        position: absolute;
        bottom: calc(100% + 8px);
        top: auto;
        right: 0;
        min-width: 152px;
        padding: 5px;
        border-radius: 12px;
        background: rgba(22, 22, 28, 0.96);
        border: 1px solid rgba(255, 255, 255, 0.14);
        box-shadow: 0 -10px 32px rgba(0, 0, 0, 0.55);
        backdrop-filter: blur(14px);
        -webkit-backdrop-filter: blur(14px);
        display: none;
        flex-direction: column;
        gap: 2px;
        z-index: 20;
      }
      .hg-fp-quality-menu.open {
        display: flex;
      }
      .hg-fp-quality-item {
        appearance: none;
        border: none;
        background: transparent;
        color: #e5e7eb;
        padding: 7px 10px;
        border-radius: 8px;
        font-size: 12px;
        text-align: left;
        cursor: pointer;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        white-space: nowrap;
      }
      .hg-fp-quality-item:hover {
        background: rgba(255, 255, 255, 0.11);
        color: #fff;
      }
      .hg-fp-quality-item.active {
        background: rgba(255, 59, 92, 0.22);
        color: #ff8fa3;
        font-weight: 600;
      }
      .hg-fp-quality-sub {
        font-size: 11px;
        opacity: 0.72;
      }
      .hg-fp-body {
        position: relative;
        flex: 1 1 auto;
        min-height: 0;
        display: flex;
        overflow: hidden;
      }
      .hg-fp-stage {
        position: relative;
        flex: 1 1 auto;
        min-width: 0;
        background: #000;
        display: flex;
        align-items: center;
        justify-content: center;
      }
      #hg-native-video {
        width: 100%;
        height: 100%;
        object-fit: contain;
        background: #000;
        outline: none;
      }
      .hg-fp-danmaku {
        position: absolute;
        inset: 0;
        z-index: 3;
        pointer-events: none;
        overflow: hidden;
        contain: layout style;
      }
      html.hg-mini-mode .hg-fp-danmaku {
        display: none;
      }
      .hg-fp-dm-item {
        position: absolute;
        top: 0;
        left: 0;
        white-space: nowrap;
        line-height: 1.25;
        font-family: "PingFang SC", "Microsoft YaHei", "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif;
        font-weight: 600;
        color: #fff;
        text-shadow: 0 1px 3px rgba(0, 0, 0, 0.92), 1px 0 2px rgba(0, 0, 0, 0.85), -1px 0 2px rgba(0, 0, 0, 0.85);
        will-change: transform;
        user-select: none;
      }
      .hg-fp-danmaku.is-static .hg-fp-dm-item {
        max-width: calc(100% - 24px);
        overflow: hidden;
        text-overflow: ellipsis;
        will-change: auto;
      }
      .hg-dm-emoji {
        display: inline-block;
        width: calc(16em / 14);
        height: calc(16em / 14);
        margin: 0 1px;
        vertical-align: calc(-3em / 14);
        line-height: calc(16 / 14);
        text-align: center;
        overflow: hidden;
      }
      .hg-dm-emoji img {
        display: none;
        width: 100%;
        height: 100%;
        vertical-align: top;
      }
      .hg-dm-emoji.loaded img {
        display: block;
      }
      .hg-dm-emoji.loaded .hg-dm-emoji-fallback {
        display: none;
      }
      .hg-fp-dm-wrap {
        position: relative;
        display: inline-flex;
        align-items: center;
        gap: 3px;
      }
      .hg-fp-dm-popover {
        position: absolute;
        bottom: calc(100% + 10px);
        left: 0;
        width: 288px;
        max-height: min(440px, calc(100vh - 140px));
        overflow-y: auto;
        overflow-x: hidden;
        overscroll-behavior: contain;
        padding: 12px 14px;
        border-radius: 12px;
        background: rgba(20, 20, 26, 0.96);
        border: 1px solid rgba(255, 255, 255, 0.14);
        box-shadow: 0 -10px 32px rgba(0, 0, 0, 0.6);
        backdrop-filter: blur(16px);
        -webkit-backdrop-filter: blur(16px);
        display: none;
        flex-direction: column;
        gap: 9px;
        z-index: 40;
        color: #f3f4f6;
        font-size: 12px !important;
        line-height: 1.4 !important;
        user-select: none;
        box-sizing: border-box;
      }
      .hg-fp-dm-popover.open {
        display: flex;
      }
      .hg-fp-dm-popover label,
      .hg-fp-dm-popover span,
      .hg-fp-dm-popover output,
      .hg-fp-dm-popover select,
      .hg-fp-dm-popover textarea,
      .hg-fp-dm-popover button {
        font-size: 12px !important;
        line-height: 1.4 !important;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif !important;
      }
      .hg-fp-dm-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .hg-fp-dm-head strong {
        font-size: 13px !important;
        font-weight: 600;
        color: #fff;
      }
      .hg-fp-dm-close {
        appearance: none;
        border: none;
        background: rgba(255, 255, 255, 0.08);
        color: #d1d5db;
        width: 24px;
        height: 24px;
        border-radius: 999px;
        cursor: pointer;
        font-size: 12px !important;
        display: inline-flex;
        align-items: center;
        justify-content: center;
      }
      .hg-fp-dm-close:hover {
        background: rgba(255, 255, 255, 0.18);
        color: #fff;
      }
      .hg-fp-dm-status-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 6px 9px;
        border-radius: 8px;
        background: rgba(255, 255, 255, 0.05);
        color: #cbd5e1;
      }
      .hg-fp-dm-status-row span {
        font-size: 11px !important;
        line-height: 1.4 !important;
        min-width: 0;
        word-break: break-word;
      }
      .hg-fp-dm-status-row.is-error {
        background: rgba(255, 59, 92, 0.14);
        color: #fda4af;
      }
      .hg-fp-dm-retry-btn {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.16);
        background: rgba(255, 255, 255, 0.08);
        color: #fff;
        height: 22px;
        padding: 0 8px;
        border-radius: 6px;
        font-size: 11px !important;
        cursor: pointer;
        flex: 0 0 auto;
      }
      .hg-fp-dm-retry-btn:hover {
        background: rgba(255, 59, 92, 0.78);
        border-color: rgba(255, 59, 92, 0.9);
      }
      .hg-fp-dm-section {
        display: flex;
        flex-direction: column;
        gap: 7px;
        padding-top: 8px;
        border-top: 1px solid rgba(255, 255, 255, 0.08);
      }
      .hg-fp-dm-range {
        display: flex;
        flex-direction: column;
        gap: 3px;
      }
      .hg-fp-dm-range-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        color: #e2e8f0;
      }
      .hg-fp-dm-range-head output {
        color: #94a3b8;
        font-variant-numeric: tabular-nums;
      }
      .hg-fp-dm-range input[type="range"] {
        width: 100%;
        height: 16px;
        margin: 0;
        accent-color: #ff3b5c;
        cursor: pointer;
      }
      .hg-fp-dm-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        color: #e2e8f0;
      }
      .hg-fp-dm-row select {
        min-width: 114px;
        height: 26px;
        padding: 2px 8px;
        border-radius: 7px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.08);
        color: #f8fafc;
        outline: none;
        cursor: pointer;
      }
      .hg-fp-dm-row select option {
        background: #18181f;
        color: #f8fafc;
      }
      .hg-fp-dm-check {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        color: #e2e8f0;
        cursor: pointer;
      }
      .hg-fp-dm-check input[type="checkbox"] {
        width: 14px;
        height: 14px;
        accent-color: #ff3b5c;
        cursor: pointer;
      }
      .hg-fp-dm-textarea {
        width: 100%;
        min-height: 48px;
        resize: vertical;
        padding: 6px 8px;
        border-radius: 7px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.06);
        color: #f8fafc;
        outline: none;
        box-sizing: border-box;
      }
      .hg-fp-dm-textarea:focus {
        border-color: rgba(255, 59, 92, 0.7);
      }
      .hg-fp-dm-actions {
        display: flex;
        justify-content: flex-end;
        padding-top: 6px;
        border-top: 1px solid rgba(255, 255, 255, 0.08);
      }
      .hg-fp-status {
        position: absolute;
        inset: 0;
        display: none;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 10px;
        padding: 20px;
        background: rgba(10, 10, 13, 0.78);
        text-align: center;
        font-size: 13px;
        color: #e5e7eb;
      }
      .hg-fp-status.show {
        display: flex;
      }
      .hg-fp-spinner {
        width: 26px;
        height: 26px;
        border-radius: 50%;
        border: 2.5px solid rgba(255, 255, 255, 0.18);
        border-top-color: #ff3b5c;
        animation: hgSpin 0.8s linear infinite;
      }
      @keyframes hgSpin {
        to { transform: rotate(360deg); }
      }
      .hg-fp-drawer {
        width: 296px;
        flex: 0 0 296px;
        background: #131318;
        border-left: 1px solid rgba(255, 255, 255, 0.08);
        display: flex;
        flex-direction: column;
        min-height: 0;
      }
      .hg-fp-drawer.collapsed {
        display: none;
      }
      .hg-fp-drawer-head {
        padding: 12px 14px;
        font-size: 13px;
        font-weight: 600;
        display: flex;
        align-items: center;
        justify-content: space-between;
        border-bottom: 1px solid rgba(255, 255, 255, 0.06);
      }
      .hg-fp-grid {
        flex: 1 1 auto;
        overflow-y: auto;
        padding: 12px;
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: 8px;
        align-content: start;
      }
      .hg-ep-item {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.08);
        background: rgba(255, 255, 255, 0.05);
        color: #e5e7eb;
        height: 36px;
        border-radius: 8px;
        font-size: 13px;
        font-weight: 500;
        cursor: pointer;
        transition: background 0.15s ease, border-color 0.15s ease;
      }
      .hg-ep-item:hover {
        background: rgba(255, 255, 255, 0.14);
        color: #fff;
      }
      .hg-ep-item.active {
        background: #ff3b5c;
        border-color: #ff3b5c;
        color: #fff;
        font-weight: 600;
      }
      .hg-fp-btn {
        flex: 0 0 auto;
        white-space: nowrap;
      }
      #hg-fp-close {
        position: absolute;
        top: 12px;
        left: 12px;
        z-index: 12;
        width: 34px;
        height: 34px;
        padding: 0;
        justify-content: center;
        background: rgba(18, 18, 22, 0.62);
        backdrop-filter: blur(10px);
        -webkit-backdrop-filter: blur(10px);
        border: 1px solid rgba(255, 255, 255, 0.16);
      }
      #hg-fp-close:hover {
        background: rgba(255, 255, 255, 0.18);
      }
      #hg-fp-close svg {
        width: 18px;
        height: 18px;
        display: block;
      }
      #hg-fp-mini-placeholder {
        position: absolute;
        inset: 0;
        z-index: 5;
        background: #000;
        display: none;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 14px;
        color: #cbd5e1;
        font-size: 14px;
        text-align: center;
      }
      html.hg-mini-mode #hg-fp-mini-placeholder {
        display: flex;
      }
      html.hg-mini-mode #hg-native-video {
        visibility: hidden;
      }
      #hg-fp-mini-placeholder .hg-mini-ph-icon {
        font-size: 32px;
        opacity: 0.85;
      }
      #hg-fp-mini-placeholder .hg-mini-ph-sub {
        font-size: 12px;
        color: #94a3b8;
      }

      /* 推荐页左上角常驻轻提示（位于左侧黑色留白区，不遮挡画面） */
      #hg-recommend-hint {
        position: fixed;
        top: 68px;
        left: 16px;
        z-index: 2147483635;
        display: none;
        align-items: center;
        gap: 8px;
        padding: 6px 12px;
        border-radius: 999px;
        background: rgba(18, 18, 22, 0.72);
        border: 1px solid rgba(255, 255, 255, 0.14);
        box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        color: rgba(255, 255, 255, 0.82);
        font-size: 12px;
        line-height: 1;
        opacity: 0.78;
        user-select: none;
        transition: opacity 0.18s ease, background 0.18s ease, border-color 0.18s ease;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      }
      #hg-recommend-hint.show {
        display: inline-flex;
      }
      #hg-recommend-hint:hover {
        opacity: 1;
        background: rgba(24, 24, 30, 0.92);
        border-color: rgba(255, 255, 255, 0.24);
      }
      html.hg-fullplay-open #hg-recommend-hint,
      html.hg-mini-mode #hg-recommend-hint {
        display: none !important;
      }
      #hg-recommend-hint .hg-hint-action {
        appearance: none;
        border: none;
        background: transparent;
        color: inherit;
        padding: 0;
        margin: 0;
        display: inline-flex;
        align-items: center;
        gap: 5px;
        font-size: 12px;
        line-height: 1;
        cursor: pointer;
      }
      #hg-recommend-hint .hg-hint-action:hover {
        color: #fff;
      }
      #hg-recommend-hint .hg-hint-sep {
        width: 1px;
        height: 11px;
        background: rgba(255, 255, 255, 0.18);
      }
      #hg-recommend-hint kbd {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 18px;
        height: 18px;
        padding: 0 5px;
        border-radius: 5px;
        background: rgba(255, 255, 255, 0.12);
        border: 1px solid rgba(255, 255, 255, 0.2);
        color: #fff;
        font-size: 11px;
        font-weight: 600;
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      }

      /* 轻量 Toast 提示 */
      #hg-desktop-toast {
        position: fixed;
        top: 52px;
        left: 50%;
        transform: translateX(-50%) translateY(-8px);
        z-index: 2147483645;
        padding: 8px 16px;
        border-radius: 999px;
        background: rgba(16, 16, 20, 0.88);
        color: #fff;
        font-size: 13px;
        font-weight: 500;
        border: 1px solid rgba(255, 255, 255, 0.14);
        box-shadow: 0 10px 28px rgba(0, 0, 0, 0.4);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        opacity: 0;
        pointer-events: none;
        transition: opacity 0.18s ease, transform 0.18s ease;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
      }
      #hg-desktop-toast.show {
        opacity: 1;
        transform: translateX(-50%) translateY(0);
      }

      /* 快捷键帮助浮层 */
      #hg-shortcut-modal {
        position: fixed;
        inset: 0;
        z-index: 2147483646;
        display: none;
        align-items: center;
        justify-content: center;
        background: rgba(0, 0, 0, 0.56);
        backdrop-filter: blur(6px);
        -webkit-backdrop-filter: blur(6px);
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif !important;
        font-size: 12px !important;
        line-height: 1.4 !important;
      }
      #hg-shortcut-modal.open {
        display: flex;
      }
      #hg-shortcut-modal .hg-modal-card {
        width: min(440px, calc(100vw - 32px));
        max-height: calc(100vh - 48px);
        overflow-y: auto;
        box-sizing: border-box;
        background: #17171c;
        color: #f3f4f6;
        border-radius: 14px;
        border: 1px solid rgba(255, 255, 255, 0.12);
        box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
        padding: 16px 18px;
        font-size: 12px !important;
        line-height: 1.4 !important;
      }
      #hg-shortcut-modal .hg-modal-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin-bottom: 12px;
      }
      #hg-shortcut-modal .hg-modal-title {
        font-size: 14px !important;
        line-height: 1.4 !important;
        font-weight: 600;
        color: #fff;
      }
      #hg-shortcut-modal .hg-modal-close {
        border: none;
        background: rgba(255, 255, 255, 0.08);
        color: #d1d5db;
        width: 24px;
        height: 24px;
        border-radius: 999px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        font-size: 12px !important;
        line-height: 1 !important;
        padding: 0;
      }
      #hg-shortcut-modal .hg-modal-close:hover {
        background: rgba(255, 255, 255, 0.18);
        color: #fff;
      }
      #hg-shortcut-modal .hg-grid {
        display: grid;
        gap: 6px;
        font-size: 12px !important;
        line-height: 1.4 !important;
      }
      #hg-shortcut-modal .hg-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 6px 10px;
        border-radius: 8px;
        background: rgba(255, 255, 255, 0.03);
        font-size: 12px !important;
        line-height: 1.4 !important;
      }
      #hg-shortcut-modal .hg-row span {
        font-size: 12px !important;
        line-height: 1.4 !important;
        color: #e5e7eb;
      }
      #hg-shortcut-modal kbd {
        display: inline-block;
        padding: 2px 6px;
        border-radius: 5px;
        background: rgba(255, 255, 255, 0.1);
        border: 1px solid rgba(255, 255, 255, 0.16);
        font-size: 11px !important;
        line-height: 1.3 !important;
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace !important;
        color: #fff;
        white-space: nowrap;
      }
      #hg-shortcut-modal .hg-modal-foot {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin-top: 12px;
        padding-top: 10px;
        border-top: 1px solid rgba(255, 255, 255, 0.08);
        font-size: 12px !important;
        color: #9ca3af;
      }
      #hg-shortcut-modal .hg-modal-foot-btn {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.07);
        color: #f3f4f6;
        height: 26px;
        padding: 0 11px;
        border-radius: 999px;
        font-size: 12px !important;
        line-height: 1 !important;
        cursor: pointer;
        transition: background 0.15s ease, border-color 0.15s ease;
      }
      #hg-shortcut-modal .hg-modal-foot-btn:hover {
        background: rgba(255, 59, 92, 0.22);
        border-color: rgba(255, 59, 92, 0.55);
        color: #fff;
      }

      /* 在线更新浮层与新版本轻提示胶囊 */
      #hg-update-pill {
        position: fixed;
        bottom: 20px;
        right: 18px;
        z-index: 2147483636;
        display: none;
        align-items: center;
        gap: 7px;
        height: 32px;
        padding: 0 13px;
        border-radius: 999px;
        border: 1px solid rgba(255, 59, 92, 0.48);
        background: rgba(22, 16, 20, 0.9);
        color: #fff;
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        cursor: pointer;
        user-select: none;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif !important;
        font-size: 12px !important;
        line-height: 1 !important;
        transition: transform 0.16s ease, background 0.16s ease, border-color 0.16s ease;
      }
      #hg-update-pill.show {
        display: inline-flex;
      }
      #hg-update-pill:hover {
        transform: translateY(-1px);
        background: rgba(34, 20, 26, 0.96);
        border-color: rgba(255, 59, 92, 0.8);
      }
      #hg-update-pill .hg-upd-dot {
        width: 7px;
        height: 7px;
        border-radius: 50%;
        background: #ff3b5c;
        box-shadow: 0 0 8px rgba(255, 59, 92, 0.9);
        flex: 0 0 auto;
      }
      #hg-update-pill span {
        font-size: 12px !important;
        line-height: 1 !important;
      }
      html.hg-mini-mode #hg-update-pill {
        display: none !important;
      }

      #hg-update-modal {
        position: fixed;
        inset: 0;
        z-index: 2147483647;
        display: none;
        align-items: center;
        justify-content: center;
        background: rgba(0, 0, 0, 0.58);
        backdrop-filter: blur(6px);
        -webkit-backdrop-filter: blur(6px);
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif !important;
        font-size: 12px !important;
        line-height: 1.45 !important;
      }
      #hg-update-modal.open {
        display: flex;
      }
      #hg-update-modal .hg-upd-card {
        width: min(470px, calc(100vw - 32px));
        max-height: calc(100vh - 48px);
        overflow-y: auto;
        box-sizing: border-box;
        background: #17171c;
        color: #f3f4f6;
        border-radius: 14px;
        border: 1px solid rgba(255, 255, 255, 0.12);
        box-shadow: 0 24px 64px rgba(0, 0, 0, 0.6);
        padding: 16px 18px;
        font-size: 12px !important;
        line-height: 1.45 !important;
      }
      #hg-update-modal .hg-upd-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        margin-bottom: 12px;
      }
      #hg-update-modal .hg-upd-title-wrap {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
        min-width: 0;
      }
      #hg-update-modal .hg-upd-title {
        font-size: 15px !important;
        font-weight: 600;
        color: #fff;
        line-height: 1.3 !important;
      }
      #hg-update-modal .hg-upd-badge {
        display: inline-flex;
        align-items: center;
        height: 20px;
        padding: 0 8px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.12);
        color: #cbd5e1;
        font-size: 11px !important;
        line-height: 1 !important;
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace !important;
      }
      #hg-update-modal .hg-upd-badge.is-accent {
        background: rgba(255, 59, 92, 0.18);
        border-color: rgba(255, 59, 92, 0.42);
        color: #ff8fa3;
      }
      #hg-update-modal .hg-upd-badge.is-ok {
        background: rgba(34, 197, 94, 0.16);
        border-color: rgba(34, 197, 94, 0.35);
        color: #86efac;
      }
      #hg-update-modal .hg-upd-close {
        border: none;
        background: rgba(255, 255, 255, 0.08);
        color: #d1d5db;
        width: 24px;
        height: 24px;
        border-radius: 999px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        font-size: 12px !important;
        line-height: 1 !important;
        padding: 0;
        flex: 0 0 auto;
      }
      #hg-update-modal .hg-upd-close:hover {
        background: rgba(255, 255, 255, 0.18);
        color: #fff;
      }
      #hg-update-modal .hg-upd-status-box {
        padding: 12px 13px;
        border-radius: 10px;
        background: rgba(255, 255, 255, 0.035);
        border: 1px solid rgba(255, 255, 255, 0.08);
        margin-bottom: 12px;
      }
      #hg-update-modal .hg-upd-status-box.is-error {
        background: rgba(239, 68, 68, 0.1);
        border-color: rgba(239, 68, 68, 0.32);
      }
      #hg-update-modal .hg-upd-status-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin-bottom: 6px;
        flex-wrap: wrap;
      }
      #hg-update-modal .hg-upd-status-title {
        font-size: 13px !important;
        font-weight: 600;
        color: #fff;
        display: inline-flex;
        align-items: center;
        gap: 7px;
      }
      #hg-update-modal .hg-upd-meta {
        font-size: 11px !important;
        color: #94a3b8;
        margin-top: 4px;
      }
      #hg-update-modal .hg-upd-notes {
        margin-top: 8px;
        padding: 9px 10px;
        border-radius: 8px;
        background: rgba(0, 0, 0, 0.28);
        border: 1px solid rgba(255, 255, 255, 0.06);
        max-height: 136px;
        overflow-y: auto;
        white-space: pre-wrap;
        word-break: break-word;
        font-size: 12px !important;
        line-height: 1.55 !important;
        color: #d1d5db;
      }
      #hg-update-modal .hg-upd-progress-wrap {
        margin-top: 10px;
      }
      #hg-update-modal .hg-upd-progress-bar {
        width: 100%;
        height: 6px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.12);
        overflow: hidden;
      }
      #hg-update-modal .hg-upd-progress-fill {
        height: 100%;
        width: 0%;
        border-radius: 999px;
        background: linear-gradient(90deg, #ff3b5c, #ff6b81);
        transition: width 0.14s linear;
      }
      #hg-update-modal .hg-upd-progress-meta {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin-top: 5px;
        font-size: 11px !important;
        line-height: 1.4 !important;
        color: #cbd5e1;
        font-variant-numeric: tabular-nums;
      }
      #hg-update-modal .hg-upd-progress-meta span {
        font-size: 11px !important;
        line-height: 1.4 !important;
      }
      #hg-update-modal .hg-upd-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
        margin-bottom: 12px;
      }
      #hg-update-modal .hg-upd-btn {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.07);
        color: #e5e7eb;
        height: 31px;
        padding: 0 13px;
        border-radius: 8px;
        font-size: 12px !important;
        font-weight: 500;
        line-height: 1 !important;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 5px;
        transition: background 0.15s ease, border-color 0.15s ease, opacity 0.15s ease;
      }
      #hg-update-modal .hg-upd-btn:hover:not(:disabled) {
        background: rgba(255, 255, 255, 0.14);
        color: #fff;
      }
      #hg-update-modal .hg-upd-btn:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }
      #hg-update-modal .hg-upd-btn.is-primary {
        background: #ff3b5c;
        border-color: #ff3b5c;
        color: #fff;
      }
      #hg-update-modal .hg-upd-btn.is-primary:hover:not(:disabled) {
        background: #ff254a;
        border-color: #ff254a;
      }
      #hg-update-modal .hg-upd-btn.is-ghost {
        background: transparent;
        border-color: rgba(255, 255, 255, 0.1);
        color: #9ca3af;
      }
      #hg-update-modal .hg-upd-btn.is-ghost:hover:not(:disabled) {
        color: #f3f4f6;
        background: rgba(255, 255, 255, 0.06);
      }
      #hg-update-modal .hg-upd-settings {
        padding-top: 11px;
        border-top: 1px solid rgba(255, 255, 255, 0.08);
        display: flex;
        flex-direction: column;
        gap: 9px;
      }
      #hg-update-modal .hg-upd-field {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }
      #hg-update-modal .hg-upd-label {
        font-size: 12px !important;
        color: #cbd5e1;
        flex: 0 0 auto;
      }
      #hg-update-modal .hg-upd-select,
      #hg-update-modal .hg-upd-input {
        flex: 1;
        min-width: 0;
        height: 30px;
        padding: 0 9px;
        border-radius: 7px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.06);
        color: #f3f4f6;
        font-size: 12px !important;
        outline: none;
        box-sizing: border-box;
      }
      #hg-update-modal .hg-upd-select option {
        background: #1b1b22;
        color: #f3f4f6;
      }
      #hg-update-modal .hg-upd-select:focus,
      #hg-update-modal .hg-upd-input:focus {
        border-color: rgba(255, 59, 92, 0.7);
      }
      #hg-update-modal .hg-upd-custom-row {
        display: none;
        align-items: center;
        gap: 7px;
      }
      #hg-update-modal .hg-upd-custom-row.show {
        display: flex;
      }
      #hg-update-modal .hg-upd-check {
        display: inline-flex;
        align-items: center;
        gap: 7px;
        color: #cbd5e1;
        font-size: 12px !important;
        line-height: 1.4 !important;
        cursor: pointer;
        user-select: none;
      }
      #hg-update-modal .hg-upd-check span {
        font-size: 12px !important;
        line-height: 1.4 !important;
        color: #cbd5e1;
      }
      #hg-update-modal .hg-upd-check input {
        width: 14px !important;
        height: 14px !important;
        margin: 0 !important;
        flex: 0 0 auto;
        accent-color: #ff3b5c;
        cursor: pointer;
      }
      #hg-update-modal .hg-upd-spin {
        width: 13px;
        height: 13px;
        border-radius: 50%;
        border: 2px solid rgba(255, 255, 255, 0.22);
        border-top-color: #ff3b5c;
        animation: hg-upd-rot 0.75s linear infinite;
        flex: 0 0 auto;
      }
      @keyframes hg-upd-rot {
        to { transform: rotate(360deg); }
      }

      /* 官网非推荐页左下角播放记录轻量悬浮入口 */
      #hg-history-fab {
        position: fixed;
        bottom: 20px;
        left: 18px;
        z-index: 2147483635;
        display: none;
        align-items: center;
        gap: 6px;
        height: 32px;
        padding: 0 11px;
        border-radius: 999px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(18, 18, 22, 0.78);
        color: rgba(255, 255, 255, 0.86);
        box-shadow: 0 6px 20px rgba(0, 0, 0, 0.36);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        cursor: pointer;
        user-select: none;
        opacity: 0.82;
        transition: opacity 0.18s ease, background 0.18s ease, border-color 0.18s ease, transform 0.16s ease;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif !important;
        font-size: 12px !important;
        line-height: 1 !important;
      }
      #hg-history-fab.show {
        display: inline-flex;
      }
      #hg-history-fab:hover {
        opacity: 1;
        background: rgba(26, 26, 33, 0.94);
        border-color: rgba(255, 255, 255, 0.26);
        color: #fff;
        transform: translateY(-1px);
      }
      #hg-history-fab svg {
        width: 14px;
        height: 14px;
        flex: 0 0 auto;
      }
      #hg-history-fab span {
        font-size: 12px !important;
        line-height: 1 !important;
        font-weight: 500 !important;
      }
      #hg-history-fab kbd {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 17px;
        height: 17px;
        padding: 0 4px;
        border-radius: 4px;
        background: rgba(255, 255, 255, 0.12);
        border: 1px solid rgba(255, 255, 255, 0.2);
        color: #fff;
        font-size: 10px !important;
        line-height: 1 !important;
        font-weight: 600 !important;
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace !important;
      }
      html.hg-fullplay-open #hg-history-fab,
      html.hg-mini-mode #hg-history-fab {
        display: none !important;
      }

      /* 播放器顶栏记录按钮 */
      .hg-fp-btn.hg-fp-history-btn {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        height: 26px;
        padding: 0 10px;
        font-size: 12px !important;
        line-height: 1 !important;
      }
      .hg-fp-btn.hg-fp-history-btn svg {
        width: 13px;
        height: 13px;
        flex: 0 0 auto;
      }
      .hg-fp-btn.hg-fp-history-btn span {
        font-size: 12px !important;
        line-height: 1 !important;
        font-weight: 500 !important;
      }

      /* 播放记录右侧抽屉面板 */
      #hg-history-modal {
        position: fixed;
        inset: 0;
        z-index: 2147483644;
        display: none;
        justify-content: flex-end;
        background: rgba(0, 0, 0, 0.52);
        backdrop-filter: blur(4px);
        -webkit-backdrop-filter: blur(4px);
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif !important;
        font-size: 12px !important;
        line-height: 1.4 !important;
      }
      #hg-history-modal.open {
        display: flex;
      }
      #hg-history-modal .hg-hist-drawer {
        width: min(440px, 94vw);
        height: 100%;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        background: #141419;
        color: #f3f4f6;
        border-left: 1px solid rgba(255, 255, 255, 0.11);
        box-shadow: -18px 0 48px rgba(0, 0, 0, 0.6);
      }
      #hg-history-modal .hg-hist-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 14px 16px 12px;
        border-bottom: 1px solid rgba(255, 255, 255, 0.08);
        flex: 0 0 auto;
      }
      #hg-history-modal .hg-hist-title-group {
        display: flex;
        flex-direction: column;
        gap: 3px;
        min-width: 0;
      }
      #hg-history-modal .hg-hist-title-row {
        display: flex;
        align-items: center;
        gap: 7px;
      }
      #hg-history-modal .hg-hist-title {
        font-size: 15px !important;
        line-height: 1.3 !important;
        font-weight: 600 !important;
        color: #fff;
      }
      #hg-history-modal .hg-hist-count {
        padding: 1px 7px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.09);
        color: #cbd5e1;
        font-size: 11px !important;
        line-height: 1.4 !important;
      }
      #hg-history-modal .hg-hist-sub {
        font-size: 11px !important;
        line-height: 1.3 !important;
        color: #94a3b8;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      #hg-history-modal .hg-hist-sub.is-cloud {
        color: #4ade80;
      }
      #hg-history-modal .hg-hist-sub.is-warn {
        color: #fbbf24;
      }
      #hg-history-modal .hg-hist-head-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex: 0 0 auto;
      }
      #hg-history-modal .hg-hist-icon-btn {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.12);
        background: rgba(255, 255, 255, 0.06);
        color: #d1d5db;
        height: 28px;
        padding: 0 9px;
        border-radius: 8px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 4px;
        cursor: pointer;
        font-size: 11px !important;
        line-height: 1 !important;
        transition: background 0.15s ease, color 0.15s ease, border-color 0.15s ease;
      }
      #hg-history-modal .hg-hist-icon-btn:hover {
        background: rgba(255, 255, 255, 0.14);
        color: #fff;
      }
      #hg-history-modal .hg-hist-icon-btn.is-danger {
        border-color: rgba(248, 113, 113, 0.45);
        background: rgba(239, 68, 68, 0.18);
        color: #fca5a5;
      }
      #hg-history-modal .hg-hist-icon-btn svg {
        width: 13px;
        height: 13px;
      }
      #hg-history-modal .hg-hist-icon-btn.is-spinning svg {
        animation: hgSpin 0.8s linear infinite;
      }
      #hg-history-modal .hg-hist-close {
        width: 28px;
        padding: 0;
        border-radius: 999px;
      }
      #hg-history-modal .hg-hist-controls {
        display: flex;
        flex-direction: column;
        gap: 8px;
        padding: 10px 16px;
        border-bottom: 1px solid rgba(255, 255, 255, 0.07);
        flex: 0 0 auto;
      }
      #hg-history-modal .hg-hist-tabs {
        display: flex;
        align-items: center;
        gap: 6px;
      }
      #hg-history-modal .hg-hist-tab {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.1);
        background: rgba(255, 255, 255, 0.04);
        color: #cbd5e1;
        height: 26px;
        padding: 0 11px;
        border-radius: 999px;
        cursor: pointer;
        font-size: 12px !important;
        line-height: 1 !important;
        transition: background 0.15s ease, color 0.15s ease, border-color 0.15s ease;
      }
      #hg-history-modal .hg-hist-tab:hover {
        background: rgba(255, 255, 255, 0.1);
        color: #fff;
      }
      #hg-history-modal .hg-hist-tab.active {
        background: rgba(255, 59, 92, 0.2);
        border-color: rgba(255, 59, 92, 0.55);
        color: #ff9eb0;
        font-weight: 600 !important;
      }
      #hg-history-modal .hg-hist-search {
        width: 100%;
        box-sizing: border-box;
        height: 32px;
        padding: 0 11px;
        border-radius: 8px;
        border: 1px solid rgba(255, 255, 255, 0.11);
        background: rgba(255, 255, 255, 0.05);
        color: #f3f4f6;
        outline: none;
        font-size: 12px !important;
        line-height: 1.4 !important;
      }
      #hg-history-modal .hg-hist-search:focus {
        border-color: rgba(255, 59, 92, 0.6);
        background: rgba(255, 255, 255, 0.08);
      }
      #hg-history-modal .hg-hist-search::placeholder {
        color: #64748b;
      }
      #hg-history-modal .hg-hist-list {
        flex: 1 1 auto;
        overflow-y: auto;
        overscroll-behavior: contain;
        padding: 8px 10px 18px;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      #hg-history-modal .hg-hist-item {
        display: flex;
        align-items: center;
        gap: 11px;
        padding: 8px 10px;
        border-radius: 10px;
        border: 1px solid rgba(255, 255, 255, 0.06);
        background: rgba(255, 255, 255, 0.025);
        cursor: pointer;
        transition: background 0.15s ease, border-color 0.15s ease;
      }
      #hg-history-modal .hg-hist-item:hover {
        background: rgba(255, 255, 255, 0.075);
        border-color: rgba(255, 255, 255, 0.14);
      }
      #hg-history-modal .hg-hist-item.is-playing {
        border-color: rgba(255, 59, 92, 0.45);
        background: rgba(255, 59, 92, 0.08);
      }
      #hg-history-modal .hg-hist-cover {
        width: 44px;
        height: 60px;
        border-radius: 7px;
        overflow: hidden;
        flex: 0 0 44px;
        background: linear-gradient(135deg, #272734, #1b1b24);
        display: flex;
        align-items: center;
        justify-content: center;
        position: relative;
        color: rgba(255, 255, 255, 0.65);
        font-size: 16px !important;
        font-weight: 600 !important;
      }
      #hg-history-modal .hg-hist-cover img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
      }
      #hg-history-modal .hg-hist-info {
        flex: 1 1 auto;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      #hg-history-modal .hg-hist-name {
        font-size: 13px !important;
        line-height: 1.35 !important;
        font-weight: 600 !important;
        color: #f3f4f6;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      #hg-history-modal .hg-hist-progress {
        font-size: 11px !important;
        line-height: 1.3 !important;
        color: #cbd5e1;
        display: flex;
        align-items: center;
        gap: 6px;
        flex-wrap: wrap;
      }
      #hg-history-modal .hg-hist-bar {
        width: 100%;
        height: 3px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.1);
        overflow: hidden;
      }
      #hg-history-modal .hg-hist-bar-fill {
        height: 100%;
        border-radius: 999px;
        background: #ff3b5c;
      }
      #hg-history-modal .hg-hist-meta {
        display: flex;
        align-items: center;
        gap: 6px;
        font-size: 11px !important;
        line-height: 1.2 !important;
        color: #94a3b8;
      }
      #hg-history-modal .hg-hist-time {
        font-size: 11px !important;
        line-height: 1.2 !important;
        font-weight: 400 !important;
        color: #94a3b8;
      }
      #hg-history-modal .hg-hist-badge {
        padding: 1px 5px;
        border-radius: 4px;
        font-size: 10px !important;
        line-height: 1.3 !important;
        background: rgba(255, 255, 255, 0.08);
        color: #cbd5e1;
      }
      #hg-history-modal .hg-hist-badge.is-cloud {
        background: rgba(56, 189, 248, 0.16);
        color: #7dd3fc;
      }
      #hg-history-modal .hg-hist-badge.is-both {
        background: rgba(74, 222, 128, 0.16);
        color: #86efac;
      }
      #hg-history-modal .hg-hist-badge.is-now {
        background: rgba(255, 59, 92, 0.22);
        color: #ff9eb0;
      }
      #hg-history-modal .hg-hist-row-actions {
        display: flex;
        align-items: center;
        gap: 4px;
        flex: 0 0 auto;
      }
      #hg-history-modal .hg-hist-del {
        appearance: none;
        border: none;
        background: transparent;
        color: #64748b;
        width: 26px;
        height: 26px;
        border-radius: 7px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
        opacity: 0.72;
        transition: background 0.15s ease, color 0.15s ease, opacity 0.15s ease;
      }
      #hg-history-modal .hg-hist-item:hover .hg-hist-del {
        opacity: 1;
      }
      #hg-history-modal .hg-hist-del:hover {
        background: rgba(239, 68, 68, 0.18);
        color: #fca5a5;
      }
      #hg-history-modal .hg-hist-del svg {
        width: 14px;
        height: 14px;
      }
      #hg-history-modal .hg-hist-empty {
        padding: 46px 20px;
        text-align: center;
        color: #94a3b8;
        font-size: 12px !important;
        line-height: 1.6 !important;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 8px;
      }
      #hg-history-modal .hg-hist-empty-title {
        font-size: 13px !important;
        font-weight: 600 !important;
        color: #e2e8f0;
      }
    `;
    const mountTarget = document.head || document.documentElement;
    if (!mountTarget) return;
    mountTarget.appendChild(style);
  }

  function applyRootClasses() {
    const root = document.documentElement;
    if (!root) return;
    root.classList.toggle("hg-macos", IS_MAC);
    root.classList.toggle("hg-purify", desktopState.purify);
    root.classList.toggle("hg-mini-mode", desktopState.mini_mode);
  }

  let toastTimer = null;
  function showToast(msg, duration = 1700) {
    if (!document.body) return;
    let el = document.getElementById("hg-desktop-toast");
    if (!el) {
      el = document.createElement("div");
      el.id = "hg-desktop-toast";
      document.body.appendChild(el);
    }
    el.textContent = msg;
    el.classList.add("show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      el.classList.remove("show");
    }, duration);
  }

  function getActiveVideo() {
    const videos = Array.from(document.querySelectorAll("video"));
    if (videos.length === 0) return null;
    const playing = videos.find((v) => !v.paused && !v.ended && v.readyState > 1);
    return playing || videos[0];
  }

  function pauseVideo() {
    document.querySelectorAll("video").forEach((v) => {
      try {
        if (!v.paused) v.pause();
      } catch (_) {}
    });
  }

  function bossPause() {
    document.querySelectorAll("video").forEach((v) => {
      try {
        v.pause();
        v.muted = true;
      } catch (_) {}
    });
  }

  function toggleMute() {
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

  function isElementVisible(el) {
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

  function isElementInViewport(el) {
    if (!isElementVisible(el)) return false;
    const r = el.getBoundingClientRect();
    return r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
  }

  function getCurrentEpisodeNumber() {
    const btns = Array.from(document.querySelectorAll('button[class*="pc-episode-active-"]'));
    const activeBtn = btns.find((b) => isElementInViewport(b)) || btns.find((b) => isElementVisible(b));
    if (activeBtn) {
      const label = activeBtn.getAttribute("aria-label") || activeBtn.textContent || "";
      const m = label.match(/(\d+)/);
      if (m) return parseInt(m[1], 10);
    }
    return null;
  }

  function switchEpisode(delta) {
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
        const targetBtn = document.querySelector(
          `button[aria-label="第${target}集"]`
        );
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

  function stepPlaybackRate(delta) {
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
    const radio = document.querySelector(
      `button[role="menuitemradio"][data-value="${nextRate}x"]`
    );
    if (radio) {
      try {
        radio.click();
      } catch (_) {}
    }
    showToast(`⚡ 倍速 ${nextRate}x`);
  }

  function toggleEpisodePanel() {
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

  const PROGRESS_KEY = "hg_desktop_progress_v1";
  const AUTO_NEXT_KEY = "hg_desktop_autonext_v1";
  const FULLPLAY_QUALITY_KEY = "hg_desktop_fullplay_quality_v1";
  const AUDIO_MUTED_KEY = "hg_desktop_muted_v1";
  const AUDIO_VOLUME_KEY = "hg_desktop_volume_v1";
  const DANMAKU_PREFS_KEY = "hg_desktop_danmaku_v1";
  const VALID_FULLPLAY_QUALITIES = new Set(["auto", "1080p", "720p", "540p", "480p", "360p"]);

  // ---- 官方时间轴弹幕（含红果官方 PNG 表情）----
  const DANMAKU_EMOJI_CDN =
    "https://lf3-static.bytednsdoc.com/obj/eden-cn/ukj-slcvu-oadvyn/ljhwZthlaukjlkulzlp/share/emoji/8662";
  const DEFAULT_DANMAKU_SETTINGS = Object.freeze({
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

  function normalizeDanmakuSettings(raw) {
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
      motionMode: ["scroll", "system", "static"].includes(raw?.motionMode) ? raw.motionMode : DEFAULT_DANMAKU_SETTINGS.motionMode,
      sensitiveFilter: raw?.sensitiveFilter !== false,
      blockedWords: typeof raw?.blockedWords === "string" ? raw.blockedWords.slice(0, 10000) : "",
    };
  }

  function readDanmakuSettings() {
    try {
      const parsed = JSON.parse(localStorage.getItem(DANMAKU_PREFS_KEY) || "null");
      return normalizeDanmakuSettings(parsed || {});
    } catch (_) {
      return { ...DEFAULT_DANMAKU_SETTINGS };
    }
  }

  function saveDanmakuSettings(settings) {
    try {
      localStorage.setItem(DANMAKU_PREFS_KEY, JSON.stringify(settings));
    } catch (_) {}
  }

  function dmComparable(text) {
    return String(text || "")
      .normalize("NFKC")
      .toLowerCase()
      .replace(/[\s\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, "");
  }

  function dmIsBlocked(content, settings) {
    const words = (settings.blockedWords || "")
      .split(/[\n,，;；]+/)
      .map(dmComparable)
      .filter(Boolean);
    if (settings.sensitiveFilter) words.push(...DANMAKU_BUILTIN_BLOCKED);
    if (!words.length) return false;
    const text = dmComparable(content);
    return words.some((w) => text.includes(w));
  }

  function dmResolveReducedMotion(settings) {
    if (settings.motionMode === "static") return true;
    if (settings.motionMode === "system") {
      return window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches === true;
    }
    return false;
  }

  function dmDisplayText(value, options) {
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

  function dmGroupItems(items) {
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

  function dmBuildLine(content, count, fontSize) {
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

  function dmLayout(height, settings, reducedMotion) {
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

  function dmLowerBoundTime(list, currentTime) {
    let low = 0;
    let high = list.length;
    while (low < high) {
      const mid = (low + high) >> 1;
      if (list[mid].time < currentTime) low = mid + 1;
      else high = mid;
    }
    return low;
  }

  function dmIsSeek(lastTime, currentTime, elapsed) {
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
      img.addEventListener("load", () => {
        dmLoadedEmojiIds.add(id);
        wrap.classList.add("loaded");
      }, { once: true });
      img.addEventListener("error", () => {
        wrap.classList.remove("loaded");
      }, { once: true });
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

  const danmakuState = {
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

  function dmClearActiveNodes() {
    danmakuState.anim.items = [];
    danmakuState.anim.replayQueue = [];
    danmakuState.anim.lastTime = undefined;
    danmakuState.anim.cooldown = 0;
    danmakuState.nodes.forEach((node) => {
      try { node.remove(); } catch (_) {}
    });
    danmakuState.nodes.clear();
  }

  function dmStopLoop() {
    if (danmakuState.rafId) {
      cancelAnimationFrame(danmakuState.rafId);
      danmakuState.rafId = 0;
    }
    danmakuState.lastFrame = undefined;
  }

  function dmResetEpisode(seriesId = "", vid = "") {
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

  function syncDanmakuLayerStyle() {
    const layer = document.getElementById("hg-fp-danmaku");
    if (!layer) return;
    const s = danmakuState.settings;
    const reduced = dmResolveReducedMotion(s);
    layer.style.opacity = String(s.opacity / 100);
    layer.style.fontSize = `${s.fontSize}px`;
    layer.style.display = s.enabled ? "" : "none";
    layer.classList.toggle("is-static", reduced);
  }

  function syncDanmakuUi() {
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

  function toggleDanmakuPopover(force) {
    const pop = document.getElementById("hg-fp-dm-popover");
    if (!pop) return;
    danmakuState.popoverOpen = typeof force === "boolean" ? force : !danmakuState.popoverOpen;
    if (danmakuState.popoverOpen) {
      toggleQualityMenu(false);
      syncDanmakuUi();
    }
    pop.classList.toggle("open", danmakuState.popoverOpen);
  }

  function updateDanmakuSettings(patch, { relayout = false, filterActive = false } = {}) {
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
            try { node.remove(); } catch (_) {}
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

  function toggleDanmakuEnabled(silent = false) {
    const nextEnabled = !danmakuState.settings.enabled;
    updateDanmakuSettings({ enabled: nextEnabled });
    if (!silent) {
      showToast(nextEnabled ? "💬 已开启弹幕" : "已关闭弹幕");
    }
  }

  async function loadEpisodeDanmaku(seriesId, vid, fresh = false) {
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
    const rawElapsed = danmakuState.lastFrame === undefined ? 0 : Math.max(0, (now - danmakuState.lastFrame) / 1000) * rate;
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
          try { node.remove(); } catch (_) {}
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

  function dmStartLoop() {
    const video = document.getElementById("hg-native-video");
    if (!danmakuState.rafId && dmCanAnimate(video)) {
      danmakuState.rafId = requestAnimationFrame(dmTick);
    }
  }

  function dmResizeLayer(nextWidth, nextHeight) {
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
          try { node.remove(); } catch (_) {}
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

  document.addEventListener("visibilitychange", () => {
    if (document.hidden) dmStopLoop();
    else dmStartLoop();
  });
  const savedFpQuality = (safeGetStorage(FULLPLAY_QUALITY_KEY, "auto") || "auto").toLowerCase();
  function readSavedMuted() {
    const raw = safeGetStorage(AUDIO_MUTED_KEY, null);
    return raw === null ? true : raw !== "0";
  }
  function readSavedVolume() {
    const v = Number(safeGetStorage(AUDIO_VOLUME_KEY, "1"));
    return Number.isFinite(v) && v > 0 && v <= 1 ? v : 1;
  }
  function saveAudioPrefs(muted, volume) {
    try {
      localStorage.setItem(AUDIO_MUTED_KEY, muted ? "1" : "0");
      if (Number.isFinite(volume) && volume > 0) {
        localStorage.setItem(AUDIO_VOLUME_KEY, String(Math.min(1, volume)));
      }
    } catch (_) {}
  }
  const fullPlayer = {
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

  const historyDrawer = {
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

  // ---- 独立小窗播放器联动 ----
  function syncLocalProgress(update) {
    if (!update || !update.series_id || !update.vid) return;
    saveSeriesProgress(
      String(update.series_id),
      String(update.vid),
      Number(update.vid_index) || 1,
      Number(update.current_time) || 0
    );
    if (update.preferred_quality && VALID_FULLPLAY_QUALITIES.has(String(update.preferred_quality).toLowerCase())) {
      fullPlayer.preferredQuality = String(update.preferred_quality).toLowerCase();
      localStorage.setItem(FULLPLAY_QUALITY_KEY, fullPlayer.preferredQuality);
    }
    if (typeof update.playback_rate === "number" && Number.isFinite(update.playback_rate)) {
      fullPlayer.playbackRate = update.playback_rate;
    }
    if (typeof update.auto_next === "boolean") {
      fullPlayer.autoNext = update.auto_next;
      localStorage.setItem(AUTO_NEXT_KEY, fullPlayer.autoNext ? "1" : "0");
    }
    if (typeof update.muted === "boolean") {
      const vol = typeof update.volume === "number" && Number.isFinite(update.volume) ? update.volume : readSavedVolume();
      saveAudioPrefs(update.muted, vol);
      const mainVideo = document.getElementById("hg-native-video");
      if (mainVideo) {
        mainVideo.muted = update.muted;
        if (vol > 0 && vol <= 1) mainVideo.volume = vol;
      }
    }
    // Keep main player's episode indicator in sync while mini window is playing
    if (fullPlayer.open && fullPlayer.seriesId === String(update.series_id) && fullPlayer.episodes.length) {
      const idx = fullPlayer.episodes.findIndex(
        (e) => String(e.vid) === String(update.vid) || Number(e.vid_index) === Number(update.vid_index)
      );
      if (idx >= 0) {
        const ep = fullPlayer.episodes[idx];
        const epTag = document.getElementById("hg-fp-ep-tag");
        if (epTag) epTag.textContent = `第 ${ep.vid_index} / ${fullPlayer.episodes.length} 集`;
        const phSub = document.getElementById("hg-fp-mini-ph-sub");
        if (phSub) {
          const sec = Math.max(0, Math.floor(Number(update.current_time) || 0));
          const mm = Math.floor(sec / 60);
          const ss = String(sec % 60).padStart(2, "0");
          phSub.textContent = `第 ${ep.vid_index} 集 · ${mm}:${ss}`;
        }
      }
    }
    syncFullPlayerHeaderButtons();
  }

  function pauseForMini() {
    dmStopLoop();
    document.querySelectorAll("video").forEach((v) => {
      try {
        v.pause();
      } catch (_) {}
    });
  }

  function requestOpenMini() {
    const video = document.getElementById("hg-native-video");
    let session = null;

    if (fullPlayer.open && fullPlayer.seriesId && fullPlayer.episodes.length) {
      const ep = fullPlayer.episodes[fullPlayer.currentIndex];
      const curTime = video && Number.isFinite(video.currentTime) ? video.currentTime : 0;
      if (ep) {
        saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, curTime);
      }
      session = {
        series_id: String(fullPlayer.seriesId),
        series_title: fullPlayer.seriesTitle || "红果短剧",
        episodes: fullPlayer.episodes,
        current_index: fullPlayer.currentIndex,
        current_time: curTime,
        preferred_quality: fullPlayer.preferredQuality || "auto",
        playback_rate: fullPlayer.playbackRate || 1,
        auto_next: !!fullPlayer.autoNext,
        muted: video ? !!video.muted : readSavedMuted(),
        volume: video && Number.isFinite(video.volume) ? video.volume : readSavedVolume(),
      };
      pauseForMini();
    } else {
      const sid = detectCurrentSeriesId();
      if (!sid) {
        showToast("请先点进一部短剧或打开播放器再开小窗");
        return;
      }
      const saved = readProgressMap()[sid];
      session = {
        series_id: String(sid),
        series_title: "",
        episodes: [],
        current_index: saved ? Math.max(0, (Number(saved.vid_index) || 1) - 1) : 0,
        current_time: saved ? Number(saved.time) || 0 : 0,
        preferred_quality: fullPlayer.preferredQuality || "auto",
        playback_rate: fullPlayer.playbackRate || 1,
        auto_next: !!fullPlayer.autoNext,
        muted: readSavedMuted(),
        volume: readSavedVolume(),
      };
    }

    invoke("open_mini_player", { session })
      .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
      .catch((err) => {
        showToast(`打开小窗失败：${err?.message || err}`);
      });
  }

  async function resumeFromMini(update, openIfClosed = false) {
    if (!update || !update.series_id) return;
    const prevQuality = fullPlayer.preferredQuality;
    syncLocalProgress(update);
    const sid = String(update.series_id);
    const targetVid = String(update.vid || "");
    const targetIdx = Math.max(0, (Number(update.vid_index) || 1) - 1);
    const resumeTime = Number(update.current_time) || 0;

    if (!fullPlayer.open) {
      if (openIfClosed) {
        await openFullPlayer(sid);
      }
      return;
    }

    if (fullPlayer.seriesId !== sid || !fullPlayer.episodes.length) {
      await openFullPlayer(sid);
      return;
    }

    const found = targetVid
      ? fullPlayer.episodes.findIndex(
          (e) => String(e.vid) === targetVid || Number(e.vid_index) === Number(update.vid_index)
        )
      : -1;
    const nextIdx = found >= 0 ? found : targetIdx;
    const video = document.getElementById("hg-native-video");
    const qualityChanged = prevQuality !== fullPlayer.preferredQuality;

    // Fast path: same episode & quality already loaded in main video -> instant seek + play
    if (
      nextIdx === fullPlayer.currentIndex &&
      !qualityChanged &&
      video &&
      video.getAttribute("src") &&
      video.readyState >= 1
    ) {
      video.playbackRate = fullPlayer.playbackRate;
      if (Number.isFinite(video.duration) && resumeTime > 0 && resumeTime < video.duration - 0.5) {
        video.currentTime = resumeTime;
      }
      setFullPlayerStatus(false);
      video.play().catch(() => {});
      return;
    }

    await playFullEpisodeByIndex(nextIdx, {
      resumeTime,
      autoPlay: true,
    });
  }

  function reportCloudProgress(force = false) {
    if (!fullPlayer.open || !fullPlayer.seriesId || !fullPlayer.episodes.length) return;
    const ep = fullPlayer.episodes[fullPlayer.currentIndex];
    const video = document.getElementById("hg-native-video");
    if (!ep || !video) return;
    const cur = Number(video.currentTime);
    const dur = Number(video.duration);
    if (!Number.isFinite(cur) || !Number.isFinite(dur) || dur <= 0) return;
    if (cur < (force ? 0.5 : 1.0)) return;

    const now = Date.now();
    if (!force && now - fullPlayer.lastCloudSyncAt < 15000) return;
    const key = `${fullPlayer.seriesId}:${ep.vid}:${Math.floor(cur)}`;
    if (key === fullPlayer.lastCloudSyncKey && now - fullPlayer.lastCloudSyncAt < 60000) return;

    fullPlayer.lastCloudSyncAt = now;
    fullPlayer.lastCloudSyncKey = key;
    const episodeCount = Math.max(Number(fullPlayer.seriesTotal) || 0, fullPlayer.episodes.length);
    invoke("sync_cloud_progress", {
      seriesId: String(fullPlayer.seriesId),
      vid: String(ep.vid),
      vidIndex: Number(ep.vid_index) || 1,
      currentSec: cur,
      durationSec: dur,
      episodeCount,
    }).catch((err) => {
      console.warn("[HG] sync_cloud_progress failed:", err);
    });
  }

  function readProgressMap() {
    try {
      const raw = JSON.parse(localStorage.getItem(PROGRESS_KEY) || "{}");
      return raw && typeof raw === "object" ? raw : {};
    } catch (_) {
      return {};
    }
  }

  function saveSeriesProgress(seriesId, vid, vidIndex, time, meta = null) {
    if (!seriesId || !vid) return;
    const sid = String(seriesId);
    try {
      const map = readProgressMap();
      const prev = map[sid] && typeof map[sid] === "object" ? map[sid] : {};
      const nextTitle =
        (meta && typeof meta.series_title === "string" && meta.series_title.trim()) ||
        (fullPlayer.seriesId === sid && fullPlayer.seriesTitle) ||
        prev.series_title ||
        "";
      const nextCover =
        (meta && typeof meta.cover === "string" && meta.cover.trim()) ||
        (fullPlayer.seriesId === sid && fullPlayer.seriesCover) ||
        prev.cover ||
        "";
      const nextTotal =
        Math.max(
          Number(meta?.total) || 0,
          fullPlayer.seriesId === sid ? Number(fullPlayer.seriesTotal) || fullPlayer.episodes.length || 0 : 0,
          Number(prev.total) || 0
        ) || 0;
      const nextDuration =
        (Number.isFinite(Number(meta?.duration)) && Number(meta.duration) > 0
          ? Math.floor(Number(meta.duration))
          : 0) ||
        (Number(prev.vid) === Number(vid) && Number(prev.duration) > 0 ? Number(prev.duration) : 0);

      map[sid] = {
        vid: String(vid),
        vid_index: Number(vidIndex) || 1,
        time: Math.max(0, Math.floor(Number(time) || 0)),
        duration: nextDuration,
        series_title: nextTitle,
        cover: nextCover,
        total: nextTotal,
        updatedAt: Date.now(),
      };
      const keys = Object.keys(map);
      if (keys.length > 100) {
        keys
          .sort((a, b) => (map[a]?.updatedAt || 0) - (map[b]?.updatedAt || 0))
          .slice(0, keys.length - 100)
          .forEach((k) => delete map[k]);
      }
      localStorage.setItem(PROGRESS_KEY, JSON.stringify(map));
      if (historyDrawer.open) renderHistoryList();
    } catch (_) {}
  }

  function removeLocalSeriesProgress(seriesId) {
    const sid = String(seriesId || "").trim();
    if (!sid) return false;
    try {
      const map = readProgressMap();
      if (!Object.prototype.hasOwnProperty.call(map, sid)) return false;
      delete map[sid];
      localStorage.setItem(PROGRESS_KEY, JSON.stringify(map));
      return true;
    } catch (_) {
      return false;
    }
  }

  function clearLocalSeriesProgress() {
    try {
      localStorage.removeItem(PROGRESS_KEY);
      return true;
    } catch (_) {
      return false;
    }
  }

  function extractSeriesIdFromUrlString(raw) {
    if (!raw || typeof raw !== "string") return null;
    const m1 = raw.match(/\/(?:player|video|drama)\/(\d{6,30})(?:\/|$|\?)/);
    if (m1) return m1[1];
    const m2 = raw.match(/[?&](?:video_series_id|series_id)=(\d{6,30})(?:&|$)/);
    if (m2) return m2[1];
    return null;
  }

  function extractSeriesIdFromObject(obj, depth = 0, seen = null) {
    if (!obj || typeof obj !== "object" || depth > 5) return null;
    if (obj instanceof Node || obj === window || obj === document) return null;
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

  function extractSeriesIdFromFeedItem(item) {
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

  function getFeedItemTitle(item) {
    if (!item || typeof item !== "object") return "";
    const raw =
      (item.detail && (item.detail.series_name || item.detail.seriesName || item.detail.series_title || item.detail.title)) ||
      item.series_name ||
      item.seriesName ||
      item.series_title ||
      item.title ||
      "";
    return typeof raw === "string" ? raw.trim() : "";
  }

  function getVisibleActiveFeedSlide() {
    const slides = Array.from(document.querySelectorAll(".swiper-slide-active"));
    return slides.find((el) => isElementInViewport(el)) || slides.find((el) => isElementVisible(el)) || null;
  }

  function getVisibleFeedContainer() {
    const feeds = Array.from(document.querySelectorAll("[data-home-feed]"));
    return feeds.find((el) => isElementVisible(el)) || null;
  }

  function detectActiveFeedSeriesId() {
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

  function extractSeriesIdFromElement(el, { allowDescendantLinks = false } = {}) {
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

  function detectCurrentSeriesId() {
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
      (v) => v.id !== "hg-native-video" && isElementVisible(v)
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

  function ensureFullPlayerOverlay() {
    let overlay = document.getElementById("hg-full-player-overlay");
    if (overlay || !document.body) return overlay;

    overlay = document.createElement("div");
    overlay.id = "hg-full-player-overlay";
    overlay.innerHTML = `
      <div class="hg-fp-header" ${IS_MAC ? "data-tauri-drag-region" : ""}>
        <div class="hg-fp-meta" ${IS_MAC ? "data-tauri-drag-region" : ""}>
          <span class="hg-fp-title" id="hg-fp-title">加载中...</span>
          <span class="hg-fp-ep-tag" id="hg-fp-ep-tag">-</span>
          <span class="hg-fp-codec-tag" id="hg-fp-codec-tag">原生硬解</span>
        </div>
        <div class="hg-fp-actions">
          <button class="hg-fp-btn hg-fp-history-btn" id="hg-fp-history" type="button" title="播放记录 (H)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></svg>
            <span>记录</span>
          </button>
        </div>
      </div>
      <div class="hg-fp-body">
        <div class="hg-fp-stage">
          <button class="hg-fp-btn" id="hg-fp-close" type="button" title="返回官网 (Esc)">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6"/></svg>
          </button>
          <video id="hg-native-video" playsinline autoplay muted disablepictureinpicture></video>
          <div id="hg-fp-danmaku" class="hg-fp-danmaku" aria-hidden="true"></div>
          <div id="hg-fp-mini-placeholder">
            <div class="hg-mini-ph-icon">
              <svg width="36" height="36" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="2"/><rect x="12" y="11" width="7" height="6" rx="1" fill="currentColor" fill-opacity="0.2"/></svg>
            </div>
            <div>正在独立小窗中播放</div>
            <div class="hg-mini-ph-sub" id="hg-fp-mini-ph-sub">播放进度已实时同步</div>
            <button class="hg-fp-btn is-on" id="hg-fp-mini-return" type="button">回到此处继续播放</button>
          </div>
          <div class="hg-fp-status" id="hg-fp-status">
            <div class="hg-fp-spinner" id="hg-fp-spinner"></div>
            <div id="hg-fp-status-text">正在获取全集片源...</div>
            <button class="hg-fp-btn" id="hg-fp-retry" type="button" style="display:none">重试本集</button>
          </div>
        </div>
        <aside class="hg-fp-drawer" id="hg-fp-drawer">
          <div class="hg-fp-drawer-head">
            <span id="hg-fp-drawer-count">选集</span>
          </div>
          <div class="hg-fp-grid" id="hg-fp-grid"></div>
        </aside>
      </div>
      <div class="hg-fp-footer">
        <div class="hg-fp-seek-row">
          <span class="hg-fp-time" id="hg-fp-time-cur">00:00</span>
          <div class="hg-fp-seek-track" id="hg-fp-seek-track">
            <div class="hg-fp-seek-tip" id="hg-fp-seek-tip">00:00</div>
            <div class="hg-fp-seek-bg">
              <div class="hg-fp-seek-buf" id="hg-fp-seek-buf"></div>
              <div class="hg-fp-seek-fill" id="hg-fp-seek-fill"></div>
              <div class="hg-fp-seek-thumb" id="hg-fp-seek-thumb"></div>
            </div>
          </div>
          <span class="hg-fp-time" id="hg-fp-time-dur">00:00</span>
        </div>
        <div class="hg-fp-ctrl-row">
          <div class="hg-fp-footer-left">
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-prev" type="button" title="上一集 (↑ / K)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="19 20 9 12 19 4 19 20" fill="currentColor"/><line x1="5" y1="19" x2="5" y2="5"/></svg>
            </button>
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-play" type="button" title="播放 / 暂停 (Space)"></button>
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-next" type="button" title="下一集 (↓ / J)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="5 4 15 12 5 20 5 4" fill="currentColor"/><line x1="19" y1="5" x2="19" y2="19"/></svg>
            </button>
            <div class="hg-fp-vol-wrap" id="hg-fp-vol-wrap">
              <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-mute" type="button" title="静音 / 取消静音 (M)，悬浮滚轮调音量"></button>
              <div class="hg-fp-vol-popover">
                <div class="hg-fp-vol-card">
                  <span class="hg-fp-vol-pct" id="hg-fp-vol-pct">0%</span>
                  <div class="hg-fp-vol-track" id="hg-fp-vol-track">
                    <div class="hg-fp-vol-rail">
                      <div class="hg-fp-vol-fill" id="hg-fp-vol-fill"></div>
                      <div class="hg-fp-vol-thumb" id="hg-fp-vol-thumb"></div>
                    </div>
                  </div>
                </div>
              </div>
            </div>
            <button class="hg-fp-btn" id="hg-fp-autonext" type="button" title="播完自动切下一集">连播</button>
            <div class="hg-fp-dm-wrap" id="hg-fp-dm-wrap">
              <button class="hg-fp-btn" id="hg-fp-dm-toggle" type="button" title="开启 / 关闭弹幕 (D)">弹幕 开</button>
              <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-dm-settings-btn" type="button" title="弹幕设置">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
              </button>
              <div class="hg-fp-dm-popover" id="hg-fp-dm-popover" role="dialog" aria-label="弹幕设置">
                <div class="hg-fp-dm-head">
                  <strong>时间轴弹幕</strong>
                  <button class="hg-fp-dm-close" id="hg-fp-dm-close" type="button" aria-label="关闭弹幕设置">✕</button>
                </div>
                <div class="hg-fp-dm-status-row" id="hg-fp-dm-status-row">
                  <span id="hg-fp-dm-status">准备加载弹幕…</span>
                  <button class="hg-fp-dm-retry-btn" id="hg-fp-dm-retry" type="button" style="display:none">刷新</button>
                </div>
                <div class="hg-fp-dm-section">
                  <label class="hg-fp-dm-range">
                    <span class="hg-fp-dm-range-head"><span>不透明度</span><output id="hg-dm-opacity-val">85%</output></span>
                    <input id="hg-dm-opacity" type="range" min="20" max="100" step="5" value="85" />
                  </label>
                  <label class="hg-fp-dm-range">
                    <span class="hg-fp-dm-range-head"><span>字号</span><output id="hg-dm-fontsize-val">22px</output></span>
                    <input id="hg-dm-fontsize" type="range" min="16" max="32" step="2" value="22" />
                  </label>
                  <label class="hg-fp-dm-range">
                    <span class="hg-fp-dm-range-head"><span>滚动速度</span><output id="hg-dm-speed-val">1×</output></span>
                    <input id="hg-dm-speed" type="range" min="0.5" max="2" step="0.25" value="1" />
                  </label>
                  <label class="hg-fp-dm-row">
                    <span>显示区域</span>
                    <select id="hg-dm-area">
                      <option value="quarter">四分之一屏</option>
                      <option value="half">半屏</option>
                      <option value="full">全屏</option>
                    </select>
                  </label>
                  <label class="hg-fp-dm-row">
                    <span>弹幕密度</span>
                    <select id="hg-dm-density">
                      <option value="sparse">稀疏</option>
                      <option value="normal">适中</option>
                      <option value="dense">密集</option>
                    </select>
                  </label>
                  <label class="hg-fp-dm-row">
                    <span>展示方式</span>
                    <select id="hg-dm-motion">
                      <option value="scroll">滚动弹幕</option>
                      <option value="system">跟随系统减少动态</option>
                      <option value="static">静态轮换</option>
                    </select>
                  </label>
                </div>
                <div class="hg-fp-dm-section">
                  <label class="hg-fp-dm-check">
                    <span>过滤常见敏感词</span>
                    <input id="hg-dm-sensitive" type="checkbox" checked />
                  </label>
                  <textarea class="hg-fp-dm-textarea" id="hg-dm-blocked" placeholder="自定义屏蔽词（逗号或换行分隔）"></textarea>
                </div>
                <div class="hg-fp-dm-actions">
                  <button class="hg-fp-btn" id="hg-dm-reset" type="button">恢复默认</button>
                </div>
              </div>
            </div>
          </div>
          <div class="hg-fp-footer-right">
            <button class="hg-fp-btn hg-fp-reaction-btn" id="hg-fp-like" type="button" aria-pressed="false" title="点赞当前剧集 (L)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"/></svg>
              <span class="hg-fp-reaction-label" id="hg-fp-like-label">点赞</span>
            </button>
            <button class="hg-fp-btn hg-fp-reaction-btn" id="hg-fp-fav" type="button" aria-pressed="false" title="收藏当前剧集 (B)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>
              <span class="hg-fp-reaction-label" id="hg-fp-fav-label">收藏</span>
            </button>
            <div class="hg-fp-quality-wrap">
              <button class="hg-fp-btn" id="hg-fp-quality-btn" type="button" title="切换清晰度">自动 ▾</button>
              <div class="hg-fp-quality-menu" id="hg-fp-quality-menu" role="menu"></div>
            </div>
            <button class="hg-fp-btn" id="hg-fp-speed" type="button" title="切换倍速 ([ / ])">1x</button>
            <button class="hg-fp-btn" id="hg-fp-mini" type="button" title="打开独立小窗播放 (⌘⇧M)">小窗</button>
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-pin" type="button" title="窗口置顶 (${IS_MAC ? "⌘" : "Ctrl"}+Shift+T)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/></svg>
            </button>
            <button class="hg-fp-btn" id="hg-fp-drawer-btn" type="button" title="选集列表 (E)">选集</button>
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-fullscreen" type="button" title="全屏 / 退出全屏">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
            </button>
            <button class="hg-fp-btn hg-fp-icon-btn" id="hg-fp-help" type="button" title="快捷键说明 (?)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/></svg>
            </button>
          </div>
        </div>
      </div>
    `;

    const video = overlay.querySelector("#hg-native-video");
    const FP_SVG = {
      play: '<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>',
      pause: '<svg viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>',
      volHigh: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>',
      volLow: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>',
      volMute: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>',
    };
    const fpFmtTime = (sec) => {
      if (!Number.isFinite(sec) || sec < 0) return "00:00";
      const s = Math.floor(sec);
      return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
    };
    const fpPlayBtn = overlay.querySelector("#hg-fp-play");
    const fpMuteBtn = overlay.querySelector("#hg-fp-mute");
    const fpVolWrap = overlay.querySelector("#hg-fp-vol-wrap");
    const fpVolTrack = overlay.querySelector("#hg-fp-vol-track");
    const fpVolFill = overlay.querySelector("#hg-fp-vol-fill");
    const fpVolThumb = overlay.querySelector("#hg-fp-vol-thumb");
    const fpVolPct = overlay.querySelector("#hg-fp-vol-pct");
    const fpTimeCur = overlay.querySelector("#hg-fp-time-cur");
    const fpTimeDur = overlay.querySelector("#hg-fp-time-dur");
    const fpSeekTrack = overlay.querySelector("#hg-fp-seek-track");
    const fpSeekTip = overlay.querySelector("#hg-fp-seek-tip");
    const fpSeekBuf = overlay.querySelector("#hg-fp-seek-buf");
    const fpSeekFill = overlay.querySelector("#hg-fp-seek-fill");
    const fpSeekThumb = overlay.querySelector("#hg-fp-seek-thumb");

    const syncFpPlaybackUi = () => {
      if (fpPlayBtn) fpPlayBtn.innerHTML = video.paused ? FP_SVG.play : FP_SVG.pause;
      const eff = video.muted ? 0 : Math.max(0, Math.min(1, video.volume || 0));
      const pct = Math.round(eff * 100);
      if (fpMuteBtn) {
        fpMuteBtn.innerHTML = eff === 0 ? FP_SVG.volMute : eff < 0.5 ? FP_SVG.volLow : FP_SVG.volHigh;
      }
      if (fpVolPct) fpVolPct.textContent = `${pct}%`;
      if (fpVolFill) fpVolFill.style.height = `${pct}%`;
      if (fpVolThumb) fpVolThumb.style.bottom = `${pct}%`;
    };

    video.muted = readSavedMuted();
    video.volume = readSavedVolume();
    syncFpPlaybackUi();

    video.addEventListener("click", () => {
      if (video.paused) video.play().catch(() => {});
      else video.pause();
    });
    video.addEventListener("dblclick", () => {
      if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
      else overlay.requestFullscreen?.().catch(() => {});
    });
    video.addEventListener("play", () => {
      syncFpPlaybackUi();
      dmStartLoop();
    });
    video.addEventListener("volumechange", () => {
      saveAudioPrefs(video.muted, video.volume);
      syncFpPlaybackUi();
    });
    video.addEventListener("ended", () => {
      dmStopLoop();
      if (fullPlayer.open && fullPlayer.autoNext) {
        playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
      }
    });
    let fpSeeking = false;
    video.addEventListener("loadedmetadata", () => {
      if (fpTimeDur) fpTimeDur.textContent = fpFmtTime(video.duration);
    });
    video.addEventListener("timeupdate", () => {
      if (!fullPlayer.open || !fullPlayer.seriesId) return;
      const cur = video.currentTime || 0;
      const dur = video.duration || 0;
      if (fpTimeCur) fpTimeCur.textContent = fpFmtTime(cur);
      if (fpTimeDur) fpTimeDur.textContent = fpFmtTime(dur);
      if (!fpSeeking && dur > 0) {
        const pct = Math.max(0, Math.min(100, (cur / dur) * 100));
        if (fpSeekFill) fpSeekFill.style.width = `${pct}%`;
        if (fpSeekThumb) fpSeekThumb.style.left = `${pct}%`;
      }
      if (video.buffered && video.buffered.length > 0 && dur > 0 && fpSeekBuf) {
        const end = video.buffered.end(video.buffered.length - 1);
        fpSeekBuf.style.width = `${Math.max(0, Math.min(100, (end / dur) * 100))}%`;
      }
      const now = Date.now();
      if (now - fullPlayer.lastProgressSavedAt >= 3000) {
        fullPlayer.lastProgressSavedAt = now;
        const ep = fullPlayer.episodes[fullPlayer.currentIndex];
        if (ep && Number.isFinite(video.currentTime) && video.currentTime > 1) {
          saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, video.currentTime, {
            duration: video.duration,
          });
        }
      }
      reportCloudProgress(false);
    });
    video.addEventListener("pause", () => {
      syncFpPlaybackUi();
      dmStopLoop();
      if (fullPlayer.open) reportCloudProgress(true);
    });
    video.addEventListener("playing", () => {
      setFullPlayerStatus(false);
      dmStartLoop();
    });
    video.addEventListener("canplay", () => {
      if (fullPlayer.open && video.getAttribute("src")) {
        setFullPlayerStatus(false);
        dmStartLoop();
      }
    });
    video.addEventListener("seeking", () => {
      danmakuState.anim.lastTime = undefined;
      dmStartLoop();
    });
    video.addEventListener("seeked", () => {
      if (fullPlayer.open && video.getAttribute("src")) {
        setFullPlayerStatus(false);
        danmakuState.anim.lastTime = undefined;
        dmStartLoop();
      }
    });
    video.addEventListener("emptied", () => {
      dmStopLoop();
      dmClearActiveNodes();
    });
    video.addEventListener("error", () => {
      if (!fullPlayer.open || !video.getAttribute("src")) return;
      setFullPlayerStatus(true, "视频播放失败，请点击重试或切换集数", true);
    });

    overlay.querySelector("#hg-fp-prev").addEventListener("click", () => {
      playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
    });
    fpPlayBtn.addEventListener("click", () => {
      if (video.paused) video.play().catch(() => {});
      else video.pause();
    });
    overlay.querySelector("#hg-fp-next").addEventListener("click", () => {
      playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
    });

    // Seek bar hover timestamp + drag & click
    const updateFpSeekTip = (clientX) => {
      if (!fpSeekTip || !Number.isFinite(video.duration) || video.duration <= 0) {
        if (fpSeekTip) fpSeekTip.classList.remove("ready");
        return;
      }
      const rect = fpSeekTrack.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
      const clampedPx = Math.max(22, Math.min(rect.width - 22, ratio * rect.width));
      fpSeekTip.style.left = `${clampedPx}px`;
      fpSeekTip.textContent = fpFmtTime(ratio * video.duration);
      fpSeekTip.classList.add("ready");
    };
    const seekFpFromX = (clientX) => {
      const rect = fpSeekTrack.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
      const pct = ratio * 100;
      fpSeekFill.style.width = `${pct}%`;
      fpSeekThumb.style.left = `${pct}%`;
      updateFpSeekTip(clientX);
      if (Number.isFinite(video.duration) && video.duration > 0) {
        video.currentTime = ratio * video.duration;
      }
    };
    fpSeekTrack.addEventListener("pointerdown", (e) => {
      e.stopPropagation();
      fpSeeking = true;
      fpSeekTrack.classList.add("dragging");
      fpSeekTrack.setPointerCapture(e.pointerId);
      seekFpFromX(e.clientX);
    });
    fpSeekTrack.addEventListener("pointermove", (e) => {
      updateFpSeekTip(e.clientX);
      if (!fpSeeking) return;
      seekFpFromX(e.clientX);
    });
    fpSeekTrack.addEventListener("pointerup", (e) => {
      if (!fpSeeking) return;
      fpSeeking = false;
      fpSeekTrack.classList.remove("dragging");
      try { fpSeekTrack.releasePointerCapture(e.pointerId); } catch (_) {}
    });

    // Vertical volume popover + wheel adjust
    const setFpVolume = (v, toast = false) => {
      const clamped = Math.max(0, Math.min(1, Math.round(v * 100) / 100));
      video.volume = clamped;
      video.muted = clamped === 0;
      saveAudioPrefs(video.muted, video.volume);
      syncFpPlaybackUi();
      if (toast) showToast(`音量 ${Math.round(clamped * 100)}%`);
    };
    fpMuteBtn.addEventListener("click", () => {
      video.muted = !video.muted;
      if (!video.muted && video.volume === 0) video.volume = readSavedVolume();
      saveAudioPrefs(video.muted, video.volume);
      syncFpPlaybackUi();
    });
    let fpVolDragging = false;
    const updateFpVolFromY = (clientY) => {
      const rect = fpVolTrack.getBoundingClientRect();
      setFpVolume(1 - (clientY - rect.top) / Math.max(1, rect.height));
    };
    fpVolTrack.addEventListener("pointerdown", (e) => {
      e.stopPropagation();
      fpVolDragging = true;
      fpVolWrap.classList.add("dragging");
      fpVolTrack.setPointerCapture(e.pointerId);
      updateFpVolFromY(e.clientY);
    });
    fpVolTrack.addEventListener("pointermove", (e) => {
      if (!fpVolDragging) return;
      updateFpVolFromY(e.clientY);
    });
    fpVolTrack.addEventListener("pointerup", (e) => {
      if (!fpVolDragging) return;
      fpVolDragging = false;
      fpVolWrap.classList.remove("dragging");
      try { fpVolTrack.releasePointerCapture(e.pointerId); } catch (_) {}
    });
    fpVolWrap.addEventListener("wheel", (e) => {
      if (Math.abs(e.deltaY) < 2) return;
      e.preventDefault();
      e.stopPropagation();
      const cur = video.muted ? 0 : video.volume || 0;
      setFpVolume(cur + (e.deltaY < 0 ? 0.05 : -0.05), true);
    }, { passive: false });

    overlay.querySelector("#hg-fp-like").addEventListener("click", () => {
      toggleSeriesLike();
    });
    overlay.querySelector("#hg-fp-fav").addEventListener("click", () => {
      toggleSeriesFavorite();
    });
    overlay.querySelector("#hg-fp-pin").addEventListener("click", () => {
      invoke("toggle_always_on_top")
        .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
        .catch(() => {});
    });
    overlay.querySelector("#hg-fp-fullscreen").addEventListener("click", () => {
      if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
      else overlay.requestFullscreen?.().catch(() => {});
    });
    overlay.querySelector("#hg-fp-help").addEventListener("click", () => {
      toggleHelpModal();
    });
    overlay.querySelector("#hg-fp-quality-btn").addEventListener("click", (e) => {
      e.stopPropagation();
      toggleDanmakuPopover(false);
      toggleQualityMenu();
    });
    overlay.querySelector("#hg-fp-dm-toggle").addEventListener("click", (e) => {
      e.stopPropagation();
      toggleDanmakuEnabled(false);
    });
    overlay.querySelector("#hg-fp-dm-settings-btn").addEventListener("click", (e) => {
      e.stopPropagation();
      toggleDanmakuPopover();
    });
    overlay.querySelector("#hg-fp-dm-close").addEventListener("click", (e) => {
      e.stopPropagation();
      toggleDanmakuPopover(false);
    });
    overlay.querySelector("#hg-fp-dm-popover").addEventListener("click", (e) => {
      e.stopPropagation();
    });
    overlay.querySelector("#hg-fp-dm-popover").addEventListener("wheel", (e) => {
      e.stopPropagation();
    });
    overlay.querySelector("#hg-fp-dm-retry").addEventListener("click", (e) => {
      e.stopPropagation();
      const ep = fullPlayer.episodes[fullPlayer.currentIndex];
      if (fullPlayer.seriesId && ep) {
        loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, true);
      }
    });
    overlay.querySelector("#hg-dm-opacity").addEventListener("input", (e) => {
      updateDanmakuSettings({ opacity: Number(e.target.value) });
    });
    overlay.querySelector("#hg-dm-fontsize").addEventListener("input", (e) => {
      updateDanmakuSettings({ fontSize: Number(e.target.value) }, { relayout: true });
    });
    overlay.querySelector("#hg-dm-speed").addEventListener("input", (e) => {
      updateDanmakuSettings({ speed: Number(e.target.value) });
    });
    overlay.querySelector("#hg-dm-area").addEventListener("change", (e) => {
      updateDanmakuSettings({ area: e.target.value }, { relayout: true });
    });
    overlay.querySelector("#hg-dm-density").addEventListener("change", (e) => {
      updateDanmakuSettings({ density: e.target.value }, { relayout: true });
    });
    overlay.querySelector("#hg-dm-motion").addEventListener("change", (e) => {
      updateDanmakuSettings({ motionMode: e.target.value }, { relayout: true });
    });
    overlay.querySelector("#hg-dm-sensitive").addEventListener("change", (e) => {
      updateDanmakuSettings({ sensitiveFilter: !!e.target.checked }, { filterActive: true });
    });
    overlay.querySelector("#hg-dm-blocked").addEventListener("input", (e) => {
      updateDanmakuSettings({ blockedWords: e.target.value }, { filterActive: true });
    });
    overlay.querySelector("#hg-dm-reset").addEventListener("click", () => {
      const keepEnabled = danmakuState.settings.enabled;
      updateDanmakuSettings({ ...DEFAULT_DANMAKU_SETTINGS, enabled: keepEnabled }, { relayout: true });
      showToast("已恢复默认弹幕设置");
    });
    overlay.addEventListener("click", (e) => {
      if (fullPlayer.qualityMenuOpen && !e.target.closest(".hg-fp-quality-wrap")) {
        toggleQualityMenu(false);
      }
      if (danmakuState.popoverOpen && !e.target.closest("#hg-fp-dm-wrap")) {
        toggleDanmakuPopover(false);
      }
    });
    overlay.querySelector("#hg-fp-mini-return").addEventListener("click", () => {
      invoke("close_mini_player")
        .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
        .catch(() => {});
    });
    overlay.querySelector("#hg-fp-mini").addEventListener("click", () => {
      if (desktopState.mini_mode) {
        invoke("close_mini_player")
          .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
          .catch(() => {});
      } else {
        requestOpenMini();
      }
    });
    overlay.querySelector("#hg-fp-speed").addEventListener("click", () => {
      const idx = SPEEDS.indexOf(fullPlayer.playbackRate);
      const next = SPEEDS[(idx + 1) % SPEEDS.length];
      setFullPlayerSpeed(next);
    });
    overlay.querySelector("#hg-fp-autonext").addEventListener("click", () => {
      fullPlayer.autoNext = !fullPlayer.autoNext;
      localStorage.setItem(AUTO_NEXT_KEY, fullPlayer.autoNext ? "1" : "0");
      syncFullPlayerHeaderButtons();
      showToast(fullPlayer.autoNext ? "🔁 已开启自动连播" : "已关闭自动连播");
    });
    overlay.querySelector("#hg-fp-drawer-btn").addEventListener("click", () => {
      toggleFullPlayerDrawer();
    });
    overlay.querySelector("#hg-fp-history").addEventListener("click", () => {
      toggleHistoryModal();
    });
    overlay.querySelector("#hg-fp-close").addEventListener("click", () => {
      closeFullPlayer();
    });
    overlay.querySelector("#hg-fp-retry").addEventListener("click", () => {
      playFullEpisodeByIndex(fullPlayer.currentIndex, { forceReload: true });
    });

    // Mouse wheel / trackpad vertical scroll on video stage switches previous/next episode
    let lastWheelSwitchAt = 0;
    const stageEl = overlay.querySelector(".hg-fp-stage");
    const dmLayerEl = overlay.querySelector("#hg-fp-danmaku");
    if (dmLayerEl && typeof ResizeObserver === "function") {
      danmakuState.width = dmLayerEl.clientWidth;
      danmakuState.height = dmLayerEl.clientHeight;
      danmakuState.resizeObserver = new ResizeObserver(() => {
        dmResizeLayer(dmLayerEl.clientWidth, dmLayerEl.clientHeight);
      });
      danmakuState.resizeObserver.observe(dmLayerEl);
    }
    stageEl.addEventListener(
      "wheel",
      (e) => {
        if (!fullPlayer.open || fullPlayer.qualityMenuOpen || danmakuState.popoverOpen) return;
        if (Math.abs(e.deltaY) < 18 || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
        e.preventDefault();
        const now = Date.now();
        if (now - lastWheelSwitchAt < 450) return;
        lastWheelSwitchAt = now;
        if (e.deltaY > 0) {
          playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
        } else {
          playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
        }
      },
      { passive: false }
    );

    document.body.appendChild(overlay);
    syncFullPlayerHeaderButtons();
    syncDanmakuUi();
    return overlay;
  }

  function setFullPlayerStatus(visible, message = "", isError = false) {
    const box = document.getElementById("hg-fp-status");
    const spinner = document.getElementById("hg-fp-spinner");
    const text = document.getElementById("hg-fp-status-text");
    const retry = document.getElementById("hg-fp-retry");
    if (!box) return;
    box.classList.toggle("show", !!visible);
    if (text && message) text.textContent = message;
    if (spinner) spinner.style.display = isError ? "none" : "block";
    if (retry) retry.style.display = isError ? "inline-flex" : "none";
  }

  function setFullPlayerSpeed(rate) {
    fullPlayer.playbackRate = rate;
    const video = document.getElementById("hg-native-video");
    if (video) video.playbackRate = rate;
    syncFullPlayerHeaderButtons();
    showToast(`⚡ 倍速 ${rate}x`);
  }

  function toggleFullPlayerDrawer(force) {
    const drawer = document.getElementById("hg-fp-drawer");
    if (!drawer) return;
    fullPlayer.drawerOpen = typeof force === "boolean" ? force : !fullPlayer.drawerOpen;
    drawer.classList.toggle("collapsed", !fullPlayer.drawerOpen);
    syncFullPlayerHeaderButtons();
  }

  function toggleQualityMenu(force) {
    const menu = document.getElementById("hg-fp-quality-menu");
    if (!menu) return;
    fullPlayer.qualityMenuOpen = typeof force === "boolean" ? force : !fullPlayer.qualityMenuOpen;
    if (fullPlayer.qualityMenuOpen) renderQualityMenu();
    menu.classList.toggle("open", fullPlayer.qualityMenuOpen);
  }

  function formatQualityLabel(id) {
    if (!id || id === "auto") return "自动";
    return String(id).toUpperCase();
  }

  function renderQualityMenu() {
    const menu = document.getElementById("hg-fp-quality-menu");
    if (!menu) return;
    menu.innerHTML = "";

    const options = [
      { id: "auto", label: "自动（最高画质）", sub: fullPlayer.activeQuality ? formatQualityLabel(fullPlayer.activeQuality) : "" },
    ];
    const tiers = Array.isArray(fullPlayer.availableQualities) && fullPlayer.availableQualities.length
      ? fullPlayer.availableQualities
      : [
          { id: "1080p", label: "1080P", codec: "" },
          { id: "720p", label: "720P", codec: "" },
          { id: "540p", label: "540P", codec: "" },
          { id: "360p", label: "360P", codec: "" },
        ];
    tiers.forEach((tier) => {
      options.push({
        id: String(tier.id || "").toLowerCase(),
        label: tier.label || formatQualityLabel(tier.id),
        sub: tier.codec ? String(tier.codec).toUpperCase() : "",
      });
    });

    options.forEach((opt) => {
      const btn = document.createElement("button");
      btn.type = "button";
      const isSelected = fullPlayer.preferredQuality === opt.id;
      btn.className = "hg-fp-quality-item" + (isSelected ? " active" : "");
      btn.innerHTML = `<span>${opt.label}</span><span class="hg-fp-quality-sub">${isSelected ? "✓ " : ""}${opt.sub || ""}</span>`;
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        selectFullPlayerQuality(opt.id);
      });
      menu.appendChild(btn);
    });
  }

  function selectFullPlayerQuality(qualityId) {
    const normalized = VALID_FULLPLAY_QUALITIES.has(qualityId) ? qualityId : "auto";
    toggleQualityMenu(false);
    if (fullPlayer.preferredQuality === normalized) return;
    fullPlayer.preferredQuality = normalized;
    try {
      localStorage.setItem(FULLPLAY_QUALITY_KEY, normalized);
    } catch (_) {}
    syncFullPlayerHeaderButtons();

    const video = document.getElementById("hg-native-video");
    const curTime = video && Number.isFinite(video.currentTime) ? video.currentTime : 0;
    const wasPaused = video ? video.paused : false;
    showToast(`🎞 正在切换清晰度：${normalized === "auto" ? "自动最高" : formatQualityLabel(normalized)}`);
    playFullEpisodeByIndex(fullPlayer.currentIndex, {
      resumeTime: curTime,
      autoPlay: !wasPaused,
    });
  }

  function syncFullPlayerHeaderButtons() {
    const speedBtn = document.getElementById("hg-fp-speed");
    const qualityBtn = document.getElementById("hg-fp-quality-btn");
    const autoBtn = document.getElementById("hg-fp-autonext");
    const drawerBtn = document.getElementById("hg-fp-drawer-btn");
    if (speedBtn) speedBtn.textContent = `${fullPlayer.playbackRate}x`;
    if (qualityBtn) {
      const shown = fullPlayer.preferredQuality === "auto"
        ? (fullPlayer.activeQuality ? `自动·${formatQualityLabel(fullPlayer.activeQuality)}` : "自动")
        : formatQualityLabel(fullPlayer.activeQuality || fullPlayer.preferredQuality);
      qualityBtn.textContent = `${shown} ▾`;
    }
    const pinFpBtn = document.getElementById("hg-fp-pin");
    if (pinFpBtn) {
      pinFpBtn.classList.toggle("is-on", !!desktopState.always_on_top);
    }
    const miniFpBtn = document.getElementById("hg-fp-mini");
    if (miniFpBtn) {
      miniFpBtn.classList.toggle("is-on", !!desktopState.mini_mode);
      miniFpBtn.textContent = desktopState.mini_mode ? "关小窗" : "小窗";
    }
    if (autoBtn) autoBtn.classList.toggle("is-on", fullPlayer.autoNext);
    if (drawerBtn) drawerBtn.classList.toggle("is-on", fullPlayer.drawerOpen);
    syncReactionButtons();
  }

  function syncReactionButtons() {
    const likeBtn = document.getElementById("hg-fp-like");
    const likeLabel = document.getElementById("hg-fp-like-label");
    if (likeBtn) {
      const liked = !!fullPlayer.liked;
      likeBtn.classList.toggle("is-liked", liked);
      likeBtn.setAttribute("aria-pressed", liked ? "true" : "false");
      likeBtn.title = liked ? "取消点赞 (L)" : "点赞当前剧集 (L)";
      const svg = likeBtn.querySelector("svg");
      if (svg) svg.setAttribute("fill", liked ? "currentColor" : "none");
      if (likeLabel) likeLabel.textContent = liked ? "已赞" : "点赞";
    }
    const favBtn = document.getElementById("hg-fp-fav");
    const favLabel = document.getElementById("hg-fp-fav-label");
    if (favBtn) {
      const favorited = !!fullPlayer.favorited;
      favBtn.classList.toggle("is-favorited", favorited);
      favBtn.setAttribute("aria-pressed", favorited ? "true" : "false");
      favBtn.title = favorited ? "取消收藏 (B)" : "收藏当前剧集 (B)";
      const svg = favBtn.querySelector("svg");
      if (svg) svg.setAttribute("fill", favorited ? "currentColor" : "none");
      if (favLabel) favLabel.textContent = favorited ? "已藏" : "收藏";
    }
  }

  async function loadSeriesReactionStatus(seriesId) {
    const sid = String(seriesId || "").trim();
    const seq = ++fullPlayer.reactionSeq;
    const likeEpoch = ++fullPlayer.likeSeq;
    const favEpoch = ++fullPlayer.favSeq;
    fullPlayer.reactionSeriesId = sid;
    fullPlayer.liked = false;
    fullPlayer.favorited = false;
    fullPlayer.reactionSignedIn = null;
    fullPlayer.likeBusy = false;
    fullPlayer.favoriteBusy = false;
    syncReactionButtons();
    if (!sid) return;
    try {
      const res = await invoke("get_series_reaction_status", { seriesId: sid });
      if (seq !== fullPlayer.reactionSeq || fullPlayer.seriesId !== sid) return;
      fullPlayer.reactionSignedIn = !!res?.signed_in;
      if (res?.signed_in) {
        // Never let a slower initial status fetch overwrite a newer user click.
        if (res.like_known && likeEpoch === fullPlayer.likeSeq) {
          fullPlayer.liked = !!res.liked;
        }
        if (res.favorite_known && favEpoch === fullPlayer.favSeq) {
          fullPlayer.favorited = !!res.favorited;
        }
      }
      syncReactionButtons();
    } catch (err) {
      console.warn("[HG] get_series_reaction_status failed:", err);
    }
  }

  async function toggleSeriesLike() {
    if (!fullPlayer.open || !fullPlayer.seriesId || fullPlayer.likeBusy) return;
    if (fullPlayer.reactionSignedIn === false) {
      showToast("请先登录红果账号后再点赞");
      return;
    }
    const sid = String(fullPlayer.seriesId);
    const ep = fullPlayer.episodes[fullPlayer.currentIndex];
    const prev = !!fullPlayer.liked;
    const next = !prev;
    const seq = fullPlayer.reactionSeq;
    const likeEpoch = ++fullPlayer.likeSeq;
    fullPlayer.likeBusy = true;
    // Optimistic update: reflect the new state immediately and revert on failure.
    fullPlayer.liked = next;
    syncReactionButtons();
    try {
      const res = await invoke("set_series_like", {
        seriesId: sid,
        videoId: ep?.vid || null,
        liked: next,
      });
      if (seq !== fullPlayer.reactionSeq || likeEpoch !== fullPlayer.likeSeq || fullPlayer.seriesId !== sid) return;
      if (res && res.signed_in === false) {
        fullPlayer.reactionSignedIn = false;
        fullPlayer.liked = prev;
        showToast("请先登录红果账号后再点赞");
        return;
      }
      if (!res?.ok) {
        console.warn("[HG] set_series_like failed:", res);
        fullPlayer.liked = typeof res?.active === "boolean" ? res.active : prev;
        showToast(res?.error || (next ? "点赞失败，已恢复状态" : "取消点赞失败，已恢复状态"), 2600);
        return;
      }
      fullPlayer.reactionSignedIn = true;
      fullPlayer.liked = !!res.active;
    } catch (err) {
      if (seq !== fullPlayer.reactionSeq || likeEpoch !== fullPlayer.likeSeq || fullPlayer.seriesId !== sid) return;
      console.warn("[HG] set_series_like threw:", err);
      fullPlayer.liked = prev;
      const msg = typeof err === "string" ? err : err?.message || "点赞操作失败";
      showToast(`${msg}，已恢复状态`, 2600);
    } finally {
      if (seq === fullPlayer.reactionSeq && fullPlayer.seriesId === sid) {
        fullPlayer.likeBusy = false;
        syncReactionButtons();
      }
    }
  }

  async function toggleSeriesFavorite() {
    if (!fullPlayer.open || !fullPlayer.seriesId || fullPlayer.favoriteBusy) return;
    if (fullPlayer.reactionSignedIn === false) {
      showToast("请先登录红果账号后再收藏");
      return;
    }
    const sid = String(fullPlayer.seriesId);
    const prev = !!fullPlayer.favorited;
    const next = !prev;
    const seq = fullPlayer.reactionSeq;
    const favEpoch = ++fullPlayer.favSeq;
    fullPlayer.favoriteBusy = true;
    // Optimistic update: reflect the new state immediately and revert on failure.
    fullPlayer.favorited = next;
    syncReactionButtons();
    try {
      const res = await invoke("set_account_favorite", {
        seriesId: sid,
        favorite: next,
      });
      if (seq !== fullPlayer.reactionSeq || favEpoch !== fullPlayer.favSeq || fullPlayer.seriesId !== sid) return;
      if (res && res.signed_in === false) {
        fullPlayer.reactionSignedIn = false;
        fullPlayer.favorited = prev;
        showToast("请先登录红果账号后再收藏");
        return;
      }
      if (!res?.ok) {
        console.warn("[HG] set_account_favorite failed:", res);
        fullPlayer.favorited = typeof res?.active === "boolean" ? res.active : prev;
        showToast(res?.error || (next ? "收藏失败，已恢复状态" : "取消收藏失败，已恢复状态"), 2600);
        return;
      }
      fullPlayer.reactionSignedIn = true;
      fullPlayer.favorited = !!res.active;
    } catch (err) {
      if (seq !== fullPlayer.reactionSeq || favEpoch !== fullPlayer.favSeq || fullPlayer.seriesId !== sid) return;
      console.warn("[HG] set_account_favorite threw:", err);
      fullPlayer.favorited = prev;
      const msg = typeof err === "string" ? err : err?.message || "收藏操作失败";
      showToast(`${msg}，已恢复状态`, 2600);
    } finally {
      if (seq === fullPlayer.reactionSeq && fullPlayer.seriesId === sid) {
        fullPlayer.favoriteBusy = false;
        syncReactionButtons();
      }
    }
  }

  function renderFullEpisodeGrid() {
    const grid = document.getElementById("hg-fp-grid");
    const count = document.getElementById("hg-fp-drawer-count");
    if (!grid) return;
    if (count) count.textContent = `全集选集（共 ${fullPlayer.episodes.length} 集）`;
    grid.innerHTML = "";
    const frag = document.createDocumentFragment();
    fullPlayer.episodes.forEach((ep, idx) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "hg-ep-item" + (idx === fullPlayer.currentIndex ? " active" : "");
      btn.textContent = String(ep.vid_index || idx + 1);
      btn.title = ep.title || `第 ${ep.vid_index || idx + 1} 集`;
      btn.dataset.epIdx = String(idx);
      btn.addEventListener("click", () => {
        playFullEpisodeByIndex(idx);
        if (desktopState.mini_mode) toggleFullPlayerDrawer(false);
      });
      frag.appendChild(btn);
    });
    grid.appendChild(frag);
    const activeEl = grid.querySelector(".hg-ep-item.active");
    if (activeEl) activeEl.scrollIntoView({ block: "nearest" });
  }

  function highlightActiveEpisodeButton() {
    const grid = document.getElementById("hg-fp-grid");
    if (!grid) return;
    grid.querySelectorAll(".hg-ep-item").forEach((el) => {
      const active = Number(el.dataset.epIdx) === fullPlayer.currentIndex;
      el.classList.toggle("active", active);
      if (active) el.scrollIntoView({ block: "nearest" });
    });
  }

  async function playFullEpisodeByIndex(index, { resumeTime = 0, autoPlay = true } = {}) {
    if (!fullPlayer.open || !fullPlayer.episodes.length) return;
    if (index < 0) {
      showToast("已经是第 1 集了");
      return;
    }
    if (index >= fullPlayer.episodes.length) {
      reportCloudProgress(true);
      showToast("🎉 已看完最后一集");
      return;
    }

    reportCloudProgress(true);
    const seq = ++fullPlayer.requestSeq;
    fullPlayer.currentIndex = index;
    const ep = fullPlayer.episodes[index];
    const nextEp = fullPlayer.episodes[index + 1] || null;
    const nextEp2 = fullPlayer.episodes[index + 2] || null;

    const epTag = document.getElementById("hg-fp-ep-tag");
    const codecTag = document.getElementById("hg-fp-codec-tag");
    if (epTag) epTag.textContent = `第 ${ep.vid_index} / ${fullPlayer.episodes.length} 集`;
    if (codecTag) codecTag.textContent = "解析中...";
    highlightActiveEpisodeButton();
    setFullPlayerStatus(true, `正在准备第 ${ep.vid_index} 集（原生硬解）...`, false);

    const video = document.getElementById("hg-native-video");
    if (video) {
      video.pause();
      video.removeAttribute("src");
      video.load();
    }

    // Reset danmaku for this episode and prefetch immediately if enabled
    const sameEpisodeLoaded =
      danmakuState.seriesId === String(fullPlayer.seriesId) &&
      danmakuState.vid === String(ep.vid) &&
      danmakuState.loaded &&
      !danmakuState.error;
    if (sameEpisodeLoaded) {
      dmStopLoop();
      dmClearActiveNodes();
    } else {
      dmResetEpisode(fullPlayer.seriesId, ep.vid);
      if (danmakuState.settings.enabled && !desktopState.mini_mode) {
        loadEpisodeDanmaku(fullPlayer.seriesId, ep.vid, false);
      }
    }

    try {
      const res = await invoke("resolve_episode_stream", {
        seriesId: fullPlayer.seriesId,
        vid: ep.vid,
        quality: fullPlayer.preferredQuality,
        nextVid: nextEp ? nextEp.vid : null,
        nextVid2: nextEp2 ? nextEp2.vid : null,
      });
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;

      fullPlayer.activeQuality = String(res?.quality || "").toLowerCase();
      fullPlayer.availableQualities = Array.isArray(res?.available_qualities) ? res.available_qualities : [];
      syncFullPlayerHeaderButtons();

      const codecLabel = String(res?.codec || "mp4").toUpperCase();
      const qualityLabel = String(res?.quality || (res?.height ? `${Math.min(res.width || 0, res.height)}p` : "HD")).toUpperCase();
      if (codecTag) codecTag.textContent = `${qualityLabel} · ${codecLabel} 硬解`;

      if (!res?.stream_url || !video) {
        throw new Error("未返回有效播放流地址");
      }

      saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, resumeTime);
      const bustUrl = `${res.stream_url}&_s=${seq}`;
      video.playbackRate = fullPlayer.playbackRate;

      const onMeta = () => {
        if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
        video.playbackRate = fullPlayer.playbackRate;
        const shouldSeek = resumeTime > 1 && Number.isFinite(video.duration) && resumeTime < video.duration - 1;
        if (shouldSeek) {
          const onSeeked = () => {
            if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
            setFullPlayerStatus(false);
            if (autoPlay) video.play().catch(() => {});
            else video.pause();
          };
          video.addEventListener("seeked", onSeeked, { once: true });
          video.currentTime = resumeTime;
        } else {
          setFullPlayerStatus(false);
          if (autoPlay) video.play().catch(() => {});
          else video.pause();
        }
      };
      video.addEventListener("loadedmetadata", onMeta, { once: true });
      video.src = bustUrl;
      video.load();
    } catch (err) {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      const msg = typeof err === "string" ? err : err?.message || "解析片源失败";
      if (codecTag) codecTag.textContent = "加载失败";
      setFullPlayerStatus(true, `第 ${ep.vid_index} 集加载失败：${msg}`, true);
    }
  }

  async function openFullPlayer(explicitSeriesId, resumeOverride = null) {
    const seriesId = explicitSeriesId || detectCurrentSeriesId();
    if (!seriesId) {
      showToast("请先点进一部短剧的详情页或播放页");
      return;
    }

    const overlay = ensureFullPlayerOverlay();
    if (!overlay) return;

    // Pause underlying official web video so audio never doubles
    document.querySelectorAll("video").forEach((v) => {
      if (v.id !== "hg-native-video") {
        try { v.pause(); } catch (_) {}
      }
    });

    fullPlayer.open = true;
    fullPlayer.seriesId = String(seriesId);
    fullPlayer.seriesCover = "";
    fullPlayer.seriesTotal = 0;
    fullPlayer.lastCloudSyncKey = "";
    document.documentElement.classList.add("hg-fullplay-open");
    overlay.classList.add("open");
    toggleFullPlayerDrawer(!desktopState.mini_mode);
    syncFullPlayerHeaderButtons();
    syncHistoryFab();
    loadSeriesReactionStatus(seriesId);

    const titleEl = document.getElementById("hg-fp-title");
    if (titleEl) titleEl.textContent = "正在加载全集目录...";
    setFullPlayerStatus(true, "正在拉取 App 全集目录...", false);

    const seq = ++fullPlayer.requestSeq;
    const webEpNum = resumeOverride ? null : getCurrentEpisodeNumber();
    const shouldCheckCloud = !resumeOverride && !(webEpNum && webEpNum > 1);
    const cloudProgressPromise = shouldCheckCloud
      ? Promise.race([
          invoke("get_cloud_progress", { seriesId: String(seriesId) }).catch(() => null),
          new Promise((resolve) => setTimeout(() => resolve(null), 1500)),
        ])
      : Promise.resolve(null);

    try {
      const [data, cloudProg] = await Promise.all([
        invoke("fetch_full_episodes", { seriesId: String(seriesId) }),
        cloudProgressPromise,
      ]);
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;

      const episodes = Array.isArray(data?.episodes) ? data.episodes : [];
      if (!episodes.length) throw new Error("未获取到该剧集的分集列表");

      fullPlayer.seriesTitle = data.series_title || "红果短剧";
      fullPlayer.seriesCover = typeof data.cover === "string" ? data.cover : "";
      fullPlayer.seriesTotal = Number(data.total) || episodes.length;
      fullPlayer.episodes = episodes;
      if (titleEl) titleEl.textContent = fullPlayer.seriesTitle;

      // Determine starting episode: explicit history click > web current episode > newer(cloud, local) > episode 1
      const localSaved = readProgressMap()[String(seriesId)];
      let bestSaved = null;
      if (resumeOverride) {
        bestSaved = {
          vid: resumeOverride.vid ? String(resumeOverride.vid) : "",
          vid_index: Number(resumeOverride.vidIndex ?? resumeOverride.vid_index) || 1,
          time: Math.max(0, Number(resumeOverride.time ?? resumeOverride.current_time) || 0),
        };
      } else if (cloudProg && localSaved) {
        const cloudTs = Number(cloudProg.updated_at) || 0;
        const localTs = Number(localSaved.updatedAt) || 0;
        bestSaved =
          cloudTs >= localTs
            ? {
                vid: String(cloudProg.vid || ""),
                vid_index: Number(cloudProg.vid_index) || 1,
                time: Number(cloudProg.current_time) || 0,
              }
            : localSaved;
      } else if (cloudProg) {
        bestSaved = {
          vid: String(cloudProg.vid || ""),
          vid_index: Number(cloudProg.vid_index) || 1,
          time: Number(cloudProg.current_time) || 0,
        };
      } else if (localSaved) {
        bestSaved = localSaved;
      }

      let startIdx = 0;
      let resumeTime = 0;
      if (webEpNum && webEpNum > 1) {
        const found = episodes.findIndex((e) => Number(e.vid_index) === webEpNum);
        if (found >= 0) startIdx = found;
      } else if (bestSaved) {
        const found = episodes.findIndex(
          (e) =>
            (bestSaved.vid && String(e.vid) === String(bestSaved.vid)) ||
            (bestSaved.vid_index && Number(e.vid_index) === Number(bestSaved.vid_index))
        );
        if (found >= 0) {
          startIdx = found;
          resumeTime = Number(bestSaved.time) || 0;
        }
      }

      fullPlayer.currentIndex = startIdx;
      renderFullEpisodeGrid();
      await playFullEpisodeByIndex(startIdx, { resumeTime });
    } catch (err) {
      if (seq !== fullPlayer.requestSeq || !fullPlayer.open) return;
      const msg = typeof err === "string" ? err : err?.message || "拉取全集失败";
      if (titleEl) titleEl.textContent = "加载失败";
      setFullPlayerStatus(true, `拉取全集目录失败：${msg}`, true);
    }
  }

  function closeFullPlayer() {
    if (!fullPlayer.open) return;
    reportCloudProgress(true);
    toggleQualityMenu(false);
    toggleDanmakuPopover(false);
    dmResetEpisode("", "");
    fullPlayer.dismissedSeriesId = fullPlayer.seriesId;
    fullPlayer.open = false;
    fullPlayer.requestSeq += 1;
    fullPlayer.reactionSeq += 1;
    fullPlayer.likeBusy = false;
    fullPlayer.favoriteBusy = false;
    document.documentElement.classList.remove("hg-fullplay-open");
    const overlay = document.getElementById("hg-full-player-overlay");
    if (overlay) overlay.classList.remove("open");
    const video = document.getElementById("hg-native-video");
    if (video) {
      try {
        const ep = fullPlayer.episodes[fullPlayer.currentIndex];
        if (fullPlayer.seriesId && ep && Number.isFinite(video.currentTime) && video.currentTime > 1) {
          saveSeriesProgress(fullPlayer.seriesId, ep.vid, ep.vid_index, video.currentTime, {
            duration: video.duration,
          });
        }
        video.pause();
        video.removeAttribute("src");
        video.load();
      } catch (_) {}
    }
    syncFullPlayerHeaderButtons();
    syncHistoryFab();
  }

  // ---- 播放记录抽屉（本机 + 红果账号云端同步）----
  function formatClockSec(sec) {
    if (!Number.isFinite(sec) || sec <= 0) return "";
    const s = Math.floor(sec);
    const m = Math.floor(s / 60);
    const r = s % 60;
    return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
  }

  function formatRelativeTs(ts) {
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

  function getLocalHistoryItems() {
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

  function buildVisibleHistoryItems() {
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
            vid: preferLocal ? (item.vid || existing.vid) : (existing.vid || item.vid),
            vid_index: preferLocal ? (item.vid_index || existing.vid_index) : (existing.vid_index || item.vid_index),
            current_time: preferLocal ? item.current_time : existing.current_time,
            duration: preferLocal ? (item.duration || existing.duration) : (existing.duration || item.duration),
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
      (item) =>
        (item.series_title || "").toLowerCase().includes(q) ||
        item.series_id.includes(q)
    );
  }

  function ensureHistoryModal() {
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

  async function refreshCloudWatchHistory(showFeedback = false) {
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
        showToast(historyDrawer.signedIn ? `已刷新 ${historyDrawer.cloudItems.length} 条云端记录` : "未登录红果账号，仅展示本机记录");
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

  function renderHistoryHeaderStatus() {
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

  async function deleteHistoryEntry(item) {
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

  function renderHistoryList() {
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

  function toggleHistoryModal(forceState) {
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

  function toggleHelpModal(forceState) {
    let modal = document.getElementById("hg-shortcut-modal");
    if (!modal && document.body) {
      const mod = IS_MAC ? "⌘" : "Ctrl";
      modal = document.createElement("div");
      modal.id = "hg-shortcut-modal";
      modal.innerHTML = `
        <div class="hg-modal-card" role="dialog" aria-label="桌面端快捷键说明">
          <div class="hg-modal-head">
            <div class="hg-modal-title">红果短剧桌面端 · 快捷键</div>
            <button class="hg-modal-close" type="button" aria-label="关闭">✕</button>
          </div>
          <div class="hg-grid">
            <div class="hg-row"><span>老板键（全局隐藏并暂停静音）</span><kbd>${mod} + Shift + H</kbd></div>
            <div class="hg-row"><span>独立小窗播放（全局开关）</span><kbd>${mod} + Shift + M</kbd></div>
            <div class="hg-row"><span>窗口置顶（全局切换）</span><kbd>${mod} + Shift + T</kbd></div>
            <div class="hg-row"><span>全集硬解播放（解锁全集）</span><kbd>U</kbd></div>
            <div class="hg-row"><span>下一集 / 上一集</span><span><kbd>↓</kbd> / <kbd>↑</kbd> · <kbd>J</kbd> / <kbd>K</kbd> · 滚轮</span></div>
            <div class="hg-row"><span>小窗内横/竖方向（自动/竖/横）</span><kbd>R</kbd></div>
            <div class="hg-row"><span>播放 / 暂停</span><kbd>Space</kbd></div>
            <div class="hg-row"><span>快进 / 快退</span><span><kbd>→</kbd> / <kbd>←</kbd></span></div>
            <div class="hg-row"><span>调节倍速（0.75x ~ 3x）</span><span><kbd>[</kbd> / <kbd>]</kbd></span></div>
            <div class="hg-row"><span>静音切换 / 清屏 / 全屏 / 选集</span><span><kbd>M</kbd> <kbd>C</kbd> <kbd>F</kbd> <kbd>E</kbd></span></div>
            <div class="hg-row"><span>开启 / 关闭弹幕（全集播放器内）</span><kbd>D</kbd></div>
            <div class="hg-row"><span>点赞 / 收藏（全集播放器内）</span><span><kbd>L</kbd> / <kbd>B</kbd></span></div>
            <div class="hg-row"><span>打开 / 关闭播放记录（本机 + 云端）</span><kbd>H</kbd></div>
            <div class="hg-row"><span>打开 / 关闭此帮助面板</span><kbd>?</kbd></div>
          </div>
          <div class="hg-modal-foot">
            <span id="hg-help-version">当前版本</span>
            <button class="hg-modal-foot-btn" id="hg-help-check-update" type="button">检查更新</button>
          </div>
        </div>
      `;
      modal.addEventListener("click", (e) => {
        if (e.target === modal || e.target.closest(".hg-modal-close")) {
          modal.classList.remove("open");
        }
      });
      const updBtn = modal.querySelector("#hg-help-check-update");
      if (updBtn) {
        updBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          modal.classList.remove("open");
          openUpdateModal(true);
        });
      }
      document.body.appendChild(modal);
    }
    if (!modal) return;
    const verEl = modal.querySelector("#hg-help-version");
    if (verEl && updateUi.snapshot?.current_version) {
      verEl.textContent = `当前版本 v${updateUi.snapshot.current_version}`;
    }
    if (typeof forceState === "boolean") {
      modal.classList.toggle("open", forceState);
    } else {
      modal.classList.toggle("open");
    }
  }

  const updateUi = {
    open: false,
    snapshot: null,
  };

  function formatByteSize(bytes) {
    const n = Number(bytes) || 0;
    if (n <= 0) return "0 B";
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
    return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function ensureUpdatePill() {
    if (!document.body) return null;
    let pill = document.getElementById("hg-update-pill");
    if (!pill) {
      pill = document.createElement("button");
      pill.id = "hg-update-pill";
      pill.type = "button";
      pill.title = "点击查看新版本并在线更新";
      const dot = document.createElement("span");
      dot.className = "hg-upd-dot";
      const text = document.createElement("span");
      text.id = "hg-update-pill-text";
      pill.appendChild(dot);
      pill.appendChild(text);
      pill.addEventListener("click", () => openUpdateModal(false));
      document.body.appendChild(pill);
    }
    return pill;
  }

  function syncUpdatePill() {
    const pill = ensureUpdatePill();
    if (!pill) return;
    const snap = updateUi.snapshot;
    const textEl = pill.querySelector("#hg-update-pill-text");
    if (!snap || !snap.update || updateUi.open || desktopState.mini_mode) {
      pill.classList.remove("show");
      return;
    }
    const st = snap.status;
    let label = "";
    if (st === "downloading") {
      const pct = Math.round(Number(snap.percent) || 0);
      label = `更新下载中 ${pct}%`;
    } else if (st === "verifying") {
      label = "更新校验中...";
    } else if (st === "ready") {
      label = `v${snap.update.version} 已就绪 · 点击安装`;
    } else if (st === "available" && snap.silent_available) {
      label = `发现新版本 v${snap.update.version}`;
    }
    if (label && textEl) {
      textEl.textContent = label;
      pill.classList.add("show");
    } else {
      pill.classList.remove("show");
    }
  }

  function ensureUpdateModal() {
    if (!document.body) return null;
    let modal = document.getElementById("hg-update-modal");
    if (!modal) {
      modal = document.createElement("div");
      modal.id = "hg-update-modal";
      modal.innerHTML = `
        <div class="hg-upd-card" role="dialog" aria-label="检查更新">
          <div class="hg-upd-head">
            <div class="hg-upd-title-wrap">
              <div class="hg-upd-title">在线更新</div>
              <span class="hg-upd-badge" id="hg-upd-cur-ver">v--</span>
              <span class="hg-upd-badge" id="hg-upd-plat"></span>
            </div>
            <button class="hg-upd-close" type="button" aria-label="关闭">✕</button>
          </div>
          <div class="hg-upd-status-box" id="hg-upd-status-box">
            <div class="hg-upd-status-head">
              <div class="hg-upd-status-title" id="hg-upd-status-title">准备检查更新</div>
              <span class="hg-upd-badge" id="hg-upd-status-badge" style="display:none"></span>
            </div>
            <div class="hg-upd-meta" id="hg-upd-meta"></div>
            <div class="hg-upd-notes" id="hg-upd-notes" style="display:none"></div>
            <div class="hg-upd-progress-wrap" id="hg-upd-progress-wrap" style="display:none">
              <div class="hg-upd-progress-bar"><div class="hg-upd-progress-fill" id="hg-upd-progress-fill"></div></div>
              <div class="hg-upd-progress-meta">
                <span id="hg-upd-progress-left">0%</span>
                <span id="hg-upd-progress-right"></span>
              </div>
            </div>
          </div>
          <div class="hg-upd-actions" id="hg-upd-actions"></div>
          <div class="hg-upd-settings">
            <div class="hg-upd-field">
              <label class="hg-upd-label" for="hg-upd-mirror-select">国内加速镜像</label>
              <select class="hg-upd-select" id="hg-upd-mirror-select"></select>
            </div>
            <div class="hg-upd-custom-row" id="hg-upd-custom-row">
              <input class="hg-upd-input" id="hg-upd-custom-input" type="url" placeholder="自定义镜像前缀，如 https://gh-proxy.com/" />
              <button class="hg-upd-btn" id="hg-upd-custom-save" type="button">保存</button>
            </div>
            <label class="hg-upd-check">
              <input type="checkbox" id="hg-upd-auto-check" checked />
              <span>启动时及每 6 小时自动静默检查新版本</span>
            </label>
          </div>
        </div>
      `;

      modal.addEventListener("click", (e) => {
        if (e.target === modal || e.target.closest(".hg-upd-close")) {
          closeUpdateModal();
        }
      });

      const mirrorSelect = modal.querySelector("#hg-upd-mirror-select");
      const customRow = modal.querySelector("#hg-upd-custom-row");
      const customInput = modal.querySelector("#hg-upd-custom-input");
      const customSave = modal.querySelector("#hg-upd-custom-save");
      const autoCheck = modal.querySelector("#hg-upd-auto-check");

      mirrorSelect.addEventListener("change", () => {
        const mode = mirrorSelect.value;
        customRow.classList.toggle("show", mode === "custom");
        if (mode === "custom") {
          customInput.focus();
          return;
        }
        invoke("save_update_config", { patch: { mirror_mode: mode } })
          .then((snap) => onUpdateState(snap))
          .catch((err) => showToast(String(err || "保存镜像设置失败")));
      });

      const saveCustomMirror = () => {
        const raw = (customInput.value || "").trim();
        invoke("save_update_config", {
          patch: { mirror_mode: "custom", custom_mirror: raw },
        })
          .then((snap) => {
            onUpdateState(snap);
            showToast("已保存自定义镜像地址");
          })
          .catch((err) => showToast(String(err || "自定义镜像地址无效")));
      };
      customSave.addEventListener("click", saveCustomMirror);
      customInput.addEventListener("keydown", (e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          saveCustomMirror();
        }
      });

      autoCheck.addEventListener("change", () => {
        invoke("save_update_config", {
          patch: { auto_check: !!autoCheck.checked },
        })
          .then((snap) => onUpdateState(snap))
          .catch(() => {});
      });

      document.body.appendChild(modal);
    }
    return modal;
  }

  function renderUpdateModal() {
    const modal = document.getElementById("hg-update-modal");
    const snap = updateUi.snapshot;
    if (!modal || !snap) return;

    const curVerEl = modal.querySelector("#hg-upd-cur-ver");
    const platEl = modal.querySelector("#hg-upd-plat");
    const boxEl = modal.querySelector("#hg-upd-status-box");
    const titleEl = modal.querySelector("#hg-upd-status-title");
    const badgeEl = modal.querySelector("#hg-upd-status-badge");
    const metaEl = modal.querySelector("#hg-upd-meta");
    const notesEl = modal.querySelector("#hg-upd-notes");
    const progWrap = modal.querySelector("#hg-upd-progress-wrap");
    const progFill = modal.querySelector("#hg-upd-progress-fill");
    const progLeft = modal.querySelector("#hg-upd-progress-left");
    const progRight = modal.querySelector("#hg-upd-progress-right");
    const actionsEl = modal.querySelector("#hg-upd-actions");
    const mirrorSelect = modal.querySelector("#hg-upd-mirror-select");
    const customRow = modal.querySelector("#hg-upd-custom-row");
    const customInput = modal.querySelector("#hg-upd-custom-input");
    const autoCheck = modal.querySelector("#hg-upd-auto-check");

    curVerEl.textContent = `当前 v${snap.current_version}`;
    platEl.textContent = snap.platform_label || snap.platform || "";

    // Populate mirror dropdown once
    if (mirrorSelect.options.length === 0 && Array.isArray(snap.mirrors)) {
      const autoOpt = document.createElement("option");
      autoOpt.value = "auto";
      autoOpt.textContent = "自动优选（国内镜像优先，失败自动切换）";
      mirrorSelect.appendChild(autoOpt);
      for (const m of snap.mirrors) {
        const opt = document.createElement("option");
        opt.value = m.id;
        opt.textContent = m.prefix ? `${m.name} (${m.prefix.replace(/^https?:\/\/|\/$/g, "")})` : m.name;
        mirrorSelect.appendChild(opt);
      }
      const customOpt = document.createElement("option");
      customOpt.value = "custom";
      customOpt.textContent = "自定义镜像前缀...";
      mirrorSelect.appendChild(customOpt);
    }

    const mode = snap.config?.mirror_mode || "auto";
    if (document.activeElement !== mirrorSelect) {
      mirrorSelect.value = mode;
    }
    customRow.classList.toggle("show", mode === "custom");
    if (document.activeElement !== customInput) {
      customInput.value = snap.config?.custom_mirror || "";
    }
    autoCheck.checked = snap.config?.auto_check !== false;

    boxEl.classList.toggle("is-error", snap.status === "error");
    titleEl.textContent = "";
    badgeEl.style.display = "none";
    badgeEl.className = "hg-upd-badge";
    metaEl.textContent = "";
    notesEl.style.display = "none";
    progWrap.style.display = "none";
    actionsEl.textContent = "";

    const addActionBtn = (label, cls, onClick, disabled = false) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `hg-upd-btn ${cls || ""}`.trim();
      btn.textContent = label;
      btn.disabled = !!disabled;
      btn.addEventListener("click", onClick);
      actionsEl.appendChild(btn);
      return btn;
    };

    const st = snap.status;
    const upd = snap.update;

    if (st === "checking") {
      const sp = document.createElement("span");
      sp.className = "hg-upd-spin";
      titleEl.appendChild(sp);
      titleEl.appendChild(document.createTextNode("正在通过国内镜像检查最新版本..."));
      metaEl.textContent = "将自动优选最快的国内 GitHub 镜像节点";
      addActionBtn("检查中...", "is-primary", () => {}, true);
    } else if (st === "up_to_date") {
      titleEl.textContent = "当前已是最新版本";
      badgeEl.textContent = `v${snap.current_version}`;
      badgeEl.classList.add("is-ok");
      badgeEl.style.display = "inline-flex";
      const mirrorTip = snap.active_mirror ? `检查通道：${snap.active_mirror}` : "";
      metaEl.textContent = mirrorTip || "暂无可用更新";
      addActionBtn("重新检查", "is-primary", () => triggerCheckUpdates(true));
    } else if (st === "error") {
      titleEl.textContent = "更新失败";
      metaEl.textContent = snap.error || "网络连接异常，请稍后重试";
      addActionBtn("重试检查", "is-primary", () => triggerCheckUpdates(true));
      if (mode !== "auto") {
        addActionBtn("切换为自动优选镜像", "", () => {
          invoke("save_update_config", { patch: { mirror_mode: "auto" } })
            .then((s) => {
              onUpdateState(s);
              triggerCheckUpdates(true);
            })
            .catch(() => {});
        });
      }
      if (upd?.manual_download_url) {
        addActionBtn("浏览器手动下载", "is-ghost", () => {
          invoke("open_external_url", { url: upd.manual_download_url }).catch(() => {});
        });
      } else {
        addActionBtn("打开 GitHub 发布页", "is-ghost", () => {
          invoke("open_external_url", {
            url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/latest",
          }).catch(() => {});
        });
      }
    } else if (upd && (st === "available" || st === "downloading" || st === "verifying" || st === "ready" || st === "installing")) {
      if (st === "downloading") {
        const sp = document.createElement("span");
        sp.className = "hg-upd-spin";
        titleEl.appendChild(sp);
        titleEl.appendChild(document.createTextNode(`正在下载 v${upd.version}`));
      } else if (st === "verifying") {
        const sp = document.createElement("span");
        sp.className = "hg-upd-spin";
        titleEl.appendChild(sp);
        titleEl.appendChild(document.createTextNode("正在校验 SHA-256 完整性..."));
      } else if (st === "ready") {
        titleEl.textContent = `v${upd.version} 已下载并校验完成`;
      } else if (st === "installing") {
        const sp = document.createElement("span");
        sp.className = "hg-upd-spin";
        titleEl.appendChild(sp);
        titleEl.appendChild(document.createTextNode("正在安装新版本..."));
      } else {
        titleEl.textContent = `发现新版本 v${upd.version}`;
      }

      badgeEl.textContent = upd.prerelease
        ? `v${snap.current_version} → v${upd.version} (Pre)`
        : `v${snap.current_version} → v${upd.version}`;
      badgeEl.classList.add(st === "ready" ? "is-ok" : "is-accent");
      badgeEl.style.display = "inline-flex";

      const metaParts = [];
      if (upd.asset?.size > 0) metaParts.push(`大小 ${formatByteSize(upd.asset.size)}`);
      if (snap.active_mirror) metaParts.push(`通道：${snap.active_mirror}`);
      if (upd.asset?.sha256) metaParts.push("SHA-256 校验");
      if (upd.install_hint) metaParts.push(upd.install_hint);
      metaEl.textContent = metaParts.join(" · ");

      if (upd.notes && upd.notes.trim()) {
        notesEl.textContent = upd.notes.trim();
        notesEl.style.display = "block";
      }

      if (st === "downloading" || st === "verifying" || st === "ready") {
        progWrap.style.display = "block";
        const pct = Math.max(0, Math.min(100, Number(snap.percent) || 0));
        progFill.style.width = `${pct.toFixed(1)}%`;
        const dlText = `${formatByteSize(snap.downloaded_bytes)} / ${formatByteSize(snap.total_bytes || upd.asset?.size || 0)}`;
        progLeft.textContent = `${pct.toFixed(1)}% · ${dlText}`;
        progRight.textContent =
          st === "downloading" && snap.speed_bps > 0
            ? `${formatByteSize(snap.speed_bps)}/s`
            : st === "verifying"
            ? "校验中"
            : st === "ready"
            ? "校验通过"
            : "";
      }

      if (st === "available") {
        addActionBtn("立即下载更新", "is-primary", () => {
          invoke("download_update")
            .then((s) => onUpdateState(s))
            .catch((err) => showToast(String(err || "启动下载失败")));
        });
        addActionBtn("浏览器下载", "", () => {
          invoke("open_external_url", { url: upd.manual_download_url }).catch(() => {});
        });
        addActionBtn("跳过此版本", "is-ghost", () => {
          invoke("save_update_config", { patch: { ignored_version: upd.version } })
            .then((s) => {
              onUpdateState(s);
              closeUpdateModal();
              showToast(`已跳过 v${upd.version}`);
            })
            .catch(() => {});
        });
      } else if (st === "downloading") {
        addActionBtn("取消下载", "", () => {
          invoke("cancel_update_download")
            .then((s) => onUpdateState(s))
            .catch(() => {});
        });
      } else if (st === "verifying") {
        addActionBtn("校验完整性中...", "is-primary", () => {}, true);
      } else if (st === "ready") {
        const btnLabel = upd.can_auto_install ? "立即安装并重启" : "打开安装包";
        addActionBtn(btnLabel, "is-primary", () => {
          invoke("install_update")
            .then((res) => {
              if (res?.message) showToast(res.message);
            })
            .catch((err) => showToast(String(err || "安装失败")));
        });
        addActionBtn("查看发布页", "is-ghost", () => {
          invoke("open_external_url", { url: upd.release_url }).catch(() => {});
        });
      } else if (st === "installing") {
        addActionBtn("正在启动安装...", "is-primary", () => {}, true);
      }
    } else {
      titleEl.textContent = "点击检查是否有新版本";
      metaEl.textContent = "支持国内 GitHub 镜像加速检测与下载";
      addActionBtn("立即检查更新", "is-primary", () => triggerCheckUpdates(true));
    }
  }

  function triggerCheckUpdates(manual = true) {
    invoke("check_for_updates", { manual: !!manual })
      .then((snap) => onUpdateState(snap))
      .catch((err) => {
        if (manual) {
          invoke("get_update_state")
            .then((snap) => onUpdateState(snap))
            .catch(() => {});
          if (err) showToast(String(err));
        }
      });
  }

  function openUpdateModal(autoCheck = false) {
    const modal = ensureUpdateModal();
    if (!modal) return;
    updateUi.open = true;
    modal.classList.add("open");
    syncUpdatePill();
    invoke("get_update_state")
      .then((snap) => {
        onUpdateState(snap);
        if (
          autoCheck &&
          !["downloading", "verifying", "installing", "ready"].includes(snap?.status)
        ) {
          triggerCheckUpdates(true);
        }
      })
      .catch(() => {
        if (autoCheck) triggerCheckUpdates(true);
      });
  }

  function closeUpdateModal() {
    updateUi.open = false;
    const modal = document.getElementById("hg-update-modal");
    if (modal) modal.classList.remove("open");
    syncUpdatePill();
  }

  function onUpdateState(snap) {
    if (!snap) return;
    updateUi.snapshot = snap;
    syncUpdatePill();
    if (updateUi.open) {
      renderUpdateModal();
    }
  }

  function makeHeaderDraggable() {
    if (!IS_MAC) return;
    const header = document.querySelector('header[class*="pc-container-"]');
    if (header && !header.hasAttribute("data-tauri-drag-region")) {
      header.setAttribute("data-tauri-drag-region", "");
    }
  }

  function bindKeyboardShortcuts() {
    window.addEventListener(
      "keydown",
      (e) => {
        const target = e.target;
        const isTyping =
          target &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.isContentEditable);

        if (e.key === "Escape") {
          if (updateUi.open) {
            closeUpdateModal();
            e.preventDefault();
            return;
          }
          const helpModal = document.getElementById("hg-shortcut-modal");
          if (helpModal && helpModal.classList.contains("open")) {
            helpModal.classList.remove("open");
            e.preventDefault();
            return;
          }
          if (historyDrawer.open) {
            toggleHistoryModal(false);
            e.preventDefault();
            return;
          }
          if (fullPlayer.open) {
            e.preventDefault();
            if (danmakuState.popoverOpen) {
              toggleDanmakuPopover(false);
            } else if (fullPlayer.qualityMenuOpen) {
              toggleQualityMenu(false);
            } else if (desktopState.mini_mode && fullPlayer.drawerOpen) {
              toggleFullPlayerDrawer(false);
            } else {
              closeFullPlayer();
            }
            return;
          }
          return;
        }

        if (isTyping || e.metaKey || e.ctrlKey || e.altKey) return;

        if (e.key === "?" || (e.shiftKey && e.code === "Slash")) {
          e.preventDefault();
          toggleHelpModal();
          return;
        }

        if (e.code === "KeyH") {
          e.preventDefault();
          toggleHistoryModal();
          return;
        }

        if (e.code === "KeyU") {
          e.preventDefault();
          if (fullPlayer.open) closeFullPlayer();
          else openFullPlayer();
          return;
        }

        if (fullPlayer.open && !historyDrawer.open) {
          const video = document.getElementById("hg-native-video");
          switch (e.code) {
            case "Space":
              if (video) {
                e.preventDefault();
                e.stopPropagation();
                if (video.paused) video.play().catch(() => {});
                else video.pause();
              }
              return;
            case "ArrowLeft":
              if (video) {
                e.preventDefault();
                video.currentTime = Math.max(0, (video.currentTime || 0) - 5);
              }
              return;
            case "ArrowRight":
              if (video) {
                e.preventDefault();
                video.currentTime = Math.min(video.duration || Infinity, (video.currentTime || 0) + 5);
              }
              return;
            case "ArrowDown":
            case "KeyJ":
              e.preventDefault();
              playFullEpisodeByIndex(fullPlayer.currentIndex + 1);
              return;
            case "ArrowUp":
            case "KeyK":
              e.preventDefault();
              playFullEpisodeByIndex(fullPlayer.currentIndex - 1);
              return;
            case "BracketLeft": {
              e.preventDefault();
              const idx = Math.max(0, SPEEDS.indexOf(fullPlayer.playbackRate) - 1);
              setFullPlayerSpeed(SPEEDS[idx]);
              return;
            }
            case "BracketRight": {
              e.preventDefault();
              const idx = Math.min(SPEEDS.length - 1, SPEEDS.indexOf(fullPlayer.playbackRate) + 1);
              setFullPlayerSpeed(SPEEDS[idx]);
              return;
            }
            case "KeyM":
              if (video) {
                e.preventDefault();
                video.muted = !video.muted;
                showToast(video.muted ? "🔇 已静音" : "🔊 已取消静音");
              }
              return;
            case "KeyE":
              e.preventDefault();
              toggleFullPlayerDrawer();
              return;
            case "KeyD":
              e.preventDefault();
              toggleDanmakuEnabled(false);
              return;
            case "KeyL":
              e.preventDefault();
              toggleSeriesLike();
              return;
            case "KeyB":
              e.preventDefault();
              toggleSeriesFavorite();
              return;
            case "KeyF":
              if (video) {
                e.preventDefault();
                const fpOverlay = document.getElementById("hg-full-player-overlay");
                if (document.fullscreenElement) {
                  document.exitFullscreen().catch(() => {});
                } else if (fpOverlay && fpOverlay.requestFullscreen) {
                  fpOverlay.requestFullscreen().catch(() => {});
                } else if (video.requestFullscreen) {
                  video.requestFullscreen().catch(() => {});
                } else if (video.webkitEnterFullscreen) {
                  try { video.webkitEnterFullscreen(); } catch (_) {}
                }
              }
              return;
            default:
              return;
          }
        }

        const isPlayerPage = window.location.pathname.startsWith("/player");
        if (!isPlayerPage) return;

        switch (e.code) {
          case "ArrowDown":
          case "KeyJ":
            e.preventDefault();
            switchEpisode(1);
            break;
          case "ArrowUp":
          case "KeyK":
            e.preventDefault();
            switchEpisode(-1);
            break;
          case "KeyM":
            e.preventDefault();
            toggleMute();
            break;
          case "BracketLeft":
            e.preventDefault();
            stepPlaybackRate(-1);
            break;
          case "BracketRight":
            e.preventDefault();
            stepPlaybackRate(1);
            break;
          case "KeyF": {
            const fsBtn = document.querySelector("xg-icon.xgplayer-fullscreen");
            if (fsBtn) {
              e.preventDefault();
              fsBtn.click();
            }
            break;
          }
          case "KeyC": {
            const cleanBtn = document.querySelector(
              'button[data-testid="player-clean-screen-switch"]'
            );
            if (cleanBtn) {
              e.preventDefault();
              cleanBtn.click();
            }
            break;
          }
          case "KeyE":
            e.preventDefault();
            toggleEpisodePanel();
            break;
          default:
            break;
        }
      },
      true
    );
  }

  window.__HONGGUO_DESKTOP__ = {
    pauseVideo,
    bossPause,
    toggleMute,
    showToast,
    toggleHelp: toggleHelpModal,
    toggleHistory: toggleHistoryModal,
    openUpdateModal,
    onUpdateState,
    openFullPlayer,
    closeFullPlayer,
    requestOpenMini,
    pauseForMini,
    resumeFromMini,
    syncLocalProgress,
    syncState(snapshot) {
      if (!snapshot) return;
      desktopState.always_on_top = !!snapshot.always_on_top;
      desktopState.mini_mode = !!snapshot.mini_mode;
      desktopState.mini_landscape = !!snapshot.mini_landscape;
      if (typeof snapshot.mini_autohide === "boolean") {
        desktopState.mini_autohide = snapshot.mini_autohide;
      }
      applyRootClasses();
      syncFullPlayerHeaderButtons();
      syncHistoryFab();
      syncUpdatePill();
      if (desktopState.mini_mode) {
        dmStopLoop();
      } else if (fullPlayer.open && danmakuState.settings.enabled) {
        dmStartLoop();
      }
    },
  };

  function isDramaRoute() {
    const p = window.location.pathname || "";
    return p.startsWith("/player") || p.startsWith("/detail") || p.startsWith("/video/");
  }

  function isRecommendFeedPage() {
    if (fullPlayer.open || desktopState.mini_mode || isDramaRoute()) return false;
    if (getVisibleActiveFeedSlide() || getVisibleFeedContainer()) return true;
    const videos = document.querySelectorAll("video");
    for (const v of videos) {
      if (v.id !== "hg-native-video" && isElementVisible(v)) {
        return true;
      }
    }
    return false;
  }

  function ensureRecommendHint() {
    if (!document.body) return null;
    let el = document.getElementById("hg-recommend-hint");
    if (!el) {
      el = document.createElement("div");
      el.id = "hg-recommend-hint";
      el.innerHTML = `
        <button class="hg-hint-action" id="hg-hint-open-player" type="button" title="按 U 键或点击进入全集播放器">
          <span>按</span><kbd>U</kbd><span>进入播放器</span>
        </button>
        <span class="hg-hint-sep"></span>
        <button class="hg-hint-action" id="hg-hint-open-history" type="button" title="按 H 键查看播放记录">
          <kbd>H</kbd><span>播放记录</span>
        </button>
        <span class="hg-hint-sep"></span>
        <button class="hg-hint-action" id="hg-hint-open-help" type="button" title="按 ? 查看全部快捷键">
          <kbd>?</kbd><span>快捷键</span>
        </button>
        <span class="hg-hint-sep"></span>
        <button class="hg-hint-action" id="hg-hint-check-update" type="button" title="检查在线更新">
          <span>更新</span>
        </button>
      `;
      el.querySelector("#hg-hint-open-player").addEventListener("click", () => {
        openFullPlayer();
      });
      el.querySelector("#hg-hint-open-history").addEventListener("click", () => {
        toggleHistoryModal();
      });
      el.querySelector("#hg-hint-open-help").addEventListener("click", () => {
        toggleHelpModal();
      });
      el.querySelector("#hg-hint-check-update").addEventListener("click", () => {
        openUpdateModal(true);
      });
      document.body.appendChild(el);
    }
    return el;
  }

  function ensureHistoryFab() {
    if (!document.body) return null;
    let el = document.getElementById("hg-history-fab");
    if (!el) {
      el = document.createElement("button");
      el.id = "hg-history-fab";
      el.type = "button";
      el.title = "打开播放记录 (H)";
      el.innerHTML = `
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></svg>
        <span>播放记录</span>
        <kbd>H</kbd>
      `;
      el.addEventListener("click", () => {
        toggleHistoryModal();
      });
      document.body.appendChild(el);
    }
    return el;
  }

  function syncHistoryFab() {
    const fab = ensureHistoryFab();
    if (!fab) return;
    const show = !fullPlayer.open && !desktopState.mini_mode && !isRecommendFeedPage();
    fab.classList.toggle("show", show);
  }

  function syncRecommendHint() {
    const el = ensureRecommendHint();
    if (el) {
      el.classList.toggle("show", isRecommendFeedPage());
    }
    syncHistoryFab();
  }

  function silenceUnderlyingWebVideos() {
    if (!fullPlayer.open) return;
    document.querySelectorAll("video").forEach((v) => {
      if (v.id !== "hg-native-video" && !v.paused) {
        try {
          v.pause();
          v.muted = true;
        } catch (_) {}
      }
    });
  }

  function maybeAutoOpenFullPlayer() {
    if (!isDramaRoute()) {
      fullPlayer.dismissedSeriesId = null;
      return;
    }
    const sid = detectCurrentSeriesId();
    if (!sid) return;
    if (fullPlayer.dismissedSeriesId && fullPlayer.dismissedSeriesId !== sid) {
      fullPlayer.dismissedSeriesId = null;
    }
    if (fullPlayer.open) {
      if (fullPlayer.seriesId !== sid) {
        openFullPlayer(sid);
      }
      return;
    }
    if (fullPlayer.dismissedSeriesId !== sid) {
      openFullPlayer(sid);
    }
  }

  function hookHistoryNavigation() {
    const wrap = (method) => {
      const orig = history[method];
      if (typeof orig !== "function") return;
      history[method] = function (...args) {
        const ret = orig.apply(this, args);
        setTimeout(() => {
          syncFullPlayerHeaderButtons();
          maybeAutoOpenFullPlayer();
          syncRecommendHint();
        }, 0);
        return ret;
      };
    };
    wrap("pushState");
    wrap("replaceState");
    window.addEventListener("popstate", () => {
      setTimeout(() => {
        syncFullPlayerHeaderButtons();
        maybeAutoOpenFullPlayer();
        syncRecommendHint();
      }, 0);
    });
  }

  let observerStarted = false;
  let lastHref = "";
  const observer = new MutationObserver(() => {
    makeHeaderDraggable();
    if (window.location.href !== lastHref) {
      lastHref = window.location.href;
      syncFullPlayerHeaderButtons();
      maybeAutoOpenFullPlayer();
    }
    syncRecommendHint();
    silenceUnderlyingWebVideos();
  });

  function startObserver() {
    if (observerStarted || !document.documentElement) return;
    observerStarted = true;
    lastHref = window.location.href;
    observer.observe(document.documentElement, {
      childList: true,
      subtree: true,
    });
  }

  function boot() {
    injectStyles();
    applyRootClasses();
    makeHeaderDraggable();
    hookHistoryNavigation();
    startObserver();
    maybeAutoOpenFullPlayer();
    syncRecommendHint();

    invoke("get_desktop_state")
      .then((snap) => window.__HONGGUO_DESKTOP__.syncState(snap))
      .catch(() => {});

    invoke("get_update_state")
      .then((snap) => onUpdateState(snap))
      .catch(() => {});
  }

  injectStyles();
  applyRootClasses();
  bindKeyboardShortcuts();

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
    window.addEventListener("load", boot, { once: true });
  } else {
    boot();
  }
})();

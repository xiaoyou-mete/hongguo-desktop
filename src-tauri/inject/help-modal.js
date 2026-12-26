import { IS_MAC } from "./core.js";
import { updateUi } from "./state.js";
import { openUpdateModal } from "./updater.js";

export function toggleHelpModal(forceState) {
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
          <div class="hg-row"><span>返回上一页（子级页面）</span><kbd>${IS_MAC ? "⌘ + [" : "Alt + ←"}</kbd></div>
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

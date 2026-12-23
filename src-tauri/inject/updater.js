import { desktopState, invoke, showToast } from "./core.js";
import { updateUi } from "./state.js";

export function formatByteSize(bytes) {
  const n = Number(bytes) || 0;
  if (n <= 0) return "0 B";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function ensureUpdatePill() {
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

export function syncUpdatePill() {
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

export function ensureUpdateModal() {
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

export function renderUpdateModal() {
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
  } else if (
    upd &&
    (st === "available" || st === "downloading" || st === "verifying" || st === "ready" || st === "installing")
  ) {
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
      const dlText = `${formatByteSize(snap.downloaded_bytes)} / ${formatByteSize(
        snap.total_bytes || upd.asset?.size || 0
      )}`;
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

export function triggerCheckUpdates(manual = true) {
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

export function openUpdateModal(autoCheck = false) {
  const modal = ensureUpdateModal();
  if (!modal) return;
  updateUi.open = true;
  modal.classList.add("open");
  syncUpdatePill();
  invoke("get_update_state")
    .then((snap) => {
      onUpdateState(snap);
      if (autoCheck && !["downloading", "verifying", "installing", "ready"].includes(snap?.status)) {
        triggerCheckUpdates(true);
      }
    })
    .catch(() => {
      if (autoCheck) triggerCheckUpdates(true);
    });
}

export function closeUpdateModal() {
  updateUi.open = false;
  const modal = document.getElementById("hg-update-modal");
  if (modal) modal.classList.remove("open");
  syncUpdatePill();
}

export function onUpdateState(snap) {
  if (!snap) return;
  updateUi.snapshot = snap;
  syncUpdatePill();
  if (updateUi.open) {
    renderUpdateModal();
  }
}

import baseCss from "./base.css";
import fullPlayerCss from "./full-player.css";
import overlaysCss from "./overlays.css";
import updaterCss from "./updater.css";
import historyCss from "./history.css";

const COMBINED_CSS = [baseCss, fullPlayerCss, overlaysCss, updaterCss, historyCss].join("\n\n");

export function injectStyles() {
  if (document.getElementById("hg-desktop-style")) return;
  const style = document.createElement("style");
  style.id = "hg-desktop-style";
  style.textContent = COMBINED_CSS;
  const mountTarget = document.head || document.documentElement;
  if (!mountTarget) return;
  mountTarget.appendChild(style);
}

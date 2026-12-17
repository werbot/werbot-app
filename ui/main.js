import { hydrateIcons } from "./icons.js";
import {
  activeKey,
  applyTheme,
  countLabel,
  handleQuitShortcut,
  post,
  postSharedAction,
  restoreFocus,
  showToast,
} from "./lib.js";
import { authIsOpen, renderAuth, submitLogin } from "./main-auth.js";
import { renderSettings, savePoll, syncSettings } from "./main-settings.js";
import { renderSetup, setupPhase } from "./main-setup.js";
import {
  logRows,
  serverCards,
  skeletonCards,
  tunnelRows,
} from "./main-view.js";
import { renderBanner } from "./view.js";

const root = document.documentElement;
const banner = document.getElementById("banner");
const serverListElement = document.getElementById("server-list");
const serversEmpty = document.getElementById("servers-empty");
const serversSubtitle = document.getElementById("servers-subtitle");
const tunnelListElement = document.getElementById("tunnel-list");
const tunnelsEmpty = document.getElementById("tunnels-empty");
const tunnelsSubtitle = document.getElementById("tunnels-subtitle");
const logListElement = document.getElementById("log-list");
const logsEmpty = document.getElementById("logs-empty");
const tunnelCount = document.getElementById("tunnel-count");
const toast = document.getElementById("toast");
const navButtons = Array.from(document.querySelectorAll(".nav-item"));
const pages = Array.from(document.querySelectorAll("section[data-page]"));

const PAGES = ["servers", "tunnels", "logs", "settings"];

let state = null;
let page = "servers";
let openMenu = null;

function setupActive() {
  return setupPhase(state) !== "ready";
}

function openPage(next) {
  if (setupActive()) return;
  if (!PAGES.includes(next)) return;
  page = next;
  renderPage();
}

function renderPage() {
  const active = setupActive();
  for (const section of pages) {
    section.hidden = active || section.dataset.page !== page;
  }
  for (const button of navButtons) {
    if (!active && button.dataset.page === page) {
      button.setAttribute("aria-current", "page");
    } else {
      button.removeAttribute("aria-current");
    }
  }
}

function renderNav() {
  const count = (state.tunnels || []).length;
  tunnelCount.hidden = count === 0;
  tunnelCount.textContent = String(count);
}

function renderServers() {
  const servers = state.servers || [];
  const nodes = state.loading
    ? skeletonCards()
    : serverCards(servers, openMenu, state.tunnels || []);
  serverListElement.replaceChildren(...nodes);
  serversEmpty.hidden = state.loading || servers.length > 0;

  const resources = servers.reduce(
    (total, server) => total + (server.resources || []).length,
    0,
  );
  serversSubtitle.textContent = state.loading
    ? "Loading servers…"
    : `${countLabel(servers.length, "server", "servers")} · ${countLabel(
        resources,
        "resource",
        "resources",
      )}`;
}

function renderTunnels() {
  const tunnels = state.tunnels || [];
  tunnelListElement.replaceChildren(...tunnelRows(tunnels));
  tunnelsEmpty.hidden = tunnels.length > 0;
  tunnelsSubtitle.textContent =
    tunnels.length === 0
      ? "No active tunnels"
      : countLabel(tunnels.length, "active tunnel", "active tunnels");
}

function renderLogs() {
  const logs = state.logs || [];
  logListElement.replaceChildren(...logRows(logs));
  logsEmpty.hidden = logs.length > 0;
}

function render() {
  if (!state) return;
  const key = activeKey();
  applyTheme(state.theme, root);
  renderPage();
  renderSetup(state, pages);
  renderNav();
  renderBanner(banner, state.pollError);
  renderServers();
  renderTunnels();
  renderLogs();
  renderSettings();
  renderAuth(state.auth);
  restoreFocus(key);
}

function closeMenu(server) {
  if (openMenu !== server) return;
  openMenu = null;
  renderServers();
  restoreFocus(`m|${server}`);
}

document.addEventListener("click", (event) => {
  const target = event.target instanceof Element ? event.target : null;
  if (!target) return;

  if (openMenu && !target.closest(".menu-wrap")) {
    openMenu = null;
    renderServers();
  }

  const nav = target.closest(".nav-item");
  if (nav) {
    openPage(nav.dataset.page);
    return;
  }

  const element = target.closest("[data-action]");
  if (!element || element.disabled) return;
  const action = element.dataset.action;
  if (postSharedAction(action, element.dataset)) return;
  switch (action) {
    case "toggle_menu":
      openMenu =
        openMenu === element.dataset.server ? null : element.dataset.server;
      renderServers();
      restoreFocus(`m|${element.dataset.server}`);
      return;
    case "save_poll":
      savePoll();
      return;
    case "copy_path":
      post({ type: "copy_path", which: element.dataset.which });
      return;
    case "copy_server_url":
    case "relogin":
    case "logout":
      post({ type: action, server: element.dataset.server });
      closeMenu(element.dataset.server);
      return;
    case "login":
      submitLogin();
      return;
    case "copy_logs":
    case "clear_logs":
    case "cancel_login":
    case "open_login_url":
    case "reset_default_server":
    case "refresh":
    case "add_server":
    case "download_werbot":
    case "open_releases":
    case "check_app_update":
    case "download_app_update":
      post({ type: action });
      return;
    default:
      return;
  }
});

document.addEventListener("keydown", (event) => {
  if (handleQuitShortcut(event)) return;

  if (event.key === "Escape" && authIsOpen()) {
    event.preventDefault();
    post({ type: "cancel_login" });
    return;
  }

  if (event.key === "Escape" && openMenu) {
    const key = `m|${openMenu}`;
    openMenu = null;
    renderServers();
    restoreFocus(key);
    event.preventDefault();
  }
});

window.werbot = {
  setState(next) {
    if (!next || typeof next !== "object") return;
    state = next;
    syncSettings(next);
    render();
  },
  openPage,
  toast(message) {
    showToast(toast, message);
  },
};

hydrateIcons();
post({ type: "ready" });

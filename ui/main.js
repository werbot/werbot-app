import { hydrateIcons } from "./icons.js";
import {
  activeKey,
  applyTheme,
  countLabel,
  handleQuitShortcut,
  post,
  postSharedAction,
  restoreFocus,
  serverLabel,
  showToast,
} from "./lib.js";
import { authIsOpen, renderAuth, submitLogin } from "./main-auth.js";
import { orgsIsOpen, renderOrgs } from "./main-orgs.js";
import {
  renderSettings,
  saveMcpPort,
  savePoll,
  syncSettings,
} from "./main-settings.js";
import { renderSetup, setupPhase } from "./main-setup.js";
import {
  historyRows,
  logRows,
  serverCards,
  sessionRows,
  skeletonCards,
  tunnelRows,
} from "./main-view.js";
import { renderBanner } from "./view.js";

const root = document.documentElement;
const isMac =
  /mac/i.test(navigator.userAgent || "") ||
  (navigator.platform || "").toLowerCase().includes("mac");
if (isMac) document.body.classList.add("is-mac");

const banner = document.getElementById("banner");
const serverListElement = document.getElementById("server-list");
const serversEmpty = document.getElementById("servers-empty");
const serversSubtitle = document.getElementById("servers-subtitle");
const tunnelListElement = document.getElementById("tunnel-list");
const tunnelsEmpty = document.getElementById("tunnels-empty");
const tunnelsSubtitle = document.getElementById("tunnels-subtitle");
const sessionListElement = document.getElementById("session-list");
const sessionsEmpty = document.getElementById("sessions-empty");
const sessionsSubtitle = document.getElementById("sessions-subtitle");
const historyListElement = document.getElementById("history-list");
const historyEmpty = document.getElementById("history-empty");
const historyEmptyTitle = document.getElementById("history-empty-title");
const historyEmptyText = document.getElementById("history-empty-text");
const historySubtitle = document.getElementById("history-subtitle");
const historyToolbar = document.getElementById("history-toolbar");
const historySearchToggle = document.getElementById("history-search-toggle");
const historySearch = document.getElementById("history-search");
const historyAction = document.getElementById("history-action");
const historyStatus = document.getElementById("history-status");
const historyClear = document.getElementById("history-clear");
const logListElement = document.getElementById("log-list");
const logsEmpty = document.getElementById("logs-empty");
const serverCount = document.getElementById("server-count");
const tunnelCount = document.getElementById("tunnel-count");
const sessionCount = document.getElementById("session-count");
const logsNav = document.getElementById("logs-nav");
const toast = document.getElementById("toast");
const navButtons = Array.from(document.querySelectorAll(".nav-item"));
const pages = Array.from(document.querySelectorAll("section[data-page]"));
const addMenuWraps = Array.from(document.querySelectorAll(".add-menu"));

const PAGES = ["servers", "sessions", "tunnels", "history", "logs", "settings"];

let state = null;
let page = "servers";
let openMenu = null;
let addMenu = null;
let historySearchOpen = false;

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
  if (!state.logging && page === "logs") page = "servers";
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
  logsNav.hidden = !state.logging;
  const availableServers = (state.servers || []).filter(
    (server) => server.state === "ok",
  ).length;
  serverCount.hidden = availableServers === 0;
  serverCount.textContent = String(availableServers);

  const count = (state.tunnels || []).length;
  tunnelCount.hidden = count === 0;
  tunnelCount.textContent = String(count);

  const sessions = (state.sessions || []).length;
  sessionCount.hidden = sessions === 0;
  sessionCount.textContent = String(sessions);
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

function renderSessions() {
  const sessions = state.sessions || [];
  sessionListElement.replaceChildren(...sessionRows(sessions));
  sessionsEmpty.hidden = sessions.length > 0;
  sessionsSubtitle.textContent =
    sessions.length === 0
      ? "No active sessions"
      : countLabel(sessions.length, "active session", "active sessions");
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

const HISTORY_ACTION_LABELS = {
  open: "Open",
  request: "Request",
  tunnel: "Tunnel",
  kube: "Kubectl login",
};

const HISTORY_STATUS_LABELS = {
  completed: "Completed",
  stopped: "Stopped",
  error: "Error",
};

function historyMatches(entry, query, action, status) {
  if (action && entry.action !== action) return false;
  if (status && entry.status !== status) return false;
  if (!query) return true;
  const server = entry.server || "";
  const text = [
    server,
    serverLabel(server),
    entry.resource || "",
    entry.action || "",
    HISTORY_ACTION_LABELS[entry.action] || "",
    entry.status || "",
    HISTORY_STATUS_LABELS[entry.status] || "",
  ]
    .join(" ")
    .toLowerCase();
  return text.includes(query);
}

function renderHistoryToolbar() {
  historyToolbar.hidden = !historySearchOpen;
  historySearchToggle.setAttribute(
    "aria-expanded",
    historySearchOpen ? "true" : "false",
  );
  historySearchToggle.setAttribute(
    "aria-label",
    historySearchOpen ? "Hide history search and filters" : "Search history",
  );
  historySearchToggle.title = historySearchOpen ? "Hide search" : "Search";
}

function setHistorySearch(open) {
  historySearchOpen = open;
  if (!open) {
    historySearch.value = "";
    historyAction.value = "";
    historyStatus.value = "";
  }
  renderHistory();
  if (open) historySearch.focus();
}

function renderHistory() {
  if (!state) return;
  renderHistoryToolbar();
  const entries = state.history || [];
  const query = historySearch.value.trim().toLowerCase();
  const visible = entries.filter((entry) =>
    historyMatches(entry, query, historyAction.value, historyStatus.value),
  );
  historyListElement.replaceChildren(...historyRows(visible));
  const empty = visible.length === 0;
  historyEmpty.hidden = !empty;
  historyEmptyTitle.textContent =
    entries.length === 0 ? "No history yet" : "No matches";
  historyEmptyText.textContent =
    entries.length === 0
      ? "Tunnel, Open, Request and Kubectl login actions will appear here."
      : "Try a different search or filter.";
  historyClear.disabled = entries.length === 0;
  historySubtitle.textContent =
    entries.length === 0
      ? "No history yet"
      : `${countLabel(entries.length, "entry", "entries")} · latest 500 kept`;
}

function renderLogs() {
  const logs = state.logs || [];
  logListElement.replaceChildren(...logRows(logs));
  logsEmpty.hidden = logs.length > 0;
}

function render() {
  if (!state) return;
  const key = activeKey();
  const hadModal = authIsOpen() || orgsIsOpen();
  applyTheme(state.theme, root);
  renderPage();
  renderSetup(state, pages);
  renderNav();
  renderBanner(banner, state.pollError);
  renderServers();
  renderSessions();
  renderTunnels();
  renderHistory();
  renderLogs();
  renderSettings();
  renderOrgs(state.orgs);
  renderAuth(state.auth);
  if (!hadModal && !authIsOpen() && !orgsIsOpen()) restoreFocus(key);
}

function closeMenu(server) {
  if (openMenu !== server) return;
  openMenu = null;
  renderServers();
  restoreFocus(`m|${server}`);
}

function renderAddMenus() {
  for (const wrap of addMenuWraps) {
    const open = addMenu === wrap.dataset.menu;
    const button = wrap.querySelector("[data-action='toggle_add_menu']");
    const menu = wrap.querySelector(".menu");
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
    if (menu) menu.hidden = !open;
  }
}

function setAddMenu(next, focusKey = null) {
  addMenu = next;
  renderAddMenus();
  if (focusKey) restoreFocus(focusKey);
}

function dragRegion(target) {
  if (!(target instanceof Element)) return false;
  if (
    target.closest(
      "button, a, input, select, textarea, label, summary, [role='menu'], [role='menuitem'], [data-no-drag]",
    )
  ) {
    return false;
  }
  return Boolean(target.closest("[data-drag-region]"));
}

document.addEventListener("click", (event) => {
  const target = event.target instanceof Element ? event.target : null;
  if (!target) return;

  if (openMenu && !target.closest(".menu-wrap:not(.add-menu)")) {
    openMenu = null;
    renderServers();
  }
  if (addMenu && !target.closest(".add-menu")) {
    setAddMenu(null);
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
      if (addMenu) setAddMenu(null);
      openMenu =
        openMenu === element.dataset.server ? null : element.dataset.server;
      renderServers();
      restoreFocus(`m|${element.dataset.server}`);
      return;
    case "toggle_add_menu": {
      const name = element.closest(".add-menu")?.dataset.menu;
      if (!name) return;
      if (addMenu !== name && openMenu) {
        openMenu = null;
        renderServers();
      }
      setAddMenu(
        addMenu === name ? null : name,
        element.dataset.key || null,
      );
      return;
    }
    case "save_poll":
      savePoll();
      return;
    case "save_mcp_port":
      saveMcpPort();
      return;
    case "toggle_history_search":
      setHistorySearch(!historySearchOpen);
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
    case "open_organizations": {
      const server = element.dataset.server;
      post({ type: "open_organizations", server });
      closeMenu(server);
      return;
    }
    case "close_organizations":
      post({ type: "close_organizations" });
      return;
    case "switch_org":
      post({
        type: "switch_organization",
        server: element.dataset.server,
        org: element.dataset.org,
      });
      return;
    case "login":
      submitLogin();
      return;
    case "copy_logs":
    case "clear_logs":
    case "clear_history":
    case "cancel_login":
    case "open_login_url":
    case "refresh":
    case "download_werbot":
    case "open_releases":
    case "check_app_update":
    case "download_app_update":
      post({ type: action });
      return;
    case "add_server":
    case "add_server_custom":
      setAddMenu(null);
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

  if (event.key === "Escape" && orgsIsOpen()) {
    event.preventDefault();
    post({ type: "close_organizations" });
    return;
  }

  if (event.key === "Escape" && openMenu) {
    const key = `m|${openMenu}`;
    openMenu = null;
    renderServers();
    restoreFocus(key);
    event.preventDefault();
  }

  if (event.key === "Escape" && addMenu) {
    const key = `am|${addMenu}`;
    setAddMenu(null, key);
    event.preventDefault();
  }
});

if (isMac) {
  document.addEventListener("mousedown", (event) => {
    if (event.button !== 0 || !dragRegion(event.target)) return;
    event.preventDefault();
    if (event.detail === 2) {
      post({ type: "toggle_maximize" });
      return;
    }
    post({ type: "drag_window" });
  });
}

historySearch.addEventListener("input", renderHistory);
historyAction.addEventListener("change", renderHistory);
historyStatus.addEventListener("change", renderHistory);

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

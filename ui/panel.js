import { hydrateIcons } from "./icons.js";
import {
  activeKey,
  applyTheme,
  focusNextNav,
  handleQuitShortcut,
  post,
  postSharedAction,
  restoreFocus,
  showToast,
} from "./lib.js";
import { filterTunnels, serverList, tunnelList } from "./panel-view.js";
import { renderBanner, renderRefresh } from "./view.js";

const root = document.documentElement;
const panel = document.getElementById("panel");
const searchInput = document.getElementById("search");
const banner = document.getElementById("banner");
const tabs = Array.from(panel.querySelectorAll("[data-tab]"));
const serversPanel = document.getElementById("servers-panel");
const tunnelsPanel = document.getElementById("tunnels-panel");
const tunnelListElement = document.getElementById("tunnel-list");
const serverListElement = document.getElementById("server-list");
const tunnelCount = document.getElementById("tunnel-count");
const tunnelsEmpty = document.getElementById("tunnels-empty");
const tunnelsEmptyTitle = document.getElementById("tunnels-empty-title");
const tunnelsEmptyText = document.getElementById("tunnels-empty-text");
const serversHint = document.getElementById("servers-hint");
const empty = document.getElementById("empty");
const emptyTitle = document.getElementById("empty-title");
const emptyText = document.getElementById("empty-text");
const emptyAction = document.getElementById("empty-action");
const refreshButton = document.querySelector('[data-action="refresh"]');
const searchToggle = document.getElementById("search-toggle");
const searchRow = document.getElementById("search-row");
const tabsElement = document.getElementById("tabs");
const lightweightToggle = document.getElementById("lightweight-toggle");
const toast = document.getElementById("toast");

const SETUP_HINTS = {
  detecting: ["Looking for werbot…", "Checking this computer."],
  missing: ["werbot is not installed", "Open Werbot to download the CLI."],
  old: ["werbot needs an update", "Open Werbot to install a newer CLI."],
  error: ["werbot could not be started", "Open Werbot to retry the setup."],
  downloading: ["Downloading werbot…", "This can take a minute."],
};

hydrateIcons();

let state = null;
let tab = "servers";
let expandedServer = null;
let query = "";
let searchOpen = false;
let lastHeight = 0;
let resizeFrame = 0;

function setTab(next) {
  if (next !== "servers" && next !== "tunnels") return;
  if (setupPhase() !== "ready") return;
  if (tab === next) return;
  tab = next;
  renderTabs();
  scheduleResize();
}

function renderTabs() {
  tabsElement.dataset.active = tab;
  for (const button of tabs) {
    button.setAttribute(
      "aria-selected",
      button.dataset.tab === tab ? "true" : "false",
    );
  }
  serversPanel.hidden = tab !== "servers";
  tunnelsPanel.hidden = tab !== "tunnels";
  const count = (state?.tunnels || []).length;
  tunnelCount.hidden = count === 0;
  tunnelCount.textContent = String(count);
}

function setupPhase() {
  return (state && state.werbot && state.werbot.state) || "ready";
}

function renderSearchToggle(active) {
  const open = !active && searchOpen;
  searchToggle.hidden = active;
  searchToggle.setAttribute("aria-expanded", open ? "true" : "false");
  searchToggle.setAttribute("aria-label", open ? "Hide search" : "Search");
  searchToggle.title = open ? "Hide search" : "Search";
  searchRow.hidden = !open;
}

function setSearch(open) {
  if (!state || setupPhase() !== "ready") return;
  if (!open) {
    query = "";
    searchInput.value = "";
  }
  searchOpen = open;
  renderSearchToggle(false);
  renderTunnels();
  renderServers();
  if (open) searchInput.focus();
  scheduleResize();
}

function resetSearch() {
  searchOpen = false;
  query = "";
  searchInput.value = "";
  if (!state) return;
  const active = setupPhase() !== "ready";
  renderSearchToggle(active);
  if (!active) {
    renderTunnels();
    renderServers();
  }
  scheduleResize();
}

function renderSetupHint() {
  const phase = setupPhase();
  const active = phase !== "ready";
  if (active) {
    searchOpen = false;
    query = "";
    searchInput.value = "";
  }
  renderSearchToggle(active);
  tabsElement.hidden = active;
  if (!active) return false;

  tab = "servers";
  serversPanel.hidden = false;
  tunnelsPanel.hidden = true;
  tunnelCount.hidden = true;
  serverListElement.replaceChildren();
  serversHint.hidden = true;
  empty.hidden = false;
  emptyAction.hidden = true;
  const [title, text] = SETUP_HINTS[phase] || SETUP_HINTS.missing;
  emptyTitle.textContent = title;
  emptyText.textContent = text;
  return true;
}

function renderServers() {
  if (setupPhase() !== "ready") return;
  const { nodes, empty: message } = serverList(
    state,
    query,
    expandedServer,
  );
  serverListElement.replaceChildren(...nodes);
  empty.hidden = !message;
  serversHint.hidden = state.loading || Boolean(message);
  if (!message) return;
  emptyTitle.textContent = message.title;
  emptyText.textContent = message.text;
  emptyAction.hidden = !message.showAction;
}

function renderTunnels() {
  if (setupPhase() !== "ready") return;
  const all = state.tunnels || [];
  const tunnels = filterTunnels(all, query);
  tunnelListElement.replaceChildren(...tunnelList(tunnels));
  tunnelsEmpty.hidden = tunnels.length > 0;
  if (tunnels.length) return;
  const filtered = query.length > 0 && all.length > 0;
  tunnelsEmptyTitle.textContent = filtered ? "No matches" : "No active tunnels";
  tunnelsEmptyText.textContent = filtered
    ? "Try a different search."
    : "Connect to a resource from the Servers tab.";
}

function scheduleResize() {
  if (!state || resizeFrame) return;
  resizeFrame = requestAnimationFrame(() => {
    resizeFrame = 0;
    const height = Math.min(
      620,
      Math.max(180, Math.ceil(panel.getBoundingClientRect().height)),
    );
    if (height === lastHeight) return;
    lastHeight = height;
    post({ type: "resize", height });
  });
}

function render() {
  if (!state) return;
  const key = activeKey();
  applyTheme(state.theme, root);
  lightweightToggle.setAttribute(
    "aria-checked",
    state.lightweight ? "true" : "false",
  );
  renderRefresh(refreshButton, state.refreshing);
  renderBanner(banner, state.pollError);
  if (!renderSetupHint()) {
    renderTabs();
    renderTunnels();
    renderServers();
  }
  restoreFocus(key, panel);
  scheduleResize();
}

function toggleServer(server) {
  if (query) return;
  const key = `s|${server}`;
  expandedServer = expandedServer === server ? null : server;
  renderServers();
  restoreFocus(key, panel);
  scheduleResize();
}

panel.addEventListener("click", (event) => {
  const tabButton = event.target.closest("[data-tab]");
  if (tabButton) {
    setTab(tabButton.dataset.tab);
    return;
  }

  const element = event.target.closest("[data-action]");
  if (!element || element.disabled) return;
  const action = element.dataset.action;
  if (postSharedAction(action, element.dataset)) return;
  switch (action) {
    case "toggle_search":
      setSearch(!searchOpen);
      return;
    case "toggle_server":
      toggleServer(element.dataset.server);
      return;
    case "refresh":
      post({ type: "refresh" });
      return;
    case "open_main":
      post({ type: "open_main", page: element.dataset.page || "servers" });
      return;
    case "quit":
      post({ type: "quit" });
      return;
    case "set_lightweight":
      if (!state) return;
      post({ type: "set_lightweight", enabled: !state.lightweight });
      return;
    default:
      return;
  }
});

searchInput.addEventListener("input", () => {
  query = searchInput.value.trim();
  renderServers();
  renderTunnels();
  scheduleResize();
});

document.addEventListener("keydown", (event) => {
  const target = event.target;
  const typing =
    target instanceof HTMLElement &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.tagName === "SELECT");

  if (handleQuitShortcut(event)) return;

  if (event.key === "/" && !typing) {
    event.preventDefault();
    setSearch(true);
    return;
  }

  if (event.key === "Escape") {
    if (query) {
      query = "";
      searchInput.value = "";
      renderServers();
      renderTunnels();
      scheduleResize();
      event.preventDefault();
      return;
    }
    post({ type: "hide_panel" });
    return;
  }

  if (typing) return;

  if (target instanceof HTMLElement && target.dataset.tab) {
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      const next = target.dataset.tab === "servers" ? "tunnels" : "servers";
      setTab(next);
      tabs.find((button) => button.dataset.tab === next)?.focus();
      event.preventDefault();
      return;
    }
  }

  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    if (focusNextNav(panel, event.key === "ArrowDown")) event.preventDefault();
    return;
  }

  if (event.key === "ArrowRight" && expandedServer === null) {
    const element = document.activeElement;
    if (element && element.dataset.action === "toggle_server") {
      toggleServer(element.dataset.server);
      event.preventDefault();
    }
    return;
  }

  if (event.key === "ArrowLeft" && expandedServer !== null) {
    const key = `s|${expandedServer}`;
    expandedServer = null;
    renderServers();
    restoreFocus(key, panel);
    scheduleResize();
    event.preventDefault();
  }
});

const resizeObserver = new ResizeObserver(scheduleResize);
resizeObserver.observe(panel);

window.werbot = {
  setState(next) {
    if (!next || typeof next !== "object") return;
    state = next;
    render();
  },
  resetSearch,
  toast(message) {
    showToast(toast, message);
  },
};

post({ type: "ready" });

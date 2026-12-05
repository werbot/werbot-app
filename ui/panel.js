import { applyTheme, bannerNodes, post, showToast } from "./lib.js";
import { serverList, tunnelList } from "./panel-view.js";

const root = document.documentElement;
const panel = document.getElementById("panel");
const searchInput = document.getElementById("search");
const banner = document.getElementById("banner");
const tunnelsSection = document.getElementById("tunnels");
const tunnelListElement = document.getElementById("tunnel-list");
const serverListElement = document.getElementById("server-list");
const empty = document.getElementById("empty");
const emptyTitle = document.getElementById("empty-title");
const emptyText = document.getElementById("empty-text");
const emptyAction = document.getElementById("empty-action");
const refreshButton = document.querySelector('[data-action="refresh"]');
const lightweightToggle = document.getElementById("lightweight-toggle");
const toast = document.getElementById("toast");

let state = null;
let expandedServer = null;
let query = "";
let lastHeight = 0;
let resizeFrame = 0;

function activeKey() {
  const active = document.activeElement;
  return active && active.dataset ? active.dataset.key || null : null;
}

function restoreFocus(key) {
  if (!key) return;
  const target = Array.from(panel.querySelectorAll("[data-key]")).find(
    (element) => element.dataset.key === key,
  );
  if (target) target.focus({ preventScroll: true });
}

function renderBanner() {
  const nodes = bannerNodes(state.pollError);
  banner.hidden = nodes.length === 0;
  banner.replaceChildren(...nodes);
}

function renderRefresh() {
  refreshButton.disabled = Boolean(state.refreshing);
  refreshButton.classList.toggle("spinning", Boolean(state.refreshing));
  refreshButton.setAttribute("aria-busy", state.refreshing ? "true" : "false");
}

function renderServers() {
  const { nodes, empty: message } = serverList(
    state,
    query,
    expandedServer,
  );
  serverListElement.replaceChildren(...nodes);
  empty.hidden = !message;
  if (!message) return;
  emptyTitle.textContent = message.title;
  emptyText.textContent = message.text;
  emptyAction.hidden = !message.showAction;
}

function renderTunnels() {
  const tunnels = state.tunnels || [];
  tunnelsSection.hidden = tunnels.length === 0;
  tunnelListElement.replaceChildren(...tunnelList(tunnels));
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
  renderRefresh();
  renderBanner();
  renderTunnels();
  renderServers();
  restoreFocus(key);
  scheduleResize();
}

function toggleServer(server) {
  if (query) return;
  const key = `s|${server}`;
  expandedServer = expandedServer === server ? null : server;
  renderServers();
  restoreFocus(key);
  scheduleResize();
}

function navItems() {
  return Array.from(panel.querySelectorAll("[data-nav]")).filter(
    (element) => !element.disabled && element.offsetParent !== null,
  );
}

panel.addEventListener("click", (event) => {
  const element = event.target.closest("[data-action]");
  if (!element || element.disabled) return;
  const action = element.dataset.action;
  switch (action) {
    case "toggle_server":
      toggleServer(element.dataset.server);
      return;
    case "refresh":
      post({ type: "refresh" });
      return;
    case "open_main":
      post({ type: "open_main", page: element.dataset.page || "servers" });
      return;
    case "add_server":
      post({ type: "add_server" });
      return;
    case "quit":
      post({ type: "quit" });
      return;
    case "set_lightweight":
      if (!state) return;
      post({ type: "set_lightweight", enabled: !state.lightweight });
      return;
    case "open_terminal":
    case "connect":
    case "request_access":
      post({
        type: action,
        server: element.dataset.server,
        resource: element.dataset.resource,
      });
      return;
    case "copy_address":
    case "stop_tunnel":
      post({ type: action, id: Number(element.dataset.id) });
      return;
    case "copy_server_url":
    case "open_requests":
    case "relogin":
    case "logout":
      post({ type: action, server: element.dataset.server });
      return;
    default:
      return;
  }
});

searchInput.addEventListener("input", () => {
  query = searchInput.value.trim();
  renderServers();
  scheduleResize();
});

document.addEventListener("keydown", (event) => {
  const target = event.target;
  const typing =
    target instanceof HTMLElement &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.tagName === "SELECT");

  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "q") {
    event.preventDefault();
    post({ type: "quit" });
    return;
  }

  if (event.key === "/" && !typing) {
    event.preventDefault();
    searchInput.focus();
    return;
  }

  if (event.key === "Escape") {
    if (query) {
      query = "";
      searchInput.value = "";
      renderServers();
      scheduleResize();
      event.preventDefault();
      return;
    }
    post({ type: "hide_panel" });
    return;
  }

  if (typing) return;

  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    const items = navItems();
    if (!items.length) return;
    const index = items.indexOf(document.activeElement);
    let next;
    if (index < 0) {
      next = event.key === "ArrowDown" ? 0 : items.length - 1;
    } else if (event.key === "ArrowDown") {
      next = (index + 1) % items.length;
    } else {
      next = (index - 1 + items.length) % items.length;
    }
    items[next].focus();
    event.preventDefault();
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
    restoreFocus(key);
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
  toast(message) {
    showToast(toast, String(message ?? ""));
  },
};

post({ type: "ready" });

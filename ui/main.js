import {
  applyTheme,
  bannerNodes,
  hydrateIcons,
  post,
  showToast,
} from "./lib.js";
import {
  logRows,
  serverCards,
  skeletonCards,
  tunnelRows,
} from "./main-view.js";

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
const appVersion = document.getElementById("app-version");
const toast = document.getElementById("toast");
const navButtons = Array.from(document.querySelectorAll(".nav-item"));
const pages = Array.from(document.querySelectorAll("section[data-page]"));
const themeGroup = document.getElementById("theme-select");
const themeRadios = Array.from(
  themeGroup.querySelectorAll('input[name="theme"]'),
);
const pollInput = document.getElementById("poll-seconds");
const pollSave = document.getElementById("poll-save");
const autostartInput = document.getElementById("autostart");
const autostartNote = document.getElementById("autostart-note");
const loggingInput = document.getElementById("logging");
const lightweightInput = document.getElementById("lightweight");
const refreshButton = document.getElementById("refresh");
const werbotPath = document.getElementById("werbot-path");
const configPath = document.getElementById("config-path");
const logPath = document.getElementById("log-path");
const terminalValue = document.getElementById("terminal");
const settingsAppVersion = document.getElementById("settings-app-version");
const werbotVersion = document.getElementById("werbot-version");
const defaultServer = document.getElementById("default-server");
const loginBackdrop = document.getElementById("login-backdrop");
const loginInput = document.getElementById("login-server");
const loginError = document.getElementById("login-error");
const loginWait = document.getElementById("login-wait");
const loginOpenUrl = document.getElementById("login-open-url");
const loginContinue = document.getElementById("login-continue");
const loginCancel = document.getElementById("login-cancel");

const PAGES = ["servers", "tunnels", "logs", "settings"];

let state = null;
let page = "servers";
let openMenu = null;
let pollDirty = false;
let authOpen = false;
let authPhase = null;
let authReturnFocus = null;
let pending = {
  theme: false,
  autostart: false,
  poll: false,
  logging: false,
  lightweight: false,
};

function activeKey() {
  const active = document.activeElement;
  return active && active.dataset ? active.dataset.key || null : null;
}

function countLabel(count, singular, plural) {
  return `${count} ${count === 1 ? singular : plural}`;
}

function restoreFocus(key) {
  if (!key) return;
  const target = Array.from(
    document.querySelectorAll("[data-key]"),
  ).find((element) => element.dataset.key === key);
  if (target) target.focus({ preventScroll: true });
}

function openPage(next) {
  if (!PAGES.includes(next)) return;
  page = next;
  renderPage();
}

function renderPage() {
  for (const section of pages) {
    section.hidden = section.dataset.page !== page;
  }
  for (const button of navButtons) {
    if (button.dataset.page === page) {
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

function renderBanner() {
  const nodes = bannerNodes(state.pollError);
  banner.hidden = nodes.length === 0;
  banner.replaceChildren(...nodes);
}

function renderServers() {
  const servers = state.servers || [];
  const nodes = state.loading ? skeletonCards() : serverCards(servers, openMenu);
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

function pollSeconds() {
  const value = Number.parseInt(pollInput.value, 10);
  return Number.isInteger(value) && value >= 10 && value <= 3600
    ? value
    : null;
}

function updatePollSave() {
  const value = pollSeconds();
  pollSave.disabled = pending.poll || value === null || value === state?.pollSeconds;
}

function renderSettings() {
  appVersion.textContent = state.appVersion ? `v${state.appVersion}` : "";
  settingsAppVersion.textContent = state.appVersion || "";
  werbotVersion.textContent = state.werbotVersion || "";
  werbotPath.textContent = state.werbotPath || "";
  configPath.textContent = state.configPath || "";
  logPath.textContent = state.logPath || "Unavailable";
  terminalValue.textContent = state.terminal || "System default";
  defaultServer.textContent = state.defaultServer || "";

  const theme = state.theme || "system";
  for (const radio of themeRadios) {
    radio.checked = radio.value === theme;
    radio.disabled = pending.theme;
  }

  autostartInput.checked = Boolean(state.autostart);
  autostartInput.disabled = pending.autostart || !state.autostartAvailable;
  autostartNote.textContent = state.autostartAvailable
    ? ""
    : "Not available in this build.";

  if (!pending.logging) {
    loggingInput.checked = Boolean(state.logging);
  }
  loggingInput.disabled = pending.logging;

  if (!pending.lightweight) {
    lightweightInput.checked = Boolean(state.lightweight);
  }
  lightweightInput.disabled = pending.lightweight;

  if (!pollDirty && document.activeElement !== pollInput) {
    pollInput.value = String(state.pollSeconds ?? "");
  }
  updatePollSave();

  refreshButton.disabled = Boolean(state.refreshing);
  refreshButton.classList.toggle("spinning", Boolean(state.refreshing));
  refreshButton.setAttribute("aria-busy", state.refreshing ? "true" : "false");
}

function renderAuth() {
  const auth = state?.auth;
  const visible = Boolean(auth);

  if (!visible) {
    if (authOpen) {
      authOpen = false;
      authPhase = null;
      loginBackdrop.hidden = true;
      if (authReturnFocus && authReturnFocus.isConnected) {
        authReturnFocus.focus({ preventScroll: true });
      }
      authReturnFocus = null;
    }
    return;
  }

  const phase = auth.phase;
  const opening = !authOpen;
  if (opening) {
    authOpen = true;
    authReturnFocus = document.activeElement;
    loginInput.value = auth.server || "";
    loginBackdrop.hidden = false;
  }

  const waiting = phase === "waiting";
  const failed = phase === "error";
  loginInput.disabled = waiting;
  loginWait.hidden = !waiting;
  loginError.hidden = !failed;
  loginError.textContent = failed ? auth.error || "" : "";
  loginOpenUrl.hidden = !(waiting && auth.url);
  loginContinue.hidden = waiting;
  loginContinue.textContent = failed ? "Try again" : "Continue";

  if (opening || phase !== authPhase) {
    const target = waiting
      ? auth.url
        ? loginOpenUrl
        : loginCancel
      : loginInput;
    target.focus({ preventScroll: true });
  }
  authPhase = phase;
}

function render() {
  if (!state) return;
  const key = activeKey();
  applyTheme(state.theme, root);
  renderPage();
  renderNav();
  renderBanner();
  renderServers();
  renderTunnels();
  renderLogs();
  renderSettings();
  renderAuth();
  restoreFocus(key);
}

function closeMenu(server) {
  if (openMenu !== server) return;
  openMenu = null;
  renderServers();
  restoreFocus(`m|${server}`);
}

function savePoll() {
  const value = pollSeconds();
  if (pending.poll || value === null || value === state?.pollSeconds) return;
  pending.poll = true;
  post({ type: "set_poll_seconds", value });
  updatePollSave();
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
    case "copy_address":
    case "stop_tunnel":
      post({ type: action, id: Number(element.dataset.id) });
      return;
    case "copy_logs":
    case "clear_logs":
      post({ type: action });
      return;
    case "copy_server_url":
    case "relogin":
    case "logout":
      post({ type: action, server: element.dataset.server });
      closeMenu(element.dataset.server);
      return;
    case "open_requests":
      post({ type: action, server: element.dataset.server });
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
    case "login":
      post({ type: "login", server: loginInput.value });
      return;
    case "cancel_login":
    case "open_login_url":
    case "reset_default_server":
    case "refresh":
    case "add_server":
      post({ type: action });
      return;
    default:
      return;
  }
});

themeGroup.addEventListener("change", (event) => {
  const radio = event.target;
  if (!themeRadios.includes(radio) || radio.disabled) return;
  pending.theme = true;
  for (const item of themeRadios) item.disabled = true;
  post({ type: "set_theme", value: radio.value });
});

autostartInput.addEventListener("change", () => {
  pending.autostart = true;
  autostartInput.disabled = true;
  post({ type: "set_autostart", enabled: autostartInput.checked });
});

loggingInput.addEventListener("change", () => {
  pending.logging = true;
  loggingInput.disabled = true;
  post({ type: "set_logging", enabled: loggingInput.checked });
});

lightweightInput.addEventListener("change", () => {
  pending.lightweight = true;
  lightweightInput.disabled = true;
  post({ type: "set_lightweight", enabled: lightweightInput.checked });
});

loginInput.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || state?.auth?.phase === "waiting") return;
  event.preventDefault();
  post({ type: "login", server: loginInput.value });
});

pollInput.addEventListener("input", () => {
  pollDirty = true;
  updatePollSave();
});

pollInput.addEventListener("blur", () => {
  if (pollDirty) return;
  pollInput.value = String(state?.pollSeconds ?? "");
});

document.addEventListener("keydown", (event) => {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "q") {
    event.preventDefault();
    post({ type: "quit" });
    return;
  }

  if (event.key === "Escape" && authOpen) {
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
    pending = {
      theme: false,
      autostart: false,
      poll: false,
      logging: false,
      lightweight: false,
    };
    if (document.activeElement !== pollInput) pollDirty = false;
    render();
  },
  openPage,
  toast(message) {
    showToast(toast, String(message ?? ""));
  },
};

hydrateIcons();
post({ type: "ready" });

import { post } from "./lib.js";
import { renderRefresh } from "./view.js";

const themeGroup = document.getElementById("theme-select");
const themeRadios = Array.from(
  themeGroup.querySelectorAll('input[name="theme"]'),
);
const pollInput = document.getElementById("poll-seconds");
const pollSave = document.getElementById("poll-save");
const mcpEnabled = document.getElementById("mcp-enabled");
const mcpUrl = document.getElementById("mcp-url");
const mcpPortInput = document.getElementById("mcp-port");
const mcpPortSave = document.getElementById("mcp-port-save");
const mcpStatus = document.getElementById("mcp-status");
const mcpClient = document.getElementById("mcp-client");
const autostartInput = document.getElementById("autostart");
const autostartNote = document.getElementById("autostart-note");
const loggingInput = document.getElementById("logging");
const lightweightInput = document.getElementById("lightweight");
const refreshButton = document.getElementById("refresh");
const werbotPath = document.getElementById("werbot-path");
const configPath = document.getElementById("config-path");
const logPath = document.getElementById("log-path");
const terminalSelect = document.getElementById("terminal-select");
const settingsAppVersion = document.getElementById("settings-app-version");
const updateStatus = document.getElementById("settings-update-status");
const updateCheck = document.getElementById("settings-update-check");
const updateDownload = document.getElementById("settings-update-download");
const werbotVersion = document.getElementById("werbot-version");

const IDLE = {
  theme: false,
  terminal: false,
  autostart: false,
  poll: false,
  logging: false,
  lightweight: false,
  mcp: false,
  mcpPort: false,
};

let state = null;
let pollDirty = false;
let mcpDirty = false;
let pending = { ...IDLE };

// Takes a new app state: clears the pending flags of settings that were
// waiting for it and drops unsaved poll and MCP port edits unless focused.
export function syncSettings(next) {
  state = next;
  pending = { ...IDLE };
  if (document.activeElement !== pollInput) pollDirty = false;
  if (document.activeElement !== mcpPortInput) mcpDirty = false;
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

export function savePoll() {
  const value = pollSeconds();
  if (pending.poll || value === null || value === state?.pollSeconds) return;
  pending.poll = true;
  post({ type: "set_poll_seconds", value });
  updatePollSave();
}

function mcpPort() {
  const value = Number.parseInt(mcpPortInput.value, 10);
  return Number.isInteger(value) && value >= 1024 && value <= 65535
    ? value
    : null;
}

function updateMcpSave() {
  const value = mcpPort();
  mcpPortSave.disabled =
    pending.mcpPort || value === null || value === state?.mcp?.port;
}

export function saveMcpPort() {
  const value = mcpPort();
  if (pending.mcpPort || value === null || value === state?.mcp?.port) return;
  pending.mcpPort = true;
  post({ type: "set_mcp_port", value });
  updateMcpSave();
}

function renderUpdate() {
  const update = state.appUpdate || {};
  const phase = update.state || "idle";
  const hadFocus =
    document.activeElement === updateCheck ||
    document.activeElement === updateDownload;
  let status = "";
  let check = false;
  let checkDisabled = false;
  let checkSpinning = false;
  let download = false;
  let downloadDisabled = false;
  let downloadSpinning = false;

  switch (phase) {
    case "checking":
      status = "Checking…";
      check = true;
      checkDisabled = true;
      checkSpinning = true;
      break;
    case "latest":
      status = update.message || "You're up to date.";
      check = true;
      break;
    case "available": {
      const version = update.version ? ` ${update.version}` : "";
      status = `werbot-tray${version} is available.`;
      download = true;
      break;
    }
    case "downloading":
      status = "Downloading the update…";
      download = true;
      downloadDisabled = true;
      downloadSpinning = true;
      break;
    case "ready":
      status = update.message || "";
      break;
    case "error":
      status = update.message || "";
      check = true;
      break;
    case "idle":
    default:
      status = "Not checked yet.";
      check = true;
      break;
  }

  if (updateStatus.textContent !== status) updateStatus.textContent = status;
  updateStatus.hidden = status.length === 0;
  updateCheck.hidden = !check;
  updateCheck.disabled = checkDisabled;
  updateCheck.classList.toggle("spinning", checkSpinning);
  updateDownload.hidden = !download;
  updateDownload.disabled = downloadDisabled;
  updateDownload.classList.toggle("spinning", downloadSpinning);

  if (hadFocus) {
    const next = !updateCheck.hidden && !updateCheck.disabled
      ? updateCheck
      : !updateDownload.hidden && !updateDownload.disabled
        ? updateDownload
        : updateStatus.hidden
          ? null
          : updateStatus;
    if (next) next.focus();
  }
}

export function renderSettings() {
  settingsAppVersion.textContent = state.appVersion || "";
  werbotVersion.textContent = state.werbot?.version || "";
  werbotPath.textContent = state.werbot?.path || "";
  configPath.textContent = state.configPath || "";
  logPath.textContent = state.logPath || "Unavailable";
  renderUpdate();

  const theme = state.theme || "system";
  for (const radio of themeRadios) {
    radio.checked = radio.value === theme;
    radio.disabled = pending.theme;
  }

  const terminalOptions = state.terminalOptions || [];
  const terminalOptionsKey = JSON.stringify(terminalOptions);
  if (terminalSelect.dataset.options !== terminalOptionsKey) {
    terminalSelect.replaceChildren(
      ...terminalOptions.map((option) => {
        const item = document.createElement("option");
        item.value = option.id;
        item.textContent = option.label;
        return item;
      }),
    );
    terminalSelect.dataset.options = terminalOptionsKey;
  }
  terminalSelect.value = state.terminal || "default";
  terminalSelect.disabled = pending.terminal;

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

  const mcp = state.mcp || {};
  mcpUrl.textContent = mcp.url || "";
  mcpStatus.textContent =
    mcp.state === "running"
      ? "Running"
      : mcp.state === "error"
        ? mcp.error || "Error"
        : "Off";
  mcpStatus.classList.toggle("error", mcp.state === "error");
  mcpClient.textContent = mcp.url
    ? `claude mcp add --transport http werbot ${mcp.url}`
    : "";
  if (!pending.mcp) mcpEnabled.checked = Boolean(mcp.enabled);
  mcpEnabled.disabled = pending.mcp || state.werbot?.state !== "ready";
  if (!mcpDirty && document.activeElement !== mcpPortInput) {
    mcpPortInput.value = String(mcp.port ?? "");
  }
  mcpPortInput.disabled = pending.mcpPort;
  updateMcpSave();

  renderRefresh(refreshButton, state.refreshing);
}

themeGroup.addEventListener("change", (event) => {
  const radio = event.target;
  if (!themeRadios.includes(radio) || radio.disabled) return;
  pending.theme = true;
  for (const item of themeRadios) item.disabled = true;
  post({ type: "set_theme", value: radio.value });
});

terminalSelect.addEventListener("change", () => {
  if (terminalSelect.disabled) return;
  pending.terminal = true;
  terminalSelect.disabled = true;
  post({ type: "set_terminal", value: terminalSelect.value });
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

pollInput.addEventListener("input", () => {
  pollDirty = true;
  updatePollSave();
});

pollInput.addEventListener("blur", () => {
  if (pollDirty) return;
  pollInput.value = String(state?.pollSeconds ?? "");
});

mcpEnabled.addEventListener("change", () => {
  pending.mcp = true;
  mcpEnabled.disabled = true;
  post({ type: "set_mcp_enabled", enabled: mcpEnabled.checked });
});

mcpPortInput.addEventListener("input", () => {
  mcpDirty = true;
  updateMcpSave();
});

mcpPortInput.addEventListener("blur", () => {
  if (mcpDirty) return;
  mcpPortInput.value = String(state?.mcp?.port ?? "");
});

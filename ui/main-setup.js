const setupSection = document.getElementById("setup");
const setupMessage = document.getElementById("setup-message");
const setupStatusTitle = document.getElementById("setup-status-title");
const setupPath = document.getElementById("setup-path");
const setupVersion = document.getElementById("setup-version");
const setupError = document.getElementById("setup-error");
const setupDownload = document.getElementById("setup-download");
const setupSpinner = document.getElementById("setup-spinner");

const SETUP_DOWNLOAD_PHASES = ["missing", "old", "error"];

export function setupPhase(state) {
  return state?.werbot?.state || "ready";
}

export function renderSetup(state, pages) {
  const phase = setupPhase(state);
  const active = phase !== "ready";
  setupSection.hidden = !active;
  if (!active) {
    setupDownload.disabled = true;
    setupSpinner.classList.remove("spinning");
    return;
  }

  for (const section of pages) section.hidden = true;

  const view = state.werbot || {};
  const message = view.message || "";
  let status = "";
  let subtitle = "";

  switch (phase) {
    case "detecting":
      status = "Looking for werbot…";
      subtitle = "Checking common install locations and your PATH.";
      break;
    case "missing":
      status = "werbot is not installed";
      break;
    case "old":
      status = "werbot needs an update";
      break;
    case "error":
      status = "werbot could not be started";
      break;
    case "downloading":
      status = "Downloading werbot…";
      subtitle =
        "Fetching the latest release from GitHub and verifying its checksum.";
      break;
    default:
      return;
  }

  setupStatusTitle.textContent = status;
  setupMessage.textContent = subtitle;
  setupPath.textContent = view.path || "";
  setupPath.hidden = !view.path;
  setupVersion.textContent = view.version || "";
  setupVersion.hidden = !view.version;

  const failed = SETUP_DOWNLOAD_PHASES.includes(phase);
  const showError = failed && message.length > 0;
  setupError.hidden = !showError;
  setupError.textContent = showError ? message : "";

  setupDownload.disabled = !failed;
  setupSpinner.classList.toggle(
    "spinning",
    phase === "detecting" || phase === "downloading",
  );
}

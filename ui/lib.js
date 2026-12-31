const SVG_TAGS = new Set([
  "svg",
  "path",
  "circle",
  "rect",
  "line",
  "polyline",
  "g",
]);

const SVG_NS = "http://www.w3.org/2000/svg";

export function post(message) {
  const ipc = window.ipc;
  if (ipc && typeof ipc.postMessage === "function") {
    ipc.postMessage(JSON.stringify(message));
  }
}

export function h(tag, props, ...children) {
  const element = SVG_TAGS.has(tag)
    ? document.createElementNS(SVG_NS, tag)
    : document.createElement(tag);

  if (props) {
    for (const [key, value] of Object.entries(props)) {
      if (value === undefined || value === null || value === false) continue;
      if (key === "class") {
        element.setAttribute("class", value);
      } else if (key === "text") {
        element.textContent = String(value);
      } else if (key === "dataset") {
        for (const [name, data] of Object.entries(value)) {
          if (data !== undefined && data !== null) {
            element.dataset[name] = String(data);
          }
        }
      } else if (value === true) {
        element.setAttribute(key, "");
      } else {
        element.setAttribute(key, String(value));
      }
    }
  }

  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) continue;
    element.append(
      child instanceof Node ? child : document.createTextNode(String(child)),
    );
  }

  return element;
}

export function relativeExpiry(iso, now = Date.now()) {
  if (!iso) return "";
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return "";
  const seconds = Math.floor((then - now) / 1000);
  if (seconds <= 0) return "expired";
  if (seconds < 60) return "<1m";
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)}h`;
  return `${Math.floor(seconds / 86400)}d`;
}

export function countLabel(count, singular, plural) {
  return `${count} ${count === 1 ? singular : plural}`;
}

export function serverTone(server) {
  let sum = 0;
  for (const char of String(server ?? "")) sum += char.charCodeAt(0);
  return `tone-${(sum % 4) + 1}`;
}

export function serverInitial(server) {
  const label = serverLabel(String(server ?? ""));
  const first = label.match(/[a-z0-9]/i);
  return first ? first[0].toUpperCase() : "?";
}

const CLOUD_LABEL = "SaaS werbot";
const CLOUD_HOSTS = new Set(["werbot.net", "www.werbot.net"]);

export function serverLabel(server) {
  try {
    const host = new URL(server).host;
    if (!host) return server;
    return CLOUD_HOSTS.has(host.toLowerCase()) ? CLOUD_LABEL : host;
  } catch {
    return server;
  }
}

export function serverMeta(server, { organization = true } = {}) {
  if (server.state === "error" && server.error) return server.error;
  const parts = [];
  if (server.state === "expired") parts.push("expired");
  if (organization && server.organization) parts.push(server.organization);
  const token = relativeExpiry(server.tokenExpires);
  if (token) parts.push(`token ${token}`);
  const cert = relativeExpiry(server.certificateExpires);
  if (cert) parts.push(`cert ${cert}`);
  return parts.join(" · ");
}

export function serverMetaClass(server) {
  if (server.state === "error") return "server-meta error";
  if (server.state === "expired") return "server-meta warn";
  return "server-meta";
}

export function applyTheme(theme, target = document.documentElement) {
  const next = ["system", "light", "dark"].includes(theme) ? theme : "system";
  if (target.getAttribute("data-theme") !== next) {
    target.setAttribute("data-theme", next);
  }
}

export function activeKey() {
  const active = document.activeElement;
  return active && active.dataset ? active.dataset.key || null : null;
}

export function restoreFocus(key, root = document) {
  if (!key) return;
  const target = Array.from(root.querySelectorAll("[data-key]")).find(
    (element) => element.dataset.key === key,
  );
  if (target) target.focus({ preventScroll: true });
}

// Moves focus to the next (or previous) visible [data-nav] item in root.
export function focusNextNav(root, forward) {
  const items = Array.from(root.querySelectorAll("[data-nav]")).filter(
    (element) => !element.disabled && element.offsetParent !== null,
  );
  if (!items.length) return false;
  const index = items.indexOf(document.activeElement);
  const next =
    index < 0
      ? forward
        ? 0
        : items.length - 1
      : (index + items.length + (forward ? 1 : -1)) % items.length;
  items[next].focus();
  return true;
}

// Posts the click actions both windows handle the same way.
// Returns false for any other action so the caller can handle it.
export function postSharedAction(action, data) {
  switch (action) {
    case "open_terminal":
    case "connect":
    case "request_access":
    case "open_web":
    case "kube_login":
      post({ type: action, server: data.server, resource: data.resource });
      return true;
    case "copy_address":
    case "stop_tunnel":
    case "stop_session":
      post({ type: action, id: Number(data.id) });
      return true;
    case "open_requests":
      post({ type: action, server: data.server });
      return true;
    default:
      return false;
  }
}

export function handleQuitShortcut(event) {
  if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== "q") {
    return false;
  }
  event.preventDefault();
  post({ type: "quit" });
  return true;
}

let toastTimer = 0;

export function showToast(node, message, duration = 2000) {
  if (!node) return;
  node.textContent = String(message ?? "");
  node.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => node.classList.remove("visible"), duration);
}

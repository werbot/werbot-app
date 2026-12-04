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

export function applyTheme(theme, target = document.documentElement) {
  const next = ["system", "light", "dark"].includes(theme) ? theme : "system";
  if (target.getAttribute("data-theme") !== next) {
    target.setAttribute("data-theme", next);
  }
}

let toastTimer = 0;

export function showToast(node, message, duration = 2000) {
  if (!node) return;
  node.textContent = message;
  node.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => node.classList.remove("visible"), duration);
}

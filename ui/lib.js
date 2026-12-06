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

const ICONS = {
  brand: [
    [
      "path",
      {
        d: "m80.5 218-80.098389-134h44.249989 44.25l37.0984 58.5z",
        "clip-rule": "evenodd",
        "fill-rule": "evenodd",
        transform: "translate(0 5.69) scale(0.056338)",
      },
    ],
    [
      "path",
      {
        d: "m347.5 218 78.5-134h-88.5l-36.5 58z",
        "clip-rule": "evenodd",
        "fill-rule": "evenodd",
        transform: "translate(0 5.69) scale(0.056338)",
      },
    ],
    [
      "path",
      {
        d: "m252.967 224-39.467-68.092-39.467 68.092h-90.033l84.483-140h90.017l84.5 140z",
        transform: "translate(0 5.69) scale(0.056338)",
      },
    ],
    [
      "path",
      {
        d: "m44.3237 0-44.3237 78h426l-44.324-78z",
        transform: "translate(0 5.69) scale(0.056338)",
      },
    ],
  ],
  chevron: [["path", { d: "m9 6 6 6-6 6" }]],
  copy: [
    ["rect", { x: 9, y: 9, width: 10, height: 10, rx: 2 }],
    [
      "path",
      { d: "M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1" },
    ],
  ],
  stop: [["rect", { x: 6, y: 6, width: 12, height: 12, rx: 2 }]],
  servers: [
    ["rect", { x: 3, y: 4, width: 18, height: 6, rx: 2 }],
    ["rect", { x: 3, y: 14, width: 18, height: 6, rx: 2 }],
    ["line", { x1: 7, y1: 7, x2: 7.01, y2: 7 }],
    ["line", { x1: 7, y1: 17, x2: 7.01, y2: 17 }],
  ],
  tunnels: [
    ["circle", { cx: 6, cy: 19, r: 2 }],
    ["circle", { cx: 18, cy: 5, r: 2 }],
    ["path", { d: "M8 19h5a5 5 0 0 0 5-5V7" }],
  ],
  logs: [
    [
      "path",
      {
        d: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z",
      },
    ],
    ["path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }],
    ["line", { x1: 9, y1: 13, x2: 15, y2: 13 }],
    ["line", { x1: 9, y1: 17, x2: 15, y2: 17 }],
  ],
  settings: [
    ["line", { x1: 4, y1: 6, x2: 11, y2: 6 }],
    ["line", { x1: 17, y1: 6, x2: 20, y2: 6 }],
    ["circle", { cx: 14, cy: 6, r: 3 }],
    ["line", { x1: 4, y1: 12, x2: 7, y2: 12 }],
    ["line", { x1: 13, y1: 12, x2: 20, y2: 12 }],
    ["circle", { cx: 10, cy: 12, r: 3 }],
    ["line", { x1: 4, y1: 18, x2: 15, y2: 18 }],
    ["line", { x1: 19, y1: 18, x2: 20, y2: 18 }],
    ["circle", { cx: 17, cy: 18, r: 2 }],
  ],
  search: [
    ["circle", { cx: 11, cy: 11, r: 7 }],
    ["line", { x1: 16.5, y1: 16.5, x2: 21, y2: 21 }],
  ],
  plus: [
    ["line", { x1: 12, y1: 5, x2: 12, y2: 19 }],
    ["line", { x1: 5, y1: 12, x2: 19, y2: 12 }],
  ],
  refresh: [
    ["path", { d: "M20 12a8 8 0 1 1-2.34-5.66" }],
    ["path", { d: "M20 4v6h-6" }],
  ],
  clear: [
    ["line", { x1: 6, y1: 6, x2: 18, y2: 18 }],
    ["line", { x1: 18, y1: 6, x2: 6, y2: 18 }],
  ],
};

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

export function icon(name) {
  return h(
    "svg",
    {
      class: "icon",
      viewBox: "0 0 24 24",
      "aria-hidden": "true",
      focusable: "false",
    },
    ...ICONS[name].map(([tag, attrs]) => h(tag, attrs)),
  );
}

export function hydrateIcons(root = document) {
  for (const slot of root.querySelectorAll("[data-icon]")) {
    const svg = icon(slot.dataset.icon);
    for (const name of slot.classList) svg.classList.add(name);
    slot.replaceWith(svg);
  }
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

export function serverLabel(server) {
  try {
    return new URL(server).host || server;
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

export const ACTION_LABELS = {
  terminal: "Open",
  connect: "Connect",
  request: "Request",
};

export const ACTION_TYPES = {
  terminal: "open_terminal",
  connect: "connect",
  request: "request_access",
};

export function actionButtons(resource, server, disabled) {
  return (resource.actions || [])
    .filter((action) => ACTION_LABELS[action] !== undefined)
    .map((action) => {
      const connected = action === "connect" && resource.connected;
      return h(
        "button",
        {
          type: "button",
          class: "btn",
          disabled: disabled || connected || undefined,
          dataset: {
            action: ACTION_TYPES[action],
            server,
            resource: resource.name,
            key: `r|${server}|${resource.name}|${ACTION_TYPES[action]}`,
            nav: "",
          },
        },
        ACTION_LABELS[action],
      );
    });
}

export function bannerNodes(error) {
  if (!error) return [];
  return [
    h("span", { class: "banner-text", text: error }),
    h(
      "button",
      {
        type: "button",
        class: "btn",
        dataset: { action: "refresh", key: "banner|retry", nav: "" },
      },
      "Retry",
    ),
  ];
}

let toastTimer = 0;

export function showToast(node, message, duration = 2000) {
  if (!node) return;
  node.textContent = message;
  node.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => node.classList.remove("visible"), duration);
}

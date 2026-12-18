import { h } from "./lib.js";

const ICONS = {
  brand: [
    [
      "path",
      {
        d: "m80.5 218-80.098389-134h44.249989 44.25l37.0984 58.5z",
        "clip-rule": "evenodd",
        "fill-rule": "evenodd",
        transform: "translate(0 5.69) scale(0.056338) translate(0 8)",
      },
    ],
    [
      "path",
      {
        d: "m347.5 218 78.5-134h-88.5l-36.5 58z",
        "clip-rule": "evenodd",
        "fill-rule": "evenodd",
        transform: "translate(0 5.69) scale(0.056338) translate(0 8)",
      },
    ],
    [
      "path",
      {
        d: "m252.967 224-39.467-68.092-39.467 68.092h-90.033l84.483-140h90.017l84.5 140z",
        transform: "translate(0 5.69) scale(0.056338) translate(0 8)",
      },
    ],
    [
      "path",
      {
        d: "m44.3237 0-44.3237 78h426l-44.324-78z",
        transform: "translate(0 5.69) scale(0.056338) translate(0 -8)",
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
  terminal: [
    ["polyline", { points: "4 17 10 11 4 5" }],
    ["line", { x1: 12, y1: 19, x2: 20, y2: 19 }],
  ],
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
  history: [
    ["path", { d: "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" }],
    ["path", { d: "M3 3v5h5" }],
    ["path", { d: "M12 7v5l4 2" }],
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
    [
      "path",
      {
        d: "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
      },
    ],
    ["circle", { cx: 12, cy: 12, r: 3 }],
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
    ["path", { d: "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" }],
    ["path", { d: "M21 3v5h-5" }],
    ["path", { d: "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" }],
    ["path", { d: "M8 16H3v5" }],
  ],
  clear: [
    ["line", { x1: 6, y1: 6, x2: 18, y2: 18 }],
    ["line", { x1: 18, y1: 6, x2: 6, y2: 18 }],
  ],
  feather: [
    [
      "path",
      {
        d: "M12.67 19a2 2 0 0 0 1.416-.588l6.154-6.172a6 6 0 0 0-8.49-8.49L5.586 9.914A2 2 0 0 0 5 11.328V18a1 1 0 0 0 1 1z",
      },
    ],
    ["path", { d: "M16 8 2 22" }],
    ["path", { d: "M17.5 15H9" }],
  ],
  "external-link": [
    ["path", { d: "M15 3h6v6" }],
    ["path", { d: "M10 14 21 3" }],
    [
      "path",
      { d: "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" },
    ],
  ],
  power: [
    ["path", { d: "M12 2v10" }],
    ["path", { d: "M18.36 6.64a9 9 0 1 1-12.73 0" }],
  ],
};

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

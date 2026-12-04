import { h, relativeExpiry } from "./lib.js";

const ACTION_LABELS = {
  terminal: "Open",
  connect: "Connect",
  request: "Request",
};

const ACTION_TYPES = {
  terminal: "open_terminal",
  connect: "connect",
  request: "request_access",
};

const ICONS = {
  chevron: [["path", { d: "m9 6 6 6-6 6" }]],
  copy: [
    ["rect", { x: 9, y: 9, width: 10, height: 10, rx: 2 }],
    [
      "path",
      { d: "M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1" },
    ],
  ],
  stop: [["rect", { x: 6, y: 6, width: 12, height: 12, rx: 2 }]],
};

function icon(name) {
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

function serverLabel(server) {
  try {
    return new URL(server).host || server;
  } catch {
    return server;
  }
}

function matches(value, query) {
  return Boolean(value) && value.toLowerCase().includes(query.toLowerCase());
}

function serverMeta(server) {
  if (server.state === "error" && server.error) return server.error;
  const parts = [];
  if (server.state === "expired") parts.push("expired");
  if (server.organization) parts.push(server.organization);
  const token = relativeExpiry(server.tokenExpires);
  if (token) parts.push(`token ${token}`);
  const cert = relativeExpiry(server.certificateExpires);
  if (cert) parts.push(`cert ${cert}`);
  return parts.join(" · ");
}

function serverMetaClass(server) {
  if (server.state === "error") return "server-meta error";
  if (server.state === "expired") return "server-meta warn";
  return "server-meta";
}

function actionButton(server, resource, action, disabled) {
  const type = ACTION_TYPES[action];
  return h(
    "button",
    {
      type: "button",
      class: "btn",
      disabled: disabled || undefined,
      dataset: {
        action: type,
        server: server.server,
        resource: resource.name,
        key: `r|${server.server}|${resource.name}|${type}`,
        nav: "",
      },
    },
    ACTION_LABELS[action],
  );
}

function resourceRow(server, resource, disabled) {
  const actions = (resource.actions || []).filter(
    (action) => ACTION_LABELS[action] !== undefined,
  );
  return h(
    "div",
    { class: "resource" },
    h("span", { class: "resource-type", text: resource.type || "" }),
    h("span", { class: "resource-name", text: resource.name }),
    resource.access ? h("span", { class: "badge", text: resource.access }) : null,
    h(
      "span",
      { class: "resource-actions" },
      ...actions.map((action) =>
        actionButton(server, resource, action, disabled),
      ),
    ),
  );
}

function linkButton(label, action, server) {
  return h(
    "button",
    {
      type: "button",
      class: "link-btn",
      dataset: {
        action,
        server,
        key: `a|${server}|${action}`,
        nav: "",
      },
    },
    label,
  );
}

function serverItem(server, expanded) {
  const item = h("li", { class: expanded ? "server expanded" : "server" });
  item.append(
    h(
      "button",
      {
        type: "button",
        class: "server-row",
        "aria-expanded": expanded ? "true" : "false",
        dataset: {
          action: "toggle_server",
          server: server.server,
          key: `s|${server.server}`,
          nav: "",
        },
      },
      h("span", {
        class: `dot ${server.state || ""}`.trim(),
        "aria-hidden": "true",
      }),
      h(
        "span",
        { class: "server-main" },
        h(
          "span",
          { class: "server-line" },
          h("span", {
            class: "server-host",
            text: serverLabel(server.server),
          }),
          server.login
            ? h("span", { class: "server-login", text: server.login })
            : null,
        ),
        h("span", {
          class: serverMetaClass(server),
          text: serverMeta(server),
        }),
      ),
      h("span", { class: "chevron" }, icon("chevron")),
    ),
  );
  if (!expanded) return item;

  const body = h("div", { class: "server-body" });
  const disabled = server.state !== "ok";
  for (const resource of server.resources || []) {
    body.append(resourceRow(server, resource, disabled));
  }
  if (!(server.resources || []).length) {
    body.append(h("p", { class: "muted", text: "No resources" }));
  }
  const pending = (server.toApprove || []).length;
  if (pending) {
    body.append(
      h(
        "button",
        {
          type: "button",
          class: "pending",
          dataset: {
            action: "open_requests",
            server: server.server,
            key: `p|${server.server}`,
            nav: "",
          },
        },
        `${pending} ${pending === 1 ? "request" : "requests"} to approve`,
      ),
    );
  }
  body.append(
    h(
      "div",
      { class: "server-actions" },
      linkButton("Copy URL", "copy_server_url", server.server),
      linkButton("Re-login", "relogin", server.server),
      linkButton("Log out", "logout", server.server),
    ),
  );
  item.append(body);
  return item;
}

function filterServers(servers, query) {
  if (!query) return servers;
  const result = [];
  for (const server of servers) {
    const serverMatches = matches(server.server, query) || matches(server.login, query);
    const resources = (server.resources || []).filter(
      (resource) => matches(resource.name, query) || matches(resource.type, query),
    );
    if (serverMatches) {
      result.push(server);
    } else if (resources.length) {
      result.push({ ...server, resources });
    }
  }
  return result;
}

function skeletonRows() {
  return [0, 1, 2].map(() =>
    h(
      "li",
      { class: "skeleton-row" },
      h("span", { class: "skeleton-dot" }),
      h(
        "span",
        { class: "skeleton-lines" },
        h("span", { class: "skeleton-line skeleton long" }),
        h("span", { class: "skeleton-line skeleton short" }),
      ),
    ),
  );
}

export function serverList(state, query, expandedServer) {
  const all = state.servers || [];
  if (state.loading) {
    return { nodes: skeletonRows(), empty: null };
  }
  const servers = filterServers(all, query);
  if (servers.length) {
    return {
      nodes: servers.map((server) =>
        serverItem(
          server,
          server.server === expandedServer || query.length > 0,
        ),
      ),
      empty: null,
    };
  }
  const noServers = all.length === 0;
  return {
    nodes: [],
    empty: {
      title: noServers ? "No servers yet" : "No matches",
      text: noServers
        ? "Add a server to get started."
        : "Try a different search.",
      showAction: noServers,
    },
  };
}

export function tunnelList(tunnels) {
  return tunnels.map((tunnel) =>
    h(
      "li",
      { class: "tunnel", title: tunnel.server },
      h("span", { class: "dot ok", "aria-hidden": "true" }),
      h("span", { class: "tunnel-name", text: tunnel.resource }),
      h("span", { class: "tunnel-addr", text: tunnel.addr || "starting…" }),
      h(
        "button",
        {
          type: "button",
          class: "icon-btn",
          "aria-label": `Copy address for ${tunnel.resource}`,
          title: "Copy address",
          disabled: tunnel.addr ? undefined : true,
          dataset: {
            action: "copy_address",
            id: tunnel.id,
            key: `t|${tunnel.id}|copy`,
            nav: "",
          },
        },
        icon("copy"),
      ),
      h(
        "button",
        {
          type: "button",
          class: "icon-btn",
          "aria-label": `Stop tunnel ${tunnel.resource}`,
          title: "Stop tunnel",
          dataset: {
            action: "stop_tunnel",
            id: tunnel.id,
            key: `t|${tunnel.id}|stop`,
            nav: "",
          },
        },
        icon("stop"),
      ),
    ),
  );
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

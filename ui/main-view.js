import {
  actionButtons,
  h,
  icon,
  serverInitial,
  serverLabel,
  serverMeta,
  serverMetaClass,
  serverTone,
} from "./lib.js";

function menuItem(label, action, server) {
  return h(
    "button",
    {
      type: "button",
      class: "menu-item",
      role: "menuitem",
      dataset: {
        action,
        server,
        key: `mm|${server}|${action}`,
        nav: "",
      },
    },
    label,
  );
}

function serverMenu(server) {
  return h(
    "div",
    { class: "menu", role: "menu" },
    menuItem("Copy server URL", "copy_server_url", server),
    menuItem("Re-login", "relogin", server),
    menuItem("Log out", "logout", server),
  );
}

function menuButton(server, open) {
  return h(
    "div",
    { class: "menu-wrap" },
    h(
      "button",
      {
        type: "button",
        class: "icon-btn menu-toggle",
        "aria-label": "Server actions",
        "aria-expanded": open ? "true" : "false",
        dataset: {
          action: "toggle_menu",
          server,
          key: `m|${server}`,
          nav: "",
        },
      },
      "⋯",
    ),
    open ? serverMenu(server) : null,
  );
}

function resourceRow(server, resource, disabled) {
  return h(
    "div",
    { class: "resource-row" },
    h("span", { class: "resource-type", text: resource.type || "" }),
    h("span", { class: "resource-name", text: resource.name }),
    h("span", {
      class: "resource-gateway",
      text: resource.gateway || "",
    }),
    resource.access ? h("span", { class: "badge", text: resource.access }) : null,
    h(
      "span",
      { class: "resource-actions" },
      ...actionButtons(resource, server.server, disabled),
    ),
  );
}

function serverAvatar(server) {
  return h("span", {
    class: `server-avatar ${serverTone(server.server)}`,
    "aria-hidden": "true",
    text: serverInitial(server.server),
  });
}

function serverStatus(server) {
  return h(
    "div",
    { class: "server-status" },
    h("span", {
      class: `dot ${server.state || ""}`.trim(),
      "aria-hidden": "true",
    }),
    h("span", {
      class: serverMetaClass(server),
      text: serverMeta(server, { organization: false }),
    }),
  );
}

function serverIdentity(server) {
  const host = serverLabel(server.server);
  return h(
    "div",
    { class: "server-id" },
    h(
      "div",
      { class: "server-title" },
      h("span", { class: "server-host", title: host, text: host }),
      server.organization
        ? h("span", {
            class: "badge server-org",
            title: server.organization,
            text: server.organization,
          })
        : null,
    ),
    server.login
      ? h("span", {
          class: "server-login",
          title: server.login,
          text: server.login,
        })
      : null,
  );
}

function serverCard(server, menuOpen) {
  const card = h("article", { class: "card server-card" });
  card.append(
    h(
      "div",
      { class: "server-head" },
      serverAvatar(server),
      serverIdentity(server),
      serverStatus(server),
      menuButton(server.server, menuOpen),
    ),
  );

  const resources = server.resources || [];
  const disabled = server.state !== "ok";
  const table = h("div", { class: "resource-table" });
  if (resources.length) {
    for (const resource of resources) {
      table.append(resourceRow(server, resource, disabled));
    }
  } else {
    table.append(h("p", { class: "muted", text: "No resources" }));
  }
  card.append(table);

  const pending = (server.toApprove || []).length;
  if (pending) {
    card.append(
      h(
        "div",
        { class: "approvals" },
        h(
          "button",
          {
            type: "button",
            class: "btn",
            dataset: {
              action: "open_requests",
              server: server.server,
              key: `p|${server.server}`,
              nav: "",
            },
          },
          `${pending} ${pending === 1 ? "request" : "requests"} to approve`,
        ),
      ),
    );
  }
  return card;
}

export function serverCards(servers, openMenu) {
  return (servers || []).map((server) =>
    serverCard(server, server.server === openMenu),
  );
}

export function skeletonCards() {
  return [0, 1, 2].map(() =>
    h(
      "div",
      { class: "card server-card skeleton-card" },
      h(
        "div",
        { class: "server-head" },
        h("span", { class: "skeleton skeleton-avatar" }),
        h(
          "div",
          { class: "skeleton-lines" },
          h("span", { class: "skeleton skeleton-line" }),
          h("span", { class: "skeleton skeleton-line short" }),
        ),
        h("span", { class: "skeleton skeleton-status" }),
        h("span", { class: "skeleton skeleton-menu" }),
      ),
      h(
        "div",
        { class: "resource-table" },
        h("span", { class: "skeleton skeleton-resource" }),
      ),
    ),
  );
}

function tunnelRow(tunnel) {
  const server = serverLabel(tunnel.server);
  const addr = tunnel.addr || "Starting…";
  return h(
    "div",
    { class: "tunnel-row" },
    h("span", { class: "row-icon", "aria-hidden": "true" }, icon("tunnels")),
    h(
      "div",
      { class: "tunnel-main" },
      h("span", {
        class: "tunnel-resource",
        title: tunnel.resource,
        text: tunnel.resource,
      }),
      h("span", { class: "tunnel-server", title: server, text: server }),
    ),
    h("span", { class: "tunnel-addr", title: addr, text: addr }),
    h(
      "div",
      { class: "tunnel-actions" },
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

export function tunnelRows(tunnels) {
  return (tunnels || []).map(tunnelRow);
}

function logTime(ts) {
  const date = new Date(ts * 1000);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function logRow(entry) {
  const level = entry.level || "info";
  const date = new Date(entry.ts * 1000);
  const iso = Number.isNaN(date.getTime()) ? "" : date.toISOString();
  return h(
    "div",
    { class: `log-row ${level}` },
    h("time", {
      class: "log-time",
      datetime: iso,
      title: iso,
      text: logTime(entry.ts),
    }),
    h("span", { class: `log-level ${level}`, text: level }),
    h("span", { class: "log-message", text: entry.message || "" }),
  );
}

export function logRows(entries) {
  return (entries || []).map(logRow);
}

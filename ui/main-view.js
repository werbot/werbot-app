import { icon } from "./icons.js";
import { h, serverLabel } from "./lib.js";
import {
  actionButtons,
  requestsButton,
  serverAvatar,
  serverStateNodes,
  tunnelParts,
} from "./view.js";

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
    menuItem("Organizations…", "open_organizations", server),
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

function resourceRow(server, resource, disabled, tunnels) {
  return h(
    "div",
    { class: "resource-row" },
    h("span", { class: "resource-type", text: resource.type || "" }),
    h("span", { class: "resource-name", text: resource.name }),
    resource.access ? h("span", { class: "badge", text: resource.access }) : null,
    h(
      "span",
      { class: "resource-actions" },
      ...actionButtons(resource, server.server, disabled, tunnels),
    ),
  );
}

function serverStatus(server) {
  return h(
    "div",
    { class: "server-status" },
    ...serverStateNodes(server, { organization: false }),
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

function serverCard(server, menuOpen, tunnels) {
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
      table.append(resourceRow(server, resource, disabled, tunnels));
    }
  } else {
    table.append(h("p", { class: "muted", text: "No resources" }));
  }
  card.append(table);

  const requests = requestsButton(server, "btn");
  if (requests) card.append(h("div", { class: "approvals" }, requests));
  return card;
}

export function serverCards(servers, openMenu, tunnels) {
  return (servers || []).map((server) =>
    serverCard(server, server.server === openMenu, tunnels),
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

export function tunnelRows(tunnels) {
  return (tunnels || []).map((tunnel) =>
    h("div", { class: "tunnel-row" }, ...tunnelParts(tunnel, "Starting…")),
  );
}

const SESSION_ACTIONS = {
  open: "Open",
  request: "Request",
  kube_login: "Kubectl login",
};

function sessionTime(ts) {
  const date = new Date(ts * 1000);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function sessionRow(session) {
  const server = serverLabel(session.server);
  const action = SESSION_ACTIONS[session.action] || SESSION_ACTIONS.open;
  const date = new Date(session.startedAt * 1000);
  const iso = Number.isNaN(date.getTime()) ? "" : date.toISOString();
  return h(
    "div",
    { class: "session-row" },
    h("span", { class: "row-icon", "aria-hidden": "true" }, icon("terminal")),
    h(
      "div",
      { class: "session-main" },
      h("span", {
        class: "session-resource",
        title: session.resource,
        text: session.resource,
      }),
      h("span", { class: "session-server", title: server, text: server }),
    ),
    h("span", {
      class: `badge session-action ${session.action || "open"}`,
      text: action,
    }),
    h("time", {
      class: "session-time",
      datetime: iso,
      title: iso,
      text: sessionTime(session.startedAt),
    }),
    h(
      "div",
      { class: "session-actions" },
      h(
        "button",
        {
          type: "button",
          class: "icon-btn",
          "aria-label": `Close session ${session.resource}`,
          title: "Close session",
          dataset: {
            action: "stop_session",
            id: session.id,
            key: `s|${session.id}|stop`,
            nav: "",
          },
        },
        icon("stop"),
      ),
    ),
  );
}

export function sessionRows(sessions) {
  return (sessions || []).map(sessionRow);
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

const HISTORY_ACTIONS = {
  open: { label: "Open", icon: "terminal" },
  request: { label: "Request", icon: "terminal" },
  tunnel: { label: "Tunnel", icon: "tunnels" },
  kube: { label: "Kubectl login", icon: "terminal" },
};

const HISTORY_STATUSES = {
  completed: "Completed",
  stopped: "Stopped",
  error: "Error",
};

function historyTime(ts) {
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

function historyDate(ts) {
  const date = new Date(ts * 1000);
  return Number.isNaN(date.getTime()) ? "" : date.toISOString();
}

function historyTimeBlock(label, ts) {
  return h(
    "span",
    { class: "history-time" },
    h("span", { class: "history-time-label", text: label }),
    h("time", {
      datetime: historyDate(ts),
      title: historyDate(ts),
      text: historyTime(ts),
    }),
  );
}

function historyRow(entry) {
  const action = HISTORY_ACTIONS[entry.action] ? entry.action : "open";
  const status = HISTORY_STATUSES[entry.status] ? entry.status : "completed";
  const server = serverLabel(entry.server || "");
  return h(
    "div",
    { class: `history-row ${status}` },
    h(
      "span",
      { class: "row-icon", "aria-hidden": "true" },
      icon(HISTORY_ACTIONS[action].icon),
    ),
    h(
      "div",
      { class: "history-main" },
      h("span", {
        class: "history-resource",
        title: entry.resource || "",
        text: entry.resource || "",
      }),
      h("span", {
        class: "history-server",
        title: server,
        text: server,
      }),
    ),
    h("span", {
      class: `badge history-action ${action}`,
      text: HISTORY_ACTIONS[action].label,
    }),
    h(
      "div",
      { class: "history-times" },
      historyTimeBlock("Start", entry.startedAt),
      historyTimeBlock("End", entry.endedAt),
    ),
    h("span", {
      class: `badge history-status ${status}`,
      text: HISTORY_STATUSES[status],
    }),
  );
}

export function historyRows(entries) {
  return (entries || []).map(historyRow);
}

import { icon } from "./icons.js";
import { h, serverLabel } from "./lib.js";
import {
  actionButtons,
  requestsButton,
  serverAvatar,
  serverStateNodes,
  tunnelParts,
} from "./view.js";

function matches(value, query) {
  return Boolean(value) && value.toLowerCase().includes(query.toLowerCase());
}

function resourceRow(server, resource, disabled, tunnels) {
  const tunnel = (tunnels || []).find(
    (entry) =>
      entry.server === server.server && entry.resource === resource.name,
  );
  return h(
    "div",
    { class: "resource" },
    h("span", {
      class: "resource-type",
      title: resource.type || "",
      text: resource.type || "",
    }),
    h("span", {
      class: "resource-name",
      title: resource.name,
      text: resource.name,
    }),
    resource.access ? h("span", { class: "badge", text: resource.access }) : null,
    h(
      "span",
      { class: "resource-actions" },
      ...actionButtons(resource, server.server, disabled, tunnels),
    ),
    resource.connected
      ? h(
          "span",
          { class: "resource-note" },
          h("span", { class: "dot ok", "aria-hidden": "true" }),
          `Tunnel is running · ${tunnel?.addr || "starting…"}`,
        )
      : null,
  );
}

function serverItem(server, expanded, tunnels) {
  const host = serverLabel(server.server);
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
      serverAvatar(server),
      h(
        "span",
        { class: "server-main" },
        h(
          "span",
          { class: "server-line" },
          h("span", { class: "server-host", title: host, text: host }),
          server.login
            ? h("span", {
                class: "server-login",
                title: server.login,
                text: server.login,
              })
            : null,
        ),
        h("span", { class: "server-meta-line" }, ...serverStateNodes(server)),
      ),
      h("span", { class: "chevron" }, icon("chevron")),
    ),
  );
  if (!expanded) return item;

  const body = h("div", { class: "server-body" });
  const disabled = server.state !== "ok";
  for (const resource of server.resources || []) {
    body.append(resourceRow(server, resource, disabled, tunnels));
  }
  if (!(server.resources || []).length) {
    body.append(h("p", { class: "muted resource-empty", text: "No resources" }));
  }
  const requests = requestsButton(server, "pending");
  if (requests) body.append(requests);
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

export function filterTunnels(tunnels, query) {
  if (!query) return tunnels;
  return (tunnels || []).filter(
    (tunnel) =>
      matches(tunnel.resource, query) || matches(tunnel.server, query),
  );
}

function skeletonRows() {
  return [0, 1, 2].map(() =>
    h(
      "li",
      { class: "skeleton-row" },
      h("span", { class: "skeleton skeleton-avatar" }),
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
  const tunnels = state.tunnels || [];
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
          tunnels,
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
        ? "Add a server in the werbot window."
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
      ...tunnelParts(tunnel, "starting…"),
    ),
  );
}

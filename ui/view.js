import { icon } from "./icons.js";
import {
  countLabel,
  h,
  serverInitial,
  serverLabel,
  serverMeta,
  serverMetaClass,
  serverTone,
} from "./lib.js";

const ACTION_LABELS = {
  terminal: "Open",
  connect: "Tunnel",
  request: "Request",
  open_web: "Open",
  kube_login: "kubectl login",
};

const ACTION_TYPES = {
  terminal: "open_terminal",
  connect: "connect",
  request: "request_access",
  open_web: "open_web",
  kube_login: "kube_login",
};

export function actionButtons(resource, server, disabled, tunnels) {
  return (resource.actions || [])
    .filter((action) => ACTION_LABELS[action] !== undefined)
    .map((action) => {
      const connected = action === "connect" && resource.connected;
      const tunnel = connected
        ? (tunnels || []).find(
            (entry) =>
              entry.server === server && entry.resource === resource.name,
          )
        : null;
      const stop = connected && Boolean(tunnel);
      return h(
        "button",
        {
          type: "button",
          class: stop ? "btn btn-disconnect" : "btn",
          disabled: stop ? undefined : disabled || connected || undefined,
          dataset: {
            action: stop ? "stop_tunnel" : ACTION_TYPES[action],
            id: stop ? tunnel.id : undefined,
            server,
            resource: resource.name,
            key: `r|${server}|${resource.name}|${ACTION_TYPES[action]}`,
            nav: "",
          },
        },
        stop ? "Disconnect" : ACTION_LABELS[action],
      );
    });
}

export function serverAvatar(server) {
  return h("span", {
    class: `server-avatar ${serverTone(server.server)}`,
    "aria-hidden": "true",
    text: serverInitial(server.server),
  });
}

export function serverStateNodes(server, metaOptions) {
  return [
    h("span", {
      class: `dot ${server.state || ""}`.trim(),
      "aria-hidden": "true",
    }),
    h("span", {
      class: serverMetaClass(server),
      text: serverMeta(server, metaOptions),
    }),
  ];
}

export function requestsButton(server, className) {
  const pending = (server.toApprove || []).length;
  if (!pending) return null;
  return h(
    "button",
    {
      type: "button",
      class: className,
      dataset: {
        action: "open_requests",
        server: server.server,
        key: `p|${server.server}`,
        nav: "",
      },
    },
    `${countLabel(pending, "request", "requests")} to approve`,
  );
}

export function tunnelParts(tunnel, pendingAddr) {
  const server = serverLabel(tunnel.server);
  const addr = tunnel.addr || pendingAddr;
  const command = tunnel.command || "";
  const copyLabel = command ? "Copy command" : "Copy address";
  return [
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
    command
      ? h("span", {
          class: "tunnel-command",
          title: command,
          text: command,
        })
      : h("span", { class: "tunnel-addr", title: addr, text: addr }),
    h(
      "div",
      { class: "tunnel-actions" },
      h(
        "button",
        {
          type: "button",
          class: "icon-btn",
          "aria-label": `${copyLabel} for ${tunnel.resource}`,
          title: copyLabel,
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
  ];
}

export function renderBanner(banner, error) {
  const nodes = error
    ? [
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
      ]
    : [];
  banner.hidden = nodes.length === 0;
  banner.replaceChildren(...nodes);
}

export function renderRefresh(button, refreshing) {
  button.disabled = Boolean(refreshing);
  button.classList.toggle("spinning", Boolean(refreshing));
  button.setAttribute("aria-busy", refreshing ? "true" : "false");
}

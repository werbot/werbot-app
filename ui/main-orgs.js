import { h, serverLabel } from "./lib.js";

const orgsBackdrop = document.getElementById("orgs-backdrop");
const orgsServer = document.getElementById("orgs-server");
const orgsWait = document.getElementById("orgs-wait");
const orgsError = document.getElementById("orgs-error");
const orgsNote = document.getElementById("orgs-note");
const orgsList = document.getElementById("orgs-list");
const orgsClose = document.getElementById("orgs-close");

let orgsOpen = false;
let orgsReturnFocus = null;

export function orgsIsOpen() {
  return orgsOpen;
}

function orgRow(server, org, restricted) {
  return h(
    "div",
    { class: "org-row" },
    h(
      "div",
      { class: "org-main" },
      h("span", { class: "org-name", text: org.name }),
      org.role ? h("span", { class: "org-meta", text: org.role }) : null,
    ),
    org.current ? h("span", { class: "org-current", text: "Current" }) : null,
    h(
      "button",
      {
        type: "button",
        class: "btn",
        dataset: {
          action: "switch_org",
          server,
          org: org.id,
          key: `org|${org.id}`,
        },
        disabled: restricted || org.current,
      },
      "Switch",
    ),
  );
}

export function renderOrgs(next) {
  const view = next || null;

  if (!view) {
    if (orgsOpen) {
      orgsOpen = false;
      orgsBackdrop.hidden = true;
      if (orgsReturnFocus && orgsReturnFocus.isConnected) {
        orgsReturnFocus.focus({ preventScroll: true });
      }
      orgsReturnFocus = null;
    }
    return;
  }

  const opening = !orgsOpen;
  if (opening) {
    orgsOpen = true;
    orgsReturnFocus = document.activeElement;
    orgsBackdrop.hidden = false;
  }

  const server = view.server || "";
  const organizations = view.organizations || [];
  orgsServer.textContent = serverLabel(server);
  orgsWait.hidden = !view.loading;
  orgsError.hidden = !view.error;
  orgsError.textContent = view.error || "";
  orgsNote.hidden = !view.restricted;
  orgsList.replaceChildren(
    ...organizations.map((org) => orgRow(server, org, view.restricted)),
  );

  if (opening) {
    const target =
      orgsList.querySelector("button[data-action='switch_org']:not([disabled])") ||
      orgsClose;
    target.focus({ preventScroll: true });
  }
}

import { post } from "./lib.js";

const loginBackdrop = document.getElementById("login-backdrop");
const loginTitle = document.getElementById("login-title");
const loginDescription = document.getElementById("login-description");
const loginInput = document.getElementById("login-server");
const loginField = loginInput.closest(".modal-field");
const loginOrg = document.getElementById("login-org");
const loginOrgField = document.getElementById("login-org-field");
const loginError = document.getElementById("login-error");
const loginWait = document.getElementById("login-wait");
const loginWaitText = document.getElementById("login-wait-text");
const loginOpenUrl = document.getElementById("login-open-url");
const loginContinue = document.getElementById("login-continue");
const loginCancel = document.getElementById("login-cancel");

const ADD_DESCRIPTION =
  "Sign in to werbot Cloud or your self-hosted server. The browser opens for authorization; werbot never sees your password.";

let auth = null;
let authOpen = false;
let authPhase = null;
let authReturnFocus = null;

export function authIsOpen() {
  return authOpen;
}

export function submitLogin() {
  if (auth?.mode === "switch") {
    post({
      type: "switch_organization",
      server: auth.server,
      org: auth.org,
    });
    return;
  }
  const org = loginOrg.value.trim();
  post({
    type: "login",
    server: loginInput.value,
    ...(org ? { org } : {}),
  });
}

function titleFor(mode) {
  if (mode === "relogin") return "Re-login";
  if (mode === "switch") return "Switch organization";
  return "Add server";
}

function descriptionFor(auth, mode) {
  if (mode === "relogin") {
    return `Sign in again to ${auth.server}. The browser opens for authorization; werbot never sees your password.`;
  }
  if (mode === "switch") {
    const name = auth.orgName || auth.org || "";
    return `Sign in to ${name} on ${auth.server}. The browser opens for authorization; werbot never sees your password.`;
  }
  return ADD_DESCRIPTION;
}

export function renderAuth(next) {
  auth = next;
  const visible = Boolean(auth);

  if (!visible) {
    if (authOpen) {
      authOpen = false;
      authPhase = null;
      loginBackdrop.hidden = true;
      if (
        authReturnFocus &&
        authReturnFocus.isConnected &&
        !authReturnFocus.closest("[hidden]")
      ) {
        authReturnFocus.focus({ preventScroll: true });
      }
      authReturnFocus = null;
    }
    return;
  }

  const phase = auth.phase;
  const mode = auth.mode || "add";
  const opening = !authOpen;
  if (opening) {
    authOpen = true;
    authReturnFocus = document.activeElement;
    loginInput.value = auth.server || "";
    loginOrg.value = auth.org || "";
    loginBackdrop.hidden = false;
  }

  const waiting = phase === "waiting";
  const failed = phase === "error";
  const switching = mode === "switch";
  loginTitle.textContent = titleFor(mode);
  loginDescription.textContent = descriptionFor(auth, mode);
  loginWaitText.textContent = switching
    ? "Waiting for sign-in to the organization in your browser…"
    : "Waiting for sign-in in your browser…";
  loginField.hidden = switching || waiting;
  loginOrgField.hidden = switching || waiting;
  loginInput.disabled = waiting || switching;
  loginOrg.disabled = waiting || switching;
  loginWait.hidden = !waiting;
  loginError.hidden = !failed;
  loginError.textContent = failed ? auth.error || "" : "";
  loginOpenUrl.hidden = !(waiting && auth.url);
  loginContinue.hidden = waiting;
  loginContinue.textContent = failed ? "Try again" : "Continue";

  if (opening || phase !== authPhase) {
    const target = waiting
      ? auth.url
        ? loginOpenUrl
        : loginCancel
      : switching
        ? loginContinue
        : loginInput;
    target.focus({ preventScroll: true });
  }
  authPhase = phase;
}

function onEnter(event) {
  if (event.key !== "Enter" || auth?.phase === "waiting") return;
  event.preventDefault();
  submitLogin();
}

loginInput.addEventListener("keydown", onEnter);
loginOrg.addEventListener("keydown", onEnter);

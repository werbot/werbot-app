import { post } from "./lib.js";

const loginBackdrop = document.getElementById("login-backdrop");
const loginInput = document.getElementById("login-server");
const loginField = loginInput.closest(".modal-field");
const loginError = document.getElementById("login-error");
const loginWait = document.getElementById("login-wait");
const loginOpenUrl = document.getElementById("login-open-url");
const loginContinue = document.getElementById("login-continue");
const loginCancel = document.getElementById("login-cancel");

let auth = null;
let authOpen = false;
let authPhase = null;
let authReturnFocus = null;

export function authIsOpen() {
  return authOpen;
}

export function submitLogin() {
  post({ type: "login", server: loginInput.value });
}

export function renderAuth(next) {
  auth = next;
  const visible = Boolean(auth);

  if (!visible) {
    if (authOpen) {
      authOpen = false;
      authPhase = null;
      loginBackdrop.hidden = true;
      if (authReturnFocus && authReturnFocus.isConnected) {
        authReturnFocus.focus({ preventScroll: true });
      }
      authReturnFocus = null;
    }
    return;
  }

  const phase = auth.phase;
  const opening = !authOpen;
  if (opening) {
    authOpen = true;
    authReturnFocus = document.activeElement;
    loginInput.value = auth.server || "";
    loginBackdrop.hidden = false;
  }

  const waiting = phase === "waiting";
  const failed = phase === "error";
  loginField.hidden = waiting;
  loginInput.disabled = waiting;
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
      : loginInput;
    target.focus({ preventScroll: true });
  }
  authPhase = phase;
}

loginInput.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || auth?.phase === "waiting") return;
  event.preventDefault();
  submitLogin();
});

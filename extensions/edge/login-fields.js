// Shared by Edge's isolated content world and the selected Windows WebView.
// This file is also embedded as a function expression. No state or secrets
// are put on the page, and no button, link or form is ever activated here.
function cockpitLoginFields() {
  "use strict";
  const key = value => value.trim().replace(/[A-Z]/g, c => c.toLowerCase());
  const same = (a, b) => typeof a === "string" && typeof b === "string" && key(a) === key(b);
  const visible = (field, displayOnly = false) => {
    if (!field.isConnected || field.closest('[inert],[hidden],[aria-hidden="true"]')) return false;
    const rect = field.getBoundingClientRect();
    if (rect.width < 3 || rect.height < 3 || rect.bottom <= 0 || rect.right <= 0 ||
        rect.top >= innerHeight || rect.left >= innerWidth) return false;
    if (field.checkVisibility && !field.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    const style = getComputedStyle(field);
    if (style.visibility !== "visible" || style.opacity === "0") return false;
    const x = (Math.max(0, rect.left) + Math.min(innerWidth, rect.right)) / 2;
    const y = (Math.max(0, rect.top) + Math.min(innerHeight, rect.bottom)) / 2;
    const hit = document.elementFromPoint(x, y);
    if (style.pointerEvents !== "none") return hit === field;
    // A password page can display the account in a non-clickable control
    // next to Edit. Its value is absent from body.innerText. Only use it
    // as identity evidence, never as a destination for a write.
    return displayOnly && (field.readOnly || field.disabled) && !!hit &&
      hit === field.parentElement && !["BODY", "HTML"].includes(hit.tagName);
  };
  const isAddress = input => input.type === "email" || /^(username|email)$/i.test(input.autocomplete) ||
    /^(email|username|email-address|identifier)$/i.test(input.name);
  const writable = field => !field.matches(":disabled, [readonly], [aria-disabled=true]") &&
    (!field.form || (!field.form.hasAttribute("action") || new URL(field.form.action).origin === location.origin));

  function target(written = 0) {
    const current = new URL(location.href);
    if (window.top !== window || current.origin !== "https://auth.openai.com" ||
        current.protocol !== "https:" || current.username || current.password || document.visibilityState !== "visible" ||
        !document.hasFocus() || !document.body) return null;
    const path = location.pathname.toLowerCase();
    const login = /^\/(?:log-in|login|u\/login)(?:\/(?:identifier|password))?\/?$/.test(path);
    // The shared login/signup screen is an email entry point only.
    const emailEntry = login || /^\/log-in-or-create-account\/?$/.test(path);
    // A per-challenge ID is only routing information. The form must also
    // positively identify an authenticator challenge below.
    const challengeById = /^\/mfa-challenge\/[a-f0-9]{32}\/?$/.test(path);
    const mfa = challengeById || /^\/(?:mfa-challenge|mfa|u\/mfa|log-in\/mfa)(?:\/(?:totp|authenticator|otp|challenge))?\/?$/.test(path);
    if (!emailEntry && !mfa) return null;
    const all = Array.from(document.querySelectorAll("input"));
    const inputs = all.filter(i => visible(i));
    if (inputs.some(i => i.autocomplete === "new-password")) return null;
    const addresses = all.filter(i => ["email", "text"].includes(i.type) &&
      (isAddress(i) || ((i.readOnly || i.disabled) && /^[^\s@]+@[^\s@]+$/.test(i.value))) &&
      visible(i, true));
    const passwords = inputs.filter(i => i.type === "password");
    const text = document.body.innerText;
    const emails = [...(text.match(/[^\s@<>()\[\],;:"，。；：]+@[a-z0-9.-]+\.[a-z]{2,}/gi) || []),
      ...addresses.map(i => i.value.trim()).filter(Boolean)];
    const email = emails[0] || null;
    if (emails.some(item => !same(item, email))) return null;
    if (login && passwords.length === 1) {
      const input = passwords[0];
      if (input.value || !writable(input) || addresses.some(i => !i.value && writable(i)) ||
          /(?:confirm|create|new|reset|repeat)/i.test(input.name + " " + input.id)) return null;
      return { step: "password", email, fields: [input] };
    }
    if (emailEntry && !passwords.length && addresses.length === 1 && inputs.includes(addresses[0]) && writable(addresses[0])) {
      return { step: "email", email, fields: addresses };
    }
    if (!mfa || passwords.length) return null;
    const fields = inputs.filter(i => ["text", "tel", "number"].includes(i.type) &&
      (i.autocomplete === "one-time-code" || /^(code|otp|totp|mfa[_-]?code|otp[_-]?code|verification[_-]?code)$/i.test(i.name) ||
        (i.maxLength === 1 && i.inputMode === "numeric")));
    if (!fields.length || fields.some((i, index) => (index >= written && i.value) || !writable(i))) return null;
    if (fields.length !== 1 && (fields.length !== 6 || fields.some(i => i.maxLength !== 1 || i.form !== fields[0].form))) return null;
    if (fields.length === 1 && fields[0].maxLength > 0 && fields[0].maxLength < 6) return null;
    // An emailed, SMS or recovery code can also have autocomplete=one-time-code.
    const prompt = [text, ...fields.map(i => i.getAttribute("aria-label") || "")].join(" ");
    if (/recovery code|backup code|sent (?:a |the )?code|code (?:was )?sent|check your (?:email|phone)|text message|\bsms\b|e-?mail (?:verification )?code|短信|备用码|备份码|恢复码|收件箱|发送至|已发送|邮箱验证码|邮件验证码|手机验证码/i.test(prompt)) return null;
    const authenticator = /authenticator|authentication app|totp|身份验证器|验证器应用|身分驗證|驗證器|認証アプリ|인증 앱|应用中.*验证码/i.test(prompt);
    if (challengeById && !authenticator) return null;
    if (!authenticator &&
        !/\/(?:totp|authenticator)\/?$/.test(path) && fields[0].name !== "totp") return null;
    return { step: "totp", email, fields };
  }

  function inspect() {
    const found = target();
    return found && { step: found.step, email: found.email };
  }
  function fill(step, value, expectedEmail, requireEmail = false) {
    const started = Date.now();
    const found = target();
    if (!found || found.step !== step || typeof value !== "string" || !value ||
        typeof expectedEmail !== "string" || !expectedEmail || /[\r\n\0]/.test(value) ||
        (requireEmail && !found.email) || (found.email && !same(found.email, expectedEmail))) return false;
    if (step === "email") {
      if (!same(value, expectedEmail)) return false;
      if (found.fields[0].value) return same(found.fields[0].value, value);
    }
    if (step === "totp" && (!/^\d{6}$/.test(value) || started % 30000 >= 27000)) return false;
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
    if (!setter) return false;
    const url = location.href;
    for (const [index, input] of found.fields.entries()) {
      // Input handlers can replace the form, change the account, or switch
      // to another challenge between digits. Never continue on a stale snapshot.
      if (index > 0) {
        const current = target(index);
        if (location.href !== url || current?.step !== step ||
            (found.email && !current.email) || (current.email && !same(current.email, expectedEmail)) ||
            current.fields.length !== found.fields.length ||
            current.fields.some((field, n) => field !== found.fields[n] || (n < index && field.value !== value[n]))) {
          return false;
        }
      }
      if (!visible(input) || !writable(input) || input.value) return false;
      const part = found.fields.length === 1 ? value : value[index];
      if (input.maxLength > 0 && input.maxLength < part.length) return false;
      if (step === "totp") {
        const now = Date.now();
        if (Math.floor(now / 30000) !== Math.floor(started / 30000) || now % 30000 >= 27000) return false;
      }
      setter.call(input, part);
      input.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
      if (input.value !== part) return false;
    }
    return true;
  }
  // Keep DOM references in the isolated world. Only inspect() is serialized by WebView2.
  return { inspect, fill, isAddress, snapshot: () => target() };
}

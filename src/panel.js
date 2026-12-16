/* ScreenGlass tray panel + settings. */
(function () {
  const { invoke, listen, isTauri, pickFolder } = window.SG;

  // Each language is written in its own language (autonym), never translated.
  const LANGUAGES = [
    ["en", "English"],
    ["ru", "Русский"],
    ["uk", "Українська"],
    ["de", "Deutsch"],
    ["fr", "Français"],
    ["es", "Español"],
    ["it", "Italiano"],
    ["pt", "Português"],
    ["pl", "Polski"],
    ["tr", "Türkçe"],
    ["zh-CN", "中文"],
    ["ja", "日本語"],
    ["ko", "한국어"],
  ];

  // Translation backends. Google and MyMemory are keyless; DeepL and Yandex
  // need a free API key, which is stored locally and sent only to that service.
  const PROVIDERS = [
    ["google", "Google Translate", "Free, no API key. A second Google endpoint is used if the first is rate-limited."],
    ["mymemory", "MyMemory", "Free, no API key. Anonymous use allows about 5,000 characters a day."],
    ["deepl", "DeepL", "Free tier: create a DeepL API key (it ends with :fx) and paste it below."],
    ["yandex", "Yandex Translate", "Free tier: create a Yandex Translate API key and paste it below."],
  ];

  const $ = (id) => document.getElementById(id);
  const state = { settings: null, app: null, env: null, candidate: null, recording: false };
  // Filled from the backend: language packs that are actually installed on this
  // machine. Empty in a plain browser (design preview).
  let ocrLanguages = [];

  // ------------------------------------------------------------------ views
  function setView(name) {
    document.querySelectorAll(".view").forEach((view) => {
      view.classList.toggle("hidden", view.id !== "view-" + name);
    });
    if (name === "settings") refreshEnvironment();
    if (name === "language") renderLanguages();
    if (name === "service") renderProviders();
    if (name === "tray") loadSettings();
  }

  document.querySelectorAll("[data-view]").forEach((el) => {
    el.addEventListener("click", () => setView(el.dataset.view));
  });

  const hidePanelButton = $("btn-hide-panel");
  if (hidePanelButton) {
    hidePanelButton.addEventListener("click", async () => {
      if (!isTauri) return;
      try {
        await invoke("hide_panel");
      } catch (_) {
        /* the panel is already hidden */
      }
    });
  }

  function toast(message, kind) {
    const existing = document.querySelector(".toast");
    if (existing) existing.remove();
    const el = document.createElement("div");
    el.className = "toast" + (kind ? " " + kind : "");
    el.textContent = message;
    $("panel").appendChild(el);
    setTimeout(() => el.remove(), kind === "err" ? 7000 : 4200);
  }

  function setStatus(text, kind) {
    // The header badge became a "hide panel" button; system state is reported
    // in the subtitle so warnings stay visible.
    const subtitle = $("tray-subtitle");
    if (!subtitle) return;
    if (kind === "error" || kind === "warn") {
      subtitle.textContent = text;
      subtitle.classList.toggle("warn", kind === "warn");
      subtitle.classList.toggle("error", kind === "error");
    } else if (subtitle.classList.contains("warn") || subtitle.classList.contains("error")) {
      subtitle.textContent = "Screen capture is ready";
      subtitle.classList.remove("warn", "error");
    }
  }

  function showError(message) {
    $("error-text").textContent = message;
    $("error-banner").classList.remove("hidden");
    setStatus("Error", "error");
    setTimeout(() => $("error-banner").classList.add("hidden"), 9000);
  }

  // --------------------------------------------------------------- settings
  async function loadSettings() {
    try {
      const [settings, app] = await Promise.all([invoke("get_settings"), invoke("app_info")]);
      state.settings = settings;
      state.app = app;
      applySettings(settings, app);
      // Installed OCR packs arrive separately; the settings form is already
      // usable with the fallback list until they land.
      loadOcrLanguages(settings.ocr_language);
    } catch (err) {
      showError("Could not load settings: " + err);
    }
  }

  function applySettings(settings, app) {
    state.settings = settings;
    const hotkey = prettyHotkey(settings.hotkey);
    $("hotkey-hint").textContent = hotkey;
    $("settings-hotkey").textContent = hotkey;
    $("language-hint").textContent = languageLabel(settings.translate_target);
    if ($("provider-hint")) $("provider-hint").textContent = providerLabel(settings.translate_provider);
    setSwitch($("autostart-switch"), settings.autostart);
    setSwitch($("switch-autostart"), settings.autostart);
    setSwitch($("switch-beautify"), settings.beautify);
    setSwitch($("switch-copy"), settings.copy_after_save);
    setSwitch($("switch-ocr-web"), settings.ocr_web_fallback);
    if ($("input-ocr-key")) $("input-ocr-key").value = settings.ocr_api_key || "";
    $("select-format").value = settings.image_format;
    const formatSelect = $("select-format");
    if (formatSelect) {
      formatSelect.disabled = Boolean(settings.beautify);
      formatSelect.title = settings.beautify
        ? "Beautify always saves PNG so the rounded corners stay transparent"
        : "";
    }
    if ($("select-font")) $("select-font").value = settings.translate_font || "pixel";
    setOcrSelectValue(settings.ocr_language);
    buildTargetSelect(settings.translate_target);
    if (app) {
      $("footer-version").textContent = `${app.name} ${app.version}`;
      $("footer-platform").textContent = `${app.platform} · ${app.arch}`;
      $("about-version").textContent = `${app.version} (Tauri ${app.tauri_version})`;
      setStatus("Running");
    }
    loadSaveDir();
  }

  // ---------------------------------------------------------------- OCR langs
  // Windows and macOS report the language packs that are installed; Tesseract on
  // Linux reports its traineddata files. Only those can actually recognise text.
  function ocrLanguageMatch(code) {
    const wanted = String(code || "").trim();
    if (!wanted) return null;
    const lower = wanted.toLowerCase();
    const exact = ocrLanguages.find((lang) => String(lang.code).toLowerCase() === lower);
    if (exact) return exact.code;
    const base = lower.split(/[-_]/)[0];
    const byBase = ocrLanguages.find(
      (lang) => String(lang.code).toLowerCase().split(/[-_]/)[0] === base
    );
    return byBase ? byBase.code : null;
  }

  function setOcrSelectValue(code) {
    const select = $("select-ocr");
    if (!select) return;
    if (!code || code === "auto") {
      select.value = "auto";
      return;
    }
    const resolved = ocrLanguageMatch(code);
    if (resolved) {
      select.value = resolved;
      return;
    }
    // A language saved earlier is not installed any more: keep it visible
    // instead of silently switching the user to Auto.
    const existing = Array.from(select.options).find((option) => option.value === code);
    if (!existing) {
      const option = document.createElement("option");
      option.value = code;
      option.textContent = code;
      select.appendChild(option);
    }
    select.value = code;
  }

  async function loadOcrLanguages(selected) {
    let list = [];
    try {
      list = (await invoke("ocr_languages")) || [];
    } catch (_) {
      list = [];
    }
    const note = $("ocr-note");
    if (!Array.isArray(list) || list.length === 0) {
      if (note) {
        note.textContent = isTauri
          ? "No system OCR language pack was found. The bundled offline engine still reads text, including Chinese, Japanese and Korean."
          : "Installed OCR language packs are listed in the desktop app.";
      }
      return;
    }
    ocrLanguages = list;
    const select = $("select-ocr");
    select.innerHTML = "";
    const entries = [
      ["auto", list.length > 1 ? "Auto (all installed)" : "Auto (system)"],
      ...list.map((item) => [item.code, item.label]),
    ];
    entries.forEach(([code, label]) => {
      const option = document.createElement("option");
      option.value = code;
      option.textContent = label;
      select.appendChild(option);
    });
    setOcrSelectValue(selected);
    if (note) {
      note.textContent = `${list.length} OCR language pack${list.length === 1 ? "" : "s"} installed. Auto recognises all of them, including mixed-language screenshots.`;
    }
  }

  const KEY_NAMES = {
    delete: "Delete",
    del: "Delete",
    insert: "Insert",
    ins: "Insert",
    home: "Home",
    end: "End",
    pageup: "Page Up",
    pagedown: "Page Down",
    printscreen: "Print Screen",
    prtsc: "Print Screen",
    scrolllock: "Scroll Lock",
    pause: "Pause",
    pausebreak: "Pause",
    arrowup: "Up",
    arrowdown: "Down",
    arrowleft: "Left",
    arrowright: "Right",
    space: "Space",
    enter: "Enter",
    tab: "Tab",
    esc: "Esc",
    escape: "Esc",
    backspace: "Backspace",
    capslock: "CapsLock",
    numlock: "NumLock",
    num0: "Num0",
    num1: "Num1",
    num2: "Num2",
    num3: "Num3",
    num4: "Num4",
    num5: "Num5",
    num6: "Num6",
    num7: "Num7",
    num8: "Num8",
    num9: "Num9",
    numadd: "NumAdd",
    numsubtract: "NumSubtract",
    nummultiply: "NumMultiply",
    numdivide: "NumDivide",
    numdecimal: "NumDecimal",
    numenter: "NumEnter",
    numequal: "NumEqual",
    mediaplay: "MediaPlay",
    mediapause: "MediaPause",
    mediaplaypause: "MediaPlayPause",
    mediastop: "MediaStop",
    medianext: "MediaNext",
    mediaprev: "MediaPrev",
    volumeup: "VolumeUp",
    volumedown: "VolumeDown",
    volumemute: "VolumeMute",
  };

  function prettyHotkey(hotkey) {
    return hotkey
      .split("+")
      .map((part) => part.trim())
      .filter(Boolean)
      .map((part) => {
        const key = part.toLowerCase();
        if (key.length === 1) return part.toUpperCase();
        if (/^f\d{1,2}$/.test(key)) return key.toUpperCase();
        const mods = { alt: "Alt", ctrl: "Ctrl", control: "Ctrl", shift: "Shift", super: "Super", meta: "Meta", cmd: "Cmd" };
        return mods[key] || KEY_NAMES[key] || part.charAt(0).toUpperCase() + part.slice(1);
      })
      .join(" + ");
  }

  function languageLabel(code) {
    const found = LANGUAGES.find(([c]) => c.toLowerCase() === String(code).toLowerCase());
    return found ? found[1] : code;
  }

  function setSwitch(el, on) {
    if (!el) return;
    el.setAttribute("aria-checked", on ? "true" : "false");
  }

  async function loadSaveDir() {
    try {
      const dir = await invoke("save_directory");
      $("save-dir").textContent = dir || "Pictures/ScreenGlass";
    } catch {
      $("save-dir").textContent = "Pictures/ScreenGlass";
    }
  }

  // Native folder picker: the chosen directory is stored in settings and used
  // for every later screenshot. "Default" clears it back to Pictures/ScreenGlass.
  async function chooseSaveFolder() {
    if (!isTauri || typeof pickFolder !== "function") {
      toast("Folder selection is only available in the desktop app", "info");
      return;
    }
    try {
      const dir = await pickFolder("Choose where ScreenGlass saves screenshots");
      if (!dir) return;
      const ok = await patchSettings({ save_dir: dir });
      if (ok) toast("Screenshots folder updated", "ok");
    } catch (err) {
      toast(String(err), "err");
    }
  }

  async function patchSettings(patch) {
    const next = { ...state.settings, ...patch };
    try {
      const saved = await invoke("update_settings", { settings: next });
      state.settings = saved;
      applySettings(saved, state.app);
      return true;
    } catch (err) {
      toast(String(err), "err");
      applySettings(state.settings, state.app);
      return false;
    }
  }

  function bindSwitch(el, onChange) {
    if (!el) return;
    el.addEventListener("click", (event) => {
      event.stopPropagation();
      const next = el.getAttribute("aria-checked") !== "true";
      setSwitch(el, next);
      onChange(next);
    });
  }

  // ------------------------------------------------------------------ tray
  $("action-capture").addEventListener("click", async () => {
    try {
      await invoke("hide_panel");
      await invoke("start_capture");
    } catch (err) {
      showError(String(err));
    }
  });

  $("action-quit").addEventListener("click", () => invoke("quit_app"));
  $("btn-quit-settings").addEventListener("click", () => invoke("quit_app"));

  $("action-autostart").addEventListener("click", async () => {
    if (!state.settings) return;
    const next = !state.settings.autostart;
    try {
      const saved = await invoke("set_autostart", { enabled: next });
      state.settings = saved;
      applySettings(saved, state.app);
      toast(next ? "Autostart enabled" : "Autostart disabled", "ok");
    } catch (err) {
      showError(String(err));
    }
  });

  bindSwitch($("switch-autostart"), async (next) => {
    try {
      const saved = await invoke("set_autostart", { enabled: next });
      state.settings = saved;
      applySettings(saved, state.app);
      toast(next ? "Autostart enabled" : "Autostart disabled", "ok");
    } catch (err) {
      setSwitch($("switch-autostart"), !next);
      toast(String(err), "err");
    }
  });

  bindSwitch($("switch-beautify"), (next) => patchSettings({ beautify: next }));
  bindSwitch($("switch-copy"), (next) => patchSettings({ copy_after_save: next }));
  bindSwitch($("switch-ocr-web"), (next) => patchSettings({ ocr_web_fallback: next }));

  if ($("input-ocr-key")) {
    $("input-ocr-key").addEventListener("change", (e) => {
      patchSettings({ ocr_api_key: e.target.value.trim() });
    });
  }

  $("select-format").addEventListener("change", (e) => {
    patchSettings({ image_format: e.target.value });
  });
  $("select-ocr").addEventListener("change", (e) => {
    patchSettings({ ocr_language: e.target.value });
  });
  if ($("select-font")) {
    $("select-font").addEventListener("change", (e) => {
      patchSettings({ translate_font: e.target.value });
    });
  }
  if ($("btn-folder")) {
    $("btn-folder").addEventListener("click", chooseSaveFolder);
  }
  if ($("btn-folder-default")) {
    $("btn-folder-default").addEventListener("click", async () => {
      const ok = await patchSettings({ save_dir: null });
      if (ok) toast("Screenshots go to the default folder", "ok");
    });
  }

  function buildTargetSelect(selected) {
    const select = $("select-target");
    select.innerHTML = "";
    LANGUAGES.forEach(([code, label]) => {
      const option = document.createElement("option");
      option.value = code;
      option.textContent = label;
      if (code.toLowerCase() === String(selected).toLowerCase()) option.selected = true;
      select.appendChild(option);
    });
  }

  $("select-target").addEventListener("change", async (e) => {
    try {
      const saved = await invoke("set_translation_language", { language: e.target.value });
      state.settings = saved;
      applySettings(saved, state.app);
      toast("Translation language: " + languageLabel(e.target.value), "ok");
    } catch (err) {
      toast(String(err), "err");
    }
  });

  // -------------------------------------------------------------- hotkey UI
  function keyNameFromEvent(event) {
    const code = event.code || "";
    if (code.startsWith("Key")) return code.slice(3).toUpperCase();
    if (code.startsWith("Digit")) return code.slice(5);
    if (/^F\d{1,2}$/.test(code)) return code;
    if (/^Numpad\d$/.test(code)) return "Num" + code.slice(6);
    const named = {
      Space: "Space",
      Enter: "Enter",
      Tab: "Tab",
      Backquote: "Backquote",
      Minus: "Minus",
      Equal: "Equal",
      BracketLeft: "BracketLeft",
      BracketRight: "BracketRight",
      Backslash: "Backslash",
      Semicolon: "Semicolon",
      Quote: "Quote",
      Comma: "Comma",
      Period: "Period",
      Slash: "Slash",
      ArrowUp: "ArrowUp",
      ArrowDown: "ArrowDown",
      ArrowLeft: "ArrowLeft",
      ArrowRight: "ArrowRight",
      Home: "Home",
      End: "End",
      PageUp: "PageUp",
      PageDown: "PageDown",
      Insert: "Insert",
      Delete: "Delete",
      PrintScreen: "PrintScreen",
      ScrollLock: "ScrollLock",
      Pause: "Pause",
      Backspace: "Backspace",
      CapsLock: "CapsLock",
      NumLock: "NumLock",
      NumpadAdd: "NumAdd",
      NumpadSubtract: "NumSubtract",
      NumpadMultiply: "NumMultiply",
      NumpadDivide: "NumDivide",
      NumpadDecimal: "NumDecimal",
      NumpadEnter: "NumEnter",
      NumpadEqual: "NumEqual",
      MediaPlayPause: "MediaPlayPause",
      MediaStop: "MediaStop",
      MediaTrackNext: "MediaNext",
      MediaTrackPrevious: "MediaPrev",
      AudioVolumeUp: "VolumeUp",
      AudioVolumeDown: "VolumeDown",
      AudioVolumeMute: "VolumeMute",
    };
    if (named[code]) return named[code];
    if (event.key && event.key.length === 1) return event.key.toUpperCase();
    return null;
  }

  // Bare keys are only accepted when they do not produce text.
  const SINGLE_KEYS = new Set([
    "Delete",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "PrintScreen",
    "ScrollLock",
    "Pause",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "MediaPlayPause",
    "MediaStop",
    "MediaNext",
    "MediaPrev",
    "VolumeUp",
    "VolumeDown",
    "VolumeMute",
    ...Array.from({ length: 24 }, (_, i) => "F" + (i + 1)),
  ]);

  const recorder = $("hotkey-recorder");
  const recorderLabel = $("hotkey-recorder-label");
  const hotkeyMessage = $("hotkey-message");
  const saveHotkeyBtn = $("btn-hotkey-save");

  function startRecording() {
    state.recording = true;
    state.candidate = null;
    recorder.classList.add("recording");
    recorder.classList.remove("ready", "error");
    recorderLabel.textContent = "Press a key or combination…";
    hotkeyMessage.textContent =
      "Alt/Ctrl/Shift/Super + key, or a single key such as Print Screen, Delete or F8.";
    saveHotkeyBtn.disabled = true;
    recorder.focus();
  }

  recorder.addEventListener("click", startRecording);
  recorder.addEventListener("focus", () => {
    if (!state.recording && !state.candidate) startRecording();
  });

  function commitKey(event, key) {
    const mods = [];
    if (event.ctrlKey) mods.push("Ctrl");
    if (event.altKey) mods.push("Alt");
    if (event.shiftKey) mods.push("Shift");
    if (event.metaKey) mods.push("Super");

    if (mods.length === 0 && !SINGLE_KEYS.has(key)) {
      recorder.classList.add("error");
      recorderLabel.textContent = key;
      hotkeyMessage.textContent =
        "Letters and digits need a modifier. Single keys work for F1–F24, Delete, Insert, Home, End, Page Up/Down, Print Screen, Scroll Lock, Pause, arrows and media keys — the key is then captured system-wide.";
      saveHotkeyBtn.disabled = true;
      state.candidate = null;
      return;
    }

    state.candidate = [...mods, key].join("+");
    recorder.classList.remove("error");
    recorder.classList.add("ready");
    recorderLabel.textContent = prettyHotkey(state.candidate);
    hotkeyMessage.textContent = "Press Save to apply the shortcut.";
    saveHotkeyBtn.disabled = false;
  }

  recorder.addEventListener("keydown", (event) => {
    if (!state.recording) {
      startRecording();
      return;
    }
    event.preventDefault();
    if (event.key === "Escape" && !event.altKey && !event.ctrlKey) {
      state.recording = false;
      recorder.classList.remove("recording");
      recorderLabel.textContent = state.settings ? prettyHotkey(state.settings.hotkey) : "Alt+Q";
      return;
    }

    const mods = [];
    if (event.ctrlKey) mods.push("Ctrl");
    if (event.altKey) mods.push("Alt");
    if (event.shiftKey) mods.push("Shift");
    if (event.metaKey) mods.push("Super");

    const key = keyNameFromEvent(event);
    if (!key) {
      recorderLabel.textContent = mods.length ? mods.join(" + ") + " + …" : "Press a key or combination…";
      return;
    }
    commitKey(event, key);
  });

  // Chromium on Windows suppresses keydown for Print Screen (and sometimes
  // Pause), so those keys only arrive on keyup.
  const KEYUP_ONLY = new Set(["PrintScreen", "Pause"]);
  recorder.addEventListener("keyup", (event) => {
    if (!state.recording) return;
    const key = keyNameFromEvent(event);
    if (!key || !KEYUP_ONLY.has(key)) return;
    event.preventDefault();
    commitKey(event, key);
  });

  $("btn-hotkey-preset").addEventListener("click", () => {
    if (!state.recording) startRecording();
    commitKey({ ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }, "PrintScreen");
  });

  saveHotkeyBtn.addEventListener("click", async () => {
    if (!state.candidate) return;
    try {
      const saved = await invoke("set_hotkey", { accelerator: state.candidate });
      state.settings = saved;
      state.recording = false;
      state.candidate = null;
      recorder.classList.remove("recording", "ready");
      saveHotkeyBtn.disabled = true;
      applySettings(saved, state.app);
      toast("Hotkey: " + prettyHotkey(saved.hotkey), "ok");
      setView("tray");
    } catch (err) {
      recorder.classList.add("error");
      hotkeyMessage.textContent = String(err);
    }
  });

  // --------------------------------------------------------------- language
  function renderLanguages() {
    const list = $("lang-list");
    list.innerHTML = "";
    const active = state.settings ? state.settings.translate_target : "ru";
    LANGUAGES.forEach(([code, label]) => {
      const item = document.createElement("button");
      item.className = "lang-item" + (code.toLowerCase() === String(active).toLowerCase() ? " active" : "");
      if (code === "zh-CN") item.lang = "zh-CN";
      else if (code === "ja" || code === "ko") item.lang = code;
      item.innerHTML = `
        <svg class="check" viewBox="0 0 24 24" width="16" height="16" fill="none">
          <path d="m5 12.5 4.5 4.5L19 7" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
        <span>${label}</span><span class="code">${code}</span>`;
      item.addEventListener("click", async () => {
        try {
          const saved = await invoke("set_translation_language", { language: code });
          state.settings = saved;
          applySettings(saved, state.app);
          renderLanguages();
          toast("Translate to: " + label, "ok");
        } catch (err) {
          toast(String(err), "err");
        }
      });
      list.appendChild(item);
    });
  }

  // ---------------------------------------------------------------- service
  function providerLabel(code) {
    const found = PROVIDERS.find(([c]) => c === String(code).toLowerCase());
    return found ? found[1] : "Google Translate";
  }

  function providerNeedsKey(code) {
    const name = String(code).toLowerCase();
    return name === "deepl" || name === "yandex";
  }

  function renderProviders() {
    const list = $("provider-list");
    if (!list) return;
    list.innerHTML = "";
    const active = state.settings ? String(state.settings.translate_provider || "google") : "google";
    PROVIDERS.forEach(([code, label]) => {
      const item = document.createElement("button");
      item.className = "lang-item" + (code === active.toLowerCase() ? " active" : "");
      item.innerHTML = `
        <svg class="check" viewBox="0 0 24 24" width="16" height="16" fill="none">
          <path d="m5 12.5 4.5 4.5L19 7" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
        <span>${label}</span><span class="code">${providerNeedsKey(code) ? "key" : "free"}</span>`;
      item.addEventListener("click", async () => {
        try {
          const saved = await invoke("set_translation_provider", { provider: code });
          state.settings = saved;
          applySettings(saved, state.app);
          renderProviders();
          toast("Translation service: " + label, "ok");
        } catch (err) {
          toast(String(err), "err");
        }
      });
      list.appendChild(item);
    });

    const needsKey = providerNeedsKey(active);
    $("provider-key-section").classList.toggle("hidden", !needsKey);
    if (needsKey) {
      $("provider-key-label").textContent = providerLabel(active) + " API key";
      const input = $("provider-key");
      input.value = (state.settings && state.settings.translate_api_key) || "";
      input.placeholder =
        active.toLowerCase() === "deepl"
          ? "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx:fx"
          : "Paste your API key";
    }
    const entry = PROVIDERS.find(([c]) => c === active.toLowerCase());
    $("provider-note").textContent = entry ? entry[2] : "";
  }

  const providerSaveButton = $("btn-provider-save");
  if (providerSaveButton) {
    providerSaveButton.addEventListener("click", async () => {
      const provider = state.settings ? state.settings.translate_provider || "google" : "google";
      const apiKey = $("provider-key").value.trim();
      if (!apiKey) {
        toast("Paste an API key first", "err");
        return;
      }
      try {
        const saved = await invoke("set_translation_provider", { provider, apiKey });
        state.settings = saved;
        applySettings(saved, state.app);
        renderProviders();
        toast("API key saved", "ok");
      } catch (err) {
        toast(String(err), "err");
      }
    });
  }

  // ------------------------------------------------------------ environment
  async function refreshEnvironment() {
    try {
      const env = await invoke("get_environment");
      state.env = env;
      $("env-platform").textContent = `${env.platform} ${env.arch}`;
      $("env-session").textContent = `${env.session.session_type} · ${env.session.display_server}`;
      $("env-backend").textContent = env.capture_backend;
      $("env-ocr").textContent = env.ocr_engine;
      $("env-portal").textContent = env.session.portal_available ? "available" : "not used";
      $("env-pipewire").textContent = env.session.pipewire_available ? "available" : "not used";
      $("env-permission").textContent = env.permissions.granted ? "allowed" : "denied";

      const hints = [env.session.note, env.hotkey_note].concat(env.notes || []);
      if (!env.permissions.granted && env.permissions.hint) hints.unshift(env.permissions.hint);
      $("env-note").textContent = hints.filter(Boolean).join(" • ");
      $("hotkey-note").textContent = env.hotkey_note || "";

      $("btn-permission").classList.toggle("hidden", !env.permissions.can_request);
      $("btn-permission").disabled = !env.permissions.can_request;

      if (!env.permissions.granted) setStatus("No access", "warn");
      else if (!env.hotkey_supported) setStatus("Tray mode", "warn");
      else setStatus("Running");
      if (!env.permissions.granted) showError(env.permissions.hint || "No screen access");
    } catch (err) {
      $("env-note").textContent = "Could not read system state: " + err;
    }
  }

  $("btn-refresh-env").addEventListener("click", refreshEnvironment);
  $("btn-permission").addEventListener("click", async () => {
    try {
      await invoke("request_screen_permission");
      toast("Permission request sent. Restart the app if the system asks for it.", "ok");
      setTimeout(refreshEnvironment, 800);
    } catch (err) {
      toast(String(err), "err");
    }
  });

  $("btn-github").addEventListener("click", () => invoke("open_url", { url: "https://github.com/mreclick/ScreenGlass" }));
  $("btn-releases").addEventListener("click", () =>
    invoke("open_url", { url: "https://github.com/mreclick/ScreenGlass/releases" })
  );

  // ---------------------------------------------------------------- events
  listen("panel:view", (view) => setView(view || "tray"));
  listen("settings-changed", (settings) => applySettings(settings, state.app));
  listen("capture-error", (message) => showError(String(message)));

  // Lightweight refresh whenever the panel gets focus again.
  window.addEventListener("focus", () => {
    if (!$("view-settings").classList.contains("hidden")) refreshEnvironment();
    loadSettings();
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !state.recording) {
      const settingsOpen = !$("view-settings").classList.contains("hidden");
      if (settingsOpen) setView("tray");
      else invoke("hide_panel");
    }
  });

  // ------------------------------------------------------------------- init
  // The panel window is created on demand, so the requested view (tray,
  // settings, hotkey) is read from the backend on boot instead of relying on
  // an event that could fire before this page has loaded.
  invoke("panel_view")
    .then((view) => {
      if (view) setView(view);
    })
    .catch(() => {});
  loadSettings();
  if (!isTauri) {
    setStatus("Preview");
    $("footer-platform").textContent = "Browser preview";
  }
})();

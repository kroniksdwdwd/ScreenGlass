/* Shared bridge between the ScreenGlass frontend and the Rust backend.
   In a normal browser (design preview / UI tests) a small mock backend keeps
   the interface usable without Tauri. */
(function () {
  const tauri = window.__TAURI__;
  const isTauri = Boolean(tauri && tauri.core && tauri.core.invoke);

  async function invoke(cmd, args) {
    if (!isTauri) return mockInvoke(cmd, args);
    return tauri.core.invoke(cmd, args || {});
  }

  async function listen(event, handler) {
    if (!isTauri) return () => {};
    return tauri.event.listen(event, (e) => handler(e.payload));
  }

  const mockSettings = {
    hotkey: "Alt+Q",
    translate_target: "ru",
    ocr_language: "auto",
    autostart: false,
    copy_after_save: true,
    image_format: "png",
    beautify: false,
    ui_language: "ru",
    save_dir: null,
    panel_on_left_click: true,
  };

  function mockScreenshot(w, h) {
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d");
    const g = ctx.createLinearGradient(0, 0, w, h);
    g.addColorStop(0, "#1b2438");
    g.addColorStop(0.5, "#2b3550");
    g.addColorStop(1, "#131722");
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, w, h);
    // fake desktop content for previewing the overlay
    ctx.fillStyle = "rgba(255,255,255,0.06)";
    for (let i = 0; i < 7; i++) {
      ctx.beginPath();
      ctx.roundRect(60 + i * 20, 80 + i * 52, 260, 120, 14);
      ctx.fill();
    }
    ctx.fillStyle = "rgba(255,255,255,0.10)";
    ctx.beginPath();
    ctx.roundRect(w - 420, h - 300, 340, 200, 18);
    ctx.fill();
    ctx.fillStyle = "rgba(233,235,241,0.75)";
    ctx.font = "600 26px system-ui";
    ctx.fillText("ScreenGlass mock desktop", 80, 60);
    return canvas.toDataURL("image/png");
  }

  const mockEnvironment = {
    platform: "Windows",
    arch: "x86_64",
    os_version: "Windows 11 (mock)",
    session: {
      session_type: "windows",
      display_server: "Desktop Window Manager",
      portal_available: false,
      pipewire_available: false,
      x11_available: false,
      note: "Captured through DXGI Output Duplication.",
    },
    capture_backend: "DXGI Desktop Duplication (xcap)",
    ocr_engine: "Windows.Media.Ocr",
    permissions: { granted: true, permanently_blocked: false, can_request: false, hint: "" },
    hotkey_supported: true,
    hotkey_note: "Global hotkey via RegisterHotKey.",
    tray_supported: true,
    autostart_supported: true,
    notes: [],
    probe_ms: 3,
  };

  async function mockInvoke(cmd, args) {
    switch (cmd) {
      case "app_info":
        return {
          name: "ScreenGlass",
          version: "0.1.0",
          identifier: "com.screenglass.app",
          platform: "Windows",
          arch: "x86_64",
          tauri_version: "2.13.1",
        };
      case "get_settings":
        return { ...mockSettings };
      case "update_settings":
        Object.assign(mockSettings, args.settings);
        return { ...mockSettings };
      case "set_hotkey":
        mockSettings.hotkey = args.accelerator;
        return { ...mockSettings };
      case "set_translation_language":
        mockSettings.translate_target = args.language;
        return { ...mockSettings };
      case "set_autostart":
        mockSettings.autostart = args.enabled;
        return { ...mockSettings };
      case "get_environment":
        return mockEnvironment;
      case "save_directory":
        return "C:\\Users\\you\\Pictures\\ScreenGlass";
      case "get_capture_payload":
        return null;
      case "run_ocr":
        return {
          text: "ScreenGlass\nFast screenshots, OCR and translation\nAlt + Q opens the overlay",
          engine: "Windows.Media.Ocr",
          language: "ru",
          lines: 3,
          duration_ms: 128,
        };
      case "translate_text":
        return {
          text: "ScreenGlass\nFast screenshot, OCR and translation\nAlt + Q — open the overlay",
          source_language: "ru",
          target_language: "en",
          chunks: 1,
          duration_ms: 240,
        };
      case "copy_image":
      case "copy_text":
        return { ok: true, kind: cmd === "copy_image" ? "image" : "text", preview: "mock", detail: "mock clipboard" };
      case "save_image":
        return {
          path: "C:\\Users\\you\\Pictures\\ScreenGlass\\ScreenGlass_mock.png",
          width: 640,
          height: 480,
          bytes: 128000,
          format: "png",
          duration_ms: 42,
          clipboard_ok: true,
        };
      case "share_image":
        return "C:\\Users\\you\\AppData\\Local\\ScreenGlass\\share\\ScreenGlass_mock.png";
      case "mock_screenshot":
        return mockScreenshot(args.width || 1440, args.height || 900);
      default:
        return null;
    }
  }

  window.SG = {
    isTauri,
    invoke,
    listen,
    mockScreenshot,
    platform: (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "Desktop",
  };
})();

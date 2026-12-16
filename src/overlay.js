/* ScreenGlass capture overlay: selection, annotation, OCR and translation. */
(function () {
  const { invoke, listen, isTauri } = window.SG;
  const $ = (id) => document.getElementById(id);

  const bg = $("bg");
  const ui = $("ui");
  const bgCtx = bg.getContext("2d");
  const uiCtx = ui.getContext("2d");

  const HANDLE = 8; // css px
  const MIN_SELECTION = 6; // css px

  // Same list as the settings panel, written as autonyms (never translated).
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

  const S = {
    payload: null,
    dpr: window.devicePixelRatio || 1,
    W: 0,
    H: 0,
    selection: null,
    tool: "select",
    color: "#68A7FF",
    thickness: 4,
    textSize: 26,
    shapes: [],
    redo: [],
    drag: null,
    editing: null,
    ocrText: "",
    ocrMeta: null,
    ocrRect: null,
    cover: null,
    settings: null,
    busy: false,
    rafPending: false,
    // Keeps translating the current region when the user resizes or moves the
    // selection after pressing Translate.
    autoTranslate: false,
    translating: false,
    ocrBusy: false,
    pendingTranslate: false,
    retranslateTimer: 0,
  };

  // ----------------------------------------------------------------- utils
  function toast(message, kind) {
    const host = $("toasts");
    const el = document.createElement("div");
    el.className = "toast " + (kind || "info");
    el.textContent = message;
    host.appendChild(el);
    setTimeout(() => el.remove(), kind === "err" ? 6500 : 3800);
  }

  function roundRectPath(ctx, x, y, w, h, r) {
    const radius = Math.min(r, w / 2, h / 2);
    ctx.beginPath();
    ctx.moveTo(x + radius, y);
    ctx.lineTo(x + w - radius, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + radius);
    ctx.lineTo(x + w, y + h - radius);
    ctx.quadraticCurveTo(x + w, y + h, x + w - radius, y + h);
    ctx.lineTo(x + radius, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - radius);
    ctx.lineTo(x, y + radius);
    ctx.quadraticCurveTo(x, y, x + radius, y);
    ctx.closePath();
  }

  function clampSelection(rect) {
    const x = Math.max(0, Math.min(rect.x, S.W - 1));
    const y = Math.max(0, Math.min(rect.y, S.H - 1));
    const w = Math.max(1, Math.min(rect.w, S.W - x));
    const h = Math.max(1, Math.min(rect.h, S.H - y));
    return { x, y, w, h };
  }

  function normalizeSelection(a, b) {
    return clampSelection({
      x: Math.min(a.x, b.x),
      y: Math.min(a.y, b.y),
      w: Math.abs(b.x - a.x),
      h: Math.abs(b.y - a.y),
    });
  }

  function inside(point, rect) {
    return point.x >= rect.x && point.x <= rect.x + rect.w && point.y >= rect.y && point.y <= rect.y + rect.h;
  }

  function handlesOf(rect) {
    const m = (HANDLE * S.dpr) / 2;
    const cx = rect.x + rect.w / 2;
    const cy = rect.y + rect.h / 2;
    const right = rect.x + rect.w;
    const bottom = rect.y + rect.h;
    return {
      nw: { x: rect.x, y: rect.y },
      n: { x: cx, y: rect.y },
      ne: { x: right, y: rect.y },
      e: { x: right, y: cy },
      se: { x: right, y: bottom },
      s: { x: cx, y: bottom },
      sw: { x: rect.x, y: bottom },
      w: { x: rect.x, y: cy },
      _m: m,
    };
  }

  function hitHandle(point) {
    if (!S.selection) return null;
    const handles = handlesOf(S.selection);
    const tolerance = handles._m + 3 * S.dpr;
    for (const key of ["nw", "n", "ne", "e", "se", "s", "sw", "w"]) {
      const hp = handles[key];
      if (Math.abs(point.x - hp.x) <= tolerance && Math.abs(point.y - hp.y) <= tolerance) return key;
    }
    return null;
  }

  // --------------------------------------------------------------- payload
  function applyPayload(payload) {
    if (!payload) return;
    S.payload = payload;
    S.W = payload.width;
    S.H = payload.height;
    S.dpr = window.devicePixelRatio || 1;
    S.selection = null;
    S.shapes = [];
    S.redo = [];
    S.ocrText = "";
    S.ocrRect = null;
    S.autoTranslate = false;
    S.translating = false;
    S.ocrBusy = false;
    clearTimeout(S.retranslateTimer);
    hideSidePanel();
    closeTextEditor(true);

    for (const canvas of [bg, ui]) {
      canvas.width = S.W;
      canvas.height = S.H;
      canvas.style.width = S.W / S.dpr + "px";
      canvas.style.height = S.H / S.dpr + "px";
    }

    const image = new Image();
    image.onload = () => {
      bgCtx.setTransform(1, 0, 0, 1, 0, 0);
      bgCtx.clearRect(0, 0, S.W, S.H);
      bgCtx.drawImage(image, 0, 0, S.W, S.H);
      $("loading").classList.add("hidden");
      $("hint").classList.remove("hidden");
      render();
    };
    image.onerror = () => {
      $("loading").classList.add("hidden");
      toast("Could not display the screenshot", "err");
    };
    image.src = payload.image;

    $("loading").classList.remove("hidden");
    $("toolbar").classList.add("hidden");
    setTool("select");
  }

  async function boot() {
    try {
      S.settings = await invoke("get_settings");
    } catch (_) {
      S.settings = null;
    }
    let payload = await invoke("get_capture_payload");
    if (!payload && !isTauri && window.SG.mockScreenshot) {
      // Browser preview: paint the mock desktop so the overlay and the
      // translation cover can be reviewed without Tauri.
      const width = Math.max(640, Math.round(window.innerWidth * S.dpr));
      const height = Math.max(480, Math.round(window.innerHeight * S.dpr));
      payload = {
        width,
        height,
        origin_x: 0,
        origin_y: 0,
        monitors: [],
        image: window.SG.mockScreenshot(width, height),
        backend: "Mock desktop",
        capture_ms: 0,
      };
    }
    if (payload) applyPayload(payload);
    listen("capture-ready", (p) => applyPayload(p));
    listen("settings-changed", (settings) => {
      if (!settings) return;
      S.settings = settings;
      syncLanguageLabel();
    });
    buildLanguageMenu();
  }

  // ---------------------------------------------------------------- render
  function requestRender() {
    if (S.rafPending) return;
    S.rafPending = true;
    requestAnimationFrame(() => {
      S.rafPending = false;
      render();
    });
  }

  function render() {
    const ctx = uiCtx;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, S.W, S.H);

    const sel = S.selection;
    ctx.fillStyle = "rgba(6, 7, 10, 0.55)";
    ctx.fillRect(0, 0, S.W, S.H);

    if (sel && sel.w > 0 && sel.h > 0) {
      // Punch a transparent hole over the selection.
      ctx.save();
      ctx.globalCompositeOperation = "destination-out";
      ctx.fillStyle = "#000";
      ctx.fillRect(sel.x, sel.y, sel.w, sel.h);
      ctx.restore();

      // Subtle brighter frame inside the hole.
      ctx.save();
      ctx.strokeStyle = "rgba(255,255,255,0.10)";
      ctx.lineWidth = 1 * S.dpr;
      ctx.strokeRect(sel.x, sel.y, sel.w, sel.h);
      ctx.restore();

      ctx.save();
      ctx.beginPath();
      ctx.rect(sel.x, sel.y, sel.w, sel.h);
      ctx.clip();
      if (S.cover && S.cover.visible && sameRect(S.cover.rect, sel)) {
        ctx.drawImage(S.cover.canvas, sel.x, sel.y, sel.w, sel.h);
      }
      drawShapes(ctx);
      ctx.restore();

      drawSelection(ctx, sel);
    } else {
      drawShapes(ctx);
    }
  }

  function drawShape(ctx, shape) {
    ctx.save();
    ctx.strokeStyle = shape.color;
    ctx.fillStyle = shape.color;
    ctx.lineWidth = shape.width;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";

    if (shape.kind === "pen") {
      if (shape.points.length === 1) {
        ctx.beginPath();
        ctx.arc(shape.points[0].x, shape.points[0].y, shape.width / 2, 0, Math.PI * 2);
        ctx.fill();
      } else {
        ctx.beginPath();
        shape.points.forEach((point, index) => {
          if (index === 0) ctx.moveTo(point.x, point.y);
          else ctx.lineTo(point.x, point.y);
        });
        ctx.stroke();
      }
    } else if (shape.kind === "arrow") {
      drawArrow(ctx, shape.from, shape.to, shape.width);
    } else if (shape.kind === "text") {
      ctx.textBaseline = "top";
      ctx.font = `600 ${shape.size}px "Segoe UI", -apple-system, system-ui, sans-serif`;
      const lineHeight = shape.size * 1.22;
      shape.text.split("\n").forEach((line, index) => {
        ctx.fillText(line, shape.at.x, shape.at.y + index * lineHeight);
      });
    }
    ctx.restore();
  }

  function drawArrow(ctx, from, to, width) {
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const length = Math.hypot(dx, dy);
    if (length < 1) return;
    const angle = Math.atan2(dy, dx);
    const head = Math.max(width * 3.4, 12 * S.dpr);
    const bodyEnd = {
      x: to.x - Math.cos(angle) * head * 0.72,
      y: to.y - Math.sin(angle) * head * 0.72,
    };
    ctx.beginPath();
    ctx.moveTo(from.x, from.y);
    ctx.lineTo(bodyEnd.x, bodyEnd.y);
    ctx.stroke();

    ctx.beginPath();
    ctx.moveTo(to.x, to.y);
    ctx.lineTo(
      to.x - Math.cos(angle - Math.PI / 7) * head,
      to.y - Math.sin(angle - Math.PI / 7) * head
    );
    ctx.lineTo(
      to.x - Math.cos(angle + Math.PI / 7) * head,
      to.y - Math.sin(angle + Math.PI / 7) * head
    );
    ctx.closePath();
    ctx.fill();
  }

  function drawShapes(ctx) {
    for (const shape of S.shapes) drawShape(ctx, shape);
    if (S.drag && S.drag.shape) drawShape(ctx, S.drag.shape);
  }

  function drawSelection(ctx, sel) {
    ctx.save();
    ctx.strokeStyle = "#68A7FF";
    ctx.lineWidth = 1.5 * S.dpr;
    ctx.strokeRect(sel.x + 0.5, sel.y + 0.5, sel.w - 1, sel.h - 1);

    // handles
    const handles = handlesOf(sel);
    const size = HANDLE * S.dpr;
    ctx.fillStyle = "#FFFFFF";
    ctx.strokeStyle = "rgba(104,167,255,0.95)";
    ctx.lineWidth = 1.4 * S.dpr;
    for (const key of ["nw", "n", "ne", "e", "se", "s", "sw", "w"]) {
      const point = handles[key];
      ctx.beginPath();
      ctx.rect(point.x - size / 2, point.y - size / 2, size, size);
      ctx.fill();
      ctx.stroke();
    }

    // size label
    const label = `${Math.round(sel.w / S.dpr)} × ${Math.round(sel.h / S.dpr)}`;
    ctx.font = `600 ${11 * S.dpr}px "Segoe UI", system-ui, sans-serif`;
    const padding = 6 * S.dpr;
    const textWidth = ctx.measureText(label).width;
    const boxW = textWidth + padding * 2;
    const boxH = 19 * S.dpr;
    let boxX = sel.x;
    let boxY = sel.y - boxH - 6 * S.dpr;
    if (boxY < 2) boxY = sel.y + 6 * S.dpr;
    if (boxX + boxW > S.W) boxX = S.W - boxW - 2;
    roundRectPath(ctx, boxX, boxY, boxW, boxH, 5 * S.dpr);
    ctx.fillStyle = "rgba(12, 14, 20, 0.88)";
    ctx.fill();
    ctx.strokeStyle = "rgba(255,255,255,0.16)";
    ctx.lineWidth = 1 * S.dpr;
    ctx.stroke();
    ctx.fillStyle = "rgba(233,235,241,0.95)";
    ctx.textBaseline = "middle";
    ctx.fillText(label, boxX + padding, boxY + boxH / 2 + 0.5 * S.dpr);
    ctx.restore();
  }

  // --------------------------------------------------------------- toolbar
  function layoutToolbar() {
    const toolbar = $("toolbar");
    if (!S.selection || S.selection.w < MIN_SELECTION * S.dpr || S.selection.h < MIN_SELECTION * S.dpr) {
      toolbar.classList.add("hidden");
      return;
    }
    toolbar.classList.remove("hidden");
    const tw = toolbar.offsetWidth || 420;
    const th = toolbar.offsetHeight || 46;
    const viewW = window.innerWidth;
    const viewH = window.innerHeight;
    const rect = S.selection;
    const centerX = (rect.x + rect.w / 2) / S.dpr;
    let top = (rect.y + rect.h) / S.dpr + 12;
    if (top + th > viewH - 8) top = rect.y / S.dpr - th - 12;
    if (top < 8) top = Math.min((rect.y + rect.h) / S.dpr + 12, viewH - th - 8);
    let left = centerX - tw / 2;
    left = Math.max(8, Math.min(left, viewW - tw - 8));
    toolbar.style.left = `${Math.round(left)}px`;
    toolbar.style.top = `${Math.round(top)}px`;
  }

  // ------------------------------------------------------------- pointering
  function pointerPos(event) {
    const rect = ui.getBoundingClientRect();
    const scaleX = S.W / rect.width;
    const scaleY = S.H / rect.height;
    return { x: (event.clientX - rect.left) * scaleX, y: (event.clientY - rect.top) * scaleY };
  }

  ui.addEventListener("pointerdown", (event) => {
    if (!S.payload || event.button !== 0) return;
    const point = pointerPos(event);
    if (S.editing) closeTextEditor(true);

    if (S.tool === "text") {
      // Keep the browser's mousedown default from moving focus back to the
      // page right after the editor textarea is focused.
      event.preventDefault();
      if (!S.selection || !inside(point, S.selection)) {
        toast("Select an area first", "info");
        return;
      }
      startTextEditor(point);
      return;
    }

    ui.setPointerCapture(event.pointerId);

    if (S.tool === "select") {
      const handle = hitHandle(point);
      if (handle) {
        S.drag = { mode: "resize", handle, start: point, original: { ...S.selection } };
      } else if (S.selection && inside(point, S.selection)) {
        S.drag = { mode: "move", start: point, original: { ...S.selection } };
      } else {
        S.drag = { mode: "new", start: point };
        S.selection = { x: point.x, y: point.y, w: 0, h: 0 };
      }
      return;
    }

    if (!S.selection || !inside(point, S.selection)) {
      toast("Draw inside the selected area", "info");
      return;
    }

    const width = S.thickness * S.dpr;
    if (S.tool === "pen") {
      S.drag = { mode: "pen", shape: { kind: "pen", points: [point], color: S.color, width } };
    } else if (S.tool === "arrow") {
      S.drag = { mode: "arrow", shape: { kind: "arrow", from: point, to: point, color: S.color, width } };
    }
    requestRender();
  });

  ui.addEventListener("pointermove", (event) => {
    const point = pointerPos(event);

    if (!S.drag) {
      updateCursor(point);
      return;
    }

    if (S.drag.mode === "new") {
      S.selection = normalizeSelection(S.drag.start, point);
    } else if (S.drag.mode === "move") {
      const dx = point.x - S.drag.start.x;
      const dy = point.y - S.drag.start.y;
      const orig = S.drag.original;
      S.selection = clampSelection({
        x: orig.x + dx,
        y: orig.y + dy,
        w: orig.w,
        h: orig.h,
      });
    } else if (S.drag.mode === "resize") {
      S.selection = resizeSelection(S.drag.original, S.drag.handle, point);
    } else if (S.drag.mode === "pen") {
      const points = S.drag.shape.points;
      const last = points[points.length - 1];
      if (Math.hypot(point.x - last.x, point.y - last.y) > 1.2 * S.dpr) points.push(point);
    } else if (S.drag.mode === "arrow") {
      S.drag.shape.to = point;
    }

    requestRender();
    layoutToolbar();
  });

  function endDrag() {
    if (!S.drag) return;
    const drag = S.drag;
    S.drag = null;
    if (drag.mode === "new" || drag.mode === "move" || drag.mode === "resize") {
      invalidateCover();
    }

    if (drag.mode === "new" || drag.mode === "move" || drag.mode === "resize") {
      if (S.selection && (S.selection.w < MIN_SELECTION * S.dpr || S.selection.h < MIN_SELECTION * S.dpr)) {
        if (drag.mode === "new") S.selection = null;
        else S.selection = drag.original;
      }
      if (S.selection) {
        $("hint").classList.add("hidden");
      }
      // The region changed while a translation was on screen: recognise and
      // translate the new region instead of leaving the old overlay behind.
      scheduleRetranslate();
    } else if (drag.shape) {
      S.shapes.push(drag.shape);
      S.redo = [];
    }

    requestRender();
    layoutToolbar();
    updateUndoButtons();
  }

  ui.addEventListener("pointerup", endDrag);
  ui.addEventListener("pointercancel", endDrag);

  function resizeSelection(original, handle, point) {
    let { x, y, w, h } = original;
    const right = x + w;
    const bottom = y + h;

    if (handle.includes("w")) {
      x = Math.min(point.x, right - 1);
      w = right - x;
    }
    if (handle.includes("e")) {
      w = Math.max(1, point.x - x);
    }
    if (handle.includes("n")) {
      y = Math.min(point.y, bottom - 1);
      h = bottom - y;
    }
    if (handle.includes("s")) {
      h = Math.max(1, point.y - y);
    }
    return clampSelection({ x, y, w, h });
  }

  function updateCursor(point) {
    const body = document.body;
    body.classList.remove("moving", "nwse", "nesw", "ns", "ew", "inside");
    if (S.tool !== "select") return;
    const handle = hitHandle(point);
    if (handle) {
      if (handle === "nw" || handle === "se") body.classList.add("nwse");
      else if (handle === "ne" || handle === "sw") body.classList.add("nesw");
      else if (handle === "n" || handle === "s") body.classList.add("ns");
      else body.classList.add("ew");
      return;
    }
    if (S.selection && inside(point, S.selection)) body.classList.add("inside");
  }

  // ------------------------------------------------------------------ text
  function startTextEditor(point) {
    const editor = $("text-editor");
    const input = $("text-input");
    const size = Math.round(S.textSize * S.dpr);
    editor.classList.remove("hidden");
    editor.style.left = `${point.x / S.dpr}px`;
    editor.style.top = `${point.y / S.dpr}px`;
    input.style.color = S.color;
    input.style.fontSize = `${size / S.dpr}px`;
    input.style.lineHeight = "1.22";
    input.value = "";
    input.rows = 1;
    S.editing = { x: point.x, y: point.y, size };
    autoGrow();
    // Focus on the next tick: focusing synchronously inside pointerdown is
    // undone by the browser's default mousedown focus change, which blurred
    // the textarea right away so nothing could be typed.
    setTimeout(() => {
      if (!S.editing) return;
      input.focus({ preventScroll: true });
      input.setSelectionRange(input.value.length, input.value.length);
    }, 0);
  }

  function autoGrow() {
    const input = $("text-input");
    input.style.height = "auto";
    input.style.height = `${input.scrollHeight}px`;
    input.style.width = "auto";
    input.style.width = `${Math.max(90, input.scrollWidth + 8)}px`;
  }

  function commitText() {
    if (!S.editing) return;
    closeTextEditor(true);
  }

  function closeTextEditor(commit) {
    const editor = $("text-editor");
    if (editor.classList.contains("hidden")) {
      S.editing = null;
      return;
    }
    const editing = S.editing;
    const input = $("text-input");
    const text = input.value.trim();
    // Clear the editing state before hiding so the textarea's blur handler
    // does not commit or re-enter while the editor is being closed.
    S.editing = null;
    editor.classList.add("hidden");
    input.value = "";
    if (commit && editing && text) {
      S.shapes.push({
        kind: "text",
        at: { x: editing.x, y: editing.y },
        text,
        color: S.color,
        size: editing.size,
      });
      S.redo = [];
    }
    requestRender();
    updateUndoButtons();
  }

  $("text-input").addEventListener("input", autoGrow);
  $("text-input").addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      commitText();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeTextEditor(false);
    }
  });
  $("text-input").addEventListener("blur", (event) => {
    if (!S.editing) return;
    // Keep editing while the user adjusts colour or text size in the toolbar.
    if (event.relatedTarget && event.relatedTarget.closest && event.relatedTarget.closest("#toolbar")) {
      return;
    }
    const input = $("text-input");
    if (input.value.trim()) commitText();
    else closeTextEditor(false);
  });
  // Toolbar buttons (colour swatches) must not take focus away from the text
  // editor; the size slider is exempt because it needs to be dragged.
  $("toolbar").addEventListener("mousedown", (event) => {
    if (!S.editing) return;
    const target = event.target;
    if (target.closest('input[type="range"]') || target.closest(".tool[data-tool]")) return;
    event.preventDefault();
  });

  // ---------------------------------------------------------------- actions
  function cropRect() {
    const sel = S.selection;
    if (sel && sel.w > 1 && sel.h > 1) return sel;
    return { x: 0, y: 0, w: S.W, h: S.H };
  }

  function buildExport(withAnnotations) {
    const rect = cropRect();
    const out = document.createElement("canvas");
    out.width = Math.max(1, Math.round(rect.w));
    out.height = Math.max(1, Math.round(rect.h));
    const ctx = out.getContext("2d");
    ctx.drawImage(bg, rect.x, rect.y, rect.w, rect.h, 0, 0, out.width, out.height);
    if (withAnnotations) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, out.width, out.height);
      ctx.clip();
      ctx.translate(-rect.x, -rect.y);
      if (S.cover && S.cover.visible && sameRect(S.cover.rect, rect)) {
        ctx.drawImage(S.cover.canvas, rect.x, rect.y, rect.w, rect.h);
      }
      drawShapes(ctx);
      ctx.restore();
    }
    return out;
  }

  // ------------------------------------------------------- translation cover
  // The translated text is painted straight over the frozen screenshot region,
  // on a blurred translucent plate, while the side panel keeps the original.
  function sameRect(a, b) {
    return (
      !!a &&
      !!b &&
      Math.abs(a.x - b.x) < 0.5 &&
      Math.abs(a.y - b.y) < 0.5 &&
      Math.abs(a.w - b.w) < 0.5 &&
      Math.abs(a.h - b.h) < 0.5
    );
  }

  function invalidateCover() {
    S.cover = null;
    const button = $("btn-cover");
    if (button) button.classList.add("hidden");
    requestRender();
  }

  function wrapCoverText(ctx, text, maxWidth) {
    const words = String(text).replace(/\s+/g, " ").trim().split(" ");
    const lines = [];
    let line = "";
    for (const word of words) {
      const candidate = line ? line + " " + word : word;
      if (!line || ctx.measureText(candidate).width <= maxWidth) {
        line = candidate;
      } else {
        lines.push(line);
        line = word;
      }
    }
    if (line) lines.push(line);
    return lines;
  }

  function cjkLang(code) {
    const base = String(code || "").toLowerCase();
    if (base.startsWith("zh")) return "zh-CN";
    if (base.startsWith("ja")) return "ja";
    if (base.startsWith("ko")) return "ko";
    return "";
  }

  function applyTextLang(element, code) {
    if (!element) return;
    const lang = cjkLang(code);
    if (lang) element.setAttribute("lang", lang);
    else element.removeAttribute("lang");
  }

  // Translation font setting: `pixel` (default), `system` or `andy`. It only
  // applies to the translation output, never to the app chrome, and never to
  // Chinese, Japanese or Korean (see the :lang() rules in overlay.css).
  function translateFont() {
    const value = S.settings ? String(S.settings.translate_font || "pixel") : "pixel";
    return value === "andy" || value === "system" ? value : "pixel";
  }

  function applyTranslateFont(element) {
    if (!element) return;
    const font = translateFont();
    element.classList.toggle("font-andy", font === "andy");
    element.classList.toggle("font-system", font === "system");
  }

  function coverFamily(code) {
    const lang = cjkLang(code);
    if (lang === "ja") return "Noto Sans JP";
    if (lang === "ko") return "Noto Sans KR";
    if (lang === "zh-CN") return "Noto Sans SC";
    const font = translateFont();
    if (font === "andy") return "Andy Bold";
    if (font === "system") return "Segoe UI";
    return "Pixelify Sans";
  }

  function coverFont(size, code) {
    const family = coverFamily(code);
    // Andy ships a single face; asking for 600 would fake a bold and smear it.
    const weight = family === "Andy Bold" ? 400 : 600;
    if (family === "Pixelify Sans") {
      return `${weight} ${size}px "Pixelify Sans", "Noto Sans SC", "Noto Sans JP", "Noto Sans KR", "Segoe UI", system-ui, sans-serif`;
    }
    if (family === "Andy Bold") {
      return `${weight} ${size}px "Andy Bold", "Pixelify Sans", "Noto Sans SC", "Noto Sans JP", "Noto Sans KR", "Segoe UI", system-ui, sans-serif`;
    }
    if (family === "Segoe UI") {
      return `${weight} ${size}px "Segoe UI", system-ui, "Pixelify Sans", "Noto Sans SC", sans-serif`;
    }
    return `${weight} ${size}px "${family}", "Pixelify Sans", "Segoe UI", system-ui, sans-serif`;
  }

  // Canvas does not wait for a web font like DOM text does: load the slices for
  // these exact characters before measuring or painting them.
  async function loadCoverFont(code, text) {
    const family = coverFamily(code);
    if (!document.fonts || !document.fonts.load) return;
    if (!cjkLang(code) && family !== "Andy Bold") return;
    try {
      await document.fonts.load(`${family === "Andy Bold" ? 400 : 600} 20px "${family}"`, text);
    } catch (_) {
      /* the system fallback still renders the text */
    }
  }

  // Shrink and wrap a translation until it fits a box taken from the original
  // text line. Google-Translate style: the translation replaces the words in
  // place instead of covering the whole selection.
  function fitCoverText(ctx, text, maxWidth, maxHeight, code) {
    const value = String(text == null ? "" : text)
      .replace(/\s+/g, " ")
      .trim();
    if (!value) return { lines: [], size: 0 };
    const min = Math.max(7, 7 * S.dpr);
    let size = Math.max(8, maxHeight * 0.74);
    let lines = [value];
    for (;;) {
      ctx.font = coverFont(size, code);
      lines = wrapCoverText(ctx, value, maxWidth);
      const widest = lines.reduce((m, line) => Math.max(m, ctx.measureText(line).width), 0);
      const needed = lines.length * size * 1.16;
      if ((needed <= maxHeight && widest <= maxWidth) || size <= min) break;
      size = Math.max(min, size - Math.max(0.5, size * 0.06));
    }
    return { lines, size };
  }

  function paintCoverPlate(ctx, sel, box, code) {
    const x = Math.round(box.x);
    const y = Math.round(box.y);
    const w = Math.max(12, Math.round(box.w));
    const h = Math.max(12, Math.round(box.h));
    const radius = Math.min(6 * S.dpr, h / 2);
    const padX = Math.max(3 * S.dpr, h * 0.1);

    // Opaque-ish glass base first: blurred edges never show a dark rim.
    ctx.save();
    roundRectPath(ctx, x, y, w, h, radius);
    ctx.clip();
    ctx.fillStyle = "rgba(244, 248, 255, 0.9)";
    ctx.fillRect(x, y, w, h);
    ctx.save();
    ctx.filter = `blur(${Math.max(3, h * 0.16)}px)`;
    ctx.globalAlpha = 0.26;
    ctx.drawImage(bg, sel.x + x, sel.y + y, w, h, x, y, w, h);
    ctx.restore();
    ctx.restore();

    roundRectPath(ctx, x, y, w, h, radius);
    ctx.strokeStyle = "rgba(59, 125, 237, 0.24)";
    ctx.lineWidth = Math.max(1, S.dpr);
    ctx.stroke();

    const fit = fitCoverText(ctx, box.text, w - padX * 2, h * 0.92, code);
    if (!fit.lines.length) return;

    ctx.save();
    roundRectPath(ctx, x, y, w, h, radius);
    ctx.clip();
    ctx.font = coverFont(fit.size, code);
    ctx.fillStyle = "#141821";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    const lineHeight = fit.size * 1.16;
    const total = fit.lines.length * lineHeight;
    let ty = y + h / 2 - total / 2 + lineHeight / 2;
    for (const line of fit.lines) {
      ctx.fillText(line, x + w / 2, ty);
      ty += lineHeight;
    }
    ctx.restore();
  }

  async function buildCover(text, boxes, code) {
    const sel = S.selection ? { ...S.selection } : null;
    const value = text == null ? "" : String(text).trim();
    if (!sel || sel.w < 8 || sel.h < 8 || !value) {
      invalidateCover();
      return;
    }

    await loadCoverFont(code, value);
    if (!sameRect(sel, S.selection)) {
      // The selection moved while the CJK slices were loading.
      return;
    }

    const canvas = document.createElement("canvas");
    canvas.width = Math.max(8, Math.round(sel.w));
    canvas.height = Math.max(8, Math.round(sel.h));
    const ctx = canvas.getContext("2d");

    const list = Array.isArray(boxes)
      ? boxes.filter(
          (box) => box && box.text && box.w >= 6 && box.h >= 6 && box.x < sel.w && box.y < sel.h
        )
      : [];

    if (list.length) {
      for (const box of list) paintCoverPlate(ctx, sel, box, code);
    } else {
      // Fallback for engines that cannot report line boxes (Apple Vision):
      // one blurred plate over the whole selection.
      ctx.save();
      ctx.filter = `blur(${Math.max(6, Math.round(9 * S.dpr))}px)`;
      ctx.drawImage(bg, sel.x, sel.y, canvas.width, canvas.height, 0, 0, canvas.width, canvas.height);
      ctx.restore();

      const gradient = ctx.createLinearGradient(0, 0, 0, canvas.height);
      gradient.addColorStop(0, "rgba(255, 255, 255, 0.84)");
      gradient.addColorStop(1, "rgba(238, 244, 255, 0.76)");
      ctx.fillStyle = gradient;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.strokeStyle = "rgba(59, 125, 237, 0.22)";
      ctx.lineWidth = Math.max(1, S.dpr);
      ctx.strokeRect(
        ctx.lineWidth / 2,
        ctx.lineWidth / 2,
        canvas.width - ctx.lineWidth,
        canvas.height - ctx.lineWidth
      );

      const pad = Math.max(8, Math.round(10 * S.dpr));
      const fit = fitCoverText(ctx, value, canvas.width - pad * 2, canvas.height - pad * 2, code);
      if (fit.lines.length) {
        ctx.font = coverFont(fit.size, code);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillStyle = "#141821";
        const lineHeight = fit.size * 1.24;
        const total = fit.lines.length * lineHeight;
        let y = (canvas.height - total) / 2 + lineHeight / 2;
        for (const line of fit.lines) {
          ctx.fillText(line, canvas.width / 2, y);
          y += lineHeight;
        }
      }
    }

    S.cover = { rect: { ...sel }, canvas, text: value, visible: true, boxes: list };
    const button = $("btn-cover");
    if (button) {
      button.classList.remove("hidden");
      button.textContent = "Hide on image";
    }
    requestRender();
  }

  function exporting() {
    if (S.busy) return true;
    S.busy = true;
    return false;
  }

  async function doCopy() {
    if (exporting()) return;
    try {
      const dataUrl = buildExport(true).toDataURL("image/png");
      const result = await invoke("copy_image", { dataUrl });
      toast(result && result.ok ? "Image copied to clipboard" : "Image sent to clipboard", "ok");
      setTimeout(closeOverlay, 450);
    } catch (err) {
      toast(String(err), "err");
    } finally {
      S.busy = false;
    }
  }

  async function doSave() {
    if (exporting()) return;
    try {
      const dataUrl = buildExport(true).toDataURL("image/png");
      const beautify = S.settings ? S.settings.beautify : false;
      const result = await invoke("save_image", { dataUrl, beautify });
      toast(`Saved: ${result.path}`, "ok");
      setTimeout(closeOverlay, 600);
    } catch (err) {
      toast(String(err), "err");
    } finally {
      S.busy = false;
    }
  }

  async function doShare() {
    if (exporting()) return;
    try {
      const dataUrl = buildExport(true).toDataURL("image/png");
      const beautify = S.settings ? S.settings.beautify : false;
      const path = await invoke("share_image", { dataUrl, beautify });
      toast(`Ready to share: ${path}`, "ok");
    } catch (err) {
      toast(String(err), "err");
    } finally {
      S.busy = false;
    }
  }

  function selectionChangedFrom(rect) {
    if (!rect) return true;
    return !sameRect(rect, S.selection);
  }

  // Re-run OCR + translation shortly after the selection stops changing, but
  // only when the user asked for a translation on this overlay.
  function scheduleRetranslate() {
    if (!S.autoTranslate || !S.selection) return;
    clearTimeout(S.retranslateTimer);
    S.retranslateTimer = setTimeout(() => {
      if (!S.autoTranslate || !S.selection) return;
      doOcr(true);
    }, 450);
  }

  // Tesseract writes a space between every Chinese/Japanese character. Remove
  // those artificial gaps without touching spaces between Latin words.
  function tidyCjkText(text) {
    const cjk = "\\u3400-\\u4DBF\\u4E00-\\u9FFF\\u3040-\\u30FF\\u31F0-\\u31FF\\uAC00-\\uD7AF";
    const cjkRe = new RegExp(`([${cjk}])\\s+(?=[${cjk}])`, "g");
    const cjkPunctRe = new RegExp(`([${cjk}])\\s+([，。、！？；：）】」』》])`, "g");
    const openPunctRe = new RegExp(`([（【「『《])\\s+([${cjk}])`, "g");
    const afterPunctRe = new RegExp(`([，。、！？；：])\\s+(?=[${cjk}])`, "g");
    return String(text || "")
      .replace(cjkRe, "$1")
      .replace(cjkPunctRe, "$1$2")
      .replace(openPunctRe, "$1$2")
      .replace(afterPunctRe, "$1");
  }

  // Language codes used by the bundled Tesseract build. Only languages that
  // have vendored traineddata may be requested (all menu languages do).
  function tesseractCode(code) {
    const base = String(code || "").trim().toLowerCase();
    if (base.startsWith("zh")) return "chi_sim";
    if (base.startsWith("ja")) return "jpn";
    if (base.startsWith("ko")) return "kor";
    const map = {
      en: "eng",
      ru: "rus",
      uk: "ukr",
      de: "deu",
      fr: "fra",
      es: "spa",
      it: "ita",
      pt: "por",
      pl: "pol",
      tr: "tur",
    };
    return map[base.split(/[-_]/)[0]] || "";
  }

  function tesseractLanguages() {
    const selected = tesseractCode(S.settings ? S.settings.ocr_language : "auto");
    if (selected && selected !== "eng") return `${selected}+eng`;
    // Auto: cover the scripts that OS packs most often miss. The other menu
    // languages are vendored too and are loaded when explicitly selected.
    return "eng+rus+chi_sim+jpn+kor";
  }

  // Never let a hung worker block the whole overlay: race the bundled OCR
  // against a timer so the system engine can take over.
  function withTimeout(promise, ms, message) {
    let timer = null;
    const timeout = new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error(message || "Timed out")), ms);
    });
    return Promise.race([promise, timeout]).finally(() => {
      if (timer) clearTimeout(timer);
    });
  }

  // Primary recogniser, bundled with the app: Tesseract.js. It needs no API
  // key, no network and no installed OS language pack. The traineddata for all
  // menu languages is vendored under assets/tesseract/lang, so it works
  // offline (including in Russia and in an AppImage).
  async function tesseractOcr(dataUrl) {
    if (!window.Tesseract) throw new Error("The bundled OCR engine is unavailable");
    const base = new URL("assets/tesseract/", window.location.href).href;
    const started = performance.now();
    let worker = null;
    try {
      worker = await Tesseract.createWorker(tesseractLanguages(), 1, {
        workerPath: base + "worker.min.js",
        corePath: base,
        langPath: base + "lang",
        workerBlobURL: true,
        cacheMethod: "none",
        logger: () => {},
      });
      const { data } = await worker.recognize(dataUrl);
      const regions = (data.lines || [])
        .map((line) => {
          const box = line.bbox || {};
          return {
            text: tidyCjkText(String(line.text || "").trim()),
            x: Number(box.x0) || 0,
            y: Number(box.y0) || 0,
            width: Math.max(0, (Number(box.x1) || 0) - (Number(box.x0) || 0)),
            height: Math.max(0, (Number(box.y1) || 0) - (Number(box.y0) || 0)),
            confidence: Number(line.confidence) || 0,
          };
        })
        .filter(
          (line) =>
            line.text && line.width > 1 && line.height > 1 && line.confidence >= 20
        );
      const text = (regions.length ? regions.map((line) => line.text).join("\n") : tidyCjkText(String(data.text || "").trim())).trim();
      let language = "auto";
      if (text) {
        try {
          language = await invoke("detect_text_language", { text });
        } catch (_) {
          /* the OCR text is still useful without the label */
        }
      }
      return {
        text,
        lines: regions.length || (text ? text.split("\n").length : 0),
        engine: "Tesseract (offline)",
        language,
        regions,
        duration_ms: Math.round(performance.now() - started),
      };
    } finally {
      if (worker) {
        try {
          await worker.terminate();
        } catch (_) {
          /* ignore */
        }
      }
    }
  }

  function regionIoU(a, b) {
    const ix = Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x));
    const iy = Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));
    const inter = ix * iy;
    if (!inter) return 0;
    const union = a.width * a.height + b.width * b.height - inter;
    return union > 0 ? inter / union : 0;
  }

  // Characters only a CJK-capable engine can produce. Windows OCR without the
  // Chinese/Japanese/Korean language pack still answers with Latin or Cyrillic
  // noise ("01 El LI Ch", "01 ц") for those lines, so a Tesseract line with
  // real CJK text has to win that text band.
  function cjkScore(text) {
    let score = 0;
    for (const ch of String(text || "")) {
      const code = ch.codePointAt(0) || 0;
      if (
        (code >= 0x3040 && code <= 0x30ff) ||
        (code >= 0x3400 && code <= 0x4dbf) ||
        (code >= 0x4e00 && code <= 0x9fff) ||
        (code >= 0xac00 && code <= 0xd7af) ||
        (code >= 0x1100 && code <= 0x11ff)
      ) {
        score += 1;
      }
    }
    return score;
  }

  // Keep the system engine's lines (it reads installed Latin/Cyrillic packs very
  // well) and add only the text bands it skipped from Tesseract. Without this a
  // single missing Chinese line would replace good Russian/English output with
  // the lower-quality multi-language Tesseract pass.
  function mergeOcrResults(primary, fallback) {
    const base = ((primary && primary.regions) || [])
      .filter((region) => region.text && region.text.trim())
      .map((region) => ({ ...region }));
    let replaced = false;
    const extra = ((fallback && fallback.regions) || []).filter((region) => {
      if (!region.text || !region.text.trim()) return false;
      const known = base.find((candidate) => regionIoU(candidate, region) > 0.25);
      if (!known) return true;
      // Same text band: keep the line whose script matches the picture.
      if (cjkScore(region.text) > cjkScore(known.text)) {
        known.text = region.text;
        known.confidence = region.confidence || known.confidence;
        replaced = true;
      }
      return false;
    });
    if (!extra.length && !replaced) return primary;
    const regions = base
      .concat(extra)
      .sort((a, b) => a.y - b.y || a.x - b.x);
    return {
      ...primary,
      text: regions.map((region) => region.text.trim()).join("\n"),
      regions,
      lines: regions.length,
      engine: `${primary.engine} + Tesseract (offline)`,
      partial: false,
    };
  }

  // Expose the bundled OCR for QA scripts and for a future "recognise file"
  // action. It is inert unless called explicitly.
  if (window.SG) {
    window.SG.tesseractOcr = tesseractOcr;
    window.SG.mergeOcrResults = mergeOcrResults;
  }

  async function doOcr(autoTranslate) {
    if (exporting()) return;
    if (autoTranslate) S.autoTranslate = true;
    if (!S.selection) return;
    if (S.ocrBusy) {
      // A Translate click arrived while OCR is still running. Remember it and
      // start the translation as soon as the text is ready instead of silently
      // doing nothing. If the previous run somehow never finished (a crashed
      // worker), stop waiting for it after a minute so the app cannot wedge.
      if (performance.now() - (S.ocrStarted || 0) < 60000) {
        S.pendingTranslate = true;
        return;
      }
      S.ocrBusy = false;
    }
    const rect = { ...S.selection };
    S.ocrBusy = true;
    S.ocrStarted = performance.now();
    try {
      const dataUrl = buildExport(false).toDataURL("image/png");
      let result = null;
      let offlineError = null;
      // Bundled Tesseract first: it is the only engine that reads Chinese,
      // Japanese and Korean without those Windows language packs, and it works
      // offline. The system engine is now only the fallback.
      try {
        result = await withTimeout(
          tesseractOcr(dataUrl),
          45000,
          "The bundled OCR engine took too long"
        );
      } catch (err) {
        offlineError = err;
      }
      if (!String((result && result.text) || "").trim()) {
        // Nothing readable offline (or the engine failed): try the system
        // engine, which also handles the optional ocr.space fallback.
        try {
          const system = await invoke("run_ocr", { dataUrl, language: null });
          if (system && String(system.text || "").trim()) {
            result = system;
          } else if (!result) {
            result = system;
          }
        } catch (systemError) {
          if (!result) throw offlineError || systemError;
          // Keep the (empty) offline result instead of losing the panel.
        }
      }
      if (selectionChangedFrom(rect)) {
        // Selection moved while OCR was running; the result is stale.
        S.ocrBusy = false;
        scheduleRetranslate();
        return;
      }
      S.ocrText = result.text || "";
      S.ocrMeta = result;
      S.ocrRect = rect;
      const pending = S.pendingTranslate;
      S.pendingTranslate = false;
      showSidePanel(result, autoTranslate || pending);
    } catch (err) {
      toast(String(err), "err");
    } finally {
      S.ocrBusy = false;
      S.busy = false;
    }
  }

  async function doTranslate() {
    if (!S.ocrText || selectionChangedFrom(S.ocrRect)) {
      await doOcr(true);
      return;
    }
    await translateCurrent();
  }

  function languageLabel(code) {
    const key = String(code || "ru").toLowerCase();
    const found = LANGUAGES.find(([c]) => c.toLowerCase() === key);
    return found ? found[1] : String(code || "ru");
  }

  function activeTarget() {
    return S.settings ? S.settings.translate_target : "ru";
  }

  function buildLanguageMenu() {
    const menu = $("lang-menu");
    if (!menu.childElementCount) {
      LANGUAGES.forEach(([code, label]) => {
        const option = document.createElement("button");
        option.type = "button";
        option.className = "lang-option";
        option.dataset.code = code;
        option.setAttribute("role", "option");
        option.textContent = label;
        const lang = cjkLang(code);
        if (lang) option.setAttribute("lang", lang);
        option.addEventListener("click", () => chooseLanguage(code));
        menu.appendChild(option);
      });
    }
    // Fixed positioning keeps the menu above the scrolling side panel.
    if (menu.parentElement !== document.body) document.body.appendChild(menu);
    syncLanguageLabel();
  }

  function syncLanguageLabel() {
    const target = activeTarget();
    $("language-label").textContent = languageLabel(target);
    document.querySelectorAll(".lang-option").forEach((option) => {
      const active = option.dataset.code.toLowerCase() === String(target).toLowerCase();
      option.classList.toggle("active", active);
      option.setAttribute("aria-selected", active ? "true" : "false");
    });
  }

  function closeLanguageMenu() {
    const menu = $("lang-menu");
    if (!menu) return;
    menu.classList.add("hidden");
    $("btn-language").classList.remove("open");
    $("btn-language").setAttribute("aria-expanded", "false");
  }

  function openLanguageMenu() {
    buildLanguageMenu();
    const button = $("btn-language");
    const menu = $("lang-menu");
    menu.classList.remove("hidden");
    button.classList.add("open");
    button.setAttribute("aria-expanded", "true");
    // Open upward: the bottom edge sits just above the button, aligned right.
    const rect = button.getBoundingClientRect();
    const space = Math.max(120, rect.top - 15);
    menu.style.maxHeight = `${Math.min(244, space)}px`;
    menu.style.left = "auto";
    menu.style.top = "auto";
    menu.style.right = `${Math.max(8, window.innerWidth - rect.right)}px`;
    menu.style.bottom = `${Math.max(8, window.innerHeight - rect.top + 7)}px`;
    const active = menu.querySelector(".lang-option.active");
    if (active) active.scrollIntoView({ block: "nearest" });
  }

  async function chooseLanguage(code) {
    closeLanguageMenu();
    const label = languageLabel(code);
    $("language-label").textContent = label;
    try {
      const saved = await invoke("set_translation_language", { language: code });
      if (saved) S.settings = saved;
      syncLanguageLabel();
      toast("Translate to: " + label, "ok");
    } catch (err) {
      toast(String(err), "err");
      return;
    }
    // Restart the translation with the new target, on the image as well.
    if (S.ocrText && !$("translation").classList.contains("hidden")) {
      $("translation-target").textContent = languageLabel(activeTarget());
      translateCurrent();
    }
  }

  async function translateCurrent() {
    if (!S.ocrText) {
      toast("Run OCR first", "info");
      return;
    }
    if (S.translating) return;
    const rect = S.ocrRect ? { ...S.ocrRect } : S.selection ? { ...S.selection } : null;
    S.translating = true;
    try {
      $("translation").classList.remove("hidden");
      $("translation-text").textContent = "Translating…";
      // Read the settings fresh: the panel may have changed the target language
      // after this window was created.
      let target = S.settings ? S.settings.translate_target : "ru";
      try {
        const fresh = await invoke("get_settings");
        if (fresh) {
          S.settings = fresh;
          target = fresh.translate_target || target;
        }
      } catch (_) {
        /* keep the cached value */
      }
      applyTextLang($("translation-text"), target);
      applyTranslateFont($("translation-text"));
      if ($("translation-warn")) $("translation-warn").classList.add("hidden");
      const regions =
        S.ocrMeta && Array.isArray(S.ocrMeta.regions) ? S.ocrMeta.regions : [];
      if (regions.length) {
        // Translate every line on its own, then paint each translation over
        // the line it came from.
        const lines = regions.map((region) => String(region.text || ""));
        const result = await invoke("translate_lines", { lines, target });
        if (selectionChangedFrom(rect)) {
          scheduleRetranslate();
          return;
        }
        $("translation-target").textContent = result.target_language;
        applyTextLang($("translation-text"), result.target_language);
        applyTranslateFont($("translation-text"));
        $("translation-text").textContent = result.text;
        $("panel-badge").textContent = "OCR + translation";
        $("panel-meta").textContent = `${result.duration_ms} ms · ${result.source_language} → ${result.target_language}`;
        if (result.skipped > 0) {
          const count = result.skipped;
          const warn = $("translation-warn");
          if (warn) {
            warn.textContent = `Language not supported — ${count} line${count === 1 ? "" : "s"} left unchanged.`;
            warn.classList.remove("hidden");
          }
          toast(
            `Language not supported: ${count} line${count === 1 ? "" : "s"} left unchanged`,
            "err"
          );
        } else if ($("translation-warn")) {
          $("translation-warn").classList.add("hidden");
        }
        const boxes = regions.map((region, index) => ({
          x: region.x,
          y: region.y,
          w: region.width,
          h: region.height,
          text: (result.lines && result.lines[index]) || "",
        }));
        await buildCover(result.text, boxes, result.target_language);
      } else {
        const result = await invoke("translate_text", { text: S.ocrText, target });
        if (selectionChangedFrom(rect)) {
          scheduleRetranslate();
          return;
        }
        $("translation-target").textContent = result.target_language;
        applyTextLang($("translation-text"), result.target_language);
        applyTranslateFont($("translation-text"));
        $("translation-text").textContent = result.text;
        $("panel-badge").textContent = "OCR + translation";
        $("panel-meta").textContent = `${result.duration_ms} ms · ${result.source_language} → ${result.target_language}`;
        await buildCover(result.text, undefined, result.target_language);
      }
    } catch (err) {
      $("translation-text").textContent = String(err);
      toast(String(err), "err");
    } finally {
      S.translating = false;
      if (!selectionChangedFrom(rect)) return;
      scheduleRetranslate();
    }
  }

  function showSidePanel(result, autoTranslate) {
    closeLanguageMenu();
    $("side-panel").classList.remove("hidden");
    applyTextLang($("ocr-text"), result.language);
    $("ocr-text").textContent = result.text || "No text found";
    $("panel-badge").textContent = "OCR";
    $("panel-meta").textContent = `${result.engine} · ${result.lines} lines · ${result.language || "auto"} · ${result.duration_ms} ms`;
    $("translation").classList.add("hidden");
    $("translation-text").textContent = "—";
    invalidateCover();
    if (autoTranslate && result.text) translateCurrent();
  }

  function hideSidePanel() {
    closeLanguageMenu();
    $("side-panel").classList.add("hidden");
  }

  async function closeOverlay() {
    try {
      await invoke("close_overlay");
    } catch (_) {
      /* ignore */
    }
  }

  // ------------------------------------------------------------------- undo
  function updateUndoButtons() {
    $("btn-undo").disabled = S.shapes.length === 0;
    $("btn-redo").disabled = S.redo.length === 0;
  }

  function undo() {
    if (!S.shapes.length) return;
    S.redo.push(S.shapes.pop());
    requestRender();
    updateUndoButtons();
  }

  function redo() {
    if (!S.redo.length) return;
    S.shapes.push(S.redo.pop());
    requestRender();
    updateUndoButtons();
  }

  // ------------------------------------------------------------------- tools
  function setTool(tool) {
    if (S.editing && tool !== S.tool) closeTextEditor(true);
    S.tool = tool;
    document.querySelectorAll(".tool[data-tool]").forEach((button) => {
      button.classList.toggle("active", button.dataset.tool === tool);
    });
    document.body.className = document.body.className
      .split(" ")
      .filter((c) => !c.startsWith("tool-"))
      .join(" ");
    document.body.classList.add("tool-" + tool);
    syncSizeControl();
  }

  document.querySelectorAll(".tool[data-tool]").forEach((button) => {
    button.addEventListener("click", () => setTool(button.dataset.tool));
  });

  document.querySelectorAll(".swatch").forEach((swatch) => {
    swatch.addEventListener("click", () => {
      S.color = swatch.dataset.color;
      document.querySelectorAll(".swatch").forEach((s) => s.classList.toggle("active", s === swatch));
      $("text-input").style.color = S.color;
    });
  });

  // The same slider controls line thickness for pen/arrow and font size for
  // the Text tool, where it switches to a 12-120 px range.
  function syncSizeControl() {
    const slider = $("thickness");
    const label = $("thickness-value");
    if (S.tool === "text") {
      slider.min = "12";
      slider.max = "120";
      slider.value = String(S.textSize);
      slider.title = "Text size";
      label.textContent = `${S.textSize}px`;
    } else {
      slider.min = "2";
      slider.max = "14";
      slider.value = String(S.thickness);
      slider.title = "Line thickness";
      label.textContent = String(S.thickness);
    }
  }

  $("thickness").addEventListener("input", (event) => {
    const value = Number(event.target.value);
    if (S.tool === "text") {
      S.textSize = value;
      $("thickness-value").textContent = `${value}px`;
      if (S.editing) {
        S.editing.size = Math.round(value * S.dpr);
        const input = $("text-input");
        input.style.fontSize = `${value}px`;
        autoGrow();
      }
      return;
    }
    S.thickness = value;
    $("thickness-value").textContent = String(value);
  });
  $("thickness").addEventListener("change", () => {
    if (S.editing) $("text-input").focus({ preventScroll: true });
  });

  $("btn-undo").addEventListener("click", undo);
  $("btn-redo").addEventListener("click", redo);
  $("btn-copy").addEventListener("click", doCopy);
  $("btn-save").addEventListener("click", doSave);
  $("btn-share").addEventListener("click", doShare);
  $("btn-ocr").addEventListener("click", () => doOcr(false));
  $("btn-translate").addEventListener("click", doTranslate);
  $("btn-close").addEventListener("click", closeOverlay);
  $("panel-close").addEventListener("click", hideSidePanel);

  $("btn-copy-text").addEventListener("click", async () => {
    if (!S.ocrText) return;
    try {
      const result = await invoke("copy_text", { text: S.ocrText });
      toast(result && result.ok ? "Text copied" : "Text sent to clipboard", "ok");
    } catch (err) {
      toast(String(err), "err");
    }
  });

  $("btn-copy-translation").addEventListener("click", async () => {
    const text = $("translation-text").textContent;
    if (!text) return;
    try {
      const result = await invoke("copy_text", { text });
      toast(result && result.ok ? "Translation copied" : "Translation sent to clipboard", "ok");
    } catch (err) {
      toast(String(err), "err");
    }
  });

  $("btn-retranslate").addEventListener("click", translateCurrent);

  $("btn-language").addEventListener("click", (event) => {
    event.stopPropagation();
    if ($("lang-menu").classList.contains("hidden")) openLanguageMenu();
    else closeLanguageMenu();
  });

  document.addEventListener("click", (event) => {
    if (event.target.closest("#lang-menu") || event.target.closest("#btn-language")) return;
    closeLanguageMenu();
  });

  // Keep the menu anchored above the button when the window is resized.
  window.addEventListener("resize", () => {
    if (!$("lang-menu").classList.contains("hidden")) openLanguageMenu();
  });

  // The menu is fixed, so close it instead of letting it drift when the
  // panel body scrolls.
  document.querySelector(".side-body").addEventListener("scroll", closeLanguageMenu, { passive: true });

  $("btn-cover").addEventListener("click", () => {
    if (!S.cover) return;
    S.cover.visible = !S.cover.visible;
    $("btn-cover").textContent = S.cover.visible ? "Hide on image" : "Show on image";
    requestRender();
  });

  // --------------------------------------------------------------- keyboard
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      if (S.editing) {
        closeTextEditor(false);
        return;
      }
      if (!$("lang-menu").classList.contains("hidden")) {
        closeLanguageMenu();
        return;
      }
      if (!$("side-panel").classList.contains("hidden")) {
        hideSidePanel();
        return;
      }
      closeOverlay();
      return;
    }

    if (S.editing) return;

    const mod = event.ctrlKey || event.metaKey;
    if (mod && event.key.toLowerCase() === "z") {
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
      return;
    }
    if (mod && event.key.toLowerCase() === "y") {
      event.preventDefault();
      redo();
      return;
    }
    if (mod && event.key.toLowerCase() === "c") {
      event.preventDefault();
      doCopy();
      return;
    }
    if (mod && event.key.toLowerCase() === "s") {
      event.preventDefault();
      doSave();
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      if (mod) doTranslate();
      else doOcr(false);
      return;
    }
    if (mod) return;

    switch (event.key.toLowerCase()) {
      case "v":
        setTool("select");
        break;
      case "p":
        setTool("pen");
        break;
      case "a":
        setTool("arrow");
        break;
      case "t":
        setTool("text");
        break;
      case "o":
        doOcr(false);
        break;
      default:
        break;
    }
  });

  window.addEventListener("resize", layoutToolbar);
  window.addEventListener("focus", () => {
    S.dpr = window.devicePixelRatio || 1;
  });

  updateUndoButtons();
  boot();
})();

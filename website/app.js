/* ScreenGlass website — interactions, release info, GitHub sign-in and messages. */
(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const STATIC_HOST =
    location.protocol === "file:" || location.hostname.endsWith(".github.io");
  // On GitHub Pages the API lives on Cloudflare Workers (meta name="sg-api").
  // The local Node server serves the same API paths at the origin root.
  const API_META = document.querySelector('meta[name="sg-api"]');
  const API_BASE =
    STATIC_HOST && API_META ? String(API_META.getAttribute("content") || "").replace(/\/+$/, "") : "";
  const CAN_API = !STATIC_HOST || Boolean(API_BASE);
  const TOKEN_KEY = "sg_token";
  const getToken = () => {
    try {
      return localStorage.getItem(TOKEN_KEY) || "";
    } catch (_) {
      return "";
    }
  };
  const setToken = (token) => {
    try {
      if (token) localStorage.setItem(TOKEN_KEY, token);
      else localStorage.removeItem(TOKEN_KEY);
    } catch (_) {
      /* ignore storage errors */
    }
  };
  const api = async (path, options = {}) => {
    const headers = { ...(options.headers || {}) };
    if (options.body) headers["Content-Type"] = "application/json";
    if (API_BASE) {
      const token = getToken();
      if (token) headers.Authorization = `Bearer ${token}`;
    }
    const res = await fetch(`${API_BASE}${path}`, {
      credentials: API_BASE ? "omit" : "same-origin",
      ...options,
      headers,
      body: options.body ? JSON.stringify(options.body) : undefined,
    });
    let data = null;
    try {
      data = await res.json();
    } catch (_) {
      data = null;
    }
    if (!res.ok) {
      const error = new Error((data && data.error) || `Request failed (${res.status})`);
      error.status = res.status;
      throw error;
    }
    return data;
  };

  /* ------------------------------------------------------------- toasts */
  function toast(message, kind = "") {
    const host = $("toasts");
    if (!host) return;
    // Never stack identical toasts when a button is clicked several times.
    if (Array.from(host.children).some((node) => node.textContent === message && !node.classList.contains("out"))) {
      return;
    }
    const el = document.createElement("div");
    el.className = `toast ${kind}`.trim();
    el.textContent = message;
    host.appendChild(el);
    setTimeout(() => {
      el.classList.add("out");
      setTimeout(() => el.remove(), 300);
    }, 3600);
  }

  /* -------------------------------------------------------------- shell */
  $("year").textContent = String(new Date().getFullYear());

  /* Buttery smooth page scrolling (works even when the OS disables animations). */
  let scrollRaf = null;
  function cancelSmoothScroll() {
    if (scrollRaf) {
      cancelAnimationFrame(scrollRaf);
      scrollRaf = null;
      document.documentElement.style.scrollBehavior = "";
    }
  }
  function smoothScrollTo(targetY) {
    cancelSmoothScroll();
    const startY = window.scrollY;
    const maxY = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
    const endY = Math.max(0, Math.min(maxY, targetY));
    const distance = endY - startY;
    if (Math.abs(distance) < 2) return;
    const duration = Math.min(1100, Math.max(500, Math.abs(distance) * 0.55));
    const started = performance.now();
    const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
    document.documentElement.style.scrollBehavior = "auto";
    const step = (now) => {
      const p = Math.min(1, (now - started) / duration);
      window.scrollTo(0, startY + distance * ease(p));
      if (p < 1) {
        scrollRaf = requestAnimationFrame(step);
      } else {
        scrollRaf = null;
        document.documentElement.style.scrollBehavior = "";
      }
    };
    scrollRaf = requestAnimationFrame(step);
  }
  // Stop the animation as soon as the visitor scrolls by hand.
  ["wheel", "touchstart"].forEach((type) =>
    window.addEventListener(type, cancelSmoothScroll, { passive: true })
  );

  const nav = $("nav");
  const navToggle = $("nav-toggle");
  const closeNav = () => {
    nav.classList.remove("open");
    navToggle.setAttribute("aria-expanded", "false");
  };
  navToggle.addEventListener("click", () => {
    const open = !nav.classList.contains("open");
    nav.classList.toggle("open", open);
    navToggle.setAttribute("aria-expanded", String(open));
  });

  document.addEventListener("click", (event) => {
    const link = event.target.closest('a[href^="#"]');
    if (!link) return;
    const hash = link.getAttribute("href");
    if (!hash || hash.length < 2) return;
    const target = document.getElementById(hash.slice(1));
    if (!target) return;
    event.preventDefault();
    closeNav();
    const offset = nav.getBoundingClientRect().height + 24;
    smoothScrollTo(target.getBoundingClientRect().top + window.scrollY - offset);
    history.replaceState(null, "", hash);
  });

  const tabs = Array.from(document.querySelectorAll(".tabs a[data-tab]"));
  const tabTargets = tabs
    .map((a) => document.getElementById(a.dataset.tab))
    .filter(Boolean);
  tabs.forEach((a) => a.addEventListener("click", closeNav));

  const onScroll = () => {
    nav.classList.toggle("scrolled", window.scrollY > 12);
    const probe = window.scrollY + window.innerHeight * 0.32;
    let current = tabTargets[0];
    for (const target of tabTargets) {
      if (target.offsetTop <= probe) current = target;
    }
    const atBottom = window.innerHeight + window.scrollY >= document.body.scrollHeight - 4;
    if (atBottom) current = tabTargets[tabTargets.length - 1];
    if (current) {
      tabs.forEach((a) => a.classList.toggle("active", a.dataset.tab === current.id));
    }
  };
  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("resize", () => {
    if (window.innerWidth > 900) closeNav();
    onScroll();
  });
  onScroll();

  /* --------------------------------------------------------- reveal / tilt */
  document.querySelectorAll(".reveal[data-delay]").forEach((el) => {
    el.style.setProperty("--reveal-delay", el.dataset.delay);
  });
  const revealObserver = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("visible");
          revealObserver.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.12, rootMargin: "0px 0px -6% 0px" }
  );
  document.querySelectorAll(".reveal").forEach((el) => revealObserver.observe(el));

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!reduceMotion) {
    document.querySelectorAll("[data-tilt]").forEach((el) => {
      const max = 7;
      el.addEventListener("pointermove", (event) => {
        const rect = el.getBoundingClientRect();
        const px = (event.clientX - rect.left) / rect.width - 0.5;
        const py = (event.clientY - rect.top) / rect.height - 0.5;
        el.style.transform = `perspective(900px) rotateX(${(-py * max).toFixed(2)}deg) rotateY(${(px * max).toFixed(2)}deg) translateY(-2px)`;
      });
      el.addEventListener("pointerleave", () => {
        el.style.transform = "";
      });
    });
  }

  /* ---------------------------------------------------- screenshots carousel */
  const showcase = $("showcase");
  let lastCarouselDrag = 0;
  if (showcase) {
    const track = $("showcase-track");
    const slides = Array.from(track.children);
    const total = slides.length;
    const dotsHost = $("showcase-dots");
    const titleEl = $("showcase-title");
    const textEl = $("showcase-text");
    const counterEl = $("showcase-counter");
    const textWrap = $("showcase-text-wrap");
    let current = 0;
    let switching = null;
    let wheelLock = 0;
    let drag = null;

    const trackTransform = (offset = 0) =>
      offset ? `translateX(calc(-${current * 100}% + ${offset}px))` : `translateX(-${current * 100}%)`;

    slides.forEach((slide, i) => {
      const data = slide.querySelector(".showcase-data");
      const label = data && data.querySelector("b") ? data.querySelector("b").textContent : `Screenshot ${i + 1}`;
      const dot = document.createElement("button");
      dot.type = "button";
      dot.className = "showcase-dot";
      dot.setAttribute("role", "tab");
      dot.setAttribute("aria-label", label);
      dot.addEventListener("click", () => goTo(i));
      dotsHost.appendChild(dot);
    });
    const dots = Array.from(dotsHost.children);

    function applyCaption() {
      const data = slides[current].querySelector(".showcase-data");
      titleEl.textContent = data && data.querySelector("b") ? data.querySelector("b").textContent : "";
      textEl.textContent = data && data.querySelector("span") ? data.querySelector("span").textContent : "";
      textWrap.classList.remove("switching");
    }

    function goTo(next, { instant = false } = {}) {
      const target = ((next % total) + total) % total;
      if (target === current && !instant) return;
      current = target;
      if (instant) {
        track.style.transition = "none";
        track.style.transform = trackTransform();
        void track.offsetHeight;
        track.style.transition = "";
      } else {
        track.style.transform = trackTransform();
      }
      dots.forEach((dot, i) => {
        dot.classList.toggle("active", i === current);
        dot.setAttribute("aria-selected", String(i === current));
      });
      slides.forEach((slide, i) => slide.classList.toggle("active", i === current));
      counterEl.textContent = `${current + 1} / ${total}`;
      if (instant) {
        applyCaption();
        return;
      }
      // Caption fades out, swaps while hidden, then slides back in.
      textWrap.classList.add("switching");
      clearTimeout(switching);
      switching = setTimeout(applyCaption, 220);
    }

    $("showcase-next").addEventListener("click", () => goTo(current + 1));
    $("showcase-prev").addEventListener("click", () => goTo(current - 1));
    goTo(0, { instant: true });

    // Mouse wheel over the carousel flips slides, then lets the page scroll
    // continue naturally before the first and after the last slide.
    showcase.addEventListener(
      "wheel",
      (event) => {
        const raw = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
        if (Math.abs(raw) < 4) return;
        const dir = raw > 0 ? 1 : -1;
        const rect = showcase.getBoundingClientRect();
        const viewH = window.innerHeight;
        const visible = Math.min(rect.bottom, viewH) - Math.max(rect.top, 0);
        if (visible < Math.min(rect.height * 0.45, viewH * 0.35)) return;
        if ((current === 0 && dir < 0) || (current === total - 1 && dir > 0)) return;
        event.preventDefault();
        const now = performance.now();
        if (now < wheelLock) return;
        wheelLock = now + 950;
        goTo(current + dir);
      },
      { passive: false }
    );

    // Touch / mouse drag to swipe, following the finger/cursor in real time.
    const stage = showcase.querySelector(".showcase-stage");
    stage.addEventListener("pointerdown", (event) => {
      if (event.target.closest(".showcase-arrow")) return;
      if (event.pointerType === "mouse" && event.button !== 0) return;
      drag = { id: event.pointerId, x: event.clientX, y: event.clientY, dx: 0, dy: 0, active: false };
    });
    stage.addEventListener("pointermove", (event) => {
      if (!drag || drag.id !== event.pointerId) return;
      const dx = event.clientX - drag.x;
      const dy = event.clientY - drag.y;
      if (!drag.active) {
        if (Math.abs(dx) > 8 && Math.abs(dx) > Math.abs(dy)) {
          drag.active = true;
          track.style.transition = "none";
          try {
            stage.setPointerCapture(event.pointerId);
          } catch (_) {
            /* ignore */
          }
        } else {
          return;
        }
      }
      drag.dx = dx;
      drag.dy = dy;
      track.style.transform = trackTransform(dx * 0.92);
    });
    const finishDrag = (event, cancelled) => {
      if (!drag || drag.id !== event.pointerId) return;
      const d = drag;
      drag = null;
      track.style.transition = "";
      if (!d.active) return;
      lastCarouselDrag = performance.now();
      if (!cancelled && Math.abs(d.dx) > 46 && Math.abs(d.dx) > Math.abs(d.dy)) {
        goTo(current + (d.dx < 0 ? 1 : -1));
      } else {
        track.style.transform = trackTransform();
      }
    };
    stage.addEventListener("pointerup", (event) => finishDrag(event, false));
    stage.addEventListener("pointercancel", (event) => finishDrag(event, true));

    // Keyboard arrows while the carousel is on screen.
    document.addEventListener("keydown", (event) => {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      if (event.target.closest("input, textarea, select")) return;
      const rect = showcase.getBoundingClientRect();
      const viewH = window.innerHeight;
      const visible = Math.min(rect.bottom, viewH) - Math.max(rect.top, 0);
      if (visible < Math.min(rect.height * 0.45, viewH * 0.35)) return;
      event.preventDefault();
      goTo(current + (event.key === "ArrowRight" ? 1 : -1));
    });
  }

  /* ------------------------------------------------------------- lightbox */
  const lightbox = $("lightbox");
  const lightboxImg = $("lightbox-img");
  const closeLightbox = () => lightbox.classList.add("hidden");
  document.querySelectorAll(".showcase-slide img").forEach((img) => {
    img.addEventListener("click", () => {
      if (performance.now() - lastCarouselDrag < 250) return;
      lightboxImg.src = img.currentSrc || img.src;
      lightboxImg.alt = img.alt || "";
      lightbox.classList.remove("hidden");
    });
  });
  $("lightbox-close").addEventListener("click", closeLightbox);
  lightbox.addEventListener("click", (event) => {
    if (event.target === lightbox) closeLightbox();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") closeLightbox();
  });

  /* ------------------------------------------------------------------ faq */
  const faqItems = Array.from(document.querySelectorAll(".faq-item"));
  faqItems.forEach((item) => {
    item.addEventListener("toggle", () => {
      if (!item.open) return;
      faqItems.forEach((other) => {
        if (other !== item) other.open = false;
      });
    });
  });

  /* -------------------------------------------------------------- release */
  const FALLBACK_HASH =
    "3e451294a0449b5cdef0d308a3b3e7d41d62ef13e89a9fb3272afd432d420b45";

  function assetByName(assets, pattern) {
    return (assets || []).find((a) => pattern.test(a.name));
  }

  async function loadRelease() {
    if (!CAN_API) return;
    try {
      const rel = await api("/api/release");
      if (!rel || !rel.version) return;
      const version = `v${rel.version}`;
      $("hero-version").textContent = version;
      $("release-version").textContent = version;

      const assets = rel.assets || [];
      const setLink = (id, asset, fallbackUrl) => {
        const el = $(id);
        if (!el) return;
        if (asset && asset.url) el.href = asset.url;
        else if (fallbackUrl) el.href = fallbackUrl;
      };
      const latest = `https://github.com/mreclick/ScreenGlass/releases/latest`;
      const dl = `https://github.com/mreclick/ScreenGlass/releases/download/${rel.tag || version}`;
      setLink("hero-windows", assetByName(assets, /Windows.*Setup\.exe$/i), latest);
      setLink("dl-win-setup", assetByName(assets, /Windows.*Setup\.exe$/i), latest);
      setLink("dl-win-portable", assetByName(assets, /Windows.*Portable\.zip$/i), latest);
      setLink("dl-mac-arm", assetByName(assets, /macOS-arm64.*\.dmg$/i), latest);
      setLink("dl-mac-intel", assetByName(assets, /macOS-x86_64.*\.dmg$/i), latest);
      setLink("dl-linux-appimage", assetByName(assets, /Linux.*\.AppImage$/i), latest);
      setLink("dl-linux-deb", assetByName(assets, /Linux.*\.deb$/i), latest);
      setLink("dl-linux-rpm", assetByName(assets, /Linux.*\.rpm$/i), latest);

      const sums = $("checksum-link");
      if (sums) sums.href = `${dl}/SHA256SUMS.txt`;

      const hash = rel.windowsHash || FALLBACK_HASH;
      $("vt-hash").textContent = hash;
      $("vt-link").href = `https://www.virustotal.com/gui/file/${encodeURIComponent(hash)}`;
    } catch (_) {
      /* keep the built-in fallback links and hash */
    }
  }
  loadRelease();

  $("btn-copy-hash").addEventListener("click", async () => {
    const hash = $("vt-hash").textContent.trim();
    try {
      await navigator.clipboard.writeText(hash);
      toast("SHA-256 copied to clipboard", "ok");
      const btn = $("btn-copy-hash");
      const old = btn.textContent;
      btn.textContent = "Copied";
      setTimeout(() => (btn.textContent = old), 1600);
    } catch (_) {
      toast("Could not copy — select the hash manually", "err");
    }
  });

  /* --------------------------------------------------------- auth + contact */
  const state = {
    owner: "mreclick",
    user: null,
    config: { oauth: false, devLogin: true },
    messages: [],
    staticSite: false,
  };
  let pollTimer = null;

  const userMenu = $("user-menu");
  const closeUserMenu = () => {
    userMenu.classList.add("hidden");
    $("user-btn").setAttribute("aria-expanded", "false");
  };
  $("user-btn").addEventListener("click", (event) => {
    event.stopPropagation();
    const open = userMenu.classList.contains("hidden");
    userMenu.classList.toggle("hidden", !open);
    $("user-btn").setAttribute("aria-expanded", String(open));
  });
  document.addEventListener("click", (event) => {
    if (!userMenu.classList.contains("hidden") && !event.target.closest("#user-chip")) {
      closeUserMenu();
    }
    if (event.target.closest("#user-menu a")) closeUserMenu();
  });

  function startGithubSignIn() {
    if (state.staticSite) {
      // GitHub Pages has no OAuth backend: take the visitor to the Contact
      // card where the note explains where sign-in is available.
      toast("GitHub sign-in requires the Node server deployment — not available on static github.io", "");
      const contact = $("contact");
      if (contact) {
        const offset = $("nav").getBoundingClientRect().height + 24;
        smoothScrollTo(contact.getBoundingClientRect().top + window.scrollY - offset);
      }
      return;
    }
    if (!state.config.oauth) {
      if (API_BASE) {
        toast("GitHub sign-in is not configured on the API yet", "err");
        return;
      }
      const dev = $("dev-login");
      dev.classList.remove("hidden");
      $("auth-hint").textContent =
        "GitHub OAuth is not configured on this server yet — use the local preview sign-in below.";
      $("dev-login-name").focus();
      return;
    }
    if (API_BASE) {
      const bytes = crypto.getRandomValues(new Uint8Array(16));
      const clientState = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
      try {
        sessionStorage.setItem("sg_oauth_state", clientState);
      } catch (_) {
        /* ignore */
      }
      const returnTo = location.origin + location.pathname;
      window.location.href = `${API_BASE}/api/auth/github?return_to=${encodeURIComponent(returnTo)}&state=${encodeURIComponent(clientState)}`;
      return;
    }
    window.location.href = "api/auth/github";
  }
  $("btn-signin").addEventListener("click", startGithubSignIn);
  $("btn-signin-contact").addEventListener("click", startGithubSignIn);

  $("btn-dev-login").addEventListener("click", devSignIn);
  $("dev-login-name").addEventListener("keydown", (event) => {
    if (event.key === "Enter") devSignIn();
  });
  async function devSignIn() {
    const login = $("dev-login-name").value.trim();
    if (!login) {
      toast("Enter a GitHub login first", "err");
      return;
    }
    try {
      await api("/api/auth/dev", { method: "POST", body: { login } });
      await boot();
      toast(`Signed in as @${login}`, "ok");
    } catch (error) {
      toast(error.message, "err");
    }
  }

  $("btn-signout").addEventListener("click", async () => {
    try {
      await api("/api/auth/logout", { method: "POST", body: {} });
    } catch (_) {
      /* ignore */
    }
    setToken("");
    state.user = null;
    state.messages = [];
    if (pollTimer) clearInterval(pollTimer);
    renderAuth();
    renderMessages();
    renderInbox();
    toast("Signed out");
  });

  function renderAuth() {
    const { user, owner } = state;
    const chip = $("user-chip");
    const signIn = $("btn-signin");
    if (user) {
      chip.classList.remove("hidden");
      signIn.classList.add("hidden");
      $("user-avatar").src = user.avatar || "assets/avatar.png";
      $("user-avatar").alt = `@${user.login}`;
      $("user-login").textContent = `@${user.login}`;
      const isOwner = user.role === "owner";
      $("user-role").textContent = isOwner ? "Owner · mreclick" : `Signed in as @${user.login}`;
      $("user-role").classList.toggle("owner", isOwner);
      $("user-inbox-link").classList.toggle("hidden", !isOwner);
      $("user-inbox-link").textContent = isOwner ? "Inbox" : "Messages";

      $("contact-guest").classList.add("hidden");
      $("contact-user").classList.remove("hidden");
      $("contact-login").textContent = `@${user.login}`;
      $("contact-user-title").textContent = isOwner ? "Owner inbox" : "Write a message";

      const pill = $("owner-pill");
      pill.classList.remove("hidden");
      pill.textContent = isOwner ? "owner" : "member";
      pill.classList.toggle("user", !isOwner);

      const inbox = $("inbox-card");
      inbox.classList.toggle("hidden", !isOwner);
      $("contact-form-card").classList.toggle("inbox-mode", isOwner);
      document.querySelector(".contact-grid").classList.toggle("has-inbox", isOwner);
      // The owner reads incoming messages in the Inbox; everyone else writes.
      $("message-form").classList.toggle("hidden", isOwner);
      if (isOwner && !pollTimer) {
        pollTimer = setInterval(() => {
          if (!document.hidden) loadMessages(true);
        }, 20000);
      }
    } else {
      chip.classList.add("hidden");
      signIn.classList.remove("hidden");
      $("contact-guest").classList.remove("hidden");
      $("contact-user").classList.add("hidden");
      $("inbox-card").classList.add("hidden");
      document.querySelector(".contact-grid").classList.remove("has-inbox");
      const hostedStatic = Boolean(API_BASE);
      $("dev-login").classList.toggle("hidden", state.staticSite || hostedStatic || !state.config.devLogin);
      $("auth-hint").classList.toggle("static-note", state.staticSite);
      $("auth-hint").textContent = state.staticSite
        ? "This static GitHub Pages copy has no API configured, so sign-in and private messages are unavailable."
        : state.config.oauth
          ? ""
          : hostedStatic
            ? "GitHub sign-in is not configured yet on the API."
            : "This preview server has no GitHub OAuth app configured, so the local sign-in below is enabled for testing.";
      if (pollTimer) {
        clearInterval(pollTimer);
        pollTimer = null;
      }
    }
    updateUnreadBadge();
  }

  function formatTime(iso) {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return "";
    return date.toLocaleString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function updateUnreadBadge() {
    const isOwner = state.user && state.user.role === "owner";
    const unread = isOwner ? state.messages.filter((m) => !m.read && m.from.login !== state.user.login).length : 0;
    const badge = $("unread-badge");
    badge.classList.toggle("hidden", unread === 0);
    badge.textContent = unread > 99 ? "99+" : String(unread);
    const pill = $("inbox-unread");
    if (pill) {
      pill.textContent = unread ? `${unread} unread` : "All read";
      pill.classList.toggle("has", unread > 0);
    }
  }

  function renderMessages() {
    const host = $("my-messages");
    host.innerHTML = "";
    if (!state.user) return;
    const isOwner = state.user.role === "owner";
    const mine = state.messages.filter((m) => !isOwner || m.from.login === state.user.login);
    if (isOwner && !mine.length) {
      host.appendChild(
        el(
          "p",
          "empty-note",
          "You are signed in as the site owner. Messages from other users appear in the Inbox."
        )
      );
      return;
    }
    if (!mine.length) {
      host.appendChild(el("p", "empty-note", "You have not sent any messages yet."));
      return;
    }
    mine
      .slice()
      .reverse()
      .forEach((msg) => {
        const card = el("article", "my-message");
        const head = el("header");
        head.appendChild(el("b", "", msg.subject || "No subject"));
        head.appendChild(el("time", "", formatTime(msg.createdAt)));
        card.appendChild(head);
        card.appendChild(el("p", "", msg.body));
        if (!isOwner) {
          card.appendChild(
            el("span", `status-tag${msg.read ? " read" : ""}`, msg.read ? "Read by mreclick" : "Sent · unread")
          );
        }
        host.appendChild(card);
      });
  }

  function renderInbox() {
    const list = $("inbox-list");
    if (!list) return;
    list.innerHTML = "";
    if (!state.user || state.user.role !== "owner") return;
    if (!state.messages.length) {
      const empty = el("p", "empty-note", "No messages yet. When someone writes from the Contact tab it appears here.");
      list.appendChild(empty);
      return;
    }
    const ordered = state.messages.slice().reverse();
    ordered.forEach((msg) => {
      const card = el("article", `inbox-msg${msg.read ? "" : " unread"}`);
      const head = el("header");
      const avatar = document.createElement("img");
      avatar.src = msg.from.avatar || "assets/avatar.png";
      avatar.alt = "";
      avatar.width = 26;
      avatar.height = 26;
      head.appendChild(avatar);
      head.appendChild(el("b", "", `@${msg.from.login}`));
      const link = el("a", "", "GitHub ↗");
      link.href = `https://github.com/${encodeURIComponent(msg.from.login)}`;
      link.target = "_blank";
      link.rel = "noopener";
      head.appendChild(link);
      head.appendChild(el("time", "", formatTime(msg.createdAt)));
      card.appendChild(head);
      if (msg.subject) card.appendChild(el("p", "inbox-subject", msg.subject));
      card.appendChild(el("p", "inbox-body", msg.body));

      const footer = el("footer");
      if (!msg.read) {
        const btn = el("button", "btn small ghost", "Mark read");
        btn.type = "button";
        btn.addEventListener("click", async () => {
          try {
            await api("/api/messages/read", { method: "POST", body: { id: msg.id } });
            msg.read = true;
            renderInbox();
            renderMessages();
            updateUnreadBadge();
          } catch (error) {
            toast(error.message, "err");
          }
        });
        footer.appendChild(btn);
      }
      card.appendChild(footer);
      list.appendChild(card);
    });
  }

  async function loadMessages(silent = false) {
    if (!state.user) return;
    try {
      const data = await api("/api/messages");
      state.messages = Array.isArray(data.messages) ? data.messages : [];
      renderMessages();
      renderInbox();
      updateUnreadBadge();
    } catch (error) {
      if (!silent) toast(error.message, "err");
    }
  }

  const bodyInput = $("msg-body");
  bodyInput.addEventListener("input", () => {
    $("msg-count").textContent = `${bodyInput.value.length} / 4000`;
  });

  $("message-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    const body = bodyInput.value.trim();
    const subject = $("msg-subject").value.trim();
    if (!body) {
      toast("Write a message first", "err");
      return;
    }
    const btn = $("btn-send-message");
    btn.disabled = true;
    try {
      const data = await api("/api/messages", { method: "POST", body: { subject, body } });
      $("msg-subject").value = "";
      bodyInput.value = "";
      $("msg-count").textContent = "0 / 4000";
      populateFromServer(data.messages);
      state.messages = data.messages || state.messages;
      renderMessages();
      renderInbox();
      updateUnreadBadge();
      toast("Message sent to mreclick", "ok");
    } catch (error) {
      toast(error.message, "err");
    } finally {
      btn.disabled = false;
    }
  });

  function populateFromServer(messages) {
    if (Array.isArray(messages)) {
      state.messages = messages;
    }
  }

  $("btn-mark-read").addEventListener("click", async () => {
    try {
      const data = await api("/api/messages/read", { method: "POST", body: {} });
      state.messages = data.messages || [];
      renderInbox();
      renderMessages();
      updateUnreadBadge();
      toast("Inbox marked as read", "ok");
    } catch (error) {
      toast(error.message, "err");
    }
  });

  $("btn-inbox-refresh").addEventListener("click", () => loadMessages(false));

  // Smooth scroll for the "Inbox" item in the user menu.
  $("user-inbox-link").addEventListener("click", () => closeUserMenu());

  async function boot() {
    if (!CAN_API) {
      // Static GitHub Pages without an API configured: keep the site usable
      // and never offer a fake login.
      state.staticSite = true;
      state.config = { oauth: false, devLogin: false };
    } else {
      try {
        const cfg = await api("/api/config");
        if (!cfg || typeof cfg !== "object" || typeof cfg.devLogin !== "boolean") throw new Error("not the app server");
        state.config = cfg;
        state.staticSite = false;
      } catch (_) {
        state.staticSite = true;
        state.config = { oauth: false, devLogin: false };
      }
    }
    try {
      if (state.staticSite) throw new Error("static");
      const me = await api("/api/me");
      state.owner = me.owner || "mreclick";
      state.user = me.user || null;
    } catch (error) {
      state.user = null;
      if (API_BASE && error && error.status === 401) setToken("");
    }
    renderAuth();
    if (state.user) await loadMessages(true);
    else {
      renderMessages();
      renderInbox();
    }
  }

  // Handle the OAuth redirect result before booting so a Worker token is
  // already stored (and sent as Authorization) when /api/me is requested.
  const params = new URLSearchParams(window.location.search);
  let afterAuth = null;
  if (params.has("auth")) {
    const result = params.get("auth");
    const stateParam = params.get("state") || "";
    const tokenParam = params.get("token") || "";
    if (result === "ok") {
      if (API_BASE) {
        let expected = "";
        try {
          expected = sessionStorage.getItem("sg_oauth_state") || "";
        } catch (_) {
          /* ignore */
        }
        if (tokenParam && expected && stateParam === expected) {
          setToken(tokenParam);
          afterAuth = { kind: "ok", message: "Signed in with GitHub" };
        } else {
          afterAuth = { kind: "err", message: "GitHub sign-in failed: state verification failed, try again" };
        }
        try {
          sessionStorage.removeItem("sg_oauth_state");
        } catch (_) {
          /* ignore */
        }
      } else {
        afterAuth = { kind: "ok", message: "Signed in with GitHub" };
      }
    } else if (result === "error") {
      afterAuth = { kind: "err", message: `GitHub sign-in failed: ${params.get("reason") || "unknown error"}` };
      try {
        sessionStorage.removeItem("sg_oauth_state");
      } catch (_) {
        /* ignore */
      }
    }
    if (afterAuth) {
      params.delete("auth");
      params.delete("reason");
      params.delete("token");
      params.delete("state");
      const query = params.toString();
      const clean = window.location.pathname + (query ? `?${query}` : "") + "#contact";
      window.history.replaceState(null, "", clean);
      setTimeout(() => {
        const contact = $("contact");
        if (contact) {
          const offset = $("nav").getBoundingClientRect().height + 24;
          smoothScrollTo(contact.getBoundingClientRect().top + window.scrollY - offset);
        }
      }, 80);
    }
  }

  boot().then(() => {
    if (afterAuth) toast(afterAuth.message, afterAuth.kind);
  });
})();

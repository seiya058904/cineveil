/* Cineveil Reusable Accessible UI Components (v0.3.0)
 * Strictly safe DOM APIs (zero HTML-string injection / zero external dependencies).
 * Provides: svgIcon, createSelect, createSegmented, createSwitch, createSlider,
 * PopoverManager, ContextMenu, TooltipManager, FocusTrap.
 */
(function () {
  "use strict";

  const SVG_NS = "http://www.w3.org/2000/svg";

  function svgEl(tag, attrs) {
    const node = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        node.setAttribute(k, String(v));
      }
    }
    return node;
  }

  const ICON_DEFS = {
    close: [["path", { d: "M6 6l12 12M18 6L6 18" }]],
    check: [["path", { d: "M5 13l4.2 4.2L19 7.5" }]],
    chevronDown: [["path", { d: "M6 9l6 6 6-6" }]],
    chevronRight: [["path", { d: "M9 6l6 6-6 6" }]],
    chevronLeft: [["path", { d: "M15 18l-6-6 6-6" }]],
    play: [["path", { d: "M8 5.2v13.6L19 12 8 5.2z", fill: "currentColor", stroke: "none" }]],
    pause: [
      ["rect", { x: 6.5, y: 5, width: 4, height: 14, rx: 1.2, fill: "currentColor", stroke: "none" }],
      ["rect", { x: 13.5, y: 5, width: 4, height: 14, rx: 1.2, fill: "currentColor", stroke: "none" }],
    ],
    prev: [["path", { d: "M6 6h2v12H6zm3.5 6l8.5 6V6z", fill: "currentColor", stroke: "none" }]],
    next: [["path", { d: "M16 6h2v12h-2zM6 18l8.5-6L6 6z", fill: "currentColor", stroke: "none" }]],
    volumeHigh: [
      ["path", { d: "M11 5L6 9H2v6h4l5 4V5z" }],
      ["path", { d: "M15.5 8.5a5 5 0 0 1 0 7" }],
      ["path", { d: "M18.5 5.5a9 9 0 0 1 0 13" }],
    ],
    volumeLow: [
      ["path", { d: "M11 5L6 9H2v6h4l5 4V5z" }],
      ["path", { d: "M15.5 8.5a5 5 0 0 1 0 7" }],
    ],
    volumeMute: [
      ["path", { d: "M11 5L6 9H2v6h4l5 4V5z" }],
      ["path", { d: "M22 9l-6 6M16 9l6 6" }],
    ],
    folder: [["path", { d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" }]],
    file: [
      ["path", { d: "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8l-5-5z" }],
      ["path", { d: "M14 3v5h5" }],
    ],
    link: [
      ["path", { d: "M10 13a5 5 0 0 0 7.07 0l2.12-2.12a5 5 0 0 0-7.07-7.07L10.7 5.2" }],
      ["path", { d: "M14 11a5 5 0 0 0-7.07 0L4.8 13.12a5 5 0 0 0 7.07 7.07l1.4-1.4" }],
    ],
    subtitles: [
      ["rect", { x: 3, y: 5, width: 18, height: 14, rx: 2.5 }],
      ["path", { d: "M7 13h4M13 13h4M7 16h6" }],
    ],
    audio: [["path", { d: "M4 12v0M8 8v8M12 5v14M16 9v6M20 12v0" }]],
    queue: [["path", { d: "M4 7h16M4 12h16M4 17h10" }]],
    pip: [
      ["rect", { x: 3, y: 4, width: 18, height: 15, rx: 2 }],
      ["rect", { x: 12, y: 11, width: 7, height: 5, rx: 1, fill: "currentColor", stroke: "none" }],
    ],
    more: [
      ["circle", { cx: 6, cy: 12, r: 1.6, fill: "currentColor", stroke: "none" }],
      ["circle", { cx: 12, cy: 12, r: 1.6, fill: "currentColor", stroke: "none" }],
      ["circle", { cx: 18, cy: 12, r: 1.6, fill: "currentColor", stroke: "none" }],
    ],
    fullscreenEnter: [["path", { d: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" }]],
    fullscreenExit: [["path", { d: "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" }]],
    settings: [
      ["circle", { cx: 12, cy: 12, r: 3 }],
      ["path", { d: "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.08a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.08a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" }],
    ],
    info: [
      ["circle", { cx: 12, cy: 12, r: 9 }],
      ["path", { d: "M12 16v-4M12 8h.01" }],
    ],
    camera: [
      ["path", { d: "M4 8h3l2-2h6l2 2h3a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 20 20H4a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 4 8z" }],
      ["circle", { cx: 12, cy: 13.5, r: 3.2 }],
    ],
    aspect: [
      ["rect", { x: 3, y: 5, width: 18, height: 14, rx: 2 }],
      ["path", { d: "M7 9h3M7 9v3M17 15h-3M17 15v-3" }],
    ],
    chapters: [
      ["path", { d: "M5 6h14M5 12h14M5 18h10" }],
      ["circle", { cx: 18.5, cy: 18, r: 1.3, fill: "currentColor", stroke: "none" }],
    ],
    keyboard: [
      ["rect", { x: 2.5, y: 5.5, width: 19, height: 13, rx: 2.5 }],
      ["path", { d: "M6.5 9.5h.01M10 9.5h.01M13.5 9.5h.01M17 9.5h.01M8 14.5h8" }],
    ],
    trash: [
      ["path", { d: "M4 7h16M9 7V4.5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1V7M6 7l1 12.5a1.5 1.5 0 0 0 1.5 1.5h7a1.5 1.5 0 0 0 1.5-1.5L18 7" }],
    ],
    edit: [["path", { d: "M16.5 4.5l3 3L8 19H5v-3L16.5 4.5z" }]],
    arrowUp: [["path", { d: "M12 18V6M6.5 11.5L12 6l5.5 5.5" }]],
    arrowDown: [["path", { d: "M12 6v12M6.5 12.5L12 18l5.5-5.5" }]],
    search: [
      ["circle", { cx: 11, cy: 11, r: 7 }],
      ["path", { d: "M20 20l-3.5-3.5" }],
    ],
    film: [
      ["rect", { x: 3, y: 4, width: 18, height: 16, rx: 2.2 }],
      ["path", { d: "M7 4v16M17 4v16M3 9h4M3 15h4M17 9h4M17 15h4" }],
    ],
    music: [
      ["path", { d: "M9 18V6l11-2v12" }],
      ["circle", { cx: 6.5, cy: 18, r: 2.5 }],
      ["circle", { cx: 17.5, cy: 16, r: 2.5 }],
    ],
    playlist: [
      ["path", { d: "M4 6h12M4 12h12M4 18h8" }],
      ["path", { d: "M17 14l4 2.5-4 2.5V14z", fill: "currentColor", stroke: "none" }],
    ],
    alert: [
      ["circle", { cx: 12, cy: 12, r: 9 }],
      ["path", { d: "M12 8v5M12 16h.01" }],
    ],
    refresh: [
      ["path", { d: "M20 12a8 8 0 1 1-2.3-5.6L20 9" }],
      ["path", { d: "M20 4v5h-5" }],
    ],
    copy: [
      ["rect", { x: 9, y: 9, width: 11, height: 11, rx: 2 }],
      ["path", { d: "M5 15H4a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 4 3h9a1.5 1.5 0 0 1 1.5 1.5V6" }],
    ],
    external: [
      ["path", { d: "M14 4h6v6M10 14L20 4" }],
      ["path", { d: "M18 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h5" }],
    ],
    shuffle: [
      ["path", { d: "M16 4h4v4M4 19l5.5-5.5M20 4l-6 6M4 5l16 14M16 20h4v-4" }],
    ],
    repeat: [
      ["path", { d: "M17 3l3 3-3 3" }],
      ["path", { d: "M4 11V9a3 3 0 0 1 3-3h13" }],
      ["path", { d: "M7 21l-3-3 3-3" }],
      ["path", { d: "M20 13v2a3 3 0 0 1-3 3H4" }],
    ],
    plus: [["path", { d: "M12 5v14M5 12h14" }]],
  };

  function svgIcon(name, className) {
    const svg = svgEl("svg", {
      viewBox: "0 0 24 24",
      fill: "none",
      stroke: "currentColor",
      "stroke-width": "1.85",
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
      "aria-hidden": "true",
    });
    if (className) svg.setAttribute("class", className);
    const shapes = ICON_DEFS[name] || ICON_DEFS.info;
    for (const [tag, attrs] of shapes) {
      svg.appendChild(svgEl(tag, attrs));
    }
    return svg;
  }

  // ---- Focus Trap Manager ----

  const FocusTrap = (function () {
    let activeContainer = null;
    let returnTarget = null;

    function getFocusable(root) {
      return Array.from(
        root.querySelectorAll(
          'button:not([disabled]), [href], input:not([disabled]), [tabindex]:not([tabindex="-1"])'
        )
      ).filter((el) => el.offsetParent !== null && !el.closest(".hidden") && !el.closest(".is-closed"));
    }

    document.addEventListener("keydown", (e) => {
      if (!activeContainer || e.key !== "Tab") return;
      const items = getFocusable(activeContainer);
      if (items.length === 0) return;
      const first = items[0];
      const last = items[items.length - 1];
      if (e.shiftKey) {
        if (document.activeElement === first || !activeContainer.contains(document.activeElement)) {
          e.preventDefault();
          last.focus();
        }
      } else if (document.activeElement === last || !activeContainer.contains(document.activeElement)) {
        e.preventDefault();
        first.focus();
      }
    });

    return {
      activate(container, prevEl) {
        if (activeContainer !== container) {
          returnTarget = prevEl || document.activeElement;
        }
        activeContainer = container;
      },
      deactivate() {
        const prev = returnTarget;
        activeContainer = null;
        returnTarget = null;
        if (prev && prev.isConnected && typeof prev.focus === "function") {
          try {
            prev.focus({ preventScroll: true });
          } catch (_) {}
        }
      },
    };
  })();

  // ---- Custom Accessible Dropdown Select (CvSelect) ----

  let activeSelectClose = null;

  function closeAnySelect(restoreFocus) {
    if (typeof activeSelectClose === "function") {
      const fn = activeSelectClose;
      activeSelectClose = null;
      fn(Boolean(restoreFocus));
    }
  }

  let selectUid = 0;

  function createSelect(cfg) {
    const id = cfg.id || `cv-sel-${++selectUid}`;
    const listId = `${id}-listbox`;
    let currentValue = String(cfg.value);
    let open = false;
    let portal = null;
    let focusedIdx = 0;

    const trigger = document.createElement("button");
    trigger.type = "button";
    trigger.id = id;
    trigger.className = "cv-select-trigger";
    trigger.setAttribute("role", "combobox");
    trigger.setAttribute("aria-haspopup", "listbox");
    trigger.setAttribute("aria-expanded", "false");
    trigger.setAttribute("aria-controls", listId);
    if (cfg.ariaLabel) trigger.setAttribute("aria-label", cfg.ariaLabel);
    if (cfg.disabled) trigger.disabled = true;

    const labelSpan = document.createElement("span");
    labelSpan.style.overflow = "hidden";
    labelSpan.style.textOverflow = "ellipsis";
    labelSpan.style.whiteSpace = "nowrap";
    const chev = svgIcon("chevronDown");
    trigger.append(labelSpan, chev);

    function optionText(val) {
      const found = (cfg.options || []).find((o) => String(o.value) === String(val));
      return found ? found.label : String(val);
    }

    function syncLabel() {
      labelSpan.textContent = optionText(currentValue);
    }
    syncLabel();

    function closeList(restoreFocus) {
      if (!open) return;
      open = false;
      trigger.setAttribute("aria-expanded", "false");
      trigger.removeAttribute("aria-activedescendant");
      if (portal) {
        const p = portal;
        portal = null;
        p.classList.remove("open");
        setTimeout(() => p.remove(), 160);
      }
      if (activeSelectClose === closeList) activeSelectClose = null;
      if (restoreFocus && trigger.isConnected) {
        trigger.focus({ preventScroll: true });
      }
    }

    function selectIndex(idx) {
      const opts = cfg.options || [];
      const item = opts[idx];
      if (!item || item.disabled) return;
      currentValue = String(item.value);
      syncLabel();
      closeList(true);
      if (typeof cfg.onChange === "function") cfg.onChange(item.value);
    }

    function updateFocusedOption(nextIdx) {
      const opts = cfg.options || [];
      if (!portal || opts.length === 0) return;
      const len = opts.length;
      let idx = ((nextIdx % len) + len) % len;
      for (let tries = 0; tries < len; tries++) {
        if (!opts[idx].disabled) break;
        idx = (idx + 1) % len;
      }
      focusedIdx = idx;
      const nodes = portal.querySelectorAll(".cv-select-option");
      nodes.forEach((n, i) => {
        n.classList.toggle("focused", i === focusedIdx);
        if (i === focusedIdx) {
          trigger.setAttribute("aria-activedescendant", n.id);
          n.scrollIntoView({ block: "nearest" });
        }
      });
    }

    function openList() {
      if (trigger.disabled) return;
      closeAnySelect(false);
      open = true;
      activeSelectClose = closeList;
      trigger.setAttribute("aria-expanded", "true");

      portal = document.createElement("div");
      portal.id = listId;
      portal.className = "cv-select-portal";
      portal.setAttribute("role", "listbox");
      if (cfg.ariaLabel) portal.setAttribute("aria-label", cfg.ariaLabel);

      const opts = cfg.options || [];
      if (opts.length === 0) {
        const empty = document.createElement("div");
        empty.className = "menu-empty";
        empty.textContent = "No options available";
        portal.appendChild(empty);
      } else {
        focusedIdx = Math.max(
          0,
          opts.findIndex((o) => String(o.value) === currentValue)
        );
        opts.forEach((opt, i) => {
          const row = document.createElement("div");
          row.id = `${id}-opt-${i}`;
          row.className = "cv-select-option" + (i === focusedIdx ? " focused" : "");
          row.setAttribute("role", "option");
          const selected = String(opt.value) === currentValue;
          row.setAttribute("aria-selected", selected ? "true" : "false");
          if (opt.disabled) row.setAttribute("aria-disabled", "true");

          const lbl = document.createElement("span");
          lbl.textContent = opt.label;
          row.appendChild(lbl);

          const meta = document.createElement("span");
          meta.className = "cv-select-opt-meta";
          if (cfg.defaultValue !== undefined && String(opt.value) === String(cfg.defaultValue)) {
            const defTag = document.createElement("span");
            defTag.className = "cv-badge";
            defTag.textContent = "Default";
            meta.appendChild(defTag);
          }
          if (selected) {
            meta.appendChild(svgIcon("check", "cv-select-check"));
          }
          row.appendChild(meta);

          row.addEventListener("pointerenter", () => updateFocusedOption(i));
          row.addEventListener("pointerdown", (e) => {
            e.preventDefault();
            e.stopPropagation();
          });
          row.addEventListener("click", (e) => {
            e.stopPropagation();
            selectIndex(i);
          });
          portal.appendChild(row);
        });
      }

      document.body.appendChild(portal);

      // Position relative to trigger with automatic viewport flip & edge clamping
      const rect = trigger.getBoundingClientRect();
      const popW = Math.max(rect.width, 190);
      portal.style.minWidth = `${Math.round(popW)}px`;
      const pRect = portal.getBoundingClientRect();
      const margin = 12;
      const spaceBelow = window.innerHeight - rect.bottom - margin;
      const spaceAbove = rect.top - margin;
      const flipUp = spaceBelow < pRect.height + 6 && spaceAbove > spaceBelow;

      let left = rect.left;
      if (left + pRect.width > window.innerWidth - margin) {
        left = window.innerWidth - margin - pRect.width;
      }
      left = Math.max(margin, left);

      let top;
      if (flipUp) {
        portal.classList.add("flip-up");
        top = Math.max(margin, rect.top - pRect.height - 6);
      } else {
        top = Math.min(window.innerHeight - margin - pRect.height, rect.bottom + 6);
      }
      portal.style.left = `${Math.round(left)}px`;
      portal.style.top = `${Math.round(top)}px`;

      requestAnimationFrame(() => {
        if (portal) portal.classList.add("open");
      });
    }

    trigger.addEventListener("click", (e) => {
      e.stopPropagation();
      if (open) closeList(true);
      else openList();
    });

    trigger.addEventListener("keydown", (e) => {
      const opts = cfg.options || [];
      if (!open) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          openList();
        }
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        closeList(true);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        updateFocusedOption(focusedIdx + 1);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        updateFocusedOption(focusedIdx - 1);
      } else if (e.key === "Home") {
        e.preventDefault();
        updateFocusedOption(0);
      } else if (e.key === "End") {
        e.preventDefault();
        updateFocusedOption(opts.length - 1);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        selectIndex(focusedIdx);
      } else if (e.key.length === 1 && !e.ctrlKey && !e.altKey) {
        const ch = e.key.toLowerCase();
        const found = opts.findIndex((o, i) => i > focusedIdx && !o.disabled && o.label.toLowerCase().startsWith(ch));
        const wrap = found >= 0 ? found : opts.findIndex((o) => !o.disabled && o.label.toLowerCase().startsWith(ch));
        if (wrap >= 0) updateFocusedOption(wrap);
      }
    });

    return {
      el: trigger,
      setValue(v) {
        currentValue = String(v);
        syncLabel();
      },
      setDisabled(d) {
        trigger.disabled = Boolean(d);
        if (d) closeList(false);
      },
    };
  }

  document.addEventListener("pointerdown", (e) => {
    if (activeSelectClose && !e.target.closest(".cv-select-portal") && !e.target.closest(".cv-select-trigger")) {
      closeAnySelect(false);
    }
  });

  // ---- Custom Accessible Segmented Control (CvSegmented) ----

  function createSegmented(cfg) {
    let currentValue = String(cfg.value);
    const root = document.createElement("div");
    root.className = "cv-segmented";
    root.setAttribute("role", "radiogroup");
    if (cfg.ariaLabel) root.setAttribute("aria-label", cfg.ariaLabel);

    const buttons = [];
    const opts = cfg.options || [];

    function setValue(nextVal, emit) {
      currentValue = String(nextVal);
      buttons.forEach((btn, idx) => {
        const active = String(opts[idx].value) === currentValue;
        btn.setAttribute("aria-checked", active ? "true" : "false");
        btn.tabIndex = active ? 0 : -1;
      });
      if (emit && typeof cfg.onChange === "function") {
        cfg.onChange(nextVal);
      }
    }

    opts.forEach((opt, i) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "cv-seg-btn";
      btn.setAttribute("role", "radio");
      btn.textContent = opt.label;
      if (cfg.disabled || opt.disabled) btn.disabled = true;
      btn.addEventListener("click", () => {
        if (!btn.disabled && String(opt.value) !== currentValue) {
          setValue(opt.value, true);
        }
      });
      btn.addEventListener("keydown", (e) => {
        let next = null;
        if (e.key === "ArrowRight" || e.key === "ArrowDown") next = (i + 1) % opts.length;
        else if (e.key === "ArrowLeft" || e.key === "ArrowUp") next = (i - 1 + opts.length) % opts.length;
        else if (e.key === "Home") next = 0;
        else if (e.key === "End") next = opts.length - 1;
        if (next !== null) {
          e.preventDefault();
          buttons[next].focus();
          setValue(opts[next].value, true);
        }
      });
      buttons.push(btn);
      root.appendChild(btn);
    });

    setValue(currentValue, false);
    return {
      el: root,
      setValue(v) {
        setValue(v, false);
      },
    };
  }

  // ---- Custom Accessible Switch (CvSwitch) ----

  function createSwitch(cfg) {
    let checked = Boolean(cfg.checked);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cv-switch";
    btn.setAttribute("role", "switch");
    btn.setAttribute("aria-checked", checked ? "true" : "false");
    if (cfg.id) btn.id = cfg.id;
    if (cfg.ariaLabel) btn.setAttribute("aria-label", cfg.ariaLabel);
    if (cfg.disabled) btn.disabled = true;

    btn.addEventListener("click", () => {
      if (btn.disabled) return;
      checked = !checked;
      btn.setAttribute("aria-checked", checked ? "true" : "false");
      if (typeof cfg.onChange === "function") cfg.onChange(checked);
    });

    return {
      el: btn,
      setChecked(v) {
        checked = Boolean(v);
        btn.setAttribute("aria-checked", checked ? "true" : "false");
      },
      setDisabled(d) {
        btn.disabled = Boolean(d);
      },
    };
  }

  // ---- Custom Accessible Slider (CvSlider — replaces <input type="range">) ----

  function createSlider(cfg) {
    let min = cfg.min ?? 0;
    let max = cfg.max ?? 100;
    const step = cfg.step ?? 1;
    let val = cfg.value ?? min;
    let dragging = false;

    const wrap = document.createElement("div");
    wrap.className = "cv-slider";
    wrap.setAttribute("role", "slider");
    wrap.tabIndex = 0;
    wrap.setAttribute("aria-label", cfg.ariaLabel || "Slider");

    const track = document.createElement("div");
    track.className = "cv-slider-track";
    const fill = document.createElement("div");
    fill.className = "cv-slider-fill";
    const unity = document.createElement("div");
    unity.className = "cv-slider-unity hidden";
    track.append(fill, unity);

    const thumb = document.createElement("div");
    thumb.className = "cv-slider-thumb";
    wrap.append(track, thumb);

    function syncVisual() {
      const span = Math.max(1, max - min);
      const pct = Math.min(100, Math.max(0, ((val - min) / span) * 100));
      fill.style.width = `${pct.toFixed(2)}%`;
      thumb.style.left = `${pct.toFixed(2)}%`;
      wrap.setAttribute("aria-valuemin", String(min));
      wrap.setAttribute("aria-valuemax", String(max));
      wrap.setAttribute("aria-valuenow", String(val));
      if (typeof cfg.formatValue === "function") {
        wrap.setAttribute("aria-valuetext", cfg.formatValue(val));
      }
      if (typeof cfg.unityMark === "number" && max > cfg.unityMark && min < cfg.unityMark) {
        const upct = ((cfg.unityMark - min) / span) * 100;
        unity.style.left = `${upct.toFixed(2)}%`;
        unity.classList.remove("hidden");
      } else {
        unity.classList.add("hidden");
      }
    }

    let cachedTrackRect = null;

    function valueFromClientX(clientX) {
      const rect = cachedTrackRect || track.getBoundingClientRect();
      if (rect.width <= 0) return val;
      const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
      const raw = min + ratio * (max - min);
      const snapped = Math.round(raw / step) * step;
      return Math.min(max, Math.max(min, snapped));
    }

    function applyValue(next, emit) {
      const clamped = Math.min(max, Math.max(min, next));
      if (clamped === val) return;
      val = clamped;
      syncVisual();
      if (emit && typeof cfg.onInput === "function") cfg.onInput(val);
    }

    wrap.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      wrap.focus({ preventScroll: true });
      wrap.setPointerCapture(e.pointerId);
      dragging = true;
      cachedTrackRect = track.getBoundingClientRect();
      wrap.classList.add("dragging");
      applyValue(valueFromClientX(e.clientX), true);
    });

    wrap.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      applyValue(valueFromClientX(e.clientX), true);
    });

    const endDrag = (e) => {
      if (!dragging) return;
      dragging = false;
      cachedTrackRect = null;
      wrap.classList.remove("dragging");
      if (wrap.hasPointerCapture(e.pointerId)) wrap.releasePointerCapture(e.pointerId);
      if (typeof cfg.onChange === "function") cfg.onChange(val);
    };
    wrap.addEventListener("pointerup", endDrag);
    wrap.addEventListener("pointercancel", endDrag);

    wrap.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        e.stopPropagation();
        const delta = e.deltaY < 0 ? 5 : -5;
        applyValue(val + delta, true);
      },
      { passive: false }
    );

    wrap.addEventListener("keydown", (e) => {
      let next = null;
      if (e.key === "ArrowRight" || e.key === "ArrowUp") next = val + 5;
      else if (e.key === "ArrowLeft" || e.key === "ArrowDown") next = val - 5;
      else if (e.key === "PageUp") next = val + 15;
      else if (e.key === "PageDown") next = val - 15;
      else if (e.key === "Home") next = min;
      else if (e.key === "End") next = max;
      if (next !== null) {
        e.preventDefault();
        e.stopPropagation();
        applyValue(next, true);
      }
    });

    syncVisual();
    return {
      el: wrap,
      isDragging() {
        return dragging;
      },
      setRange(newMin, newMax) {
        min = newMin;
        max = newMax;
        val = Math.min(max, Math.max(min, val));
        syncVisual();
      },
      setValue(v) {
        val = Math.min(max, Math.max(min, v));
        syncVisual();
      },
      setMuted(m) {
        wrap.classList.toggle("muted", Boolean(m));
      },
    };
  }

  // ---- Anchored Popover Manager (Strict Scrubber Clearance + Edge Clamping) ----

  const PopoverManager = (function () {
    let activeId = null;
    let activeAnchor = null;
    let onChangeCb = null;

    function getEl(id) {
      return id ? document.getElementById(id) : null;
    }

    function positionPopover(popEl, anchorEl, placement) {
      if (!popEl || !anchorEl) return;
      const margin = 12;
      const aRect = anchorEl.getBoundingClientRect();
      // Reset positioning to measure natural size cleanly
      popEl.style.left = "";
      popEl.style.right = "";
      popEl.style.top = "";
      popEl.style.bottom = "";
      popEl.classList.toggle("anchor-top", placement === "below");

      const pRect = popEl.getBoundingClientRect();
      const popW = Math.min(pRect.width || 248, window.innerWidth - margin * 2);
      const popH = pRect.height || 180;

      // Center over trigger button, clamped cleanly inside viewport edges
      let left = aRect.left + aRect.width / 2 - popW / 2;
      if (placement === "below-right") {
        left = aRect.right - popW;
      }
      left = Math.max(margin, Math.min(window.innerWidth - margin - popW, left));
      popEl.style.left = `${Math.round(left)}px`;

      if (placement === "below" || placement === "below-right") {
        const top = Math.min(window.innerHeight - margin - popH, aRect.bottom + 8);
        popEl.style.top = `${Math.max(margin, Math.round(top))}px`;
      } else {
        // Strictly above scrubber dock so timestamps & timeline are NEVER covered!
        const scrubber = document.querySelector(".scrubber-dock");
        const scrubberTop =
          scrubber && scrubber.offsetParent !== null
            ? scrubber.getBoundingClientRect().top
            : window.innerHeight - 104;
        const bottomAnchor = Math.min(aRect.top - 10, scrubberTop - 8);
        const top = Math.max(margin, bottomAnchor - popH);
        const maxH = Math.max(120, bottomAnchor - margin);
        popEl.style.maxHeight = `${Math.round(maxH)}px`;
        popEl.style.top = `${Math.round(top)}px`;
      }
    }

    function close(restoreFocus) {
      if (!activeId) return;
      const pop = getEl(activeId);
      const prevAnchor = activeAnchor;
      if (pop) pop.classList.add("is-closed");
      if (prevAnchor) prevAnchor.setAttribute("aria-expanded", "false");
      activeId = null;
      activeAnchor = null;
      if (typeof onChangeCb === "function") onChangeCb(null);
      if (restoreFocus && prevAnchor && prevAnchor.isConnected) {
        prevAnchor.focus({ preventScroll: true });
      }
    }

    function open(id, anchorEl, placement) {
      const pop = getEl(id);
      if (!pop) return;
      if (activeId === id) {
        close(true);
        return;
      }
      close(false);
      closeAnySelect(false);
      activeId = id;
      activeAnchor = anchorEl;
      if (anchorEl) anchorEl.setAttribute("aria-expanded", "true");
      pop.classList.remove("is-closed");
      positionPopover(pop, anchorEl, placement || "above-scrubber");
      if (typeof onChangeCb === "function") onChangeCb(id);
    }

    function repositionActive() {
      if (!activeId || !activeAnchor) return;
      const pop = getEl(activeId);
      if (!pop) return;
      const placement = pop.classList.contains("anchor-top") ? "below-right" : "above-scrubber";
      positionPopover(pop, activeAnchor, placement);
    }

    document.addEventListener("pointerdown", (e) => {
      if (!activeId) return;
      const pop = getEl(activeId);
      if (pop && pop.contains(e.target)) return;
      if (activeAnchor && activeAnchor.contains(e.target)) return;
      close(false);
    });

    document.addEventListener("keydown", (e) => {
      if (!activeId) return;
      const pop = getEl(activeId);
      if (!pop) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close(true);
        return;
      }
      const rows = Array.from(pop.querySelectorAll(".menu-row:not([disabled])"));
      if (rows.length === 0) return;
      const curIdx = rows.indexOf(document.activeElement);
      if (e.key === "ArrowDown") {
        e.preventDefault();
        e.stopPropagation();
        rows[(curIdx + 1) % rows.length].focus();
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        e.stopPropagation();
        rows[(curIdx - 1 + rows.length) % rows.length].focus();
      } else if (e.key === "Home") {
        e.preventDefault();
        e.stopPropagation();
        rows[0].focus();
      } else if (e.key === "End") {
        e.preventDefault();
        e.stopPropagation();
        rows[rows.length - 1].focus();
      }
    });

    window.addEventListener("resize", repositionActive);

    return {
      open,
      close,
      repositionActive,
      isOpen: () => activeId !== null,
      activeId: () => activeId,
      onChange(fn) {
        onChangeCb = fn;
      },
    };
  })();

  // ---- Custom Dark Cinema Context Menu ----

  const ContextMenu = (function () {
    let menuEl = null;
    let onToggle = null;

    function close() {
      if (!menuEl) return;
      const node = menuEl;
      menuEl = null;
      node.classList.remove("open");
      setTimeout(() => node.remove(), 120);
      if (typeof onToggle === "function") onToggle(false);
    }

    function open(clientX, clientY, items) {
      close();
      PopoverManager.close(false);
      closeAnySelect(false);
      if (!items || items.length === 0) return;

      menuEl = document.createElement("div");
      menuEl.className = "cv-context-menu";
      menuEl.setAttribute("role", "menu");

      const actionButtons = [];
      for (const item of items) {
        if (item.separator) {
          const sep = document.createElement("div");
          sep.className = "popover-sep";
          menuEl.appendChild(sep);
          continue;
        }
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "menu-row" + (item.danger ? " danger" : "") + (item.selected ? " selected" : "");
        btn.setAttribute("role", "menuitem");
        if (item.disabled) btn.disabled = true;

        const lead = document.createElement("span");
        lead.className = "menu-row-lead";
        if (item.icon) lead.appendChild(svgIcon(item.icon));
        const lbl = document.createElement("span");
        lbl.textContent = item.label;
        lead.appendChild(lbl);
        btn.appendChild(lead);

        if (item.shortcut) {
          const kbd = document.createElement("span");
          kbd.className = "kbd";
          kbd.textContent = item.shortcut;
          btn.appendChild(kbd);
        }

        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          close();
          if (typeof item.onSelect === "function") item.onSelect();
        });
        actionButtons.push(btn);
        menuEl.appendChild(btn);
      }

      document.body.appendChild(menuEl);
      const rect = menuEl.getBoundingClientRect();
      const margin = 10;
      const left = Math.max(margin, Math.min(window.innerWidth - margin - rect.width, clientX));
      const top = Math.max(margin, Math.min(window.innerHeight - margin - rect.height, clientY));
      menuEl.style.left = `${Math.round(left)}px`;
      menuEl.style.top = `${Math.round(top)}px`;

      requestAnimationFrame(() => {
        if (menuEl) menuEl.classList.add("open");
      });
      if (typeof onToggle === "function") onToggle(true);
      if (actionButtons[0]) actionButtons[0].focus({ preventScroll: true });
    }

    document.addEventListener("pointerdown", (e) => {
      if (menuEl && !menuEl.contains(e.target)) close();
    });
    document.addEventListener("keydown", (e) => {
      if (!menuEl) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close();
        return;
      }
      const rows = Array.from(menuEl.querySelectorAll(".menu-row:not([disabled])"));
      if (rows.length === 0) return;
      const idx = rows.indexOf(document.activeElement);
      if (e.key === "ArrowDown") {
        e.preventDefault();
        e.stopPropagation();
        rows[(idx + 1) % rows.length].focus();
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        e.stopPropagation();
        rows[(idx - 1 + rows.length) % rows.length].focus();
      } else if (e.key === "Home") {
        e.preventDefault();
        e.stopPropagation();
        rows[0].focus();
      } else if (e.key === "End") {
        e.preventDefault();
        e.stopPropagation();
        rows[rows.length - 1].focus();
      }
    });

    return {
      open,
      close,
      isOpen: () => menuEl !== null,
      onToggle(fn) {
        onToggle = fn;
      },
    };
  })();

  // ---- Custom Dark Cinema Tooltip Manager (Replaces White Native Browser Tooltips) ----

  const TooltipManager = (function () {
    let tipEl = null;
    let timer = null;
    let currentTarget = null;

    function ensureEl() {
      if (!tipEl) {
        tipEl = document.getElementById("cvTooltip");
      }
      return tipEl;
    }

    function hide() {
      if (timer) {
        clearTimeout(timer);
        timer = null;
      }
      currentTarget = null;
      const el = ensureEl();
      if (el) el.classList.remove("visible");
    }

    function showFor(target) {
      const text = target && target.getAttribute("data-tooltip");
      if (!text) return hide();
      const el = ensureEl();
      if (!el) return;
      el.textContent = text;
      const tRect = target.getBoundingClientRect();
      const eRect = el.getBoundingClientRect();
      const margin = 8;
      let left = tRect.left + tRect.width / 2 - eRect.width / 2;
      left = Math.max(margin, Math.min(window.innerWidth - margin - eRect.width, left));
      let top = tRect.top - eRect.height - 8;
      if (top < margin) top = tRect.bottom + 8;
      el.style.left = `${Math.round(left)}px`;
      el.style.top = `${Math.round(top)}px`;
      el.classList.add("visible");
    }

    document.addEventListener("pointerover", (e) => {
      const target = e.target && e.target.closest ? e.target.closest("[data-tooltip]") : null;
      if (target === currentTarget) return;
      hide();
      if (!target) return;
      currentTarget = target;
      timer = setTimeout(() => showFor(target), 320);
    });

    document.addEventListener("pointerdown", hide);
    document.addEventListener("scroll", hide, true);
    document.addEventListener("focusout", hide);

    return { hide };
  })();

  window.CvUI = {
    svgIcon,
    createSelect,
    closeAnySelect,
    createSegmented,
    createSwitch,
    createSlider,
    PopoverManager,
    ContextMenu,
    TooltipManager,
    FocusTrap,
  };
})();

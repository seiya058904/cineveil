/* Cineveil Frontend Controller — zero external frameworks, safe DOM-only rendering,
 * typed JSON IPC to Rust core, Screenbox-grade keyboard & scrubbing ergonomics.
 */
(function () {
  "use strict";

  const SPEEDS = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];
  const ASPECTS = ["auto", "16:9", "16:10", "4:3", "2.35:1", "2.39:1", "1:1"];

  const state = {
    mode: "home", // "home" | "player"
    homeTab: "recent", // "recent" | "library" | "playlists"
    snapshot: null,
    queue: [],
    recent: [],
    library: [],
    playlists: [],
    thumbs: {},
    libraryLimit: 120,
    settings: null,
    telemetry: null,
    isFullscreen: false,
    isPip: false,
    showRemaining: true,
    activePopover: null,
    queueOpen: false,
    modalKind: null, // null | "info" | "settings" | "url" | "save_playlist"
    draggingScrub: false,
    scrubRatio: 0,
    osdTimer: null,
    spaceHeldDownAt: null,
    spaceHoldTimer: null,
    spaceBoostActive: false,
    speedBeforeHold: 1.0,
    searchQuery: "",
  };

  function post(cmd) {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify(cmd));
    }
  }

  function el(id) {
    return document.getElementById(id);
  }

  function fmtTime(ms) {
    const totalSec = Math.max(0, Math.floor((ms || 0) / 1000));
    const h = Math.floor(totalSec / 3600);
    const m = Math.floor((totalSec % 3600) / 60);
    const s = totalSec % 60;
    if (h > 0) {
      return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
    }
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }

  function showOsd(text, persistent) {
    const pill = el("osdPill");
    pill.textContent = text;
    pill.classList.add("visible");
    if (state.osdTimer) {
      clearTimeout(state.osdTimer);
      state.osdTimer = null;
    }
    if (!persistent) {
      state.osdTimer = setTimeout(() => {
        pill.classList.remove("visible");
      }, 1350);
    }
  }

  function hideOsd() {
    el("osdPill").classList.remove("visible");
    if (state.osdTimer) {
      clearTimeout(state.osdTimer);
      state.osdTimer = null;
    }
  }

  function pushToast(message, opts) {
    const stack = el("toastStack");
    const node = document.createElement("div");
    node.className = "toast" + (opts && opts.error ? " error" : "");

    const msg = document.createElement("span");
    msg.textContent = message;
    msg.style.flex = "1";
    node.appendChild(msg);

    if (opts && opts.actionLabel && typeof opts.onAction === "function") {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "toast-action";
      btn.textContent = opts.actionLabel;
      btn.addEventListener("click", () => {
        opts.onAction();
        node.remove();
      });
      node.appendChild(btn);
    }

    stack.appendChild(node);
    const ttl = (opts && opts.ttlMs) || 5500;
    setTimeout(() => {
      if (node.isConnected) node.remove();
    }, ttl);
  }

  function setMode(mode) {
    state.mode = mode;
    el("app").setAttribute("data-mode", mode);
    if (mode === "home") {
      el("homeShell").classList.remove("hidden");
      el("playerStage").classList.add("hidden");
      closePopovers();
      setQueueOpen(false);
    } else {
      el("homeShell").classList.add("hidden");
      el("playerStage").classList.remove("hidden");
    }
    post({ type: "set_view_mode", mode });
    renderMiniBar();
  }

  function syncOverlayBlocker() {
    const blocked =
      state.mode === "home" ||
      state.activePopover !== null ||
      state.queueOpen ||
      state.modalKind !== null ||
      state.draggingScrub;
    post({ type: "set_hud_blocked", blocked });
  }

  function closePopovers() {
    for (const id of [
      "popoverVolume",
      "popoverSpeed",
      "popoverSubtitles",
      "popoverAudio",
      "popoverMore",
    ]) {
      el(id).classList.add("hidden");
    }
    state.activePopover = null;
    syncOverlayBlocker();
  }

  function togglePopover(id) {
    if (state.activePopover === id) {
      closePopovers();
      return;
    }
    closePopovers();
    el(id).classList.remove("hidden");
    state.activePopover = id;
    syncOverlayBlocker();
  }

  function setQueueOpen(open) {
    state.queueOpen = open;
    el("queueDrawer").classList.toggle("hidden", !open);
    el("playerStage").classList.toggle("queue-open", open);
    el("btnQueue").classList.toggle("active-soft", open);
    syncOverlayBlocker();
  }

  function shortLocationMeta(rawPath) {
    if (!rawPath) return "";
    if (/^[a-zA-Z]+:\/\//.test(rawPath)) {
      try {
        return new URL(rawPath).host || rawPath;
      } catch {
        return rawPath;
      }
    }
    const clean = rawPath.replace(/^\\\\\?\\/, "");
    const parts = clean.split(/[\\/]/).filter(Boolean);
    const file = parts[parts.length - 1] || clean;
    const parent = parts.length >= 2 ? parts[parts.length - 2] : "";
    const dot = file.lastIndexOf(".");
    const ext = dot > 0 ? file.slice(dot + 1).toUpperCase() : "";
    if (parent && ext) return `${parent} · ${ext}`;
    return parent || ext || file;
  }

  function closeModal() {
    state.modalKind = null;
    el("modalBackdrop").classList.add("hidden");
    el("modalContent").textContent = "";
    syncOverlayBlocker();
  }

  function applyVisualSettings(settings) {
    if (!settings) return;
    document.documentElement.setAttribute("data-glass", settings.glass_mode || "full");
    document.documentElement.setAttribute(
      "data-reduced-motion",
      settings.reduced_motion ? "true" : "false"
    );
    state.showRemaining = settings.show_remaining_time !== false;
    const volSlider = el("volumeSlider");
    if (volSlider) volSlider.max = String(settings.max_volume || 150);
  }

  // ---- Renderers (strictly safe DOM APIs, zero HTML string injection) ----

  function renderPlayer() {
    const s = state.snapshot;
    if (!s) return;

    const playing = s.state === "playing";
    el("iconCenterPlay").style.display = playing ? "none" : "block";
    el("iconCenterPause").style.display = playing ? "block" : "none";
    el("btnCenterPlay").setAttribute("aria-label", playing ? "Pause" : "Play");

    el("mediaTitle").textContent = s.current_title || "Cineveil";
    el("bufferingPill").classList.toggle("hidden", !s.buffering);
    if (s.buffering) {
      el("bufferingPill").textContent = `Buffering ${s.buffering_percent}%`;
    }

    const hasError = s.state === "error" && Boolean(s.last_error);
    el("playerErrorCard").classList.toggle("hidden", !hasError);
    if (hasError) {
      el("playerErrorMsg").textContent = s.last_error;
    }

    // Auto-hide class synced from Rust ControlsState
    el("playerStage").classList.toggle("controls-hidden", Boolean(s.controls_hidden) && !hasError);

    // Scrubber & Timestamps
    const dur = Math.max(0, s.duration_ms || 0);
    const pos = state.draggingScrub ? Math.round(state.scrubRatio * dur) : Math.max(0, s.position_ms || 0);
    const pct = dur > 0 ? Math.min(100, Math.max(0, (pos / dur) * 100)) : 0;
    el("timeElapsed").textContent = fmtTime(pos);
    el("timeRemaining").textContent = state.showRemaining
      ? `-${fmtTime(Math.max(0, dur - pos))}`
      : fmtTime(dur);
    el("scrubberFill").style.width = `${pct.toFixed(3)}%`;
    el("scrubberThumb").style.left = `${pct.toFixed(3)}%`;
    el("scrubberWrap").setAttribute("aria-valuenow", String(Math.round(pct)));

    // Chapters tick marks
    const ticks = el("chapterTicks");
    ticks.textContent = "";
    if (dur > 0 && Array.isArray(s.chapters) && s.chapters.length > 0) {
      for (const ch of s.chapters) {
        if (ch.start_ms > 0 && ch.start_ms < dur) {
          const t = document.createElement("div");
          t.className = "chapter-tick";
          t.style.left = `${((ch.start_ms / dur) * 100).toFixed(3)}%`;
          ticks.appendChild(t);
        }
      }
    }

    // Volume / Speed / Aspect / Delays
    el("volumeSlider").value = String(s.volume);
    el("volumeLabel").textContent = s.muted ? "Muted" : `${s.volume}%`;
    el("btnVolume").classList.toggle("active-soft", s.muted);
    el("btnPopMute").textContent = s.muted ? "Unmute" : "Mute";

    const speedTxt = Number.isInteger(s.speed) ? `${s.speed}×` : `${s.speed}×`;
    el("btnSpeed").textContent = speedTxt;
    el("btnSpeed").classList.toggle("active-amber", Math.abs(s.speed - 1.0) > 0.01);
    el("aspectLabel").textContent = s.aspect_ratio === "auto" ? "Auto" : s.aspect_ratio;
    el("subDelayLabel").textContent = `${s.subtitle_delay_ms >= 0 ? "+" : ""}${s.subtitle_delay_ms} ms`;
    el("audioDelayLabel").textContent = `${s.audio_delay_ms >= 0 ? "+" : ""}${s.audio_delay_ms} ms`;

    // Prev / Next availability
    el("btnPrevTrack").disabled = !s.can_previous;
    el("btnPrevTrack").style.opacity = s.can_previous ? "1" : "0.38";
    el("btnNextTrack").disabled = !s.can_next;
    el("btnNextTrack").style.opacity = s.can_next ? "1" : "0.38";

    // Subtitles & Audio tracks
    const subTracks = (s.tracks || []).filter((t) => t.kind === "subtitle");
    const audioTracks = (s.tracks || []).filter((t) => t.kind === "audio");
    const subActive = subTracks.some((t) => t.selected);
    el("btnSubtitles").classList.toggle("active-amber", subActive);

    renderTrackMenu("subtitleList", subTracks, true, (id) => {
      post({ type: "set_subtitle_track", track_id: id });
      closePopovers();
    });
    renderTrackMenu("audioList", audioTracks, false, (id) => {
      post({ type: "set_audio_track", track_id: id });
      closePopovers();
    });
    renderSpeedMenu(s.speed);

    // HDR badge
    const isHdr = Boolean(state.telemetry && state.telemetry.is_hdr);
    el("hdrPill").classList.toggle("hidden", !isHdr);
    el("btnPip").classList.toggle("active-amber", state.isPip);

    renderMiniBar();
    renderQueueDrawer();
  }

  function renderMiniBar() {
    const s = state.snapshot;
    const bar = el("miniReturnBar");
    const active = state.mode === "home" && s && s.state !== "idle" && Boolean(s.current_title);
    bar.classList.toggle("hidden", !active);
    if (active) {
      el("miniTitle").textContent = s.current_title;
    }
  }

  function renderTrackMenu(containerId, tracks, allowOff, onSelect) {
    const box = el(containerId);
    box.textContent = "";
    if (allowOff) {
      const noneSelected = !tracks.some((t) => t.selected);
      const offBtn = document.createElement("button");
      offBtn.type = "button";
      offBtn.className = "menu-row" + (noneSelected ? " selected" : "");
      offBtn.textContent = "Off";
      offBtn.addEventListener("click", () => onSelect(null));
      box.appendChild(offBtn);
    }
    if (tracks.length === 0) {
      const empty = document.createElement("div");
      empty.style.padding = "8px 10px";
      empty.style.color = "var(--cv-ink-subtle)";
      empty.style.fontSize = "12.5px";
      empty.textContent = "No tracks found";
      box.appendChild(empty);
      return;
    }
    for (const tr of tracks) {
      const row = document.createElement("button");
      row.type = "button";
      row.className = "menu-row" + (tr.selected ? " selected" : "");
      const label = document.createElement("span");
      const parts = [];
      if (tr.title) parts.push(tr.title);
      if (tr.language) parts.push(tr.language.toUpperCase());
      if (parts.length === 0) parts.push(`Track ${tr.id}`);
      if (tr.external) parts.push("External");
      label.textContent = parts.join(" · ");
      row.appendChild(label);
      if (tr.codec) {
        const tag = document.createElement("span");
        tag.style.fontSize = "11px";
        tag.style.color = "var(--cv-ink-subtle)";
        tag.textContent = tr.codec;
        row.appendChild(tag);
      }
      row.addEventListener("click", () => onSelect(tr.id));
      box.appendChild(row);
    }
  }

  function renderSpeedMenu(currentSpeed) {
    const box = el("speedList");
    box.textContent = "";
    for (const sp of SPEEDS) {
      const row = document.createElement("button");
      row.type = "button";
      row.className = "menu-row" + (Math.abs(currentSpeed - sp) < 0.02 ? " selected" : "");
      row.textContent = sp === 1.0 ? "1× (Normal)" : `${sp}×`;
      row.addEventListener("click", () => {
        post({ type: "set_speed", speed: sp });
        showOsd(`Speed ${sp}×`);
        closePopovers();
      });
      box.appendChild(row);
    }
  }

  function renderQueueDrawer() {
    const s = state.snapshot;
    if (s) {
      el("btnQueueShuffle").classList.toggle("active-amber", s.shuffle);
      const repLabels = { none: "Repeat Off", list: "Repeat All", track: "Repeat One" };
      el("btnQueueRepeat").textContent = repLabels[s.repeat_mode] || "Repeat Off";
    }
    const list = el("queueList");
    list.textContent = "";
    if (!state.queue || state.queue.length === 0) {
      const empty = document.createElement("div");
      empty.style.padding = "24px 14px";
      empty.style.color = "var(--cv-ink-subtle)";
      empty.style.textAlign = "center";
      empty.textContent = "Queue is empty";
      list.appendChild(empty);
      return;
    }
    state.queue.forEach((item, idx) => {
      const row = document.createElement("div");
      row.className = "queue-item" + (s && s.current_index === idx ? " active" : "");

      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "queue-item-btn";
      const title = document.createElement("div");
      title.className = "queue-item-title";
      title.textContent = item.media.title || item.media.location;
      btn.appendChild(title);
      btn.addEventListener("click", () => post({ type: "play_queue_index", index: idx }));
      row.appendChild(btn);

      const rm = document.createElement("button");
      rm.type = "button";
      rm.className = "queue-item-remove";
      rm.setAttribute("aria-label", "Remove from queue");
      rm.textContent = "×";
      rm.addEventListener("click", () => post({ type: "remove_queue_slot", slot_id: item.slot_id }));
      row.appendChild(rm);

      list.appendChild(row);
    });
  }

  function renderHome() {
    const container = el("homeContent");
    container.textContent = "";

    const tabTitles = { recent: "Recent", library: "Library", playlists: "Playlists" };
    el("homeTabTitle").textContent = tabTitles[state.homeTab] || "Recent";
    document.querySelectorAll(".nav-item[data-tab]").forEach((btn) => {
      btn.setAttribute("aria-current", btn.dataset.tab === state.homeTab ? "page" : "false");
    });

    const query = state.searchQuery.trim().toLowerCase();

    if (state.homeTab === "recent") {
      const items = (state.recent || []).filter(
        (r) => !query || r.title.toLowerCase().includes(query) || r.source_id.toLowerCase().includes(query)
      );
      if (items.length === 0) {
        container.appendChild(
          buildEmptyState(
            "Ready for your next screening",
            "Drop a video, audio file, or folder anywhere in this window, or pick a file to begin."
          )
        );
        return;
      }
      const bar = document.createElement("div");
      bar.className = "section-bar";
      const h = document.createElement("h2");
      h.className = "section-heading";
      h.textContent = "Recently played";
      const clearBtn = document.createElement("button");
      clearBtn.type = "button";
      clearBtn.className = "btn-ghost";
      clearBtn.textContent = "Clear history";
      clearBtn.addEventListener("click", () => post({ type: "clear_recent" }));
      bar.append(h, clearBtn);
      container.appendChild(bar);

      const grid = document.createElement("div");
      grid.className = "media-grid";
      for (const entry of items) {
        const tile = document.createElement("button");
        tile.type = "button";
        tile.className = "media-tile";
        tile.title = entry.source_id;
        const poster = document.createElement("div");
        poster.className = "tile-poster";
        const thumbUrl = state.thumbs && state.thumbs[entry.source_id];
        if (thumbUrl) {
          const img = document.createElement("img");
          img.src = thumbUrl;
          img.alt = "";
          img.loading = "lazy";
          img.decoding = "async";
          img.addEventListener("error", () => {
            img.remove();
            if (!poster.textContent) poster.prepend("▶");
          });
          poster.appendChild(img);
        } else {
          poster.textContent = "▶";
        }
        if (entry.media_record && entry.media_record.duration_ms > 0) {
          const b = document.createElement("span");
          b.className = "tile-badge tabular";
          b.textContent = fmtTime(entry.media_record.duration_ms);
          poster.appendChild(b);
          if (entry.media_record.resume_position_ms > 0) {
            const pWrap = document.createElement("div");
            pWrap.className = "tile-progress";
            const pFill = document.createElement("div");
            pFill.className = "tile-progress-fill";
            const pct = Math.min(
              100,
              Math.max(2, (entry.media_record.resume_position_ms / entry.media_record.duration_ms) * 100)
            );
            pFill.style.width = `${pct.toFixed(1)}%`;
            pWrap.appendChild(pFill);
            poster.appendChild(pWrap);
          }
        }
        const meta = document.createElement("div");
        meta.className = "tile-meta";
        const t = document.createElement("div");
        t.className = "tile-title";
        t.textContent = entry.title;
        const sub = document.createElement("div");
        sub.className = "tile-sub";
        sub.textContent = entry.subtitle || shortLocationMeta(entry.source_id);
        meta.append(t, sub);
        tile.append(poster, meta);
        tile.addEventListener("click", () => {
          post({ type: "open_locations", locations: [entry.source_id], start_index: 0 });
        });
        grid.appendChild(tile);
      }
      container.appendChild(grid);
    } else if (state.homeTab === "library") {
      const bar = document.createElement("div");
      bar.className = "section-bar";
      const h = document.createElement("h2");
      h.className = "section-heading";
      h.textContent = `Indexed media (${(state.library || []).length})`;
      const actions = document.createElement("div");
      actions.style.display = "flex";
      actions.style.gap = "8px";
      const addBtn = document.createElement("button");
      addBtn.type = "button";
      addBtn.className = "btn-secondary";
      addBtn.textContent = "Add folder";
      addBtn.addEventListener("click", () => post({ type: "pick_library_folder" }));
      const rescanBtn = document.createElement("button");
      rescanBtn.type = "button";
      rescanBtn.className = "btn-ghost";
      rescanBtn.textContent = "Rescan";
      rescanBtn.addEventListener("click", () => post({ type: "rescan_library" }));
      actions.append(addBtn, rescanBtn);
      bar.append(h, actions);
      container.appendChild(bar);

      const items = (state.library || []).filter(
        (m) => !query || m.title.toLowerCase().includes(query) || m.path.toLowerCase().includes(query)
      );
      if (items.length === 0) {
        container.appendChild(
          buildEmptyState(
            "No library folders scanned yet",
            "Add a Videos or Movies folder to index your local files on demand without background services."
          )
        );
        return;
      }
      const grid = document.createElement("div");
      grid.className = "media-grid";
      const visibleCount = Math.min(items.length, state.libraryLimit);
      for (const rec of items.slice(0, visibleCount)) {
        const tile = document.createElement("button");
        tile.type = "button";
        tile.className = "media-tile";
        tile.title = rec.path;
        const poster = document.createElement("div");
        poster.className = "tile-poster";
        const thumbUrl = state.thumbs && state.thumbs[rec.path];
        if (thumbUrl && rec.media_kind !== "music") {
          const img = document.createElement("img");
          img.src = thumbUrl;
          img.alt = "";
          img.loading = "lazy";
          img.decoding = "async";
          img.addEventListener("error", () => {
            img.remove();
            if (!poster.textContent) poster.prepend("▶");
          });
          poster.appendChild(img);
        } else {
          poster.textContent = rec.media_kind === "music" ? "♪" : "▶";
        }
        const meta = document.createElement("div");
        meta.className = "tile-meta";
        const t = document.createElement("div");
        t.className = "tile-title";
        t.textContent = rec.title;
        const sub = document.createElement("div");
        sub.className = "tile-sub";
        sub.textContent = shortLocationMeta(rec.path);
        meta.append(t, sub);
        tile.append(poster, meta);
        tile.addEventListener("click", () => {
          post({ type: "open_locations", locations: [rec.path], start_index: 0 });
        });
        grid.appendChild(tile);
      }
      container.appendChild(grid);
      if (items.length > visibleCount) {
        const moreWrap = document.createElement("div");
        moreWrap.style.display = "flex";
        moreWrap.style.justifyContent = "center";
        moreWrap.style.padding = "18px 0 8px";
        const moreBtn = document.createElement("button");
        moreBtn.type = "button";
        moreBtn.className = "btn-secondary";
        moreBtn.textContent = `Show more (${items.length - visibleCount} remaining)`;
        moreBtn.addEventListener("click", () => {
          state.libraryLimit += 120;
          renderHome();
        });
        moreWrap.appendChild(moreBtn);
        container.appendChild(moreWrap);
      }
    } else if (state.homeTab === "playlists") {
      const items = (state.playlists || []).filter(
        (p) => !query || p.display_name.toLowerCase().includes(query)
      );
      if (items.length === 0) {
        container.appendChild(
          buildEmptyState(
            "No saved playlists yet",
            "Open files into the Play Queue and click Save to keep durable playlists protected across upgrades."
          )
        );
        return;
      }
      const grid = document.createElement("div");
      grid.className = "media-grid";
      for (const pl of items) {
        const tile = document.createElement("div");
        tile.className = "media-tile";
        const body = document.createElement("button");
        body.type = "button";
        body.style.width = "100%";
        body.style.textAlign = "left";
        const poster = document.createElement("div");
        poster.className = "tile-poster";
        poster.textContent = `${pl.items.length} items`;
        const meta = document.createElement("div");
        meta.className = "tile-meta";
        const t = document.createElement("div");
        t.className = "tile-title";
        t.textContent = pl.display_name;
        const sub = document.createElement("div");
        sub.className = "tile-sub";
        sub.textContent = "Click to play queue";
        meta.append(t, sub);
        body.append(poster, meta);
        body.addEventListener("click", () => post({ type: "play_saved_playlist", id: pl.id }));

        const delRow = document.createElement("div");
        delRow.style.padding = "0 10px 10px";
        delRow.style.display = "flex";
        delRow.style.justifyContent = "flex-end";
        const delBtn = document.createElement("button");
        delBtn.type = "button";
        delBtn.className = "btn-ghost";
        delBtn.textContent = "Delete";
        delBtn.addEventListener("click", () => post({ type: "delete_playlist", id: pl.id }));
        delRow.appendChild(delBtn);

        tile.append(body, delRow);
        grid.appendChild(tile);
      }
      container.appendChild(grid);
    }
  }

  function buildEmptyState(heading, copy) {
    const box = document.createElement("div");
    box.className = "empty-stage";
    const h = document.createElement("h2");
    h.textContent = heading;
    const p = document.createElement("p");
    p.textContent = copy;
    const actions = document.createElement("div");
    actions.className = "empty-actions";

    const b1 = document.createElement("button");
    b1.type = "button";
    b1.className = "btn-primary";
    b1.textContent = "Open media file";
    b1.addEventListener("click", () => post({ type: "pick_files" }));

    const b2 = document.createElement("button");
    b2.type = "button";
    b2.className = "btn-secondary";
    b2.textContent = "Open stream URL";
    b2.addEventListener("click", () => openUrlModal());

    actions.append(b1, b2);
    box.append(h, p, actions);
    return box;
  }

  // ---- Modals ----

  function openModal(kind, buildFn) {
    closePopovers();
    state.modalKind = kind;
    const content = el("modalContent");
    content.textContent = "";
    buildFn(content);
    el("modalBackdrop").classList.remove("hidden");
    syncOverlayBlocker();
  }

  function modalHeader(titleText) {
    const hdr = document.createElement("div");
    hdr.className = "modal-header";
    const h = document.createElement("h2");
    h.textContent = titleText;
    const x = document.createElement("button");
    x.type = "button";
    x.className = "chip";
    x.setAttribute("aria-label", "Close dialog");
    x.textContent = "×";
    x.addEventListener("click", closeModal);
    hdr.append(h, x);
    return hdr;
  }

  function openMediaInfoModal() {
    post({ type: "request_telemetry" });
    renderMediaInfoModal();
  }

  function renderMediaInfoModal() {
    openModal("info", (root) => {
      root.appendChild(modalHeader("Media information"));
      const grid = document.createElement("div");
      grid.className = "info-grid";
      const s = state.snapshot || {};
      const t = state.telemetry || {};
      const rows = [
        ["Title", s.current_title || "—"],
        ["Source", s.current_location || "—"],
        ["Video output", t.current_vo || "gpu-next"],
        ["Hardware decode", t.hwdec_current || "none"],
        ["Video codec", t.video_codec || "—"],
        ["Resolution", t.width ? `${t.width} × ${t.height}` : "—"],
        ["Frame rate", t.fps ? `${t.fps.toFixed(2)} fps` : "—"],
        ["Pixel format", t.pixel_format || "—"],
        ["Color / HDR", t.is_hdr ? `HDR (${t.gamma}, peak ${t.sig_peak.toFixed(2)}×)` : `SDR (${t.gamma || "bt.1886"})`],
        ["Audio codec", t.audio_codec || "—"],
        ["Dropped frames", String(t.dropped_frames ?? 0)],
        ["Engine", t.mpv_version || "libmpv"],
      ];
      for (const [k, v] of rows) {
        const dk = document.createElement("div");
        dk.className = "info-k";
        dk.textContent = k;
        const dv = document.createElement("div");
        dv.className = "info-v tabular";
        dv.textContent = v;
        grid.append(dk, dv);
      }
      root.appendChild(grid);
    });
  }

  function openUrlModal() {
    openModal("url", (root) => {
      root.appendChild(modalHeader("Open network stream"));
      const input = document.createElement("input");
      input.type = "url";
      input.className = "modal-input";
      input.placeholder = "https://example.com/stream.m3u8 or rtsp://...";
      root.appendChild(input);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Cancel";
      cancel.addEventListener("click", closeModal);

      const go = document.createElement("button");
      go.type = "button";
      go.className = "btn-primary";
      go.textContent = "Play stream";
      const submit = () => {
        const url = input.value.trim();
        if (!url) return;
        post({ type: "open_locations", locations: [url], start_index: 0 });
        closeModal();
      };
      go.addEventListener("click", submit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") submit();
      });
      foot.append(cancel, go);
      root.appendChild(foot);
      setTimeout(() => input.focus(), 20);
    });
  }

  function openSavePlaylistModal() {
    openModal("save_playlist", (root) => {
      root.appendChild(modalHeader("Save queue as playlist"));
      const input = document.createElement("input");
      input.type = "text";
      input.className = "modal-input";
      input.placeholder = "Evening Cinema";
      root.appendChild(input);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Cancel";
      cancel.addEventListener("click", closeModal);
      const save = document.createElement("button");
      save.type = "button";
      save.className = "btn-primary";
      save.textContent = "Save playlist";
      const submit = () => {
        const name = input.value.trim();
        if (!name) return;
        post({ type: "save_queue_as_playlist", name });
        closeModal();
      };
      save.addEventListener("click", submit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") submit();
      });
      foot.append(cancel, save);
      root.appendChild(foot);
      setTimeout(() => input.focus(), 20);
    });
  }

  function openSettingsModal() {
    const cur = Object.assign({}, state.settings || {});
    openModal("settings", (root) => {
      root.appendChild(modalHeader("Settings"));

      const addSelect = (group, title, desc, value, options, onChange) => {
        const row = document.createElement("div");
        row.className = "setting-row";
        const lbl = document.createElement("label");
        lbl.textContent = title;
        if (desc) {
          const sm = document.createElement("small");
          sm.textContent = desc;
          lbl.appendChild(sm);
        }
        const sel = document.createElement("select");
        for (const [val, text] of options) {
          const opt = document.createElement("option");
          opt.value = val;
          opt.textContent = text;
          if (String(value) === String(val)) opt.selected = true;
          sel.appendChild(opt);
        }
        sel.addEventListener("change", () => onChange(sel.value));
        row.append(lbl, sel);
        group.appendChild(row);
      };

      const addToggle = (group, title, desc, checked, onChange) => {
        const row = document.createElement("div");
        row.className = "setting-row";
        const lbl = document.createElement("label");
        lbl.textContent = title;
        if (desc) {
          const sm = document.createElement("small");
          sm.textContent = desc;
          lbl.appendChild(sm);
        }
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = Boolean(checked);
        cb.addEventListener("change", () => onChange(cb.checked));
        row.append(lbl, cb);
        group.appendChild(row);
      };

      const gVis = document.createElement("div");
      gVis.className = "setting-group";
      const h1 = document.createElement("h3");
      h1.textContent = "Appearance & accessibility";
      gVis.appendChild(h1);
      addSelect(
        gVis,
        "Glass effect",
        "Low-cost or solid fallback reduces GPU compositing overhead",
        cur.glass_mode || "full",
        [
          ["full", "Full cinema glass"],
          ["reduced", "Reduced translucency"],
          ["solid", "Solid dark slate"],
        ],
        (v) => {
          cur.glass_mode = v;
          saveSettings();
        }
      );
      addToggle(
        gVis,
        "Reduce motion",
        "Disable HUD transitions and button transforms",
        cur.reduced_motion,
        (v) => {
          cur.reduced_motion = v;
          saveSettings();
        }
      );
      addSelect(
        gVis,
        "Hide controls delay",
        "Idle time before transport controls fade out during playback",
        cur.controls_hide_delay_secs || 3,
        [
          ["2", "2 seconds"],
          ["3", "3 seconds"],
          ["5", "5 seconds"],
          ["8", "8 seconds"],
        ],
        (v) => {
          cur.controls_hide_delay_secs = Number(v);
          saveSettings();
        }
      );
      root.appendChild(gVis);

      const gPlay = document.createElement("div");
      gPlay.className = "setting-group";
      const h2 = document.createElement("h3");
      h2.textContent = "Playback & resume";
      gPlay.appendChild(h2);
      addToggle(
        gPlay,
        "Remember playback position",
        "Saves resume position for media longer than 1 minute",
        cur.persist_playback_position !== false,
        (v) => {
          cur.persist_playback_position = v;
          saveSettings();
        }
      );
      addToggle(
        gPlay,
        "Auto-resume without prompting",
        "Jump directly to saved position instead of showing a toast",
        cur.auto_resume_playback,
        (v) => {
          cur.auto_resume_playback = v;
          saveSettings();
        }
      );
      addSelect(
        gPlay,
        "Maximum volume",
        "Allow software audio amplification past 100%",
        cur.max_volume || 150,
        [
          ["100", "100%"],
          ["150", "150%"],
          ["200", "200%"],
        ],
        (v) => {
          cur.max_volume = Number(v);
          saveSettings();
        }
      );
      addToggle(
        gPlay,
        "Enqueue neighboring files in folder",
        "Automatically queue sibling videos when opening a single file",
        Boolean(cur.enqueue_neighboring_files),
        (v) => {
          cur.enqueue_neighboring_files = v;
          saveSettings();
        }
      );
      addToggle(
        gPlay,
        "Keep display awake during video playback",
        "Prevents screen sleep while video is playing",
        cur.keep_display_awake !== false,
        (v) => {
          cur.keep_display_awake = v;
          saveSettings();
        }
      );
      root.appendChild(gPlay);

      const gWin = document.createElement("div");
      gWin.className = "setting-group";
      const h3 = document.createElement("h3");
      h3.textContent = "Windows integration";
      gWin.appendChild(h3);
      const assocRow = document.createElement("div");
      assocRow.className = "setting-row";
      const assocLbl = document.createElement("label");
      assocLbl.textContent = "Register Windows file associations";
      const assocSm = document.createElement("small");
      assocSm.textContent = "Registers Cineveil in per-user Open With menu (no admin required)";
      assocLbl.appendChild(assocSm);
      const assocBtn = document.createElement("button");
      assocBtn.type = "button";
      assocBtn.className = "btn-secondary";
      assocBtn.textContent = "Register";
      assocBtn.addEventListener("click", () => post({ type: "register_file_associations" }));
      assocRow.append(assocLbl, assocBtn);
      gWin.appendChild(assocRow);
      root.appendChild(gWin);

      function saveSettings() {
        state.settings = Object.assign({}, cur);
        applyVisualSettings(state.settings);
        post({ type: "update_settings", settings: state.settings });
      }
    });
  }

  // ---- Interactive Scrubber (hover chapter/time preview + smooth drag) ----

  function setupScrubber() {
    const wrap = el("scrubberWrap");
    const tooltip = el("scrubberTooltip");
    const ttTime = el("tooltipTime");
    const ttChap = el("tooltipChap");

    function ratioFromEvent(e) {
      const rect = wrap.getBoundingClientRect();
      if (rect.width <= 0) return 0;
      return Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    }

    function updateHoverPreview(ratio) {
      const s = state.snapshot;
      const dur = s ? Math.max(0, s.duration_ms || 0) : 0;
      const targetMs = Math.round(ratio * dur);
      ttTime.textContent = fmtTime(targetMs);
      let chapTitle = "";
      if (s && Array.isArray(s.chapters)) {
        for (const ch of s.chapters) {
          if (ch.start_ms <= targetMs) chapTitle = ch.title;
        }
      }
      ttChap.textContent = chapTitle;
      ttChap.style.display = chapTitle ? "block" : "none";
      tooltip.style.left = `${(ratio * 100).toFixed(2)}%`;
      tooltip.classList.add("visible");
    }

    wrap.addEventListener("pointermove", (e) => {
      const r = ratioFromEvent(e);
      updateHoverPreview(r);
      if (state.draggingScrub) {
        state.scrubRatio = r;
        renderPlayer();
      }
    });

    wrap.addEventListener("pointerleave", () => {
      if (!state.draggingScrub) {
        tooltip.classList.remove("visible");
      }
    });

    wrap.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      wrap.setPointerCapture(e.pointerId);
      state.draggingScrub = true;
      wrap.classList.add("dragging");
      state.scrubRatio = ratioFromEvent(e);
      updateHoverPreview(state.scrubRatio);
      syncOverlayBlocker();
      renderPlayer();
    });

    wrap.addEventListener("pointerup", (e) => {
      if (!state.draggingScrub) return;
      state.draggingScrub = false;
      wrap.classList.remove("dragging");
      tooltip.classList.remove("visible");
      const dur = state.snapshot ? Math.max(0, state.snapshot.duration_ms || 0) : 0;
      const targetMs = Math.round(state.scrubRatio * dur);
      post({ type: "seek_absolute_ms", position_ms: targetMs });
      syncOverlayBlocker();
      if (wrap.hasPointerCapture(e.pointerId)) {
        wrap.releasePointerCapture(e.pointerId);
      }
    });
  }

  // ---- Keyboard Shortcuts (Screenbox ergonomics + full accessibility) ----

  function setupKeyboard() {
    window.addEventListener("keydown", (e) => {
      const tag = e.target && e.target.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
        if (e.key === "Escape") closeModal();
        return;
      }

      if (e.ctrlKey && e.key.toLowerCase() === "o") {
        e.preventDefault();
        post({ type: "pick_files" });
        return;
      }
      if (e.ctrlKey && e.key.toLowerCase() === "u") {
        e.preventDefault();
        openUrlModal();
        return;
      }
      if (e.ctrlKey && e.key === ",") {
        e.preventDefault();
        openSettingsModal();
        return;
      }

      if (e.key === "Escape") {
        if (state.modalKind) return closeModal();
        if (state.activePopover) return closePopovers();
        if (state.queueOpen) return setQueueOpen(false);
        if (state.isFullscreen) return post({ type: "set_fullscreen", fullscreen: false });
        if (state.isPip) return post({ type: "toggle_pip" });
        return;
      }

      if (state.mode !== "player") return;
      post({ type: "user_activity" });

      if (e.code === "Space" && !e.repeat) {
        e.preventDefault();
        const playing = state.snapshot && state.snapshot.state === "playing";
        state.spaceHeldDownAt = Date.now();
        state.spaceBoostActive = false;
        if (playing) {
          state.speedBeforeHold = (state.snapshot && state.snapshot.speed) || 1.0;
          state.spaceHoldTimer = setTimeout(() => {
            state.spaceBoostActive = true;
            const boost = state.speedBeforeHold >= 2.0 ? 4.0 : 2.0;
            post({ type: "set_speed", speed: boost });
            showOsd(`${boost}×`, true);
          }, 500);
        }
        return;
      }

      const key = e.key;
      const lower = key.toLowerCase();
      if (lower === "k") {
        e.preventDefault();
        post({ type: "toggle_play_pause" });
      } else if (key === "ArrowLeft" || lower === "j") {
        e.preventDefault();
        const step = (state.settings && state.settings.rewind_step_secs) || 10;
        const factor = e.ctrlKey ? 2 : e.shiftKey ? 0.2 : 1;
        const deltaMs = -Math.round(step * factor * 1000);
        post({ type: "seek_relative_ms", delta_ms: deltaMs });
        showOsd(`${deltaMs / 1000}s`);
      } else if (key === "ArrowRight" || lower === "l") {
        e.preventDefault();
        const step = (state.settings && state.settings.forward_step_secs) || 10;
        const factor = e.ctrlKey ? 2 : e.shiftKey ? 0.2 : 1;
        const deltaMs = Math.round(step * factor * 1000);
        post({ type: "seek_relative_ms", delta_ms: deltaMs });
        showOsd(`+${deltaMs / 1000}s`);
      } else if (key === "ArrowUp" || key === "+" || key === "=") {
        e.preventDefault();
        post({ type: "adjust_volume", delta: 5 });
      } else if (key === "ArrowDown" || key === "-") {
        e.preventDefault();
        post({ type: "adjust_volume", delta: -5 });
      } else if (lower === "m") {
        e.preventDefault();
        post({ type: "toggle_mute" });
      } else if (lower === "f" || key === "F11") {
        e.preventDefault();
        post({ type: "toggle_fullscreen" });
      } else if (lower === "p") {
        e.preventDefault();
        post({ type: "toggle_pip" });
      } else if (lower === "q") {
        e.preventDefault();
        setQueueOpen(!state.queueOpen);
      } else if (lower === "i") {
        e.preventDefault();
        openMediaInfoModal();
      } else if (lower === "s") {
        e.preventDefault();
        post({ type: "take_screenshot" });
      } else if (lower === "b") {
        e.preventDefault();
        setMode("home");
      } else if (key === ">" || (e.shiftKey && key === ".")) {
        e.preventDefault();
        post({ type: "step_speed", delta: 0.25 });
      } else if (key === "<" || (e.shiftKey && key === ",")) {
        e.preventDefault();
        post({ type: "step_speed", delta: -0.25 });
      } else if (key === "." && state.snapshot && state.snapshot.state === "paused") {
        e.preventDefault();
        post({ type: "frame_step", forward: true });
        showOsd("Frame +1");
      } else if (key === "," && state.snapshot && state.snapshot.state === "paused") {
        e.preventDefault();
        post({ type: "frame_step", forward: false });
        showOsd("Frame -1");
      } else if (key === "Home") {
        e.preventDefault();
        post({ type: "seek_absolute_ms", position_ms: 0 });
      } else if (key === "End" && state.snapshot) {
        e.preventDefault();
        post({ type: "seek_absolute_ms", position_ms: state.snapshot.duration_ms || 0 });
      } else if (/^[0-9]$/.test(key) && state.snapshot && state.snapshot.duration_ms > 0) {
        e.preventDefault();
        const pct = Number(key) * 10;
        const target = Math.round((state.snapshot.duration_ms * pct) / 100);
        post({ type: "seek_absolute_ms", position_ms: target });
        showOsd(`${pct}%`);
      }
    });

    window.addEventListener("keyup", (e) => {
      if (e.code === "Space" && state.spaceHeldDownAt !== null) {
        e.preventDefault();
        if (state.spaceHoldTimer) {
          clearTimeout(state.spaceHoldTimer);
          state.spaceHoldTimer = null;
        }
        state.spaceHeldDownAt = null;
        if (state.spaceBoostActive) {
          state.spaceBoostActive = false;
          post({ type: "set_speed", speed: state.speedBeforeHold });
          hideOsd();
          showOsd(`Speed ${state.speedBeforeHold}×`);
        } else {
          post({ type: "toggle_play_pause" });
        }
      }
    });
  }

  // ---- Wire Controls ----

  function bindEvents() {
    el("btnHomeOpenFile").addEventListener("click", () => post({ type: "pick_files" }));
    el("btnHomeOpenUrl").addEventListener("click", openUrlModal);
    el("btnHomeSettings").addEventListener("click", openSettingsModal);
    el("btnReturnToPlayer").addEventListener("click", () => setMode("player"));
    el("btnMiniToggle").addEventListener("click", () => post({ type: "toggle_play_pause" }));

    document.querySelectorAll(".nav-item[data-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.homeTab = btn.dataset.tab;
        renderHome();
      });
    });

    el("searchInput").addEventListener("input", (e) => {
      state.searchQuery = e.target.value || "";
      renderHome();
    });

    // Player top bar
    el("btnBackHome").addEventListener("click", () => setMode("home"));
    el("btnTopOpen").addEventListener("click", () => post({ type: "pick_files" }));
    el("btnFullscreenTop").addEventListener("click", () => post({ type: "toggle_fullscreen" }));

    // Center orbs
    el("btnCenterPlay").addEventListener("click", (e) => {
      e.stopPropagation();
      post({ type: "toggle_play_pause" });
    });
    el("btnRewind10").addEventListener("click", (e) => {
      e.stopPropagation();
      const step = (state.settings && state.settings.rewind_step_secs) || 10;
      post({ type: "seek_relative_ms", delta_ms: -step * 1000 });
      showOsd(`-${step}s`);
    });
    el("btnForward10").addEventListener("click", (e) => {
      e.stopPropagation();
      const step = (state.settings && state.settings.forward_step_secs) || 10;
      post({ type: "seek_relative_ms", delta_ms: step * 1000 });
      showOsd(`+${step}s`);
    });

    // Click video area -> toggle play/pause; double-click -> fullscreen
    let clickTimer = null;
    el("videoHitArea").addEventListener("click", (e) => {
      if (e.target !== el("videoHitArea") && e.target !== el("centerCluster")) return;
      if (state.activePopover) {
        closePopovers();
        return;
      }
      if (clickTimer) {
        clearTimeout(clickTimer);
        clickTimer = null;
        post({ type: "toggle_fullscreen" });
      } else {
        clickTimer = setTimeout(() => {
          clickTimer = null;
          post({ type: "toggle_play_pause" });
        }, 210);
      }
    });

    el("videoHitArea").addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const delta = e.deltaY < 0 ? 5 : -5;
        post({ type: "adjust_volume", delta });
      },
      { passive: false }
    );

    el("playerStage").addEventListener("pointermove", () => {
      post({ type: "pointer_moved" });
    });

    // Bottom toolbar
    el("timeRemaining").addEventListener("click", () => {
      state.showRemaining = !state.showRemaining;
      renderPlayer();
    });
    el("btnVolume").addEventListener("click", () => togglePopover("popoverVolume"));
    el("btnPopMute").addEventListener("click", () => post({ type: "toggle_mute" }));
    el("volumeSlider").addEventListener("input", (e) => {
      post({ type: "set_volume", volume: Number(e.target.value) });
    });
    el("btnSpeed").addEventListener("click", () => togglePopover("popoverSpeed"));
    el("btnPrevTrack").addEventListener("click", () => post({ type: "previous_track" }));
    el("btnNextTrack").addEventListener("click", () => post({ type: "next_track" }));
    el("btnSubtitles").addEventListener("click", () => togglePopover("popoverSubtitles"));
    el("btnAudio").addEventListener("click", () => togglePopover("popoverAudio"));
    el("btnQueue").addEventListener("click", () => setQueueOpen(!state.queueOpen));
    el("btnCloseQueue").addEventListener("click", () => setQueueOpen(false));
    el("btnPip").addEventListener("click", () => post({ type: "toggle_pip" }));
    el("btnMore").addEventListener("click", () => togglePopover("popoverMore"));

    // Delay controls
    el("btnSubDelayMinus").addEventListener("click", () => post({ type: "adjust_subtitle_delay", delta_ms: -100 }));
    el("btnSubDelayPlus").addEventListener("click", () => post({ type: "adjust_subtitle_delay", delta_ms: 100 }));
    el("btnLoadExternalSub").addEventListener("click", () => {
      closePopovers();
      post({ type: "pick_subtitle_file" });
    });
    el("btnAudioDelayMinus").addEventListener("click", () => post({ type: "adjust_audio_delay", delta_ms: -50 }));
    el("btnAudioDelayPlus").addEventListener("click", () => post({ type: "adjust_audio_delay", delta_ms: 50 }));

    // More menu actions
    el("btnMoreInfo").addEventListener("click", openMediaInfoModal);
    el("btnMoreShot").addEventListener("click", () => {
      closePopovers();
      post({ type: "take_screenshot" });
    });
    el("btnMoreAspect").addEventListener("click", () => {
      const cur = (state.snapshot && state.snapshot.aspect_ratio) || "auto";
      const idx = ASPECTS.indexOf(cur);
      const next = ASPECTS[(idx + 1) % ASPECTS.length];
      post({ type: "set_aspect_ratio", aspect: next });
      showOsd(`Aspect ${next === "auto" ? "Auto" : next}`);
    });
    el("btnMoreOpenUrl").addEventListener("click", openUrlModal);
    el("btnMoreFullscreen").addEventListener("click", () => {
      closePopovers();
      post({ type: "toggle_fullscreen" });
    });
    el("btnMoreSettings").addEventListener("click", openSettingsModal);

    // Queue drawer actions
    el("btnQueueShuffle").addEventListener("click", () => post({ type: "toggle_shuffle" }));
    el("btnQueueRepeat").addEventListener("click", () => post({ type: "cycle_repeat" }));
    el("btnQueueAdd").addEventListener("click", () => post({ type: "pick_enqueue_files" }));
    el("btnQueueSavePlaylist").addEventListener("click", openSavePlaylistModal);
    el("btnQueueClear").addEventListener("click", () => post({ type: "clear_queue" }));

    // Error card actions
    el("btnErrorOpenOther").addEventListener("click", () => post({ type: "pick_files" }));
    el("btnErrorBack").addEventListener("click", () => setMode("home"));

    // Modal backdrop dismiss
    el("modalBackdrop").addEventListener("click", (e) => {
      if (e.target === el("modalBackdrop")) closeModal();
    });
  }

  // ---- Rust -> JS Event Receiver ----

  window.__cineveilReceive = function (msg) {
    if (!msg || typeof msg !== "object") return;
    switch (msg.type) {
      case "bootstrap":
        state.settings = msg.settings;
        state.recent = msg.recent || [];
        state.library = msg.library || [];
        state.playlists = msg.playlists || [];
        state.thumbs = msg.thumbs || {};
        state.snapshot = msg.snapshot;
        state.queue = msg.queue || [];
        applyVisualSettings(state.settings);
        if (msg.initial_mode) setMode(msg.initial_mode);
        renderHome();
        renderPlayer();
        break;
      case "state":
        state.snapshot = msg.snapshot;
        if (msg.queue) state.queue = msg.queue;
        if (msg.switch_to_player && state.mode !== "player") {
          setMode("player");
        }
        renderPlayer();
        break;
      case "telemetry":
        state.telemetry = msg.telemetry;
        renderPlayer();
        if (state.modalKind === "info") renderMediaInfoModal();
        break;
      case "home_data":
        if (msg.recent) state.recent = msg.recent;
        if (msg.library) state.library = msg.library;
        if (msg.playlists) state.playlists = msg.playlists;
        if (msg.thumbs) state.thumbs = msg.thumbs;
        renderHome();
        break;
      case "window_state":
        state.isFullscreen = Boolean(msg.fullscreen);
        state.isPip = Boolean(msg.pip);
        renderPlayer();
        break;
      case "osd":
        showOsd(msg.text || "");
        break;
      case "notification":
        if (msg.notification.kind === "resume_available") {
          const pos = msg.notification.position_ms;
          pushToast(`Resume from ${fmtTime(pos)}?`, {
            actionLabel: "Resume",
            ttlMs: 9000,
            onAction: () => post({ type: "seek_absolute_ms", position_ms: pos }),
          });
        } else if (msg.notification.kind === "error") {
          pushToast(msg.notification.message, { error: true, ttlMs: 7000 });
        } else if (msg.notification.kind === "info") {
          pushToast(msg.notification.message, { ttlMs: 3600 });
        }
        break;
      case "open_modal":
        if (msg.modal === "info") openMediaInfoModal();
        else if (msg.modal === "settings") openSettingsModal();
        else if (msg.modal === "queue") setQueueOpen(true);
        break;
    }
  };

  setupScrubber();
  setupKeyboard();
  bindEvents();
  post({ type: "ready" });
})();

/* Cineveil Flagship Frontend Controller (v0.3.0)
 * Zero external frameworks, strictly safe DOM APIs, dirty-checked rendering,
 * accessible custom components (CvUI), and iOS-inspired interruptible playback UX.
 */
(function () {
  "use strict";

  const UI = window.CvUI;
  const SPEEDS = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];
  const ASPECTS = [
    ["auto", "Auto"],
    ["fill", "Fill"],
    ["16:9", "16:9"],
    ["16:10", "16:10"],
    ["4:3", "4:3"],
    ["2.35:1", "2.35:1"],
    ["2.39:1", "2.39:1"],
    ["1:1", "1:1"],
  ];
  const WINDOW_PRESETS = [
    ["50%", "50%"],
    ["100%", "100%"],
    ["150%", "150%"],
    ["fit", "Fit"],
    ["step_down", "−10%"],
    ["step_up", "+10%"],
  ];

  const DEFAULT_SETTINGS = {
    volume: 100,
    max_volume: 150,
    muted: false,
    repeat_mode: "none",
    preferred_subtitle_languages: "zh,zho,chi,en,eng,English",
    persist_playback_position: true,
    auto_resume_playback: false,
    show_remaining_time: true,
    controls_hide_delay_secs: 3,
    rewind_step_secs: 10,
    forward_step_secs: 10,
    show_recent: true,
    enqueue_neighboring_files: false,
    glass_mode: "full",
    reduced_motion: false,
    hwdec_mode: "auto_safe",
    hdr_passthrough_hint: true,
    keep_display_awake: true,
    library_folders: [],
    screenshot_dir: null,
  };

  const state = {
    mode: "home",
    homeTab: "recent",
    libraryFilter: "all", // "all" | "video" | "music"
    librarySort: "title", // "title" | "modified" | "size"
    libraryScanning: false,
    libraryLimit: 120,
    settingsTab: "appearance",
    associationsRegistered: false,
    snapshot: null,
    queue: [],
    recent: [],
    library: [],
    playlists: [],
    thumbs: {},
    settings: null,
    telemetry: null,
    isFullscreen: false,
    isPip: false,
    showRemaining: true,
    queueOpen: false,
    modalKind: null, // null | "info" | "settings" | "url" | "save_playlist" | "rename_playlist" | "shortcuts"
    contextOpen: false,
    scrubPointerId: null,
    preDragPosMs: 0,
    scrubRatio: 0,
    lastLiveSeekAt: 0,
    lastSentSeekMs: null,
    osdTimer: null,
    spaceHeldDownAt: null,
    spaceHoldTimer: null,
    spaceBoostActive: false,
    speedBeforeHold: 1.0,
    searchQuery: "",
    homeDirty: false,
    lastPopMuteKey: "",
    settingsModalHooks: null,
    pendingSettingsReset: false,
    // Structural render caches (zero DOM thrashing during playback/scrub!)
    sigChapters: "",
    sigSubTracks: "",
    sigAudioTracks: "",
    sigSpeed: "",
    sigAspect: "",
    sigQueue: "",
    dragQueueFrom: null,
  };

  let volumeSliderCtrl = null;
  let libFilterCtrl = null;
  let libSortCtrl = null;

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

  function fmtBytes(bytes) {
    if (!bytes || bytes <= 0) return "";
    const units = ["B", "KB", "MB", "GB"];
    let val = bytes;
    let idx = 0;
    while (val >= 1024 && idx < units.length - 1) {
      val /= 1024;
      idx++;
    }
    return `${val.toFixed(val >= 100 || idx === 0 ? 0 : 1)} ${units[idx]}`;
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

  function folderBasename(rawPath) {
    const clean = String(rawPath || "").replace(/[\\/]+$/, "");
    const parts = clean.split(/[\\/]/).filter(Boolean);
    return parts[parts.length - 1] || clean;
  }

  function showOsd(text, opts) {
    const pill = el("osdPill");
    const persistent = Boolean(opts && opts.persistent);
    pill.textContent = text;
    pill.classList.toggle("boost", Boolean(opts && opts.boost));
    pill.classList.add("visible");
    if (state.osdTimer) {
      clearTimeout(state.osdTimer);
      state.osdTimer = null;
    }
    if (!persistent) {
      state.osdTimer = setTimeout(() => {
        pill.classList.remove("visible", "boost");
      }, 1350);
    }
  }

  function hideOsd() {
    el("osdPill").classList.remove("visible", "boost");
    if (state.osdTimer) {
      clearTimeout(state.osdTimer);
      state.osdTimer = null;
    }
  }

  function dismissToast(node) {
    if (!node || !node.isConnected || node.classList.contains("leaving")) return;
    const reduced = Boolean(state.settings && state.settings.reduced_motion);
    if (reduced) {
      node.remove();
      return;
    }
    node.classList.add("leaving");
    setTimeout(() => {
      if (node.isConnected) node.remove();
    }, 130);
  }

  function pushToast(message, opts) {
    const stack = el("toastStack");
    const node = document.createElement("div");
    let cls = "toast";
    if (opts && opts.error) cls += " error";
    else if (opts && opts.resume) cls += " resume";
    node.className = cls;

    const dot = document.createElement("span");
    dot.className = "toast-dot";
    node.appendChild(dot);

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
        dismissToast(node);
      });
      node.appendChild(btn);
    }

    const dismiss = document.createElement("button");
    dismiss.type = "button";
    dismiss.className = "toast-dismiss";
    dismiss.setAttribute("aria-label", "Dismiss notification");
    dismiss.appendChild(UI.svgIcon("close"));
    dismiss.addEventListener("click", () => dismissToast(node));
    node.appendChild(dismiss);

    stack.appendChild(node);
    const ttl = (opts && opts.ttlMs) || 5200;
    setTimeout(() => dismissToast(node), ttl);
  }

  function syncOverlayBlocker() {
    const blocked =
      state.mode === "home" ||
      UI.PopoverManager.isOpen() ||
      state.queueOpen ||
      state.modalKind !== null ||
      state.contextOpen ||
      state.scrubPointerId !== null;
    post({ type: "set_hud_blocked", blocked });
  }

  function setMode(mode, silent) {
    state.mode = mode;
    el("app").setAttribute("data-mode", mode);
    UI.PopoverManager.close(false);
    UI.ContextMenu.close();
    UI.TooltipManager.hide();
    if (mode === "home") {
      el("homeShell").classList.remove("is-hidden");
      el("playerStage").classList.add("hidden");
      setQueueOpen(false);
      if (!silent) post({ type: "set_pointer_over_controls", over: false });
      if (state.homeDirty) {
        state.homeDirty = false;
        renderHome();
      }
    } else {
      el("homeShell").classList.add("is-hidden");
      el("playerStage").classList.remove("hidden");
    }
    if (!silent) post({ type: "set_view_mode", mode });
    renderMiniBar();
    syncOverlayBlocker();
  }

  function setQueueOpen(open) {
    state.queueOpen = Boolean(open);
    el("queueDrawer").classList.toggle("is-closed", !state.queueOpen);
    el("playerStage").classList.toggle("queue-open", state.queueOpen);
    el("app").setAttribute("data-queue-open", state.queueOpen ? "true" : "false");
    el("btnQueue").classList.toggle("active-soft", state.queueOpen);
    el("btnQueue").setAttribute("aria-expanded", state.queueOpen ? "true" : "false");
    if (state.queueOpen) {
      UI.PopoverManager.close(false);
    }
    syncOverlayBlocker();
  }

  function closeModal() {
    UI.closeAnySelect(false);
    state.modalKind = null;
    state.settingsModalHooks = null;
    el("app").setAttribute("data-modal-open", "false");
    el("modalBackdrop").classList.add("is-closed");
    UI.FocusTrap.deactivate();
    syncOverlayBlocker();
  }

  function openModal(kind, opts, buildFn) {
    const isRefresh = state.modalKind === kind;
    const prevBody = isRefresh ? el("modalCard").querySelector(".modal-body") : null;
    const prevScroll = prevBody ? prevBody.scrollTop : 0;
    const returnEl = isRefresh ? null : document.activeElement;
    UI.PopoverManager.close(false);
    UI.ContextMenu.close();
    UI.closeAnySelect(false);
    UI.TooltipManager.hide();
    state.modalKind = kind;
    if (kind !== "settings") state.settingsModalHooks = null;
    el("app").setAttribute("data-modal-open", "true");
    const card = el("modalCard");
    card.classList.toggle("wide", Boolean(opts && opts.wide));
    card.textContent = "";
    buildFn(card);
    if (isRefresh && prevScroll > 0) {
      const nextBody = card.querySelector(".modal-body");
      if (nextBody) nextBody.scrollTop = prevScroll;
    }
    el("modalBackdrop").classList.remove("is-closed");
    UI.FocusTrap.activate(card, returnEl);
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
    x.appendChild(UI.svgIcon("close"));
    x.addEventListener("click", closeModal);
    hdr.append(h, x);
    return hdr;
  }

  function applyVisualSettings(settings) {
    if (!settings) return;
    document.documentElement.setAttribute("data-glass", settings.glass_mode || "full");
    document.documentElement.setAttribute(
      "data-reduced-motion",
      settings.reduced_motion ? "true" : "false"
    );
    state.showRemaining = settings.show_remaining_time !== false;
    const rew = settings.rewind_step_secs || 10;
    const fwd = settings.forward_step_secs || 10;
    const rewNode = el("rewindStepText");
    const fwdNode = el("forwardStepText");
    if (rewNode) rewNode.textContent = String(rew);
    if (fwdNode) fwdNode.textContent = String(fwd);
    el("btnRewind10").setAttribute("aria-label", `Rewind ${rew} seconds`);
    el("btnRewind10").setAttribute("data-tooltip", `Rewind ${rew}s (J / Left)`);
    el("btnForward10").setAttribute("aria-label", `Forward ${fwd} seconds`);
    el("btnForward10").setAttribute("data-tooltip", `Forward ${fwd}s (L / Right)`);
    if (volumeSliderCtrl) {
      volumeSliderCtrl.setRange(0, settings.max_volume || 150);
    }
  }

  // ---- Dirty-Checked Player Rendering (Zero DOM Destruction on Ticks!) ----

  function renderVolumeIcons(vol, muted) {
    const mute = Boolean(muted || vol <= 0);
    const low = !mute && vol < 50;
    const high = !mute && vol >= 50;
    const iconName = mute ? "volumeMute" : low ? "volumeLow" : "volumeHigh";
    const key = `${iconName}|${Boolean(muted)}`;
    if (key === state.lastPopMuteKey) return;
    state.lastPopMuteKey = key;

    el("iconVolHigh").classList.toggle("hidden", !high);
    el("iconVolLow").classList.toggle("hidden", !low);
    el("iconVolMute").classList.toggle("hidden", !mute);

    const popMute = el("btnPopMute");
    popMute.classList.toggle("muted", Boolean(muted));
    popMute.textContent = "";
    popMute.appendChild(UI.svgIcon(iconName));
    popMute.setAttribute("aria-label", muted ? "Unmute" : "Mute");
  }

  function renderScrubberVisual(pos, dur, isLive, seeking) {
    const pct = dur > 0 ? Math.min(100, Math.max(0, (pos / dur) * 100)) : 0;
    const pctStr = `${pct.toFixed(3)}%`;
    el("timeElapsed").textContent = fmtTime(pos);
    el("liveStreamBadge").classList.toggle("hidden", !isLive);
    el("timeRemaining").classList.toggle("hidden", isLive);
    el("timeRemaining").textContent = state.showRemaining
      ? `-${fmtTime(Math.max(0, dur - pos))}`
      : fmtTime(dur);

    const wrap = el("scrubberWrap");
    wrap.classList.toggle("non-seekable", dur <= 0 || isLive);
    wrap.classList.toggle("seeking", Boolean(seeking) && state.scrubPointerId === null);
    el("scrubberFill").style.width = pctStr;
    el("scrubberThumb").style.left = pctStr;
    wrap.setAttribute("aria-valuenow", String(Math.round(pct)));
    wrap.setAttribute("aria-valuetext", `${fmtTime(pos)} of ${fmtTime(dur)}`);
  }

  // Ultra-lightweight hot path for ~8 Hz `RustToUi::Tick` updates (zero full-HUD churn)
  function renderTickOnly() {
    const s = state.snapshot;
    if (!s) return;
    const dur = Math.max(0, s.duration_ms || 0);
    const isLive = dur === 0 && !s.seekable && (s.state === "playing" || s.state === "buffering");
    const pos = state.scrubPointerId !== null ? Math.round(state.scrubRatio * dur) : Math.max(0, s.position_ms || 0);
    renderScrubberVisual(pos, dur, isLive, s.seeking);

    el("bufferingPill").classList.toggle("hidden", !s.buffering);
    if (s.buffering) {
      el("bufferingText").textContent = `Buffering ${s.buffering_percent}%`;
    }

    const curChap =
      s.current_chapter_index !== null &&
      s.current_chapter_index !== undefined &&
      Array.isArray(s.chapters) &&
      s.chapters[s.current_chapter_index]
        ? s.chapters[s.current_chapter_index].title
        : "";
    const chapSub = el("mediaChapterSub");
    if (chapSub.textContent !== curChap) {
      chapSub.textContent = curChap;
      chapSub.classList.toggle("hidden", !curChap);
      renderChaptersIfChanged(s);
    }
  }

  function renderPlaybackTick() {
    const s = state.snapshot;
    if (!s) return;

    const playing = s.state === "playing";
    const hasError = s.state === "error" && Boolean(s.last_error);
    const isIdle = s.state === "idle";

    // Dual-layer Play / Pause crossfade
    el("iconCenterPlay").classList.toggle("glyph-hidden", playing);
    el("iconCenterPause").classList.toggle("glyph-hidden", !playing);
    el("btnCenterPlay").setAttribute("aria-label", playing ? "Pause" : "Play");

    // Hide center orbs cleanly when error card or idle state is displayed (DEF-P0-03!)
    el("centerCluster").classList.toggle("hidden", hasError || isIdle);
    el("playerErrorCard").classList.toggle("hidden", !hasError);
    if (hasError) {
      el("playerErrorFile").textContent = s.current_title || s.current_location || "";
      el("playerErrorMsg").textContent = s.last_error;
    }

    // Serene audio-only cinema stage when playing music/audio files
    const showAudioBackdrop = Boolean(s.is_audio_only) && !hasError && !isIdle;
    el("audioStageBackdrop").classList.toggle("hidden", !showAudioBackdrop);
    if (showAudioBackdrop) {
      el("audioStageTitle").textContent = s.current_title || "Cineveil Audio";
      const loc = String(s.current_location || "");
      const extMatch = loc.match(/\.([a-z0-9]{2,5})$/i);
      el("audioStagePill").textContent = extMatch ? extMatch[1].toUpperCase() : "AUDIO";
      const subParts = [];
      if (/^[a-zA-Z]+:\/\//.test(loc)) {
        try {
          subParts.push(new URL(loc).host || "Audio stream");
        } catch {
          subParts.push("Audio stream");
        }
      } else {
        const cleanParts = loc.replace(/^\\\\\?\\/, "").split(/[\\/]/).filter(Boolean);
        if (cleanParts.length >= 2) subParts.push(cleanParts[cleanParts.length - 2]);
      }
      if ((s.duration_ms || 0) > 0) subParts.push(fmtTime(s.duration_ms));
      el("audioStageSub").textContent = subParts.join(" · ") || "Audio playback";
    }

    el("mediaTitle").textContent = s.current_title || "Cineveil";
    const curChap =
      s.current_chapter_index !== null &&
      s.current_chapter_index !== undefined &&
      Array.isArray(s.chapters) &&
      s.chapters[s.current_chapter_index]
        ? s.chapters[s.current_chapter_index].title
        : "";
    const chapSub = el("mediaChapterSub");
    chapSub.textContent = curChap;
    chapSub.classList.toggle("hidden", !curChap);

    el("bufferingPill").classList.toggle("hidden", !s.buffering);
    if (s.buffering) {
      el("bufferingText").textContent = `Buffering ${s.buffering_percent}%`;
    }

    // Auto-hide class synced from Rust ControlsState
    const hideHud = Boolean(s.controls_hidden) && !hasError;
    el("playerStage").classList.toggle("controls-hidden", hideHud);
    if (hideHud) UI.TooltipManager.hide();

    // Scrubber & Timestamps
    const dur = Math.max(0, s.duration_ms || 0);
    const isLive = dur === 0 && !s.seekable && (s.state === "playing" || s.state === "buffering");
    const pos = state.scrubPointerId !== null ? Math.round(state.scrubRatio * dur) : Math.max(0, s.position_ms || 0);
    renderScrubberVisual(pos, dur, isLive, s.seeking);

    // Fullscreen & PiP states
    el("playerStage").setAttribute("data-pip", state.isPip ? "true" : "false");
    el("iconFsEnter").classList.toggle("hidden", state.isFullscreen);
    el("iconFsExit").classList.toggle("hidden", !state.isFullscreen);
    el("labelFullscreenTop").textContent = state.isFullscreen ? "Exit" : "Fullscreen";
    el("moreFullscreenLabel").textContent = state.isFullscreen ? "Exit fullscreen" : "Enter fullscreen";
    el("btnPip").classList.toggle("active-amber", state.isPip);

    // Volume / Speed / Sync labels
    if (volumeSliderCtrl) {
      volumeSliderCtrl.setRange(0, s.max_volume || 150);
      if (!volumeSliderCtrl.isDragging()) {
        volumeSliderCtrl.setValue(s.volume);
      }
      volumeSliderCtrl.setMuted(s.muted);
    }
    el("volumeLabel").textContent = s.muted ? "Muted" : `${s.volume}%`;
    el("volBoostNote").classList.toggle("hidden", s.volume <= 100);
    el("btnVolume").classList.toggle("active-soft", s.muted);
    renderVolumeIcons(s.volume, s.muted);

    const speedNum = Number(s.speed || 1.0);
    const speedDisplay = Number.isInteger(speedNum) ? `${speedNum}×` : `${Number(speedNum.toFixed(2))}×`;
    el("btnSpeed").textContent = speedDisplay;
    el("btnSpeed").classList.toggle("active-amber", Math.abs(speedNum - 1.0) > 0.01);
    el("speedReadout").textContent = `${speedNum.toFixed(2)}×`;
    el("btnSpeedReset").classList.toggle("hidden", Math.abs(speedNum - 1.0) < 0.01);

    el("aspectLabel").textContent =
      s.aspect_ratio === "auto" ? "Auto" : s.aspect_ratio === "fill" ? "Fill" : s.aspect_ratio;
    el("subDelayLabel").textContent = `${s.subtitle_delay_ms >= 0 ? "+" : ""}${s.subtitle_delay_ms} ms`;
    el("btnSubDelayReset").classList.toggle("hidden", s.subtitle_delay_ms === 0);
    el("audioDelayLabel").textContent = `${s.audio_delay_ms >= 0 ? "+" : ""}${s.audio_delay_ms} ms`;
    el("btnAudioDelayReset").classList.toggle("hidden", s.audio_delay_ms === 0);

    el("btnPrevTrack").disabled = !s.can_previous;
    el("btnNextTrack").disabled = !s.can_next;

    const isHdr = Boolean(state.telemetry && state.telemetry.is_hdr);
    el("hdrPill").classList.toggle("hidden", !isHdr);

    // Structural sections updated ONLY when their signature changes
    renderChaptersIfChanged(s);
    renderTrackMenusIfChanged(s);
    renderSpeedMenuIfChanged(speedNum);
    renderAspectGridIfChanged(s.aspect_ratio || "auto");
    renderQueueDrawerIfChanged(s);
    renderMiniBar();
  }

  function renderChaptersIfChanged(s) {
    const dur = Math.max(0, s.duration_ms || 0);
    const chaps = Array.isArray(s.chapters) ? s.chapters : [];
    const sig = `${dur}|${s.current_chapter_index}|` + chaps.map((c) => `${c.start_ms}:${c.title}`).join("|");
    if (sig === state.sigChapters) return;
    state.sigChapters = sig;

    const ticks = el("chapterTicks");
    ticks.textContent = "";
    if (dur > 0 && chaps.length > 0) {
      for (const ch of chaps) {
        if (ch.start_ms > 0 && ch.start_ms < dur) {
          const t = document.createElement("div");
          t.className = "chapter-tick";
          t.style.left = `${((ch.start_ms / dur) * 100).toFixed(3)}%`;
          ticks.appendChild(t);
        }
      }
    }

    const btnMoreCh = el("btnMoreChapters");
    const panel = el("moreChaptersPanel");
    btnMoreCh.classList.toggle("hidden", chaps.length === 0);
    el("chaptersCountBadge").textContent = String(chaps.length);
    panel.textContent = "";
    if (chaps.length === 0) {
      panel.classList.add("hidden");
      return;
    }
    chaps.forEach((ch, idx) => {
      const row = document.createElement("button");
      row.type = "button";
      row.className = "menu-row" + (s.current_chapter_index === idx ? " selected" : "");
      const lead = document.createElement("span");
      lead.className = "menu-row-lead";
      const lbl = document.createElement("span");
      lbl.textContent = ch.title || `Chapter ${idx + 1}`;
      lead.appendChild(lbl);
      const ts = document.createElement("span");
      ts.className = "tabular";
      ts.style.fontSize = "11.5px";
      ts.style.color = "var(--cv-ink-muted)";
      ts.textContent = fmtTime(ch.start_ms);
      row.append(lead, ts);
      row.addEventListener("click", () => {
        post({ type: "jump_to_chapter", index: idx });
        UI.PopoverManager.close(false);
      });
      panel.appendChild(row);
    });
  }

  function renderTrackMenusIfChanged(s) {
    const subTracks = (s.tracks || []).filter((t) => t.kind === "subtitle");
    const audioTracks = (s.tracks || []).filter((t) => t.kind === "audio");
    const subActive = subTracks.some((t) => t.selected);
    el("btnSubtitles").classList.toggle("active-amber", subActive);

    const subSig = subTracks.map((t) => `${t.id}:${t.selected}:${t.title}:${t.language}:${t.codec}:${t.external}`).join("|");
    if (subSig !== state.sigSubTracks) {
      state.sigSubTracks = subSig;
      buildTrackList("subtitleList", subTracks, true, (id) => {
        post({ type: "set_subtitle_track", track_id: id });
        UI.PopoverManager.close(true);
      });
    }

    const audSig = audioTracks.map((t) => `${t.id}:${t.selected}:${t.title}:${t.language}:${t.codec}`).join("|");
    if (audSig !== state.sigAudioTracks) {
      state.sigAudioTracks = audSig;
      buildTrackList("audioList", audioTracks, false, (id) => {
        post({ type: "set_audio_track", track_id: id });
        UI.PopoverManager.close(true);
      });
    }
  }

  function buildTrackList(containerId, tracks, allowOff, onSelect) {
    const box = el(containerId);
    box.textContent = "";
    if (allowOff) {
      const noneSelected = !tracks.some((t) => t.selected);
      const offBtn = document.createElement("button");
      offBtn.type = "button";
      offBtn.className = "menu-row" + (noneSelected ? " selected" : "");
      const lead = document.createElement("span");
      lead.className = "menu-row-lead";
      const lbl = document.createElement("span");
      lbl.textContent = "Off";
      lead.appendChild(lbl);
      offBtn.appendChild(lead);
      if (noneSelected) offBtn.appendChild(UI.svgIcon("check", "cv-select-check"));
      offBtn.addEventListener("click", () => onSelect(null));
      box.appendChild(offBtn);
    }
    if (tracks.length === 0) {
      const empty = document.createElement("div");
      empty.className = "menu-empty";
      empty.textContent = allowOff ? "No subtitle tracks detected" : "No audio tracks detected";
      box.appendChild(empty);
      return;
    }
    for (const tr of tracks) {
      const row = document.createElement("button");
      row.type = "button";
      row.className = "menu-row" + (tr.selected ? " selected" : "");
      const lead = document.createElement("span");
      lead.className = "menu-row-lead";
      const label = document.createElement("span");
      const parts = [];
      if (tr.title) parts.push(tr.title);
      if (tr.language) parts.push(tr.language.toUpperCase());
      if (parts.length === 0) parts.push(`Track ${tr.id}`);
      label.textContent = parts.join(" · ");
      lead.appendChild(label);
      row.appendChild(lead);

      const trail = document.createElement("span");
      trail.className = "menu-row-trail";
      if (tr.external) {
        const ext = document.createElement("span");
        ext.className = "cv-badge";
        ext.textContent = "EXT";
        trail.appendChild(ext);
      }
      if (tr.codec) {
        const tag = document.createElement("span");
        tag.className = "cv-badge";
        tag.textContent = tr.codec.toUpperCase();
        trail.appendChild(tag);
      }
      if (tr.selected) trail.appendChild(UI.svgIcon("check", "cv-select-check"));
      row.appendChild(trail);

      row.addEventListener("click", () => onSelect(tr.id));
      box.appendChild(row);
    }
  }

  function renderSpeedMenuIfChanged(currentSpeed) {
    const sig = currentSpeed.toFixed(2);
    if (sig === state.sigSpeed) return;
    state.sigSpeed = sig;
    const box = el("speedList");
    box.textContent = "";
    for (const sp of SPEEDS) {
      const selected = Math.abs(currentSpeed - sp) < 0.02;
      const row = document.createElement("button");
      row.type = "button";
      row.className = "menu-row" + (selected ? " selected" : "");
      const lead = document.createElement("span");
      lead.className = "menu-row-lead";
      const lbl = document.createElement("span");
      lbl.textContent = sp === 1.0 ? "1× · Normal" : `${sp}×`;
      lead.appendChild(lbl);
      row.appendChild(lead);
      if (selected) row.appendChild(UI.svgIcon("check", "cv-select-check"));
      row.addEventListener("click", () => {
        post({ type: "set_speed", speed: sp });
        showOsd(`Speed ${sp}×`);
        UI.PopoverManager.close(true);
      });
      box.appendChild(row);
    }
  }

  function renderAspectGridIfChanged(currentAspect) {
    if (currentAspect === state.sigAspect) return;
    state.sigAspect = currentAspect;
    const grid = el("aspectGrid");
    grid.textContent = "";
    for (const [val, label] of ASPECTS) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "aspect-pill" + (currentAspect === val ? " selected" : "");
      btn.textContent = label;
      btn.addEventListener("click", () => {
        post({ type: "set_aspect_ratio", aspect: val });
      });
      grid.appendChild(btn);
    }
  }

  function populateWindowSizeGrid() {
    const grid = el("windowSizeGrid");
    if (!grid || grid.childElementCount > 0) return;
    for (const [preset, label] of WINDOW_PRESETS) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "aspect-pill";
      btn.textContent = label;
      btn.addEventListener("click", () => {
        post({ type: "resize_window_preset", preset });
      });
      grid.appendChild(btn);
    }
  }

  function renderQueueDrawerIfChanged(s) {
    const items = state.queue || [];
    const sig =
      `${s ? s.current_index : -1}|${s ? s.shuffle : false}|${s ? s.repeat_mode : "none"}|` +
      items.map((q) => `${q.slot_id}:${q.media.title}`).join("|");
    if (sig === state.sigQueue) return;
    state.sigQueue = sig;

    el("queueCountBadge").textContent = String(items.length);
    if (s) {
      const shBtn = el("btnQueueShuffle");
      shBtn.classList.toggle("active-amber", Boolean(s.shuffle));
      shBtn.setAttribute("aria-pressed", s.shuffle ? "true" : "false");
      const repLabels = { none: "Repeat: Off", list: "Repeat: All", track: "Repeat: One" };
      const repBtn = el("btnQueueRepeat");
      repBtn.textContent = repLabels[s.repeat_mode] || "Repeat: Off";
      repBtn.classList.toggle("active-amber", s.repeat_mode && s.repeat_mode !== "none");
    }
    el("btnQueueSavePlaylist").disabled = items.length === 0;
    el("btnQueueClear").disabled = items.length === 0;

    const list = el("queueList");
    list.textContent = "";
    if (items.length === 0) {
      const empty = document.createElement("div");
      empty.className = "menu-empty";
      empty.style.textAlign = "center";
      empty.style.padding = "32px 16px";
      empty.textContent = "Your play queue is empty. Click Add or drop files into the window.";
      list.appendChild(empty);
      return;
    }

    items.forEach((item, idx) => {
      const active = Boolean(s && s.current_index === idx);
      const row = document.createElement("div");
      row.className = "queue-item" + (active ? " active" : "");
      row.draggable = true;

      row.addEventListener("dragstart", (e) => {
        state.dragQueueFrom = idx;
        if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
      });
      row.addEventListener("dragover", (e) => {
        e.preventDefault();
        row.classList.add("drag-over");
      });
      row.addEventListener("dragleave", () => row.classList.remove("drag-over"));
      row.addEventListener("drop", (e) => {
        e.preventDefault();
        row.classList.remove("drag-over");
        if (state.dragQueueFrom !== null && state.dragQueueFrom !== idx) {
          post({ type: "move_queue_item", from: state.dragQueueFrom, to: idx });
        }
        state.dragQueueFrom = null;
      });
      row.addEventListener("dragend", () => {
        state.dragQueueFrom = null;
        row.classList.remove("drag-over");
      });

      const num = document.createElement("span");
      num.className = "queue-idx tabular";
      if (active) {
        num.appendChild(UI.svgIcon("play"));
        num.querySelector("svg").style.width = "13.5px";
        num.querySelector("svg").style.height = "13.5px";
      } else {
        num.textContent = String(idx + 1);
      }

      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "queue-item-btn";
      const title = document.createElement("div");
      title.className = "queue-item-title";
      title.textContent = item.media.title || item.media.location;
      const sub = document.createElement("div");
      sub.className = "queue-item-sub";
      sub.textContent = shortLocationMeta(item.media.location);
      btn.append(title, sub);
      btn.addEventListener("click", () => post({ type: "play_queue_index", index: idx }));

      const actions = document.createElement("div");
      actions.className = "queue-item-actions";

      const up = document.createElement("button");
      up.type = "button";
      up.className = "queue-act-btn";
      up.disabled = idx === 0;
      up.setAttribute("aria-label", "Move up");
      up.appendChild(UI.svgIcon("arrowUp"));
      up.addEventListener("click", () => post({ type: "move_queue_item", from: idx, to: idx - 1 }));

      const down = document.createElement("button");
      down.type = "button";
      down.className = "queue-act-btn";
      down.disabled = idx === items.length - 1;
      down.setAttribute("aria-label", "Move down");
      down.appendChild(UI.svgIcon("arrowDown"));
      down.addEventListener("click", () => post({ type: "move_queue_item", from: idx, to: idx + 1 }));

      const rm = document.createElement("button");
      rm.type = "button";
      rm.className = "queue-act-btn rm";
      rm.setAttribute("aria-label", "Remove from queue");
      rm.appendChild(UI.svgIcon("close"));
      rm.addEventListener("click", () => post({ type: "remove_queue_slot", slot_id: item.slot_id }));

      actions.append(up, down, rm);
      row.append(num, btn, actions);

      row.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        UI.ContextMenu.open(e.clientX, e.clientY, [
          { icon: "play", label: "Play now", onSelect: () => post({ type: "play_queue_index", index: idx }) },
          {
            icon: "arrowUp",
            label: "Move up",
            disabled: idx === 0,
            onSelect: () => post({ type: "move_queue_item", from: idx, to: idx - 1 }),
          },
          {
            icon: "arrowDown",
            label: "Move down",
            disabled: idx === items.length - 1,
            onSelect: () => post({ type: "move_queue_item", from: idx, to: idx + 1 }),
          },
          { separator: true },
          {
            icon: "external",
            label: "Reveal in Explorer",
            onSelect: () => post({ type: "reveal_in_explorer", path: item.media.location }),
          },
          {
            icon: "trash",
            label: "Remove from queue",
            danger: true,
            onSelect: () => post({ type: "remove_queue_slot", slot_id: item.slot_id }),
          },
        ]);
      });

      list.appendChild(row);
    });
  }

  function renderMiniBar() {
    const s = state.snapshot;
    const bar = el("miniReturnBar");
    const active = state.mode === "home" && s && s.state !== "idle" && Boolean(s.current_title);
    bar.classList.toggle("hidden", !active);
    el("app").setAttribute("data-mini-bar", active ? "true" : "false");
    if (!active) return;

    const playing = s.state === "playing";
    el("iconMiniPlay").classList.toggle("hidden", playing);
    el("iconMiniPause").classList.toggle("hidden", !playing);
    el("btnMiniToggle").setAttribute("aria-label", playing ? "Pause" : "Play");
    el("miniTitle").textContent = s.current_title;
    const dur = Math.max(0, s.duration_ms || 0);
    const pos = Math.max(0, s.position_ms || 0);
    el("miniTime").textContent = dur > 0 ? `${fmtTime(pos)} / ${fmtTime(dur)}` : fmtTime(pos);
    const pct = dur > 0 ? Math.min(100, Math.max(0, (pos / dur) * 100)) : 0;
    el("miniProgressFill").style.width = `${pct.toFixed(2)}%`;
    el("btnMiniPrev").disabled = !s.can_previous;
    el("btnMiniNext").disabled = !s.can_next;
  }

  // ---- Home Workspace Rendering (Recent / Library / Playlists) ----

  function syncNavCounts() {
    el("navCountRecent").textContent = String((state.recent || []).length);
    el("navCountLibrary").textContent = String((state.library || []).length);
    el("navCountPlaylists").textContent = String((state.playlists || []).length);
  }

  function buildEmptyState(cfg) {
    const box = document.createElement("div");
    box.className = "empty-stage";
    const ring = document.createElement("div");
    ring.className = "empty-icon-ring";
    ring.appendChild(UI.svgIcon(cfg.icon || "film"));
    const h = document.createElement("h2");
    h.textContent = cfg.heading;
    const p = document.createElement("p");
    p.textContent = cfg.copy;
    const actions = document.createElement("div");
    actions.className = "empty-actions";

    for (const act of cfg.actions || []) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = act.primary ? "btn-primary" : "btn-secondary";
      if (act.icon) btn.appendChild(UI.svgIcon(act.icon));
      const lbl = document.createElement("span");
      lbl.textContent = act.label;
      btn.appendChild(lbl);
      btn.addEventListener("click", act.onClick);
      actions.appendChild(btn);
    }

    box.append(ring, h, p, actions);
    return box;
  }

  function buildSearchEmpty(query) {
    return buildEmptyState({
      icon: "search",
      heading: `No matches for "${query}"`,
      copy: "Try a shorter keyword or clear the search filter to browse your full screening room.",
      actions: [
        {
          label: "Clear search",
          primary: true,
          onClick: () => {
            state.searchQuery = "";
            el("searchInput").value = "";
            el("btnSearchClear").classList.add("hidden");
            renderHome();
          },
        },
      ],
    });
  }

  function buildMediaTile(opts) {
    const tile = document.createElement("div");
    tile.className = "media-tile";

    const clickBtn = document.createElement("button");
    clickBtn.type = "button";
    clickBtn.className = "media-tile-click";
    clickBtn.setAttribute("aria-label", `Play ${opts.title}`);
    clickBtn.addEventListener("click", opts.onPlay);

    const poster = document.createElement("div");
    poster.className = "tile-poster";
    if (opts.thumbUrl && !opts.isAudio) {
      const img = document.createElement("img");
      img.src = opts.thumbUrl;
      img.alt = "";
      img.loading = "lazy";
      img.decoding = "async";
      img.addEventListener("error", () => {
        img.remove();
        poster.prepend(UI.svgIcon(opts.isAudio ? "music" : "film", "tile-poster-fallback"));
      });
      poster.appendChild(img);
    } else {
      poster.appendChild(UI.svgIcon(opts.isAudio ? "music" : "film", "tile-poster-fallback"));
    }

    const hoverOverlay = document.createElement("div");
    hoverOverlay.className = "tile-play-hover";
    const playOrb = document.createElement("span");
    playOrb.className = "tile-play-orb";
    playOrb.appendChild(UI.svgIcon("play"));
    hoverOverlay.appendChild(playOrb);
    poster.appendChild(hoverOverlay);

    if (opts.durationMs > 0) {
      const badge = document.createElement("span");
      badge.className = "tile-badge tabular";
      badge.textContent = fmtTime(opts.durationMs);
      poster.appendChild(badge);
    }

    if (opts.resumeMs > 0 && opts.durationMs > 0) {
      const pWrap = document.createElement("div");
      pWrap.className = "tile-progress";
      const pFill = document.createElement("div");
      pFill.className = "tile-progress-fill";
      const pct = Math.min(100, Math.max(3, (opts.resumeMs / opts.durationMs) * 100));
      pFill.style.width = `${pct.toFixed(1)}%`;
      pWrap.appendChild(pFill);
      poster.appendChild(pWrap);
    }

    clickBtn.appendChild(poster);

    const meta = document.createElement("div");
    meta.className = "tile-meta";
    const textCol = document.createElement("div");
    textCol.className = "tile-meta-text";
    const titleNode = document.createElement("div");
    titleNode.className = "tile-title";
    titleNode.textContent = opts.title;
    const subNode = document.createElement("div");
    subNode.className = "tile-sub";
    subNode.textContent = opts.subtitle;
    textCol.append(titleNode, subNode);

    const menuBtn = document.createElement("button");
    menuBtn.type = "button";
    menuBtn.className = "tile-menu-btn";
    menuBtn.setAttribute("aria-label", `More actions for ${opts.title}`);
    menuBtn.appendChild(UI.svgIcon("more"));
    menuBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      const r = menuBtn.getBoundingClientRect();
      UI.ContextMenu.open(r.left, r.bottom + 4, opts.contextItems);
    });

    meta.append(textCol, menuBtn);
    tile.append(clickBtn, meta);

    tile.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      UI.ContextMenu.open(e.clientX, e.clientY, opts.contextItems);
    });

    return tile;
  }

  function renderHome() {
    syncNavCounts();
    const container = el("homeContent");
    container.textContent = "";

    const tabTitles = { recent: "Recent", library: "Library", playlists: "Playlists" };
    el("homeTabTitle").textContent = tabTitles[state.homeTab] || "Recent";
    document.querySelectorAll(".nav-item[data-tab]").forEach((btn) => {
      btn.setAttribute("aria-current", btn.dataset.tab === state.homeTab ? "page" : "false");
    });

    const query = state.searchQuery.trim().toLowerCase();

    function rankSearchMatch(text, q) {
      if (!q) return 0;
      const lower = String(text || "").toLowerCase();
      const idx = lower.indexOf(q);
      if (idx < 0) return Number.POSITIVE_INFINITY;
      if (q.includes(" ")) return idx;
      const words = lower.split(/[\s._\-\\/]+/).filter(Boolean);
      const wordIndices = words.map((w) => w.indexOf(q)).filter((i) => i >= 0);
      const wordRank =
        wordIndices.length > 0 ? wordIndices.reduce((a, b) => a + b, 0) / wordIndices.length : idx;
      return idx * 0.1 + wordRank;
    }

    if (state.homeTab === "recent") {
      const allRecent = state.recent || [];
      let items = allRecent.filter(
        (r) => !query || r.title.toLowerCase().includes(query) || r.source_id.toLowerCase().includes(query)
      );
      if (query) {
        items = items
          .slice()
          .sort(
            (a, b) =>
              Math.min(rankSearchMatch(a.title, query), rankSearchMatch(a.source_id, query) + 5) -
              Math.min(rankSearchMatch(b.title, query), rankSearchMatch(b.source_id, query) + 5)
          );
      }
      if (allRecent.length === 0) {
        container.appendChild(
          buildEmptyState({
            icon: "film",
            heading: "Ready for your next screening",
            copy: "Drop any video, audio file, playlist, or folder onto this window, or choose a file to start watching.",
            actions: [
              { label: "Open media file", icon: "folder", primary: true, onClick: () => post({ type: "pick_files" }) },
              { label: "Open stream URL", icon: "link", primary: false, onClick: openUrlModal },
            ],
          })
        );
        return;
      }
      if (items.length === 0) {
        container.appendChild(buildSearchEmpty(state.searchQuery.trim()));
        return;
      }

      const bar = document.createElement("div");
      bar.className = "section-bar";
      const h = document.createElement("h2");
      h.className = "section-heading";
      h.textContent = "Recently played";
      const clearBtn = document.createElement("button");
      clearBtn.type = "button";
      clearBtn.className = "btn-ghost danger";
      clearBtn.textContent = "Clear history";
      clearBtn.addEventListener("click", () => post({ type: "clear_recent" }));
      bar.append(h, clearBtn);
      container.appendChild(bar);

      const grid = document.createElement("div");
      grid.className = "media-grid";
      for (const entry of items) {
        const durMs = entry.duration_ms || (entry.media_record ? entry.media_record.duration_ms || 0 : 0);
        const resumeMs = entry.resume_position_ms || 0;
        const isAudio = entry.media_record && entry.media_record.media_kind === "music";
        const isUrl = /^[a-zA-Z]+:\/\//.test(entry.source_id);
        let subtitle = entry.subtitle || shortLocationMeta(entry.source_id);
        if (resumeMs > 0 && durMs > 0) {
          subtitle = `Resume ${fmtTime(resumeMs)} · ${subtitle}`;
        }
        grid.appendChild(
          buildMediaTile({
            title: entry.title,
            subtitle,
            thumbUrl: state.thumbs && state.thumbs[entry.source_id],
            durationMs: durMs,
            resumeMs,
            isAudio,
            onPlay: () => post({ type: "open_locations", locations: [entry.source_id], start_index: 0 }),
            contextItems: [
              {
                icon: "play",
                label: "Play",
                onSelect: () => post({ type: "open_locations", locations: [entry.source_id], start_index: 0 }),
              },
              {
                icon: "plus",
                label: "Add to play queue",
                onSelect: () => post({ type: "enqueue_locations", locations: [entry.source_id] }),
              },
              { separator: true },
              {
                icon: "external",
                label: "Reveal in Explorer",
                disabled: isUrl,
                onSelect: () => post({ type: "reveal_in_explorer", path: entry.source_id }),
              },
              {
                icon: "trash",
                label: "Remove from recent",
                danger: true,
                onSelect: () => post({ type: "remove_recent_entry", id: entry.id }),
              },
            ],
          })
        );
      }
      container.appendChild(grid);
    } else if (state.homeTab === "library") {
      const folders = (state.settings && state.settings.library_folders) || [];

      const bar = document.createElement("div");
      bar.className = "section-bar";
      const h = document.createElement("h2");
      h.className = "section-heading";
      h.textContent = "Local media folders";
      if (state.libraryScanning) {
        const badge = document.createElement("span");
        badge.className = "cv-badge amber";
        badge.textContent = "Scanning...";
        h.appendChild(badge);
      }

      const actions = document.createElement("div");
      actions.style.display = "flex";
      actions.style.gap = "8px";
      const addBtn = document.createElement("button");
      addBtn.type = "button";
      addBtn.className = "btn-secondary";
      addBtn.append(UI.svgIcon("plus"), document.createTextNode("Add folder"));
      addBtn.addEventListener("click", () => post({ type: "pick_library_folder" }));
      actions.appendChild(addBtn);

      if (state.libraryScanning) {
        const cancelBtn = document.createElement("button");
        cancelBtn.type = "button";
        cancelBtn.className = "btn-ghost danger";
        cancelBtn.textContent = "Cancel scan";
        cancelBtn.addEventListener("click", () => post({ type: "cancel_library_scan" }));
        actions.appendChild(cancelBtn);
      } else if (folders.length > 0) {
        const rescanBtn = document.createElement("button");
        rescanBtn.type = "button";
        rescanBtn.className = "btn-ghost";
        rescanBtn.append(UI.svgIcon("refresh"), document.createTextNode("Rescan"));
        rescanBtn.addEventListener("click", () => post({ type: "rescan_library" }));
        actions.appendChild(rescanBtn);
      }
      bar.append(h, actions);
      container.appendChild(bar);

      if (folders.length > 0) {
        const chipBar = document.createElement("div");
        chipBar.className = "folder-chips";
        for (const f of folders) {
          const chip = document.createElement("span");
          chip.className = "folder-chip";
          chip.setAttribute("data-tooltip", f);
          const lbl = document.createElement("span");
          lbl.textContent = folderBasename(f);
          const rm = document.createElement("button");
          rm.type = "button";
          rm.className = "folder-chip-rm";
          rm.setAttribute("aria-label", `Remove folder ${folderBasename(f)}`);
          rm.appendChild(UI.svgIcon("close"));
          rm.addEventListener("click", () => post({ type: "remove_library_folder", path: f }));
          chip.append(lbl, rm);
          chipBar.appendChild(chip);
        }
        container.appendChild(chipBar);
      }

      const allLib = state.library || [];
      if (allLib.length === 0) {
        container.appendChild(
          buildEmptyState({
            icon: "folder",
            heading: "No library folders indexed yet",
            copy: "Add a Movies or Videos folder to index your local collection on demand—zero background services.",
            actions: [
              {
                label: "Add media folder",
                icon: "folder",
                primary: true,
                onClick: () => post({ type: "pick_library_folder" }),
              },
              {
                label: "Open single file",
                icon: "file",
                primary: false,
                onClick: () => post({ type: "pick_files" }),
              },
            ],
          })
        );
        return;
      }

      // Filter & Sort bar (using accessible CvSegmented & CvSelect!)
      const ctrlBar = document.createElement("div");
      ctrlBar.className = "library-controls-bar";
      libFilterCtrl = UI.createSegmented({
        ariaLabel: "Filter media type",
        value: state.libraryFilter,
        options: [
          { value: "all", label: "All" },
          { value: "video", label: "Videos" },
          { value: "music", label: "Audio" },
        ],
        onChange: (v) => {
          state.libraryFilter = v;
          state.libraryLimit = 120;
          renderHome();
        },
      });
      libSortCtrl = UI.createSelect({
        ariaLabel: "Sort library",
        value: state.librarySort,
        defaultValue: "title",
        options: [
          { value: "title", label: "Sort: Title (A–Z)" },
          { value: "modified", label: "Sort: Recently modified" },
          { value: "size", label: "Sort: Largest first" },
        ],
        onChange: (v) => {
          state.librarySort = v;
          renderHome();
        },
      });
      ctrlBar.append(libFilterCtrl.el, libSortCtrl.el);
      container.appendChild(ctrlBar);

      let items = allLib.filter((m) => {
        if (state.libraryFilter !== "all" && m.media_kind !== state.libraryFilter) return false;
        if (query && !m.title.toLowerCase().includes(query) && !m.path.toLowerCase().includes(query)) {
          return false;
        }
        return true;
      });
      if (items.length === 0) {
        container.appendChild(
          query
            ? buildSearchEmpty(state.searchQuery.trim())
            : buildEmptyState({
                icon: "film",
                heading: "No items match this filter",
                copy: "Switch back to All to see every indexed media file.",
                actions: [
                  {
                    label: "Show all",
                    primary: true,
                    onClick: () => {
                      state.libraryFilter = "all";
                      renderHome();
                    },
                  },
                ],
              })
        );
        return;
      }

      const compareBySort = (a, b) => {
        if (state.librarySort === "modified") return (b.date_added_unix_ms || 0) - (a.date_added_unix_ms || 0);
        if (state.librarySort === "size") return (b.size_bytes || 0) - (a.size_bytes || 0);
        return a.title.localeCompare(b.title);
      };
      items = items.slice().sort((a, b) => {
        if (query) {
          const rankDiff =
            Math.min(rankSearchMatch(a.title, query), rankSearchMatch(a.path, query) + 5) -
            Math.min(rankSearchMatch(b.title, query), rankSearchMatch(b.path, query) + 5);
          if (rankDiff !== 0) return rankDiff;
        }
        return compareBySort(a, b);
      });

      const grid = document.createElement("div");
      grid.className = "media-grid";
      const visibleCount = Math.min(items.length, state.libraryLimit);
      for (const rec of items.slice(0, visibleCount)) {
        const sizeStr = fmtBytes(rec.size_bytes);
        const locMeta = shortLocationMeta(rec.path);
        grid.appendChild(
          buildMediaTile({
            title: rec.title,
            subtitle: sizeStr ? `${locMeta} · ${sizeStr}` : locMeta,
            thumbUrl: state.thumbs && state.thumbs[rec.path],
            durationMs: rec.duration_ms || 0,
            resumeMs: 0,
            isAudio: rec.media_kind === "music",
            onPlay: () => post({ type: "open_locations", locations: [rec.path], start_index: 0 }),
            contextItems: [
              {
                icon: "play",
                label: "Play",
                onSelect: () => post({ type: "open_locations", locations: [rec.path], start_index: 0 }),
              },
              {
                icon: "plus",
                label: "Add to play queue",
                onSelect: () => post({ type: "enqueue_locations", locations: [rec.path] }),
              },
              { separator: true },
              {
                icon: "external",
                label: "Reveal in Explorer",
                onSelect: () => post({ type: "reveal_in_explorer", path: rec.path }),
              },
            ],
          })
        );
      }
      container.appendChild(grid);

      if (items.length > visibleCount) {
        const moreWrap = document.createElement("div");
        moreWrap.style.display = "flex";
        moreWrap.style.justifyContent = "center";
        moreWrap.style.padding = "12px 0";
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
      const allPl = state.playlists || [];
      const items = allPl.filter((p) => !query || p.display_name.toLowerCase().includes(query));
      if (allPl.length === 0) {
        container.appendChild(
          buildEmptyState({
            icon: "playlist",
            heading: "No saved playlists yet",
            copy: "Open files into your Play Queue and click Save to keep durable playlists protected across database upgrades.",
            actions: [
              { label: "Open media files", icon: "folder", primary: true, onClick: () => post({ type: "pick_files" }) },
            ],
          })
        );
        return;
      }
      if (items.length === 0) {
        container.appendChild(buildSearchEmpty(state.searchQuery.trim()));
        return;
      }

      const grid = document.createElement("div");
      grid.className = "media-grid";
      for (const pl of items) {
        const tile = document.createElement("div");
        tile.className = "media-tile";

        const clickBtn = document.createElement("button");
        clickBtn.type = "button";
        clickBtn.className = "media-tile-click";
        clickBtn.addEventListener("click", () => post({ type: "play_saved_playlist", id: pl.id }));

        const poster = document.createElement("div");
        poster.className = "tile-poster";
        const collageThumbs = (pl.items || [])
          .map((it) => state.thumbs && state.thumbs[it.path])
          .filter(Boolean)
          .slice(0, 4);
        if (collageThumbs.length > 0) {
          const collage = document.createElement("div");
          collage.className = "playlist-collage";
          for (let i = 0; i < 4; i++) {
            if (collageThumbs[i]) {
              const img = document.createElement("img");
              img.src = collageThumbs[i];
              img.alt = "";
              img.loading = "lazy";
              collage.appendChild(img);
            } else {
              const cell = document.createElement("div");
              cell.className = "playlist-collage-cell";
              cell.appendChild(UI.svgIcon("film"));
              collage.appendChild(cell);
            }
          }
          poster.appendChild(collage);
        } else {
          poster.appendChild(UI.svgIcon("playlist", "tile-poster-fallback"));
        }

        const hoverOverlay = document.createElement("div");
        hoverOverlay.className = "tile-play-hover";
        const playOrb = document.createElement("span");
        playOrb.className = "tile-play-orb";
        playOrb.appendChild(UI.svgIcon("play"));
        hoverOverlay.appendChild(playOrb);
        poster.appendChild(hoverOverlay);

        const countBadge = document.createElement("span");
        countBadge.className = "tile-badge tabular";
        countBadge.textContent = `${pl.items.length} ${pl.items.length === 1 ? "item" : "items"}`;
        poster.appendChild(countBadge);
        clickBtn.appendChild(poster);

        const meta = document.createElement("div");
        meta.className = "tile-meta";
        const textCol = document.createElement("div");
        textCol.className = "tile-meta-text";
        const t = document.createElement("div");
        t.className = "tile-title";
        t.textContent = pl.display_name;
        const sub = document.createElement("div");
        sub.className = "tile-sub";
        sub.textContent = "Durable SQLite playlist";
        textCol.append(t, sub);

        const plMenu = [
          { icon: "play", label: "Play playlist", onSelect: () => post({ type: "play_saved_playlist", id: pl.id }) },
          { icon: "edit", label: "Rename...", onSelect: () => openRenamePlaylistModal(pl) },
          { separator: true },
          {
            icon: "trash",
            label: "Delete playlist",
            danger: true,
            onSelect: () => openConfirmDeletePlaylistModal(pl),
          },
        ];

        const menuBtn = document.createElement("button");
        menuBtn.type = "button";
        menuBtn.className = "tile-menu-btn";
        menuBtn.setAttribute("aria-label", `Actions for playlist ${pl.display_name}`);
        menuBtn.appendChild(UI.svgIcon("more"));
        menuBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          const r = menuBtn.getBoundingClientRect();
          UI.ContextMenu.open(r.left, r.bottom + 4, plMenu);
        });

        meta.append(textCol, menuBtn);
        tile.append(clickBtn, meta);
        tile.addEventListener("contextmenu", (e) => {
          e.preventDefault();
          UI.ContextMenu.open(e.clientX, e.clientY, plMenu);
        });
        grid.appendChild(tile);
      }
      container.appendChild(grid);
    }
  }

  // ---- Modals: Settings, Media Info, Open URL, Save/Rename/Delete Playlist, Shortcuts ----

  function openMediaInfoModal() {
    post({ type: "request_telemetry" });
    renderMediaInfoModal();
  }

  function renderMediaInfoModal() {
    openModal("info", { wide: true }, (card) => {
      card.appendChild(modalHeader("Media information"));
      const body = document.createElement("div");
      body.className = "modal-body";
      const s = state.snapshot || {};
      const t = state.telemetry || {};
      const hasMedia = Boolean(s.current_location);

      const sections = [
        {
          title: "Source & Stream",
          full: true,
          rows: [
            ["Title", s.current_title || "No active media"],
            ["Location", s.current_location || "—"],
            ["Duration", s.duration_ms > 0 ? fmtTime(s.duration_ms) : "—"],
            ["Tracks", `${(s.tracks || []).length} (${(s.tracks || []).filter((x) => x.kind === "subtitle").length} subtitles)`],
          ],
        },
        {
          title: "Video Pipeline",
          rows: [
            ["Video output", t.current_vo || "gpu-next"],
            ["Hardware decode", t.hwdec_current || "none"],
            ["Video codec", t.video_codec || "—"],
            ["Resolution", t.width ? `${t.width} × ${t.height}` : "—"],
            ["Frame rate", t.fps ? `${t.fps.toFixed(2)} fps` : "—"],
          ],
        },
        {
          title: "Color, Audio & Health",
          rows: [
            ["Pixel format", t.pixel_format || "—"],
            [
              "Color / HDR",
              !hasMedia
                ? "—"
                : t.is_hdr
                ? `HDR (${t.gamma || "pq"}, peak ${(t.sig_peak || 1).toFixed(2)}×)`
                : `SDR (${t.gamma || "bt.1886"})`,
            ],
            ["Audio codec", t.audio_codec || "—"],
            ["Dropped frames", String(t.dropped_frames ?? 0)],
            ["Engine", t.mpv_version || "libmpv"],
          ],
        },
      ];

      const grid = document.createElement("div");
      grid.className = "info-section-grid";
      for (const sec of sections) {
        const box = document.createElement("div");
        box.className = "info-card" + (sec.full ? " full" : "");
        const h3 = document.createElement("h3");
        h3.textContent = sec.title;
        box.appendChild(h3);
        for (const [k, v] of sec.rows) {
          const kv = document.createElement("div");
          kv.className = "info-kv";
          const dk = document.createElement("span");
          dk.className = "info-k";
          dk.textContent = k;
          const dv = document.createElement("span");
          dv.className = "info-v tabular";
          dv.textContent = v;
          kv.append(dk, dv);
          box.appendChild(kv);
        }
        grid.appendChild(box);
      }
      body.appendChild(grid);
      card.appendChild(body);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const copyBtn = document.createElement("button");
      copyBtn.type = "button";
      copyBtn.className = "btn-secondary";
      copyBtn.append(UI.svgIcon("copy"), document.createTextNode("Copy technical details"));
      copyBtn.addEventListener("click", () => {
        const lines = sections.flatMap((sec) => sec.rows.map(([k, v]) => `${k}: ${v}`));
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(lines.join("\n")).then(() => {
            pushToast("Technical details copied to clipboard", { ttlMs: 2600 });
          });
        }
      });

      const right = document.createElement("div");
      right.className = "modal-footer-right";
      const done = document.createElement("button");
      done.type = "button";
      done.className = "btn-primary";
      done.textContent = "Close";
      done.addEventListener("click", closeModal);
      right.appendChild(done);
      foot.append(copyBtn, right);
      card.appendChild(foot);
    });
  }

  function openUrlModal() {
    openModal("url", {}, (card) => {
      card.appendChild(modalHeader("Open network stream"));
      const body = document.createElement("div");
      body.className = "modal-body";

      const input = document.createElement("input");
      input.type = "text";
      input.className = "cv-input";
      input.placeholder = "https://example.com/stream.m3u8 or rtsp://...";
      input.setAttribute("aria-label", "Network stream URL");

      const hint = document.createElement("div");
      hint.className = "cv-input-hint";
      hint.textContent = "Supports direct HTTP/HTTPS media, HLS (.m3u8), and RTSP streams.";

      const errEl = document.createElement("div");
      errEl.className = "cv-input-error hidden";

      body.append(input, hint, errEl);
      card.appendChild(body);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const right = document.createElement("div");
      right.className = "modal-footer-right";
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
        if (!url) {
          input.classList.add("invalid");
          errEl.textContent = "Enter a stream URL to play.";
          errEl.classList.remove("hidden");
          return;
        }
        if (!/^(https?|rtsp|rtsps|mms):\/\/.+/i.test(url)) {
          input.classList.add("invalid");
          errEl.textContent = "URL must start with http://, https://, rtsp://, or mms://.";
          errEl.classList.remove("hidden");
          return;
        }
        post({ type: "open_locations", locations: [url], start_index: 0 });
        closeModal();
      };
      input.addEventListener("input", () => {
        input.classList.remove("invalid");
        errEl.classList.add("hidden");
      });
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") submit();
      });
      go.addEventListener("click", submit);

      right.append(cancel, go);
      foot.appendChild(right);
      card.appendChild(foot);
      setTimeout(() => input.focus({ preventScroll: true }), 20);
    });
  }

  function openSavePlaylistModal() {
    openModal("save_playlist", {}, (card) => {
      card.appendChild(modalHeader("Save queue as playlist"));
      const body = document.createElement("div");
      body.className = "modal-body";
      const input = document.createElement("input");
      input.type = "text";
      input.className = "cv-input";
      input.placeholder = "Evening Cinema";
      input.setAttribute("aria-label", "Playlist name");

      const hint = document.createElement("div");
      hint.className = "cv-input-hint";
      hint.textContent = `Saves ${(state.queue || []).length} queued items into Cineveil's durable playlist storage.`;

      const errEl = document.createElement("div");
      errEl.className = "cv-input-error hidden";
      body.append(input, hint, errEl);
      card.appendChild(body);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const right = document.createElement("div");
      right.className = "modal-footer-right";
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
        if (!name) {
          input.classList.add("invalid");
          errEl.textContent = "Enter a name for this playlist.";
          errEl.classList.remove("hidden");
          return;
        }
        post({ type: "save_queue_as_playlist", name });
        closeModal();
      };
      save.addEventListener("click", submit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") submit();
      });
      right.append(cancel, save);
      foot.appendChild(right);
      card.appendChild(foot);
      setTimeout(() => input.focus({ preventScroll: true }), 20);
    });
  }

  function openRenamePlaylistModal(pl) {
    openModal("rename_playlist", {}, (card) => {
      card.appendChild(modalHeader("Rename playlist"));
      const body = document.createElement("div");
      body.className = "modal-body";
      const input = document.createElement("input");
      input.type = "text";
      input.className = "cv-input";
      input.value = pl.display_name;
      input.setAttribute("aria-label", "New playlist name");
      body.appendChild(input);
      card.appendChild(body);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const right = document.createElement("div");
      right.className = "modal-footer-right";
      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Cancel";
      cancel.addEventListener("click", closeModal);
      const save = document.createElement("button");
      save.type = "button";
      save.className = "btn-primary";
      save.textContent = "Rename";
      const submit = () => {
        const name = input.value.trim();
        if (!name) return;
        post({ type: "rename_playlist", id: pl.id, name });
        closeModal();
      };
      save.addEventListener("click", submit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter") submit();
      });
      right.append(cancel, save);
      foot.appendChild(right);
      card.appendChild(foot);
      setTimeout(() => {
        input.focus({ preventScroll: true });
        input.select();
      }, 20);
    });
  }

  function openConfirmDeletePlaylistModal(pl) {
    openModal("confirm_delete", {}, (card) => {
      card.appendChild(modalHeader("Delete playlist"));
      const body = document.createElement("div");
      body.className = "modal-body";
      const p = document.createElement("p");
      p.style.margin = "0";
      p.style.color = "var(--cv-ink-secondary)";
      p.textContent = `Delete "${pl.display_name}" (${pl.items.length} items)? Your media files on disk will not be affected.`;
      body.appendChild(p);
      card.appendChild(body);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const right = document.createElement("div");
      right.className = "modal-footer-right";
      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Cancel";
      cancel.addEventListener("click", closeModal);
      const del = document.createElement("button");
      del.type = "button";
      del.className = "btn-secondary danger";
      del.textContent = "Delete";
      del.addEventListener("click", () => {
        post({ type: "delete_playlist", id: pl.id });
        closeModal();
      });
      right.append(cancel, del);
      foot.appendChild(right);
      card.appendChild(foot);
    });
  }

  function openShortcutsModal() {
    openModal("shortcuts", { wide: true }, (card) => {
      card.appendChild(modalHeader("Keyboard shortcuts"));
      const body = document.createElement("div");
      body.className = "modal-body";
      const groups = [
        {
          title: "Playback & Tracks",
          items: [
            ["Play / Pause", ["Space", "K"]],
            ["Hold for 2× / 4× speed", ["Hold Space"]],
            ["Step speed ±0.25×", ["Shift+<", "Shift+>"]],
            ["Frame step (paused)", [",", "."]],
            ["Cycle subtitles / audio", ["C", "A"]],
            ["Save frame screenshot", ["S"]],
          ],
        },
        {
          title: "Seeking & Chapters",
          items: [
            ["Seek backward / forward", ["←", "→"]],
            ["Fine / Large seek", ["Shift+←/→", "Ctrl+←/→"]],
            ["Previous / Next chapter", ["[", "]"]],
            ["Previous / Next in queue", ["Shift+P", "Shift+N"]],
            ["Jump to 0%–90% / Start–End", ["0–9", "Home/End"]],
          ],
        },
        {
          title: "Audio & Window",
          items: [
            ["Volume ±5% / Mute", ["↑/↓", "M"]],
            ["Window 50% / 100% / 150% / Fit", ["Alt+1–4"]],
            ["Resize window ±10%", ["Ctrl+−", "Ctrl+="]],
            ["Fullscreen / Mini-window", ["F", "P"]],
            ["Hide HUD / Return Home", ["Esc", "B"]],
          ],
        },
        {
          title: "Files & Panels",
          items: [
            ["Open file(s) / Stream URL", ["Ctrl+O", "Ctrl+U"]],
            ["Paste path or stream URL", ["Ctrl+V"]],
            ["Play Queue / Media info", ["Q", "I"]],
            ["Settings / Shortcuts", ["Ctrl+,", "?"]],
          ],
        },
      ];

      const grid = document.createElement("div");
      grid.className = "shortcuts-grid";
      for (const g of groups) {
        const box = document.createElement("div");
        box.className = "info-card";
        const h3 = document.createElement("h3");
        h3.textContent = g.title;
        box.appendChild(h3);
        for (const [label, keys] of g.items) {
          const row = document.createElement("div");
          row.className = "shortcut-row";
          const lbl = document.createElement("span");
          lbl.textContent = label;
          const kWrap = document.createElement("span");
          kWrap.className = "shortcut-keys";
          for (const k of keys) {
            const cap = document.createElement("span");
            cap.className = "kbd";
            cap.textContent = k;
            kWrap.appendChild(cap);
          }
          row.append(lbl, kWrap);
          box.appendChild(row);
        }
        grid.appendChild(box);
      }
      body.appendChild(grid);
      card.appendChild(body);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const right = document.createElement("div");
      right.className = "modal-footer-right";
      const done = document.createElement("button");
      done.type = "button";
      done.className = "btn-primary";
      done.textContent = "Done";
      done.addEventListener("click", closeModal);
      right.appendChild(done);
      foot.appendChild(right);
      card.appendChild(foot);
    });
  }

  function openSettingsModal(initialTab) {
    if (initialTab) state.settingsTab = initialTab;
    renderSettingsModal();
  }

  function renderSettingsModal() {
    const cur = Object.assign({}, DEFAULT_SETTINGS, state.settings || {});
    openModal("settings", { wide: true }, (card) => {
      card.appendChild(modalHeader("Settings"));

      const TABS = [
        ["appearance", "Appearance"],
        ["playback", "Playback"],
        ["tracks", "Subtitles & Audio"],
        ["engine", "Video Engine"],
        ["system", "System"],
      ];

      const tabBar = document.createElement("div");
      tabBar.className = "settings-tabs";
      tabBar.setAttribute("role", "tablist");
      tabBar.setAttribute("aria-label", "Settings categories");

      const body = document.createElement("div");
      body.className = "modal-body";

      function commitSettings() {
        state.settings = Object.assign({}, cur);
        applyVisualSettings(state.settings);
        post({ type: "update_settings", settings: state.settings });
      }

      function makeSection(title) {
        const sec = document.createElement("div");
        sec.className = "setting-section";
        const h = document.createElement("h3");
        h.className = "setting-section-title";
        h.textContent = title;
        const grp = document.createElement("div");
        grp.className = "setting-card";
        sec.append(h, grp);
        body.appendChild(sec);
        return grp;
      }

      function addRow(grp, cfg) {
        const row = document.createElement("div");
        row.className = "setting-row" + (cfg.disabled ? " disabled" : "");
        const info = document.createElement("div");
        info.className = "setting-info";

        const line = document.createElement("div");
        line.className = "setting-label-line";
        const lbl = document.createElement("span");
        lbl.className = "setting-label";
        lbl.textContent = cfg.title;
        line.appendChild(lbl);

        if (cfg.effect && cfg.effect !== "Immediate") {
          const b = document.createElement("span");
          b.className = "cv-badge" + (cfg.effectTone ? ` ${cfg.effectTone}` : "");
          b.textContent = cfg.effect;
          line.appendChild(b);
        }
        info.appendChild(line);

        if (cfg.desc) {
          const d = document.createElement("div");
          d.className = "setting-desc";
          d.textContent = cfg.desc;
          info.appendChild(d);
        }

        const ctrl = document.createElement("div");
        ctrl.className = "setting-control";
        if (Array.isArray(cfg.controls)) {
          for (const c of cfg.controls) ctrl.appendChild(c);
        } else if (cfg.control) {
          ctrl.appendChild(cfg.control);
        }
        row.append(info, ctrl);
        grp.appendChild(row);
        return row;
      }

      function renderActiveTab() {
        UI.closeAnySelect(false);
        body.textContent = "";
        tabBar.querySelectorAll(".settings-tab").forEach((b) => {
          b.setAttribute("aria-selected", b.dataset.tab === state.settingsTab ? "true" : "false");
        });

        if (state.settingsTab === "appearance") {
          const g1 = makeSection("Material & Motion");
          addRow(g1, {
            title: "Glass effect",
            effect: "Immediate",
            desc: "Choose Obsidian Cinema Glass, reduced translucency, or zero-alpha solid slate. Default: Full.",
            control: UI.createSegmented({
              ariaLabel: "Glass effect",
              value: cur.glass_mode || "full",
              options: [
                { value: "full", label: "Full" },
                { value: "reduced", label: "Reduced" },
                { value: "solid", label: "Solid" },
              ],
              onChange: (v) => {
                cur.glass_mode = v;
                commitSettings();
              },
            }).el,
          });
          addRow(g1, {
            title: "Reduce motion",
            effect: "Immediate",
            desc: "Disable HUD fade/scale transitions and button micro-springs (also honors Windows setting). Default: Off.",
            control: UI.createSwitch({
              ariaLabel: "Reduce motion",
              checked: cur.reduced_motion,
              onChange: (v) => {
                cur.reduced_motion = v;
                commitSettings();
              },
            }).el,
          });

          const g2 = makeSection("Player HUD");
          addRow(g2, {
            title: "Hide controls delay",
            effect: "Immediate",
            desc: "Idle time before transport controls fade away during active playback. Default: 3 seconds.",
            control: UI.createSelect({
              ariaLabel: "Hide controls delay",
              value: String(cur.controls_hide_delay_secs || 3),
              defaultValue: "3",
              options: [
                { value: "2", label: "2 seconds" },
                { value: "3", label: "3 seconds" },
                { value: "5", label: "5 seconds" },
                { value: "8", label: "8 seconds" },
                { value: "15", label: "15 seconds" },
              ],
              onChange: (v) => {
                cur.controls_hide_delay_secs = Number(v);
                commitSettings();
              },
            }).el,
          });
          addRow(g2, {
            title: "Default time readout",
            effect: "Immediate",
            desc: "Right-side scrubber display (you can also click it anytime while watching). Default: Remaining.",
            control: UI.createSegmented({
              ariaLabel: "Default time readout",
              value: cur.show_remaining_time !== false ? "remaining" : "total",
              options: [
                { value: "remaining", label: "Remaining" },
                { value: "total", label: "Total" },
              ],
              onChange: (v) => {
                cur.show_remaining_time = v === "remaining";
                commitSettings();
                renderPlaybackTick();
              },
            }).el,
          });
        } else if (state.settingsTab === "playback") {
          const g1 = makeSection("Resume & History");
          let autoResumeRow = null;
          let autoResumeSw = null;
          addRow(g1, {
            title: "Remember playback position",
            effect: "Immediate",
            desc: "Saves resume position for media longer than 1 minute (past 30s and before last 10s). Default: On.",
            control: UI.createSwitch({
              ariaLabel: "Remember playback position",
              checked: cur.persist_playback_position !== false,
              onChange: (v) => {
                cur.persist_playback_position = v;
                if (autoResumeRow) autoResumeRow.classList.toggle("disabled", !v);
                if (autoResumeSw) autoResumeSw.setDisabled(!v);
                commitSettings();
              },
            }).el,
          });
          autoResumeSw = UI.createSwitch({
            ariaLabel: "Auto-resume without prompting",
            checked: cur.auto_resume_playback,
            disabled: cur.persist_playback_position === false,
            onChange: (v) => {
              cur.auto_resume_playback = v;
              commitSettings();
            },
          });
          autoResumeRow = addRow(g1, {
            title: "Auto-resume without prompting",
            effect: "Immediate",
            disabled: cur.persist_playback_position === false,
            desc: "Jump straight to saved position instead of showing a resume toast. Default: Off.",
            control: autoResumeSw.el,
          });
          addRow(g1, {
            title: "Record recent history",
            effect: "Immediate",
            desc: "Keep up to 100 recently played items locally in cineveil.db. Default: On.",
            control: UI.createSwitch({
              ariaLabel: "Record recent history",
              checked: cur.show_recent !== false,
              onChange: (v) => {
                cur.show_recent = v;
                commitSettings();
              },
            }).el,
          });

          const g2 = makeSection("Seeking & Queue Behavior");
          addRow(g2, {
            title: "Seek backward step",
            effect: "Immediate",
            desc: "Distance for Left / J key and rewind orb. Default: 10 seconds.",
            control: UI.createSelect({
              ariaLabel: "Seek backward step",
              value: String(cur.rewind_step_secs || 10),
              defaultValue: "10",
              options: [
                { value: "5", label: "5 seconds" },
                { value: "10", label: "10 seconds" },
                { value: "15", label: "15 seconds" },
                { value: "30", label: "30 seconds" },
              ],
              onChange: (v) => {
                cur.rewind_step_secs = Number(v);
                commitSettings();
              },
            }).el,
          });
          addRow(g2, {
            title: "Seek forward step",
            effect: "Immediate",
            desc: "Distance for Right / L key and forward orb. Default: 10 seconds.",
            control: UI.createSelect({
              ariaLabel: "Seek forward step",
              value: String(cur.forward_step_secs || 10),
              defaultValue: "10",
              options: [
                { value: "5", label: "5 seconds" },
                { value: "10", label: "10 seconds" },
                { value: "15", label: "15 seconds" },
                { value: "30", label: "30 seconds" },
              ],
              onChange: (v) => {
                cur.forward_step_secs = Number(v);
                commitSettings();
              },
            }).el,
          });
          addRow(g2, {
            title: "Enqueue neighboring files in folder",
            effect: "Immediate",
            desc: "Automatically queue sibling videos when opening a single file so Next/Previous work immediately. Default: Off.",
            control: UI.createSwitch({
              ariaLabel: "Enqueue neighboring files",
              checked: Boolean(cur.enqueue_neighboring_files),
              onChange: (v) => {
                cur.enqueue_neighboring_files = v;
                commitSettings();
              },
            }).el,
          });
          addRow(g2, {
            title: "Keep display awake during video",
            effect: "Immediate",
            desc: "Prevents Windows display sleep while video is actively playing. Default: On.",
            control: UI.createSwitch({
              ariaLabel: "Keep display awake",
              checked: cur.keep_display_awake !== false,
              onChange: (v) => {
                cur.keep_display_awake = v;
                commitSettings();
              },
            }).el,
          });
        } else if (state.settingsTab === "tracks") {
          const g1 = makeSection("Audio");
          addRow(g1, {
            title: "Maximum volume ceiling",
            effect: "Immediate",
            desc: "Allow software gain amplification past 100% for quiet recordings. Default: 150%.",
            control: UI.createSegmented({
              ariaLabel: "Maximum volume",
              value: String(cur.max_volume || 150),
              options: [
                { value: "100", label: "100%" },
                { value: "150", label: "150%" },
                { value: "200", label: "200%" },
              ],
              onChange: (v) => {
                cur.max_volume = Number(v);
                if (cur.volume > cur.max_volume) cur.volume = cur.max_volume;
                commitSettings();
              },
            }).el,
          });

          const g2 = makeSection("Subtitles");
          const subInput = document.createElement("input");
          subInput.type = "text";
          subInput.className = "cv-input";
          subInput.style.width = "220px";
          subInput.style.height = "32px";
          subInput.value = cur.preferred_subtitle_languages || "";
          subInput.placeholder = "zh,en,ja";
          subInput.setAttribute("aria-label", "Preferred subtitle languages");
          subInput.addEventListener("change", () => {
            cur.preferred_subtitle_languages = subInput.value.trim();
            commitSettings();
          });
          addRow(g2, {
            title: "Preferred subtitle languages",
            effect: "Next file",
            desc: "Comma-separated ISO codes or names checked in order when opening media. Default: zh,zho,chi,en,eng,English.",
            control: subInput,
          });
        } else if (state.settingsTab === "engine") {
          const g1 = makeSection("libmpv GPU Video Pipeline");
          addRow(g1, {
            title: "Hardware video decoding",
            effect: "Live / Next file",
            desc: "Auto-safe uses D3D11VA hardware acceleration with safe fallback; Software forces CPU decode. Default: Auto-safe.",
            control: UI.createSegmented({
              ariaLabel: "Hardware decoding mode",
              value: cur.hwdec_mode || "auto_safe",
              options: [
                { value: "auto_safe", label: "Auto-safe" },
                { value: "d3d11va", label: "D3D11VA" },
                { value: "software", label: "Software" },
              ],
              onChange: (v) => {
                cur.hwdec_mode = v;
                commitSettings();
              },
            }).el,
          });
          addRow(g1, {
            title: "HDR colorspace hint",
            effect: "Restart required",
            effectTone: "amber",
            desc: "Pass target-colorspace-hint to libmpv gpu-next alongside BT.2390 tone-mapping. Default: On.",
            control: UI.createSwitch({
              ariaLabel: "HDR colorspace hint",
              checked: cur.hdr_passthrough_hint !== false,
              onChange: (v) => {
                cur.hdr_passthrough_hint = v;
                commitSettings();
              },
            }).el,
          });
        } else if (state.settingsTab === "system") {
          const g1 = makeSection("Windows Integration (Per-User HKCU)");
          const statusBadge = document.createElement("span");
          statusBadge.className = "cv-badge " + (state.associationsRegistered ? "success" : "");
          statusBadge.textContent = state.associationsRegistered ? "Registered" : "Not registered";

          const regBtn = document.createElement("button");
          regBtn.type = "button";
          regBtn.className = "btn-secondary";
          regBtn.textContent = state.associationsRegistered ? "Re-register" : "Register";
          regBtn.addEventListener("click", () => post({ type: "register_file_associations" }));

          const unregBtn = document.createElement("button");
          unregBtn.type = "button";
          unregBtn.className = "btn-ghost danger";
          unregBtn.textContent = "Remove";
          unregBtn.disabled = !state.associationsRegistered;
          unregBtn.addEventListener("click", () => post({ type: "unregister_file_associations" }));

          addRow(g1, {
            title: "Windows Open With associations",
            desc: "Adds or cleanly removes Cineveil from Explorer's Open With menu under HKCU\\Software\\Classes (no admin required).",
            controls: [statusBadge, regBtn, unregBtn],
          });

          const g2 = makeSection("About & Privacy");
          const folderCount = (cur.library_folders || []).length;
          const addFolderBtn = document.createElement("button");
          addFolderBtn.type = "button";
          addFolderBtn.className = "btn-secondary";
          addFolderBtn.textContent = "Add folder";
          addFolderBtn.addEventListener("click", () => post({ type: "pick_library_folder" }));
          const folderRow = addRow(g2, {
            title: `Indexed library folders (${folderCount})`,
            desc: "Scanned strictly on demand with zero background indexing services.",
            control: addFolderBtn,
          });
          const folderLabel = folderRow.querySelector(".setting-label");
          state.settingsModalHooks = {
            syncSystem() {
              statusBadge.className = "cv-badge " + (state.associationsRegistered ? "success" : "");
              statusBadge.textContent = state.associationsRegistered ? "Registered" : "Not registered";
              regBtn.textContent = state.associationsRegistered ? "Re-register" : "Register";
              unregBtn.disabled = !state.associationsRegistered;
              const cnt = ((state.settings && state.settings.library_folders) || []).length;
              if (folderLabel) folderLabel.textContent = `Indexed library folders (${cnt})`;
            },
          };
          const privBadge = document.createElement("span");
          privBadge.className = "cv-badge success";
          privBadge.textContent = "100% Offline";
          addRow(g2, {
            title: "Cineveil v0.3.0",
            desc: "Independent Rust media player (GPL-3.0-or-later). Zero telemetry, zero accounts, zero auto-updaters.",
            control: privBadge,
          });
        } else {
          state.settingsModalHooks = null;
        }
      }

      for (const [id, label] of TABS) {
        const t = document.createElement("button");
        t.type = "button";
        t.className = "settings-tab";
        t.dataset.tab = id;
        t.setAttribute("role", "tab");
        t.setAttribute("aria-selected", id === state.settingsTab ? "true" : "false");
        t.textContent = label;
        t.addEventListener("click", () => {
          state.settingsTab = id;
          renderActiveTab();
        });
        tabBar.appendChild(t);
      }

      card.append(tabBar, body);
      renderActiveTab();

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const resetBtn = document.createElement("button");
      resetBtn.type = "button";
      resetBtn.className = "btn-ghost danger";
      resetBtn.textContent = "Restore defaults";
      resetBtn.addEventListener("click", () => {
        state.pendingSettingsReset = true;
        post({ type: "reset_settings" });
      });

      const right = document.createElement("div");
      right.className = "modal-footer-right";
      const doneBtn = document.createElement("button");
      doneBtn.type = "button";
      doneBtn.className = "btn-primary";
      doneBtn.textContent = "Done";
      doneBtn.addEventListener("click", closeModal);
      right.appendChild(doneBtn);
      foot.append(resetBtn, right);
      card.appendChild(foot);
    });
  }

  // ---- Interactive Scrubber (Live Throttled Preview, Edge-Clamped Tooltip, Cancelable!) ----

  function seekAbsolute(position_ms, generation = state.snapshot?.generation, resume_seek_seq) {
    if (generation !== undefined) post({ type: "seek_absolute_ms", generation, position_ms, resume_seek_seq });
  }

  function endScrub() {
    const id = state.scrubPointerId;
    if (id === null) return;
    state.scrubPointerId = null;
    state.lastSentSeekMs = null;
    const wrap = el("scrubberWrap");
    wrap.classList.remove("dragging");
    el("scrubberTooltip").classList.remove("visible");
    if (wrap.hasPointerCapture(id)) wrap.releasePointerCapture(id);
    syncOverlayBlocker();
  }

  function setupScrubber() {
    const wrap = el("scrubberWrap");
    const hoverFill = el("scrubberHoverFill");
    const tooltip = el("scrubberTooltip");
    const ttTime = el("tooltipTime");
    const ttChap = el("tooltipChap");
    let cachedWrapRect = null;
    let cachedTooltipW = 68;
    let lastTooltipSig = "";

    function refreshWrapRect() {
      cachedWrapRect = wrap.getBoundingClientRect();
      return cachedWrapRect;
    }

    window.addEventListener("resize", () => {
      cachedWrapRect = null;
    });

    function ratioFromEvent(e) {
      const rect = cachedWrapRect && cachedWrapRect.width > 0 ? cachedWrapRect : refreshWrapRect();
      if (rect.width <= 0) return 0;
      return Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    }

    function updateHoverPreview(ratio) {
      const s = state.snapshot;
      const dur = s ? Math.max(0, s.duration_ms || 0) : 0;
      if (dur <= 0) {
        tooltip.classList.remove("visible");
        return;
      }
      const targetMs = Math.round(ratio * dur);
      const timeStr = fmtTime(targetMs);
      hoverFill.style.width = `${(ratio * 100).toFixed(2)}%`;

      let chapTitle = "";
      if (s && Array.isArray(s.chapters)) {
        for (const ch of s.chapters) {
          if (ch.start_ms <= targetMs) chapTitle = ch.title;
        }
      }

      const ttSig = `${timeStr}|${chapTitle}`;
      if (ttSig !== lastTooltipSig) {
        lastTooltipSig = ttSig;
        ttTime.textContent = timeStr;
        ttChap.textContent = chapTitle;
        ttChap.style.display = chapTitle ? "block" : "none";
        cachedTooltipW = tooltip.offsetWidth || 68;
      }

      // Clamp tooltip horizontally using cached geometry (zero per-frame layout thrashing)
      const wrapRect = cachedWrapRect && cachedWrapRect.width > 0 ? cachedWrapRect : refreshWrapRect();
      const rawPx = ratio * wrapRect.width;
      const half = cachedTooltipW / 2 + 4;
      const clampedPx = Math.max(half, Math.min(wrapRect.width - half, rawPx));
      tooltip.style.left = `${Math.round(clampedPx)}px`;
      tooltip.classList.add("visible");
    }

    function cancelDrag() {
      if (state.scrubPointerId === null) return;
      endScrub();
      seekAbsolute(state.preDragPosMs);
      renderPlaybackTick();
      showOsd("Seek cancelled");
    }

    wrap.addEventListener("pointerenter", () => {
      refreshWrapRect();
    });

    wrap.addEventListener("pointermove", (e) => {
      if (state.scrubPointerId !== null && state.scrubPointerId !== e.pointerId) return;
      const s = state.snapshot;
      const dur = s ? Math.max(0, s.duration_ms || 0) : 0;
      if (dur <= 0) return;
      const r = ratioFromEvent(e);
      updateHoverPreview(r);
      if (state.scrubPointerId !== null) {
        state.scrubRatio = r;
        const targetMs = Math.round(r * dur);
        renderScrubberVisual(targetMs, dur, false, false);
        // Throttled live preview seek (~65ms) so frame responds smoothly while scrubbing
        const now = performance.now();
        if (now - state.lastLiveSeekAt >= 65 && targetMs !== state.lastSentSeekMs) {
          state.lastLiveSeekAt = now;
          state.lastSentSeekMs = targetMs;
          seekAbsolute(targetMs);
        }
      }
    });

    wrap.addEventListener("pointerleave", () => {
      if (state.scrubPointerId === null) {
        tooltip.classList.remove("visible");
        cachedWrapRect = null;
      }
    });

    wrap.addEventListener("pointerdown", (e) => {
      if (state.scrubPointerId !== null) return;
      const s = state.snapshot;
      const dur = s ? Math.max(0, s.duration_ms || 0) : 0;
      if (dur <= 0 || !s.seekable) return;
      e.preventDefault();
      refreshWrapRect();
      wrap.setPointerCapture(e.pointerId);
      state.preDragPosMs = Math.max(0, s.position_ms || 0);
      state.scrubPointerId = e.pointerId;
      wrap.classList.add("dragging");
      state.scrubRatio = ratioFromEvent(e);
      const targetMs = Math.round(state.scrubRatio * dur);
      updateHoverPreview(state.scrubRatio);
      syncOverlayBlocker();
      renderScrubberVisual(targetMs, dur, false, false);
      // Immediate first seek so clicking any spot on the timeline responds instantaneously
      state.lastLiveSeekAt = performance.now();
      state.lastSentSeekMs = targetMs;
      seekAbsolute(targetMs);
    });

    wrap.addEventListener("pointerup", (e) => {
      if (state.scrubPointerId !== e.pointerId) return;
      const dur = state.snapshot ? Math.max(0, state.snapshot.duration_ms || 0) : 0;
      const targetMs = Math.round(state.scrubRatio * dur);
      if (state.snapshot) {
        state.snapshot.position_ms = targetMs;
      }
      if (targetMs !== state.lastSentSeekMs) {
        seekAbsolute(targetMs);
      }
      endScrub();
    });

    function onCaptureLost(e) {
      if (state.scrubPointerId === e.pointerId) cancelDrag();
    }
    wrap.addEventListener("pointercancel", onCaptureLost);
    wrap.addEventListener("lostpointercapture", onCaptureLost);

    wrap.addEventListener("keydown", (e) => {
      const s = state.snapshot;
      if (!s || !s.duration_ms || !s.seekable) return;
      if (e.key === "Escape" && state.scrubPointerId !== null) {
        e.preventDefault();
        e.stopPropagation();
        cancelDrag();
        return;
      }
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        e.preventDefault();
        e.stopPropagation();
        const step = e.shiftKey ? 2_000 : 5_000;
        post({ type: "seek_relative_ms", delta_ms: e.key === "ArrowRight" ? step : -step });
      } else if (e.key === "PageUp") {
        e.preventDefault();
        e.stopPropagation();
        post({ type: "seek_relative_ms", delta_ms: 30_000 });
      } else if (e.key === "PageDown") {
        e.preventDefault();
        e.stopPropagation();
        post({ type: "seek_relative_ms", delta_ms: -30_000 });
      } else if (e.key === "Home") {
        e.preventDefault();
        e.stopPropagation();
        seekAbsolute(0);
      } else if (e.key === "End") {
        e.preventDefault();
        e.stopPropagation();
        seekAbsolute(s.duration_ms);
      }
    });

    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && state.scrubPointerId !== null) {
        e.preventDefault();
        e.stopImmediatePropagation();
        cancelDrag();
      }
    });
  }

  // ---- Keyboard Shortcuts ----

  function setupKeyboard() {
    window.addEventListener("keydown", (e) => {
      const tag = e.target && e.target.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") {
        if (e.key === "Escape") {
          if (state.modalKind) closeModal();
          else e.target.blur();
        }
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
      if (e.ctrlKey && e.key.toLowerCase() === "f" && state.mode === "home") {
        e.preventDefault();
        el("searchInput").focus();
        return;
      }
      if (e.key === "?" || e.key === "F1") {
        e.preventDefault();
        if (state.modalKind === "shortcuts") closeModal();
        else openShortcutsModal();
        return;
      }

      if (e.key === "Escape") {
        if (UI.ContextMenu.isOpen()) return UI.ContextMenu.close();
        if (state.modalKind) return closeModal();
        if (UI.PopoverManager.isOpen()) return UI.PopoverManager.close(true);
        if (state.queueOpen) return setQueueOpen(false);
        if (state.isFullscreen) return post({ type: "set_fullscreen", fullscreen: false });
        if (state.isPip) return post({ type: "toggle_pip" });
        if (state.mode === "player" && state.snapshot && state.snapshot.state === "playing") {
          post({ type: "hide_controls" });
        }
        return;
      }

      if (
        state.mode !== "player" ||
        state.modalKind !== null ||
        UI.PopoverManager.isOpen() ||
        UI.ContextMenu.isOpen()
      ) {
        return;
      }
      post({ type: "user_activity" });

      // Window size presets (Alt+1..4 for 50%/100%/150%/Fit, Ctrl+=/− for ±10%)
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        const presetMap = { "1": "50%", "2": "100%", "3": "150%", "4": "fit" };
        if (presetMap[e.key]) {
          e.preventDefault();
          post({ type: "resize_window_preset", preset: presetMap[e.key] });
          return;
        }
      }
      if (e.ctrlKey && !e.altKey && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        post({ type: "resize_window_preset", preset: "step_up" });
        return;
      }
      if (e.ctrlKey && !e.altKey && e.key === "-") {
        e.preventDefault();
        post({ type: "resize_window_preset", preset: "step_down" });
        return;
      }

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
            showOsd(`${boost}× Fast forward`, { persistent: true, boost: true });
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
      } else if (key === "ArrowRight" || lower === "l") {
        e.preventDefault();
        const step = (state.settings && state.settings.forward_step_secs) || 10;
        const factor = e.ctrlKey ? 2 : e.shiftKey ? 0.2 : 1;
        const deltaMs = Math.round(step * factor * 1000);
        post({ type: "seek_relative_ms", delta_ms: deltaMs });
      } else if (key === "]" || (e.ctrlKey && key === "PageDown")) {
        e.preventDefault();
        post({ type: "next_chapter" });
      } else if (key === "[" || (e.ctrlKey && key === "PageUp")) {
        e.preventDefault();
        post({ type: "previous_chapter" });
      } else if (e.shiftKey && lower === "n") {
        e.preventDefault();
        post({ type: "next_track" });
      } else if (e.shiftKey && lower === "p") {
        e.preventDefault();
        post({ type: "previous_track" });
      } else if (lower === "c" && !e.ctrlKey) {
        e.preventDefault();
        post({ type: "cycle_subtitle_track", forward: !e.shiftKey });
      } else if (lower === "a" && !e.ctrlKey) {
        e.preventDefault();
        post({ type: "cycle_audio_track", forward: !e.shiftKey });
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
        seekAbsolute(0);
      } else if (key === "End" && state.snapshot) {
        e.preventDefault();
        seekAbsolute(state.snapshot.duration_ms || 0);
      } else if (/^[0-9]$/.test(key) && state.snapshot && state.snapshot.duration_ms > 0) {
        e.preventDefault();
        const pct = Number(key) * 10;
        const target = Math.round((state.snapshot.duration_ms * pct) / 100);
        seekAbsolute(target);
        showOsd(`${pct}%`);
      }
    });

    // Ctrl+V quick-open for pasted stream URL or Windows file path (when not inside a text input)
    window.addEventListener("paste", (e) => {
      const tag = e.target && e.target.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || state.modalKind !== null) return;
      const raw = e.clipboardData && e.clipboardData.getData("text");
      if (!raw) return;
      const cleaned = raw.trim().replace(/^["']|["']$/g, "");
      const isStream = /^(https?|rtsp|rtsps|mms):\/\//i.test(cleaned);
      const isWinPath = /^[a-zA-Z]:[\\/]|^\\\\/.test(cleaned);
      if (isStream || isWinPath) {
        e.preventDefault();
        post({ type: "open_locations", locations: [cleaned], start_index: 0 });
      }
    });

    function releaseSpaceHold(shouldToggleIfShort) {
      if (state.spaceHeldDownAt === null) return;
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
      } else if (shouldToggleIfShort) {
        post({ type: "toggle_play_pause" });
      }
    }

    window.addEventListener("keyup", (e) => {
      if (e.code === "Space" && state.spaceHeldDownAt !== null) {
        e.preventDefault();
        releaseSpaceHold(true);
      }
    });

    // Never strand temporary 2x hold speed if user Alt+Tabs away while holding Space
    window.addEventListener("blur", () => releaseSpaceHold(false));
  }

  // ---- Wire Controls ----

  function bindEvents() {
    UI.PopoverManager.onChange(() => syncOverlayBlocker());
    UI.ContextMenu.onToggle((open) => {
      state.contextOpen = open;
      syncOverlayBlocker();
    });

    // Mount Custom Accessible Volume Slider (replaces native <input type="range">)
    volumeSliderCtrl = UI.createSlider({
      ariaLabel: "Volume percentage",
      min: 0,
      max: 150,
      step: 1,
      value: 100,
      unityMark: 100,
      formatValue: (v) => `${v}%`,
      onInput: (v) => post({ type: "set_volume", volume: v }),
    });
    el("volumeSliderHost").appendChild(volumeSliderCtrl.el);

    // Home header & rail controls
    el("btnHomeOpenFile").addEventListener("click", () => post({ type: "pick_files" }));
    el("btnHomeOpenMenu").addEventListener("click", () =>
      UI.PopoverManager.open("popoverHomeOpen", el("btnHomeOpenMenu"), "below-right")
    );
    el("btnMenuOpenFiles").addEventListener("click", () => {
      UI.PopoverManager.close(false);
      post({ type: "pick_files" });
    });
    el("btnMenuOpenFolder").addEventListener("click", () => {
      UI.PopoverManager.close(false);
      post({ type: "pick_open_folder" });
    });
    el("btnMenuOpenUrl").addEventListener("click", () => {
      UI.PopoverManager.close(false);
      openUrlModal();
    });

    el("btnHomeSettings").addEventListener("click", () => openSettingsModal());
    el("btnHomeShortcuts").addEventListener("click", openShortcutsModal);
    el("btnReturnToPlayer").addEventListener("click", () => setMode("player"));
    el("btnMiniToggle").addEventListener("click", () => post({ type: "toggle_play_pause" }));
    el("btnMiniPrev").addEventListener("click", () => post({ type: "previous_track" }));
    el("btnMiniNext").addEventListener("click", () => post({ type: "next_track" }));

    document.querySelectorAll(".nav-item[data-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.homeTab = btn.dataset.tab;
        renderHome();
      });
    });

    const searchInput = el("searchInput");
    const clearBtn = el("btnSearchClear");
    searchInput.addEventListener("input", (e) => {
      state.searchQuery = e.target.value || "";
      clearBtn.classList.toggle("hidden", state.searchQuery.length === 0);
      renderHome();
    });
    clearBtn.addEventListener("click", () => {
      state.searchQuery = "";
      searchInput.value = "";
      clearBtn.classList.add("hidden");
      searchInput.focus();
      renderHome();
    });

    // Hover-over-chrome HUD protection so controls never vanish underneath user's cursor!
    for (const id of ["playerTopStrip", "centerCluster", "playerBottom"]) {
      const node = el(id);
      node.addEventListener("pointerenter", () => post({ type: "set_pointer_over_controls", over: true }));
      node.addEventListener("pointerleave", () => post({ type: "set_pointer_over_controls", over: false }));
    }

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
    });
    el("btnForward10").addEventListener("click", (e) => {
      e.stopPropagation();
      const step = (state.settings && state.settings.forward_step_secs) || 10;
      post({ type: "seek_relative_ms", delta_ms: step * 1000 });
    });

    // Click video area -> toggle play/pause; double-click -> fullscreen; right-click -> cinema context menu!
    let clickTimer = null;
    el("videoHitArea").addEventListener("click", (e) => {
      if (e.target !== el("videoHitArea") && e.target !== el("centerCluster")) return;
      if (UI.PopoverManager.isOpen()) {
        UI.PopoverManager.close(false);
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

    function openVideoContextMenuAt(x, y) {
      const playing = state.snapshot && state.snapshot.state === "playing";
      UI.ContextMenu.open(x, y, [
        {
          icon: playing ? "pause" : "play",
          label: playing ? "Pause" : "Play",
          shortcut: "Space",
          onSelect: () => post({ type: "toggle_play_pause" }),
        },
        {
          icon: state.isFullscreen ? "fullscreenExit" : "fullscreenEnter",
          label: state.isFullscreen ? "Exit fullscreen" : "Fullscreen",
          shortcut: "F",
          onSelect: () => post({ type: "toggle_fullscreen" }),
        },
        {
          icon: "pip",
          label: state.isPip ? "Exit mini-window" : "Mini-window (Always on top)",
          shortcut: "P",
          onSelect: () => post({ type: "toggle_pip" }),
        },
        { separator: true },
        {
          icon: "subtitles",
          label: "Subtitles...",
          onSelect: () => UI.PopoverManager.open("popoverSubtitles", el("btnSubtitles")),
        },
        {
          icon: "audio",
          label: "Audio tracks...",
          onSelect: () => UI.PopoverManager.open("popoverAudio", el("btnAudio")),
        },
        {
          icon: "queue",
          label: state.queueOpen ? "Hide play queue" : "Show play queue",
          shortcut: "Q",
          onSelect: () => setQueueOpen(!state.queueOpen),
        },
        { separator: true },
        {
          icon: "camera",
          label: "Save frame screenshot",
          shortcut: "S",
          onSelect: () => post({ type: "take_screenshot" }),
        },
        {
          icon: "info",
          label: "Media information",
          shortcut: "I",
          onSelect: openMediaInfoModal,
        },
        {
          icon: "settings",
          label: "Settings",
          shortcut: "Ctrl+,",
          onSelect: () => openSettingsModal(),
        },
      ]);
    }
    window.__cineveilOpenVideoContextMenuAt = openVideoContextMenuAt;

    el("videoHitArea").addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openVideoContextMenuAt(e.clientX, e.clientY);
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

    let lastPointerIpcAt = 0;
    let lastPointerX = null;
    let lastPointerY = null;
    el("playerStage").addEventListener("pointermove", (e) => {
      // Ignore Blink synthetic pointermove events triggered by 120ms scrubber DOM updates
      // when the physical cursor has not moved (>= 2px threshold prevents stuck-HUD auto-hide bug).
      if (
        lastPointerX !== null &&
        Math.abs(e.clientX - lastPointerX) < 2 &&
        Math.abs(e.clientY - lastPointerY) < 2
      ) {
        return;
      }
      lastPointerX = e.clientX;
      lastPointerY = e.clientY;
      const now = performance.now();
      const hudHidden = Boolean(state.snapshot && state.snapshot.controls_hidden);
      if (hudHidden || now - lastPointerIpcAt >= 180) {
        lastPointerIpcAt = now;
        post({ type: "pointer_moved" });
      }
    });

    // Bottom toolbar
    el("timeRemaining").addEventListener("click", () => {
      state.showRemaining = !state.showRemaining;
      renderPlaybackTick();
      if (state.settings) {
        const next = Object.assign({}, state.settings, { show_remaining_time: state.showRemaining });
        state.settings = next;
        post({ type: "update_settings", settings: next });
      }
    });
    el("btnVolume").addEventListener("click", () => UI.PopoverManager.open("popoverVolume", el("btnVolume")));
    el("btnPopMute").addEventListener("click", () => post({ type: "toggle_mute" }));
    el("btnSpeed").addEventListener("click", () => UI.PopoverManager.open("popoverSpeed", el("btnSpeed")));
    el("btnSpeedReset").addEventListener("click", () => {
      post({ type: "set_speed", speed: 1.0 });
      showOsd("Speed 1×");
    });
    el("btnSpeedStepDown").addEventListener("click", () => post({ type: "step_speed", delta: -0.1 }));
    el("btnSpeedStepUp").addEventListener("click", () => post({ type: "step_speed", delta: 0.1 }));

    el("btnPrevTrack").addEventListener("click", () => post({ type: "previous_track" }));
    el("btnNextTrack").addEventListener("click", () => post({ type: "next_track" }));
    el("btnSubtitles").addEventListener("click", () => UI.PopoverManager.open("popoverSubtitles", el("btnSubtitles")));
    el("btnAudio").addEventListener("click", () => UI.PopoverManager.open("popoverAudio", el("btnAudio")));
    el("btnQueue").addEventListener("click", () => setQueueOpen(!state.queueOpen));
    el("btnCloseQueue").addEventListener("click", () => setQueueOpen(false));
    el("btnPip").addEventListener("click", () => post({ type: "toggle_pip" }));
    el("btnMore").addEventListener("click", () => UI.PopoverManager.open("popoverMore", el("btnMore")));

    // Delay controls + Reset
    el("btnSubDelayMinus").addEventListener("click", () => post({ type: "adjust_subtitle_delay", delta_ms: -100 }));
    el("btnSubDelayPlus").addEventListener("click", () => post({ type: "adjust_subtitle_delay", delta_ms: 100 }));
    el("btnSubDelayReset").addEventListener("click", () => post({ type: "reset_subtitle_delay" }));
    el("btnLoadExternalSub").addEventListener("click", () => {
      UI.PopoverManager.close(false);
      post({ type: "pick_subtitle_file" });
    });
    el("btnAudioDelayMinus").addEventListener("click", () => post({ type: "adjust_audio_delay", delta_ms: -50 }));
    el("btnAudioDelayPlus").addEventListener("click", () => post({ type: "adjust_audio_delay", delta_ms: 50 }));
    el("btnAudioDelayReset").addEventListener("click", () => post({ type: "reset_audio_delay" }));

    // More menu actions + inline Aspect/Chapters expanders
    el("btnMoreInfo").addEventListener("click", openMediaInfoModal);
    el("btnMoreShot").addEventListener("click", () => {
      UI.PopoverManager.close(false);
      post({ type: "take_screenshot" });
    });
    el("btnMoreAspect").addEventListener("click", () => {
      const panel = el("moreAspectPanel");
      const open = panel.classList.contains("hidden");
      panel.classList.toggle("hidden", !open);
      el("btnMoreAspect").setAttribute("aria-expanded", open ? "true" : "false");
      UI.PopoverManager.repositionActive();
    });
    el("btnMoreChapters").addEventListener("click", () => {
      const panel = el("moreChaptersPanel");
      const open = panel.classList.contains("hidden");
      panel.classList.toggle("hidden", !open);
      el("btnMoreChapters").setAttribute("aria-expanded", open ? "true" : "false");
      UI.PopoverManager.repositionActive();
    });
    populateWindowSizeGrid();
    el("btnMoreWindowSize").addEventListener("click", () => {
      const panel = el("moreWindowSizePanel");
      const open = panel.classList.contains("hidden");
      panel.classList.toggle("hidden", !open);
      el("btnMoreWindowSize").setAttribute("aria-expanded", open ? "true" : "false");
      UI.PopoverManager.repositionActive();
    });
    el("btnMoreOpenUrl").addEventListener("click", openUrlModal);
    el("btnMoreFullscreen").addEventListener("click", () => {
      UI.PopoverManager.close(false);
      post({ type: "toggle_fullscreen" });
    });
    el("btnMoreShortcuts").addEventListener("click", openShortcutsModal);
    el("btnMoreSettings").addEventListener("click", () => openSettingsModal());

    // Queue drawer actions
    el("btnQueueShuffle").addEventListener("click", () => post({ type: "toggle_shuffle" }));
    el("btnQueueRepeat").addEventListener("click", () => post({ type: "cycle_repeat" }));
    el("btnQueueAdd").addEventListener("click", () => post({ type: "pick_enqueue_files" }));
    el("btnQueueSavePlaylist").addEventListener("click", openSavePlaylistModal);
    el("btnQueueClear").addEventListener("click", () => post({ type: "clear_queue" }));

    // Error card actions
    el("btnErrorRetry").addEventListener("click", () => post({ type: "retry_current" }));
    el("btnErrorOpenOther").addEventListener("click", () => post({ type: "pick_files" }));
    el("btnErrorBack").addEventListener("click", () => setMode("home"));

    // Modal backdrop dismiss
    el("modalBackdrop").addEventListener("click", (e) => {
      if (e.target === el("modalBackdrop")) closeModal();
    });
  }

  // ---- Rust -> JS Event Receiver ----

  function applySnapshot(snapshot) {
    const previous = state.snapshot;
    state.snapshot = snapshot;
    if (!previous) return;
    const changed = previous.generation !== snapshot.generation;
    // Never restore the pre-drag position onto the next file.
    if (changed) endScrub();
    if (changed || previous.seek_seq !== snapshot.seek_seq) {
      el("toastStack").querySelectorAll(".toast.resume").forEach((node) => node.remove());
    }
  }

  window.__cineveilReceive = function (msg) {
    if (!msg || typeof msg !== "object") return;
    switch (msg.type) {
      case "bootstrap":
        state.settings = msg.settings;
        state.associationsRegistered = Boolean(msg.associations_registered);
        if (msg.home_loaded !== false) {
          state.recent = msg.recent || [];
          state.library = msg.library || [];
          state.playlists = msg.playlists || [];
          state.thumbs = msg.thumbs || {};
          state.homeDirty = false;
        } else {
          state.homeDirty = true;
        }
        applySnapshot(msg.snapshot);
        state.queue = msg.queue || [];
        applyVisualSettings(state.settings);
        if (msg.initial_mode) setMode(msg.initial_mode, true);
        if (state.mode === "home") renderHome();
        renderPlaybackTick();
        break;
      case "settings_synced":
        state.settings = msg.settings;
        state.associationsRegistered = Boolean(msg.associations_registered);
        applyVisualSettings(state.settings);
        if (state.modalKind === "settings") {
          if (state.pendingSettingsReset) {
            state.pendingSettingsReset = false;
            renderSettingsModal();
          } else if (state.settingsModalHooks) {
            state.settingsModalHooks.syncSystem();
          }
        } else {
          state.pendingSettingsReset = false;
        }
        if (state.mode === "home" && state.homeTab === "library") renderHome();
        break;
      case "library_scan_state":
        state.libraryScanning = Boolean(msg.scanning);
        if (state.mode === "home" && state.homeTab === "library") renderHome();
        break;
      case "state":
        applySnapshot(msg.snapshot);
        if (msg.queue) state.queue = msg.queue;
        if (msg.switch_to_player && state.mode !== "player") {
          setMode("player");
        }
        renderPlaybackTick();
        break;
      case "tick":
        if (state.snapshot) {
          state.snapshot.position_ms = msg.position_ms;
          state.snapshot.duration_ms = msg.duration_ms;
          state.snapshot.seeking = msg.seeking;
          state.snapshot.buffering = msg.buffering;
          state.snapshot.buffering_percent = msg.buffering_percent;
          state.snapshot.current_chapter_index = msg.current_chapter_index;
          renderTickOnly();
        }
        break;
      case "telemetry":
        state.telemetry = msg.telemetry;
        renderPlaybackTick();
        if (state.modalKind === "info") renderMediaInfoModal();
        break;
      case "home_data":
        if (msg.recent) state.recent = msg.recent;
        if (msg.library) state.library = msg.library;
        if (msg.playlists) state.playlists = msg.playlists;
        if (msg.thumbs) state.thumbs = msg.thumbs;
        if (state.mode === "home") {
          state.homeDirty = false;
          renderHome();
        } else {
          state.homeDirty = true;
        }
        break;
      case "window_state":
        state.isFullscreen = Boolean(msg.fullscreen);
        state.isPip = Boolean(msg.pip);
        renderPlaybackTick();
        break;
      case "osd":
        showOsd(msg.text || "", {
          persistent: Boolean(msg.persistent),
          boost: Boolean(msg.boost),
        });
        break;
      case "hide_osd":
        hideOsd();
        break;
      case "open_video_context_menu":
        if (state.mode === "player" && window.__cineveilOpenVideoContextMenuAt) {
          window.__cineveilOpenVideoContextMenuAt(msg.x || 0, msg.y || 0);
        }
        break;
      case "notification":
        if (msg.notification.kind === "resume_available") {
          const pos = msg.notification.position_ms;
          const snapshot = state.snapshot;
          if (!snapshot || snapshot.current_location !== msg.notification.location) break;
          pushToast(`Resume from ${fmtTime(pos)}?`, {
            resume: true,
            actionLabel: "Resume",
            ttlMs: 9000,
            onAction: () => seekAbsolute(pos, snapshot.generation, snapshot.seek_seq),
          });
        } else if (msg.notification.kind === "screenshot_saved") {
          const shotPath = msg.notification.path;
          const fileName = String(shotPath || "").split(/[\\/]/).pop() || "screenshot.png";
          pushToast(`Saved ${fileName}`, {
            actionLabel: "Show in folder",
            ttlMs: 6500,
            onAction: () => post({ type: "reveal_in_explorer", path: shotPath }),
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
        else if (msg.modal === "settings:playback") openSettingsModal("playback");
        else if (msg.modal === "settings:tracks") openSettingsModal("tracks");
        else if (msg.modal === "settings:engine") openSettingsModal("engine");
        else if (msg.modal === "settings:system") openSettingsModal("system");
        else if (msg.modal === "url") openUrlModal();
        else if (msg.modal === "shortcuts") openShortcutsModal();
        else if (msg.modal === "shortcuts_toggle") {
          if (state.modalKind === "shortcuts") closeModal();
          else openShortcutsModal();
        } else if (msg.modal === "queue") setQueueOpen(true);
        else if (msg.modal === "queue_toggle") setQueueOpen(!state.queueOpen);
        else if (msg.modal === "home") setMode("home");
        break;
    }
  };

  setupScrubber();
  setupKeyboard();
  bindEvents();
  post({ type: "ready" });
})();

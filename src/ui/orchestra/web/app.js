(() => {
  const i18n = window.OrchI18n;
  const { t } = i18n;
  const { escapeHtml, isDisplayLog, buildEventNode, buildProbeCard } = window.OrchRender;
  const { renderRoleView, fetchRolePage } = window.OrchRoleView;
  const PALETTE = ["#e60012", "#00b4d8", "#ffd100", "#2ec4b6", "#ff6b35", "#9b5de5", "#f15bb5", "#8ac926"];
  const EVENT_PAGE_SIZE = 80;
  const PROBE_PAGE_SIZE = 50;
  const ROLE_TURN_PAGE_SIZE = 24;

  const state = {
    meta: null,
    branch: "b0",
    humanRole: null,
    view: "god",
    activeRole: null,
    roleData: null,
    roleLoading: false,
    roleLoadingOlder: false,
    expandThinking: false,
    roleReqId: 0,
    includeLogs: false,
    hasLogEvents: false,
    round: 0,
    paused: null,
    lastSeq: -1,
    waking: new Set(),
    pending: null,
    done: false,
    events: [],
    eventsStart: 0,
    eventsTotal: 0,
    loadingOlderEvents: false,
    probes: [],
    probesLoaded: false,
    probesStart: 0,
    probesTotal: 0,
    loadingOlderProbes: false,
    colors: new Map(),
    es: null,
    abortCtrl: null,
    reqId: 0,
  };

  const $ = (id) => document.getElementById(id);
  const feedEl = $("feed");
  const roleViewEl = $("role-view");
  const stageNavEl = $("stage-nav");
  const inputEl = $("input");
  const sendBtn = $("send-btn");
  const composerEl = $("composer");
  const logsBtn = $("logs-btn");
  const probesBodyEl = $("probes-body");

  function colorOf(name) {
    if (!state.colors.has(name)) {
      const idx = state.colors.size % PALETTE.length;
      state.colors.set(name, PALETTE[idx]);
    }
    return state.colors.get(name);
  }

  function renderCtx() {
    return {
      humanRole: state.humanRole,
      hasLogEvents: state.hasLogEvents,
      colorOf,
    };
  }

  function setView(mode) {
    state.view = mode;
    $("view-player").classList.toggle("active", mode === "player");
    $("view-god").classList.toggle("active", mode === "god");
    renderSidebar();
    renderFeed(true);
    if (document.body.dataset.probes === "open" && mode === "god" && !state.probesLoaded) {
      loadLatestProbes();
    } else {
      renderProbes();
    }
  }

  function visibleInView(ev) {
    if (state.view === "god" || !state.humanRole) return true;
    const me = state.humanRole;
    if (ev.type === "say") return !ev.to || ev.to === "all" || ev.to === me;
    if (ev.type === "reply") return ev.from === me;
    if (ev.type === "log") {
      const data = ev.data;
      if (data && typeof data === "object" && Array.isArray(data.visible_to)) {
        return data.visible_to.includes("all") || data.visible_to.includes(me);
      }
      return true;
    }
    return ev.type !== "fail";
  }

  function insertMention(roleName) {
    if (!state.humanRole || roleName === state.humanRole || state.done) return;
    const prefix = `@${roleName} `;
    const val = inputEl.value;
    const sep = val && !val.endsWith("\n") ? "\n" : "";
    inputEl.value = val + sep + prefix;
    inputEl.focus();
  }

  function buildMoreBar(remaining, loading) {
    const bar = document.createElement("button");
    bar.type = "button";
    bar.id = "feed-more";
    bar.className = "feed-more";
    bar.disabled = loading;
    bar.textContent = loading
      ? t("loading_older")
      : t("load_older", { n: remaining });
    bar.addEventListener("click", () => loadOlderEvents());
    return bar;
  }

  function syncMoreBar() {
    const existing = $("feed-more");
    if (state.eventsStart <= 0) {
      if (existing) existing.remove();
      return;
    }
    const bar = buildMoreBar(state.eventsStart, state.loadingOlderEvents);
    if (existing) existing.replaceWith(bar);
    else feedEl.prepend(bar);
  }

  function renderFeed(scrollToBottom) {
    const nearBottom =
      scrollToBottom || feedEl.scrollHeight - feedEl.scrollTop - feedEl.clientHeight < 120;
    const frag = document.createDocumentFragment();
    const ctx = renderCtx();
    if (state.eventsStart > 0) {
      frag.appendChild(buildMoreBar(state.eventsStart, state.loadingOlderEvents));
    }
    for (const ev of state.events) {
      if (ev.type === "wake" || !visibleInView(ev)) {
        continue;
      }
      const node = buildEventNode(ctx, ev);
      if (node) frag.appendChild(node);
    }
    feedEl.innerHTML = "";
    feedEl.appendChild(frag);
    if (nearBottom) feedEl.scrollTop = feedEl.scrollHeight;
  }

  function syncMainSurface() {
    const inRole = Boolean(state.activeRole);
    feedEl.hidden = inRole;
    roleViewEl.hidden = !inRole;
    if (stageNavEl) stageNavEl.classList.toggle("active", !inRole);
    const viewSeg = $("view-seg");
    if (viewSeg) viewSeg.hidden = inRole;
    logsBtn.hidden = inRole;
  }

  function showStage() {
    if (!state.activeRole) return;
    state.activeRole = null;
    state.roleData = null;
    state.roleLoading = false;
    state.roleLoadingOlder = false;
    syncMainSurface();
    renderSidebar();
    renderFeed(false);
  }

  function paintRoleView(scrollToBottom) {
    if (!state.activeRole) return;
    const scrollEl = renderRoleView(roleViewEl, {
      roleName: state.activeRole,
      color: colorOf(state.activeRole),
      data: state.roleData,
      loading: state.roleLoading,
      loadingOlder: state.roleLoadingOlder,
      expandThinking: state.expandThinking,
      onBack: () => showStage(),
      onRefresh: () => loadRoleContext(state.activeRole, false),
      onToggleThinking: () => {
        state.expandThinking = !state.expandThinking;
        paintRoleView(false);
      },
      onLoadOlder: () => loadOlderRoleTurns(),
    });
    if (scrollToBottom && scrollEl) {
      scrollEl.scrollTop = scrollEl.scrollHeight;
    }
  }

  async function loadRoleContext(roleName, scrollToBottom) {
    state.activeRole = roleName;
    state.roleReqId += 1;
    const reqId = state.roleReqId;
    state.roleLoading = true;
    syncMainSurface();
    renderSidebar();
    paintRoleView(false);
    try {
      const data = await fetchRolePage(state.branch, roleName, ROLE_TURN_PAGE_SIZE);
      if (!data || reqId !== state.roleReqId || state.activeRole !== roleName) return;
      state.roleData = data;
      state.roleLoading = false;
      paintRoleView(scrollToBottom);
    } catch {
      if (reqId === state.roleReqId) {
        state.roleLoading = false;
        paintRoleView(false);
      }
    }
  }

  async function loadOlderRoleTurns() {
    if (!state.activeRole || !state.roleData?.has_more || state.roleLoadingOlder) return;
    state.roleLoadingOlder = true;
    paintRoleView(false);
    const reqId = state.roleReqId;
    const roleName = state.activeRole;
    try {
      const older = await fetchRolePage(state.branch, roleName, ROLE_TURN_PAGE_SIZE, state.roleData.start);
      if (!older || reqId !== state.roleReqId || state.activeRole !== roleName) return;
      state.roleData = {
        ...state.roleData,
        turns: (older.turns || []).concat(state.roleData.turns || []),
        start: older.start || 0,
        has_more: Boolean(older.has_more),
      };
      state.roleLoadingOlder = false;
      paintRoleView(false);
    } catch {
      if (reqId === state.roleReqId) {
        state.roleLoadingOlder = false;
        paintRoleView(false);
      }
    }
  }

  function renderSidebar() {
    if (!state.meta) return;
    $("exp-name").textContent = state.meta.name;

    const multiBranch = state.meta.branches.length > 1;
    $("branch-section").hidden = !multiBranch;
    if (multiBranch) {
      const bList = $("branch-list");
      const frag = document.createDocumentFragment();
      for (const b of state.meta.branches) {
        const li = document.createElement("li");
        li.className = "nav-item" + (b === state.branch ? " active" : "");
        li.innerHTML =
          `<span class="dot" style="background:${colorOf(b)}"></span>` +
          `<span class="nav-name">${escapeHtml(b)}</span>`;
        li.addEventListener("click", () => switchBranch(b));
        frag.appendChild(li);
      }
      bList.innerHTML = "";
      bList.appendChild(frag);
    }

    const rList = $("role-list");
    const rFrag = document.createDocumentFragment();
    for (const r of state.meta.roles) {
      const li = document.createElement("li");
      const isSelected = state.activeRole === r.name;
      li.className = "nav-item" + (r.human ? " is-human" : "") + (isSelected ? " active" : "");
      const thinking = state.waking.has(r.name) && !(state.pending && state.pending.role === r.name);
      let badge = "";
      if (r.human) badge = `<span class="tag me">YOU</span>`;
      else if (thinking) badge = `<span class="tag thinking">THINK</span>`;
      else if (r.mcp) badge = `<span class="tag mcp-tag">MCP</span>`;
      const subtitle =
        r.title && r.title !== r.name ? `<span class="nav-sub">${escapeHtml(r.title)}</span>` : "";
      li.innerHTML =
        `<span class="dot" style="background:${colorOf(r.name)}"></span>` +
        `<span class="nav-name">${escapeHtml(r.name)}${subtitle}</span>` +
        badge;
      if (!r.human) {
        li.title = t("role_inspect_title", { name: r.name });
        li.addEventListener("click", () => loadRoleContext(r.name, true));
      }
      if (state.humanRole && !r.human) {
        const mentionBtn = document.createElement("button");
        mentionBtn.type = "button";
        mentionBtn.className = "mention-mini";
        mentionBtn.textContent = "@";
        mentionBtn.title = t("mention_title", { name: r.name });
        mentionBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          insertMention(r.name);
        });
        li.appendChild(mentionBtn);
      }
      rFrag.appendChild(li);
      if (state.view === "god" && r.vars && Object.keys(r.vars).length) {
        const cardEl = document.createElement("div");
        cardEl.className = "role-card-preview";
        cardEl.textContent = Object.entries(r.vars)
          .map(([k, v]) => `${k}: ${v}`)
          .join("\n");
        rFrag.appendChild(cardEl);
      }
    }
    rList.innerHTML = "";
    rList.appendChild(rFrag);
  }

  function appendLiveEvent(ev, isClean) {
    if (ev.type === "round") {
      state.round = ev.round;
      state.paused = null;
      updateStatus();
    } else if (ev.type === "wake") {
      state.waking = new Set(ev.who || []);
      state.paused = null;
      renderSidebar();
      updateComposer();
      updateStatus();
      return;
    } else if (ev.type === "done") {
      state.done = true;
      state.paused = null;
      state.waking.clear();
      renderSidebar();
      updateComposer();
      updateStatus();
      if (state.activeRole) loadRoleContext(state.activeRole, false);
    } else if (ev.type === "pause") {
      state.paused = ev.reason || t("pause_default");
      state.waking.clear();
      renderSidebar();
      updateComposer();
      updateStatus();
    } else if (ev.type === "reply") {
      state.waking.delete(ev.from);
      renderSidebar();
      updateStatus();
      if (state.activeRole && ev.from === state.activeRole) {
        loadRoleContext(state.activeRole, true);
      }
    }
    if (!state.includeLogs && isClean === false) return;

    state.events.push(ev);
    state.eventsTotal += 1;

    if (isDisplayLog(ev) && !state.hasLogEvents) {
      state.hasLogEvents = true;
      renderFeed(false);
      return;
    }
    if (!visibleInView(ev)) return;
    const nearBottom = feedEl.scrollHeight - feedEl.scrollTop - feedEl.clientHeight < 120;
    const node = buildEventNode(renderCtx(), ev);
    if (node) {
      feedEl.appendChild(node);
      if (nearBottom) feedEl.scrollTop = feedEl.scrollHeight;
    }
  }

  function buildProbesMoreBar() {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.id = "probes-more";
    btn.className = "feed-more";
    btn.disabled = state.loadingOlderProbes;
    btn.textContent = state.loadingOlderProbes
      ? t("loading_older_probes")
      : t("load_older_probes", { n: state.probesStart });
    btn.addEventListener("click", () => loadOlderProbes());
    return btn;
  }

  function renderProbes() {
    $("probe-count").textContent = String(state.probesTotal);
    probesBodyEl.innerHTML = "";
    if (state.view === "player" && state.humanRole) {
      const note = document.createElement("div");
      note.className = "empty-note";
      note.style.whiteSpace = "pre-line";
      note.textContent = t("probes_hidden");
      probesBodyEl.appendChild(note);
      return;
    }
    if (!state.probesLoaded) {
      const note = document.createElement("div");
      note.className = "empty-note";
      note.textContent = state.probesTotal ? t("probes_click_load") : t("probes_empty");
      probesBodyEl.appendChild(note);
      return;
    }
    if (!state.probes.length) {
      const note = document.createElement("div");
      note.className = "empty-note";
      note.textContent = t("probes_empty");
      probesBodyEl.appendChild(note);
      return;
    }
    const frag = document.createDocumentFragment();
    for (let i = state.probes.length - 1; i >= 0; i--) {
      frag.appendChild(buildProbeCard(state.probes[i]));
    }
    if (state.probesStart > 0) frag.appendChild(buildProbesMoreBar());
    probesBodyEl.appendChild(frag);
  }

  async function loadLatestProbes() {
    const reqId = state.reqId;
    const branch = state.branch;
    const signal = state.abortCtrl ? state.abortCtrl.signal : undefined;
    try {
      const res = await fetch(
        `/api/branch/probes?branch=${encodeURIComponent(branch)}&limit=${PROBE_PAGE_SIZE}`,
        { signal },
      );
      if (!res.ok || reqId !== state.reqId) return;
      const data = await res.json();
      if (reqId !== state.reqId) return;
      state.probes = data.items || [];
      state.probesStart = data.start || 0;
      state.probesTotal = data.total || 0;
      state.probesLoaded = true;
      renderProbes();
    } catch {
      // Ignore aborted requests on branch switch.
    }
  }

  async function loadOlderProbes() {
    if (state.loadingOlderProbes || state.probesStart <= 0 || !state.probesLoaded) return;
    state.loadingOlderProbes = true;
    const existingBtn = $("probes-more");
    if (existingBtn) existingBtn.replaceWith(buildProbesMoreBar());

    const reqId = state.reqId;
    const branch = state.branch;
    const before = state.probesStart;
    const signal = state.abortCtrl ? state.abortCtrl.signal : undefined;
    try {
      const res = await fetch(
        `/api/branch/probes?branch=${encodeURIComponent(branch)}&before=${before}&limit=${PROBE_PAGE_SIZE}`,
        { signal },
      );
      if (!res.ok || reqId !== state.reqId) return;
      const data = await res.json();
      if (reqId !== state.reqId) return;
      const older = data.items || [];
      state.probes = older.concat(state.probes);
      state.probesStart = data.start || 0;
      state.loadingOlderProbes = false;

      const btn = $("probes-more");
      if (btn) btn.remove();
      const frag = document.createDocumentFragment();
      for (let i = older.length - 1; i >= 0; i--) {
        frag.appendChild(buildProbeCard(older[i]));
      }
      if (state.probesStart > 0) frag.appendChild(buildProbesMoreBar());
      probesBodyEl.appendChild(frag);
    } catch {
      state.loadingOlderProbes = false;
    }
  }

  function updateComposer() {
    if (!state.humanRole) {
      composerEl.hidden = true;
      return;
    }
    composerEl.hidden = false;
    $("role-chip").textContent = state.humanRole;
    inputEl.disabled = state.done;
    if (state.pending) {
      composerEl.dataset.state = "active";
      sendBtn.disabled = false;
      $("composer-hint").textContent = t("composer_your_turn", { role: state.pending.role });
      if (document.activeElement !== inputEl) inputEl.focus();
    } else {
      composerEl.dataset.state = "idle";
      sendBtn.disabled = true;
      const hint = state.done
        ? t("composer_done")
        : state.paused
          ? t("composer_paused")
          : state.waking.size
            ? t("composer_waiting_roles", { roles: Array.from(state.waking).join(t("role_sep")) })
            : t("composer_waiting_next");
      $("composer-hint").textContent = hint;
    }
  }

  function updateStatus() {
    $("round-badge").textContent = `ROUND ${state.round}`;
    if (state.done) $("status-text").textContent = t("status_done");
    else if (state.paused) $("status-text").textContent = t("status_paused", { reason: state.paused });
    else if (state.pending) $("status-text").textContent = t("status_your_turn", { role: state.pending.role });
    else if (state.waking.size) {
      $("status-text").textContent = t("status_thinking", {
        roles: Array.from(state.waking).join(t("role_sep")),
      });
    } else $("status-text").textContent = t("status_running");
  }

  async function submitInput() {
    if (!state.pending) return;
    const text = inputEl.value.trim();
    const role = state.pending.role;
    sendBtn.disabled = true;
    const res = await fetch("/api/reply", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ role, text }),
    });
    if (res.ok) {
      inputEl.value = "";
      state.pending = null;
      updateComposer();
      updateStatus();
    } else {
      sendBtn.disabled = false;
    }
  }

  async function loadOlderEvents() {
    if (state.loadingOlderEvents || state.eventsStart <= 0) return false;
    state.loadingOlderEvents = true;
    syncMoreBar();

    const reqId = state.reqId;
    const branch = state.branch;
    const before = state.eventsStart;
    const inc = state.includeLogs ? "1" : "0";
    const signal = state.abortCtrl ? state.abortCtrl.signal : undefined;
    try {
      const res = await fetch(
        `/api/branch/events?branch=${encodeURIComponent(branch)}&before=${before}&limit=${EVENT_PAGE_SIZE}&include_logs=${inc}`,
        { signal },
      );
      if (!res.ok || reqId !== state.reqId) return false;
      const data = await res.json();
      if (reqId !== state.reqId) return false;

      const older = data.items || [];
      const prevHeight = feedEl.scrollHeight;
      const prevTop = feedEl.scrollTop;

      state.events = older.concat(state.events);
      state.eventsStart = data.start || 0;
      state.loadingOlderEvents = false;

      const frag = document.createDocumentFragment();
      const ctx = renderCtx();
      for (const ev of older) {
        if (ev.type === "wake" || !visibleInView(ev)) {
          continue;
        }
        const node = buildEventNode(ctx, ev);
        if (node) frag.appendChild(node);
      }

      const moreBar = $("feed-more");
      if (moreBar) moreBar.after(frag);
      else feedEl.prepend(frag);
      syncMoreBar();

      feedEl.scrollTop = prevTop + (feedEl.scrollHeight - prevHeight);
      return true;
    } catch {
      if (reqId === state.reqId) {
        state.loadingOlderEvents = false;
        syncMoreBar();
      }
      return false;
    }
  }

  function connectLiveStream(branchId, afterCursor, reqId) {
    const es = new EventSource(
      `/events?branch=${encodeURIComponent(branchId)}&after=${afterCursor}`,
    );
    state.es = es;
    es.onmessage = (msg) => {
      if (reqId !== state.reqId) return;
      const item = JSON.parse(msg.data);
      if (typeof item.seq === "number") {
        if (item.seq <= state.lastSeq) return;
        state.lastSeq = item.seq;
      }
      if (item.kind === "event") {
        appendLiveEvent(item.event, item.clean);
      } else if (item.kind === "probe") {
        state.probesTotal += 1;
        $("probe-count").textContent = String(state.probesTotal);
        if (state.probesLoaded) {
          state.probes.push(item.probe);
          if (!(state.view === "player" && state.humanRole)) {
            const empty = probesBodyEl.querySelector(".empty-note");
            if (empty) empty.remove();
            probesBodyEl.prepend(buildProbeCard(item.probe));
          }
        }
      } else if (item.kind === "need_input") {
        state.pending = { role: item.role, prompt: item.prompt };
        const lastEv = state.events[state.events.length - 1];
        const duplicated =
          lastEv &&
          lastEv.type === "log" &&
          lastEv.data &&
          typeof lastEv.data.text === "string" &&
          lastEv.data.text === item.prompt;
        if (item.prompt && !duplicated) {
          const div = document.createElement("div");
          div.className = "p5-card msg-narrate";
          div.textContent = t("input_prompt", { role: item.role, prompt: item.prompt });
          feedEl.appendChild(div);
          feedEl.scrollTop = feedEl.scrollHeight;
        }
        renderSidebar();
        updateComposer();
        updateStatus();
      } else if (item.kind === "input_done") {
        state.pending = null;
        renderSidebar();
        updateComposer();
        updateStatus();
      }
    };
  }

  async function switchBranch(branchId) {
    state.reqId += 1;
    const reqId = state.reqId;
    if (state.abortCtrl) state.abortCtrl.abort();
    state.abortCtrl = new AbortController();
    if (state.es) {
      state.es.close();
      state.es = null;
    }

    state.branch = branchId;
    state.hasLogEvents = false;
    state.round = 0;
    state.paused = null;
    state.lastSeq = -1;
    state.waking.clear();
    state.done = false;
    state.events = [];
    state.eventsStart = 0;
    state.eventsTotal = 0;
    state.loadingOlderEvents = false;
    state.probes = [];
    state.probesLoaded = false;
    state.probesStart = 0;
    state.probesTotal = 0;
    state.loadingOlderProbes = false;

    feedEl.innerHTML = `<div class="empty-note">${escapeHtml(t("loading_latest"))}</div>`;
    renderSidebar();
    renderProbes();
    updateComposer();
    updateStatus();

    const inc = state.includeLogs ? "1" : "0";
    try {
      const res = await fetch(
        `/api/branch/events?branch=${encodeURIComponent(branchId)}&limit=${EVENT_PAGE_SIZE}&include_logs=${inc}`,
        { signal: state.abortCtrl.signal },
      );
      if (!res.ok || reqId !== state.reqId) return;
      const data = await res.json();
      if (reqId !== state.reqId) return;

      const snap = data.snapshot || {};
      state.round = snap.round || 0;
      state.waking = new Set(snap.waking || []);
      state.paused = snap.paused != null ? (snap.paused || t("pause_default")) : null;
      state.done = Boolean(snap.done);
      state.hasLogEvents = Boolean(snap.has_display_logs);
      state.probesTotal = snap.probe_total || 0;
      state.pending = data.pending || null;

      state.events = data.items || [];
      state.eventsStart = data.start || 0;
      state.eventsTotal = data.total || 0;
      const sseCursor = data.sse_cursor || 0;
      state.lastSeq = sseCursor - 1;

      renderSidebar();
      renderFeed(true);
      renderProbes();
      updateComposer();
      updateStatus();

      let autoFills = 0;
      while (
        reqId === state.reqId &&
        state.eventsStart > 0 &&
        feedEl.scrollHeight <= feedEl.clientHeight + 40 &&
        autoFills < 3
      ) {
        autoFills += 1;
        const ok = await loadOlderEvents();
        if (!ok) break;
      }
      if (reqId === state.reqId && autoFills > 0) {
        feedEl.scrollTop = feedEl.scrollHeight;
      }

      if (reqId !== state.reqId) return;
      connectLiveStream(branchId, sseCursor, reqId);
      if (document.body.dataset.probes === "open" && !(state.view === "player" && state.humanRole)) {
        loadLatestProbes();
      }
      if (state.activeRole) {
        loadRoleContext(state.activeRole, true);
      }
    } catch {
      // Ignore aborted requests on rapid branch switching.
    }
  }

  feedEl.addEventListener("scroll", () => {
    if (feedEl.scrollTop < 180 && state.eventsStart > 0 && !state.loadingOlderEvents) {
      loadOlderEvents();
    }
  });

  probesBodyEl.addEventListener("scroll", () => {
    const remain = probesBodyEl.scrollHeight - probesBodyEl.scrollTop - probesBodyEl.clientHeight;
    if (remain < 140 && state.probesStart > 0 && !state.loadingOlderProbes) {
      loadOlderProbes();
    }
  });

  if (stageNavEl) stageNavEl.addEventListener("click", () => showStage());
  $("view-player").addEventListener("click", () => setView("player"));
  $("view-god").addEventListener("click", () => setView("god"));
  $("lang-btn").addEventListener("click", () => {
    i18n.toggle();
    renderSidebar();
    renderFeed(false);
    paintRoleView(false);
    renderProbes();
    updateComposer();
    updateStatus();
  });
  logsBtn.addEventListener("click", () => {
    state.includeLogs = !state.includeLogs;
    logsBtn.classList.toggle("active", state.includeLogs);
    switchBranch(state.branch);
  });
  $("theme-btn").addEventListener("click", () => {
    const next = document.documentElement.dataset.theme === "light" ? "dark" : "light";
    if (next === "light") document.documentElement.dataset.theme = "light";
    else delete document.documentElement.dataset.theme;
    try {
      localStorage.setItem("dayan.theme", next);
    } catch {
      // Ignore storage failures in restricted contexts.
    }
  });
  $("probes-btn").addEventListener("click", () => {
    const open = document.body.dataset.probes !== "open";
    document.body.dataset.probes = open ? "open" : "closed";
    if (open && !state.probesLoaded && !(state.view === "player" && state.humanRole)) {
      loadLatestProbes();
    }
  });
  $("probes-close").addEventListener("click", () => {
    document.body.dataset.probes = "closed";
  });
  sendBtn.addEventListener("click", submitInput);
  inputEl.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      submitInput();
    }
  });

  async function boot() {
    const res = await fetch("/api/meta");
    const data = await res.json();
    state.meta = data.meta;
    i18n.init(state.meta.lang);
    const human = state.meta.roles.find((r) => r.human);
    if (human) {
      state.humanRole = human.name;
      state.view = "player";
    } else {
      state.view = "god";
    }
    if (data.pending) state.pending = data.pending;
    $("view-player").classList.toggle("active", state.view === "player");
    $("view-god").classList.toggle("active", state.view === "god");
    logsBtn.classList.toggle("active", state.includeLogs);
    syncMainSurface();
    switchBranch(state.meta.branches[0] || "b0");
  }

  boot();
})();

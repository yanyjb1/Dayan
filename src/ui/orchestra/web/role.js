(() => {
  const { t } = window.OrchI18n;

  function formatTokens(usage) {
    if (!usage || typeof usage !== "object") return "";
    const p = usage.prompt_tokens || 0;
    const c = usage.completion_tokens || 0;
    const usd = typeof usage.usd === "number" ? usage.usd : null;
    const cny = typeof usage.cny === "number" ? usage.cny : null;
    const cost = cny && cny > 0 ? `¥${cny.toFixed(4)}` : usd && usd > 0 ? `$${usd.toFixed(4)}` : "";
    const parts = [`in ${p.toLocaleString()}`, `out ${c.toLocaleString()}`];
    if (cost) parts.push(cost);
    return parts.join(" · ");
  }

  function prettyJson(raw) {
    if (raw === null || raw === undefined) return "";
    if (typeof raw !== "string") return JSON.stringify(raw, null, 2);
    const trimmed = raw.trim();
    if (!trimmed) return "";
    try {
      return JSON.stringify(JSON.parse(trimmed), null, 2);
    } catch {
      return raw;
    }
  }

  function buildCopyButton(text) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "ctx-copy";
    btn.textContent = t("role_copy");
    btn.addEventListener("click", () => {
      navigator.clipboard?.writeText(String(text || "")).catch(() => {});
      btn.textContent = t("role_copied");
      setTimeout(() => {
        btn.textContent = t("role_copy");
      }, 1200);
    });
    return btn;
  }

  function buildSystemCard(system, tools) {
    const details = document.createElement("details");
    details.className = "role-system";
    const summary = document.createElement("summary");
    const left = document.createElement("span");
    left.textContent = t("role_system_prompt");
    const right = document.createElement("span");
    const len = typeof system === "string" ? system.length : 0;
    right.textContent = t("role_chars", { n: len });
    summary.append(left, right);
    details.appendChild(summary);

    const body = document.createElement("div");
    body.className = "role-system-body";
    body.textContent = system || t("role_system_empty");
    details.appendChild(body);

    if (Array.isArray(tools) && tools.length > 0) {
      const strip = document.createElement("div");
      strip.className = "role-tools-strip";
      const label = document.createElement("span");
      label.textContent = t("role_mcp_tools", { n: tools.length });
      strip.appendChild(label);
      for (const td of tools) {
        const name = td?.function?.name || td?.name || "?";
        const chip = document.createElement("span");
        chip.className = "role-chip";
        chip.textContent = name;
        strip.appendChild(chip);
      }
      details.appendChild(strip);
    }
    return details;
  }

  function buildToolCard(req, res) {
    const details = document.createElement("details");
    details.className = "ctx-tool";

    const summary = document.createElement("summary");
    const name = req?.name || res?.name || "tool";
    const left = document.createElement("span");
    left.textContent = `⚙ ${name}`;

    const right = document.createElement("span");
    let ok = true;
    if (res && Array.isArray(res.ok)) {
      ok = res.ok.every((it) => it && it.ok === true);
    }
    const dur = res && typeof res.duration_ms === "number" ? ` · ${res.duration_ms}ms` : "";
    right.className = `ctx-tool-status ${ok ? "ok" : "err"}`;
    right.textContent = (res ? (ok ? "ok" : "error") : "pending") + dur;
    summary.append(left, right);
    details.appendChild(summary);

    const body = document.createElement("div");
    body.className = "ctx-tool-body";
    if (req && req.args) {
      const argLabel = document.createElement("div");
      argLabel.textContent = t("role_tool_args");
      const argPre = document.createElement("pre");
      argPre.className = "ctx-tool-pre";
      argPre.textContent = prettyJson(req.args);
      body.append(argLabel, argPre);
    }
    if (res) {
      const resLabel = document.createElement("div");
      resLabel.textContent = t("role_tool_result");
      const resPre = document.createElement("pre");
      resPre.className = "ctx-tool-pre";
      const text = res.result || (Array.isArray(res.ok) && res.ok[0]?.error) || "";
      resPre.textContent = text;
      body.append(resLabel, resPre);
    }
    details.appendChild(body);
    return details;
  }

  function buildTurnNode(turn, expandThinking) {
    const wrap = document.createElement("article");
    wrap.className = "role-turn";

    const head = document.createElement("div");
    head.className = "role-turn-head";
    const num = document.createElement("span");
    num.className = "role-turn-tag";
    num.textContent = `TURN #${(turn.index ?? 0) + 1}`;
    head.appendChild(num);
    if (turn.compact) {
      const c = document.createElement("span");
      c.className = "role-turn-tag";
      c.textContent = "COMPACT";
      head.appendChild(c);
    }
    wrap.appendChild(head);

    const blocks = Array.isArray(turn.blocks) ? turn.blocks : [];
    const resultsByCall = new Map();
    for (const blk of blocks) {
      if (blk.kind === "tool_result" && blk.call_id) {
        resultsByCall.set(blk.call_id, blk);
      }
    }
    const consumedResults = new Set();

    for (const blk of blocks) {
      const kind = blk.kind || "";
      if (kind === "user" || kind === "wake") {
        const card = document.createElement("div");
        card.className = `ctx-block is-${kind}`;
        const h = document.createElement("div");
        h.className = "ctx-head";
        const label = document.createElement("span");
        label.textContent = kind === "wake" ? "WAKE" : "USER";
        const fullText = [blk.prefix, blk.content, blk.suffix].filter(Boolean).join("\n");
        h.append(label, buildCopyButton(fullText));
        const prose = document.createElement("div");
        prose.className = "ctx-prose";
        prose.textContent = fullText;
        card.append(h, prose);
        wrap.appendChild(card);
      } else if (kind === "reasoning") {
        const text = blk.content || "";
        if (!text) continue;
        const details = document.createElement("details");
        details.className = "ctx-thinking";
        if (expandThinking) details.open = true;
        const summary = document.createElement("summary");
        const l = document.createElement("span");
        l.textContent = "thinking";
        const r = document.createElement("span");
        r.textContent = t("role_chars", { n: text.length });
        summary.append(l, r);
        const body = document.createElement("div");
        body.className = "ctx-thinking-body";
        body.textContent = text;
        details.append(summary, body);
        wrap.appendChild(details);
      } else if (kind === "tool_request") {
        const res = blk.call_id ? resultsByCall.get(blk.call_id) : null;
        if (res && blk.call_id) consumedResults.add(blk.call_id);
        wrap.appendChild(buildToolCard(blk, res));
      } else if (kind === "tool_result") {
        if (blk.call_id && consumedResults.has(blk.call_id)) continue;
        wrap.appendChild(buildToolCard(null, blk));
      } else if (kind === "assistant") {
        const text = blk.content || "";
        const card = document.createElement("div");
        card.className = "ctx-block is-assistant";
        const h = document.createElement("div");
        h.className = "ctx-head";
        const label = document.createElement("span");
        label.textContent = "ASSISTANT";
        h.append(label, buildCopyButton(text));
        const prose = document.createElement("div");
        prose.className = "ctx-prose";
        prose.textContent = text;
        card.append(h, prose);
        wrap.appendChild(card);
      }
    }
    return wrap;
  }

  function renderRoleView(container, opts) {
    const {
      roleName,
      color,
      data,
      loading,
      loadingOlder,
      expandThinking,
      onBack,
      onRefresh,
      onToggleThinking,
      onLoadOlder,
    } = opts;

    container.innerHTML = "";

    const bar = document.createElement("div");
    bar.className = "role-bar";

    const left = document.createElement("div");
    left.className = "role-bar-left";
    const dot = document.createElement("span");
    dot.className = "role-bar-dot";
    dot.style.background = color;
    const nameEl = document.createElement("span");
    nameEl.className = "role-bar-name";
    nameEl.textContent = roleName;
    left.append(dot, nameEl);

    if (data && data.available) {
      const modelLabel = [data.provider, data.model].filter(Boolean).join(":");
      if (modelLabel) {
        const chip = document.createElement("span");
        chip.className = "role-chip";
        chip.textContent = modelLabel;
        left.appendChild(chip);
      }
      const usageText = formatTokens(data.usage);
      if (usageText) {
        const chip = document.createElement("span");
        chip.className = "role-chip";
        chip.textContent = usageText;
        left.appendChild(chip);
      }
    }

    const right = document.createElement("div");
    right.className = "role-bar-right";

    const thinkBtn = document.createElement("button");
    thinkBtn.type = "button";
    thinkBtn.className = "role-btn" + (expandThinking ? " active" : "");
    thinkBtn.textContent = expandThinking ? t("role_collapse_thinking") : t("role_expand_thinking");
    thinkBtn.addEventListener("click", onToggleThinking);

    const refreshBtn = document.createElement("button");
    refreshBtn.type = "button";
    refreshBtn.className = "role-btn";
    refreshBtn.textContent = t("role_refresh");
    refreshBtn.addEventListener("click", onRefresh);

    const backBtn = document.createElement("button");
    backBtn.type = "button";
    backBtn.className = "role-btn";
    backBtn.textContent = t("role_back_stage");
    backBtn.addEventListener("click", onBack);

    right.append(thinkBtn, refreshBtn, backBtn);
    bar.append(left, right);
    container.appendChild(bar);

    const scroll = document.createElement("div");
    scroll.className = "role-scroll";
    const sheet = document.createElement("div");
    sheet.className = "role-sheet";

    if (loading && !data) {
      const note = document.createElement("div");
      note.className = "empty-note";
      note.textContent = t("role_loading");
      sheet.appendChild(note);
    } else if (!data || !data.available) {
      const note = document.createElement("div");
      note.className = "empty-note";
      const reason = data?.reason || "not_started";
      note.textContent =
        reason === "no_session" || reason === "not_started"
          ? t("role_not_started")
          : t("role_unavailable", { reason });
      sheet.appendChild(note);
    } else {
      sheet.appendChild(buildSystemCard(data.system, data.tools));
      if (data.has_more) {
        const more = document.createElement("button");
        more.type = "button";
        more.className = "feed-more";
        more.disabled = Boolean(loadingOlder);
        more.textContent = loadingOlder
          ? t("loading_older")
          : t("role_load_older", { n: data.start });
        more.addEventListener("click", onLoadOlder);
        sheet.appendChild(more);
      }
      if (!data.turns || data.turns.length === 0) {
        const note = document.createElement("div");
        note.className = "empty-note";
        note.textContent = t("role_no_turns");
        sheet.appendChild(note);
      } else {
        for (const turn of data.turns) {
          sheet.appendChild(buildTurnNode(turn, expandThinking));
        }
      }
    }

    scroll.appendChild(sheet);
    container.appendChild(scroll);
    return scroll;
  }

  function fetchRolePage(branch, role, limit, before) {
    const base = `/api/branch/role/context?branch=${encodeURIComponent(branch)}&role=${encodeURIComponent(role)}&limit=${limit}`;
    const url = before !== undefined ? `${base}&before=${before}` : base;
    return fetch(url).then((res) => (res.ok ? res.json() : null));
  }

  window.OrchRoleView = { renderRoleView, fetchRolePage };
})();

// du-t3 docs pane suite: synchronized, color-coded multi-pane code views for mdBook.
//
// Authoring (see docs/appendix/doc-panes.md for the full guide):
//
//   <div class="dtt-flow" data-preset="why" data-legend="1:Hole|2:Context">
//
//   ```rust,pane-surface        (one fenced block per pane)
//   ```
//   ```text,pane-dtt
//   ```
//
//   </div>
//
// Pane kinds (tag a block with `pane-<kind>`):
//   surface  du_t3::program! code          rust     plain userspace Rust
//   lowered  emitted Rust (generated)      ir       driver view
//   dtt      cargo du-t3 diagnostics       rustc    raw rustc diagnostics (auto-collapsed)
//   eval     type-level reduction trace    run      runtime output
//   term     shell command + output        lean     Lean 4
//
// Flow attributes:
//   data-preset  lowering | interop | check | why | compute | record | pi | holes | rosetta
//   data-titles  pane titles, "A|B|C"; a toggle pane uses "Broken / Fixed"
//   data-legend  "1:Label|2:Label" for the color-linked regions
//   data-steps   "1:Caption|2:Caption" turns on the guided stepper
//   data-cols    relative column widths, "1|1.3|1"
//
// Block flags: `alt` merges the block into the previous pane as a toggle view;
// `full` disables auto-collapse on a long rustc pane.
//
// Region markers inside any pane: OPEN is slash-star-[N-star-slash, CLOSE is slash-star-]-star-slash.
// They nest, and they are stripped after syntax highlighting so colors survive.
(function () {
  "use strict";

  var MARKER_RE = /\/\*\[(\d+)\*\/|\/\*\]\*\//g;
  var MARKER_PREFIX_RE = /^((?:\/\*\[\d+\*\/|\/\*\]\*\/)*)([\s\S]*)$/;
  var COLLAPSE_LINES = 14;

  var KINDS = {
    surface: { chip: "program!", family: "code" },
    rust: { chip: "Rust", family: "code" },
    macro: { chip: "MacroIR", family: "text" },
    lowered: { chip: "generated", family: "code" },
    abi: { chip: "ABI", family: "text" },
    ir: { chip: "driver", family: "text" },
    dtt: { chip: "[dtt]", family: "terminal" },
    rustc: { chip: "rustc", family: "terminal" },
    eval: { chip: "eval", family: "text" },
    run: { chip: "run", family: "terminal" },
    term: { chip: "shell", family: "terminal" },
    lean: { chip: "Lean 4", family: "code" },
  };

  var PRESETS = {
    lowering: { kinds: ["surface", "lowered", "ir"], titles: ["du_t3::program!", "Emitted Rust", "Driver view"], cols: [1, 1.35, 1] },
    pipeline: { kinds: ["surface", "lowered", "macro"], titles: ["du_t3::program!", "Expanded Rust", "MacroIR / ABI / DttIR"], cols: [0.95, 1.2, 1.2] },
    interop: { kinds: ["surface", "rust", "rust"], titles: ["Inside program!", "Plain Rust", "Call site"], cols: [1, 1, 1] },
    check: { kinds: ["surface", "dtt"], titles: ["Code", "cargo du-t3 check"], cols: [1, 1.1] },
    why: { kinds: ["surface", "dtt"], titles: ["Code", "cargo du-t3 / cargo check"], cols: [1, 1.15] },
    compute: { kinds: ["surface", "eval", "run"], titles: ["Definition", "How it reduces", "Runtime"], cols: [1.15, 1.05, 0.8] },
    record: { kinds: ["surface", "rust", "rust"], titles: ["zstruct declaration", "impl Dom::Interface", "Usage"], cols: [1, 1, 1] },
    pi: { kinds: ["surface", "surface", "rust"], titles: ["decl zfn", "impl zfn", "Call site"], cols: [1, 1, 1.1] },
    holes: { kinds: ["surface", "term", "surface"], titles: ["Source with holes", "cargo du-t3", "Filled source"], cols: [1, 1.25, 1] },
    rosetta: { kinds: ["lean", "surface", "lowered"], titles: ["Lean 4", "du-t3", "Emitted Rust"], cols: [0.85, 1, 1.25] },
    matrix: {
      kinds: ["lean", "surface", "term", "dtt"],
      titles: ["Lean 4", "du-t3", "Lean 4 output", "cargo du-t3 / cargo check"],
      cols: [1, 1.15],
      colLabels: ["Lean 4", "du-t3"],
      rowLabels: ["Source", "Output"],
      isMatrix: true,
    },
  };

  var DEFAULT_KINDS = ["surface", "lowered", "ir"];

  function escapeHtml(s) {
    return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function hasTag(codeEl, tag) {
    for (var i = 0; i < codeEl.classList.length; i++) {
      var cls = codeEl.classList[i];
      if (cls === tag || cls === "language-" + tag) return true;
      var parts = cls.split(",");
      for (var j = 0; j < parts.length; j++) {
        if (parts[j] === tag) return true;
      }
    }
    return false;
  }

  function detectKind(codeEl) {
    var names = Object.keys(KINDS);
    for (var i = 0; i < names.length; i++) {
      if (hasTag(codeEl, "pane-" + names[i])) return names[i];
    }
    return null;
  }

  // ---------------------------------------------------------------------------
  // Text colorizers for non-Rust panes. Each works line by line on raw text,
  // keeps region markers in place, and returns HTML.
  // ---------------------------------------------------------------------------

  function splitMarkers(line) {
    var m = MARKER_PREFIX_RE.exec(line);
    return { prefix: m[1], rest: m[2] };
  }

  function span(cls, text) {
    return '<span class="' + cls + '">' + escapeHtml(text) + "</span>";
  }

  function colorizeDiagLine(line) {
    var parts = splitMarkers(line);
    var pre = escapeHtml(parts.prefix);
    var rest = parts.rest;
    var m;

    if ((m = /^(error(?:\[E\d+\])?)(:)(.*)$/.exec(rest))) {
      return pre + span("tk-err", m[1]) + span("tk-strong", m[2] + m[3]);
    }
    if ((m = /^(warning(?:\[[\w-]+\])?)(:)(.*)$/.exec(rest))) {
      return pre + span("tk-warn", m[1]) + span("tk-strong", m[2] + m[3]);
    }
    if ((m = /^(\s*)(= )?(note|help)(:)(.*)$/.exec(rest))) {
      var cls = m[3] === "help" ? "tk-help" : "tk-note";
      return pre + escapeHtml(m[1]) + span("tk-dim", m[2] || "") + span(cls, m[3] + m[4]) + escapeHtml(m[5]);
    }
    if ((m = /^(\s*)(-->|::: )(.*)$/.exec(rest))) {
      return pre + escapeHtml(m[1]) + span("tk-loc-arrow", m[2]) + span("tk-loc", m[3]);
    }
    if ((m = /^(\s*\d*\s*)(\|)(.*)$/.exec(rest))) {
      var after = m[3];
      var u;
      if ((u = /^(\s*)([\^]+|[-]{2,}|[\^]?_+[\^]?)(.*)$/.exec(after)) && /^[\s^_\-|]*[\^_\-]/.test(after)) {
        var marks = u[2];
        var isPrimary = marks.indexOf("^") !== -1;
        return pre + span("tk-gutter", m[1] + m[2]) + escapeHtml(u[1]) +
          span(isPrimary ? "tk-caret" : "tk-caret2", marks) +
          span(isPrimary ? "tk-caret-label" : "tk-caret2-label", u[3]);
      }
      return pre + span("tk-gutter", m[1] + m[2]) + escapeHtml(after);
    }
    if ((m = /^(\s*\.\.\.)(.*)$/.exec(rest))) {
      return pre + span("tk-gutter", m[1]) + escapeHtml(m[2]);
    }
    if (/^For more information/.test(rest)) {
      return pre + span("tk-dim", rest);
    }
    return pre + escapeHtml(rest);
  }

  function colorizeDiag(text) {
    return text.split("\n").map(colorizeDiagLine).join("\n");
  }

  function colorizeTerm(text) {
    return text.split("\n").map(function (line) {
      var parts = splitMarkers(line);
      var m = /^(\$ )(.*)$/.exec(parts.rest);
      if (m) {
        return escapeHtml(parts.prefix) + span("tk-prompt", m[1]) + span("tk-cmd", m[2]);
      }
      return colorizeDiagLine(line);
    }).join("\n");
  }

  function colorizeRun(text) {
    return text.split("\n").map(function (line) {
      var parts = splitMarkers(line);
      var pre = escapeHtml(parts.prefix);
      var rest = parts.rest;
      var m;
      if ((m = /^(\$ )(.*)$/.exec(rest))) return pre + span("tk-prompt", m[1]) + span("tk-cmd", m[2]);
      if ((m = /^(\u2713)(.*)$/.exec(rest))) return pre + span("tk-ok", m[1]) + escapeHtml(m[2]);
      if ((m = /^(\u2717)(.*)$/.exec(rest))) return pre + span("tk-err", m[1]) + escapeHtml(m[2]);
      if ((m = /^(test .* \.\.\. )(ok)$/.exec(rest))) return pre + escapeHtml(m[1]) + span("tk-ok", m[2]);
      if ((m = /^(test .* \.\.\. )(FAILED)$/.exec(rest))) return pre + escapeHtml(m[1]) + span("tk-err", m[2]);
      if (/^\s*(Compiling|Finished|Running|Checking)\b/.test(rest)) return pre + span("tk-cargo", rest);
      return pre + escapeHtml(rest);
    }).join("\n");
  }

  function colorizeEval(text) {
    var lines = text.split("\n");
    while (lines.length && lines[lines.length - 1].replace(MARKER_RE, "").trim() === "") {
      if (lines[lines.length - 1].trim() === "") lines.pop();
      else break;
    }
    return lines.map(function (line) {
      var parts = splitMarkers(line);
      var pre = escapeHtml(parts.prefix);
      var rest = parts.rest;
      var caption = "";
      var cm = /^(.*?)(\s{2,}--\s)(.*)$/.exec(rest);
      if (cm) {
        rest = cm[1];
        caption = span("tk-ev-pad", cm[2].replace(/--\s$/, "")) + span("tk-ev-caption", cm[3]);
      }
      var arrow = "";
      var am = /^(\s*)(\u27f6\*?|=)(\s+)(.*)$/.exec(rest);
      if (am) {
        arrow = escapeHtml(am[1]) + span(am[2] === "=" ? "tk-ev-eq" : "tk-ev-arrow", am[2]) + escapeHtml(am[3]);
        rest = am[4];
      }
      var body = escapeHtml(rest).replace(/\u27e6([\s\S]*?)\u27e7/g, '<span class="tk-ev-redex">$1</span>');
      return pre + arrow + body + caption;
    }).join("\n");
  }

  var LEAN_KW = /\b(inductive|structure|class|instance|def|theorem|lemma|example|where|match|with|fun|let|in|if|then|else|do|by|have|show|from|namespace|section|end|open|import|deriving|Type|Prop|Sort)\b/g;

  function colorizeLean(text) {
    return text.split("\n").map(function (line) {
      var ci = line.indexOf("--");
      var code = ci === -1 ? line : line.slice(0, ci);
      var comment = ci === -1 ? "" : line.slice(ci);
      var html = escapeHtml(code)
        .replace(LEAN_KW, '<span class="tk-lean-kw">$1</span>')
        .replace(/(#\w+)/g, '<span class="tk-lean-cmd">$1</span>')
        .replace(/(:=|\u2192|\u21a6|=&gt;)/g, '<span class="tk-lean-op">$1</span>')
        .replace(/(\|)/g, '<span class="tk-lean-op">$1</span>');
      return html + (comment ? span("tk-lean-comment", comment) : "");
    }).join("\n");
  }

  function colorizeIr(text) {
    return text.split("\n").map(function (line) {
      return escapeHtml(line)
        .replace(/([\u2502\u251c\u2514\u2500]+)/g, '<span class="tk-tree">$1</span>')
        .replace(/(\[[A-Za-z:<>, _]+\])/g, '<span class="tk-ir-tag">$1</span>')
        .replace(/\b(ExprKind::\w+)/g, '<span class="tk-ir-kind">$1</span>');
    }).join("\n");
  }

  var COLORIZERS = {
    dtt: colorizeDiag,
    rustc: colorizeDiag,
    term: colorizeTerm,
    run: colorizeRun,
    eval: colorizeEval,
    lean: colorizeLean,
    ir: colorizeIr,
  };

  // ---------------------------------------------------------------------------
  // Region markers: flatten -> trim marker-only lines -> rebuild.
  // ---------------------------------------------------------------------------

  // Flatten the (highlight.js-tokenized) code element into a linear event list:
  //   { kind: "text", value, anc: [hljs ancestor elements, outermost first] }
  //   { kind: "open", id } / { kind: "close" }
  //
  // highlight.js occasionally splits a comment marker across adjacent inline
  // spans (e.g. `/*` immediately following `<` in Rust). We first collect raw
  // text chunks with their ancestor chains, then run MARKER_RE across the full
  // concatenated string so markers spanning element boundaries are still found
  // and stripped cleanly.
  function flatten(codeEl) {
    var chunks = [];
    var fullText = "";
    function walk(node, anc) {
      for (var c = node.firstChild; c; c = c.nextSibling) {
        if (c.nodeType === Node.TEXT_NODE) {
          var v = c.nodeValue;
          if (!v) continue;
          chunks.push({ start: fullText.length, end: fullText.length + v.length, value: v, anc: anc });
          fullText += v;
        } else if (c.nodeType === Node.ELEMENT_NODE) {
          walk(c, anc.concat([c]));
        }
      }
    }
    walk(codeEl, []);

    var markers = [];
    var m;
    MARKER_RE.lastIndex = 0;
    while ((m = MARKER_RE.exec(fullText)) !== null) {
      markers.push({
        start: m.index,
        end: MARKER_RE.lastIndex,
        kind: m[1] ? "open" : "close",
        id: m[1] || "",
      });
    }

    var events = [];
    var mi = 0;
    for (var ci = 0; ci < chunks.length; ci++) {
      var ch = chunks[ci];
      var pos = ch.start;
      while (mi < markers.length && markers[mi].end <= ch.start) mi++;
      while (mi < markers.length && markers[mi].start < ch.end) {
        var mk = markers[mi];
        if (mk.start > pos) {
          events.push({
            kind: "text",
            value: ch.value.slice(pos - ch.start, mk.start - ch.start),
            anc: ch.anc,
          });
        }
        if (mk.start >= ch.start && mk.start < ch.end) {
          events.push(mk.kind === "open" ? { kind: "open", id: mk.id } : { kind: "close" });
        }
        pos = Math.min(mk.end, ch.end);
        if (mk.end <= ch.end) {
          mi++;
        } else {
          break;
        }
      }
      if (pos < ch.end) {
        events.push({
          kind: "text",
          value: ch.value.slice(pos - ch.start),
          anc: ch.anc,
        });
      }
    }
    return events;
  }

  function trimStandaloneMarkerLines(events) {
    for (var i = 0; i < events.length; i++) {
      if (events[i].kind === "text") continue;
      var p = i - 1;
      while (p >= 0 && events[p].kind !== "text") p--;
      var n = i + 1;
      while (n < events.length && events[n].kind !== "text") n++;
      var prevOk = p < 0 || /(^|\n)[ \t]*$/.test(events[p].value);
      var nextOk = n < events.length && /^[ \t]*\r?\n/.test(events[n].value);
      if (prevOk && nextOk) {
        if (p >= 0) events[p].value = events[p].value.replace(/[ \t]*$/, "");
        events[n].value = events[n].value.replace(/^[ \t]*\r?\n/, "");
      }
    }
  }

  function rebuild(codeEl, events) {
    var out = document.createDocumentFragment();
    var stack = [];
    var current = null;
    var currentKey = "";
    for (var i = 0; i < events.length; i++) {
      var ev = events[i];
      if (ev.kind === "open") { stack.push(ev.id); current = null; continue; }
      if (ev.kind === "close") { if (stack.length) stack.pop(); current = null; continue; }
      if (!ev.value) continue;
      var node = document.createTextNode(ev.value);
      for (var a = ev.anc.length - 1; a >= 0; a--) {
        var wrap = ev.anc[a].cloneNode(false);
        wrap.appendChild(node);
        node = wrap;
      }
      if (!stack.length) { current = null; out.appendChild(node); continue; }
      var key = stack.join(",");
      if (!current || currentKey !== key) {
        var top = stack[stack.length - 1];
        current = document.createElement("span");
        current.className = "dtt-hl dtt-hl-" + top;
        current.setAttribute("data-hl", top);
        current.setAttribute("data-hl-all", key);
        currentKey = key;
        out.appendChild(current);
      }
      current.appendChild(node);
    }
    while (codeEl.firstChild) codeEl.removeChild(codeEl.firstChild);
    codeEl.appendChild(out);
  }

  function processCode(codeEl, kind) {
    var colorize = COLORIZERS[kind];
    if (colorize) {
      var raw = codeEl.textContent.replace(/\n$/, "");
      codeEl.innerHTML = colorize(raw);
      codeEl.classList.add("dtt-colorized");
    }
    var events = flatten(codeEl);
    trimStandaloneMarkerLines(events);
    rebuild(codeEl, events);
  }

  // ---------------------------------------------------------------------------
  // Header chips: factual counts only.
  // ---------------------------------------------------------------------------

  function countErrors(text) {
    var n = 0;
    text.split("\n").forEach(function (line) {
      if (/^error(\[E\d+\])?: /.test(line) && !/^error: (aborting|could not compile)/.test(line)) n++;
    });
    return n;
  }

  function statusChip(kind, text) {
    var lines = text.replace(/\n$/, "").split("\n").length;
    if (kind === "dtt" || kind === "rustc") {
      var errs = countErrors(text);
      if (!errs) return { cls: "is-ok", text: "\u2713 clean" };
      var label = errs + (errs === 1 ? " error" : " errors");
      if (kind === "rustc") label += " \u00b7 " + lines + " lines";
      return { cls: "is-err", text: label };
    }
    if (kind === "run") {
      var bad = (text.match(/^\u2717|FAILED|panicked/gm) || []).length;
      return bad ? { cls: "is-err", text: "\u2717 failed" } : { cls: "is-ok", text: "\u2713 runs" };
    }
    if (kind === "eval") {
      var steps = (text.match(/\u27f6/g) || []).length;
      return { cls: "is-info", text: steps + (steps === 1 ? " step" : " steps") };
    }
    return null;
  }

  // ---------------------------------------------------------------------------
  // Pane assembly
  // ---------------------------------------------------------------------------

  function makeEl(tag, cls, text) {
    var el = document.createElement(tag);
    if (cls) el.className = cls;
    if (text != null) el.textContent = text;
    return el;
  }

  function buildPane(views, index, kind, titleSpec, opts) {
    opts = opts || {};
    var meta = KINDS[kind] || KINDS.surface;
    var pane = makeEl("div", "dtt-pane dtt-pane-" + kind + " dtt-family-" + meta.family);
    var header = makeEl("div", "dtt-pane-header");
    var left = makeEl("div", "dtt-pane-title");
    if (!opts.hideNum) left.appendChild(makeEl("span", "dtt-pane-num", String(index + 1)));

    var right = makeEl("div", "dtt-pane-meta");
    var statusEl = null;
    if (views[0].chip) {
      statusEl = makeEl("span", "dtt-status " + views[0].chip.cls, views[0].chip.text);
      right.appendChild(statusEl);
    }
    var kindChipEl = makeEl("span", "dtt-kind-chip", meta.chip);
    right.appendChild(kindChipEl);

    function syncViewMeta(view) {
      var vKind = view.kind || kind;
      var vMeta = KINDS[vKind] || meta;
      pane.className = "dtt-pane dtt-pane-" + vKind + " dtt-family-" + vMeta.family;
      kindChipEl.textContent = vMeta.chip;
      if (view.chip) {
        if (!statusEl) {
          statusEl = makeEl("span", "dtt-status " + view.chip.cls, view.chip.text);
          right.insertBefore(statusEl, kindChipEl);
        } else {
          statusEl.className = "dtt-status " + view.chip.cls;
          statusEl.textContent = view.chip.text;
          statusEl.hidden = false;
        }
      } else if (statusEl) {
        statusEl.hidden = true;
      }
    }

    var labels = titleSpec.split(" / ");
    if (views.length > 1) {
      var seg = makeEl("div", "dtt-seg");
      views.forEach(function (view, vi) {
        var b = makeEl("button", "dtt-seg-btn" + (vi === 0 ? " is-on" : ""), labels[vi] || labels[0] + " " + (vi + 1));
        b.type = "button";
        b.addEventListener("click", function () {
          seg.querySelectorAll(".dtt-seg-btn").forEach(function (x, xi) { x.classList.toggle("is-on", xi === vi); });
          views.forEach(function (v, i2) { v.wrap.hidden = i2 !== vi; });
          syncViewMeta(view);
          if (opts.onSelect) opts.onSelect(vi, view);
        });
        seg.appendChild(b);
      });
      left.appendChild(seg);
    } else {
      left.appendChild(makeEl("span", "dtt-pane-label", labels[0]));
    }

    header.appendChild(left);
    header.appendChild(right);
    pane.appendChild(header);

    views.forEach(function (view, vi) {
      view.wrap.hidden = vi !== 0;
      pane.appendChild(view.wrap);
    });
    pane._dttSyncMeta = syncViewMeta;
    return pane;
  }

  function maybeCollapse(wrap, pre, kind, flags, text) {
    if (kind !== "rustc" || flags.full) return;
    var lines = text.replace(/\n$/, "").split("\n").length;
    if (lines <= COLLAPSE_LINES) return;
    wrap.classList.add("dtt-collapsible", "is-collapsed");
    wrap.style.setProperty("--dtt-collapse-lines", String(COLLAPSE_LINES));
    var btn = makeEl("button", "dtt-expand", "Show all " + lines + " lines");
    btn.type = "button";
    btn.addEventListener("click", function (ev) {
      ev.stopPropagation();
      var collapsed = wrap.classList.toggle("is-collapsed");
      btn.textContent = collapsed ? "Show all " + lines + " lines" : "Collapse";
    });
    wrap.appendChild(btn);
  }

  function parsePairs(attr) {
    var out = [];
    (attr || "").split("|").forEach(function (part) {
      var idx = part.indexOf(":");
      if (idx === -1) return;
      out.push({ id: part.slice(0, idx).trim(), label: part.slice(idx + 1).trim() });
    });
    return out;
  }

  function applyHighlight(flow, hoverId, lockedId) {
    var id = hoverId || lockedId || "";
    flow.classList.toggle("is-hl-active", !!id);
    flow.querySelectorAll(".dtt-hl").forEach(function (s) {
      var chain = (s.getAttribute("data-hl-all") || "").split(",");
      s.classList.toggle("is-hl-match", !!id && chain.indexOf(id) !== -1);
    });
    flow.querySelectorAll(".dtt-legend-pill").forEach(function (p) {
      var pid = p.getAttribute("data-hl");
      p.classList.toggle("is-active", !!id && pid === id);
      p.classList.toggle("is-locked", !!lockedId && pid === lockedId);
    });
  }

  function revealInPanes(flow, id) {
    flow.querySelectorAll(".dtt-view").forEach(function (wrap) {
      if (wrap.hidden) return;
      var target = null;
      var spans = wrap.querySelectorAll(".dtt-hl");
      for (var i = 0; i < spans.length; i++) {
        if ((spans[i].getAttribute("data-hl-all") || "").split(",").indexOf(id) !== -1) { target = spans[i]; break; }
      }
      if (!target) return;
      if (wrap.classList.contains("is-collapsed")) {
        var pre = wrap.querySelector("pre");
        var limit = pre.getBoundingClientRect().top + pre.clientHeight;
        if (target.getBoundingClientRect().top > limit - 8) {
          var btn = wrap.querySelector(".dtt-expand");
          if (btn) btn.click();
        }
      }
      var scroller = wrap.querySelector("pre");
      if (scroller && scroller.scrollWidth > scroller.clientWidth) {
        var tRect = target.getBoundingClientRect();
        var sRect = scroller.getBoundingClientRect();
        if (tRect.left < sRect.left || tRect.right > sRect.right) {
          scroller.scrollLeft += tRect.left - sRect.left - 24;
        }
      }
    });
  }

  function upgradeFlow(flow) {
    if (flow.classList.contains("dtt-flow-ready")) return;
    var pres = Array.prototype.slice.call(flow.querySelectorAll("pre"));
    if (!pres.length) return;
    flow.classList.add("dtt-flow-ready");

    var preset = PRESETS[flow.getAttribute("data-preset")] || null;
    if (preset) flow.classList.add("dtt-preset-" + flow.getAttribute("data-preset"));
    var titles = (flow.getAttribute("data-titles") || "").split("|").map(function (s) { return s.trim(); });

    var groups = [];
    pres.forEach(function (pre) {
      var code = pre.querySelector("code");
      var flags = {
        alt: code ? hasTag(code, "alt") : false,
        full: code ? hasTag(code, "full") : false,
      };
      if (flags.alt && groups.length) groups[groups.length - 1].push({ pre: pre, code: code, flags: flags });
      else groups.push([{ pre: pre, code: code, flags: flags }]);
    });

    var isMatrix = !!(preset && preset.isMatrix) || flow.getAttribute("data-layout") === "matrix";
    var grid = makeEl("div", isMatrix ? "dtt-flow-matrix" : "dtt-flow-grid");
    flow.setAttribute("data-pane-count", String(groups.length));

    if (isMatrix) {
      var colLabels = (flow.getAttribute("data-col-labels") || "").split("|").map(function (s) { return s.trim(); }).filter(Boolean);
      if (!colLabels.length) colLabels = (preset && preset.colLabels) || ["Lean 4", "du-t3"];
      var rowLabels = (flow.getAttribute("data-row-labels") || "").split("|").map(function (s) { return s.trim(); }).filter(Boolean);
      if (!rowLabels.length) rowLabels = (preset && preset.rowLabels) || ["Source", "Output"];
      var nCols = colLabels.length;
      var mCols = (flow.getAttribute("data-cols") || "").split("|").map(parseFloat).filter(function (x) { return x > 0; });
      if (mCols.length !== nCols) mCols = (preset && preset.cols.length === nCols) ? preset.cols : colLabels.map(function () { return 1; });
      grid.style.gridTemplateColumns = "auto " + mCols.map(function (c) { return "minmax(0, " + c + "fr)"; }).join(" ");

      grid.appendChild(makeEl("div", "dtt-matrix-corner"));
      colLabels.forEach(function (cl) {
        grid.appendChild(makeEl("div", "dtt-matrix-colhead", cl));
      });

      groups.forEach(function (group, gi) {
        var rowIdx = Math.floor(gi / nCols);
        var colIdx = gi % nCols;
        if (colIdx === 0) {
          grid.appendChild(makeEl("div", "dtt-matrix-rowhead", rowLabels[rowIdx] || ("Row " + (rowIdx + 1))));
        }
        var fallbackKind = (preset && preset.kinds[gi]) || DEFAULT_KINDS[gi] || "surface";
        var kind = (group[0].code && detectKind(group[0].code)) || fallbackKind;
        var title = titles[gi] || (preset && preset.titles[gi]) || colLabels[colIdx] || kind;
        var views = group.map(function (item) {
          var viewKind = (item.code && detectKind(item.code)) || kind;
          var text = item.code ? item.code.textContent.replace(MARKER_RE, "") : "";
          var chip = statusChip(viewKind, text);
          if (item.code) processCode(item.code, viewKind);
          var wrap = makeEl("div", "dtt-view dtt-view-" + viewKind);
          wrap.appendChild(item.pre);
          maybeCollapse(wrap, item.pre, viewKind, item.flags, text);
          return { wrap: wrap, chip: chip, kind: viewKind };
        });
        grid.appendChild(buildPane(views, gi, kind, title, { hideNum: true }));
      });
    } else {
      var colSpec = (flow.getAttribute("data-cols") || "").split("|").map(parseFloat).filter(function (x) { return x > 0; });
      var cols = colSpec.length === groups.length ? colSpec : preset && preset.cols.length === groups.length ? preset.cols : null;
      if (cols) {
        grid.style.gridTemplateColumns = cols.map(function (c) { return "minmax(0, " + c + "fr)"; }).join(" ");
      }

      var paneViews = [];
      var paneEls = [];
      var firstLabels = (titles[0] || (preset && preset.titles[0]) || "").split(" / ").map(function (s) { return s.trim(); });
      var syncBrokenFixed = groups.length === 2 && groups[0].length === 2 && firstLabels[0] === "Broken" && firstLabels[1] === "Fixed";
      var activeSourceIdx = 0;
      var activeOutIdx = 0;
      var okViews = [];

      function applyBrokenFixed() {
        var outPane = paneEls[1];
        var outViews = paneViews[1];
        if (!outPane || !outViews) return;
        if (activeSourceIdx === 1) {
          outViews.forEach(function (v) { v.wrap.hidden = true; });
          okViews.forEach(function (v, vi) { v.wrap.hidden = vi !== activeOutIdx; });
          outPane._dttSyncMeta(okViews[activeOutIdx]);
        } else {
          okViews.forEach(function (v) { v.wrap.hidden = true; });
          outViews.forEach(function (v, vi) { v.wrap.hidden = vi !== activeOutIdx; });
          outPane._dttSyncMeta(outViews[activeOutIdx]);
        }
      }

      groups.forEach(function (group, gi) {
        var fallbackKind = (preset && preset.kinds[gi]) || DEFAULT_KINDS[gi] || "surface";
        var kind = (group[0].code && detectKind(group[0].code)) || fallbackKind;
        var title = titles[gi] || (preset && preset.titles[gi]) || kind;
        var views = group.map(function (item) {
          var viewKind = (item.code && detectKind(item.code)) || kind;
          var text = item.code ? item.code.textContent.replace(MARKER_RE, "") : "";
          var chip = statusChip(viewKind, text);
          if (item.code) processCode(item.code, viewKind);
          var wrap = makeEl("div", "dtt-view dtt-view-" + viewKind);
          wrap.appendChild(item.pre);
          maybeCollapse(wrap, item.pre, viewKind, item.flags, text);
          return { wrap: wrap, chip: chip, kind: viewKind };
        });
        var opts = syncBrokenFixed ? {
          onSelect: function (vi) {
            if (gi === 0) activeSourceIdx = vi;
            else activeOutIdx = vi;
            applyBrokenFixed();
          }
        } : undefined;
        var paneEl = buildPane(views, gi, kind, title, opts);
        if (syncBrokenFixed && gi === 1) {
          views.forEach(function (v) {
            var cmd = v.kind === "rustc" ? "cargo check" : "cargo du-t3 check";
            var pre = makeEl("pre");
            var code = makeEl("code", "language-text");
            code.innerHTML = colorizeRun("$ " + cmd + "\n\u2713 compiles cleanly (0 errors)");
            code.classList.add("dtt-colorized");
            pre.appendChild(code);
            var wrap = makeEl("div", "dtt-view dtt-view-run");
            wrap.hidden = true;
            wrap.appendChild(pre);
            paneEl.appendChild(wrap);
            okViews.push({ wrap: wrap, chip: { cls: "is-ok", text: "\u2713 clean" }, kind: v.kind });
          });
        }
        paneViews.push(views);
        paneEls.push(paneEl);
        grid.appendChild(paneEl);
      });
    }

    var toolbar = makeEl("div", "dtt-flow-toolbar");
    var legend = makeEl("div", "dtt-flow-legend");
    parsePairs(flow.getAttribute("data-legend")).forEach(function (item) {
      var pill = makeEl("button", "dtt-legend-pill dtt-hl-" + item.id);
      pill.type = "button";
      pill.setAttribute("data-hl", item.id);
      pill.appendChild(makeEl("span", "dtt-legend-dot"));
      pill.appendChild(makeEl("span", null, item.label));
      legend.appendChild(pill);
    });
    var controls = makeEl("div", "dtt-flow-controls");
    if (legend.childNodes.length) controls.appendChild(makeEl("span", "dtt-flow-hint", "hover to trace \u00b7 click to pin"));
    var toggle = makeEl("button", "dtt-flow-toggle", "Stack");
    toggle.type = "button";
    toggle.title = "Stack panes vertically";
    toggle.addEventListener("click", function () {
      var stacked = flow.classList.toggle("is-stacked");
      toggle.textContent = stacked ? "Side by side" : "Stack";
    });
    controls.appendChild(toggle);
    toolbar.appendChild(legend);
    toolbar.appendChild(controls);

    while (flow.firstChild) flow.removeChild(flow.firstChild);
    flow.appendChild(toolbar);
    flow.appendChild(grid);

    var locked = "";
    var steps = parsePairs(flow.getAttribute("data-steps"));
    var stepIndex = -1;
    var stepBar = null;

    function renderStep() {
      if (!stepBar) return;
      var cap = stepBar.querySelector(".dtt-step-caption");
      var count = stepBar.querySelector(".dtt-step-count");
      if (stepIndex < 0) {
        count.textContent = steps.length + " steps";
        cap.textContent = "Walk through this example one region at a time.";
        stepBar.classList.remove("is-running");
        stepBar.removeAttribute("data-hl");
        return;
      }
      var s = steps[stepIndex];
      count.textContent = (stepIndex + 1) + " / " + steps.length;
      cap.textContent = s.label;
      stepBar.classList.add("is-running");
      stepBar.className = stepBar.className.replace(/\bdtt-hl-\d+\b/g, "").trim() + " dtt-hl-" + s.id;
      locked = s.id;
      applyHighlight(flow, "", locked);
      revealInPanes(flow, s.id);
    }

    if (steps.length) {
      stepBar = makeEl("div", "dtt-stepbar");
      var prev = makeEl("button", "dtt-step-btn", "\u2190");
      prev.type = "button";
      prev.title = "Previous step";
      var next = makeEl("button", "dtt-step-btn", "\u2192");
      next.type = "button";
      next.title = "Next step";
      var reset = makeEl("button", "dtt-step-reset", "Reset");
      reset.type = "button";
      stepBar.appendChild(prev);
      stepBar.appendChild(makeEl("span", "dtt-step-count"));
      stepBar.appendChild(makeEl("span", "dtt-step-caption"));
      stepBar.appendChild(next);
      stepBar.appendChild(reset);
      flow.appendChild(stepBar);
      prev.addEventListener("click", function () { stepIndex = Math.max(0, stepIndex - 1); renderStep(); });
      next.addEventListener("click", function () { stepIndex = Math.min(steps.length - 1, stepIndex + 1); renderStep(); });
      reset.addEventListener("click", function () { stepIndex = -1; locked = ""; applyHighlight(flow, "", ""); renderStep(); });
      flow.tabIndex = 0;
      flow.addEventListener("keydown", function (ev) {
        if (ev.key === "ArrowRight") { next.click(); ev.preventDefault(); }
        if (ev.key === "ArrowLeft") { prev.click(); ev.preventDefault(); }
      });
      renderStep();
    }

    function hlTarget(el) {
      var t = el && el.closest ? el.closest(".dtt-hl, .dtt-legend-pill") : null;
      return t && flow.contains(t) ? t : null;
    }
    flow.addEventListener("mouseover", function (ev) {
      var t = hlTarget(ev.target);
      if (t) applyHighlight(flow, t.getAttribute("data-hl"), locked);
    });
    flow.addEventListener("mouseout", function (ev) {
      if (!hlTarget(ev.relatedTarget)) applyHighlight(flow, "", locked);
    });
    flow.addEventListener("click", function (ev) {
      var t = hlTarget(ev.target);
      if (!t) return;
      var id = t.getAttribute("data-hl");
      locked = locked === id ? "" : id;
      if (stepBar) {
        var found = -1;
        for (var i = 0; i < steps.length; i++) if (steps[i].id === locked) found = i;
        stepIndex = found;
        renderStep();
      }
      applyHighlight(flow, "", locked);
    });
    document.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape" && locked) {
        locked = "";
        if (stepBar) { stepIndex = -1; renderStep(); }
        applyHighlight(flow, "", "");
      }
    });
  }

  function init() {
    document.querySelectorAll(".dtt-flow").forEach(upgradeFlow);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();

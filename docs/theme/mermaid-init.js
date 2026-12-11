(function () {
  var DARK_THEMES = ["coal", "navy", "ayu"];

  function isDarkTheme() {
    var html = document.documentElement;
    for (var i = 0; i < DARK_THEMES.length; i++) {
      if (html.classList.contains(DARK_THEMES[i])) {
        return true;
      }
    }
    return false;
  }

  function convertCodeBlocks() {
    var blocks = document.querySelectorAll("pre > code.language-mermaid");
    var nodes = [];
    for (var i = 0; i < blocks.length; i++) {
      var code = blocks[i];
      var pre = code.parentElement;
      if (!pre) continue;
      var src = code.textContent || "";
      var container = document.createElement("div");
      container.className = "mermaid";
      container.setAttribute("data-mermaid-src", src);
      container.textContent = src;
      pre.replaceWith(container);
      nodes.push(container);
    }
    return nodes;
  }

  function renderAll() {
    if (!window.mermaid) return;
    var nodes = document.querySelectorAll("div.mermaid[data-mermaid-src]");
    if (!nodes.length) return;
    for (var i = 0; i < nodes.length; i++) {
      nodes[i].removeAttribute("data-processed");
      nodes[i].textContent = nodes[i].getAttribute("data-mermaid-src");
    }
    window.mermaid.initialize({
      startOnLoad: false,
      theme: isDarkTheme() ? "dark" : "neutral",
      securityLevel: "loose",
    });
    window.mermaid.run({ nodes: nodes });
  }

  function boot() {
    var nodes = convertCodeBlocks();
    if (!nodes.length) return;

    var script = document.createElement("script");
    script.src = "https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.min.js";
    script.onload = function () {
      renderAll();
      var lastDark = isDarkTheme();
      var observer = new MutationObserver(function () {
        var nowDark = isDarkTheme();
        if (nowDark !== lastDark) {
          lastDark = nowDark;
          renderAll();
        }
      });
      observer.observe(document.documentElement, {
        attributes: true,
        attributeFilter: ["class"],
      });
    };
    document.head.appendChild(script);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();

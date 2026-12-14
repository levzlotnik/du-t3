/* Attaches corner status badges to fenced code blocks tagged with:
 *   ```rust,compiles
 *   ```rust,does_not_compile
 *   ```rust,driver_error
 *   ```rust,typed_hole
 *
 * Placeholder icons live at docs/assets/badges/<tag>.svg — replace those four
 * files in place (or change ICON_EXT below) to swap in custom artwork.
 */
(function () {
  var ICON_EXT = "svg";

  var BADGES = {
    compiles: {
      label: "compiles",
      title: "This snippet compiles cleanly under stable rustc and cargo-du-t3.",
    },
    does_not_compile: {
      label: "does not compile",
      title: "This snippet is rejected at compile time by rustc.",
    },
    driver_error: {
      label: "cargo-du-t3 error",
      title: "This snippet is rejected proactively by cargo-du-t3.",
    },
    typed_hole: {
      label: "typed hole",
      title: "This snippet contains a named ?hole for interactive refinement.",
    },
  };

  function resolveRoot() {
    if (typeof path_to_root === "string") {
      return path_to_root;
    }
    return "";
  }

  function detectTag(codeEl) {
    var keys = Object.keys(BADGES);
    for (var i = 0; i < keys.length; i++) {
      var tag = keys[i];
      if (codeEl.classList.contains(tag)) {
        return tag;
      }
      for (var j = 0; j < codeEl.classList.length; j++) {
        var cls = codeEl.classList[j];
        if (cls.indexOf("," + tag) !== -1 || cls === "language-" + tag) {
          return tag;
        }
      }
    }
    return null;
  }

  function attachBadges() {
    var root = resolveRoot();
    var blocks = document.querySelectorAll("pre > code");
    for (var i = 0; i < blocks.length; i++) {
      var code = blocks[i];
      var pre = code.parentElement;
      if (!pre || pre.classList.contains("dtt-badged")) continue;

      var tag = detectTag(code);
      if (!tag) continue;

      var meta = BADGES[tag];
      pre.classList.add("dtt-badged", "dtt-pre-" + tag);

      var badge = document.createElement("span");
      badge.className = "dtt-code-badge dtt-badge-" + tag;
      badge.title = meta.title;
      badge.setAttribute("aria-label", meta.title);

      var img = document.createElement("img");
      img.src = root + "assets/badges/" + tag + "." + ICON_EXT;
      img.alt = meta.label;

      var text = document.createElement("span");
      text.className = "dtt-code-badge-label";
      text.textContent = meta.label;

      badge.appendChild(img);
      badge.appendChild(text);
      pre.appendChild(badge);
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", attachBadges);
  } else {
    attachBadges();
  }
})();

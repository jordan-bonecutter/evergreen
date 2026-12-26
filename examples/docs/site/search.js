(function () {
  var KINDS = ["fn", "method", "prop", "lemma", "const", "type", "trait", "impl", "fact"];
  var root = document.currentScript.getAttribute("data-root") || "";
  function page(m) { return root + MODULES[m].split("::").join(".") + ".html"; }
  function score(name, q) {
    var low = name.toLowerCase(), cut = low.lastIndexOf("::"), last = cut < 0 ? low : low.slice(cut + 2);
    if (low === q || last === q) return 0;
    if (low.indexOf(q) === 0) return 1;
    if (last.indexOf(q) === 0) return 2;
    return -1;
  }
  function find(q) {
    var found = [];
    for (var i = 0; i < NAMES.length; i++) {
      var s = score(NAMES[i][0], q);
      if (s >= 0) found.push([s, NAMES[i][0].length, i]);
    }
    found.sort(function (a, b) { return a[0] - b[0] || a[1] - b[1] || a[2] - b[2]; });
    return found.slice(0, 30);
  }
  function openTarget() {
    var id = decodeURIComponent(location.hash.slice(1)), el = id && document.getElementById(id);
    for (; el; el = el.parentElement) if (el.tagName === "DETAILS") el.open = true;
  }
  window.addEventListener("hashchange", openTarget);
  document.addEventListener("DOMContentLoaded", function () {
    openTarget();
    var input = document.getElementById("q"), list = document.getElementById("hits"), on = 0;
    function mark(n) {
      var items = list.children;
      if (!items.length) return;
      on = (n + items.length) % items.length;
      for (var i = 0; i < items.length; i++) items[i].className = i === on ? "on" : "";
      items[on].scrollIntoView({ block: "nearest" });
    }
    function show() {
      var q = input.value.trim().toLowerCase();
      list.innerHTML = "";
      if (!q) { list.hidden = true; return; }
      find(q).forEach(function (hit) {
        var e = NAMES[hit[2]], li = document.createElement("li"), a = document.createElement("a");
        a.href = page(e[2]) + "#" + (e[3] || e[0]);
        a.innerHTML = "<b></b><i></i><small></small>";
        a.children[0].textContent = e[0];
        a.children[1].textContent = KINDS[e[1]];
        a.children[2].textContent = MODULES[e[2]];
        li.appendChild(a);
        list.appendChild(li);
      });
      if (!list.children.length) list.innerHTML = "<li><a><small>no name starts with that</small></a></li>";
      list.hidden = false;
      mark(0);
    }
    input.addEventListener("input", show);
    input.addEventListener("keydown", function (event) {
      if (event.key === "ArrowDown") { mark(on + 1); event.preventDefault(); }
      else if (event.key === "ArrowUp") { mark(on - 1); event.preventDefault(); }
      else if (event.key === "Enter") { var a = list.children[on] && list.children[on].querySelector("a[href]"); if (a) location.href = a.href; }
      else if (event.key === "Escape") { list.hidden = true; input.blur(); }
    });
    input.addEventListener("focus", function () { if (input.value.trim()) show(); });
    document.addEventListener("click", function (event) { if (!event.target.closest(".search")) list.hidden = true; });
    document.addEventListener("keydown", function (event) {
      if (event.key === "/" && document.activeElement !== input) { input.focus(); event.preventDefault(); }
    });
  });
})();

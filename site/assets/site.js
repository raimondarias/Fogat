/* Fogat site: menus, the screens of the app, the video, downloads and the documentation index. */
(function () {
  "use strict";

  document.documentElement.classList.add("js");
  var all = function (selector) {
    return Array.prototype.slice.call(document.querySelectorAll(selector));
  };

  /* The menu of a phone and the languages: a click opens them; outside or Escape closes them. */
  var menus = [
    [document.querySelector(".nav-toggle"), document.getElementById("site-nav")],
    [document.querySelector(".lang-btn"), document.getElementById("lang-menu")]
  ].filter(function (menu) {
    return menu[0] && menu[1];
  });
  var setMenu = function (menu, open) {
    menu[0].setAttribute("aria-expanded", String(open));
    menu[1].classList.toggle("is-open", open);
  };
  menus.forEach(function (menu) {
    menu[0].addEventListener("click", function () {
      setMenu(menu, menu[0].getAttribute("aria-expanded") !== "true");
    });
    menu[1].addEventListener("click", function (event) {
      if (event.target.closest("a")) setMenu(menu, false);
    });
  });
  document.addEventListener("click", function (event) {
    menus.forEach(function (menu) {
      if (!menu[0].contains(event.target) && !menu[1].contains(event.target)) setMenu(menu, false);
    });
  });
  document.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;
    menus.forEach(function (menu) {
      if (menu[0].getAttribute("aria-expanded") !== "true") return;
      var inside = menu[1].contains(document.activeElement);
      setMenu(menu, false);
      if (inside) menu[0].focus();
    });
  });

  /* Screens of the app: arrows move between them, as in any set of tabs */
  var tabs = all("[role=tab]");
  var choose = function (tab, focus) {
    tabs.forEach(function (one) {
      var on = one === tab;
      one.setAttribute("aria-selected", String(on));
      one.tabIndex = on ? 0 : -1;
      document.getElementById(one.getAttribute("aria-controls")).hidden = !on;
    });
    if (focus) tab.focus();
    var row = tab.parentNode;
    row.scrollLeft = tab.offsetLeft - (row.clientWidth - tab.offsetWidth) / 2;
  };
  tabs.forEach(function (tab, i) {
    tab.addEventListener("click", function () {
      choose(tab);
    });
    tab.addEventListener("keydown", function (event) {
      var to = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[event.key];
      if (to === undefined) return;
      event.preventDefault();
      choose(tabs[(to + tabs.length) % tabs.length], true);
    });
  });

  /* The video opens over the page; without this, its link opens the file */
  var dialog = document.querySelector("dialog.video");
  if (dialog && dialog.showModal) {
    var video = dialog.querySelector("video");
    all("[data-video]").forEach(function (link) {
      link.addEventListener("click", function (event) {
        event.preventDefault();
        dialog.showModal();
        video.play().catch(function () {});
      });
    });
    dialog.addEventListener("click", function (event) {
      if (event.target === dialog || event.target.closest(".video-close")) dialog.close();
    });
    dialog.addEventListener("close", function () {
      video.pause();
    });
  }

  /* Downloads: the one for this computer goes first */
  var list = document.querySelector(".downloads");
  if (list) {
    var ua = navigator.userAgent || "";
    var platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "";
    var os = null;
    if (/iPhone|iPad|iPod/.test(ua) || (platform === "MacIntel" && navigator.maxTouchPoints > 1)) os = "ios";
    else if (/Android/.test(ua)) os = "android";
    else if (/Windows/.test(ua)) os = "windows";
    else if (/Macintosh/.test(ua)) os = "macos";
    else if (/CrOS|Linux/.test(ua)) os = "deb";
    var mine = os && list.querySelector('[data-os="' + os + '"]');
    if (mine) {
      list.insertBefore(mine, list.firstChild);
      mine.classList.add("mine");
      /* There are three packages for Linux and no way to know which one. */
      if (os !== "deb") mine.querySelector(".yours").hidden = false;
      mine.querySelector(".btn").classList.add("btn-primary");
    }
  }

  /* Mobile table of contents: close after choosing a section */
  var mobileToc = document.querySelector("details.toc-mobile");
  if (mobileToc) {
    mobileToc.addEventListener("click", function (event) {
      if (event.target && event.target.closest && event.target.closest("a")) {
        mobileToc.open = false;
      }
    });
  }

  /* Highlight the section currently in view in the documentation TOC */
  var tocLinks = Array.prototype.slice.call(document.querySelectorAll(".toc a[href^='#']"));
  if (tocLinks.length && "IntersectionObserver" in window) {
    var linksById = {};
    var ids = [];
    tocLinks.forEach(function (link) {
      var id = decodeURIComponent(link.getAttribute("href").slice(1));
      if (!linksById[id]) {
        linksById[id] = [];
        ids.push(id);
      }
      linksById[id].push(link);
    });
    var sections = ids
      .map(function (id) {
        return document.getElementById(id);
      })
      .filter(Boolean);
    if (sections.length) {
      var visible = {};
      var update = function () {
        var current = null;
        for (var i = 0; i < ids.length; i++) {
          if (visible[ids[i]]) {
            current = ids[i];
            break;
          }
        }
        if (!current) return;
        tocLinks.forEach(function (link) {
          var id = decodeURIComponent(link.getAttribute("href").slice(1));
          if (id === current) link.setAttribute("aria-current", "location");
          else link.removeAttribute("aria-current");
        });
      };
      var observer = new IntersectionObserver(
        function (entries) {
          entries.forEach(function (entry) {
            if (entry.isIntersecting) visible[entry.target.id] = true;
            else delete visible[entry.target.id];
          });
          update();
        },
        { rootMargin: "-96px 0px -62% 0px", threshold: 0 }
      );
      sections.forEach(function (section) {
        observer.observe(section);
      });
    }
  }
})();

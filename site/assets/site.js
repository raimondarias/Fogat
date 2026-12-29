/* Fogat site: mobile navigation and documentation table-of-contents highlighting. */
(function () {
  "use strict";

  var root = document.documentElement;
  root.classList.add("js");

  /* Respect reduced-motion: show a still frame instead of the animated preview */
  if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    var animated = document.querySelectorAll("img[data-animated][data-still]");
    Array.prototype.forEach.call(animated, function (img) {
      img.src = img.getAttribute("data-still");
      img.removeAttribute("data-animated");
    });
  }

  /* Header dropdowns: click toggles, Escape and outside clicks close */
  var dropdownButtons = document.querySelectorAll(".nav-dropdown-btn");
  var closeDropdowns = function (except) {
    Array.prototype.forEach.call(dropdownButtons, function (button) {
      if (button !== except) {
        button.setAttribute("aria-expanded", "false");
        button.parentNode.classList.remove("is-open");
      }
    });
  };
  Array.prototype.forEach.call(dropdownButtons, function (button) {
    button.addEventListener("click", function () {
      if (window.matchMedia && window.matchMedia("(max-width: 1040px)").matches) return;
      var item = button.parentNode;
      var open = button.getAttribute("aria-expanded") === "true";
      closeDropdowns(button);
      button.setAttribute("aria-expanded", open ? "false" : "true");
      item.classList.toggle("is-open", !open);
    });
  });
  document.addEventListener("click", function (event) {
    if (!event.target.closest || !event.target.closest(".has-dropdown")) {
      closeDropdowns(null);
    }
  });
  document.addEventListener("keydown", function (event) {
    if (event.key !== "Escape" || !dropdownButtons.length) return;
    var inside = event.target.closest ? event.target.closest(".has-dropdown") : null;
    closeDropdowns(null);
    if (inside) {
      var btn = inside.querySelector(".nav-dropdown-btn");
      if (btn) btn.focus();
    }
  });

  /* Mobile navigation */
  var toggle = document.querySelector(".nav-toggle");
  var nav = document.getElementById("site-nav");
  if (toggle && nav) {
    var setOpen = function (open) {
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
      nav.classList.toggle("is-open", open);
    };
    toggle.addEventListener("click", function () {
      setOpen(toggle.getAttribute("aria-expanded") !== "true");
    });
    nav.addEventListener("click", function (event) {
      if (event.target && event.target.closest && event.target.closest("a")) {
        setOpen(false);
      }
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && toggle.getAttribute("aria-expanded") === "true") {
        setOpen(false);
        toggle.focus();
      }
    });
    if (window.matchMedia) {
      var narrow = window.matchMedia("(max-width: 1040px)");
      var onChange = function (event) {
        if (!event.matches) setOpen(false);
      };
      if (narrow.addEventListener) narrow.addEventListener("change", onChange);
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

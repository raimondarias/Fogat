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

  /* Download section: detect the OS and offer a direct download */
  var osCard = document.getElementById("os-detect");
  if (osCard) {
    var REL = "https://github.com/raimondarias/Fogat/releases/download/v0.5.1-beta/";
    var FILES = {
      windows: "Fogat_0.5.1_windows_x64-setup.exe",
      macos: "Fogat_0.5.1_macos_universal.dmg",
      deb: "Fogat_0.5.1_linux_amd64.deb",
      rpm: "Fogat_0.5.1_linux_x86_64.rpm",
      appimage: "Fogat_0.5.1_linux_x86_64.AppImage",
      android: "Fogat_0.5.1_android.apk"
    };
    var STR = {
      en: {
        windows: ["Windows detected", FILES.windows + " · Windows 10 and 11. SmartScreen may warn on first launch: choose More info, then Run anyway.", "Download for Windows"],
        macos: ["macOS detected", FILES.macos + " · Apple silicon and Intel. First launch: System Settings → Privacy & Security → Open Anyway.", "Download for macOS"],
        linux: ["Linux detected", "Choose your package format. Not sure? The .deb works on Debian and Ubuntu."],
        chromeos: ["ChromeOS detected", "Fogat runs in the Linux environment (Crostini). The AppImage needs no installation."],
        android: ["Android detected", FILES.android + " · Android 7 or newer. Allow your browser to install apps.", "Download for Android"],
        ios: ["iPhone or iPad detected", "There is no signed app yet. Open app.xero.lol in Safari and Add to Home Screen — notifications work there too.", "Open app.xero.lol"]
      },
      es: {
        windows: ["Windows detectado", FILES.windows + " · Windows 10 y 11. SmartScreen puede avisar la primera vez: elige Más información y luego Ejecutar de todas formas.", "Descargar para Windows"],
        macos: ["macOS detectado", FILES.macos + " · Apple silicon e Intel. Primer arranque: Ajustes del Sistema → Privacidad y seguridad → Abrir de todos modos.", "Descargar para macOS"],
        linux: ["Linux detectado", "Elige el formato de paquete. ¿No sabes cuál? El .deb funciona en Debian y Ubuntu."],
        chromeos: ["ChromeOS detectado", "Fogat funciona en el entorno Linux (Crostini). La AppImage no necesita instalación."],
        android: ["Android detectado", FILES.android + " · Android 7 o posterior. Permite que tu navegador instale aplicaciones.", "Descargar para Android"],
        ios: ["iPhone o iPad detectado", "Todavía no hay una app firmada. Abre app.xero.lol en Safari y añádelo a la pantalla de inicio: las notificaciones también funcionan ahí.", "Abrir app.xero.lol"]
      }
    };
    var lang = document.documentElement.lang === "es" ? STR.es : STR.en;

    var ua = navigator.userAgent || "";
    var platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "";
    var isTouchMac = platform === "MacIntel" && (navigator.maxTouchPoints || 0) > 1;
    var os = null;
    if (/iPhone|iPad|iPod/.test(ua) || isTouchMac) os = "ios";
    else if (/Android/.test(ua)) os = "android";
    else if (/Windows/.test(ua) || /Win/.test(platform)) os = "windows";
    else if (/CrOS/.test(ua) || /ChromeOS/.test(platform)) os = "chromeos";
    else if (/Macintosh|Mac OS X/.test(ua) || /Mac/.test(platform)) os = "macos";
    else if (/Linux/.test(ua) || /Linux/.test(platform)) os = "linux";

    if (os) {
      var info = lang[os];
      document.getElementById("os-detect-title").textContent = info[0];
      document.getElementById("os-detect-note").textContent = info[1];
      var actions = document.getElementById("os-detect-actions");
      var addLink = function (href, label, primary) {
        var a = document.createElement("a");
        a.href = href;
        a.textContent = label;
        a.className = primary ? "btn btn-primary btn-small" : "btn btn-secondary btn-small";
        actions.appendChild(a);
        return a;
      };
      if (os === "linux" || os === "chromeos") {
        var dl = lang === STR.es ? "Descargar " : "Download ";
        addLink(REL + FILES.deb, dl + ".deb", false);
        addLink(REL + FILES.rpm, dl + ".rpm", false);
        addLink(REL + FILES.appimage, dl + "AppImage", true);
      } else if (os === "ios") {
        addLink("https://app.xero.lol", info[2], true);
      } else {
        addLink(REL + FILES[os], info[2], true);
      }
      osCard.hidden = false;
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

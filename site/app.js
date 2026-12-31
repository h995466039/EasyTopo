(() => {
  "use strict";

  const doc = document;
  const root = doc.documentElement;
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  const header = doc.querySelector("[data-header]");
  const navToggle = doc.querySelector("[data-nav-toggle]");
  const navPanel = doc.querySelector("[data-nav-panel]");
  const navToggleLabel = doc.querySelector("[data-nav-toggle-label]");
  const navBackground = [
    doc.querySelector(".skip-link"),
    doc.querySelector(".site-header .brand"),
    doc.querySelector("main"),
    doc.querySelector("footer"),
  ].filter((element) => element instanceof HTMLElement);

  const setNavigationBackgroundInert = (isInert) => {
    for (const element of navBackground) {
      element.inert = isInert;
    }
  };

  const getNavigationFocusables = () => {
    if (!navToggle || !navPanel) return [];
    return [navToggle, ...navPanel.querySelectorAll("a[href]")].filter(
      (element) =>
        element instanceof HTMLElement &&
        !element.hidden &&
        element.tabIndex >= 0 &&
        !element.closest("[inert]") &&
        element.getClientRects().length > 0 &&
        window.getComputedStyle(element).visibility !== "hidden"
    );
  };

  const closeNavigation = ({ restoreFocus = false } = {}) => {
    if (!navToggle || !navPanel) return;
    navPanel.classList.remove("is-open");
    navToggle.setAttribute("aria-expanded", "false");
    navToggle.setAttribute("aria-label", "打开导航菜单");
    if (navToggleLabel) navToggleLabel.textContent = "打开导航菜单";
    doc.body.classList.remove("nav-open");
    setNavigationBackgroundInert(false);
    if (restoreFocus) navToggle.focus();
  };

  const openNavigation = () => {
    if (!navToggle || !navPanel) return;
    navPanel.classList.add("is-open");
    navToggle.setAttribute("aria-expanded", "true");
    navToggle.setAttribute("aria-label", "关闭导航菜单");
    if (navToggleLabel) navToggleLabel.textContent = "关闭导航菜单";
    doc.body.classList.add("nav-open");
    setNavigationBackgroundInert(true);
  };

  if (navToggle && navPanel) {
    navToggle.addEventListener("click", () => {
      const isOpen = navToggle.getAttribute("aria-expanded") === "true";
      if (isOpen) closeNavigation();
      else openNavigation();
    });

    navPanel.addEventListener("click", (event) => {
      if (event.target instanceof Element && event.target.closest("a")) {
        closeNavigation();
      }
    });

    doc.addEventListener("keydown", (event) => {
      if (navToggle.getAttribute("aria-expanded") !== "true") return;

      if (event.key === "Escape") {
        closeNavigation({ restoreFocus: true });
        return;
      }

      if (event.key !== "Tab" || event.altKey || event.ctrlKey || event.metaKey) {
        return;
      }

      const focusables = getNavigationFocusables();
      if (!focusables.length) {
        event.preventDefault();
        navToggle.focus();
        return;
      }

      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = doc.activeElement;

      if (event.shiftKey) {
        if (active === first || !focusables.includes(active)) {
          event.preventDefault();
          last.focus();
        }
      } else if (active === last || !focusables.includes(active)) {
        event.preventDefault();
        first.focus();
      }
    });

    doc.addEventListener("pointerdown", (event) => {
      if (
        navToggle.getAttribute("aria-expanded") === "true" &&
        event.target instanceof Node &&
        !navPanel.contains(event.target) &&
        !navToggle.contains(event.target)
      ) {
        closeNavigation();
      }
    });

    window.addEventListener("resize", () => {
      if (window.innerWidth > 1020) closeNavigation();
    });
  }

  const updateHeader = () => {
    if (header) header.classList.toggle("is-scrolled", window.scrollY > 8);
  };

  updateHeader();
  window.addEventListener("scroll", updateHeader, { passive: true });

  const navLinks = Array.from(
    doc.querySelectorAll('.nav-panel a[href^="#"]:not([href="#"])')
  );
  const navSections = navLinks
    .map((link) => {
      const id = link.getAttribute("href")?.slice(1);
      return id ? doc.getElementById(id) : null;
    })
    .filter((section) => section instanceof HTMLElement);

  let scrollTicking = false;
  const updateCurrentSection = () => {
    scrollTicking = false;
    if (!navSections.length) return;

    const marker = window.scrollY + 150;
    let currentId = "";

    for (const section of navSections) {
      if (section.offsetTop <= marker) currentId = section.id;
    }

    if (window.innerHeight + window.scrollY >= doc.documentElement.scrollHeight - 3) {
      currentId = navSections[navSections.length - 1].id;
    }

    for (const link of navLinks) {
      const isCurrent = link.getAttribute("href") === `#${currentId}`;
      link.classList.toggle("is-current", isCurrent);
      if (isCurrent) link.setAttribute("aria-current", "location");
      else link.removeAttribute("aria-current");
    }
  };

  const requestCurrentSection = () => {
    if (scrollTicking) return;
    scrollTicking = true;
    window.requestAnimationFrame(updateCurrentSection);
  };

  updateCurrentSection();
  window.addEventListener("scroll", requestCurrentSection, { passive: true });
  window.addEventListener("resize", requestCurrentSection);

  const revealItems = Array.from(doc.querySelectorAll(".reveal"));
  if (revealItems.length) {
    if (!("IntersectionObserver" in window) || reducedMotion.matches) {
      revealItems.forEach((item) => item.classList.add("is-visible"));
    } else {
      const revealObserver = new IntersectionObserver(
        (entries, observer) => {
          entries.forEach((entry) => {
            if (!entry.isIntersecting) return;
            entry.target.classList.add("is-visible");
            observer.unobserve(entry.target);
          });
        },
        {
          rootMargin: "0px 0px -7% 0px",
          threshold: 0.08,
        }
      );
      revealItems.forEach((item) => revealObserver.observe(item));
    }
  }

  const gallery = doc.querySelector("[data-gallery]");
  if (gallery) {
    const tabs = Array.from(gallery.querySelectorAll('[role="tab"]'));
    const panels = tabs
      .map((tab) => {
        const panelId = tab.getAttribute("aria-controls");
        return panelId ? doc.getElementById(panelId) : null;
      })
      .filter((panel) => panel instanceof HTMLElement);

    const activateTab = (tab, { focusTab = false } = {}) => {
      const targetId = tab.getAttribute("aria-controls");

      tabs.forEach((item) => {
        const isActive = item === tab;
        item.classList.toggle("is-active", isActive);
        item.setAttribute("aria-selected", String(isActive));
        item.setAttribute("tabindex", isActive ? "0" : "-1");
      });

      panels.forEach((panel) => {
        const isActive = panel.id === targetId;
        panel.hidden = !isActive;
        panel.classList.toggle("is-active", isActive);
        panel.setAttribute("tabindex", isActive ? "0" : "-1");
        if (isActive) {
          panel.style.animation = "none";
          void panel.offsetWidth;
          panel.style.animation = "";
        }
      });

      if (focusTab) tab.focus();
    };

    tabs.forEach((tab, index) => {
      tab.addEventListener("click", () => activateTab(tab));
      tab.addEventListener("keydown", (event) => {
        let nextIndex = index;

        if (event.key === "ArrowRight") nextIndex = (index + 1) % tabs.length;
        else if (event.key === "ArrowLeft") nextIndex = (index - 1 + tabs.length) % tabs.length;
        else if (event.key === "Home") nextIndex = 0;
        else if (event.key === "End") nextIndex = tabs.length - 1;
        else return;

        event.preventDefault();
        activateTab(tabs[nextIndex], { focusTab: true });
      });
    });
  }

  const copyStatus = doc.querySelector("[data-copy-status]");
  const copyButtons = Array.from(doc.querySelectorAll("[data-copy-button]"));

  const announceCopy = (message) => {
    if (!copyStatus) return;
    copyStatus.textContent = "";
    window.setTimeout(() => {
      copyStatus.textContent = message;
    }, 30);
  };

  const copyText = async (text) => {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return;
    }

    const helper = doc.createElement("textarea");
    helper.value = text;
    helper.setAttribute("readonly", "");
    helper.style.position = "fixed";
    helper.style.top = "0";
    helper.style.left = "-9999px";
    doc.body.appendChild(helper);
    helper.select();
    const copied = doc.execCommand("copy");
    helper.remove();
    if (!copied) throw new Error("Copy command was rejected");
  };

  copyButtons.forEach((button) => {
    const label = button.querySelector("span");
    let resetTimer = 0;

    button.addEventListener("click", async () => {
      const code = button.closest(".code-wrap")?.querySelector("pre code");
      if (!code) return;

      const originalText = "复制";
      window.clearTimeout(resetTimer);

      try {
        await copyText(code.textContent.replace(/\n+$/, ""));
        button.classList.add("is-copied");
        if (label) label.textContent = "已复制";
        announceCopy("命令已复制到剪贴板");
        resetTimer = window.setTimeout(() => {
          button.classList.remove("is-copied");
          if (label) label.textContent = originalText;
        }, 1900);
      } catch (error) {
        button.classList.remove("is-copied");
        if (label) label.textContent = "请手动复制";
        announceCopy("自动复制失败，请手动选择命令复制");
        resetTimer = window.setTimeout(() => {
          if (label) label.textContent = originalText;
        }, 2400);
      }
    });
  });

  root.classList.add("is-ready");
})();

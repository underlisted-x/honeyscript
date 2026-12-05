/* HoneyScript (HTML+) — Shared Atmosphere, Mobile Drawer & 3D Hub Tilt */
(function () {
  const particles = document.getElementById("particles");
  const menuToggle = document.getElementById("menuToggle");
  const mobileNav = document.getElementById("mobileNav");

  function createParticles(count) {
    if (!particles) return;
    particles.innerHTML = "";
    for (let i = 0; i < count; i++) {
      const p = document.createElement("span");
      p.className = "particle " + (Math.random() > 0.60 ? "ember" : "star");
      p.style.left = (Math.random() * 100) + "%";
      p.style.top = (Math.random() * 118) + "%";
      p.style.setProperty("--dur", (9 + Math.random() * 15) + "s");
      p.style.setProperty("--delay", (-Math.random() * 18) + "s");
      p.style.setProperty("--drift", ((Math.random() - 0.5) * 160) + "px");
      particles.appendChild(p);
    }
  }

  function desiredCount() {
    return window.innerWidth < 700 ? 22 : 68;
  }

  createParticles(desiredCount());

  let resizeTimer = null;
  let lastBucket = window.innerWidth < 700;
  window.addEventListener("resize", () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      const mobileNow = window.innerWidth < 700;
      if (mobileNow !== lastBucket) {
        lastBucket = mobileNow;
        createParticles(desiredCount());
      }
    }, 200);
  });

  function setMenuOpen(open) {
    if (!mobileNav || !menuToggle) return;
    mobileNav.classList.toggle("open", open);
    menuToggle.classList.toggle("open", open);
    menuToggle.setAttribute("aria-expanded", String(open));
    document.body.style.overflow = open ? "hidden" : "";
  }

  if (menuToggle && mobileNav) {
    menuToggle.setAttribute("aria-expanded", "false");
    menuToggle.addEventListener("click", () => {
      setMenuOpen(!mobileNav.classList.contains("open"));
    });
    mobileNav.querySelectorAll("a").forEach((link) => {
      link.addEventListener("click", () => setMenuOpen(false));
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && mobileNav.classList.contains("open")) setMenuOpen(false);
    });
  }

  // Subtle 3D tilt for desktop hub shells only (disabled on tablet/mobile)
  const hubShell = document.getElementById("hubShell");
  if (hubShell) {
    hubShell.addEventListener("mousemove", (event) => {
      if (window.innerWidth < 1120) return;
      const rect = hubShell.getBoundingClientRect();
      const x = (event.clientX - rect.left) / rect.width - 0.5;
      const y = (event.clientY - rect.top) / rect.height - 0.5;
      hubShell.style.transform = `rotateY(${x * 3 - 1.2}deg) rotateX(${y * -2}deg)`;
    });
    hubShell.addEventListener("mouseleave", () => {
      hubShell.style.transform = "";
    });
  }
})();

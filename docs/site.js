(() => {
  const RELEASES_URL = "https://github.com/tanzir71/extramonitor/releases";
  const REPO_URL = "https://github.com/tanzir71/extramonitor";
  const rootPrefix = document.documentElement.dataset.root || ".";

  function detectOS() {
    const ua = navigator.userAgent || "";
    const plat = navigator.platform || "";
    const isIpad = /iPad/.test(ua) || (/Mac/.test(plat) && navigator.maxTouchPoints > 1);
    if (isIpad || /iPhone/.test(ua) || /Mac/.test(plat) || /CrOS/.test(ua)) return "other";
    if (/Android/.test(ua)) return "android";
    if (/Win/.test(plat) || /Windows/.test(ua)) return "windows";
    if (/Linux/.test(plat) || /Linux/.test(ua)) return "linux";
    return "other";
  }

  // Scale hero (1120 -> column width between 900 and 1216) and HTML app/browser mockups
  function fitScaledBlocks() {
    const hero = document.getElementById("hero-stage");
    if (hero) {
      if (window.innerWidth >= 900) {
        const avail = hero.parentElement.clientWidth;
        const s = Math.min(1, avail / 1120);
        hero.style.transform = s < 1 ? `scale(${s})` : "";
        hero.parentElement.style.height = `${Math.round(536 * s)}px`;
      } else {
        hero.style.transform = "";
        hero.parentElement.style.height = "";
      }
    }
    const appMock = document.getElementById("app-mock");
    if (appMock) {
      const avail = appMock.parentElement.clientWidth;
      const s = Math.min(0.8333, avail / 960);
      appMock.style.transform = `scale(${s})`;
      appMock.parentElement.style.height = `${Math.round(620 * s)}px`;
    }
    const browserMock = document.getElementById("browser-mock");
    if (browserMock) {
      const avail = browserMock.parentElement.clientWidth;
      const s = Math.min(0.5625, avail / 1280);
      browserMock.style.transform = `scale(${s})`;
      browserMock.parentElement.style.height = `${Math.round(800 * s)}px`;
    }
  }
  window.addEventListener("resize", fitScaledBlocks, { passive: true });
  fitScaledBlocks();

  // Draggable hero calendar spanning both screens without losing pixels in the gap
  const calMain = document.getElementById("cal-main");
  const calTab = document.getElementById("cal-tab");
  if (calMain && calTab) {
    const SCALE = 0.7;
    const MAIN_INNER_W = 736; // inside 8px bezel
    const MAIN_INNER_H = 520;
    const TAB_OFFSET_Y = 72;  // tablet top relative to main top
    const CAL_W = 800 * SCALE; // 560
    const CAL_H = 440 * SCALE; // 308
    // Resting position per 06-LANDING.md: 266px of calendar on main screen, 236px from main top
    let calX = MAIN_INNER_W - 266; // 470
    let calY = 236;

    function applyCal(x, y, animate) {
      calX = Math.max(16, Math.min(MAIN_INNER_W + 338 - CAL_W - 16, x));
      calY = Math.max(120, Math.min(MAIN_INNER_H - CAL_H - 12, y));
      const tr = animate ? "transform 900ms cubic-bezier(.2,.7,.2,1)" : "none";
      calMain.style.transition = tr;
      calTab.style.transition = tr;
      calMain.style.transform = `translate3d(${calX}px, ${calY}px, 0) scale(${SCALE})`;
      // Second copy shifted by main inner width (seamless across the bezel+blue-line gap)
      calTab.style.transform = `translate3d(${calX - MAIN_INNER_W}px, ${calY - TAB_OFFSET_Y}px, 0) scale(${SCALE})`;
    }

    const reduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduced) {
      applyCal(calX, calY, false);
    } else {
      // Start fully on the main screen, then slide across the gap once in 900ms
      applyCal(140, calY, false);
      requestAnimationFrame(() => requestAnimationFrame(() => applyCal(MAIN_INNER_W - 266, 236, true)));
    }

    function bindDrag(el) {
      const bar = el.querySelector(".cal-bar");
      if (!bar) return;
      let dragging = false, startPx = 0, startPy = 0, origX = 0, origY = 0, heroScale = 1;
      bar.addEventListener("pointerdown", (e) => {
        dragging = true;
        const hero = document.getElementById("hero-stage");
        heroScale = hero ? Math.min(1, hero.parentElement.clientWidth / 1120) : 1;
        startPx = e.clientX; startPy = e.clientY;
        origX = calX; origY = calY;
        bar.setPointerCapture(e.pointerId);
        e.preventDefault();
      });
      bar.addEventListener("pointermove", (e) => {
        if (!dragging) return;
        const dx = (e.clientX - startPx) / heroScale;
        const dy = (e.clientY - startPy) / heroScale;
        applyCal(origX + dx, origY + dy, false);
      });
      const end = () => { dragging = false; };
      bar.addEventListener("pointerup", end);
      bar.addEventListener("pointercancel", end);
    }
    bindDrag(calMain);
    bindDrag(calTab);
  }

  // Load numbers.json for the Speed section
  const speedWrap = document.getElementById("speed-section");
  if (speedWrap) {
    fetch(`${rootPrefix}/numbers.json`).then(r => r.ok ? r.json() : null).then(data => {
      if (!data) return;
      const h2 = document.getElementById("speed-heading");
      const desc = document.getElementById("speed-desc");
      const bars = document.getElementById("speed-bars");
      const labels = document.getElementById("speed-labels");
      const mobile = document.getElementById("speed-mobile");
      const foot = document.getElementById("speed-foot");
      if (h2) h2.textContent = `Where ${data.total} milliseconds go`;
      if (desc) {
        desc.textContent = data.measured
          ? `Measured on a ${data.tablet || "tablet"} and a ${data.computer || "computer"}, 5 GHz Wi-Fi, 60 pictures a second. The app shows you your own number, stage by stage.`
          : "Our target from the computer to a tablet on 5 GHz Wi-Fi, set from what the OpenDisplay project measured on a Pixel. The app shows you the real number, stage by stage.";
      }
      if (foot) {
        foot.textContent = data.measured
          ? `On a cable the median is ${data.cable} ms, and far fewer pictures arrive late.`
          : `On a cable the target is ${data.cable} ms, and far fewer pictures arrive late.`;
      }
      const sum = data.stages.reduce((a, s) => a + s[1], 0) || data.total;
      if (bars && labels && mobile) {
        bars.innerHTML = ""; labels.innerHTML = ""; mobile.innerHTML = "";
        data.stages.forEach(([name, ms]) => {
          const pct = (ms / sum) * 100;
          const b = document.createElement("div");
          b.className = "speed-seg";
          b.style.flex = `0 0 calc(${pct}% - 2px)`;
          bars.appendChild(b);

          const l = document.createElement("div");
          l.className = "speed-lbl";
          l.style.flex = `0 0 calc(${pct}% - 2px)`;
          l.innerHTML = `<span class="ms">${ms} ms</span><span class="name">${name}</span>`;
          labels.appendChild(l);

          const m = document.createElement("div");
          m.className = "speed-m-row";
          m.innerHTML = `<div class="speed-m-top"><span>${name}</span><span class="ms">${ms} ms</span></div><div class="speed-m-bar" style="width:${Math.max(12, Math.round((ms / sum) * 100))}%"></div>`;
          mobile.appendChild(m);
        });
      }
    }).catch(() => {});
  }

  // Load release.json to populate hero / download / guide buttons
  fetch(`${rootPrefix}/release.json`).then(r => r.ok ? r.json() : null).then(rel => {
    const version = rel && rel.version;
    const files = (rel && rel.files) || {};
    const os = detectOS();
    const isPhone = window.innerWidth < 900;

    // Hero buttons
    const heroActions = document.getElementById("hero-actions");
    const heroNote = document.getElementById("hero-dev-note");
    if (heroActions) {
      if (!version) {
        heroActions.innerHTML = isPhone
          ? `<a class="btn btn-primary" href="#download">See downloads</a>`
          : `<a class="btn btn-primary" href="${REPO_URL}">Follow on GitHub</a>`;
        if (heroNote) heroNote.hidden = false;
      } else {
        if (heroNote) heroNote.hidden = true;
        if (isPhone) {
          heroActions.innerHTML = `<a class="btn btn-primary" href="#download">See downloads</a>`;
        } else if (os === "windows") {
          heroActions.innerHTML =
            `<a class="btn btn-primary" href="${files.windows || RELEASES_URL}">Download for Windows</a>` +
            `<a class="btn btn-secondary" href="#download">Linux</a>` +
            `<a class="btn btn-secondary" href="${files.apk || "#download"}">Android</a>`;
        } else if (os === "linux") {
          heroActions.innerHTML =
            `<a class="btn btn-primary" href="#download">Download for Linux</a>` +
            `<a class="btn btn-secondary" href="${files.windows || RELEASES_URL}">Windows</a>` +
            `<a class="btn btn-secondary" href="${files.apk || "#download"}">Android</a>`;
        } else if (os === "android") {
          heroActions.innerHTML =
            `<a class="btn btn-primary" href="${files.apk || RELEASES_URL}">Download for Android</a>` +
            `<a class="btn btn-secondary" href="#download">Windows</a>` +
            `<a class="btn btn-secondary" href="#download">Linux</a>`;
        } else {
          heroActions.innerHTML = `<a class="btn btn-primary" href="#download">See downloads</a>`;
        }
      }
    }

    // Download section
    const dlVer = document.getElementById("dl-version");
    const dlWin = document.getElementById("dl-win-btns");
    const dlLin = document.getElementById("dl-lin-btns");
    const dlAnd = document.getElementById("dl-and-btns");
    const dlDev = document.getElementById("dl-dev-note");
    const warnBox = document.getElementById("warn-box");
    if (dlVer) {
      if (!version) {
        dlVer.textContent = "In development. No downloads yet.";
        if (dlWin) dlWin.innerHTML = "";
        if (dlLin) dlLin.innerHTML = "";
        if (dlAnd) dlAnd.innerHTML = "";
        if (dlDev) dlDev.hidden = false;
        if (warnBox) warnBox.hidden = true;
      } else {
        dlVer.textContent = `Version ${version}`;
        if (dlDev) dlDev.hidden = true;
        if (warnBox) warnBox.hidden = false;
        if (dlWin) dlWin.innerHTML = `<a class="btn btn-primary btn-sm" href="${files.windows || RELEASES_URL}">Portable zip</a>`;
        if (dlLin) {
          let html = `<a class="btn btn-primary btn-sm" href="${files.deb || RELEASES_URL}">deb</a>`;
          html += `<a class="btn btn-secondary btn-sm" href="${files.rpm || RELEASES_URL}">rpm</a>`;
          if (files.aur) html += `<a class="btn btn-secondary btn-sm" href="${files.aur}">AUR</a>`;
          dlLin.innerHTML = html;
        }
        if (dlAnd) {
          let html = `<a class="btn btn-primary btn-sm" href="${files.apk || RELEASES_URL}">APK</a>`;
          if (files.obtainium) html += `<a class="btn btn-secondary btn-sm" href="${files.obtainium}">Obtainium</a>`;
          dlAnd.innerHTML = html;
        }
      }
    }

    // Guide page download button
    const guideBtn = document.getElementById("guide-dl-btn");
    const guideDev = document.getElementById("guide-dev-note");
    if (guideBtn) {
      if (!version) {
        guideBtn.href = REPO_URL;
        guideBtn.textContent = "Follow on GitHub";
        if (guideDev) guideDev.hidden = false;
      } else {
        if (guideDev) guideDev.hidden = true;
        const target = guideBtn.dataset.target || "windows";
        if (target === "windows" && files.windows) guideBtn.href = files.windows;
        else if (target === "linux") guideBtn.href = `${rootPrefix}/#download`;
        else guideBtn.href = `${rootPrefix}/#download`;
      }
    }
  }).catch(() => {});
})();

// PushCenter website. GPL-3.0-or-later.
// Progressive enhancement only: the page works without this script, using
// the v0.1.1 links written into the HTML.

const REPO = "stancel/PushCenter";

const ASSETS = {
  deb: /_amd64\.deb$/,
  rpm: /\.x86_64\.rpm$/,
  win: /-windows-x64-setup\.exe$/,
  winzip: /-windows-x64-portable\.zip$/,
  dmg: /-macos-arm64\.dmg$/,
  flatpak: /-x86_64\.flatpak$/,
  sums: /^SHA256SUMS$/,
};

function detectOs() {
  const ua = navigator.userAgent;
  if (/Windows/i.test(ua)) return "windows";
  if (/Macintosh|Mac OS X/i.test(ua) && !/iPhone|iPad/i.test(ua)) return "macos";
  if (/Fedora/i.test(ua)) return "fedora";
  if (/Linux|X11/i.test(ua) && !/Android/i.test(ua)) return "linux";
  return "other";
}

// Point the hero button at the package for this visitor's system.
function setPrimary(links) {
  const button = document.getElementById("primary-download");
  const detail = document.getElementById("primary-detail");
  const version = document.querySelector("[data-version]").textContent;
  const os = detectOs();
  const choices = {
    linux: ["deb", "Download for Ubuntu and Debian", `Version ${version}, .deb package. Fedora, Flatpak, Windows and macOS builds are below.`, "dl-deb"],
    fedora: ["rpm", "Download for Fedora", `Version ${version}, .rpm package.`, "dl-rpm"],
    windows: ["win", "Download for Windows", `Version ${version}. The Windows build is experimental and not code-signed.`, "dl-windows"],
    macos: ["dmg", "Download for macOS", `Version ${version}, Apple silicon. The macOS build is experimental and not notarized.`, "dl-macos"],
  };
  const choice = choices[os];
  if (!choice) return;
  const [asset, label, text, row] = choice;
  if (links[asset]) button.href = links[asset];
  button.textContent = label;
  detail.textContent = text;
  document.getElementById(row)?.classList.add("recommended");
}

// Fill in the newest release's links and file names.
async function loadLatest() {
  const links = {};
  document.querySelectorAll("[data-asset]").forEach((a) => {
    links[a.dataset.asset] = a.href;
  });
  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const release = await res.json();
    const version = release.tag_name.replace(/^v/, "");
    document.querySelectorAll("[data-version]").forEach((el) => {
      el.textContent = version;
    });
    links.release = release.html_url;
    for (const asset of release.assets) {
      for (const [key, pattern] of Object.entries(ASSETS)) {
        if (pattern.test(asset.name)) links[key] = asset.browser_download_url;
      }
      if (ASSETS.deb.test(asset.name)) setCommand("deb", `sudo apt install ./${asset.name}`);
      if (ASSETS.rpm.test(asset.name)) setCommand("rpm", `sudo dnf install ./${asset.name}`);
      if (ASSETS.flatpak.test(asset.name)) setCommand("flatpak", `flatpak install ./${asset.name}`);
    }
    document.querySelectorAll("[data-asset]").forEach((a) => {
      if (links[a.dataset.asset]) a.href = links[a.dataset.asset];
    });
  } catch (err) {
    // Offline or rate-limited: the built-in links still work.
    console.info("PushCenter: using built-in download links", err);
  }
  setPrimary(links);
}

function setCommand(key, text) {
  const el = document.querySelector(`[data-cmd="${key}"]`);
  if (el) el.textContent = text;
}

function wireCopyButtons() {
  document.querySelectorAll(".copy").forEach((button) => {
    button.addEventListener("click", async () => {
      const code = button.parentElement.querySelector("code").textContent;
      try {
        await navigator.clipboard.writeText(code);
        button.textContent = "Copied";
      } catch {
        // Clipboard blocked: select the text so Ctrl+C works.
        const range = document.createRange();
        range.selectNodeContents(button.parentElement.querySelector("code"));
        getSelection().removeAllRanges();
        getSelection().addRange(range);
        button.textContent = "Press Ctrl+C";
      }
      setTimeout(() => {
        button.textContent = "Copy";
      }, 2000);
    });
  });
}

wireCopyButtons();
loadLatest();

const aliasEl = document.getElementById("device-alias");
const visToggle = document.getElementById("vis-toggle");
const visDot = document.getElementById("vis-dot");
const visLabel = document.getElementById("vis-label");
const nerdyToggle = document.getElementById("nerdy-toggle");
const nerdyPanel = document.getElementById("nerdy-panel");
const dropZone = document.getElementById("drop-zone");
const filePicker = document.getElementById("file-picker");
const pickBtn = document.getElementById("pick-btn");
const dropResult = document.getElementById("drop-result");
const qrBox = document.getElementById("qr-box");
const dropFilename = document.getElementById("drop-filename");
const dropUrl = document.getElementById("drop-url");
const copyUrlBtn = document.getElementById("copy-url-btn");
const peerList = document.getElementById("peer-list");
const historyList = document.getElementById("history-list");
const spake2Code = document.getElementById("spake2-code");
const spake2Btn = document.getElementById("spake2-btn");
const kvNodeId = document.getElementById("kv-node-id");
const kvOs = document.getElementById("kv-os");

let currentVisibility = "paired";
let lastDropUrl = "";

async function fetchJson(url, opts) {
  const res = await fetch(url, opts);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

async function refreshState() {
  try {
    const id = await fetchJson("/api/identity");
    aliasEl.textContent = `${id.alias} · ready`;
    kvNodeId.textContent = id.node_id;
    kvOs.textContent = id.os;
    currentVisibility = id.visibility;
    visDot.classList.toggle("everyone", currentVisibility === "everyone");
    visLabel.textContent =
      currentVisibility === "everyone" ? "Everyone (10m)" : "Paired Only";
  } catch (err) {
    aliasEl.textContent = "Backend unavailable";
  }
}

async function refreshPeers() {
  try {
    const peers = await fetchJson("/api/peers");
    if (!peers.length) {
      peerList.innerHTML =
        '<div class="empty-state">Scanning <code>_zestdeck._tcp.local.</code> for nearby peers…</div>';
      return;
    }
    peerList.innerHTML = peers
      .map(
        (p) =>
          `<div class="peer-item"><div><strong>${p.alias}</strong><div class="mono" style="color:#8b92a5">${p.os} · ${p.addr}:${p.port}</div></div><span class="badge-ok">Online</span></div>`
      )
      .join("");
  } catch {}
}

async function refreshHistory() {
  try {
    const rows = await fetchJson("/api/history");
    if (!rows.length) {
      historyList.innerHTML =
        '<div class="empty-state">No transfers yet in this session.</div>';
      return;
    }
    historyList.innerHTML = rows
      .map(
        (r) =>
          `<div class="history-item"><div><strong>${r.peer_alias}</strong><div class="mono" style="color:#8b92a5">${r.total_bytes} bytes</div></div><span class="badge-ok">${r.status}</span></div>`
      )
      .join("");
  } catch {}
}

async function stageDrop(file) {
  dropFilename.textContent = `Staging ${file.name}…`;
  dropResult.hidden = false;
  qrBox.innerHTML = "";
  try {
    const data = await fetchJson(`/api/drop?name=${encodeURIComponent(file.name)}`, {
      method: "POST",
      body: file,
    });
    lastDropUrl = data.url;
    dropFilename.textContent = `${data.file_name} (${data.bytes} bytes)`;
    dropUrl.href = data.url;
    dropUrl.textContent = data.url;
    qrBox.innerHTML = data.qr_svg;
    refreshHistory();
  } catch (err) {
    dropFilename.textContent = `Drop failed: ${err.message}`;
  }
}

visToggle.onclick = async () => {
  const next = currentVisibility === "everyone" ? "paired" : "everyone";
  await fetchJson(`/api/visibility?mode=${next}`, { method: "POST" });
  refreshState();
};

nerdyToggle.onclick = () => {
  nerdyPanel.hidden = !nerdyPanel.hidden;
};

pickBtn.onclick = () => filePicker.click();
filePicker.onchange = () => {
  if (filePicker.files[0]) stageDrop(filePicker.files[0]);
};

dropZone.ondragover = (e) => {
  e.preventDefault();
  dropZone.classList.add("dragover");
};
dropZone.ondragleave = () => dropZone.classList.remove("dragover");
dropZone.ondrop = (e) => {
  e.preventDefault();
  dropZone.classList.remove("dragover");
  if (e.dataTransfer.files[0]) stageDrop(e.dataTransfer.files[0]);
};

copyUrlBtn.onclick = async () => {
  if (!lastDropUrl) return;
  await navigator.clipboard.writeText(lastDropUrl);
  copyUrlBtn.textContent = "Copied!";
  setTimeout(() => (copyUrlBtn.textContent = "Copy Link"), 1500);
};

spake2Btn.onclick = async () => {
  const res = await fetchJson("/api/pairing-code");
  spake2Code.textContent = res.code;
};

refreshState();
refreshPeers();
refreshHistory();
setInterval(refreshPeers, 3000);
setInterval(refreshHistory, 5000);

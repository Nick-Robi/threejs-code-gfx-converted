(() => {
  const byId = id => document.getElementById(id);
  const stage = byId("stage"), panel = document.querySelector("section"), status = byId("status");
  const timeline = byId("timeline"), spread = byId("spread"), parts = byId("parts"), play = byId("play");
  const glb = byId("glb"), folder = byId("folder"), hud = document.querySelectorAll(".hud");
  const captureMode = new URLSearchParams(location.search).has("capture");
  byId("identity").append(byId("brand").cloneNode(true));
  byId("identity").firstChild.removeAttribute("id");
  const readFile = async file => new Uint8Array(await file.arrayBuffer());
  const decode = bytes => JSON.parse(new TextDecoder().decode(bytes));

  async function openBinary(file) {
    const header = new DataView(await file.slice(0, 20).arrayBuffer());
    const field = offset => header.getUint32(offset, true);
    if (field(0) !== 0x46546c67 || field(4) !== 2 || field(8) !== file.size || field(16) !== 0x4e4f534a) throw Error("Invalid GLB 2.0 file");
    const end = 20 + field(12), start = end + 8;
    const root = JSON.parse(await file.slice(20, end).text());
    const chunk = new DataView(await file.slice(end, start).arrayBuffer());
    if (chunk.getUint32(4, true) !== 0x004e4942 || start + chunk.getUint32(0, true) > file.size) throw Error("Invalid GLB binary chunk");
    return openViews(root, file.slice(start, start + chunk.getUint32(0, true)));
  }

  function openViews(root, file) {
    const ext = root.extensions?.T2A_native_materials;
    if (!ext?.manifest || !ext.files) throw Error("No embedded T2A_native_materials. Open the native material folder instead.");
    if (root.buffers?.length !== 1 || root.buffers[0].byteLength > file.size) throw Error("Missing or truncated model buffer");
    const read = path => {
      const id = ext.files[path];
      const view = Number.isSafeInteger(id) && root.bufferViews?.[id];
      const off = view?.byteOffset ?? 0, len = view?.byteLength;
      if (view?.buffer !== 0 || !Number.isSafeInteger(off) || !Number.isSafeInteger(len) ||
        off < 0 || len <= 0 || off + len > file.size) throw Error("Invalid native resource " + path);
      return readFile(file.slice(off, off + len));
    };
    return { scene: ext.manifest, read };
  }

  async function openFiles(files) {
    if (files.length === 1 && /\.glb$/i.test(files[0].name)) return openBinary(files[0]);
    const model = files.find(f => /\.gltf$/i.test(f.name));
    const data = files.find(f => /\.bin$/i.test(f.name));
    if (!model || !data || files.length !== 2) throw Error("Select a GLB or both the .gltf and .bin files");
    const root = JSON.parse(await model.text());
    if (root.buffers?.[0]?.uri !== data.name) throw Error("The selected binary filename does not match the glTF buffer");
    return openViews(root, data);
  }

  async function openFolder(entries) {
    const files = new Map(entries), prefix = entries.map(([k]) => k).filter(k => /(^|\/)material\.json$/.test(k));
    if (prefix.length !== 1) throw Error("Choose a folder containing exactly one material.json");
    const read = path => {
      const file = files.get(prefix[0].slice(0, -"material.json".length) + path);
      if (!file) throw Error("Missing resource " + path);
      return readFile(file);
    };
    return { scene: decode(await read("material.json")), read };
  }

  async function enumerate(entry, result = []) {
    if (entry.isFile) {
      const file = await new Promise((ok, fail) => entry.file(ok, fail));
      result.push([entry.fullPath, file]);
    } else {
      const reader = entry.createReader();
      for (;;) {
        const batch = await new Promise((ok, fail) => reader.readEntries(ok, fail));
        if (!batch.length) break;
        await Promise.all(batch.map(child => enumerate(child, result)));
      }
    }
    return result;
  }

  async function openPacked(scripts) {
    const files = new Map(Array.from(scripts, node => [node.dataset.file, node]));
    const read = async path => {
      const node = files.get(path);
      if (!node) throw Error("Missing packed resource " + path);
      const data = node.textContent;
      const bytes = Uint8Array.fromBase64 ? Uint8Array.fromBase64(data) : Uint8Array.from(atob(data), c => c.charCodeAt(0));
      const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
      return new Uint8Array(await new Response(stream).arrayBuffer());
    };
    return { scene: decode(await read("material.json")), read };
  }

  let player, busy = false, playing = false, last = 0, drag, frame;
  const clamp = (x, min, max) => Math.min(Math.max(x, min), max);
  function updateHud() {
    for (const item of hud) item.hidden = !panel.hidden;
    byId("choices").hidden = busy;
    document.body.classList.remove("clean");
  }
  function progress(message) {
    status.textContent = message;
    status.classList.remove("error");
  }
  function fail(error) {
    playing = busy = false;
    window.nativeError = error.message || String(error);
    status.textContent = window.nativeError;
    status.classList.add("error");
    panel.hidden = false;
    updateHud();
  }
  function resize() {
    const ratio = Math.min(2, 2880 / Math.max(innerWidth, innerHeight));
    stage.width = captureMode ? 2160 : Math.max(1, Math.round(innerWidth * ratio));
    stage.height = captureMode ? 2700 : Math.max(1, Math.round(innerHeight * ratio));
    draw();
  }
  function draw() {
    if (!player) return;
    player.render(player.time);
    timeline.value = player.time;
    byId("clock").textContent = player.duration ? player.time.toFixed(2) + " / " + player.duration.toFixed(2) : "Static";
  }
  function tick(now) {
    if (!playing) return;
    const t = player.time + (now - last) / 1000;
    last = now;
    if (t >= player.duration && !player.looped) pause();
    player.time = player.looped ? t % player.duration : Math.min(t, player.duration);
    draw();
    if (playing) frame = requestAnimationFrame(tick);
  }
  function pause() {
    playing = false;
    cancelAnimationFrame(frame);
    byId("toggle").setAttribute("d", "M6 4 20 12 6 20Z");
    play.setAttribute("aria-label", "Play");
  }
  function toggle() {
    if (!player?.duration) return;
    if (playing) return pause();
    if (player.time >= player.duration) player.time = 0;
    playing = true;
    byId("toggle").setAttribute("d", "M5 4h5v16H5ZM14 4h5v16h-5Z");
    play.setAttribute("aria-label", "Pause");
    last = performance.now();
    frame = requestAnimationFrame(tick);
  }
  function reset() {
    player.orbit();
    player.component();
    player.explode();
    parts.value = "";
    spread.value = 0;
    draw();
  }

  async function load(source) {
    if (busy) return;
    busy = true;
    pause();
    player?.destroy();
    window.nativePlayer = player = null;
    window.nativeError = null;
    panel.hidden = false;
    updateHud();
    progress("Reading material data…");
    try {
      const { scene, read } = await source();
      const p = await window.createNativePlayer(stage, scene, read, progress, fail);
      p.time = 0;
      const dest = Object.assign(document.createElement("canvas"), { width: 1080, height: 1350 });
      const ctx = dest.getContext("2d");
      p.capture = (seconds, matte = false) => {
        const canvas = p.render(seconds, matte);
        ctx.clearRect(0, 0, dest.width, dest.height);
        ctx.drawImage(canvas, 0, 0, dest.width, dest.height);
        return dest;
      };
      parts.replaceChildren(new Option("All components", ""));
      for (const part of p.components) parts.add(new Option(part.name || part.id, part.id));
      byId("stats").textContent = p.components.length + " parts · " + p.triangles.toLocaleString("en-US") + " drawn triangles";
      timeline.max = p.duration || 1;
      play.disabled = timeline.disabled = !p.duration;
      busy = false;
      panel.hidden = true;
      updateHud();
      player = p;
      reset();
      if (!captureMode && !matchMedia("(prefers-reduced-motion: reduce)").matches) toggle();
      window.nativePlayer = p;
    } catch (error) {
      fail(error);
    }
  }

  byId("chooseGLB").onclick = () => glb.click();
  byId("chooseFolder").onclick = () => folder.click();
  glb.onchange = () => {
    const files = [...glb.files];
    if (files.length) load(() => openFiles(files));
    glb.value = "";
  };
  folder.onchange = () => {
    const files = Array.from(folder.files, f => [f.webkitRelativePath, f]);
    if (files.length) load(() => openFolder(files));
    folder.value = "";
  };
  window.ondragover = event => event.preventDefault();
  window.ondrop = event => {
    event.preventDefault();
    const entry = event.dataTransfer.items[0]?.webkitGetAsEntry?.();
    const files = [...event.dataTransfer.files];
    if (entry?.isDirectory) load(async () => openFolder(await enumerate(entry)));
    else if (files.length) load(() => openFiles(files));
  };
  byId("open").onclick = () => {
    pause();
    panel.hidden = false;
    progress("");
    updateHud();
  };
  byId("full").onclick = () => document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen();
  byId("reset").onclick = reset;
  play.onclick = toggle;
  timeline.oninput = () => {
    pause();
    player.time = Number(timeline.value);
    draw();
  };
  spread.oninput = () => { player.explode(Number(spread.value)); draw(); };
  parts.onchange = () => { player.component(parts.value); draw(); };
  stage.onpointerdown = event => {
    if (!player || !panel.hidden) return;
    drag = { x: event.clientX, y: event.clientY, orbit: player.settings.orbit };
    stage.setPointerCapture(event.pointerId);
  };
  stage.onpointermove = event => {
    if (!drag) return;
    const [yaw, pitch, zoom] = drag.orbit;
    const scale = 4 / stage.clientHeight;
    player.orbit(yaw + (event.clientX - drag.x) * scale, clamp(pitch + (event.clientY - drag.y) * scale, -1.56, 1.56), zoom);
    draw();
  };
  stage.onlostpointercapture = () => { drag = null; };
  stage.onwheel = event => {
    if (!player || !panel.hidden) return;
    event.preventDefault();
    const [yaw, pitch, zoom] = player.settings.orbit;
    player.orbit(yaw, pitch, clamp(zoom * Math.exp(-event.deltaY * 0.001), 0.12, 12));
    draw();
  };
  window.onkeydown = e => {
    if (!player || e.altKey || e.metaKey || e.ctrlKey) return;
    if (!panel.hidden) {
      if (e.key === "Escape" && !busy) { panel.hidden = true; updateHud(); }
      return;
    }
    if (e.code === "KeyH") document.body.classList.toggle("clean");
    if (e.code === "KeyR") reset();
    if (e.code === "Space" && !e.target.closest("button,select")) { e.preventDefault(); toggle(); }
  };
  window.onresize = resize;
  resize();
  const scripts = document.querySelectorAll("script[data-file]");
  if (scripts.length) load(() => openPacked(scripts));
})();

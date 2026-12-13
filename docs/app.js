/**
 * event-horizon-rs WebAssembly Bridge & Interactive 3D Observatory
 * Loads the pure-Rust compiled `event_horizon.wasm` directly with zero bundler dependencies.
 */

const PRESETS = [
  {
    id: "gargantua",
    title: "🕳️ 卡冈图雅经典视角",
    subtitle: "13° 侧视双光环 + 多普勒聚束",
    distance: 18.5,
    inclinationDeg: 13,
    azimuthDeg: 0,
    doppler: 1.0,
    gain: 1.45,
  },
  {
    id: "grazing",
    title: "🔥 掠射光子球极限",
    subtitle: "贴近视界 8.5 rₛ 的极致引力弯曲",
    distance: 8.5,
    inclinationDeg: 6,
    azimuthDeg: 22,
    doppler: 1.25,
    gain: 1.55,
  },
  {
    id: "polar",
    title: "🌌 极轴俯瞰爱因斯坦环",
    subtitle: "74° 高倾角俯瞰吸积盘漩涡",
    distance: 21.0,
    inclinationDeg: 74,
    azimuthDeg: 0,
    doppler: 0.85,
    gain: 1.35,
  },
  {
    id: "hyper-doppler",
    title: "⚡ 极端相对论蓝移",
    subtitle: "强多普勒聚束 (1.55×) 对比两侧",
    distance: 14.5,
    inclinationDeg: 9,
    azimuthDeg: -15,
    doppler: 1.55,
    gain: 1.6,
  },
];

const bhCanvas = document.getElementById("bh-canvas");
const bhCtx = bhCanvas.getContext("2d");
const geoCanvas = document.getElementById("geo-canvas");
const geoCtx = geoCanvas.getContext("2d");
const statusBanner = document.getElementById("status-banner");

const teleEngine = document.getElementById("tele-engine");
const telePerf = document.getElementById("tele-perf");
const teleCam = document.getElementById("tele-cam");

const presetBar = document.getElementById("preset-bar");
const pauseBtn = document.getElementById("pause-btn");
const hdBtn = document.getElementById("hd-btn");
const snapBtn = document.getElementById("snap-btn");

const ctrlDist = document.getElementById("ctrl-dist");
const ctrlInc = document.getElementById("ctrl-inc");
const ctrlDoppler = document.getElementById("ctrl-doppler");
const ctrlGain = document.getElementById("ctrl-gain");
const ctrlRes = document.getElementById("ctrl-res");
const ctrlImpact = document.getElementById("ctrl-impact");

const valDist = document.getElementById("val-dist");
const valInc = document.getElementById("val-inc");
const valDoppler = document.getElementById("val-doppler");
const valGain = document.getElementById("val-gain");
const valRes = document.getElementById("val-res");
const valImpact = document.getElementById("val-impact");

const chkStars = document.getElementById("chk-stars");
const chkBloom = document.getElementById("chk-bloom");
const chkRing = document.getElementById("chk-ring");
const chkOrbit = document.getElementById("chk-orbit");

const state = {
  wasm: null,
  handle: 0,
  width: 360,
  height: 225,
  distance: 18.5,
  inclinationDeg: 13,
  azimuthDeg: 0,
  time: 0,
  doppler: 1.0,
  gain: 1.45,
  impactB: 2.65,
  paused: false,
  hdStill: false,
  dragging: false,
  lastX: 0,
  lastY: 0,
  presetId: "gargantua",
};

function currentFlags() {
  return (
    (chkStars.checked ? 1 : 0) |
    (chkBloom.checked ? 2 : 0) |
    (chkRing.checked ? 4 : 0)
  );
}

async function loadWasm() {
  const response = await fetch("./event_horizon.wasm");
  if (!response.ok) {
    throw new Error(`HTTP ${response.status} loading event_horizon.wasm`);
  }
  let instantiated;
  if (WebAssembly.instantiateStreaming) {
    try {
      instantiated = await WebAssembly.instantiateStreaming(response.clone(), {});
    } catch {
      const buf = await response.arrayBuffer();
      instantiated = await WebAssembly.instantiate(buf, {});
    }
  } else {
    const buf = await response.arrayBuffer();
    instantiated = await WebAssembly.instantiate(buf, {});
  }
  return instantiated.instance.exports;
}

function resizeEngine(w, h) {
  state.width = w;
  state.height = h;
  bhCanvas.width = w;
  bhCanvas.height = h;
  if (state.wasm && state.handle) {
    state.wasm.eh_resize(state.handle, w, h);
  }
}

function renderOneFrame() {
  if (!state.wasm || !state.handle) return;
  const t0 = performance.now();
  state.wasm.eh_render(
    state.handle,
    state.distance,
    (state.inclinationDeg * Math.PI) / 180,
    (state.azimuthDeg * Math.PI) / 180,
    state.time,
    state.doppler,
    state.gain,
    currentFlags()
  );
  const dtMs = performance.now() - t0;

  // Always recreate the typed view fresh from live WASM linear memory
  const ptr = state.wasm.eh_pixels_ptr(state.handle);
  const len = state.wasm.eh_pixels_len(state.handle);
  const src = new Uint8ClampedArray(state.wasm.memory.buffer, ptr, len);
  const img = bhCtx.createImageData(state.width, state.height);
  img.data.set(src);
  bhCtx.putImageData(img, 0, 0);

  const kraysPerSec = ((state.width * state.height) / Math.max(dtMs, 0.1)).toFixed(0);
  telePerf.textContent = `${dtMs.toFixed(1)} ms · ${kraysPerSec} krays/s`;
  teleCam.textContent = `${state.distance.toFixed(1)} rₛ · ${Math.round(state.inclinationDeg)}°`;
}

/** Draw exact Rust-integrated Schwarzschild null geodesics in the equatorial cross-section. */
function drawGeodesicDiagram() {
  if (!state.wasm || !state.handle) return;
  const w = geoCanvas.width;
  const h = geoCanvas.height;
  geoCtx.fillStyle = "#050814";
  geoCtx.fillRect(0, 0, w, h);

  const cx = w * 0.52;
  const cy = h * 0.56;
  const scale = 13.5;

  const toScreen = (x, z) => [cx + x * scale, cy - z * scale];

  // Subtle polar coordinate rings
  geoCtx.strokeStyle = "rgba(148, 163, 184, 0.14)";
  geoCtx.lineWidth = 1;
  for (const r of [3, 6, 9]) {
    geoCtx.beginPath();
    geoCtx.arc(cx, cy, r * scale, 0, Math.PI * 2);
    geoCtx.stroke();
  }

  // Photon sphere dashed circle (r = 1.5 r_s)
  geoCtx.strokeStyle = "rgba(250, 204, 21, 0.72)";
  geoCtx.setLineDash([4, 3]);
  geoCtx.beginPath();
  geoCtx.arc(cx, cy, 1.5 * scale, 0, Math.PI * 2);
  geoCtx.stroke();
  geoCtx.setLineDash([]);

  // Fan of background reference geodesics integrated live by Rust WASM
  const fanB = [1.8, 2.3, 2.55, 2.62, 3.0, 3.8, 5.0, -2.55, -2.65, -3.5, -4.8];
  for (const b of fanB) {
    const count = state.wasm.eh_trace_equatorial(state.handle, b, 140);
    const ptr = state.wasm.eh_ray_ptr(state.handle);
    const coords = new Float32Array(state.wasm.memory.buffer, ptr, count * 2);
    const captured = Math.abs(b) < 2.598;
    geoCtx.strokeStyle = captured ? "rgba(251, 113, 133, 0.42)" : "rgba(56, 189, 248, 0.42)";
    geoCtx.lineWidth = 1.1;
    geoCtx.beginPath();
    for (let i = 0; i < count; i++) {
      const [sx, sy] = toScreen(coords[i * 2], coords[i * 2 + 1]);
      if (i === 0) geoCtx.moveTo(sx, sy);
      else geoCtx.lineTo(sx, sy);
    }
    geoCtx.stroke();
  }

  // Highlighted user-controlled probe ray
  const count = state.wasm.eh_trace_equatorial(state.handle, state.impactB, 220);
  const ptr = state.wasm.eh_ray_ptr(state.handle);
  const coords = new Float32Array(state.wasm.memory.buffer, ptr, count * 2);
  const isCaptured = state.impactB < 2.598;
  geoCtx.strokeStyle = isCaptured ? "#fb7185" : "#fde047";
  geoCtx.lineWidth = 2.3;
  geoCtx.beginPath();
  for (let i = 0; i < count; i++) {
    const [sx, sy] = toScreen(coords[i * 2], coords[i * 2 + 1]);
    if (i === 0) geoCtx.moveTo(sx, sy);
    else geoCtx.lineTo(sx, sy);
  }
  geoCtx.stroke();

  // Event horizon black disk (r = r_s)
  geoCtx.fillStyle = "#000000";
  geoCtx.beginPath();
  geoCtx.arc(cx, cy, 1.0 * scale, 0, Math.PI * 2);
  geoCtx.fill();
  geoCtx.strokeStyle = "#fb923c";
  geoCtx.lineWidth = 1.6;
  geoCtx.stroke();

  // Legend annotations
  geoCtx.fillStyle = isCaptured ? "#fda4af" : "#fef08a";
  geoCtx.font = "11px Consolas, monospace";
  geoCtx.fillText(
    isCaptured ? `b=${state.impactB.toFixed(2)} rₛ → 被事件视界捕获` : `b=${state.impactB.toFixed(2)} rₛ → 引力偏折逃逸`,
    10,
    18
  );
  geoCtx.fillStyle = "#94a3b8";
  geoCtx.font = "10px Consolas, monospace";
  geoCtx.fillText("虚线圆: 光子球 r = 1.5 rₛ", 10, h - 10);
}

function syncControls() {
  ctrlDist.value = String(state.distance);
  ctrlInc.value = String(Math.round(state.inclinationDeg));
  ctrlDoppler.value = String(state.doppler);
  ctrlGain.value = String(state.gain);
  valDist.textContent = `${state.distance.toFixed(1)} rₛ`;
  valInc.textContent = `${Math.round(state.inclinationDeg)}°`;
  valDoppler.textContent = `${state.doppler.toFixed(2)}×`;
  valGain.textContent = state.gain.toFixed(2);
  valImpact.textContent = `${state.impactB.toFixed(2)} rₛ`;
}

function applyPreset(id) {
  const p = PRESETS.find((item) => item.id === id) || PRESETS[0];
  state.presetId = p.id;
  state.distance = p.distance;
  state.inclinationDeg = p.inclinationDeg;
  state.azimuthDeg = p.azimuthDeg;
  state.doppler = p.doppler;
  state.gain = p.gain;
  state.hdStill = false;
  syncControls();
  document.querySelectorAll(".preset-card").forEach((el) => {
    el.classList.toggle("active", el.dataset.id === p.id);
  });
  const [rw, rh] = ctrlRes.value.split("x").map(Number);
  resizeEngine(rw, rh);
  renderOneFrame();
}

function buildPresets() {
  for (const p of PRESETS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "preset-card";
    btn.dataset.id = p.id;
    btn.innerHTML = `<strong>${p.title}</strong><span>${p.subtitle}</span>`;
    btn.addEventListener("click", () => applyPreset(p.id));
    presetBar.appendChild(btn);
  }
}

// Mouse / Touch 3D orbital drag around black hole
bhCanvas.addEventListener("pointerdown", (ev) => {
  bhCanvas.setPointerCapture(ev.pointerId);
  state.dragging = true;
  state.hdStill = false;
  state.lastX = ev.clientX;
  state.lastY = ev.clientY;
  const [rw, rh] = ctrlRes.value.split("x").map(Number);
  if (state.width !== rw || state.height !== rh) resizeEngine(rw, rh);
});

bhCanvas.addEventListener("pointermove", (ev) => {
  if (!state.dragging) return;
  const dx = ev.clientX - state.lastX;
  const dy = ev.clientY - state.lastY;
  state.lastX = ev.clientX;
  state.lastY = ev.clientY;
  state.azimuthDeg = (state.azimuthDeg - dx * 0.45) % 360;
  state.inclinationDeg = Math.max(-82, Math.min(82, state.inclinationDeg + dy * 0.35));
  syncControls();
  if (state.paused) renderOneFrame();
});

bhCanvas.addEventListener("pointerup", () => { state.dragging = false; });
bhCanvas.addEventListener("wheel", (ev) => {
  ev.preventDefault();
  state.hdStill = false;
  state.distance = Math.max(6.0, Math.min(36.0, state.distance + Math.sign(ev.deltaY) * 1.0));
  syncControls();
  if (state.paused) renderOneFrame();
}, { passive: false });

ctrlDist.addEventListener("input", () => {
  state.distance = Number(ctrlDist.value);
  state.hdStill = false;
  syncControls();
  if (state.paused) renderOneFrame();
});
ctrlInc.addEventListener("input", () => {
  state.inclinationDeg = Number(ctrlInc.value);
  state.hdStill = false;
  syncControls();
  if (state.paused) renderOneFrame();
});
ctrlDoppler.addEventListener("input", () => {
  state.doppler = Number(ctrlDoppler.value);
  state.hdStill = false;
  syncControls();
  if (state.paused) renderOneFrame();
});
ctrlGain.addEventListener("input", () => {
  state.gain = Number(ctrlGain.value);
  state.hdStill = false;
  syncControls();
  if (state.paused) renderOneFrame();
});
ctrlRes.addEventListener("change", () => {
  const [rw, rh] = ctrlRes.value.split("x").map(Number);
  valRes.textContent = `${rw}×${rh}`;
  state.hdStill = false;
  resizeEngine(rw, rh);
  renderOneFrame();
});
ctrlImpact.addEventListener("input", () => {
  state.impactB = Number(ctrlImpact.value);
  valImpact.textContent = `${state.impactB.toFixed(2)} rₛ`;
  drawGeodesicDiagram();
});

for (const chk of [chkStars, chkBloom, chkRing]) {
  chk.addEventListener("change", () => {
    state.hdStill = false;
    if (state.paused) renderOneFrame();
  });
}

pauseBtn.addEventListener("click", () => {
  state.paused = !state.paused;
  state.hdStill = false;
  pauseBtn.textContent = state.paused ? "▶ 继续吸积盘" : "⏸ 暂停吸积盘";
});

hdBtn.addEventListener("click", () => {
  if (!state.wasm) return;
  state.hdStill = true;
  state.paused = true;
  pauseBtn.textContent = "▶ 继续吸积盘";
  hdBtn.textContent = "⏳ Rust WASM 渲染中…";
  requestAnimationFrame(() => {
    resizeEngine(960, 600);
    renderOneFrame();
    hdBtn.textContent = "✨ 渲染 960×600 高清帧";
  });
});

snapBtn.addEventListener("click", () => {
  const link = document.createElement("a");
  link.download = `event-horizon-${state.width}x${state.height}.png`;
  link.href = bhCanvas.toDataURL("image/png");
  link.click();
});

let lastTick = performance.now();
function loop(now) {
  const dt = Math.min(0.1, (now - lastTick) / 1000);
  lastTick = now;
  if (!state.paused && !state.hdStill) {
    state.time += dt * 1.15;
    if (chkOrbit.checked && !state.dragging) {
      state.azimuthDeg = (state.azimuthDeg + dt * 12.0) % 360;
    }
    renderOneFrame();
  }
  requestAnimationFrame(loop);
}

buildPresets();
syncControls();

loadWasm()
  .then((exports) => {
    state.wasm = exports;
    state.handle = exports.eh_create(state.width, state.height);
    teleEngine.textContent = "Rust wasm32-unknown-unknown";
    statusBanner.classList.add("hidden");
    applyPreset("gargantua");
    drawGeodesicDiagram();
    requestAnimationFrame(loop);
  })
  .catch((err) => {
    teleEngine.textContent = "WASM Load Error";
    statusBanner.textContent = `无法加载 event_horizon.wasm：${err.message}`;
  });

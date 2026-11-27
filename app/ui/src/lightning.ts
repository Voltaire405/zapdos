export type Point = { x: number; y: number };

export type Channel = { points: Point[]; width: number };

const LEADER_MS = 150;
/** Descarga principal y dos réplicas más débiles por el mismo canal, como un rayo real. */
const STROKES = [
  { at: LEADER_MS, power: 1 },
  { at: LEADER_MS + 110, power: 0.55 },
  { at: LEADER_MS + 230, power: 0.3 },
];
const DECAY_MS = 85;
const TOTAL_MS = 950;

/** Desplazamiento del punto medio: cada pasada quiebra cada tramo en dos con un desvío
 * proporcional a su largo, que da el zigzag fractal de un rayo. */
export function channel(from: Point, to: Point, depth: number, rand: () => number = Math.random): Point[] {
  let points = [from, to];
  for (let d = 0; d < depth; d++) {
    const next = [points[0]];
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1];
      const b = points[i];
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const length = Math.hypot(dx, dy) || 1;
      const sway = (rand() - 0.5) * length * 0.45;
      next.push({ x: (a.x + b.x) / 2 - (dy / length) * sway, y: (a.y + b.y) / 2 + (dx / length) * sway }, b);
    }
    points = next;
  }
  return points;
}

/** El canal principal (primero) desde encima del borde superior hasta cerca del suelo, y sus ramas. */
export function strike(width: number, height: number, rand: () => number = Math.random): Channel[] {
  const from = { x: width * (0.25 + rand() * 0.5), y: -12 };
  const to = { x: from.x + (rand() - 0.5) * width * 0.35, y: height * (0.78 + rand() * 0.18) };
  const main = channel(from, to, 7, rand);
  const out: Channel[] = [{ points: main, width: 2.6 }];
  const fork = (start: Point, reach: number, width: number, depth: number) => {
    const angle = Math.PI / 2 + (rand() < 0.5 ? -1 : 1) * (0.35 + rand() * 0.6);
    const end = { x: start.x + Math.cos(angle) * reach, y: start.y + Math.sin(angle) * reach };
    const points = channel(start, end, depth, rand);
    out.push({ points, width });
    return points;
  };
  for (let i = Math.floor(main.length * 0.08); i < main.length * 0.75; i++) {
    if (rand() > 0.055) continue;
    const branch = fork(main[i], height * (0.12 + rand() * 0.22), 1.3, 5);
    if (rand() < 0.5) fork(branch[Math.floor(branch.length / 2)], height * (0.05 + rand() * 0.1), 0.7, 4);
  }
  return out;
}

function brightness(ms: number): number {
  return STROKES.reduce((sum, s) => (ms < s.at ? sum : sum + s.power * Math.exp(-(ms - s.at) / DECAY_MS)), 0);
}

/** Un rayo sobre `canvas`; devuelve cómo cortarlo antes de que termine. */
export function lightning(canvas: HTMLCanvasElement): () => void {
  const ctx = canvas.getContext("2d");
  if (!ctx || matchMedia("(prefers-reduced-motion: reduce)").matches) return () => {};
  const style = getComputedStyle(canvas);
  const glow = style.getPropertyValue("--lightning-glow");
  const core = style.getPropertyValue("--lightning-core");
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  canvas.width = width * devicePixelRatio;
  canvas.height = height * devicePixelRatio;
  ctx.scale(devicePixelRatio, devicePixelRatio);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  const channels = strike(width, height);
  const [main] = channels;
  const start = performance.now();

  const trace = (points: Point[], upTo: number) => {
    ctx.beginPath();
    ctx.moveTo(points[0].x, points[0].y);
    for (const p of points.slice(1)) {
      if (p.y > upTo) break;
      ctx.lineTo(p.x, p.y);
    }
  };

  const tick = (now: number) => {
    const ms = now - start;
    ctx.clearRect(0, 0, width, height);
    if (ms >= TOTAL_MS) return;
    ctx.globalCompositeOperation = "lighter";
    if (ms < LEADER_MS) {
      // El líder escalonado baja tanteando: tenue, a tirones, sin iluminar el cielo.
      const reach = main.points.at(-1)!.y * (ms / LEADER_MS) ** 1.6;
      ctx.globalAlpha = 0.45;
      ctx.strokeStyle = glow;
      ctx.lineWidth = 1;
      for (const c of channels) trace(c.points, reach);
      ctx.stroke();
    } else {
      const light = Math.min(brightness(ms), 1);
      // El destello del cielo: tenue y una sola vez fuerte, por fotosensibilidad.
      ctx.globalAlpha = 0.16 * light;
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, width, height);
      for (const c of channels) {
        trace(c.points, Infinity);
        ctx.shadowColor = glow;
        ctx.shadowBlur = 24 * light;
        ctx.globalAlpha = 0.55 * light;
        ctx.strokeStyle = glow;
        ctx.lineWidth = c.width * 3.5;
        ctx.stroke();
        ctx.shadowBlur = 0;
        ctx.globalAlpha = Math.min(1, 1.3 * light);
        ctx.strokeStyle = core;
        ctx.lineWidth = c.width;
        ctx.stroke();
      }
    }
    frame = requestAnimationFrame(tick);
  };
  let frame = requestAnimationFrame(tick);
  return () => (cancelAnimationFrame(frame), ctx.clearRect(0, 0, width, height));
}

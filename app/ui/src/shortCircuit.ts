export type Point = { x: number; y: number };

type Arc = { from: Point; to: Point; until: number };
type Spark = { x: number; y: number; vx: number; vy: number; age: number; life: number };

const GRAVITY = 900;
const STREAK_SECONDS = 0.035;

export function bolt(from: Point, to: Point, rand: () => number = Math.random): Point[] {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = Math.hypot(dx, dy) || 1;
  const segments = Math.max(2, Math.round(length / 8));
  const points = [from];
  for (let i = 1; i < segments; i++) {
    const t = i / segments;
    const sway = (rand() - 0.5) * length * 0.4 * Math.sin(Math.PI * t);
    points.push({ x: from.x + dx * t - (dy / length) * sway, y: from.y + dy * t + (dx / length) * sway });
  }
  points.push(to);
  return points;
}

export function shortCircuit(canvas: HTMLCanvasElement, field: HTMLElement): () => void {
  const ctx = canvas.getContext("2d");
  if (!ctx || matchMedia("(prefers-reduced-motion: reduce)").matches) return () => {};

  const style = getComputedStyle(canvas);
  const halo = style.getPropertyValue("--accent");
  const core = style.getPropertyValue("--fg");
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  canvas.width = width * devicePixelRatio;
  canvas.height = height * devicePixelRatio;
  ctx.scale(devicePixelRatio, devicePixelRatio);
  ctx.globalCompositeOperation = "lighter";
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  let arcs: Arc[] = [];
  let sparks: Spark[] = [];
  let last = performance.now();
  let nextDischarge = last;

  const discharge = (now: number) => {
    const origin = canvas.getBoundingClientRect();
    const box = field.getBoundingClientRect();
    const left = box.left - origin.left + box.height / 2;
    const right = box.right - origin.left - box.height / 2;
    const top = box.top - origin.top;
    const contact = { x: left + Math.random() * (right - left), y: top };

    const forks = 1 + Math.floor(Math.random() * 3);
    for (let i = 0; i < forks; i++) {
      const angle = -Math.PI * (0.15 + Math.random() * 0.7);
      const reach = 16 + Math.random() * 30;
      arcs.push({ from: contact, to: { x: contact.x + Math.cos(angle) * reach, y: top + Math.sin(angle) * reach }, until: now + 60 + Math.random() * 90 });
    }
    if (Math.random() < 0.4) {
      const jump = Math.min(Math.max(contact.x + (Math.random() - 0.5) * 320, left), right);
      arcs.push({ from: contact, to: { x: jump, y: top }, until: now + 110 + Math.random() * 110 });
    }
    const count = 8 + Math.floor(Math.random() * 12);
    for (let i = 0; i < count; i++) {
      const angle = -Math.PI * (0.1 + Math.random() * 0.8);
      const speed = 100 + Math.random() * 340;
      sparks.push({ x: contact.x, y: top, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed, age: 0, life: 0.3 + Math.random() * 0.55 });
    }
  };

  const trace = (points: Point[]) => {
    ctx.beginPath();
    ctx.moveTo(points[0].x, points[0].y);
    for (const p of points.slice(1)) ctx.lineTo(p.x, p.y);
  };

  const tick = (now: number) => {
    // Al volver de una pausa (ventana oculta) el salto de tiempo lanzaría las chispas fuera de la ventana.
    const dt = Math.min(now - last, 50) / 1000;
    last = now;
    if (now >= nextDischarge) {
      discharge(now);
      // Ráfagas irregulares: a veces una réplica inmediata, a veces una pausa, como un contacto que falla.
      nextDischarge = now + (Math.random() < 0.3 ? 70 : 180 + Math.random() * 600);
    }
    ctx.clearRect(0, 0, width, height);

    arcs = arcs.filter((a) => a.until > now);
    for (const a of arcs) {
      // Se requiebra en cada cuadro: es lo que hace que el arco tiemble.
      trace(bolt(a.from, a.to));
      ctx.globalAlpha = 0.35;
      ctx.strokeStyle = halo;
      ctx.lineWidth = 4;
      ctx.stroke();
      ctx.globalAlpha = 0.95;
      ctx.strokeStyle = core;
      ctx.lineWidth = 1.2;
      ctx.stroke();
    }

    sparks = sparks.filter((s) => (s.age += dt) < s.life && s.y < height);
    ctx.strokeStyle = halo;
    ctx.lineWidth = 1.6;
    for (const s of sparks) {
      s.vy += GRAVITY * dt;
      s.x += s.vx * dt;
      s.y += s.vy * dt;
      ctx.globalAlpha = 1 - s.age / s.life;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y);
      ctx.lineTo(s.x - s.vx * STREAK_SECONDS, s.y - s.vy * STREAK_SECONDS);
      ctx.stroke();
    }
    frame = requestAnimationFrame(tick);
  };
  let frame = requestAnimationFrame(tick);
  return () => cancelAnimationFrame(frame);
}

import { useEffect, useRef, useState } from "react";
import { assetUrl } from "../lib/ipc";

type Vec3 = [number, number, number];
type UvRect = [number, number, number, number];
type Point = [number, number];

interface Part {
  id: string;
  size: Vec3;
  center: Vec3;
  uv: [number, number];
  overlay: [number, number] | null;
}

const ARM_CLASSIC = 4;
const ARM_SLIM = 3;

function buildParts(model: string, legacy: boolean): Part[] {
  const armWidth = model === "slim" ? ARM_SLIM : ARM_CLASSIC;
  const armOffset = 4 + armWidth / 2;
  const rightArmUv: [number, number] = [40, 16];
  const rightLegUv: [number, number] = [0, 16];

  return [
    {
      id: "head",
      size: [8, 8, 8],
      center: [0, 28, 0],
      uv: [0, 0],
      overlay: legacy ? null : [32, 0],
    },
    {
      id: "body",
      size: [8, 12, 4],
      center: [0, 18, 0],
      uv: [16, 16],
      overlay: legacy ? null : [16, 32],
    },
    {
      id: "rightArm",
      size: [armWidth, 12, 4],
      center: [-armOffset, 18, 0],
      uv: rightArmUv,
      overlay: legacy ? null : [40, 32],
    },
    {
      id: "leftArm",
      size: [armWidth, 12, 4],
      center: [armOffset, 18, 0],
      uv: legacy ? rightArmUv : [32, 48],
      overlay: legacy ? null : [48, 48],
    },
    {
      id: "rightLeg",
      size: [4, 12, 4],
      center: [-2, 6, 0],
      uv: rightLegUv,
      overlay: legacy ? null : [0, 32],
    },
    {
      id: "leftLeg",
      size: [4, 12, 4],
      center: [2, 6, 0],
      uv: legacy ? rightLegUv : [16, 48],
      overlay: legacy ? null : [0, 48],
    },
  ];
}

interface Face {
  vertices: Vec3[];
  normal: Vec3;
  uv: UvRect;
}

function facesFor(part: Part, overlay: boolean): Face[] {
  const inset = overlay ? 0.25 : 0;
  const [w, h, d] = [part.size[0] + inset * 2, part.size[1] + inset * 2, part.size[2] + inset * 2];
  const [cx, cy, cz] = part.center;
  const [u, v] = overlay && part.overlay ? part.overlay : part.uv;
  const hx = w / 2;
  const hy = h / 2;
  const hz = d / 2;

  const corner = (sx: number, sy: number, sz: number): Vec3 => [
    cx + sx * hx,
    cy + sy * hy,
    cz + sz * hz,
  ];

  const front: Vec3[] = [corner(-1, 1, 1), corner(1, 1, 1), corner(1, -1, 1), corner(-1, -1, 1)];
  const right: Vec3[] = [corner(-1, 1, -1), corner(-1, 1, 1), corner(-1, -1, 1), corner(-1, -1, -1)];
  const left: Vec3[] = [corner(1, 1, 1), corner(1, 1, -1), corner(1, -1, -1), corner(1, -1, 1)];
  const back: Vec3[] = [corner(1, 1, -1), corner(-1, 1, -1), corner(-1, -1, -1), corner(1, -1, -1)];
  const top: Vec3[] = [corner(-1, 1, -1), corner(1, 1, -1), corner(1, 1, 1), corner(-1, 1, 1)];
  const bottom: Vec3[] = [corner(-1, -1, 1), corner(1, -1, 1), corner(1, -1, -1), corner(-1, -1, -1)];

  return [
    { vertices: front, normal: [0, 0, 1], uv: [u + d, v + d, w, h] },
    { vertices: right, normal: [-1, 0, 0], uv: [u, v + d, d, h] },
    { vertices: left, normal: [1, 0, 0], uv: [u + d + w, v + d, d, h] },
    { vertices: back, normal: [0, 0, -1], uv: [u + d + w + d, v + d, w, h] },
    { vertices: top, normal: [0, 1, 0], uv: [u + d, v, w, d] },
    { vertices: bottom, normal: [0, -1, 0], uv: [u + d + w, v, w, d] },
  ];
}

function rotate(point: Vec3, yaw: number, pitch: number): Vec3 {
  const cy = Math.cos(yaw);
  const sy = Math.sin(yaw);
  const cp = Math.cos(pitch);
  const sp = Math.sin(pitch);
  const x1 = point[0] * cy + point[2] * sy;
  const z1 = -point[0] * sy + point[2] * cy;
  const y2 = point[1] * cp - z1 * sp;
  const z2 = point[1] * sp + z1 * cp;
  return [x1, y2, z2];
}

export function SkinViewer({
  skinPath,
  model,
  height = 420,
}: {
  skinPath: string | null;
  model: string;
  height?: number;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [image, setImage] = useState<HTMLImageElement | null>(null);
  const [yaw, setYaw] = useState(-0.55);
  const [pitch, setPitch] = useState(0.12);
  const [zoom, setZoom] = useState(1);
  const drag = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    const url = assetUrl(skinPath ?? undefined);
    if (!url) {
      setImage(null);
      return;
    }
    const element = new Image();
    element.onload = () => setImage(element);
    element.onerror = () => setImage(null);
    element.src = url;
    return () => {
      element.onload = null;
      element.onerror = null;
    };
  }, [skinPath]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const context = canvas.getContext("2d");
    if (!context) return;

    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const width = canvas.clientWidth || 320;
    canvas.width = Math.floor(width * ratio);
    canvas.height = Math.floor(height * ratio);
    const cssHeight = height;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, cssHeight);
    context.imageSmoothingEnabled = false;

    const scale = ((cssHeight * 0.7) / 34) * zoom;
    const centerX = width / 2;
    const centerY = cssHeight / 2 + cssHeight * 0.02;

    const project = (point: Vec3): Point => {
      const rotated = rotate(point, yaw, pitch);
      return [centerX + rotated[0] * scale, centerY - (rotated[1] - 14) * scale];
    };

    // Soft ground shadow.
    const shadow = context.createRadialGradient(centerX, centerY + 15.5 * scale, 1, centerX, centerY + 15.5 * scale, 14 * scale);
    shadow.addColorStop(0, "rgba(0,0,0,0.5)");
    shadow.addColorStop(1, "rgba(0,0,0,0)");
    context.fillStyle = shadow;
    context.beginPath();
    context.ellipse(centerX, centerY + 15.5 * scale, 13 * scale, 3.2 * scale, 0, 0, Math.PI * 2);
    context.fill();

    const legacy = image ? image.height <= 32 : false;
    const parts = buildParts(model, legacy);

    interface Drawable {
      depth: number;
      vertices: Point[];
      uv: UvRect;
      overlay: boolean;
      tint: string;
    }

    const drawables: Drawable[] = [];
    for (const part of parts) {
      for (const overlay of [false, true]) {
        if (overlay && !part.overlay) continue;
        for (const face of facesFor(part, overlay)) {
          const rotatedNormal = rotate(face.normal, yaw, pitch);
          if (rotatedNormal[2] <= 0.02) continue;
          const projected = face.vertices.map(project);
          const depth =
            face.vertices.reduce((total, vertex) => total + rotate(vertex, yaw, pitch)[2], 0) /
            face.vertices.length;
          drawables.push({
            depth,
            vertices: projected,
            uv: face.uv,
            overlay,
            tint: part.id,
          });
        }
      }
    }

    drawables.sort((a, b) => a.depth - b.depth);

    const fallbackColors: Record<string, string> = {
      head: "#8b6f7a",
      body: "#5e4a58",
      rightArm: "#7a5f6b",
      leftArm: "#7a5f6b",
      rightLeg: "#4c3c48",
      leftLeg: "#4c3c48",
    };

    for (const drawable of drawables) {
      const [p0, p1, p2, p3] = drawable.vertices;
      if (!image) {
        context.beginPath();
        context.moveTo(p0[0], p0[1]);
        context.lineTo(p1[0], p1[1]);
        context.lineTo(p2[0], p2[1]);
        context.lineTo(p3[0], p3[1]);
        context.closePath();
        context.fillStyle = fallbackColors[drawable.tint] ?? "#6a5560";
        context.globalAlpha = drawable.overlay ? 0.25 : 1;
        context.fill();
        context.globalAlpha = 1;
        context.strokeStyle = "rgba(232,225,238,0.16)";
        context.lineWidth = 0.6;
        context.stroke();
        continue;
      }

      const [u, v, w, h] = drawable.uv;
      const t0: Point = [u, v];
      const t1: Point = [u + w, v];
      const t3: Point = [u, v + h];
      const det = (t1[0] - t0[0]) * (t3[1] - t0[1]) - (t3[0] - t0[0]) * (t1[1] - t0[1]);
      if (Math.abs(det) < 1e-6) continue;

      const du1 = t1[0] - t0[0];
      const dv1 = t1[1] - t0[1];
      const du2 = t3[0] - t0[0];
      const dv2 = t3[1] - t0[1];
      const dx1 = p1[0] - p0[0];
      const dy1 = p1[1] - p0[1];
      const dx2 = p3[0] - p0[0];
      const dy2 = p3[1] - p0[1];

      const a = (dx1 * dv2 - dx2 * dv1) / det;
      const c = (du1 * dx2 - du2 * dx1) / det;
      const b = (dy1 * dv2 - dy2 * dv1) / det;
      const d = (du1 * dy2 - du2 * dy1) / det;
      const e = p0[0] - a * t0[0] - c * t0[1];
      const f = p0[1] - b * t0[0] - d * t0[1];

      context.save();
      context.beginPath();
      context.moveTo(p0[0], p0[1]);
      context.lineTo(p1[0], p1[1]);
      context.lineTo(p2[0], p2[1]);
      context.lineTo(p3[0], p3[1]);
      context.closePath();
      context.clip();
      context.setTransform(ratio * a, ratio * b, ratio * c, ratio * d, ratio * e, ratio * f);
      context.drawImage(image, 0, 0);
      context.restore();
    }

    // A faint rim light so the model reads against the dark stage.
    context.strokeStyle = "rgba(201,69,95,0.12)";
    context.lineWidth = 1;
    context.strokeRect(0.5, 0.5, width - 1, cssHeight - 1);
  }, [image, yaw, pitch, zoom, model, height]);

  return (
    <canvas
      ref={canvasRef}
      style={{ width: "100%", height }}
      onPointerDown={(event) => {
        drag.current = { x: event.clientX, y: event.clientY };
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={(event) => {
        if (!drag.current) return;
        const dx = event.clientX - drag.current.x;
        const dy = event.clientY - drag.current.y;
        drag.current = { x: event.clientX, y: event.clientY };
        setYaw((current) => current + dx * 0.011);
        setPitch((current) => Math.max(-0.85, Math.min(0.85, current + dy * 0.008)));
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onWheel={(event) => {
        event.preventDefault();
        setZoom((current) => Math.max(0.6, Math.min(1.8, current - event.deltaY * 0.0012)));
      }}
      onDoubleClick={() => {
        setYaw(-0.55);
        setPitch(0.12);
        setZoom(1);
      }}
    />
  );
}

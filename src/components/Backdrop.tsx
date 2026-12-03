import { useEffect, useRef } from "react";
import { assetUrl } from "../lib/ipc";
import { useStore } from "../state/store";

function Embers({ intensity }: { intensity: number }) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const context = canvas.getContext("2d");
    if (!context) return;

    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    let width = 0;
    let height = 0;
    let frame = 0;

    const count = Math.round(26 + intensity * 40);
    const sparks = Array.from({ length: count }, () => ({
      x: Math.random(),
      y: Math.random(),
      radius: 0.6 + Math.random() * 1.8,
      speed: 0.00006 + Math.random() * 0.00022,
      drift: (Math.random() - 0.5) * 0.00012,
      alpha: 0.12 + Math.random() * 0.5,
      hue: Math.random() > 0.72 ? 12 : 340,
    }));

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      width = Math.max(1, Math.floor(rect.width));
      height = Math.max(1, Math.floor(rect.height));
      canvas.width = Math.floor(width * ratio);
      canvas.height = Math.floor(height * ratio);
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
    };

    const draw = () => {
      frame = window.requestAnimationFrame(draw);
      if (document.hidden) return;
      context.clearRect(0, 0, width, height);
      for (const spark of sparks) {
        spark.y -= spark.speed * (0.6 + intensity);
        spark.x += spark.drift;
        if (spark.y < -0.05) {
          spark.y = 1.05;
          spark.x = Math.random();
        }
        if (spark.x < -0.05) spark.x = 1.05;
        if (spark.x > 1.05) spark.x = -0.05;

        const x = spark.x * width;
        const y = spark.y * height;
        const gradient = context.createRadialGradient(x, y, 0, x, y, spark.radius * 4);
        gradient.addColorStop(0, `hsla(${spark.hue}, 62%, 78%, ${spark.alpha})`);
        gradient.addColorStop(1, "hsla(340, 62%, 60%, 0)");
        context.fillStyle = gradient;
        context.beginPath();
        context.arc(x, y, spark.radius * 4, 0, Math.PI * 2);
        context.fill();
      }
    };

    resize();
    draw();
    window.addEventListener("resize", resize);
    return () => {
      window.cancelAnimationFrame(frame);
      window.removeEventListener("resize", resize);
    };
  }, [intensity]);

  return <canvas ref={canvasRef} className="backdrop__embers" />;
}

export function Backdrop() {
  const { settings } = useStore();
  const background = settings?.appearance.background;
  const effects = settings?.appearance.effects;
  const reduced = settings?.reducedEffects ?? false;
  const animate = (effects?.animations ?? true) && !reduced;

  const src =
    background && background.kind !== "builtin" ? assetUrl(background.path ?? undefined) : undefined;

  const objectFit =
    background?.fit === "contain" ? "contain" : background?.fit === "fill" ? "fill" : "cover";

  return (
    <div className="backdrop" aria-hidden="true">
      {src && (
        <img
          className="backdrop__image"
          src={src}
          alt=""
          draggable={false}
          style={{
            objectFit: objectFit as "cover" | "contain" | "fill",
            transform: `scale(${background?.scale ?? 1})`,
            filter: background?.blur ? `blur(${background.blur}px)` : undefined,
          }}
        />
      )}
      <div
        className="backdrop__dim"
        style={{
          // The dim slider matters with or without an imported image: it decides
          // how far the background is pushed back behind the interface.
          opacity: Math.min(1, 0.35 + (background?.dim ?? 42) / 100),
        }}
      />
      {src && <div className="backdrop__scrim" />}
      {effects?.fog && animate && <div className="backdrop__fog" />}
      {effects?.particles && animate && <Embers intensity={effects.intensity} />}
      <div className="backdrop__vignette" />
    </div>
  );
}

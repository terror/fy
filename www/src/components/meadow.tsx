import { Field, type Problem } from 'fy-wasm';
import { useEffect, useEffectEvent, useRef } from 'react';

import { chime } from '../lib/chime';
import { letters } from '../lib/letters';
import { useWasm } from '../lib/wasm';

const HEIGHT = 100;
const STRIDE = 4;

type Props = {
  flying: boolean;
  onProblems: (problems: Problem[]) => void;
  sound: boolean;
  source: string;
};

type Blade = { bend: number; height: number; x: number };

const blades = (width: number): Blade[] =>
  Array.from({ length: Math.ceil(width / 7) }, (_, index) => ({
    bend: Math.sin(index * 12.9) * 14,
    height: 26 + Math.abs(Math.sin(index * 78.2)) * 70,
    x: index * 7 + Math.sin(index * 37.7) * 5,
  }));

function grass(
  context: CanvasRenderingContext2D,
  field: Blade[],
  height: number,
  time: number
) {
  context.fillStyle = '#10132b';
  context.beginPath();

  for (const { bend, height: tall, x } of field) {
    const sway = bend + Math.sin(time * 0.9 + x * 0.012) * 7;

    context.moveTo(x - 4, height);
    context.quadraticCurveTo(x, height - tall * 0.6, x + sway, height - tall);
    context.quadraticCurveTo(x + 4, height - tall * 0.5, x + 5, height);
  }

  context.fill();
}

function firefly(
  context: CanvasRenderingContext2D,
  x: number,
  y: number,
  glow: number,
  flap: number
) {
  if (glow > 0.03) {
    const radius = 10 + glow * 34;
    const light = context.createRadialGradient(x, y, 0, x, y, radius);

    light.addColorStop(0, `rgba(255, 224, 120, ${0.75 * glow})`);
    light.addColorStop(1, 'rgba(255, 210, 87, 0)');
    context.fillStyle = light;
    context.fillRect(x - radius, y - radius, radius * 2, radius * 2);
  }

  context.strokeStyle = '#2a1236';
  context.lineWidth = 2;
  context.lineCap = 'round';
  context.beginPath();
  context.ellipse(x - 2.5, y, 3 + flap * 3, 7, 0, Math.PI * 0.6, Math.PI * 1.4);
  context.stroke();
  context.beginPath();
  context.ellipse(
    x + 2.5,
    y,
    3 + flap * 3,
    7,
    0,
    -Math.PI * 0.4,
    Math.PI * 0.4
  );
  context.stroke();

  context.fillStyle = glow > 0.2 ? '#fff3b8' : '#6b4a35';
  context.beginPath();
  context.arc(x, y, 2.6, 0, Math.PI * 2);
  context.fill();
}

export function Meadow({ flying, onProblems, sound, source }: Props) {
  const ready = useWasm();
  const canvas = useRef<HTMLCanvasElement>(null);
  const field = useRef<Field>(null);

  const report = useEffectEvent(onProblems);
  const audible = useEffectEvent(() => sound);
  const awake = useEffectEvent(() => flying);

  useEffect(() => {
    if (!ready) return;

    const element = canvas.current!;
    const context = element.getContext('2d')!;
    const mouse = { x: 0, y: 0 };

    let frame = 0;
    let last = 0;
    let visible = true;
    let still = false;
    let width = 0;
    let height = 0;
    let grown: Blade[] = [];
    const lit: boolean[] = [];

    const measure = () => {
      const ratio = Math.min(window.devicePixelRatio, 2);

      still = false;
      width = element.clientWidth;
      height = element.clientHeight;
      element.width = width * ratio;
      element.height = height * ratio;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      grown = blades(width);
      field.current?.send_home(
        letters('(fy)', (width / height) * HEIGHT, HEIGHT)
      );
    };

    const units = () => (width / height) * HEIGHT;

    measure();

    const count = Math.round(Math.min(84, Math.max(36, width / 15)));
    const seed = Math.floor(Math.random() * 1e9);
    const bugs = new Field(count, units(), seed);

    bugs.send_home(letters('(fy)', units(), HEIGHT));
    mouse.x = units() * 0.4;
    mouse.y = HEIGHT * 0.5;
    field.current = bugs;

    const draw = (now: number) => {
      const time = now / 1000;
      const state = bugs.snapshot();
      const scale = height / HEIGHT;

      context.clearRect(0, 0, width, height);

      for (let index = 0; index < state.length; index += STRIDE) {
        const bug = index / STRIDE;
        const glow = state[index + 3];

        firefly(
          context,
          state[index] * scale,
          state[index + 1] * scale,
          glow,
          Math.abs(Math.sin(time * 18 + bug))
        );

        const bright = glow > 0.94;

        if (bright && !lit[bug] && audible()) chime(bug);

        lit[bug] = bright;
      }

      grass(context, grown, height, time);
    };

    const tick = (now: number) => {
      frame = requestAnimationFrame(tick);

      if (!visible) {
        last = now;
        return;
      }

      const elapsed = Math.min((now - last) / 1000, 1 / 30);

      last = now;

      if (awake()) {
        const { problems } = bugs.step(elapsed, units(), mouse.x, mouse.y);

        if (problems.length > 0) report(problems);
      }

      if (!awake() && still) return;

      still = !awake();
      draw(now);
    };

    const move = ({ clientX, clientY }: PointerEvent) => {
      const { left, top } = element.getBoundingClientRect();

      mouse.x = ((clientX - left) / height) * HEIGHT;
      mouse.y = ((clientY - top) / height) * HEIGHT;
    };

    const resize = new ResizeObserver(measure);
    const intersection = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
    });

    resize.observe(element);
    intersection.observe(element);
    window.addEventListener('pointermove', move);
    frame = requestAnimationFrame(tick);

    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
      intersection.disconnect();
      window.removeEventListener('pointermove', move);
      field.current = null;
      bugs.free();
    };
  }, [ready]);

  useEffect(() => {
    if (!ready) return;

    const timer = window.setTimeout(
      () => report(field.current!.load(source).problems),
      200
    );

    return () => window.clearTimeout(timer);
  }, [ready, source]);

  return (
    <canvas
      ref={canvas}
      aria-hidden='true'
      className='pointer-events-none absolute inset-0 h-full w-full'
    />
  );
}

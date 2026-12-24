type Point = [number, number];

const arc = (
  x: number,
  y: number,
  width: number,
  height: number,
  from: number,
  to: number,
  count: number
): Point[] =>
  Array.from({ length: count }, (_, index) => {
    const angle = (from + ((to - from) * index) / (count - 1)) * Math.PI;

    return [x + Math.cos(angle) * width, y + Math.sin(angle) * height];
  });

const line = (from: Point, to: Point, count: number): Point[] =>
  Array.from({ length: count }, (_, index) => {
    const step = index / (count - 1);

    return [
      from[0] + (to[0] - from[0]) * step,
      from[1] + (to[1] - from[1]) * step,
    ];
  });

const GLYPHS: Record<string, { points: Point[]; width: number }> = {
  '(': { points: arc(0.32, 0.5, 0.3, 0.62, 1.4, 0.6, 9), width: 0.42 },
  ')': { points: arc(0.1, 0.5, 0.3, 0.62, -0.4, 0.4, 9), width: 0.42 },
  f: {
    points: [
      ...arc(0.42, 0.2, 0.2, 0.18, 1.8, 1, 4),
      ...line([0.22, 0.32], [0.22, 0.95], 5),
      ...line([0.05, 0.45], [0.45, 0.45], 3),
    ],
    width: 0.62,
  },
  y: {
    points: [
      ...line([0.05, 0.4], [0.27, 0.9], 5),
      ...line([0.5, 0.4], [0.15, 1.2], 7),
    ],
    width: 0.6,
  },
};

export function letters(text: string, width: number, height: number) {
  const glyphs = [...text].map((letter) => GLYPHS[letter]);
  const total = glyphs.reduce((total, { width }) => total + width, 0);
  const wide = width > height;
  const size = Math.min(height * 0.26, (width * (wide ? 0.42 : 0.8)) / total);
  const top = height * (wide ? 0.58 : 0.82);

  let left = wide ? width * 0.06 : (width - total * size) / 2;

  return new Float64Array(
    glyphs.flatMap(({ points, width }) => {
      const start = left;

      left += width * size;

      return points.flatMap(([x, y]) => [start + x * size, top + y * size]);
    })
  );
}

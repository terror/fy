fn escape(cr, ci) {
  let x = 0.0;
  let y = 0.0;
  let n = 0;
  while n != 100 && x * x + y * y <= 4.0 {
    let next = x * x - y * y + cr;
    y = 2.0 * x * y + ci;
    x = next;
    n += 1;
  }
  n
}

fn run(size) {
  let total = 0;
  for y in 0..size {
    for x in 0..size {
      total += escape(3.0 * x / size - 2.0, 2.0 * y / size - 1.0);
    }
  }
  total
}

run(80)

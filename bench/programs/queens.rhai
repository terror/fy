fn safe(row, placed) {
  let distance = placed.len();
  for other in placed {
    if other == row || (other - row).abs() == distance { return false; }
    distance -= 1;
  }
  true
}

fn place(size, column, placed) {
  if column == size { return 1; }
  let total = 0;
  for row in 0..size {
    if safe(row, placed) { total += place(size, column + 1, placed + [row]); }
  }
  total
}

place(7, 0, [])

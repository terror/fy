fn grow(depth) {
  if depth == 0 { return (); }
  [grow(depth - 1), grow(depth - 1)]
}

fn count(tree) {
  if tree == () { return 1; }
  count(tree[0]) + count(tree[1])
}

fn run(times) {
  let kept = grow(15);
  let total = 0;
  for i in 0..times { total += count(grow(8)); }
  total + count(kept)
}

run(200)

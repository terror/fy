fn run(count) {
  let total = 0;
  let next = |step| { total += step; total };
  let last = 0;
  for i in 0..count { last = next.call(i); }
  last
}

run(300000)

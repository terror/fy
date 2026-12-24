fn run(count) {
  let list = [];
  let seed = 42;
  for i in 0..count {
    list.push(seed);
    seed = (seed * 1103515245 + 12345) % 2147483648;
  }
  list.sort();
  list[100]
}

run(10000)

fn run(count) {
  let list = [];
  for i in 0..count { list.push(i); }
  list
    .map(|x| x * x)
    .filter(|x| x % 3 == 1)
    .reduce(|a, b| a + b, 0)
}

run(50000)

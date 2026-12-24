fn run(count) {
  let i = 0;
  let sum = 0;
  while i != count {
    sum += i % 7;
    i += 1;
  }
  sum
}

run(1000000)

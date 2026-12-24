fn run(count) {
  let map = #{};
  for i in 0..count { map["key" + i] = i; }
  let total = 0;
  for i in 0..count { total += map["key" + i]; }
  total
}

run(2000)

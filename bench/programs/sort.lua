local function run(count)
  local list, seed = {}, 42
  for i = 1, count do
    list[i] = seed
    seed = (seed * 1103515245 + 12345) % 2147483648
  end
  table.sort(list)
  return list[101]
end

return run(10000)

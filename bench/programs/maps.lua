local function run(count)
  local map, total = {}, 0
  for i = 0, count - 1 do map["key" .. i] = i end
  for i = 0, count - 1 do total = total + map["key" .. i] end
  return total
end

return run(2000)

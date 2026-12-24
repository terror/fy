local function map(list, change)
  local out = {}
  for i = 1, #list do out[i] = change(list[i]) end
  return out
end

local function filter(list, keep)
  local out = {}
  for i = 1, #list do
    if keep(list[i]) then out[#out + 1] = list[i] end
  end
  return out
end

local function run(count)
  local list = {}
  for i = 0, count - 1 do list[i + 1] = i end
  local kept = filter(
    map(list, function(x) return x * x end),
    function(x) return x % 3 == 1 end
  )
  local total = 0
  for i = 1, #kept do total = total + kept[i] end
  return total
end

return run(50000)

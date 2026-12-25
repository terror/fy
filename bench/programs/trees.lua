local function grow(depth)
  if depth == 0 then return nil end
  return { grow(depth - 1), grow(depth - 1) }
end

local function count(tree)
  if tree == nil then return 1 end
  return count(tree[1]) + count(tree[2])
end

local function run(times)
  local kept, total = grow(15), 0
  for _ = 1, times do total = total + count(grow(8)) end
  return total + count(kept)
end

return run(200)

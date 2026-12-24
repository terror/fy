local function escape(cr, ci)
  local x, y, n = 0.0, 0.0, 0
  while n ~= 100 and x * x + y * y <= 4.0 do
    x, y = x * x - y * y + cr, 2.0 * x * y + ci
    n = n + 1
  end
  return n
end

local function run(size)
  local total = 0
  for y = 0, size - 1 do
    for x = 0, size - 1 do
      total = total + escape(3.0 * x / size - 2.0, 2.0 * y / size - 1.0)
    end
  end
  return total
end

return run(80)

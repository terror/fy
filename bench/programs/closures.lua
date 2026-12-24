local function counter()
  local count = 0
  return function(step)
    count = count + step
    return count
  end
end

local function run(count)
  local next, last = counter(), 0
  for i = 0, count - 1 do last = next(i) end
  return last
end

return run(300000)

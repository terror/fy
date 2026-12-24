local function run(count)
  local i, sum = 0, 0
  while i ~= count do
    sum = sum + i % 7
    i = i + 1
  end
  return sum
end

return run(1000000)

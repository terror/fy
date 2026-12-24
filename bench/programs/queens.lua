local function safe(row, distance, placed)
  while placed do
    if placed[1] == row or math.abs(placed[1] - row) == distance then
      return false
    end
    distance, placed = distance + 1, placed[2]
  end
  return true
end

local function place(size, column, placed)
  if column == size then return 1 end
  local total = 0
  for row = 0, size - 1 do
    if safe(row, 1, placed) then
      total = total + place(size, column + 1, { row, placed })
    end
  end
  return total
end

return place(7, 0, nil)

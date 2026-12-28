local function text(count)
  local words = {}
  for i = 0, count - 1 do words[i + 1] = "word" .. (i * i) % 97 end
  return table.concat(words, " ")
end

local function run(count)
  local counts, distinct = {}, 0
  for word in text(count):gmatch("[^ ]+") do
    if not counts[word] then distinct = distinct + 1 end
    counts[word] = (counts[word] or 0) + 1
  end
  return 1000 * distinct + counts["word4"]
end

return run(5000)

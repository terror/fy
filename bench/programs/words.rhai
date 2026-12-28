fn text(count) {
  let text = "";
  for i in 0..count {
    if i > 0 { text += " "; }
    text += "word" + (i * i) % 97;
  }
  text
}

fn run(count) {
  let counts = #{};
  for word in text(count).split(" ") {
    if word in counts { counts[word] += 1; } else { counts[word] = 1; }
  }
  1000 * counts.len() + counts["word4"]
}

run(5000)

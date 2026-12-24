(define (inline text)
  (define parts (split text "*"))
  (let loop (parts parts open? false html "")
    (match parts
      [part] => "{html}{part}"
      [part & rest] =>
        (loop rest (not open?) "{html}{part}{(if open? "</em>" "<em>")}"))))

(define (heading line)
  (let loop (level 0 rest line)
    (if (starts-with? rest "#")
      (loop (+ level 1) (slice rest 1 (length rest)))
      "<h{level}>{(inline (trim rest))}</h{level}>")))

(define (convert-line line)
  (cond
    (empty? line) => ""
    (starts-with? line "#") => (heading line)
    (starts-with? line "- ") =>
      "<li>{(inline (slice line 2 (length line)))}</li>"
    else => "<p>{(inline line)}</p>"))

(define document
  """
  # A *small* title

  Some *plain* text.
  - one
  - two
  """)

(for (line (split document "\n"))
  (print (convert-line line)))

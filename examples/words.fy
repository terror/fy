(define text
  """
  the quick brown fox jumps over the lazy dog
  the dog sleeps and the fox runs
  """)

(define (count-words text)
  (fold (words text) {}
    (fn (counts word)
      (put counts word (+ (get counts word 0) 1)))))

(define counts
  (-> (count-words text)
    entries
    (filter (fn ([_ count]) (> count 1)))
    (sort-by (fn ([_ count]) (- count)))))

(for ([word count] counts)
  (print "{word}: {count}"))

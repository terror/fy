(define (text count)
  (join (map (range 0 count) (fn (i) "word{(mod (* i i) 97)}")) " "))

(define (tally words)
  (fold words {} (fn (counts word)
    (put counts word (+ (get counts word 0) 1)))))

(define (run count)
  (define counts (tally (split (text count) " ")))

  (+ (* 1000 (length counts)) (get counts "word4")))

(run 5000)

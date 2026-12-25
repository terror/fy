(define (grow depth)
  (if (= depth 0)
    nil
    [(grow (- depth 1)) (grow (- depth 1))]))

(define (count tree)
  (if (= tree nil)
    1
    (+ (count (first tree)) (count (first (rest tree))))))

(define (run times)
  (define kept (grow 15))

  (let loop (i 0 total 0)
    (if (= i times)
      (+ total (count kept))
      (loop (+ i 1) (+ total (count (grow 8)))))))

(run 200)

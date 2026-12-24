(define (run count)
  (let loop ((i 0) (sum 0))
    (if (= i count) sum (loop (+ i 1) (+ sum (modulo i 7))))))

(run 1000000)

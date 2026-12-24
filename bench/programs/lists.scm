(define (run count)
  (foldl + 0
    (filter (lambda (x) (= (modulo x 3) 1))
      (map (lambda (x) (* x x)) (range 0 count)))))

(run 50000)

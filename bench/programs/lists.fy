(define (run count)
  (-> (range 0 count)
    (map (fn (x) (* x x)))
    (filter (fn (x) (= (mod x 3) 1)))
    (fold 0 (fn (a b) (+ a b)))))

(run 50000)

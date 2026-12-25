(define (grow depth)
  (if (= depth 0)
      #f
      (list (grow (- depth 1)) (grow (- depth 1)))))

(define (count tree)
  (if tree
      (+ (count (first tree)) (count (second tree)))
      1))

(define (run times)
  (define kept (grow 15))
  (let loop ((i 0) (total 0))
    (if (= i times)
        (+ total (count kept))
        (loop (+ i 1) (+ total (count (grow 8)))))))

(run 200)

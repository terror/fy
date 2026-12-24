(define (escape cr ci)
  (let loop ((x 0.0) (y 0.0) (n 0))
    (if (or (= n 100) (> (+ (* x x) (* y y)) 4.0))
        n
        (loop (+ (- (* x x) (* y y)) cr) (+ (* 2.0 x y) ci) (+ n 1)))))

(define (run size)
  (let loop ((x 0) (y 0) (total 0))
    (cond
      [(= y size) total]
      [(= x size) (loop 0 (+ y 1) total)]
      [else
       (loop (+ x 1) y
             (+ total
                (escape (- (/ (* 3.0 x) size) 2.0)
                        (- (/ (* 2.0 y) size) 1.0))))])))

(run 80)

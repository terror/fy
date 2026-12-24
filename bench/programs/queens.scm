(define (safe? row distance placed)
  (if (null? placed)
      #t
      (and (not (= (car placed) row))
           (not (= (abs (- (car placed) row)) distance))
           (safe? row (+ distance 1) (cdr placed)))))

(define (place size column placed)
  (if (= column size)
      1
      (let loop ((row 0) (total 0))
        (if (= row size)
            total
            (loop (+ row 1)
                  (if (safe? row 1 placed)
                      (+ total (place size (+ column 1) (cons row placed)))
                      total))))))

(place 7 0 '())

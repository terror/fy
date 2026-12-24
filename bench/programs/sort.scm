(define (numbers count)
  (let loop ((i 0) (seed 42) (list '()))
    (if (= i count)
        list
        (loop (+ i 1)
              (modulo (+ (* seed 1103515245) 12345) 2147483648)
              (cons seed list)))))

(define (run count)
  (list-ref (sort (numbers count) <) 100))

(run 10000)

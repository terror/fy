(define (key i) (string-append "key" (number->string i)))

(define (fill count)
  (let loop ((i 0) (map (hash)))
    (if (= i count) map (loop (+ i 1) (hash-insert map (key i) i)))))

(define (run count)
  (define map (fill count))
  (let loop ((i 0) (total 0))
    (if (= i count)
        total
        (loop (+ i 1) (+ total (hash-ref map (key i)))))))

(run 2000)

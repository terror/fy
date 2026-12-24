(define (fill count)
  (let loop (i 0 map {})
    (if (= i count)
      map
      (loop (+ i 1) (put map "key{i}" i)))))

(define (run count)
  (define map (fill count))

  (let loop (i 0 total 0)
    (if (= i count)
      total
      (loop (+ i 1) (+ total (get map "key{i}"))))))

(run 2000)

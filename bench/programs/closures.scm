(define (counter)
  (define count 0)
  (lambda (step)
    (set! count (+ count step))
    count))

(define (run count)
  (define next (counter))
  (let loop ((i 0) (last 0))
    (if (= i count) last (loop (+ i 1) (next i)))))

(run 300000)

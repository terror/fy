(define (text count)
  (string-join
    (map (lambda (i) (string-append "word" (number->string (modulo (* i i) 97))))
         (range 0 count))
    " "))

(define (tally words)
  (let loop ((words words) (counts (hash)))
    (if (null? words)
        counts
        (let ((word (car words)))
          (loop (cdr words)
                (hash-insert counts word
                  (+ (if (hash-contains? counts word) (hash-ref counts word) 0) 1)))))))

(define (run count)
  (define counts (tally (split-many (text count) " ")))
  (+ (* 1000 (hash-length counts)) (hash-ref counts "word4")))

(run 5000)

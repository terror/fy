(export float integer pick seed shuffle)

; a number from 0 up to 1, without 1
(define (float)
  (next-float))

; a whole number from `start`, without `end`
(define (integer start end)
  (+ start (next-below (- end start))))

; an item of a list
(define (pick list)
  (get list (integer 0 (length list))))

; makes the numbers that follow the same every time
(define (seed number)
  (set-seed number))

; the items of a list in another order
(define (shuffle list)
  (sort-by list
    (fn (_) (float))))

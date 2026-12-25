(struct Error message)

(define (append & lists)
  (fold lists [] (fn (all list) [& all & list])))

(define (any? list matches?)
  (match list
    [] => false
    [first & rest] => (if (matches? first) true (any? rest matches?))))

(define (all? list matches?)
  (match list
    [] => true
    [first & rest] => (if (matches? first) (all? rest matches?) false)))

(define (drop list count)
  (match list
    [] => []
    [_ & rest] => (if (<= count 0) list (drop rest (- count 1)))))

(define (filter list keep?)
  (reverse
    (fold list []
      (fn (kept item) (if (keep? item) (cons item kept) kept)))))

(define (find list matches?)
  (match list
    [] => nil
    [first & rest] => (if (matches? first) first (find rest matches?))))

(define (fold list total combine)
  (match list
    [] => total
    [first & rest] => (fold rest (combine total first) combine)))

(define (map list change)
  (reverse (fold list [] (fn (changed item) (cons (change item) changed)))))

(define (max first & rest)
  (fold rest first (fn (a b) (if (> b a) b a))))

(define (min first & rest)
  (fold rest first (fn (a b) (if (< b a) b a))))

(define (range start end)
  (let (start (div start 1))
    (let loop (n (div end 1) list [])
      (if (<= n start) list (loop (- n 1) (cons (- n 1) list))))))

(define (sort list)
  (sort-items list list))

(define (sort-by list key)
  (sort-items (map list key) list))

(define (take list count)
  (let loop (list list count count taken [])
    (match list
      [] => (reverse taken)
      [first & rest] =>
        (if (<= count 0)
          (reverse taken)
          (loop rest (- count 1) (cons first taken))))))

(define (zip a b)
  (let loop (a a b b pairs [])
    (match a
      [] => (match b [& _] => (reverse pairs))
      [x & xs] =>
        (match b
          [] => (reverse pairs)
          [y & ys] => (loop xs ys (cons [x y] pairs))))))

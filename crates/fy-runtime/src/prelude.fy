(struct Error message)

(define (append & lists)
  (fold lists [] (fn (all list) [& all & list])))

(define (any? list matches?)
  (match list
    [] => false
    [first & rest] => (or (matches? first) (any? rest matches?))))

(define (all? list matches?)
  (match list
    [] => true
    [first & rest] => (and (matches? first) (all? rest matches?))))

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
  (let loop (n end list [])
    (if (<= n start) list (loop (- n 1) (cons (- n 1) list)))))

(define (reverse list)
  (fold list [] (fn (reversed item) (cons item reversed))))

(define (sort list)
  (sort-by list (fn (item) item)))

(define (sort-by list key)
  (define (merge left right merged)
    (match [left right]
      [[] right] => (append (reverse merged) right)
      [left []] => (append (reverse merged) left)
      [[a & as] [b & bs]] =>
        (if (< (first b) (first a))
          (merge left bs (cons b merged))
          (merge as right (cons a merged)))))
  (define (sort-pairs pairs count)
    (if (< count 2)
      pairs
      (let (half (div count 2))
        (merge
          (sort-pairs (take pairs half) half)
          (sort-pairs (drop pairs half) (- count half))
          []))))
  (map
    (sort-pairs (map list (fn (item) [(key item) item])) (length list))
    (fn ([_ item]) item)))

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
    (match [a b]
      [[x & xs] [y & ys]] => (loop xs ys (cons [x y] pairs))
      _ => (reverse pairs))))

(export add difference from intersection subset? union)

; a set with more items
(define (add set & items)
  (fold items set
    (fn (set item) (put set item true))))

; the items of `a` that aren't in `b`
(define (difference a b)
  (from
    (filter (keys a)
      (fn (item) (not (contains? b item))))))

; a set with the items of a list
(define (from list)
  (add {} & list))

; the items that are in both
(define (intersection a b)
  (from
    (filter (keys a)
      (fn (item) (contains? b item)))))

; whether every item of `a` is in `b`
(define (subset? a b)
  (all? (keys a)
    (fn (item) (contains? b item))))

; the items that are in any of them
(define (union & sets)
  (fold sets {}
    (fn (a b) {& a & b})))

(export Array at empty from last length pop push replace slice to-list update)

(struct Array items count)

(define (check array index)
  (unless (and (integer? index) (>= index 0) (< index array.count))
    (error "position {index} is outside of {array.count} items")))

; an array without items
(define empty (Array {} 0))

; the item at a position, starting from 0
(define (at array index)
  (check array index)
  (get array.items index))

; an array with the items of a list
(define (from list)
  (fold list empty push))

; the last item
(define (last array)
  (at array (- array.count 1)))

; how many items there are
(define (length array)
  array.count)

; a copy without the last item
(define (pop array)
  (define index (- array.count 1))
  (check array index)
  (Array (remove array.items index) index))

; a copy with one more item at the end
(define (push array item)
  (Array (put array.items array.count item) (+ array.count 1)))

; a copy with another item at a position
(define (replace array index item)
  (check array index)
  (with array items: (put array.items index item)))

; the items from `start`, without `end`
(define (slice array start end)
  (from
    (map (range start end)
      (fn (index) (at array index)))))

; the items as a list
(define (to-list array)
  (map (range 0 array.count)
    (fn (index) (get array.items index))))

; a copy where `change` was called on the item at a position
(define (update array index change)
  (replace array index (change (at array index))))

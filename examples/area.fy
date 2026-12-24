(struct Circle radius)
(struct Rect width height)
(struct Square side)

(define pi 3.14159)

(define (area shape)
  (match shape
    (Circle r) => (* pi r r)
    (Rect w h) => (* w h)
    (Square side:) => (* side side)))

(define shapes [(Circle 1) (Rect 3 4) (Rect height: 2 width: 5) (Square 6)])

(for (shape shapes)
  (print (area shape)))

(print (with (Rect 3 4) width: 10))

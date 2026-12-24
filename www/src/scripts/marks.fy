(struct Order drink size: "small")

(define menu {tea: 2 coffee: 3})

(define (price order extras: 0)
  (+ (get menu order.drink) extras))

(define (serve customer & orders)
  (match orders
    [] => "nothing for {customer}"
    [order] => "one {order.drink} for {customer}"
    _ => "{(length orders)} drinks for {customer}"))

(print (serve "Ada" (Order "tea") (Order "coffee")))
(print (price (Order "tea") extras: 1))

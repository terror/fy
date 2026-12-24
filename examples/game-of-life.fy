(define start
  ["...................."
   "...................."
   "...................."
   "...................."
   "...................."
   ".......#..#........."
   ".......##..#........"
   ".......#.##........."
   ".......#...##......."
   "...................."
   "...................."
   "...................."
   "...................."
   "...................."])

(define offsets [[-1 -1] [0 -1] [1 -1] [-1 0] [1 0] [-1 1] [0 1] [1 1]])

(define (parse rows)
  (map rows (fn (row) (map (characters row) (fn (cell) (= cell "#"))))))

(define (alive? world x y)
  (define row (get world (mod y (length world))))
  (get row (mod x (length row))))

(define (neighbors world x y)
  (length
    (filter offsets (fn ([dx dy]) (alive? world (+ x dx) (+ y dy))))))

(define (evolve alive neighbors)
  (match [alive neighbors]
    [true 2] => true
    [_ 3] => true
    _ => false))

(define (step world)
  (map (range 0 (length world))
    (fn (y)
      (map (range 0 (length (first world)))
        (fn (x) (evolve (alive? world x y) (neighbors world x y)))))))

(define (show world)
  (for (row world)
    (print (join (map row (fn (alive) (if alive "#" "."))) " "))))

(let loop (world (parse start) generation 0)
  (clear)
  (print "generation {generation}")
  (show world)
  (sleep 0.1)
  (loop (step world) (+ generation 1)))

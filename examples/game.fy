(struct Entity name x speed health: 10)

(define (move entity elapsed)
  (with entity x: (+ entity.x (* entity.speed elapsed))))

(define (hurt entity)
  (if (> entity.x 10)
    (with entity health: (- entity.health 4))
    entity))

(define (tick entities elapsed)
  (-> entities
    (map (fn (entity) (-> entity (move elapsed) hurt)))
    (filter (fn (entity) (> entity.health 0)))))

(define (simulate entities ticks)
  (let loop (entities entities remaining ticks)
    (if (= remaining 0)
      entities
      (loop (tick entities 1) (- remaining 1)))))

(define survivors
  (simulate
    [(Entity "ann" 0 1) (Entity "bob" 0 4) (Entity "cat" 5 2 health: 20)]
    6))

(for (entity survivors)
  (print "{entity.name} is at {entity.x} with {entity.health} health"))

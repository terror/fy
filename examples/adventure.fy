(define rooms
  {hall: {description: "a dusty hall" exits: {north: "library"}}
   library: {description: "a quiet library" exits: {south: "hall"}}})

(define (describe state)
  (print "You are in {(get rooms state.room).description}."))

(define (step state command)
  (match (words command)
    ["go" direction] =>
      (match (get (get rooms state.room).exits direction nil)
        nil =>
          (begin
            (print "You can't go {direction}.")
            state)
        room => (with state room: room moves: (+ state.moves 1)))
    ["take" & things] => (with state bag: [& state.bag & things])
    ["look"] =>
      (begin
        (describe state)
        state)
    _ =>
      (begin
        (print "You don't know how to \"{command}\".")
        state)))

(define commands ["look" "go north" "take lamp book" "go north" "look" "dance"])

(define state (fold commands {room: "hall" bag: [] moves: 0} step))

(print "You made {state.moves} move and carry {(join state.bag " and ")}.")

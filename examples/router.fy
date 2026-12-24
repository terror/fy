(define users {1: {name: "ann"} 2: {name: "bob"}})

(define (respond status body)
  {status: status body: body headers: {"content-type": "text/plain"}})

(define (handle request)
  (match [request.method & (split request.path "/")]
    ["GET" "" ""] => (respond 200 "try {request.host}/users/\{id}")
    ["GET" "" "users" id] =>
      (match (get users (parse-number id) nil)
        nil => (respond 404 "no user {id}")
        {name:} => (respond 200 name))
    [_ "" "users" & _] => (respond 405 "method not allowed")
    _ => (respond 404 "not found")))

(define (request method path)
  {method: method path: path host: "example.com"})

(for ([method path] [["GET" "/"]
                     ["GET" "/users/2"]
                     ["GET" "/users/3"]
                     ["POST" "/users/2"]
                     ["GET" "/missing"]])
  (define {status: body:} (handle (request method path)))
  (print method path status body))

(struct Node key value left right)

(define (insert tree key value)
  (match tree
    nil => (Node key value nil nil)
    (Node key: k) =>
      (cond
        (< key k) => (with tree left: (insert tree.left key value))
        (> key k) => (with tree right: (insert tree.right key value))
        else => (with tree value: value))))

(define (fold-tree tree total f)
  (match tree
    nil => total
    (Node key value left right) =>
      (-> (fold-tree left total f)
        (f key value)
        ((fn (total) (fold-tree right total f))))))

(define tree
  (fold [[5 "five"] [2 "two"] [8 "eight"] [1 "one"] [2 "deux"]] nil
    (fn (tree [key value])
      (insert tree key value))))

(print (fold-tree tree 0 (fn (total key _) (+ total key))))

(print
  (fold-tree tree ""
    (fn (text key value) "{text}{key}={value} ")))

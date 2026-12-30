(module
  (func (export "square") (param i32) (result i32)
    (i32.mul (local.get 0) (local.get 0)))
  (func (export "cube") (param i32) (result i32)
    (i32.mul (local.get 0) (call 0 (local.get 0))))
)

(module
  (import "base" "circle" (func $circle (param i32 i32 i32 i32) (result i64)))
  (func (export "main") (result i32) (local $i i32) (local $x i32)
    (loop $draw
      (local.set $x (i32.sub (local.get $i) (i32.const 10)))
      (drop (call $circle
        (i32.mul (local.get $x) (i32.const 40))
        (i32.sub (i32.mul (i32.mul (local.get $x) (local.get $x)) (i32.const 3)) (i32.const 150))
        (i32.const 16) (i32.const 0x48dec1)))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br_if $draw (i32.lt_s (local.get $i) (i32.const 21))))
    (local.get $i)))

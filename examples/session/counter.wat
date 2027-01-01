(module
  (global $n (mut i32) (i32.const 0))
  (func (export "sample") (param i32 f32) (result f32)
    global.get $n
    i32.const 1
    i32.add
    global.set $n
    global.get $n
    f32.convert_i32_s
    local.get 1
    f32.add))

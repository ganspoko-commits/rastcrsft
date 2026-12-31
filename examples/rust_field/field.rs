#[no_mangle]
pub extern "C" fn sample(index:i32, distance:f32)->f32 {
    distance + ((index/26)%3 - 1) as f32 * 0.08
}

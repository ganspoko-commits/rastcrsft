// Каскад. В режиме «Сцена 2D» нажмите «Пуск».
gravity(0.0, -9.81);

fn platform(x, y, width, tilt) {
    let id = rectangle(x, y, width, 0.32, tilt, 0x43d3c3);
    fixed_body(id);
    material(id, 0.45, 0.35);
}

platform(-3.2, 1.2, 9.0, -0.19);
platform(3.2, -1.3, 9.0, 0.18);
platform(0.0, -4.7, 18.0, 0.0);
for side in [-8.9, 8.9] {
    let wall = rectangle(side, 0.0, 0.3, 10.0, 0.0, 0x6799cd);
    fixed_body(wall);
}
for i in 0..8 {
    let ball = circle(-7.0 + i.to_float() * 0.94, 3.8, 0.0, 0.0, 0.38, 0xff9243);
    dynamic_body(ball);
    material(ball, 0.35, 0.52);
}
let block = rectangle(4.0, 3.2, 1.2, 1.2, 0.42, 0xb69bff);
dynamic_body(block);
impulse(block, -0.8, 0.0);
print("Каскад • 9 подвижных тел");

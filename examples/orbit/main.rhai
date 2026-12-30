// Коснитесь сцены в режиме «Ввод: игра».
let path = "assets/orbit.png";
let pilot = circle(0.0,0.0,0.0,0.0,1.8,0xffffff);
dynamic_body(pilot);
sprite(pilot,path);
animate(pilot,4,2,0,8,12.0);
sprite_layer(pilot,2);
let target_x = 0.0;
let target_y = 0.0;
for i in 0..5 {
    let moon = circle(i.to_float()*4.0-8.0, -2.6, 0.0, 0.0, 0.72, 0xffffff);
    sprite(moon,path);
    animate(moon,4,2,0,8,3.0+i.to_float());
    sprite_layer(moon,-1);
}
fn update(dt) {
    if pointer_pressed() || pointer_down() {
        target_x=pointer_x();
        target_y=pointer_y();
    }
    velocity(pilot, (target_x-position(pilot))*4.0, (target_y-position_y(pilot))*4.0);
}

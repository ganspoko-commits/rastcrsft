// В окне «Сцена 2D» переключите ввод на игру и нажмите «Пуск».
let player = circle(0.0, 0.0, 0.0, 0.0, 0.55, 0x50e4ba);
dynamic_body(player);
let target_x = 0.0;
let target_y = 0.0;

fn update(dt) {
    if pointer_pressed() || pointer_down() {
        target_x = pointer_x();
        target_y = pointer_y();
    }
    let dx = target_x - position(player);
    let dy = target_y - position_y(player);
    velocity(player, dx * 5.0, dy * 5.0);
}

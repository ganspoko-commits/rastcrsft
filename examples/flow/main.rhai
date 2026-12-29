// Два встречных потока. Нажмите «Сцена 2D», затем «Пуск».
for row in 0..7 {
    let y = (row.to_float() - 3.0) * 0.9;
    let direction = if row % 2 == 0 { 1.0 } else { -1.0 };
    let color = if direction > 0.0 { 0x43e8bd } else { 0xff9659 };
    for column in 0..15 {
        let x = (column.to_float() - 7.0) * 1.4;
        let speed = direction * (0.4 + y.abs() * 0.25);
        circle(x, y, speed, 0.0, 0.16 + column.to_float() * 0.012, color);
    }
}
print("105 объектов");

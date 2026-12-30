base.gravity(0, -9.81);
const floor = base.circle(0, -12, 0, 0, 10, 0x4478a2);
base.physics(floor, false);
for (let i = 0; i < 13; i++) {
    const x = (i - 6) * 0.54;
    const ball = base.circle(x, 2 + Math.cos(x), 0, 0, 0.23, i % 2 ? 0xfeb74b : 0x3bdcb1);
    base.physics(ball, true);
}
base.step(0.9);
console.log("Шаров", 13);

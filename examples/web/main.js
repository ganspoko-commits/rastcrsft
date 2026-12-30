const canvas = document.querySelector("canvas");
const ctx = canvas.getContext("2d");
const range = document.querySelector("input");
const pause = document.querySelector("button");
let running = true, phase = 0, last = 0;

function draw() {
  const scale = Math.min(canvas.width, canvas.height) * 0.46;
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.save();
  ctx.translate(canvas.width / 2, canvas.height / 2);
  ctx.scale(scale, scale);
  ctx.lineWidth = 1.6 * devicePixelRatio / scale;
  for (let layer = 0; layer < 9; layer++) {
    ctx.strokeStyle = `hsla(${166 + layer * 8}, 85%, 73%, ${1 - layer / 11})`;
    ctx.beginPath();
    for (let i = 0; i <= 1080; i++) {
      const t = i * Math.PI / 540;
      const a = t * Number(range.value) + phase - layer * 0.12;
      ctx.lineTo(0.61 * Math.cos(t) + 0.36 * Math.cos(a),
                 0.61 * Math.sin(t) - 0.36 * Math.sin(a));
    }
    ctx.stroke();
  }
  ctx.restore();
}
function frame(time) {
  if (!running) return;
  phase += Math.min(50, time - last) * 0.0007;
  last = time;
  draw();
  requestAnimationFrame(frame);
}
pause.onclick = () => {
  running = !running;
  pause.textContent = running ? "Пауза" : "Продолжить";
  if (running) requestAnimationFrame(frame);
};
range.oninput = () => {
  document.querySelector("output").value = range.value;
  draw();
};
new ResizeObserver(() => {
  canvas.width = canvas.clientWidth * devicePixelRatio;
  canvas.height = canvas.clientHeight * devicePixelRatio;
  draw();
}).observe(canvas);
console.log("Орбиты • Canvas 2D");
requestAnimationFrame(frame);

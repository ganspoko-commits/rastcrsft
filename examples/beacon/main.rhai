// Маяк • координаты Y вверх. Коснитесь экрана в режиме «Ввод: игра».
fn part(kind, color, x, y, z, width, height, depth) {
    let id = shape3d(kind, color);
    move3d(id, x, y, z);
    scale3d(id, width, height, depth);
    id
}
light3d(-4.0, 7.0, 3.0, 0.26);
camera3d(7.0, 5.0, 10.0, 0.0, 0.4, 0.0, 43.0);
part("cylinder",0x17304a,0.0,-1.7,0.0,7.8,0.48,7.8);
part("cylinder",0x27cac4,0.0,-1.44,0.0,7.5,0.08,7.5);
part("cylinder",0x10213a,0.0,-1.3,0.0,7.3,0.24,7.3);
part("cylinder",0x315074,0.0,-0.97,0.0,3.8,0.44,3.8);
part("cone",0x12bdb7,0.0,-0.17,0.0,3.5,1.2,3.5);
let core = part("sphere",0xff9435,0.0,1.1,0.0,1.65,1.65,1.65);
let satellites = [];
for i in 0..12 {
    let a = i.to_float() * 0.523598775598;
    let x = cos(a)*3.2;
    let z = sin(a)*3.2;
    let post = part("box",0x6593af,x,-0.78,z,0.36,0.8,0.36);
    rotate3d(post,0.0,-a,0.0);
    part("sphere",0x43fbed,x,-0.28,z,0.25,0.25,0.25);
    satellites.push(part("box",0x52eee5,x,0.75,z,0.41,0.41,0.41));
}
// Произвольная сетка из восьми граней.
let needle = mesh3d([
    0.0,0.64,0.0, 0.0,0.0,0.42, 0.42,0.0,0.0,
    0.0,0.64,0.0, 0.42,0.0,0.0, 0.0,0.0,-0.42,
    0.0,0.64,0.0, 0.0,0.0,-0.42, -0.42,0.0,0.0,
    0.0,0.64,0.0, -0.42,0.0,0.0, 0.0,0.0,0.42,
    0.0,-0.46,0.0, 0.42,0.0,0.0, 0.0,0.0,0.42,
    0.0,-0.46,0.0, 0.0,0.0,-0.42, 0.42,0.0,0.0,
    0.0,-0.46,0.0, -0.42,0.0,0.0, 0.0,0.0,-0.42,
    0.0,-0.46,0.0, 0.0,0.0,0.42, -0.42,0.0,0.0
],0xffc364);
move3d(needle,0.0,2.7,0.0);
let t = 0.0;
let yaw = 0.61;
let height = 5.0;
fn update(dt) {
    t += dt;
    if pointer_down() || pointer_pressed() {
        yaw = pointer_x()*0.32;
        height = 4.5 + pointer_y()*0.5;
    }
    camera3d(12.0*sin(yaw),height,12.0*cos(yaw),0.0,0.4,0.0,43.0);
    rotate3d(needle,0.0,t,0.0);
    move3d(core,0.0,1.1+0.15*sin(2.0*t),0.0);
    for i in 0..12 {
        let a = t*0.55+i.to_float()*0.523598775598;
        move3d(satellites[i],2.35*cos(a),1.0+0.55*sin(a*2.0),2.35*sin(a));
        rotate3d(satellites[i],t,a,0.7);
    }
}

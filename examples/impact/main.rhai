// Impact • «Ввод: игра» → коснитесь экрана, чтобы запустить шар.
camera3d(7.5, 6.7, 13.0, 0.0, 1.6, 0.0, 43.0);
light3d(-4.0, 7.0, 4.0, 0.24);
gravity3d(0.0,-9.81,0.0);

fn block(x,y,z,w,h,d,c) {
    let b=shape3d("box",c);
    scale3d(b,w,h,d);
    move3d(b,x,y,z);
    b
}
let base=block(0.0,-0.27,0.0,13.0,0.54,10.0,0x243650);
fixed3d(base);
block(0.0,-0.62,0.0,12.7,0.16,9.7,0x19bbaa);
for side in [-1.0,1.0] {
    let rail=block(side*6.32,0.17,0.0,0.36,0.34,10.0,0x3c6179);
    fixed3d(rail);
    block(side*1.35,0.005,2.7,0.05,0.01,4.0,0x22bdb2);
}
let colors=[0x087d9a,0x119db5,0x1ed2bf,0x55e6ca,0xff9638,0xffce65];
for row in 0..6 {
    for column in 0..6 {
        let x=(column.to_float()-2.5)*1.12;
        let y=0.36+row.to_float()*0.715;
        let b=block(x,y,-0.8,1.07,0.7,0.85,colors[row]);
        dynamic3d(b);
        material3d(b,0.65,0.08,1.0);
    }
}
let ball=shape3d("sphere",0xff4526);
scale3d(ball,1.48,1.48,1.48);
move3d(ball,0.0,0.8,3.8);
dynamic3d(ball);
material3d(ball,0.32,0.45,3.0);
let hit=false;
fn update(dt) {
    if pointer_pressed() {
        move3d(ball,0.0,0.86,3.8);
        spin3d(ball,0.0,0.0,0.0);
        velocity3d(ball,0.0,0.0,0.0);
        impulse3d(ball,pointer_x()*2.2,17.0,-78.0);
        hit=false;
        color3d(ball,0xff4526);
    }
    if !hit {
        for event in collisions3d() {
            let a=event[0];
            let b=event[1];
            if !event[2] { continue; }
            if a==base || b==base { continue; }
            if a==ball || b==ball {
                hit=true;
                color3d(ball,0xffef99);
                break;
            }
        }
    }
}

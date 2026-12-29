// В каждой строке colors.txt хранится один цвет RGB в десятичной записи.
let path = "assets/colors.txt";
asset_preload(path, 10);
let colors = asset_load(path);
let text = text_utf8(colors);
let row = 0;
for line in text.split("\n") {
    if line.len() > 0 {
        let color = parse_int(line);
        for col in 0..15 {
            let x = (col - 7).to_float() * 1.35;
            let y = (2 - row).to_float() * 1.6;
            circle(x, y, 0.0, 0.0, 0.16 + col.to_float() * 0.03, color);
        }
        row += 1;
    }
}
let input = asset_stream(path);
let total = 0;
loop {
    let block = next_bytes(input, 16);
    if block.len() == 0 { break; }
    total += block.len();
}
print("Прочитано байт");
print(total);
print(asset_sha256(path));

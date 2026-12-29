// ID берутся из иерархии конструктора.
let pivot = scene_entity(1);
let beam = scene_entity(2);
hinge(pivot, beam, position(pivot), position_y(pivot));
material(beam, 0.6, 0.25);
print("Балансир • передвиньте шар и повторите тест");

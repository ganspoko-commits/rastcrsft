shader_type spatial;
    varying vec3 wp;
    void vertex(){wp=(MODEL_MATRIX*vec4(VERTEX,1.0)).xyz;}
    void fragment(){
      bool ore=abs(round(wp.x*2.0))<=3.0 && round(wp.y*2.0)>=2.0;
      ALBEDO=ore ? vec3(0.82,0.27,0.058) : mix(vec3(0.135,0.20,0.28),vec3(0.34,0.44,0.55),clamp(wp.y*0.15,0.0,1.0));
      ROUGHNESS=0.78;
    }
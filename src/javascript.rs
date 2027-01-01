//! One synchronous QuickJS context per launch. Only publish a successful world.
use crate::{
    assets::Assets,
    physics,
    scene::{self, Body},
    STOP,
};
use bevy_ecs::prelude::*;
use rquickjs::{
    CatchResultExt, Coerced, Context, Ctx, Exception, FromJs, Function, Object, Runtime, Value,
};
use std::sync::{atomic::Ordering, Arc, Mutex};

fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}
fn id(ctx: &Ctx<'_>, s: &str) -> rquickjs::Result<Entity> {
    s.parse()
        .ok()
        .and_then(|v| Entity::try_from_bits(v).ok())
        .ok_or_else(|| Exception::throw_message(ctx, "Неверный ID"))
}
pub fn run(
    src: &str,
    mut initial: World,
    assets: Assets,
    args: &serde_json::Value,
) -> anyhow::Result<String> {
    initial.insert_resource(assets.clone());
    let world = Arc::new(Mutex::new(initial));
    let out = Arc::new(Mutex::new(String::new()));
    let rt = Runtime::new()?;
    rt.set_memory_limit(64 * 1024 * 1024);
    rt.set_max_stack_size(384 * 1024);
    rt.set_interrupt_handler(Some(Box::new(stopped)));
    let context = Context::full(&rt)?;
    context.with(|ctx|->anyhow::Result<()>{
        let api=Object::new(ctx.clone())?;
        let w=world.clone();
        api.set("circle",Function::new(ctx.clone(),move|c:Ctx,x:f64,y:f64,vx:f64,vy:f64,r:f64,rgb:f64| {
            if ![x,y,vx,vy,r].iter().all(|n|(*n as f32).is_finite())||r<=0.||rgb.fract()!=0.||!(0.0..=16777215.).contains(&rgb){
                return Err(Exception::throw_message(&c,"Проверьте координаты, радиус и RGB"));
            }
            Ok(w.lock().unwrap().spawn(Body{x,y,vx,vy,radius:r,half_height:r,angle:0.,box_shape:false,rgb:rgb as u32}).id().to_bits().to_string())
        })?)?;
        let w=world.clone();
        api.set("position",Function::new(ctx.clone(),move|c:Ctx,key:String|{
            let world=w.lock().unwrap();
            let b=world.get::<Body>(id(&c,&key)?).ok_or_else(||Exception::throw_message(&c,"Нет объекта"))?;
            Ok::<_,rquickjs::Error>(vec![b.x,b.y])
        })?)?;
        let w=world.clone();
        api.set("physics",Function::new(ctx.clone(),move|c:Ctx,key:String,dynamic:bool|{
            let e=id(&c,&key)?;
            physics::attach(&mut w.lock().unwrap(),e.to_bits() as i64,dynamic).map_err(|e|Exception::throw_message(&c,&e.to_string()))
        })?)?;
        let w=world.clone();
        api.set("gravity",Function::new(ctx.clone(),move|c:Ctx,x:f64,y:f64|{
            if !(x as f32).is_finite()||!(y as f32).is_finite(){return Err(Exception::throw_message(&c,"Некорректная гравитация"))}
            physics::scene_gravity(&mut w.lock().unwrap(),x,y);
            Ok(())
        })?)?;
        let w=world.clone();
        api.set("step",Function::new(ctx.clone(),move|c:Ctx,dt:f64|{
            if !dt.is_finite()||dt<0.||dt-1./60.==dt||stopped(){return Err(Exception::throw_message(&c,"Недопустимый шаг или остановка"))}
            scene::advance(&mut w.lock().unwrap(),dt);
            Ok(())
        })?)?;
        let vm=crate::field::Session::default();
        let reset=vm.clone();
        api.set("sample_reset",Function::new(ctx.clone(),move||reset.reset())?)?;
        let resources=assets.clone();
        api.set("sample_session",Function::new(ctx.clone(),move|c:Ctx,name:String,values:Vec<f64>,gain:f64|{
            crate::sample::session(&vm,&resources,&name,values.into_iter().map(|n|n as f32).collect(),gain as f32)
                .map(|v|v.into_iter().map(f64::from).collect::<Vec<_>>())
                .map_err(|e|Exception::throw_message(&c,&e.to_string()))
        })?)?;
        let fields=assets.clone();
        api.set("sample",Function::new(ctx.clone(),move|c:Ctx,name:String,values:Vec<f64>,gain:f64|{
            crate::sample::run(&fields,&name,values.into_iter().map(|n|n as f32).collect(),gain as f32)
                .map(|v|v.into_iter().map(f64::from).collect::<Vec<_>>())
                .map_err(|e|Exception::throw_message(&c,&e.to_string()))
        })?)?;
        api.set("readText",Function::new(ctx.clone(),move|c:Ctx,name:String|{
            let bytes=assets.read(&name,0,1024*1024+1).map_err(|e|Exception::throw_message(&c,&e.to_string()))?;
            if bytes.len()>1024*1024{return Err(Exception::throw_message(&c,"Ресурс больше 1 МиБ"))}
            String::from_utf8(bytes).map_err(|_|Exception::throw_message(&c,"Нужен UTF-8"))
        })?)?;
        let log=out.clone();
        api.set("write",Function::new(ctx.clone(),move|s:String|{
            let mut l=log.lock().unwrap();
            if l.len()+s.len()<1024*1024 {l.push_str(&s);l.push('\n')}
        })?)?;
        api.set("args",ctx.json_parse(if args.is_null(){"[]".into()}else{args.to_string()})?)?;
        ctx.globals().set("base",api)?;
        ctx.eval::<(),_>("globalThis.print=(...a)=>base.write(a.map(String).join(' ')); globalThis.console={log:print};")?;
        let value=ctx.eval::<Value,_>(src).catch(&ctx).map_err(|e|anyhow::anyhow!("{e}"))?;
        if !value.is_undefined(){
            let s=Coerced::<String>::from_js(&ctx,value).catch(&ctx).map_err(|e|anyhow::anyhow!("{e}"))?;
            out.lock().unwrap().push_str(&s.0);
        }
        Ok(())
    })?;
    anyhow::ensure!(!stopped(), "Остановлено");
    crate::game::publish(world, None);
    let result = out.lock().unwrap().clone();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn javascript_project() -> anyhow::Result<()> {
        let d = tempfile::tempdir()?;
        let call = |cmd: &str, s: &str| crate::execute(d.path(), "demo", cmd, "main.js", s);
        assert!(call("js", "")?.contains("base.physics"));
        assert!(call("js", "").is_err());
        assert_eq!(call("run", "")?, "Шаров 13\n");
        call(
            "save",
            "const id=base.circle(1,2,3,4,0.5,0xff);base.step(2);print(...base.position(id));6*7",
        )?;
        assert_eq!(call("current", "")?, "7 10\n42");
        call("save", "throw new Error('test-42')")?;
        let e = call("run", "").unwrap_err().to_string();
        assert!(e.contains("main.js") && e.contains("test-42"), "{e}");
        Ok(())
    }
    #[test]
    fn bridge() -> anyhow::Result<()> {
        let d = tempfile::tempdir()?;
        std::fs::write(d.path().join("text.txt"), "пример")?;
        let run_js = |s: &str| {
            run(
                s,
                World::new(),
                crate::assets::project(d.path()),
                &serde_json::json!([42]),
            )
        };
        assert_eq!(
            run_js("console.log(base.readText('text.txt'),base.args[0])")?,
            "пример 42\n"
        );
        assert!(run_js("base.readText('../secret')").is_err());
        assert!(run_js("base.circle(0,0,0,0,NaN,0)").is_err());
        assert!(run_js("base.position('0')").is_err());
        assert_eq!(
            run_js("typeof fetch + ' '+typeof require")?,
            "undefined undefined"
        );
        assert_eq!(run_js("base.gravity(0,-10);const b=base.circle(0,1,0,0,0.2,0);base.physics(b,true);base.step(0.5);base.position(b)[1]<0")?,"true");
        Ok(())
    }
}

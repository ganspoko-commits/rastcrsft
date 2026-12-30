//! One renderer per Android rendering thread. Its surface owns an NDK window reference.
use crate::scene;
use anyhow::{anyhow, ensure, Result};
use jni::{objects::JObject, sys::jstring, JNIEnv};
use raw_window_handle::*;
use std::{cell::RefCell, ffi::c_void, ptr::NonNull};
use wgpu as g;

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_fromSurface(
        env: *mut jni::sys::JNIEnv,
        surface: jni::sys::jobject,
    ) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
}
struct Window(NonNull<c_void>);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe { ANativeWindow_release(self.0.as_ptr()) }
    }
}
// The acquired ANativeWindow reference is valid across threads until release.
unsafe impl Send for Window {}
unsafe impl Sync for Window {}
impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Ok(unsafe { WindowHandle::borrow_raw(AndroidNdkWindowHandle::new(self.0).into()) })
    }
}
impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}
struct Renderer {
    surface: g::Surface<'static>,
    device: g::Device,
    queue: g::Queue,
    config: g::SurfaceConfiguration,
    pipeline: g::RenderPipeline,
    buffer: g::Buffer,
    instances: Vec<[f32; 10]>,
    accumulator: f64,
}
fn allocate(device: &g::Device, size: u64) -> g::Buffer {
    device.create_buffer(&g::BufferDescriptor {
        label: Some("circles"),
        size,
        usage: g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
impl Renderer {
    fn create(window: Window, width: u32, height: u32) -> Result<(Self, String)> {
        let instance = g::Instance::new(&g::InstanceDescriptor {
            backends: g::Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance.create_surface(window)?;
        let adapter = pollster::block_on(instance.request_adapter(&g::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&g::DeviceDescriptor::default()))?;
        let config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| anyhow!("Нет конфигурации поверхности"))?;
        surface.configure(&device, &config);
        let module = device.create_shader_module(g::ShaderModuleDescriptor {
            label: None,
            source: g::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: g::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[g::VertexBufferLayout {
                    array_stride: 40,
                    step_mode: g::VertexStepMode::Instance,
                    attributes: &g::vertex_attr_array![0=>Float32x3,1=>Float32x4,2=>Float32x3],
                }],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(g::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(g::ColorTargetState {
                    format: config.format,
                    blend: Some(g::BlendState::ALPHA_BLENDING),
                    write_mask: g::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let buffer = allocate(&device, 4096);
        Ok((
            Self {
                surface,
                device,
                queue,
                config,
                pipeline,
                buffer,
                instances: vec![],
                accumulator: 0.,
            },
            format!("{:?} • {}", info.backend, info.name),
        ))
    }
    fn frame(
        &mut self,
        width: u32,
        height: u32,
        elapsed: f64,
        span: f32,
        center: [f32; 2],
        input: crate::game::Pointer,
    ) -> Result<()> {
        if (width, height) != (self.config.width, self.config.height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
        let game = crate::game::ACTIVE
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| anyhow!("Запустите проект"))?;
        {
            let mut game = game.lock().unwrap();
            game.sample(input);
            const DT: f64 = 1. / 60.;
            if elapsed < 0. {
                game.tick(DT)?
            } else {
                self.accumulator += elapsed.min(0.25);
                while self.accumulator >= DT {
                    game.tick(DT)?;
                    self.accumulator -= DT;
                }
            }
            scene::extract(
                &mut game.world.lock().unwrap(),
                width as f32 / height as f32,
                span,
                center,
                &mut self.instances,
            );
        }
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(g::SurfaceError::Timeout) => return Ok(()),
            Err(g::SurfaceError::Lost | g::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let bytes = bytemuck::cast_slice(&self.instances);
        ensure!(
            bytes.len() as u64 <= self.device.limits().max_buffer_size,
            "Превышен размер буфера GPU"
        );
        if bytes.len() as u64 > self.buffer.size() {
            self.buffer = allocate(
                &self.device,
                (bytes.len() as u64)
                    .next_power_of_two()
                    .min(self.device.limits().max_buffer_size),
            );
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(&self.buffer, 0, bytes);
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color {
                            r: 0.009,
                            g: 0.018,
                            b: 0.033,
                            a: 1.,
                        }),
                        store: g::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            pass.draw(0..6, 0..self.instances.len() as u32);
        }
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }
}
thread_local! {static GPU:RefCell<Option<Renderer>>=const{RefCell::new(None)};}
#[no_mangle]
pub extern "system" fn Java_dev_rastcraft_base_Preview_render(
    env: JNIEnv,
    _this: JObject,
    surface: JObject,
    width: i32,
    height: i32,
    dt: f64,
    span: f32,
    cx: f32,
    cy: f32,
    px: f32,
    py: f32,
    flags: i32,
) -> jstring {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        GPU.with(|slot| -> Result<Option<String>> {
            let mut slot = slot.borrow_mut();
            if width <= 0 || height <= 0 {
                *slot = None;
                return Ok(None);
            }
            let mut status = None;
            if !surface.is_null() {
                *slot = None;
                let ptr = unsafe { ANativeWindow_fromSurface(env.get_raw(), surface.as_raw()) };
                let window = Window(NonNull::new(ptr).ok_or_else(|| anyhow!("Нет окна Android"))?);
                let (renderer, name) = Renderer::create(window, width as u32, height as u32)?;
                *slot = Some(renderer);
                status = Some(name);
            }
            let renderer = slot.as_mut().ok_or_else(|| anyhow!("Нет контекста GPU"))?;
            renderer.frame(
                width as u32,
                height as u32,
                dt,
                span,
                [cx, cy],
                crate::game::Pointer {
                    x: px as f64,
                    y: py as f64,
                    down: flags & 1 != 0,
                    pressed: flags & 2 != 0,
                },
            )?;
            Ok(status)
        })
    }))
    .unwrap_or_else(|_| Err(anyhow!("Ошибка рендерера")));
    let msg = match outcome {
        Ok(None) => return std::ptr::null_mut(),
        Ok(Some(name)) => name,
        Err(e) => format!("!{e}"),
    };
    env.new_string(msg)
        .map(|s| s.into_raw())
        .unwrap_or_default()
}

//! Shared by Android and the off-screen Vulkan test.
use crate::space::{Batch, View};
use anyhow::{ensure, Result};
use std::{collections::HashMap, sync::Arc};
use wgpu::{self as g, util::DeviceExt};

struct Resident {
    mesh: crate::space::Geometry,
    vertices: g::Buffer,
    instances: g::Buffer,
}
pub struct Pass {
    pipeline: g::RenderPipeline,
    camera: g::Buffer,
    group: g::BindGroup,
    buffers: HashMap<usize, Resident>,
    depth: g::TextureView,
    dimensions: [u32; 2],
}
const DEPTH: g::TextureFormat = g::TextureFormat::Depth32Float;
fn depth(device: &g::Device, [width, height]: [u32; 2]) -> g::TextureView {
    device
        .create_texture(&g::TextureDescriptor {
            label: Some("BASE depth"),
            size: g::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: DEPTH,
            usage: g::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
impl Pass {
    pub fn new(device: &g::Device, format: g::TextureFormat, dimensions: [u32; 2]) -> Self {
        let module = device.create_shader_module(g::include_wgsl!("space.wgsl"));
        let pipeline=device.create_render_pipeline(&g::RenderPipelineDescriptor{
            label:Some("BASE 3D"),layout:None,
            vertex:g::VertexState{module:&module,entry_point:Some("vertex"),compilation_options:Default::default(),
                buffers:&[
                    g::VertexBufferLayout{array_stride:24,step_mode:g::VertexStepMode::Vertex,
                        attributes:&g::vertex_attr_array![0=>Float32x3,1=>Float32x3]},
                    g::VertexBufferLayout{array_stride:64,step_mode:g::VertexStepMode::Instance,
                        attributes:&g::vertex_attr_array![2=>Float32x4,3=>Float32x4,4=>Float32x4,5=>Float32x4]},
                ]},
            primitive:Default::default(),
            depth_stencil:Some(g::DepthStencilState{format:DEPTH,depth_write_enabled:true,depth_compare:g::CompareFunction::Less,
                stencil:Default::default(),bias:Default::default()}),
            multisample:Default::default(),
            fragment:Some(g::FragmentState{module:&module,entry_point:Some("fragment"),compilation_options:Default::default(),
                targets:&[Some(g::ColorTargetState{format,blend:None,write_mask:g::ColorWrites::ALL})]}),
            multiview:None,cache:None
        });
        let camera = device.create_buffer(&g::BufferDescriptor {
            label: None,
            size: 80,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            camera,
            group,
            buffers: HashMap::new(),
            depth: depth(device, dimensions),
            dimensions,
        }
    }

    pub fn draw(
        &mut self,
        device: &g::Device,
        queue: &g::Queue,
        encoder: &mut g::CommandEncoder,
        target: &g::TextureView,
        size: [u32; 2],
        camera: &View,
        batches: &[Batch],
    ) -> Result<()> {
        if size != self.dimensions {
            self.depth = depth(device, size);
            self.dimensions = size;
        }
        let uniforms = camera.uniforms(size[0] as f32 / size[1] as f32);
        queue.write_buffer(&self.camera, 0, bytemuck::bytes_of(&uniforms));
        let key = |batch: &Batch| Arc::as_ptr(&batch.mesh) as usize;
        let active: std::collections::HashSet<_> = batches.iter().map(key).collect();
        self.buffers.retain(|k, _| active.contains(k));
        for batch in batches {
            let bytes = bytemuck::cast_slice(&batch.instances);
            let vertices = bytemuck::cast_slice(&batch.mesh[..]);
            ensure!(
                bytes.len().max(vertices.len()) as u64 <= device.limits().max_buffer_size,
                "Превышен размер буфера 3D"
            );
            let allocate = || {
                device.create_buffer(&g::BufferDescriptor {
                    label: None,
                    size: bytes.len() as u64,
                    usage: g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let entry = self.buffers.entry(key(batch)).or_insert_with(|| Resident {
                mesh: batch.mesh.clone(),
                vertices: device.create_buffer_init(&g::util::BufferInitDescriptor {
                    label: None,
                    contents: vertices,
                    usage: g::BufferUsages::VERTEX,
                }),
                instances: allocate(),
            });
            if entry.instances.size() < bytes.len() as u64 {
                entry.instances = allocate();
            }
            queue.write_buffer(&entry.instances, 0, bytes);
        }
        let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: target,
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
            depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(g::Operations {
                    load: g::LoadOp::Clear(1.),
                    store: g::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        for batch in batches {
            let entry = &self.buffers[&key(batch)];
            pass.set_vertex_buffer(0, entry.vertices.slice(..));
            pass.set_vertex_buffer(1, entry.instances.slice(..));
            pass.draw(0..entry.mesh.len() as u32, 0..batch.instances.len() as u32);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{assets, prepare_game, space};
    use bevy_ecs::world::World;
    use std::path::Path;
    const BEACON: &str = include_str!("../examples/beacon/main.rhai");
    const IMPACT: &str = include_str!("../examples/impact/main.rhai");
    fn scene(src: &str, steps: usize) -> Result<(View, Vec<Batch>)> {
        let base = Path::new(if src == IMPACT {
            "examples/impact"
        } else {
            "examples/beacon"
        });
        let (_, mut game) = prepare_game(src, World::new(), assets::project(base), base)?;
        for i in 0..steps {
            if src == IMPACT && i == 30 {
                game.sample(crate::game::Pointer {
                    pressed: true,
                    ..Default::default()
                });
            }
            game.tick(1. / 60.)?;
        }
        let result = space::extract(&mut game.world.lock().unwrap()).unwrap();
        Ok(result)
    }
    #[test]
    fn beacon_script_and_projection() -> Result<()> {
        let (view, batches) = scene(BEACON, 60)?;
        assert_eq!(batches.len(), 5);
        assert_eq!(batches.iter().map(|b| b.instances.len()).sum::<usize>(), 43);
        assert!(batches
            .iter()
            .all(|b| b.mesh.iter().flatten().all(|v| v.is_finite())));
        assert!(view.uniforms(1.5).iter().flatten().all(|x| x.is_finite()));
        let sphere = &batches[3].instances;
        assert!(sphere.iter().any(|i| i[0][1] > 1.11));
        let module = naga::front::wgsl::parse_str(include_str!("space.wgsl"))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)?;
        Ok(())
    }
    #[test]
    fn touch_changes_camera_without_rebuilding_objects() -> Result<()> {
        let root = Path::new("examples/beacon");
        let (_, mut game) = prepare_game(BEACON, World::new(), assets::project(root), root)?;
        game.tick(1. / 60.)?;
        let (before, batches) = space::extract(&mut game.world.lock().unwrap()).unwrap();
        game.sample(crate::game::Pointer {
            x: -4.,
            y: 1.,
            pressed: true,
            down: true,
        });
        game.tick(1. / 60.)?;
        let (after, next) = space::extract(&mut game.world.lock().unwrap()).unwrap();
        assert_ne!(before.uniforms(1.), after.uniforms(1.));
        assert!(Arc::ptr_eq(&batches[4].mesh, &next[4].mesh));
        Ok(())
    }

    #[test]
    fn rejects_bad_geometry_and_transforms() {
        let base = Path::new("examples/beacon");
        for bad in [
            "scale3d(id,1.0,0.0,2.0)",
            "mesh3d([1.0],0)",
            "mesh3d([0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0],0)",
            "camera3d(0.0,4.0,0.0,0.0,0.0,0.0,50.0)",
            "light3d(0.0,0.0,0.0,0.0)",
            "remove3d(id); color3d(id,0)",
        ] {
            let src = format!("let id=shape3d(\"box\",0); {bad}");
            assert!(
                prepare_game(&src, World::new(), assets::project(base), base).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    #[ignore = "requires a Vulkan device or Mesa Lavapipe"]
    fn vulkan_depth_and_resize() -> Result<()> {
        let instance = g::Instance::new(&g::InstanceDescriptor {
            backends: g::Backends::VULKAN,
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        eprintln!("Vulkan: {}", adapter.get_info().name);
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let format = g::TextureFormat::Rgba8UnormSrgb;
        let mut pass = Pass::new(&device, format, [64, 64]);
        let mut render =
            |src: &str, width: u32, height: u32, steps: usize| -> Result<image::RgbaImage> {
                let (camera, batches) = scene(src, steps)?;
                let size = g::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                };
                let output = device.create_texture(&g::TextureDescriptor {
                    label: None,
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: g::TextureDimension::D2,
                    format,
                    usage: g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = output.create_view(&Default::default());
                let mut encoder = device.create_command_encoder(&Default::default());
                pass.draw(
                    &device,
                    &queue,
                    &mut encoder,
                    &view,
                    [width, height],
                    &camera,
                    &batches,
                )?;
                let read = device.create_buffer(&g::BufferDescriptor {
                    label: None,
                    size: (width * height * 4) as u64,
                    usage: g::BufferUsages::MAP_READ | g::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                encoder.copy_texture_to_buffer(
                    output.as_image_copy(),
                    g::TexelCopyBufferInfo {
                        buffer: &read,
                        layout: g::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(width * 4),
                            rows_per_image: None,
                        },
                    },
                    size,
                );
                queue.submit([encoder.finish()]);
                let slice = read.slice(..);
                let (tx, rx) = std::sync::mpsc::channel();
                slice.map_async(g::MapMode::Read, move |r| tx.send(r).unwrap());
                device.poll(g::PollType::Wait)?;
                rx.recv()??;
                let data = slice.get_mapped_range().to_vec();
                Ok(image::RgbaImage::from_raw(width, height, data).unwrap())
            };
        let overlap = r#"camera3d(0.0,0.0,6.0,0.0,0.0,0.0,55.0);
            let near=shape3d("box",0xff0000); move3d(near,0.0,0.0,1.0);
            let far=shape3d("sphere",0x0000ff); scale3d(far,3.0,3.0,3.0); move3d(far,0.0,0.0,-2.0);"#;
        let img = render(overlap, 128, 128, 0)?;
        assert!(img[(64, 64)][0] > 100 && img[(64, 64)][2] == 0);
        assert!(img.pixels().any(|p| p[2] > 150 && p[0] == 0));
        let img = render(BEACON, 1280, 800, 60)?;
        assert!(img.pixels().filter(|p| p[0] > 180 && p[1] > 100).count() > 500);
        if let Some(path) = std::env::var_os("BASE_PREVIEW") {
            img.save(path)?;
        }
        let before = render(IMPACT, 1024, 640, 30)?;
        let after = render(IMPACT, 1024, 640, 66)?;
        assert!(
            before
                .pixels()
                .zip(after.pixels())
                .filter(|(a, b)| a != b)
                .count()
                > 10000
        );
        if let Some(path) = std::env::var_os("BASE_IMPACT") {
            before.save(std::path::Path::new(&path).join("Impact-before.png"))?;
            after.save(std::path::Path::new(&path).join("Impact-after.png"))?;
        }
        Ok(())
    }
}

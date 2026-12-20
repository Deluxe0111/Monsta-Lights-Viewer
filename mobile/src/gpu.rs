use crate::scene::{Vertex, plaza};
use std::sync::Arc;
use wgpu::{self as w, util::DeviceExt};
use winit::window::Window;

pub struct Gpu {
    surface: w::Surface<'static>,
    device: w::Device,
    queue: w::Queue,
    config: w::SurfaceConfiguration,
    depth: Option<w::TextureView>,
    pipeline: w::RenderPipeline,
    camera: w::Buffer,
    group: w::BindGroup,
    vertices: w::Buffer,
    count: u32,
    indices: Option<w::Buffer>,
    indexed: Option<(u32,u32)>,
}

impl Gpu {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = w::Instance::new(&w::InstanceDescriptor {
            backends: w::Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance.create_surface(window)?;
        let adapter = instance.request_adapter(&w::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }).await.ok_or("No Vulkan surface adapter")?;
        let config = surface.get_default_config(&adapter, 1, 1).ok_or("No surface format")?;
        let (device, queue) = adapter.request_device(&w::DeviceDescriptor {
            required_limits: w::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }, None).await?;
        let shader = device.create_shader_module(w::include_wgsl!("plaza.wgsl"));
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Offline prim pass"), layout: None,
            vertex: w::VertexState {
                module: &shader, entry_point: Some("vs"), compilation_options: Default::default(),
                buffers: &[w::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: w::VertexStepMode::Vertex,
                    attributes: &w::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                }],
            },
            fragment: Some(w::FragmentState {
                module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(config.format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: Some(w::DepthStencilState {
                format: w::TextureFormat::Depth16Unorm,
                depth_write_enabled: true, depth_compare: w::CompareFunction::Greater,
                stencil: Default::default(), bias: Default::default(),
            }),
            multisample: Default::default(), multiview: None, cache: None,
        });
        let camera = device.create_buffer(&w::BufferDescriptor {
            label: Some("Camera"), size: 64, mapped_at_creation: false,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        });
        let group = device.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &pipeline.get_bind_group_layout(0),
            entries: &[w::BindGroupEntry { binding: 0, resource: camera.as_entire_binding() }],
        });
        let mesh = plaza();
        let vertices = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("Plaza"), contents: bytemuck::cast_slice(&mesh), usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
        });
        Ok(Self {
            surface, device, queue, config, depth: None, pipeline, camera,
            group, vertices, indices: None, indexed: None, count: mesh.len() as u32,
        })
    }

    pub fn world(&mut self, scene:&crate::world::Batch) {
        self.replace(&scene.points);
        self.indexed = Some((scene.self_end,scene.indices.len() as u32));
        if scene.indices.is_empty() { return; }
        let data: &[u8] = bytemuck::cast_slice(&scene.indices);
        if self.indices.as_ref().is_none_or(|b| b.size() < data.len() as u64) {
            self.indices = Some(self.device.create_buffer(&w::BufferDescriptor {
                label: Some("Region triangles"), size: (data.len() as u64).next_power_of_two(),
                usage: w::BufferUsages::INDEX | w::BufferUsages::COPY_DST, mapped_at_creation:false,
            }));
        }
        if let Some(b) = &self.indices { self.queue.write_buffer(b,0,data); }
    }

    pub fn replace(&mut self, data: &[Vertex]) {
        self.indexed = None;
        self.count = data.len() as u32;
        if data.is_empty() { return; }
        let bytes = bytemuck::cast_slice(data);
        if self.vertices.size() < bytes.len() as u64 {
            self.vertices = self.device.create_buffer(&w::BufferDescriptor {
                label: Some("Live region"), size: (bytes.len() as u64).next_power_of_two(),
                usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST, mapped_at_creation: false,
            });
        }
        self.queue.write_buffer(&self.vertices, 0, bytes);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.depth = None;
        if width == 0 || height == 0 { return; }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth = Some(self.device.create_texture(&w::TextureDescriptor {
            label: Some("Depth"),
            size: w::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Depth16Unorm,
            usage: w::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
        }).create_view(&Default::default()));
    }

    pub fn draw(&self, matrix: glam::Mat4, first:bool) -> Result<(), w::SurfaceError> {
        let Some(depth) = &self.depth else { return Ok(()) };
        let frame = self.surface.get_current_texture()?;
        let view = frame.texture.create_view(&Default::default());
        self.queue.write_buffer(&self.camera, 0, bytemuck::cast_slice(&matrix.to_cols_array()));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view, resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color { r: 0.018, g: 0.028, b: 0.073, a: 1. }),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: depth, stencil_ops: None,
                    depth_ops: Some(w::Operations { load: w::LoadOp::Clear(0.), store: w::StoreOp::Discard }),
                }),
                timestamp_writes: None, occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            if let Some((own,end)) = self.indexed {
                if let Some(buffer) = &self.indices {
                    pass.set_index_buffer(buffer.slice(..),w::IndexFormat::Uint32);
                    let start = if first { own } else { 0 };
                    if start < end { pass.draw_indexed(start..end,0,0..1); }
                }
            } else { pass.draw(0..self.count, 0..1); }
        }
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }
}

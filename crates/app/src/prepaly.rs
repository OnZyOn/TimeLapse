//! Vyznačení přepalů a slitých stínů přímo nad náhledem. Počítá grafický čip z textury náhledu.
use eframe::egui::{Rect, Shape};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};

const PROGRAM: &str = "
@group(0) @binding(0) var obraz: texture_2d<f32>;
@group(0) @binding(1) var vzorkovac: sampler;
@group(0) @binding(2) var<uniform> vyrez: vec4<f32>;
struct V { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let q = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    var v: V;
    v.p = vec4<f32>(q.x * 2.0 - 1.0, 1.0 - q.y * 2.0, 0.0, 1.0);
    v.uv = mix(vyrez.xy, vyrez.zw, q);
    return v;
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(obraz, vzorkovac, v.uv, 0.0).rgb;
    if (max(c.r, max(c.g, c.b)) >= 0.996) { return vec4<f32>(0.94, 0.27, 0.23, 1.0); }
    if (max(c.r, max(c.g, c.b)) <= 0.006) { return vec4<f32>(0.20, 0.47, 0.96, 1.0); }
    return vec4<f32>(0.0);
}";

struct Program {
    potrubi: wgpu::RenderPipeline,
    vzorkovac: wgpu::Sampler,
    vazba: Option<wgpu::BindGroup>,
}
struct Prepaly {
    obraz: wgpu::TextureView,
    vyrez: [f32; 4],
    format: wgpu::TextureFormat,
}

/// `obraz` je celý obrázek na obrazovce, `videt` jeho viditelná část.
pub fn tvar(t: &wgpu::Texture, format: wgpu::TextureFormat, obraz: Rect, videt: Rect) -> Shape {
    let f = |p: eframe::egui::Pos2| {
        [
            (p.x - obraz.left()) / obraz.width(),
            (p.y - obraz.top()) / obraz.height(),
        ]
    };
    let ([a, b], [c, d]) = (f(videt.min), f(videt.max));
    Shape::Callback(egui_wgpu::Callback::new_paint_callback(
        videt,
        Prepaly {
            obraz: t.create_view(&Default::default()),
            vyrez: [a, b, c, d],
            format,
        },
    ))
}

impl CallbackTrait for Prepaly {
    fn prepare(
        &self,
        d: &wgpu::Device,
        _q: &wgpu::Queue,
        _s: &ScreenDescriptor,
        _e: &mut wgpu::CommandEncoder,
        zdroje: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        use wgpu::util::DeviceExt;
        let p = zdroje.entry::<Program>().or_insert_with(|| {
            let m = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("přepaly"),
                source: wgpu::ShaderSource::Wgsl(PROGRAM.into()),
            });
            Program {
                potrubi: d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("přepaly"),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &m,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &m,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: self.format,
                            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                }),
                vzorkovac: d.create_sampler(&Default::default()),
                vazba: None,
            }
        });
        let vyrez = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&self.vyrez),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        p.vazba = Some(d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p.potrubi.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.obraz),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&p.vzorkovac),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: vyrez.as_entire_binding(),
                },
            ],
        }));
        vec![]
    }
    fn paint(
        &self,
        _info: eframe::egui::PaintCallbackInfo,
        r: &mut wgpu::RenderPass<'static>,
        zdroje: &CallbackResources,
    ) {
        if let Some(p) = zdroje.get::<Program>()
            && let Some(v) = &p.vazba
        {
            r.set_pipeline(&p.potrubi);
            r.set_bind_group(0, v, &[]);
            r.draw(0..4, 0..1);
        }
    }
}

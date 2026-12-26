//! Los objetos de wgpu sobre deko3d: cada uno implementa su trait de `wgpu::custom`.
//!
//! Los datos viven en `Arc<…Dk>` (lo que se graba en las listas) y el objeto que ve wgpu es un
//! envoltorio de ese `Arc`. Paso 1: los buffers guardan sus bytes en la CPU y las texturas sólo su
//! descripción; los pasos siguientes les agregan su memoria de deko3d.

use std::future::ready;
use std::ops::Range;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use wgpu::custom::*;

use crate::grabacion::*;
use crate::nativo::{self, Basura, Nat};
use crate::stats;

// ------------------------------------------------------------------------------------------------
// Capacidades: las mismas que anunciaba el puente del port anterior (medidas con nv-rs).

const LIMITES: wgpu::Limits = wgpu::Limits {
    max_texture_dimension_1d: 16384,
    max_texture_dimension_2d: 16384,
    max_texture_dimension_3d: 2048,
    max_texture_array_layers: 2048,
    max_bind_groups: 8,
    max_bindings_per_bind_group: 1000,
    max_dynamic_uniform_buffers_per_pipeline_layout: 8,
    max_dynamic_storage_buffers_per_pipeline_layout: 4,
    max_sampled_textures_per_shader_stage: 32,
    max_samplers_per_shader_stage: 16,
    max_storage_buffers_per_shader_stage: 16,
    max_storage_textures_per_shader_stage: 8,
    max_uniform_buffers_per_shader_stage: 16,
    max_binding_array_elements_per_shader_stage: 0,
    max_binding_array_acceleration_structure_elements_per_shader_stage: 0,
    max_binding_array_sampler_elements_per_shader_stage: 0,
    max_uniform_buffer_binding_size: 0x10000,
    max_storage_buffer_binding_size: 1 << 27,
    max_vertex_buffers: 16,
    max_buffer_size: 1 << 29,
    max_vertex_attributes: 32,
    max_vertex_buffer_array_stride: 2048,
    max_inter_stage_shader_variables: 16,
    min_uniform_buffer_offset_alignment: 256,
    min_storage_buffer_offset_alignment: 32,
    max_color_attachments: 8,
    max_color_attachment_bytes_per_sample: 32,
    max_compute_workgroup_storage_size: 16384,
    max_compute_invocations_per_workgroup: 1024,
    max_compute_workgroup_size_x: 1024,
    max_compute_workgroup_size_y: 1024,
    max_compute_workgroup_size_z: 64,
    max_compute_workgroups_per_dimension: 65535,
    max_immediate_size: 256,
    max_non_sampler_bindings: 1_000_000,
    ..wgpu::Limits::defaults()
};

const FUNCIONES: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_BC
    .union(wgpu::Features::DEPTH_CLIP_CONTROL)
    .union(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM)
    .union(wgpu::Features::INDIRECT_FIRST_INSTANCE)
    .union(wgpu::Features::DEPTH32FLOAT_STENCIL8)
    .union(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    .union(wgpu::Features::IMMEDIATES)
    .union(wgpu::Features::TIMESTAMP_QUERY)
    .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES);

fn info() -> wgpu::AdapterInfo {
    wgpu::AdapterInfo {
        name: "Nintendo Switch Tegra X1 (deko3d directo)".into(),
        vendor: 0x10de,
        device: 0,
        device_type: wgpu::DeviceType::IntegratedGpu,
        device_pci_bus_id: String::new(),
        driver: "wgpu-dk".into(),
        driver_info: "backend custom de wgpu sobre deko3d, sin wgpu-core".into(),
        backend: wgpu::Backend::Noop,
        subgroup_min_size: 0,
        subgroup_max_size: 0,
        transient_saves_memory: Some(false),
        limit_bucket: None,
    }
}

fn nivel_bajo() -> wgpu::DownlevelCapabilities {
    use wgpu::DownlevelFlags as D;
    wgpu::DownlevelCapabilities {
        flags: D::COMPARISON_SAMPLERS
            | D::INDEPENDENT_BLEND
            | D::VERTEX_STORAGE
            | D::FRAGMENT_STORAGE
            | D::FRAGMENT_WRITABLE_STORAGE
            | D::INDIRECT_EXECUTION
            | D::BASE_VERTEX
            | D::NON_POWER_OF_TWO_MIPMAPPED_TEXTURES
            | D::CUBE_ARRAY_TEXTURES
            | D::ANISOTROPIC_FILTERING
            | D::BUFFER_BINDINGS_NOT_16_BYTE_ALIGNED
            | D::UNRESTRICTED_INDEX_BUFFER
            | D::FULL_DRAW_INDEX_UINT32
            | D::DEPTH_BIAS_CLAMP
            | D::VIEW_FORMATS
            | D::SURFACE_VIEW_FORMATS
            | D::READ_ONLY_DEPTH_STENCIL
            | D::DEPTH_TEXTURE_AND_BUFFER_COPIES
            | D::COMPUTE_SHADERS,
        limits: wgpu::DownlevelLimits::default(),
        shader_model: wgpu::ShaderModel::Sm5,
    }
}

/// Lo que el backend todavía no hace; se dice una sola vez por nombre en el log.
/// [`sin_soporte`] para los otros módulos.
pub(crate) fn sin_soporte_pub(que: &str) {
    sin_soporte(que);
}

fn sin_soporte(que: &str) {
    use std::collections::HashSet;
    use std::sync::OnceLock;
    static DICHOS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let mut d = DICHOS.get_or_init(Default::default).lock().unwrap();
    if d.insert(que.to_string()) {
        crate::marca(&format!("[wgpu-dk] sin soporte todavía: {que}"));
    }
}

// Los downcast de los objetos de wgpu (o de sus `Dispatch…`) a los nuestros. Un objeto que no es
// de este backend es un error de programa: no hay otro backend en el binario.
macro_rules! nuestro {
    ($x:expr, $t:ty) => {
        $x.as_custom::<$t>().expect(concat!("wgpu-dk: ", stringify!($t), " de otro backend"))
    };
}

// ------------------------------------------------------------------------------------------------
// Instancia y adaptador

#[derive(Debug)]
pub struct Instancia;

impl Instancia {
    pub fn nueva() -> Self {
        Instancia
    }
}

impl InstanceInterface for Instancia {
    fn new(_desc: wgpu::InstanceDescriptor) -> Self {
        Instancia
    }

    unsafe fn create_surface(&self, target: wgpu::SurfaceTargetUnsafe) -> Result<DispatchSurface, wgpu::CreateSurfaceError> {
        let ventana = match target {
            wgpu::SurfaceTargetUnsafe::RawHandle { raw_window_handle, .. } => raw_window_handle,
            // wgpu no deja armar un `CreateSurfaceError` desde un backend custom; en la consola la
            // ventana siempre es el NWindow de libnx.
            #[allow(unreachable_patterns)]
            _ => unimplemented!("wgpu-dk: superficies que no son una ventana de Horizon"),
        };
        Ok(DispatchSurface::custom(Superficie::nueva(ventana)))
    }

    fn request_adapter(&self, _options: &wgpu::RequestAdapterOptions<'_, '_>) -> Pin<Box<dyn RequestAdapterFuture>> {
        Box::pin(ready(Ok(DispatchAdapter::custom(Adaptador))))
    }

    fn poll_all_devices(&self, _force_wait: bool) -> bool {
        true
    }

    fn wgsl_language_features(&self) -> wgpu::WgslLanguageFeatures {
        wgpu::WgslLanguageFeatures::empty()
    }

    fn enumerate_adapters(&self, _backends: wgpu::Backends) -> Pin<Box<dyn EnumerateAdapterFuture>> {
        Box::pin(ready(vec![DispatchAdapter::custom(Adaptador)]))
    }
}

#[derive(Debug)]
pub struct Adaptador;

impl AdapterInterface for Adaptador {
    fn request_device(&self, desc: &wgpu::DeviceDescriptor<'_>) -> Pin<Box<dyn RequestDeviceFuture>> {
        if !FUNCIONES.contains(desc.required_features) {
            let faltan = desc.required_features - FUNCIONES;
            return Box::pin(ready(Err(wgpu::RequestDeviceError::from_message(format!("wgpu-dk no tiene {faltan:?}")))));
        }
        nativo::abrir();
        let estado = Arc::new(Estado::default());
        let device = DispatchDevice::custom(Dispositivo(estado.clone()));
        let queue = DispatchQueue::custom(Cola(estado));
        Box::pin(ready(Ok((device, queue))))
    }

    fn is_surface_supported(&self, _surface: &DispatchSurface) -> bool {
        true
    }

    fn features(&self) -> wgpu::Features {
        FUNCIONES
    }

    fn limits(&self) -> wgpu::Limits {
        LIMITES
    }

    fn downlevel_capabilities(&self) -> wgpu::DownlevelCapabilities {
        nivel_bajo()
    }

    fn get_info(&self) -> wgpu::AdapterInfo {
        info()
    }

    fn get_texture_format_features(&self, format: wgpu::TextureFormat) -> wgpu::TextureFormatFeatures {
        use wgpu::TextureUsages as U;
        let mut allowed_usages = U::COPY_SRC | U::COPY_DST | U::TEXTURE_BINDING;
        if !format.is_compressed() {
            allowed_usages |= U::RENDER_ATTACHMENT;
        }
        wgpu::TextureFormatFeatures {
            allowed_usages,
            flags: wgpu::TextureFormatFeatureFlags::FILTERABLE | wgpu::TextureFormatFeatureFlags::BLENDABLE,
        }
    }

    fn get_presentation_timestamp(&self) -> wgpu::PresentationTimestamp {
        wgpu::PresentationTimestamp::INVALID_TIMESTAMP
    }

    fn cooperative_matrix_properties(&self) -> Vec<wgpu::wgt::CooperativeMatrixProperties> {
        Vec::new()
    }
}

// ------------------------------------------------------------------------------------------------
// Dispositivo y cola

/// Lo que comparten el dispositivo y la cola.
#[derive(Debug, Default)]
pub(crate) struct Estado {
    envios: AtomicU64,
}

#[derive(Debug)]
pub struct Dispositivo(Arc<Estado>);

impl DeviceInterface for Dispositivo {
    fn features(&self) -> wgpu::Features {
        FUNCIONES
    }

    fn limits(&self) -> wgpu::Limits {
        LIMITES
    }

    fn adapter_info(&self) -> wgpu::AdapterInfo {
        info()
    }

    fn create_shader_module(&self, desc: wgpu::ShaderModuleDescriptor<'_>, _checks: wgpu::ShaderRuntimeChecks) -> DispatchShaderModule {
        let wgsl = match desc.source {
            wgpu::ShaderSource::Wgsl(s) => s.into_owned(),
            _ => {
                sin_soporte("shaders que no son WGSL");
                String::new()
            }
        };
        DispatchShaderModule::custom(ModuloShader(Arc::new(ShaderDk::nuevo(wgsl, desc.label))))
    }

    unsafe fn create_shader_module_passthrough(&self, _desc: &wgpu::ShaderModuleDescriptorPassthrough<'_>) -> DispatchShaderModule {
        sin_soporte("shaders passthrough");
        DispatchShaderModule::custom(ModuloShader(Arc::new(ShaderDk::nuevo(String::new(), None))))
    }

    fn create_bind_group_layout(&self, desc: &wgpu::BindGroupLayoutDescriptor<'_>) -> DispatchBindGroupLayout {
        DispatchBindGroupLayout::custom(DisposicionDeGrupo(Arc::new(DisposicionDk { entradas: desc.entries.to_vec() })))
    }

    fn create_bind_group(&self, desc: &wgpu::BindGroupDescriptor<'_>) -> DispatchBindGroup {
        let disposicion = nuestro!(desc.layout, DisposicionDeGrupo).0.clone();
        let mut entradas = Vec::with_capacity(desc.entries.len());
        for e in desc.entries {
            let recurso = match &e.resource {
                wgpu::BindingResource::Buffer(b) => Ligado::Buffer {
                    buffer: nuestro!(b.buffer, Buffer).0.clone(),
                    desde: b.offset,
                    tam: b.size.map(|s| s.get()),
                },
                wgpu::BindingResource::Sampler(s) => Ligado::Sampler(nuestro!(s, Muestreador).0.clone()),
                wgpu::BindingResource::TextureView(v) => Ligado::Vista(nuestro!(v, Vista).0.clone()),
                _ => {
                    sin_soporte("bind groups con arreglos o estructuras de aceleración");
                    continue;
                }
            };
            entradas.push((e.binding, recurso));
        }
        // Plan 6b, E4a: en orden de binding (el de los desplazamientos dinámicos) y con cuáles son
        // dinámicos, una vez acá y no en cada dibujo que lo ata.
        entradas.sort_by_key(|(b, _)| *b);
        let dinamicos = entradas
            .iter()
            .map(|(b, _)| {
                disposicion.entradas.iter().any(|e| {
                    e.binding == *b && matches!(e.ty, wgpu::BindingType::Buffer { has_dynamic_offset: true, .. })
                })
            })
            .collect();
        DispatchBindGroup::custom(GrupoLigado(Arc::new(BindGroupDk { disposicion, entradas, dinamicos })))
    }

    fn create_pipeline_layout(&self, desc: &wgpu::PipelineLayoutDescriptor<'_>) -> DispatchPipelineLayout {
        let grupos = desc
            .bind_group_layouts
            .iter()
            .map(|g| g.map(|g| nuestro!(g, DisposicionDeGrupo).0.clone()))
            .collect();
        let grupos: Vec<_> = grupos;
        let ranuras = crate::shaders::ranuras(&grupos, desc.immediate_size);
        DispatchPipelineLayout::custom(DisposicionDePipeline(Arc::new(DisposicionPipelineDk {
            grupos,
            inmediatos: desc.immediate_size,
            ranuras,
        })))
    }

    fn create_render_pipeline(&self, desc: &wgpu::RenderPipelineDescriptor<'_>) -> DispatchRenderPipeline {
        stats::sumar(stats::PIPELINES, 1);
        let buffers = desc
            .vertex
            .buffers
            .iter()
            .map(|b| {
                b.as_ref().map(|b| BufferDeVertices {
                    paso: b.array_stride,
                    modo: b.step_mode,
                    atributos: b.attributes.to_vec(),
                })
            })
            .collect();
        let fragmento = desc.fragment.as_ref().map(|f| Etapa {
            modulo: nuestro!(f.module, ModuloShader).0.clone(),
            entrada: f.entry_point.map(str::to_string),
        });
        let mut pipeline = PipelineDk {
            disposicion: desc.layout.map(|l| nuestro!(l, DisposicionDePipeline).0.clone()),
            vertices: Some(Etapa {
                modulo: nuestro!(desc.vertex.module, ModuloShader).0.clone(),
                entrada: desc.vertex.entry_point.map(str::to_string),
            }),
            buffers,
            fragmento,
            destinos: desc.fragment.as_ref().map(|f| f.targets.to_vec()).unwrap_or_default(),
            primitiva: desc.primitive,
            profundidad: desc.depth_stencil.clone(),
            multimuestreo: desc.multisample,
            alfa: crate::alfa(),
            computo: None,
            previa: Default::default(),
            nativo: Default::default(),
        };
        pipeline.previa = crate::previa::clase(&pipeline);
        pipeline.nativo = crate::pipelines::crear(&pipeline);
        DispatchRenderPipeline::custom(Pipeline(Arc::new(pipeline)))
    }

    fn create_mesh_pipeline(&self, _desc: &wgpu::MeshPipelineDescriptor<'_>) -> DispatchRenderPipeline {
        sin_soporte("mesh shaders");
        DispatchRenderPipeline::custom(Pipeline(Arc::new(PipelineDk::vacio())))
    }

    fn create_compute_pipeline(&self, desc: &wgpu::ComputePipelineDescriptor<'_>) -> DispatchComputePipeline {
        stats::sumar(stats::PIPELINES, 1);
        let mut pipeline = PipelineDk::vacio();
        pipeline.disposicion = desc.layout.map(|l| nuestro!(l, DisposicionDePipeline).0.clone());
        pipeline.computo = Some(Etapa {
            modulo: nuestro!(desc.module, ModuloShader).0.clone(),
            entrada: desc.entry_point.map(str::to_string),
        });
        pipeline.nativo = crate::pipelines::crear(&pipeline);
        DispatchComputePipeline::custom(Pipeline(Arc::new(pipeline)))
    }

    unsafe fn create_pipeline_cache(&self, _desc: &wgpu::PipelineCacheDescriptor<'_>) -> DispatchPipelineCache {
        // La caché de verdad es la de los `.dksh` en la SD (paso 4), no la de wgpu.
        DispatchPipelineCache::custom(CacheDePipelines)
    }

    fn create_buffer(&self, desc: &wgpu::BufferDescriptor<'_>) -> DispatchBuffer {
        DispatchBuffer::custom(Buffer(BufferDk::nuevo(desc.size, desc.usage, desc.mapped_at_creation)))
    }

    fn create_texture(&self, desc: &wgpu::TextureDescriptor<'_>) -> DispatchTexture {
        let nativa = textura_nativa(desc.size, desc.mip_level_count, desc.sample_count, desc.dimension, desc.format, desc.usage, 0);
        DispatchTexture::custom(Textura(Arc::new(TextureDk {
            tam: desc.size,
            mips: desc.mip_level_count,
            muestras: desc.sample_count,
            dimension: desc.dimension,
            formato: desc.format,
            uso: desc.usage,
            de_la_pantalla: None,
            nativa,
            propia: true,
        })))
    }

    fn create_external_texture(&self, _desc: &wgpu::ExternalTextureDescriptor<'_>, _planes: &[&wgpu::TextureView]) -> DispatchExternalTexture {
        unimplemented!("wgpu-dk: texturas externas (nv-rs no las usa)")
    }

    fn create_blas(&self, _desc: &wgpu::CreateBlasDescriptor<'_>, _sizes: wgpu::BlasGeometrySizeDescriptors) -> (Option<u64>, DispatchBlas) {
        unimplemented!("wgpu-dk: raytracing (nv-rs no lo usa)")
    }

    fn create_tlas(&self, _desc: &wgpu::CreateTlasDescriptor<'_>) -> DispatchTlas {
        unimplemented!("wgpu-dk: raytracing (nv-rs no lo usa)")
    }

    fn create_sampler(&self, desc: &wgpu::SamplerDescriptor<'_>) -> DispatchSampler {
        DispatchSampler::custom(Muestreador(Arc::new(SamplerDk { desc: desc.map_label(|_| ()), slot: muestreador_nativo(desc) })))
    }

    fn create_query_set(&self, desc: &wgpu::QuerySetDescriptor<'_>) -> DispatchQuerySet {
        DispatchQuerySet::custom(Consultas(Arc::new(QuerySetDk { tipo: desc.ty, cuantas: desc.count })))
    }

    fn create_command_encoder(&self, _desc: &wgpu::CommandEncoderDescriptor<'_>) -> DispatchCommandEncoder {
        DispatchCommandEncoder::custom(Codificador::default())
    }

    fn create_render_bundle_encoder(&self, _desc: &wgpu::RenderBundleEncoderDescriptor<'_>) -> DispatchRenderBundleEncoder {
        unimplemented!("wgpu-dk: render bundles (nv-rs no los usa)")
    }

    fn set_device_lost_callback(&self, _cb: BoxDeviceLostCallback) {}

    fn on_uncaptured_error(&self, _handler: Arc<dyn wgpu::UncapturedErrorHandler>) {}

    fn push_error_scope(&self, _filter: wgpu::ErrorFilter) -> u32 {
        0
    }

    fn pop_error_scope(&self, _index: u32) -> Pin<Box<dyn PopErrorScopeFuture>> {
        Box::pin(ready(None))
    }

    unsafe fn start_graphics_debugger_capture(&self) {}

    unsafe fn stop_graphics_debugger_capture(&self) {}

    fn poll(&self, poll_type: wgpu::wgt::PollType<u64>) -> Result<wgpu::PollStatus, wgpu::PollError> {
        if poll_type.is_wait() {
            nativo::esperar_todo();
            return Ok(wgpu::PollStatus::QueueEmpty);
        }
        nativo::recoger();
        Ok(if nativo::hay_pendiente() { wgpu::PollStatus::Poll } else { wgpu::PollStatus::QueueEmpty })
    }

    fn get_internal_counters(&self) -> wgpu::InternalCounters {
        wgpu::InternalCounters::default()
    }

    fn generate_allocator_report(&self) -> Option<wgpu::AllocatorReport> {
        None
    }

    fn destroy(&self) {}
}

#[derive(Debug)]
pub struct Cola(Arc<Estado>);

impl QueueInterface for Cola {
    fn write_buffer(&self, buffer: &DispatchBuffer, offset: wgpu::BufferAddress, data: &[u8]) {
        BufferDk::escribir(&nuestro!(buffer, Buffer).0, offset, data);
    }

    fn create_staging_buffer(&self, size: wgpu::BufferSize) -> Option<DispatchQueueWriteBuffer> {
        Some(DispatchQueueWriteBuffer::custom(Intermedio(vec![0; size.get() as usize])))
    }

    fn validate_write_buffer(&self, buffer: &DispatchBuffer, offset: wgpu::BufferAddress, size: wgpu::BufferSize) -> Option<()> {
        (offset + size.get() <= nuestro!(buffer, Buffer).0.tam).then_some(())
    }

    fn write_staging_buffer(&self, buffer: &DispatchBuffer, offset: wgpu::BufferAddress, staging: &DispatchQueueWriteBuffer) {
        let datos = &nuestro!(staging, Intermedio).0;
        BufferDk::escribir(&nuestro!(buffer, Buffer).0, offset, datos);
    }

    fn write_texture(&self, texture: wgpu::TexelCopyTextureInfo<'_>, data: &[u8], layout: wgpu::TexelCopyBufferLayout, size: wgpu::Extent3d) {
        stats::sumar(stats::COPIAS, 1);
        let textura = nuestro!(texture.texture, Textura).0.clone();
        if textura.nativa == 0 || size.width == 0 || size.height == 0 || size.depth_or_array_layers == 0 {
            return;
        }
        let destino = CopiaDeTextura { textura, mip: texture.mip_level, origen: texture.origin, aspecto: texture.aspect };
        match crate::memoria::textura(destino, data, layout, size) {
            Some(e) => {
                if crate::memoria::anotar(e) {
                    crate::ejecutar::vaciar();
                }
            }
            None => sin_soporte("write_texture con datos cortos o formato sin bloque copiable"),
        }
    }

    fn submit(&self, command_buffers: &mut dyn Iterator<Item = DispatchCommandBuffer>) -> u64 {
        let mut listas = Vec::new();
        for cb in command_buffers {
            let lista = std::mem::take(&mut *nuestro!(cb, ListaDeComandos).0.lock().unwrap());
            for c in &lista {
                stats::sumar(stats::DRAWS, c.dibujos());
                if matches!(c, Comando::Pasada(_)) {
                    stats::sumar(stats::PASADAS, 1);
                }
            }
            listas.push(lista);
        }
        crate::ejecutar::enviar(listas);
        stats::sumar(stats::SUBMIT, 1);
        self.0.envios.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn get_timestamp_period(&self) -> f32 {
        // El reloj de la GPU de la Switch cuenta a 19,2 MHz.
        1e9 / 19_200_000.0
    }

    fn on_submitted_work_done(&self, callback: BoxSubmittedWorkDoneCallback) {
        nativo::cuando_termine(callback);
    }

    fn compact_blas(&self, _blas: &DispatchBlas) -> (Option<u64>, DispatchBlas) {
        unimplemented!("wgpu-dk: raytracing (nv-rs no lo usa)")
    }

    fn present(&self, detail: &DispatchSurfaceOutputDetail) {
        stats::sumar(stats::PRESENTES, 1);
        let salida = nuestro!(detail, Salida);
        if salida.cadena == 0 || salida.slot < 0 {
            return;
        }
        #[cfg(target_os = "horizon")]
        {
            use std::sync::atomic::AtomicBool;
            static PRIMERO: AtomicBool = AtomicBool::new(true);
            if unsafe { crate::ffi::dkp_present(nativo::ptr(salida.cadena), salida.slot) } {
                crate::overlay::presented();
                if PRIMERO.swap(false, Ordering::Relaxed) {
                    crate::marca("[wgpu-dk] primer frame presentado");
                }
            } else {
                crate::marca("[wgpu-dk] dkp_present falló");
            }
        }
    }
}

#[derive(Debug)]
pub struct Intermedio(Vec<u8>);

impl QueueWriteBufferInterface for Intermedio {
    fn len(&self) -> usize {
        self.0.len()
    }

    unsafe fn write_slice(&mut self) -> wgpu::WriteOnly<'_, [u8]> {
        wgpu::WriteOnly::from_mut(&mut self.0[..])
    }
}

// ------------------------------------------------------------------------------------------------
// Buffers

#[derive(Debug)]
pub(crate) struct BufferDk {
    pub tam: u64,
    pub uso: wgpu::BufferUsages,
    /// El buffer de `bridge.c`; 0 en la PC o sin memoria.
    pub nativa: Nat,
    /// Su dirección de GPU (0 sin buffer nativo).
    pub direccion: u64,
    /// Su dirección de CPU: los rangos mapeados apuntan acá (0 sin buffer nativo).
    cpu: usize,
    /// Sin buffer nativo (la PC): los bytes en la CPU. Tamaño fijo, los rangos mapeados apuntan acá.
    sombra: Mutex<Box<[u8]>>,
}

impl BufferDk {
    /// Un buffer en cero. Los mapeables o mapeados al crearse se ponen en cero desde la CPU (el
    /// juego los va a escribir ahí); los demás, con un clear de GPU al principio del próximo envío.
    fn nuevo(tam: u64, uso: wgpu::BufferUsages, mapeado: bool) -> Arc<Self> {
        let mapeable = uso.intersects(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE);
        let Some((nativa, direccion, cpu)) = nativo::buffer(tam.max(4), mapeable) else {
            let sombra = Mutex::new(vec![0; tam as usize].into_boxed_slice());
            return Arc::new(Self { tam, uso, nativa: 0, direccion: 0, cpu: 0, sombra });
        };
        let b = Arc::new(Self { tam, uso, nativa, direccion, cpu, sombra: Mutex::new(Box::new([])) });
        if mapeable || mapeado {
            unsafe { std::ptr::write_bytes(cpu as *mut u8, 0, tam as usize) };
        } else {
            // Un clear nunca pasa el tope: no hace falta enviar.
            crate::memoria::anotar(crate::memoria::Escritura::Cero { buffer: b.clone() });
        }
        b
    }

    /// `write_buffer`: en la consola queda pendiente para el próximo envío.
    pub(crate) fn escribir(this: &Arc<Self>, desde: u64, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if this.nativa != 0 {
            let e = crate::memoria::Escritura::Buffer { buffer: this.clone(), desde, datos: bytes.to_vec() };
            if crate::memoria::anotar(e) {
                crate::ejecutar::vaciar();
            }
            return;
        }
        let mut d = this.sombra.lock().unwrap();
        let desde = desde as usize;
        d[desde..desde + bytes.len()].copy_from_slice(bytes);
    }

    #[cfg(test)]
    pub(crate) fn leer(&self, rango: Range<usize>) -> Vec<u8> {
        self.sombra.lock().unwrap()[rango].to_vec()
    }
}

impl Drop for BufferDk {
    fn drop(&mut self) {
        if self.nativa != 0 {
            nativo::tirar(Basura::Buffer(self.nativa));
        }
    }
}

#[derive(Debug)]
pub struct Buffer(pub(crate) Arc<BufferDk>);

impl BufferInterface for Buffer {
    fn map_async(&self, _mode: wgpu::MapMode, _range: Range<wgpu::BufferAddress>, callback: BufferMapCallback) {
        // Listo cuando la GPU termine lo enviado hasta ahora (las copias de vuelta a este buffer).
        nativo::cuando_termine(Box::new(move || callback(Ok(()))));
    }

    fn get_mapped_range(&self, sub_range: Range<wgpu::BufferAddress>) -> Result<DispatchBufferMappedRange, wgpu::MapRangeError> {
        let (inicio, len) = (sub_range.start as usize, (sub_range.end - sub_range.start) as usize);
        let ptr = if self.0.cpu != 0 {
            (self.0.cpu + inicio) as *mut u8
        } else {
            let mut d = self.0.sombra.lock().unwrap();
            d[inicio..inicio + len].as_mut_ptr()
        };
        Ok(DispatchBufferMappedRange::custom(RangoMapeado { ptr, len, _buffer: self.0.clone() }))
    }

    fn unmap(&self) {}

    fn destroy(&self) {}
}

/// Un rango mapeado: apunta a los bytes del buffer, que no se mueven (`Box<[u8]>`) y que el `Arc`
/// mantiene vivos. Las reglas de mapeo de wgpu garantizan que nadie más los toca mientras tanto.
#[derive(Debug)]
pub struct RangoMapeado {
    ptr: *mut u8,
    len: usize,
    _buffer: Arc<BufferDk>,
}

unsafe impl Send for RangoMapeado {}
unsafe impl Sync for RangoMapeado {}

impl BufferMappedRangeInterface for RangoMapeado {
    fn len(&self) -> usize {
        self.len
    }

    unsafe fn read_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }

    unsafe fn write_slice(&mut self) -> wgpu::WriteOnly<'_, [u8]> {
        wgpu::WriteOnly::from_mut(unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) })
    }
}

// ------------------------------------------------------------------------------------------------
// Texturas, vistas y muestreadores

#[derive(Debug)]
pub(crate) struct TextureDk {
    pub tam: wgpu::Extent3d,
    pub mips: u32,
    pub muestras: u32,
    pub dimension: wgpu::TextureDimension,
    pub formato: wgpu::TextureFormat,
    pub uso: wgpu::TextureUsages,
    /// Para las imágenes de la cadena de presentación: cuál es.
    pub de_la_pantalla: Option<u32>,
    /// La imagen de deko3d (`dkp_texture`); 0 en la PC o con un formato sin soporte.
    pub nativa: Nat,
    /// Si la libera esta textura al soltarse (las de la cadena las libera la cadena).
    pub propia: bool,
}

impl Drop for TextureDk {
    fn drop(&mut self) {
        if self.propia && self.nativa != 0 {
            nativo::tirar(Basura::Textura(self.nativa));
        }
    }
}

/// Los render targets de color con compresión del hardware; `NVSW_COMPRESION=0` la apaga. Encendida desde la b258: con la
/// b256 dio +2 a +4 % en celdas e interiores, y la misma imagen. b254: sólo los
/// de color, como la swapchain: la unidad de texturas no lee la profundidad comprimida, y para leerla hay que
/// descomprimirla antes (`dkCmdBufResolveDepthValues`), que acá no se hace.
pub(crate) fn compresion() -> bool {
    static SI: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| !std::env::var("NVSW_COMPRESION").is_ok_and(|v| v.trim() == "0"));
    *SI
}

/// La imagen de deko3d para una textura (como `create_texture` del puente del port anterior).
pub(crate) fn textura_nativa(
    size: wgpu::Extent3d,
    mips: u32,
    muestras: u32,
    dimension: wgpu::TextureDimension,
    formato: wgpu::TextureFormat,
    uso: wgpu::TextureUsages,
    flags_extra: u32,
) -> Nat {
    let Some(ctx) = nativo::ctx() else {
        return 0;
    };
    use crate::{conv, dk};
    let Some((format, _)) = conv::texture_format(formato) else {
        sin_soporte(&format!("formato de textura {formato:?}"));
        return 0;
    };
    let storage = uso.contains(wgpu::TextureUsages::STORAGE_BINDING);
    let multisampled = muestras > 1;
    let (ty, width, height, depth) = match dimension {
        wgpu::TextureDimension::D1 if size.depth_or_array_layers > 1 => (dk::DkImageType_1DArray, size.width, size.depth_or_array_layers, 1),
        wgpu::TextureDimension::D1 => (dk::DkImageType_1D, size.width, 1, 1),
        wgpu::TextureDimension::D2 if size.depth_or_array_layers > 1 => {
            (conv::array_image_type(size.depth_or_array_layers, multisampled), size.width, size.height, size.depth_or_array_layers)
        }
        wgpu::TextureDimension::D2 => (if multisampled { dk::DkImageType_2DMS } else { dk::DkImageType_2D }, size.width, size.height, 1),
        wgpu::TextureDimension::D3 => (dk::DkImageType_3D, size.width, size.height, size.depth_or_array_layers),
    };
    let traits = dk::FORMAT_TRAIT_FLAGS[format as usize];
    let mut flags = flags_extra;
    if uso.contains(wgpu::TextureUsages::RENDER_ATTACHMENT) {
        flags |= dk::DkImageFlags_UsageRender;
        if traits & dk::FormatTraitFlags_CanUse2DEngine != 0 && dimension == wgpu::TextureDimension::D2 {
            flags |= dk::DkImageFlags_Usage2DEngine;
        }
    }
    if storage {
        flags |= dk::DkImageFlags_UsageLoadStore;
    } else if uso.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        && dimension == wgpu::TextureDimension::D2
        && !formato.is_depth_stencil_format()
        && compresion()
    {
        // Plan 6b, E4c: compresión del hardware en los render targets de color (como la swapchain y los
        // ejemplos de deko3d): menos ancho de banda en las pasadas que leen y escriben pantallas enteras
        // (el desenfoque del Pip-Boy). Sin validar en la consola: a pedido.
        flags |= dk::DkImageFlags_HwCompression;
    }
    let desc = crate::ffi::TextureDesc { ty, format, flags, width, height, depth, mips, samples: muestras };
    #[cfg(target_os = "horizon")]
    {
        let t = unsafe { crate::ffi::dkp_texture(nativo::ptr(ctx), &desc) } as Nat;
        if t == 0 {
            crate::marca(&format!("[wgpu-dk] sin memoria para una imagen {width}x{height}x{depth} ({formato:?})"));
        }
        t
    }
    #[cfg(not(target_os = "horizon"))]
    {
        let _ = (ctx, desc);
        0
    }
}

#[derive(Debug)]
pub struct Textura(pub(crate) Arc<TextureDk>);

impl TextureInterface for Textura {
    fn create_view(&self, desc: &wgpu::TextureViewDescriptor<'_>) -> DispatchTextureView {
        let (nativa, slot, slot_storage) = vista_nativa(&self.0, desc);
        DispatchTextureView::custom(Vista(Arc::new(VistaDk { textura: self.0.clone(), desc: desc.map_label(|_| ()), nativa, slot, slot_storage })))
    }

    fn destroy(&self) {}
}

#[derive(Debug)]
pub(crate) struct VistaDk {
    pub textura: Arc<TextureDk>,
    pub desc: wgpu::wgt::TextureViewDescriptor<()>,
    /// La vista de deko3d (`dkp_view`) y sus descriptores (muestreo, almacenamiento; -1 sin).
    pub nativa: Nat,
    pub slot: i32,
    pub slot_storage: i32,
}

impl Drop for VistaDk {
    fn drop(&mut self) {
        if self.nativa != 0 {
            nativo::tirar(Basura::Vista(self.nativa));
        }
    }
}

/// La vista de deko3d de `textura` (como `create_texture_view` del puente anterior).
fn vista_nativa(textura: &TextureDk, desc: &wgpu::TextureViewDescriptor<'_>) -> (Nat, i32, i32) {
    if textura.nativa == 0 {
        return (0, -1, -1);
    }
    use crate::{conv, dk};
    let formato = desc.format.unwrap_or(textura.formato);
    let Some((format, _)) = conv::texture_format(formato) else {
        sin_soporte(&format!("formato de vista {formato:?}"));
        return (0, -1, -1);
    };
    let capas_tex = if textura.dimension == wgpu::TextureDimension::D3 { 1 } else { textura.tam.depth_or_array_layers.max(1) };
    let dimension = desc.dimension.unwrap_or(match textura.dimension {
        wgpu::TextureDimension::D1 => wgpu::TextureViewDimension::D1,
        wgpu::TextureDimension::D2 if capas_tex > 1 => wgpu::TextureViewDimension::D2Array,
        wgpu::TextureDimension::D2 => wgpu::TextureViewDimension::D2,
        wgpu::TextureDimension::D3 => wgpu::TextureViewDimension::D3,
    });
    let capas = desc.array_layer_count.unwrap_or(capas_tex - desc.base_array_layer);
    let mips = desc.mip_level_count.unwrap_or(textura.mips - desc.base_mip_level);
    let tres_d = dimension == wgpu::TextureViewDimension::D3;
    let uso = desc.usage.unwrap_or(textura.uso);
    let v = crate::ffi::ViewDesc {
        ty: conv::view_type(dimension, textura.muestras > 1),
        format: if formato == textura.formato { 0 } else { format },
        ds_source: if desc.aspect == wgpu::TextureAspect::StencilOnly { dk::DkDsSource_Stencil } else { dk::DkDsSource_Depth },
        layer_offset: if tres_d { 0 } else { desc.base_array_layer },
        layer_count: if tres_d { 0 } else { capas },
        mip_offset: desc.base_mip_level,
        mip_count: mips,
        swizzle: crate::canales(),
        descriptor: u32::from(uso.contains(wgpu::TextureUsages::TEXTURE_BINDING))
            | if uso.contains(wgpu::TextureUsages::STORAGE_BINDING) { 2 } else { 0 },
    };
    #[cfg(target_os = "horizon")]
    {
        let n = unsafe { crate::ffi::dkp_view(nativo::ptr(textura.nativa), &v) } as Nat;
        if n == 0 {
            crate::marca("[wgpu-dk] una vista no se pudo hacer (sin descriptores)");
            return (0, -1, -1);
        }
        let (mut slot, mut storage) = (-1, -1);
        unsafe { crate::ffi::dkp_view_slots(nativo::ptr(n), &mut slot, &mut storage) };
        (n, slot, storage)
    }
    #[cfg(not(target_os = "horizon"))]
    {
        let _ = v;
        (0, -1, -1)
    }
}

#[derive(Debug)]
pub struct Vista(pub(crate) Arc<VistaDk>);

impl TextureViewInterface for Vista {}

#[derive(Debug)]
pub(crate) struct SamplerDk {
    pub desc: wgpu::wgt::SamplerDescriptor<()>,
    /// Paso 5: su ranura en los descriptores de deko3d (`dkp_sampler`); -1 sin.
    pub slot: i32,
}

impl Drop for SamplerDk {
    fn drop(&mut self) {
        if self.slot >= 0 {
            nativo::tirar(Basura::Muestreador(self.slot));
        }
    }
}

/// Plan 6b, E4c: `NVSW_ANISO_MAX=N` (1 a 16) topa la anisotropía que pide el juego (o
/// `NV_WGPU_ANISOTROPY`); por omisión sin tope. Para medir cuánto de la GPU se va en eso (la sospecha
/// del desenfoque del Pip-Boy, 60 ms en un dibujo).
fn aniso_max() -> u16 {
    static TOPE: std::sync::LazyLock<u16> = std::sync::LazyLock::new(|| {
        std::env::var("NVSW_ANISO_MAX").ok().and_then(|v| v.trim().parse::<u16>().ok()).map_or(16, |n| n.clamp(1, 16))
    });
    *TOPE
}

/// El muestreador de deko3d (como `create_sampler` del puente). -1 en la PC o sin ranuras libres.
fn muestreador_nativo(d: &wgpu::SamplerDescriptor<'_>) -> i32 {
    let Some(ctx) = nativo::ctx() else {
        return -1;
    };
    use crate::{conv, dk};
    let n = crate::ffi::SamplerDesc {
        min_filter: conv::filter(d.min_filter),
        mag_filter: conv::filter(d.mag_filter),
        mip_filter: conv::mip_filter(d.mipmap_filter),
        wrap: [d.address_mode_u, d.address_mode_v, d.address_mode_w].map(conv::wrap),
        lod_min: d.lod_min_clamp,
        lod_max: d.lod_max_clamp,
        lod_bias: 0.0,
        compare_enable: u32::from(d.compare.is_some()),
        compare_op: d.compare.map_or(dk::DkCompareOp_Less, conv::compare),
        border: conv::border(d.border_color),
        max_anisotropy: f32::from(d.anisotropy_clamp.min(aniso_max())),
    };
    #[cfg(target_os = "horizon")]
    {
        let s = unsafe { crate::ffi::dkp_sampler(nativo::ptr(ctx), &n) };
        if s < 0 {
            crate::marca("[wgpu-dk] sin ranuras para un muestreador");
        }
        s
    }
    #[cfg(not(target_os = "horizon"))]
    {
        let _ = (ctx, n);
        -1
    }
}

#[derive(Debug)]
pub struct Muestreador(pub(crate) Arc<SamplerDk>);

impl SamplerInterface for Muestreador {}

// ------------------------------------------------------------------------------------------------
// Shaders, grupos y pipelines

#[derive(Debug)]
pub(crate) struct ShaderDk {
    /// El WGSL que arma d3d9-wgpu.
    pub wgsl: String,
    etiqueta: Option<String>,
    /// Plan 6b, E2a: la huella del WGSL, para la caché previa a naga (`shader_cache::previa`).
    pub huella: u128,
    /// Paso 4: el módulo de naga ya validado (`None` si no pasó). Con la caché previa se parsea
    /// recién cuando un pipeline no encuentra su programa hecho.
    naga: std::sync::OnceLock<Option<crate::shaders::Modulo>>,
}

#[derive(Debug)]
pub struct ModuloShader(pub(crate) Arc<ShaderDk>);

impl ShaderModuleInterface for ModuloShader {
    fn get_compilation_info(&self) -> Pin<Box<dyn ShaderCompilationInfoFuture>> {
        Box::pin(ready(wgpu::CompilationInfo { messages: Vec::new() }))
    }
}

#[derive(Debug)]
pub(crate) struct DisposicionDk {
    pub entradas: Vec<wgpu::BindGroupLayoutEntry>,
}

#[derive(Debug)]
pub struct DisposicionDeGrupo(pub(crate) Arc<DisposicionDk>);

impl BindGroupLayoutInterface for DisposicionDeGrupo {}

#[derive(Debug)]
pub(crate) enum Ligado {
    Buffer { buffer: Arc<BufferDk>, desde: u64, tam: Option<u64> },
    Sampler(Arc<SamplerDk>),
    Vista(Arc<VistaDk>),
}

#[derive(Debug)]
pub(crate) struct BindGroupDk {
    pub disposicion: Arc<DisposicionDk>,
    /// En orden de binding.
    pub entradas: Vec<(u32, Ligado)>,
    /// Si cada entrada es un buffer con desplazamiento dinámico.
    pub dinamicos: Vec<bool>,
}

#[derive(Debug)]
pub struct GrupoLigado(pub(crate) Arc<BindGroupDk>);

impl BindGroupInterface for GrupoLigado {}

#[derive(Debug)]
pub(crate) struct DisposicionPipelineDk {
    pub grupos: Vec<Option<Arc<DisposicionDk>>>,
    pub inmediatos: u32,
    /// Paso 4: la ranura de deko3d de cada entrada, por etapa.
    pub ranuras: crate::shaders::Ranuras,
}

#[derive(Debug)]
pub struct DisposicionDePipeline(pub(crate) Arc<DisposicionPipelineDk>);

impl PipelineLayoutInterface for DisposicionDePipeline {}

#[derive(Debug)]
pub(crate) struct Etapa {
    pub modulo: Arc<ShaderDk>,
    pub entrada: Option<String>,
}

#[derive(Debug)]
pub(crate) struct BufferDeVertices {
    pub paso: u64,
    pub modo: wgpu::VertexStepMode,
    pub atributos: Vec<wgpu::VertexAttribute>,
}

#[derive(Debug)]
pub(crate) struct PipelineDk {
    pub disposicion: Option<Arc<DisposicionPipelineDk>>,
    pub vertices: Option<Etapa>,
    pub buffers: Vec<Option<BufferDeVertices>>,
    pub fragmento: Option<Etapa>,
    pub destinos: Vec<Option<wgpu::ColorTargetState>>,
    pub primitiva: wgpu::PrimitiveState,
    pub profundidad: Option<wgpu::DepthStencilState>,
    pub multimuestreo: wgpu::MultisampleState,
    /// La prueba de alfa de la GPU ([`crate::con_alfa`]): comparación y referencia.
    pub alfa: Option<(u32, f32)>,
    pub computo: Option<Etapa>,
    /// b222: qué puede hacer con él la pasada previa de profundidad.
    pub previa: crate::previa::Clase,
    /// Paso 4: el pipeline de deko3d y las texturas combinadas de sus programas.
    pub nativo: crate::pipelines::Nativo,
}

impl Drop for PipelineDk {
    fn drop(&mut self) {
        let n = self.nativo.nativa;
        if n != 0 {
            nativo::tirar(if self.nativo.computo { Basura::PipelineDeComputo(n) } else { Basura::Pipeline(n) });
        }
    }
}

impl ShaderDk {
    fn nuevo(wgsl: String, etiqueta: Option<&str>) -> Self {
        let d = Self {
            huella: crate::shader_cache::huella(&wgsl),
            wgsl,
            etiqueta: etiqueta.map(str::to_owned),
            naga: std::sync::OnceLock::new(),
        };
        // Sin la caché previa, naga al crear el módulo, como antes.
        if !crate::shader_cache::previa_activa() {
            d.naga();
        }
        d
    }

    /// El módulo de naga (parseado y validado la primera vez que se pide).
    pub(crate) fn naga(&self) -> Option<&crate::shaders::Modulo> {
        use std::sync::atomic::AtomicU32;
        static MALOS: AtomicU32 = AtomicU32::new(0);
        self.naga
            .get_or_init(|| {
                if self.wgsl.is_empty() {
                    return None;
                }
                match crate::shaders::parsear(&self.wgsl) {
                    Ok(m) => Some(m),
                    Err(e) => {
                        let n = MALOS.fetch_add(1, Ordering::Relaxed) + 1;
                        if n <= 10 {
                            let primera = e.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
                            crate::marca(&format!(
                                "[wgpu-dk] shader {} no valida en naga: {primera}",
                                self.etiqueta.as_deref().unwrap_or("sin nombre")
                            ));
                        }
                        None
                    }
                }
            })
            .as_ref()
    }
}

impl PipelineDk {
    fn vacio() -> Self {
        Self {
            disposicion: None,
            vertices: None,
            buffers: Vec::new(),
            fragmento: None,
            destinos: Vec::new(),
            primitiva: wgpu::PrimitiveState::default(),
            profundidad: None,
            multimuestreo: wgpu::MultisampleState::default(),
            alfa: None,
            computo: None,
            previa: Default::default(),
            nativo: Default::default(),
        }
    }

    fn grupo(&self, indice: u32) -> Arc<DisposicionDk> {
        self.disposicion
            .as_ref()
            .and_then(|d| d.grupos.get(indice as usize).cloned().flatten())
            .unwrap_or_else(|| {
                // Disposición automática (sin layout): nv-rs siempre pasa la suya.
                sin_soporte("pipelines con disposición automática");
                Arc::new(DisposicionDk { entradas: Vec::new() })
            })
    }
}

#[derive(Debug)]
pub struct Pipeline(pub(crate) Arc<PipelineDk>);

impl RenderPipelineInterface for Pipeline {
    fn get_bind_group_layout(&self, index: u32) -> DispatchBindGroupLayout {
        DispatchBindGroupLayout::custom(DisposicionDeGrupo(self.0.grupo(index)))
    }
}

impl ComputePipelineInterface for Pipeline {
    fn get_bind_group_layout(&self, index: u32) -> DispatchBindGroupLayout {
        DispatchBindGroupLayout::custom(DisposicionDeGrupo(self.0.grupo(index)))
    }
}

#[derive(Debug)]
pub struct CacheDePipelines;

impl PipelineCacheInterface for CacheDePipelines {
    fn get_data(&self) -> Option<Vec<u8>> {
        None
    }
}

#[derive(Debug)]
pub(crate) struct QuerySetDk {
    pub tipo: wgpu::QueryType,
    pub cuantas: u32,
}

#[derive(Debug)]
pub struct Consultas(pub(crate) Arc<QuerySetDk>);

impl QuerySetInterface for Consultas {
    fn destroy(&self) {}
}

// ------------------------------------------------------------------------------------------------
// Grabación: encoder, pasadas y listas

type Lista = Arc<Mutex<Vec<Comando>>>;

#[derive(Debug, Default)]
pub struct Codificador {
    lista: Lista,
}

impl Codificador {
    fn grabar(&self, c: Comando) {
        self.lista.lock().unwrap().push(c);
    }
}

fn copia_de_textura(t: &wgpu::TexelCopyTextureInfo<'_>) -> CopiaDeTextura {
    CopiaDeTextura { textura: nuestro!(t.texture, Textura).0.clone(), mip: t.mip_level, origen: t.origin, aspecto: t.aspect }
}

impl CommandEncoderInterface for Codificador {
    fn copy_buffer_to_buffer(
        &self,
        source: &DispatchBuffer,
        source_offset: wgpu::BufferAddress,
        destination: &DispatchBuffer,
        destination_offset: wgpu::BufferAddress,
        copy_size: Option<wgpu::BufferAddress>,
    ) {
        let origen = nuestro!(source, Buffer).0.clone();
        let tam = copy_size.unwrap_or(origen.tam - source_offset);
        stats::sumar(stats::COPIAS, 1);
        self.grabar(Comando::CopiarBuffer {
            origen,
            desde: source_offset,
            destino: nuestro!(destination, Buffer).0.clone(),
            hasta: destination_offset,
            tam,
        });
    }

    fn copy_buffer_to_texture(&self, source: wgpu::TexelCopyBufferInfo<'_>, destination: wgpu::TexelCopyTextureInfo<'_>, copy_size: wgpu::Extent3d) {
        stats::sumar(stats::COPIAS, 1);
        self.grabar(Comando::CopiarBufferATextura {
            origen: nuestro!(source.buffer, Buffer).0.clone(),
            disposicion: source.layout,
            destino: copia_de_textura(&destination),
            tam: copy_size,
        });
    }

    fn copy_texture_to_buffer(&self, source: wgpu::TexelCopyTextureInfo<'_>, destination: wgpu::TexelCopyBufferInfo<'_>, copy_size: wgpu::Extent3d) {
        stats::sumar(stats::COPIAS, 1);
        self.grabar(Comando::CopiarTexturaABuffer {
            origen: copia_de_textura(&source),
            destino: nuestro!(destination.buffer, Buffer).0.clone(),
            disposicion: destination.layout,
            tam: copy_size,
        });
    }

    fn copy_texture_to_texture(&self, source: wgpu::TexelCopyTextureInfo<'_>, destination: wgpu::TexelCopyTextureInfo<'_>, copy_size: wgpu::Extent3d) {
        stats::sumar(stats::COPIAS, 1);
        self.grabar(Comando::CopiarTexturaATextura { origen: copia_de_textura(&source), destino: copia_de_textura(&destination), tam: copy_size });
    }

    fn begin_compute_pass(&self, _desc: &wgpu::ComputePassDescriptor<'_>) -> DispatchComputePass {
        DispatchComputePass::custom(PasadaDeComputo { ordenes: Vec::new(), destino: self.lista.clone() })
    }

    fn begin_render_pass(&self, desc: &wgpu::RenderPassDescriptor<'_>) -> DispatchRenderPass {
        let colores = desc
            .color_attachments
            .iter()
            .map(|c| {
                c.as_ref().map(|c| AdjuntoDeColor {
                    vista: nuestro!(c.view, Vista).0.clone(),
                    resolver_en: c.resolve_target.map(|r| nuestro!(r, Vista).0.clone()),
                    ops: c.ops,
                })
            })
            .collect();
        let profundidad = desc.depth_stencil_attachment.as_ref().map(|d| AdjuntoDeProfundidad {
            vista: nuestro!(d.view, Vista).0.clone(),
            profundidad: d.depth_ops,
            stencil: d.stencil_ops,
        });
        if desc.occlusion_query_set.is_some() {
            sin_soporte("consultas de oclusión");
        }
        DispatchRenderPass::custom(PasadaDeRender {
            pasada: Pasada { etiqueta: desc.label.map(str::to_string), colores, profundidad, ordenes: Vec::new() },
            destino: self.lista.clone(),
        })
    }

    fn finish(&mut self) -> DispatchCommandBuffer {
        let lista = std::mem::take(&mut *self.lista.lock().unwrap());
        DispatchCommandBuffer::custom(ListaDeComandos(Mutex::new(lista)))
    }

    fn clear_texture(&self, texture: &DispatchTexture, subresource_range: &wgpu::ImageSubresourceRange) {
        self.grabar(Comando::LimpiarTextura { textura: nuestro!(texture, Textura).0.clone(), rango: *subresource_range });
    }

    fn clear_buffer(&self, buffer: &DispatchBuffer, offset: wgpu::BufferAddress, size: Option<wgpu::BufferAddress>) {
        self.grabar(Comando::LimpiarBuffer { buffer: nuestro!(buffer, Buffer).0.clone(), desde: offset, tam: size });
    }

    fn insert_debug_marker(&self, _label: &str) {}

    fn push_debug_group(&self, _label: &str) {}

    fn pop_debug_group(&self) {}

    fn write_timestamp(&self, query_set: &DispatchQuerySet, query_index: u32) {
        self.grabar(Comando::Timestamp { consultas: nuestro!(query_set, Consultas).0.clone(), indice: query_index });
    }

    fn resolve_query_set(&self, query_set: &DispatchQuerySet, first_query: u32, query_count: u32, destination: &DispatchBuffer, destination_offset: wgpu::BufferAddress) {
        self.grabar(Comando::ResolverConsultas {
            consultas: nuestro!(query_set, Consultas).0.clone(),
            primera: first_query,
            cuantas: query_count,
            destino: nuestro!(destination, Buffer).0.clone(),
            desde: destination_offset,
        });
    }

    fn mark_acceleration_structures_built<'a>(&self, _blas: &mut dyn Iterator<Item = &'a wgpu::Blas>, _tlas: &mut dyn Iterator<Item = &'a wgpu::Tlas>) {
        unimplemented!("wgpu-dk: raytracing (nv-rs no lo usa)")
    }

    fn build_acceleration_structures<'a>(&self, _blas: &mut dyn Iterator<Item = &'a wgpu::BlasBuildEntry<'a>>, _tlas: &mut dyn Iterator<Item = &'a wgpu::Tlas>) {
        unimplemented!("wgpu-dk: raytracing (nv-rs no lo usa)")
    }

    fn transition_resources<'a>(
        &mut self,
        _buffers: &mut dyn Iterator<Item = wgpu::wgt::BufferTransition<&'a DispatchBuffer>>,
        _textures: &mut dyn Iterator<Item = wgpu::wgt::TextureTransition<&'a DispatchTexture>>,
    ) {
        // Las barreras las decide la ejecución; una transición explícita no agrega nada.
    }
}

#[derive(Debug)]
pub struct ListaDeComandos(pub(crate) Mutex<Vec<Comando>>);

impl CommandBufferInterface for ListaDeComandos {}

#[derive(Debug)]
pub struct PasadaDeRender {
    pasada: Pasada,
    destino: Lista,
}

impl PasadaDeRender {
    fn orden(&mut self, o: OrdenDePasada) {
        self.pasada.ordenes.push(o);
    }
}

impl Drop for PasadaDeRender {
    fn drop(&mut self) {
        let pasada = std::mem::take(&mut self.pasada);
        self.destino.lock().unwrap().push(Comando::Pasada(pasada));
    }
}

impl RenderPassInterface for PasadaDeRender {
    fn set_pipeline(&mut self, pipeline: &DispatchRenderPipeline) {
        self.orden(OrdenDePasada::Pipeline(nuestro!(pipeline, Pipeline).0.clone()));
    }

    fn set_bind_group(&mut self, index: u32, bind_group: Option<&DispatchBindGroup>, offsets: &[wgpu::DynamicOffset]) {
        self.orden(OrdenDePasada::BindGroup {
            indice: index,
            grupo: bind_group.map(|g| nuestro!(g, GrupoLigado).0.clone()),
            desplazamientos: offsets.to_vec(),
        });
    }

    fn set_index_buffer(&mut self, buffer: &DispatchBuffer, index_format: wgpu::IndexFormat, offset: wgpu::BufferAddress, size: Option<wgpu::BufferSize>) {
        self.orden(OrdenDePasada::Indices {
            buffer: nuestro!(buffer, Buffer).0.clone(),
            formato: index_format,
            desde: offset,
            tam: size.map(|s| s.get()),
        });
    }

    fn set_vertex_buffer(&mut self, slot: u32, buffer: Option<&DispatchBuffer>, offset: wgpu::BufferAddress, size: Option<wgpu::BufferSize>) {
        self.orden(OrdenDePasada::Vertices {
            ranura: slot,
            buffer: buffer.map(|b| nuestro!(b, Buffer).0.clone()),
            desde: offset,
            tam: size.map(|s| s.get()),
        });
    }

    fn set_immediates(&mut self, offset: u32, data: &[u8]) {
        self.orden(OrdenDePasada::Inmediatos { desde: offset, datos: data.to_vec() });
    }

    fn set_blend_constant(&mut self, color: wgpu::Color) {
        self.orden(OrdenDePasada::ConstanteDeMezcla(color));
    }

    fn set_scissor_rect(&mut self, x: u32, y: u32, width: u32, height: u32) {
        self.orden(OrdenDePasada::Recorte { x, y, ancho: width, alto: height });
    }

    fn set_viewport(&mut self, x: f32, y: f32, width: f32, height: f32, min_depth: f32, max_depth: f32) {
        self.orden(OrdenDePasada::Viewport { x, y, ancho: width, alto: height, z_min: min_depth, z_max: max_depth });
    }

    fn set_stencil_reference(&mut self, reference: u32) {
        self.orden(OrdenDePasada::ReferenciaDeStencil(reference));
    }

    fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) {
        self.orden(OrdenDePasada::Dibujar { vertices, instancias: instances });
    }

    fn draw_indexed(&mut self, indices: Range<u32>, base_vertex: i32, instances: Range<u32>) {
        self.orden(OrdenDePasada::DibujarIndexado { indices, vertice_base: base_vertex, instancias: instances });
    }

    fn draw_mesh_tasks(&mut self, _x: u32, _y: u32, _z: u32) {
        sin_soporte("mesh shaders");
    }

    fn draw_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress) {
        sin_soporte("dibujos indirectos");
    }

    fn draw_indexed_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress) {
        sin_soporte("dibujos indirectos");
    }

    fn draw_mesh_tasks_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress) {
        sin_soporte("mesh shaders");
    }

    fn multi_draw_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress, _n: u32) {
        sin_soporte("dibujos indirectos");
    }

    fn multi_draw_indexed_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress, _n: u32) {
        sin_soporte("dibujos indirectos");
    }

    fn multi_draw_indirect_count(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress, _c: &DispatchBuffer, _co: wgpu::BufferAddress, _m: u32) {
        sin_soporte("dibujos indirectos");
    }

    fn multi_draw_mesh_tasks_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress, _n: u32) {
        sin_soporte("mesh shaders");
    }

    fn multi_draw_indexed_indirect_count(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress, _c: &DispatchBuffer, _co: wgpu::BufferAddress, _m: u32) {
        sin_soporte("dibujos indirectos");
    }

    fn multi_draw_mesh_tasks_indirect_count(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress, _c: &DispatchBuffer, _co: wgpu::BufferAddress, _m: u32) {
        sin_soporte("mesh shaders");
    }

    fn insert_debug_marker(&mut self, _label: &str) {}

    fn push_debug_group(&mut self, _label: &str) {}

    fn pop_debug_group(&mut self) {}

    fn write_timestamp(&mut self, query_set: &DispatchQuerySet, query_index: u32) {
        self.orden(OrdenDePasada::Timestamp { consultas: nuestro!(query_set, Consultas).0.clone(), indice: query_index });
    }

    fn begin_occlusion_query(&mut self, _query_index: u32) {
        sin_soporte("consultas de oclusión");
    }

    fn end_occlusion_query(&mut self) {}

    fn begin_pipeline_statistics_query(&mut self, _q: &DispatchQuerySet, _i: u32) {
        sin_soporte("estadísticas de pipeline");
    }

    fn end_pipeline_statistics_query(&mut self) {}

    fn execute_bundles(&mut self, _bundles: &mut dyn Iterator<Item = &DispatchRenderBundle>) {
        unimplemented!("wgpu-dk: render bundles (nv-rs no los usa)")
    }
}

#[derive(Debug)]
pub struct PasadaDeComputo {
    ordenes: Vec<OrdenDeComputo>,
    destino: Lista,
}

impl Drop for PasadaDeComputo {
    fn drop(&mut self) {
        let ordenes = std::mem::take(&mut self.ordenes);
        self.destino.lock().unwrap().push(Comando::Computo(ordenes));
    }
}

impl ComputePassInterface for PasadaDeComputo {
    fn set_pipeline(&mut self, pipeline: &DispatchComputePipeline) {
        self.ordenes.push(OrdenDeComputo::Pipeline(nuestro!(pipeline, Pipeline).0.clone()));
    }

    fn set_bind_group(&mut self, index: u32, bind_group: Option<&DispatchBindGroup>, offsets: &[wgpu::DynamicOffset]) {
        self.ordenes.push(OrdenDeComputo::BindGroup {
            indice: index,
            grupo: bind_group.map(|g| nuestro!(g, GrupoLigado).0.clone()),
            desplazamientos: offsets.to_vec(),
        });
    }

    fn set_immediates(&mut self, _offset: u32, _data: &[u8]) {
        sin_soporte("inmediatos en cómputo");
    }

    fn insert_debug_marker(&mut self, _label: &str) {}

    fn push_debug_group(&mut self, _label: &str) {}

    fn pop_debug_group(&mut self) {}

    fn write_timestamp(&mut self, _q: &DispatchQuerySet, _i: u32) {}

    fn begin_pipeline_statistics_query(&mut self, _q: &DispatchQuerySet, _i: u32) {}

    fn end_pipeline_statistics_query(&mut self) {}

    fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
        self.ordenes.push(OrdenDeComputo::Despachar([x, y, z]));
    }

    fn dispatch_workgroups_indirect(&mut self, _b: &DispatchBuffer, _o: wgpu::BufferAddress) {
        sin_soporte("cómputo indirecto");
    }

    fn transition_resources<'a>(
        &mut self,
        _buffers: &mut dyn Iterator<Item = wgpu::wgt::BufferTransition<&'a DispatchBuffer>>,
        _textures: &mut dyn Iterator<Item = wgpu::wgt::TextureTransition<&'a DispatchTextureView>>,
    ) {
    }
}

// ------------------------------------------------------------------------------------------------
// Superficie (la cadena de presentación del NWindow)

/// La cadena de presentación de deko3d: sus imágenes las libera ella al soltarse.
#[derive(Debug)]
struct Cadena {
    nativa: Nat,
    imagenes: Vec<Arc<TextureDk>>,
    intervalo: u32,
}

impl Drop for Cadena {
    fn drop(&mut self) {
        // Nada enviado puede seguir dibujando en sus imágenes.
        nativo::esperar_todo();
        #[cfg(target_os = "horizon")]
        unsafe {
            crate::ffi::dkp_swapchain_free(nativo::ptr(self.nativa));
            for t in &self.imagenes {
                if t.nativa != 0 {
                    crate::ffi::dkp_texture_free(nativo::ptr(t.nativa));
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct Superficie {
    /// El `NWindow*` de libnx; en la PC (tests) no hay ventana.
    #[allow(dead_code)]
    ventana: Option<usize>,
    config: Mutex<Option<wgpu::SurfaceConfiguration>>,
    cadena: Mutex<Option<Cadena>>,
    siguiente: AtomicU64,
}

impl Superficie {
    fn nueva(ventana: raw_window_handle::RawWindowHandle) -> Self {
        let ventana = match ventana {
            raw_window_handle::RawWindowHandle::Horizon(h) => Some(h.n_window.as_ptr() as usize),
            _ => None,
        };
        Self { ventana, config: Mutex::new(None), cadena: Mutex::new(None), siguiente: AtomicU64::new(0) }
    }

    /// La cadena para `config` (la anterior se va primero). `None` en la PC o si deko3d la rechaza.
    fn hacer_cadena(&self, config: &wgpu::SurfaceConfiguration) -> Option<Cadena> {
        let ctx = nativo::ctx()?;
        let ventana = self.ventana?;
        let cuantas = (config.desired_maximum_frame_latency + 1).clamp(2, 3);
        let tam = wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 };
        let mut imagenes = Vec::new();
        for i in 0..cuantas {
            let nativa = textura_nativa(
                tam,
                1,
                1,
                wgpu::TextureDimension::D2,
                config.format,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
                crate::dk::DkImageFlags_UsagePresent | crate::dk::DkImageFlags_HwCompression,
            );
            if nativa == 0 {
                crate::marca("[wgpu-dk] la cadena no tiene memoria para sus imágenes");
                return None;
            }
            imagenes.push(Arc::new(TextureDk {
                tam,
                mips: 1,
                muestras: 1,
                dimension: wgpu::TextureDimension::D2,
                formato: config.format,
                uso: config.usage,
                de_la_pantalla: Some(i),
                nativa,
                propia: false,
            }));
        }
        let intervalo = crate::present_interval();
        #[cfg(target_os = "horizon")]
        {
            let raw: Vec<*mut std::ffi::c_void> = imagenes.iter().map(|t| nativo::ptr(t.nativa)).collect();
            let nativa = unsafe {
                crate::ffi::dkp_swapchain(nativo::ptr(ctx), nativo::ptr(ventana), raw.as_ptr(), cuantas, tam.width, tam.height)
            } as Nat;
            if nativa == 0 {
                crate::marca("[wgpu-dk] deko3d rechazó la cadena");
                for t in &imagenes {
                    unsafe { crate::ffi::dkp_texture_free(nativo::ptr(t.nativa)) };
                }
                return None;
            }
            unsafe { crate::ffi::dkp_swapchain_interval(nativo::ptr(nativa), intervalo) };
            crate::marca(&format!("[wgpu-dk] cadena {}x{} de {cuantas} imágenes, {intervalo} vblank(s)", tam.width, tam.height));
            Some(Cadena { nativa, imagenes, intervalo })
        }
        #[cfg(not(target_os = "horizon"))]
        {
            let _ = (ctx, ventana, imagenes, intervalo);
            None
        }
    }
}

const IMAGENES_DE_LA_CADENA: u64 = 2;

impl SurfaceInterface for Superficie {
    fn get_capabilities(&self, _adapter: &DispatchAdapter) -> wgpu::SurfaceCapabilities {
        wgpu::SurfaceCapabilities {
            formats: vec![wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb],
            format_capabilities: [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb]
                .map(|format| wgpu::wgt::SurfaceFormatCapabilities { format, color_spaces: wgpu::wgt::SurfaceColorSpaces::SRGB })
                .to_vec(),
            present_modes: vec![wgpu::PresentMode::Fifo],
            alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        }
    }

    fn configure(&self, _device: &DispatchDevice, config: &wgpu::SurfaceConfiguration) {
        let mut cadena = self.cadena.lock().unwrap();
        *cadena = None;
        *cadena = self.hacer_cadena(config);
        *self.config.lock().unwrap() = Some(config.clone());
    }

    fn get_current_texture(&self) -> (Option<DispatchTexture>, wgpu::SurfaceStatus, DispatchSurfaceOutputDetail) {
        let Some(config) = self.config.lock().unwrap().clone() else {
            return (None, wgpu::SurfaceStatus::Outdated, DispatchSurfaceOutputDetail::custom(Salida { slot: -1, cadena: 0 }));
        };
        if nativo::ctx().is_some() {
            let mut guard = self.cadena.lock().unwrap();
            if guard.is_none() {
                *guard = self.hacer_cadena(&config);
            }
            let Some(cadena) = guard.as_mut() else {
                return (None, wgpu::SurfaceStatus::Lost, DispatchSurfaceOutputDetail::custom(Salida { slot: -1, cadena: 0 }));
            };
            let quiero = crate::present_interval();
            #[cfg(target_os = "horizon")]
            if cadena.intervalo != quiero {
                unsafe { crate::ffi::dkp_swapchain_interval(nativo::ptr(cadena.nativa), quiero) };
            }
            cadena.intervalo = quiero;
            #[cfg(target_os = "horizon")]
            let slot = unsafe { crate::ffi::dkp_acquire(nativo::ptr(cadena.nativa)) };
            #[cfg(not(target_os = "horizon"))]
            let slot = -1;
            if slot < 0 || slot as usize >= cadena.imagenes.len() {
                return (None, wgpu::SurfaceStatus::Timeout, DispatchSurfaceOutputDetail::custom(Salida { slot: -1, cadena: 0 }));
            }
            let textura = cadena.imagenes[slot as usize].clone();
            let salida = Salida { slot, cadena: cadena.nativa };
            return (Some(DispatchTexture::custom(Textura(textura))), wgpu::SurfaceStatus::Good, DispatchSurfaceOutputDetail::custom(salida));
        }
        // En la PC: imágenes descritas, sin memoria.
        let imagen = (self.siguiente.fetch_add(1, Ordering::Relaxed) % IMAGENES_DE_LA_CADENA) as u32;
        let textura = TextureDk {
            tam: wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 },
            mips: 1,
            muestras: 1,
            dimension: wgpu::TextureDimension::D2,
            formato: config.format,
            uso: config.usage,
            de_la_pantalla: Some(imagen),
            nativa: 0,
            propia: false,
        };
        (
            Some(DispatchTexture::custom(Textura(Arc::new(textura)))),
            wgpu::SurfaceStatus::Good,
            DispatchSurfaceOutputDetail::custom(Salida { slot: -1, cadena: 0 }),
        )
    }
}

/// La imagen adquirida: cuál y de qué cadena (0 en la PC).
#[derive(Debug)]
pub struct Salida {
    pub(crate) slot: i32,
    pub(crate) cadena: Nat,
}

impl SurfaceOutputDetailInterface for Salida {
    fn texture_discard(&self) {}

    fn texture_release(&self) {}
}

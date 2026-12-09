// Presentación mínima en deko3d (etapa 3.1): un device, una cola, una swapchain de dos imágenes
// RGBA8 sobre el NWindow de libnx y un clear por frame. Nada de dibujo del juego todavía: el
// objetivo es que salga una imagen a la pantalla y se vea que los frames corren.
//
// Es el camino de `dkp_open`/`dkp_swapchain`/`dkp_acquire`/`dkp_present` del puente de bevy-horizon
// (crates/wgpu_deko3d/native/bridge.c), recortado a lo que hace falta acá: sin comandos en pedazos,
// sin fences propios y sin compilador de shaders (por eso no enlaza UAM ni libstdc++).
#include <deko3d.h>
#include <switch.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Los shaders ya compilados con UAM en el build (build.rs los deja como arreglos de bytes).
#include "shaders_compilados.h"

enum {
    // Dos imágenes: una en pantalla y otra en preparación (vsync 1).
    num_images = 2,
    // Memoria de comandos: un clear por frame son unas pocas palabras.
    cmd_mem_size = 0x8000,
    // Si libnx no dice el tamaño del panel.
    default_width = 1280,
    default_height = 720,
    // La pantalla que el juego cree tener (bloque 27): sus viewports vienen en estas unidades aunque
    // la imagen que se presenta sea mayor. Mismo par que `ANCHO_DEL_JUEGO`/`ALTO_DEL_JUEGO` en
    // `render/mod.rs`.
    juego_ancho = 640,
    juego_alto = 480,
};

// El triángulo del selftest: posición (3 floats) y UV (2 floats) por vértice. El color ya no viene
// del vértice: sale de la textura por el tinte del uniform buffer.
typedef struct {
    float x, y, z;
    float u, v;
} Vertice;

// Lo que va en el uniform buffer; tiene que coincidir con el bloque `Constantes` del shader (std140).
typedef struct {
    float mvp[16];
    float tinte[4];
} Constantes;

enum {
    vertice_floats = 5,
    vertice_bytes = vertice_floats * 4,
    triangulo_vertices = 3,
    // DK_SHADER_CODE_ALIGNMENT: cada shader empieza alineado dentro de la memoria de código.
    shader_alineacion = 0x100,
    // La textura del selftest: un damero de 64x64 con 8 píxeles de lado, RGBA8 lineal en pitch.
    tex_lado = 64,
    tex_celda = 8,
    tex_pitch = tex_lado * 4,
    // Los descriptores (imagen y sampler) van en memoria de GPU, cada uno alineado a 0x20.
    // 0x00: la imagen pitch lineal (damero). 0x20: la block-linear subida por copia. 0x40: la
    // textura que llega del stream del juego (3.2d), que se crea cuando llega su primera subida.
    desc_imagen_lineal = 0,
    desc_imagen_tiled = 0x20,
    desc_imagen_juego = 0x40,
    desc_imagenes = 3,
    desc_sampler = 0x60,
    desc_bytes = 0x100,
    // 3.2f: el techo del lote por frame.
    dibujos_max = 64,
    // Tope de bytes de vértices + índices que se suben en un frame.
    dibujos_bytes_max = 16 * 1024 * 1024,
};

// Un dibujo del lote, con el mismo orden de campos que el `DibujoGpu` de `present.rs` (los dos son
// `repr(C)`): los punteros valen sólo durante la llamada a `nvp_dibujos`.
typedef struct {
    const void *vertices;
    uint32_t vertices_bytes;
    const void *indices;
    uint32_t indices_bytes;
    uint32_t stride, pos_offset, pos_floats, uv_offset, uv_floats;
    uint32_t count, primero;
    int32_t base_vertex;
    // Bloque 21: el `D3DPT_*`; los números de `DkPrimitive` son los mismos (4, 5 y 6).
    uint32_t indice_u32, textura, primitiva;
    float mvp[16];
    // El viewport del juego: x, y, ancho, alto y los planos de profundidad.
    uint32_t vp_x, vp_y, vp_w, vp_h;
    float vp_near, vp_far;
    // El scissor del juego y si el test está prendido.
    int32_t sc_x, sc_y, sc_w, sc_h;
    uint32_t scissor_test;
    // El estado fijo de la Clave, en los números de Direct3D 9.
    uint32_t cull, z_enable, z_write, z_func;
    uint32_t alpha_blend, src_blend, dst_blend, blend_op;
    uint32_t separate_alpha, src_blend_alpha, dst_blend_alpha;
    uint32_t color_write, alpha_test;
} NvpDibujo;

static const Vertice triangulo[triangulo_vertices] = {
    {0.0f, 0.75f, 0.0f, 0.5f, 0.0f},
    {0.75f, -0.65f, 0.0f, 1.0f, 1.0f},
    {-0.75f, -0.65f, 0.0f, 0.0f, 1.0f},
};

// Bloque 32: el cuadro de prueba que dibuja la textura del juego **entera**, 1:1 en la esquina
// superior izquierda. Posiciones ya en NDC (el `mvp` va en identidad) y `uv (0,0)` arriba a la
// izquierda, como el triángulo del selftest: `v` crece hacia abajo. La tira es
// (arriba-izq, arriba-der, abajo-izq, abajo-der), sin vértices degenerados.
static const Vertice cuadro[4] = {
    {-1.0f, 1.0f, 0.0f, 0.0f, 0.0f},
    {1.0f, 1.0f, 0.0f, 1.0f, 0.0f},
    {-1.0f, -1.0f, 0.0f, 0.0f, 1.0f},
    {1.0f, -1.0f, 0.0f, 1.0f, 1.0f},
};

typedef struct {
    DkDevice device;
    DkQueue queue;
    DkMemBlock cmd_mem;
    DkCmdBuf cmd;
    DkMemBlock img_mem[num_images];
    DkImage images[num_images];
    const DkImage *ptrs[num_images];
    DkSwapchain swapchain;
    uint32_t width, height;
    // El pipeline fijo (3.2b): shaders compilados en el build y el triángulo en un memblock.
    DkMemBlock shader_mem;
    DkShader vs, ps;
    DkMemBlock vtx_mem;
    // Bloque 32: el cuadro de prueba de la textura del juego completa, 1:1.
    DkMemBlock cuadro_mem;
    // 3.2c: el uniform buffer, la imagen con su memblock y los descriptores de imagen y sampler.
    DkMemBlock ubo_mem;
    DkMemBlock tex_mem;
    DkImage tex;
    DkMemBlock desc_mem;
    DkGpuAddr desc_imagen_gpu;
    DkGpuAddr desc_sampler_gpu;
    // 3.2c2: una imagen block-linear de verdad, subida desde un staging lineal con
    // `dkCmdBufCopyBufferToImage` y su barrera (el camino que va a usar el juego).
    DkMemBlock staging_mem;
    DkMemBlock tiled_mem;
    DkImage tiled;
    // 3.2d: la primera textura que sube el juego por el stream (nivel 0). Block-linear como la
    // anterior, pero con el tamaño y el formato que trae el juego, y su copia en el frame.
    DkMemBlock juego_mem;
    DkImage juego;
    DkMemBlock juego_staging;
    uint32_t juego_ancho, juego_alto, juego_filas, juego_row;
    /// Bloque 28: bytes por bloque del formato (8 en BC1, 16 en BC2/BC3); 0 si es lineal (32 bits).
    /// Bloque 29: `rowLength` volvió a ir en bytes, así que esto queda sólo para el log (los texels).
    uint32_t juego_bloque;
    bool juego_creada;
    bool juego_copiada;
    // 3.2f: el lote de dibujos del frame, con su estado. Los memblocks se reusan entre frames: sólo
    // se agrandan cuando un dibujo no entra en el que había.
    NvpDibujo lote[dibujos_max];
    DkMemBlock dibujo_vtx_mem[dibujos_max];
    DkMemBlock dibujo_idx_mem[dibujos_max];
    uint32_t dibujo_vtx_cap[dibujos_max];
    uint32_t dibujo_idx_cap[dibujos_max];
    uint32_t dibujos_n;
    // Lo último que se anotó del lote: el log cambia sólo cuando cambia el lote, no en cada frame.
    uint32_t lote_n_log, lote_aceptados_log;
    bool lote_log;
    // 3.2f: la profundidad del frame, para el z de la Clave. Sin ella el test queda apagado.
    DkMemBlock ds_mem;
    DkImage ds;
    DkImageView ds_vista;
    bool ds_lista;
    // La copia va en el comando del primer frame, junto al dibujo: es la forma que va a usar el juego.
    bool copiado;
    // Sólo el primer frame deja rastro: si la consola se cae ahí, deko3d.log dice en qué llamada.
    bool marco_log;
    bool triangulo;
    // Bloque 32/33: el aviso del frame, una sola vez en el log (cuál cuadro se dibuja y el cull).
    bool cuadro_log;
    // Bloque 34: el diagnóstico del dibujo 1 (`mvp` del UBO y binding del vértice), una sola vez.
    bool diag_log;
    // Bloque 36: el viewport y el scissor aplicados al dibujo 1, una sola vez.
    bool vp_log;
    // Bloque 42: el aviso de que la transformación del vértice es literal en el shader.
    bool vert_log;
    // Bloque 46: el escalado del viewport crudo del frame 0 se registra una sola vez.
    bool esc_log;
    // Bloque 48: lo último que aplicó `dibujar_juego` (conteos y el viewport/scissor del índice 0),
    // para el latido de `nvp_frame`. Sólo lectura: no cambia ninguna operación de dibujo.
    uint32_t ult_dibujados, ult_recortados;
    DkViewport ult_vp0;
    DkScissor ult_sc0;
    // Bloque 49: el volcado del primer lote de dos dibujos (el del menú) se hace una sola vez.
    bool lote2_log;
} Present;

// La lib de release (patches/deko3d/release-reports.patch) no tiene callback de debug: sus errores
// fatales y los detalles de un fallo de GPU llegan acá antes de abortar. Débil: si la lib trajera
// la suya, gana la de ella.
__attribute__((weak)) void dkBhReport(DkResult result, const char *message) {
    FILE *log = fopen("sdmc:/switch/nv-rs-switch/deko3d.log", "a");
    if (log) {
        fprintf(log, "deko3d: result %d: %s\n", (int)result, message ? message : "");
        fclose(log);
    }
}

// Diagnóstico: cada paso de la 3.2c2 deja una línea en deko3d.log. Si la consola se cae en el
// medio, el archivo dice en qué paso fue (el log de nvhost no llega si el proceso muere acá).
static void nvp_log(const char *mensaje) {
    FILE *archivo = fopen("sdmc:/switch/nv-rs-switch/deko3d.log", "a");
    if (!archivo)
        return;
    fprintf(archivo, "nvp: %s\n", mensaje);
    fclose(archivo);
}

static void nvp_logf(const char *formato, ...) {
    char mensaje[192];
    va_list args;
    va_start(args, formato);
    vsnprintf(mensaje, sizeof(mensaje), formato, args);
    va_end(args);
    nvp_log(mensaje);
}

static DkMemBlock make_memory(DkDevice device, uint64_t size, uint32_t flags) {
    const uint64_t mask = DK_MEMBLOCK_ALIGNMENT - 1;
    if (!size || size > UINT32_MAX - mask)
        return NULL;
    DkMemBlockMaker maker;
    dkMemBlockMakerDefaults(&maker, device, (uint32_t)((size + mask) & ~mask));
    maker.flags = flags;
    return dkMemBlockCreate(&maker);
}

// Abre el device y la cola. NULL si deko3d no los da.
void *nvp_open(void) {
    Present *p = calloc(1, sizeof(*p));
    if (!p)
        return NULL;

    DkDeviceMaker device_maker;
    dkDeviceMakerDefaults(&device_maker);
    device_maker.flags = DkDeviceFlags_DepthZeroToOne | DkDeviceFlags_OriginUpperLeft;
    p->device = dkDeviceCreate(&device_maker);
    if (!p->device) {
        free(p);
        return NULL;
    }

    DkQueueMaker queue_maker;
    dkQueueMakerDefaults(&queue_maker, p->device);
    queue_maker.flags = DkQueueFlags_Graphics;
    p->queue = dkQueueCreate(&queue_maker);
    if (!p->queue) {
        dkDeviceDestroy(p->device);
        free(p);
        return NULL;
    }

    DkCmdBufMaker cmd_maker;
    dkCmdBufMakerDefaults(&cmd_maker, p->device);
    p->cmd = dkCmdBufCreate(&cmd_maker);
    p->cmd_mem = make_memory(p->device, cmd_mem_size,
                             DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuUncached);
    if (!p->cmd || !p->cmd_mem) {
        if (p->cmd)
            dkCmdBufDestroy(p->cmd);
        if (p->cmd_mem)
            dkMemBlockDestroy(p->cmd_mem);
        dkQueueDestroy(p->queue);
        dkDeviceDestroy(p->device);
        free(p);
        return NULL;
    }
    dkCmdBufAddMemory(p->cmd, p->cmd_mem, 0, cmd_mem_size);
    return p;
}

// Arma las dos imágenes y la swapchain sobre `nwindow`. Devuelve el tamaño que tomó en *width y
// *height. false si algo no se pudo crear (el device sigue vivo: lo cierra nvp_close).
bool nvp_swapchain(void *ptr, void *nwindow, uint32_t *width, uint32_t *height) {
    Present *p = ptr;
    if (!p || !nwindow || !width || !height)
        return false;

    uint32_t w = 0, h = 0;
    if (R_FAILED(nwindowGetDimensions(nwindow, &w, &h)) || !w || !h) {
        w = default_width;
        h = default_height;
        nwindowSetDimensions(nwindow, w, h);
    }

    DkImageLayoutMaker layout_maker;
    DkImageLayout layout;
    dkImageLayoutMakerDefaults(&layout_maker, p->device);
    layout_maker.type = DkImageType_2D;
    layout_maker.flags = DkImageFlags_UsageRender | DkImageFlags_UsagePresent | DkImageFlags_HwCompression;
    layout_maker.format = DkImageFormat_RGBA8_Unorm;
    layout_maker.dimensions[0] = w;
    layout_maker.dimensions[1] = h;
    layout_maker.dimensions[2] = 1;
    layout_maker.mipLevels = 1;
    dkImageLayoutInitialize(&layout, &layout_maker);

    const uint64_t image_bytes = dkImageLayoutGetSize(&layout);
    for (uint32_t i = 0; i < num_images; ++i) {
        p->img_mem[i] = make_memory(p->device, image_bytes,
                                    DkMemBlockFlags_Image | DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached);
        if (!p->img_mem[i])
            return false;
        dkImageInitialize(&p->images[i], &layout, p->img_mem[i], 0);
        p->ptrs[i] = &p->images[i];
    }

    DkSwapchainMaker maker;
    dkSwapchainMakerDefaults(&maker, p->device, nwindow, p->ptrs, num_images);
    p->swapchain = dkSwapchainCreate(&maker);
    if (!p->swapchain)
        return false;
    dkSwapchainSetSwapInterval(p->swapchain, 1);
    p->width = w;
    p->height = h;
    *width = w;
    *height = h;

    // 3.2f: la profundidad, para el z que pide la Clave. Si deko3d no la da, el dibujo sigue (con
    // el test apagado), que es lo que hacía la 3.2e.
    DkImageLayoutMaker ds_maker;
    DkImageLayout ds_layout;
    dkImageLayoutMakerDefaults(&ds_maker, p->device);
    ds_maker.type = DkImageType_2D;
    ds_maker.flags = DkImageFlags_UsageRender;
    ds_maker.format = DkImageFormat_Z24S8;
    ds_maker.dimensions[0] = w;
    ds_maker.dimensions[1] = h;
    ds_maker.dimensions[2] = 1;
    ds_maker.mipLevels = 1;
    dkImageLayoutInitialize(&ds_layout, &ds_maker);
    p->ds_mem = make_memory(p->device, dkImageLayoutGetSize(&ds_layout),
                            DkMemBlockFlags_Image | DkMemBlockFlags_CpuUncached |
                                DkMemBlockFlags_GpuCached);
    if (p->ds_mem) {
        dkImageInitialize(&p->ds, &ds_layout, p->ds_mem, 0);
        dkImageViewDefaults(&p->ds_vista, &p->ds);
        p->ds_lista = true;
        nvp_logf("profundidad: imagen %ux%u Z24S8 y su vista", w, h);
    } else {
        nvp_log("profundidad: deko3d no la dio (el z queda apagado)");
    }
    return true;
}

// Compila nada y arma nada de GPU: los shaders ya vienen compilados en el binario y acá se suben a
// un memblock de código. Devuelve false si deko3d no da la memoria.
bool nvp_triangulo(void *ptr) {
    Present *p = ptr;
    if (!p || !p->device)
        return false;

    const uint32_t vs_size = triangulo_vert_dksh_size;
    const uint32_t ps_size = triangulo_frag_dksh_size;
    const uint32_t ps_off = (vs_size + shader_alineacion - 1) & ~(shader_alineacion - 1);
    const uint32_t total = ps_off + ps_size;

    p->shader_mem = make_memory(p->device, total, DkMemBlockFlags_Code | DkMemBlockFlags_CpuUncached |
                                                      DkMemBlockFlags_GpuCached);
    if (!p->shader_mem)
        return false;
    uint8_t *code = dkMemBlockGetCpuAddr(p->shader_mem);
    memcpy(code, triangulo_vert_dksh, vs_size);
    memcpy(code + ps_off, triangulo_frag_dksh, ps_size);

    DkShaderMaker maker;
    dkShaderMakerDefaults(&maker, p->shader_mem, 0);
    dkShaderInitialize(&p->vs, &maker);
    dkShaderMakerDefaults(&maker, p->shader_mem, ps_off);
    dkShaderInitialize(&p->ps, &maker);
    nvp_log("shaders: inicializados");

    p->vtx_mem = make_memory(p->device, sizeof(triangulo),
                             DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuUncached);
    if (!p->vtx_mem)
        return false;
    memcpy(dkMemBlockGetCpuAddr(p->vtx_mem), triangulo, sizeof(triangulo));
    nvp_log("vtx: copiados");

    // Bloque 32: el cuadro de la textura completa, en su memblock, como el del selftest.
    p->cuadro_mem = make_memory(p->device, sizeof(cuadro),
                                DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuUncached);
    if (!p->cuadro_mem)
        return false;
    memcpy(dkMemBlockGetCpuAddr(p->cuadro_mem), cuadro, sizeof(cuadro));
    nvp_log("cuadro 1:1: copiado");

    // El uniform buffer: una identidad (los vértices ya vienen en NDC) y un tinte cálido para que
    // se vea que la textura también pasa por el shader y no es sólo el damero crudo.
    p->ubo_mem = make_memory(p->device, sizeof(Constantes),
                             DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached);
    if (!p->ubo_mem)
        return false;
    Constantes *constantes = dkMemBlockGetCpuAddr(p->ubo_mem);
    *constantes = (Constantes){{1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f,
                                1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f},
                               {1.0f, 0.8f, 0.55f, 1.0f}};
    nvp_log("ubo: escrito");

    // La imagen: 64x64 RGBA8 en pitch lineal (256 B de pitch), así el damero se escribe a mano en el
    // memblock sin comando de copia ni barrera. Cuando entre el stream del juego esto pasa a ser
    // block-linear con `dkCmdBufCopyBufferToImage`.
    DkImageLayoutMaker layout_maker;
    dkImageLayoutMakerDefaults(&layout_maker, p->device);
    layout_maker.type = DkImageType_2D;
    layout_maker.flags = DkImageFlags_PitchLinear;
    layout_maker.format = DkImageFormat_RGBA8_Unorm;
    layout_maker.dimensions[0] = tex_lado;
    layout_maker.dimensions[1] = tex_lado;
    layout_maker.mipLevels = 1;
    layout_maker.pitchStride = tex_pitch;
    DkImageLayout layout;
    dkImageLayoutInitialize(&layout, &layout_maker);
    // `DkMemBlockFlags_Image` no es adorno: es lo que hace que deko3d cree los mapeos tiled
    // (`Generic_16BX2` / `C32_2CRA`). Sin el flag, `dkImageGetGpuAddr` de una imagen block-linear
    // devuelve una dirección inválida y el primer comando que la toca revienta la GPU.
    p->tex_mem = make_memory(p->device, dkImageLayoutGetSize(&layout),
                             DkMemBlockFlags_Image | DkMemBlockFlags_CpuUncached |
                                 DkMemBlockFlags_GpuCached);
    if (!p->tex_mem)
        return false;
    dkImageInitialize(&p->tex, &layout, p->tex_mem, 0);
    uint8_t *pixeles = dkMemBlockGetCpuAddr(p->tex_mem);
    for (uint32_t y = 0; y < tex_lado; ++y) {
        for (uint32_t x = 0; x < tex_lado; ++x) {
            const bool claro = ((x / tex_celda) + (y / tex_celda)) & 1;
            uint8_t *pixel = pixeles + y * tex_pitch + x * 4;
            pixel[0] = claro ? 0xF0 : 0x30;
            pixel[1] = claro ? 0xF0 : 0x30;
            pixel[2] = claro ? 0xF0 : 0x30;
            pixel[3] = 0xFF;
        }
    }

    // La segunda imagen es block-linear (flags 0), como las del juego, y no se escribe a mano: se
    // sube con `dkCmdBufCopyBufferToImage` desde un staging lineal y una barrera después. El
    // contenido es un gradiente con un borde amarillo: si el tiled sale mal, se ve el gradiente
    // cortado o corrido, no un damero.
    DkImageLayoutMaker tiled_maker;
    dkImageLayoutMakerDefaults(&tiled_maker, p->device);
    tiled_maker.type = DkImageType_2D;
    tiled_maker.format = DkImageFormat_RGBA8_Unorm;
    tiled_maker.dimensions[0] = tex_lado;
    tiled_maker.dimensions[1] = tex_lado;
    tiled_maker.mipLevels = 1;
    DkImageLayout tiled_layout;
    dkImageLayoutInitialize(&tiled_layout, &tiled_maker);
    p->tiled_mem = make_memory(p->device, dkImageLayoutGetSize(&tiled_layout),
                               DkMemBlockFlags_Image | DkMemBlockFlags_CpuUncached |
                                   DkMemBlockFlags_GpuCached);
    p->staging_mem = make_memory(p->device, tex_lado * tex_lado * 4,
                                 DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached);
    if (!p->tiled_mem || !p->staging_mem)
        return false;
    dkImageInitialize(&p->tiled, &tiled_layout, p->tiled_mem, 0);
    nvp_log("tiled: inicializada");
    uint8_t *origen = dkMemBlockGetCpuAddr(p->staging_mem);
    for (uint32_t y = 0; y < tex_lado; ++y) {
        for (uint32_t x = 0; x < tex_lado; ++x) {
            uint8_t *pixel = origen + (y * tex_lado + x) * 4;
            const bool borde = x < 4 || y < 4 || x >= tex_lado - 4 || y >= tex_lado - 4;
            pixel[0] = borde ? 0xFF : (uint8_t)(x * 4);
            pixel[1] = borde ? 0xD0 : (uint8_t)(y * 4);
            pixel[2] = borde ? 0x20 : 0x40;
            pixel[3] = 0xFF;
        }
    }
    nvp_log("staging y tiled: memoria pedida");

    // Los descriptores: uno de imagen (la vista por omisión de la textura) y uno de sampler (lineal,
    // con clamp, para que el damero no repita por fuera de 0..1).
    p->desc_mem = make_memory(p->device, desc_bytes,
                              DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached);
    if (!p->desc_mem)
        return false;
    uint8_t *descs = dkMemBlockGetCpuAddr(p->desc_mem);
    DkImageView vista;
    dkImageViewDefaults(&vista, &p->tex);
    dkImageDescriptorInitialize((DkImageDescriptor *)(descs + desc_imagen_lineal), &vista, false,
                                false);
    dkImageViewDefaults(&vista, &p->tiled);
    dkImageDescriptorInitialize((DkImageDescriptor *)(descs + desc_imagen_tiled), &vista, false,
                                false);
    DkSampler sampler;
    dkSamplerDefaults(&sampler);
    sampler.minFilter = DkFilter_Linear;
    sampler.magFilter = DkFilter_Linear;
    sampler.wrapMode[0] = DkWrapMode_ClampToEdge;
    sampler.wrapMode[1] = DkWrapMode_ClampToEdge;
    dkSamplerDescriptorInitialize((DkSamplerDescriptor *)(descs + desc_sampler), &sampler);
    nvp_log("descriptores: escritos");
    const DkGpuAddr descs_gpu = dkMemBlockGetGpuAddr(p->desc_mem);
    p->desc_imagen_gpu = descs_gpu + desc_imagen_lineal;
    p->desc_sampler_gpu = descs_gpu + desc_sampler;

    p->triangulo = true;
    nvp_log("nvp_triangulo: shaders, vtx, ubo, tiled, staging y descriptores listos");
    return true;
}

// La subida de la imagen tiled, en el comando del frame, antes de atar el render target.
// Devuelve false si no había nada que subir.
// La textura del juego (3.2d): crea la imagen block-linear con el tamaño y el formato que trae el
// stream y deja los píxeles en un staging; la copia y su barrera van en el frame, igual que la
// tiled del selftest. Sólo la primera: es el paso que confirma que el camino del juego funciona.
// `formato` es el código de `compat::format::Camino::codigo`: 0 RGBA8, 1 BGRA8 y 2/3/4 BC1/BC2/BC3.
// `filas` viene en píxeles, también en los comprimidos (que llegan en bloques de 4x4 ya resueltos).
bool nvp_textura(void *ptr, uint32_t ancho, uint32_t alto, uint32_t filas, uint32_t row_bytes,
                 uint32_t formato, const void *datos, uint32_t largo) {
    Present *p = ptr;
    if (!p || !p->device || p->juego_creada)
        return false;
    if (!ancho || !alto || !filas || filas > alto || !row_bytes || !datos || !largo)
        return false;
    if (formato > 4)
        return false;
    const bool comprimido = formato >= 2;
    // Un formato por bloques necesita lados y alto de la subida múltiplos de 4.
    if (comprimido && ((ancho & 3) || (alto & 3) || (filas & 3)))
        return false;
    // El staging trae `row_bytes` por fila: una por píxel, o una por bloque en los comprimidos.
    const uint64_t filas_en_buffer = comprimido ? filas / 4 : filas;
    if ((uint64_t)row_bytes * filas_en_buffer > largo)
        return false;

    DkImageFormat imagen_formato;
    switch (formato) {
    case 1: imagen_formato = DkImageFormat_BGRA8_Unorm; break;
    case 2: imagen_formato = DkImageFormat_RGBA_BC1; break;
    case 3: imagen_formato = DkImageFormat_RGBA_BC2; break;
    case 4: imagen_formato = DkImageFormat_RGBA_BC3; break;
    default: imagen_formato = DkImageFormat_RGBA8_Unorm; break;
    }

    DkImageLayoutMaker maker;
    dkImageLayoutMakerDefaults(&maker, p->device);
    maker.type = DkImageType_2D;
    maker.format = imagen_formato;
    maker.dimensions[0] = ancho;
    maker.dimensions[1] = alto;
    maker.mipLevels = 1;
    DkImageLayout layout;
    dkImageLayoutInitialize(&layout, &maker);
    p->juego_mem = make_memory(p->device, dkImageLayoutGetSize(&layout),
                               DkMemBlockFlags_Image | DkMemBlockFlags_CpuUncached |
                                   DkMemBlockFlags_GpuCached);
    p->juego_staging = make_memory(p->device, largo,
                                   DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached);
    if (!p->juego_mem || !p->juego_staging) {
        nvp_log("juego: deko3d no dio la memoria de la imagen");
        return false;
    }
    dkImageInitialize(&p->juego, &layout, p->juego_mem, 0);
    memcpy(dkMemBlockGetCpuAddr(p->juego_staging), datos, largo);

    DkImageView vista;
    dkImageViewDefaults(&vista, &p->juego);
    dkImageDescriptorInitialize(
        (DkImageDescriptor *)(dkMemBlockGetCpuAddr(p->desc_mem) + desc_imagen_juego), &vista, false,
        false);

    p->juego_ancho = ancho;
    p->juego_alto = alto;
    p->juego_filas = filas;
    p->juego_row = row_bytes;
    p->juego_bloque = comprimido ? (formato == 2 ? 8u : 16u) : 0u;
    p->juego_creada = true;
    nvp_log("juego: imagen creada, staging copiado");
    return true;
}

// Bloque 3.2f: el lote de dibujos del frame. Copia los vértices y los índices de cada uno a su
// memblock (reusado entre frames), deja la matriz del lote en el uniform buffer y lo deja listo
// para que `dibujar_juego` lo recorra. Devuelve cuántos dibujos quedaron.
uint32_t nvp_dibujos(void *ptr, const NvpDibujo *lista, uint32_t n) {
    Present *p = ptr;
    if (!p)
        return 0;
    p->dibujos_n = 0;
    if (!p->device || !p->ubo_mem)
        return 0;
    if (!lista || !n)
        return 0;
    if (n > dibujos_max)
        n = dibujos_max;

    uint32_t aceptados = 0;
    uint64_t total = 0;
    for (uint32_t i = 0; i < n; ++i) {
        const NvpDibujo *d = &lista[i];
        if (!d->vertices || !d->vertices_bytes || !d->stride || d->count < 3)
            continue;
        total += d->vertices_bytes + d->indices_bytes;
        if (total > dibujos_bytes_max) {
            nvp_logf("dibujos: el lote pasa %u MiB en el dibujo %u, se corta",
                     (unsigned)(dibujos_bytes_max / (1024 * 1024)), i + 1);
            break;
        }
        uint32_t slot = aceptados;
        if (!p->dibujo_vtx_mem[slot] || p->dibujo_vtx_cap[slot] < d->vertices_bytes) {
            if (p->dibujo_vtx_mem[slot])
                dkMemBlockDestroy(p->dibujo_vtx_mem[slot]);
            p->dibujo_vtx_mem[slot] = make_memory(
                p->device, d->vertices_bytes,
                DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuUncached);
            p->dibujo_vtx_cap[slot] = p->dibujo_vtx_mem[slot] ? d->vertices_bytes : 0;
        }
        if (!p->dibujo_vtx_mem[slot]) {
            nvp_logf("dibujo %u: deko3d no dio la memoria de los vértices", i + 1);
            continue;
        }
        memcpy(dkMemBlockGetCpuAddr(p->dibujo_vtx_mem[slot]), d->vertices, d->vertices_bytes);
        if (d->indices && d->indices_bytes) {
            if (!p->dibujo_idx_mem[slot] || p->dibujo_idx_cap[slot] < d->indices_bytes) {
                if (p->dibujo_idx_mem[slot])
                    dkMemBlockDestroy(p->dibujo_idx_mem[slot]);
                p->dibujo_idx_mem[slot] = make_memory(
                    p->device, d->indices_bytes,
                    DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuUncached);
                p->dibujo_idx_cap[slot] = p->dibujo_idx_mem[slot] ? d->indices_bytes : 0;
            }
            if (!p->dibujo_idx_mem[slot]) {
                nvp_logf("dibujo %u: deko3d no dio la memoria de los índices", i + 1);
                continue;
            }
            memcpy(dkMemBlockGetCpuAddr(p->dibujo_idx_mem[slot]), d->indices, d->indices_bytes);
        }
        p->lote[slot] = *d;
        p->lote[slot].vertices = NULL;
        p->lote[slot].indices = NULL;
        aceptados++;
    }
    p->dibujos_n = aceptados;

    // La matriz y el tinte: el lote entero comparte la `mvp` (la caja de todos los dibujos), así
    // que se escribe una vez, antes de que el comando empiece a leerla.
    Constantes *constantes = dkMemBlockGetCpuAddr(p->ubo_mem);
    memcpy(constantes->mvp, lista[0].mvp, sizeof(constantes->mvp));
    constantes->tinte[0] = constantes->tinte[1] = constantes->tinte[2] = constantes->tinte[3] = 1.0f;

    if (p->lote_n_log != n || p->lote_aceptados_log != aceptados) {
        p->lote_n_log = n;
        p->lote_aceptados_log = aceptados;
        nvp_logf("dibujos: lote de %u (%u con vértices)", n, aceptados);
    }
    return aceptados;
}

static void subir_juego(Present *p) {
    if (!p->juego_creada || p->juego_copiada)
        return;
    DkImageView vista;
    dkImageViewDefaults(&vista, &p->juego);
    // Bloque 29: `rowLength` va en **bytes**, no en texels. En `dkCmdBufCopyBufferToImage` de deko3d
    // (`source/dk_image.cpp`) el origen se arma con
    // `m_horizontal = src->rowLength ? src->rowLength : params.width*m_bytesPerBlock`: es el paso de
    // fila en bytes, así que el 0.27 (512 B = 64 bloques BC1 de 8 B) ya estaba bien y el 0.28 lo
    // partió a la mitad (256 B) para una fila de destino de 512 B, y ese paso menor que la fila colgó
    // el motor de copia. El staging está apretado: `imageHeight` va en 0.
    // Los texels quedan sólo para el log: una fila de bloques BC1 son 8 B por bloque de 4 texels.
    const uint32_t texels_por_fila = p->juego_bloque
                                         ? (p->juego_row / p->juego_bloque) * 4
                                         : p->juego_row / 4;
    const DkCopyBuf copia = {dkMemBlockGetGpuAddr(p->juego_staging), p->juego_row, 0};
    const DkImageRect rect = {0, 0, 0, p->juego_ancho, p->juego_filas, 1};
    nvp_logf("juego: copy: origen %u B por fila (%u texels), destino %ux%u texels", p->juego_row,
             texels_por_fila, p->juego_ancho, p->juego_filas);
    nvp_log("juego: copy grabando");
    // El descriptor de esta imagen se escribió después de los del init: que la GPU no lea la
    // línea vieja de la caché de descriptores.
    dkCmdBufBarrier(p->cmd, DkBarrier_None, DkInvalidateFlags_Descriptors);
    dkCmdBufCopyBufferToImage(p->cmd, &copia, &vista, &rect, 0);
    dkCmdBufBarrier(p->cmd, DkBarrier_Full, 0);
    p->juego_copiada = true;
    nvp_log("juego: copy grabada, con barrera");
}

static bool subir_tiled(Present *p) {
    if (p->copiado)
        return false;
    DkImageView vista;
    dkImageViewDefaults(&vista, &p->tiled);
    // `rowLength` va en bytes y `imageHeight` es el paso entre capas, también en bytes: 0 quiere
    // decir apretado, que es justo lo que es el staging.
    const DkCopyBuf copia = {dkMemBlockGetGpuAddr(p->staging_mem), tex_lado * 4, 0};
    const DkImageRect rect = {0, 0, 0, tex_lado, tex_lado, 1};
    nvp_log("copy: grabando");
    dkCmdBufCopyBufferToImage(p->cmd, &copia, &vista, &rect, 0);
    dkCmdBufBarrier(p->cmd, DkBarrier_Full, 0);
    p->copiado = true;
    nvp_log("copy: grabada, con barrera");
    return true;
}

// Ata los estados, los shaders, el vértice y la textura indicada, y dibuja el triángulo recortado
// a la franja [x0, x0 + ancho) de la pantalla.
static void dibujar_triangulo(Present *p, DkResHandle textura, uint32_t x0, uint32_t ancho) {
    const DkScissor franja = {(int32_t)x0, 0, ancho, p->height};
    dkCmdBufSetScissors(p->cmd, 0, &franja, 1);
    DkRasterizerState raster;
    dkRasterizerStateDefaults(&raster);
    raster.cullMode = DkFace_None;
    DkColorState color;
    dkColorStateDefaults(&color);
    DkDepthStencilState depth;
    dkDepthStencilStateDefaults(&depth);
    // Sin buffer de profundidad en la 3.2: el triángulo se dibuja sin test ni escritura de z.
    depth.depthTestEnable = 0;
    depth.depthWriteEnable = 0;

    dkCmdBufBindRasterizerState(p->cmd, &raster);
    dkCmdBufBindColorState(p->cmd, &color);
    dkCmdBufBindDepthStencilState(p->cmd, &depth);
    DkShader const *vs[1] = {&p->vs};
    DkShader const *ps[1] = {&p->ps};
    dkCmdBufBindShaders(p->cmd, DkStageFlag_Vertex, vs, 1);
    dkCmdBufBindShaders(p->cmd, DkStageFlag_Fragment, ps, 1);

    const DkBufExtents extents = {dkMemBlockGetGpuAddr(p->vtx_mem), sizeof(triangulo)};
    dkCmdBufBindVtxBuffers(p->cmd, 0, &extents, 1);
    const DkVtxBufferState buffer_state = {vertice_bytes, 0};
    dkCmdBufBindVtxBufferState(p->cmd, &buffer_state, 1);
    DkVtxAttribState attribs[2];
    memset(attribs, 0, sizeof(attribs));
    attribs[0].bufferId = 0;
    attribs[0].offset = 0;
    attribs[0].size = DkVtxAttribSize_3x32;
    attribs[0].type = DkVtxAttribType_Float;
    attribs[1].bufferId = 0;
    attribs[1].offset = 3 * 4;
    attribs[1].size = DkVtxAttribSize_2x32;
    attribs[1].type = DkVtxAttribType_Float;
    dkCmdBufBindVtxAttribState(p->cmd, attribs, 2);

    // El uniform buffer en el slot 0 del vertex shader, y la textura del fragment: el conjunto de
    // descriptores de imagen y el de sampler, y el handle que los junta (imagen 0, sampler 0).
    const DkBufExtents ubo = {dkMemBlockGetGpuAddr(p->ubo_mem), sizeof(Constantes)};
    dkCmdBufBindUniformBuffers(p->cmd, DkStage_Vertex, 0, &ubo, 1);
    dkCmdBufBindImageDescriptorSet(p->cmd, p->desc_imagen_gpu, desc_imagenes);
    dkCmdBufBindSamplerDescriptorSet(p->cmd, p->desc_sampler_gpu, 1);
    dkCmdBufBindTextures(p->cmd, DkStage_Fragment, 0, &textura, 1);

    dkCmdBufDraw(p->cmd, DkPrimitive_Triangles, triangulo_vertices, 1, 0, 0);
}

// El estado fijo de la Clave pasado a deko3d. Los valores de comparación, blend y máscara de
// Direct3D 9 y de deko3d son los mismos números; sólo la cara del cull cambia de numeración.
static DkCompareOp comparacion(uint32_t op) {
    return (op >= DkCompareOp_Never && op <= DkCompareOp_Always) ? (DkCompareOp)op
                                                                 : DkCompareOp_Lequal;
}

static DkBlendFactor factor_blend(uint32_t f) {
    return (f >= DkBlendFactor_Zero && f <= DkBlendFactor_SrcAlphaSaturate) ? (DkBlendFactor)f
                                                                           : DkBlendFactor_One;
}

static DkBlendOp operacion_blend(uint32_t op) {
    return (op >= DkBlendOp_Add && op <= DkBlendOp_Max) ? (DkBlendOp)op : DkBlendOp_Add;
}

// D3DCULL_NONE (1), D3DCULL_CW (2) y D3DCULL_CCW (3) contra las caras de deko3d. Direct3D 9
// considera frontal la cara horaria, así que cull CW tira la frontal.
static DkFace cara(uint32_t cull) {
    switch (cull) {
    case 2:
        return DkFace_Front;
    case 3:
        return DkFace_Back;
    default:
        return DkFace_None;
    }
}

// Bloque 3.2f: el estado de un dibujo sale de su Clave (el juego ya lo filtró por `SetRenderState`).
// Bloque 21: la topología del dibujo. Los códigos de `D3DPT_*` y de `DkPrimitive` coinciden, así
// que la tira y el abanico salen tal cual; cualquier otra cosa se dibuja como lista.
static DkPrimitive primitiva_de(uint32_t p) {
    switch (p) {
    case DkPrimitive_TriangleStrip:
        return DkPrimitive_TriangleStrip;
    case DkPrimitive_TriangleFan:
        return DkPrimitive_TriangleFan;
    default:
        return DkPrimitive_Triangles;
    }
}

static void estado_de(Present *p, const NvpDibujo *d) {
    DkRasterizerState raster;
    dkRasterizerStateDefaults(&raster);
    // Bloque 34: vuelve el cull del juego, tal como en el 0.31. El 0.33 lo apagó y la captura salió
    // idéntica a la del 0.29 (172.800 px, caja (640,360)-(1119,719), luma 10 plano): el cull no era.
    raster.cullMode = cara(d->cull);
    raster.frontFace = DkFrontFace_CW; // Direct3D 9: la cara frontal es la horaria
    dkCmdBufBindRasterizerState(p->cmd, &raster);

    DkColorState color;
    dkColorStateDefaults(&color);
    dkColorStateSetBlendEnable(&color, 0, d->alpha_blend != 0);
    // El shader fijo no hace alpha test: el estado se lee y se anota, pero la comparación queda en
    // Always hasta que lleguen los shaders del juego.
    color.alphaCompareOp = DkCompareOp_Always;
    dkCmdBufBindColorState(p->cmd, &color);

    DkBlendState blend;
    dkBlendStateDefaults(&blend);
    blend.colorBlendOp = operacion_blend(d->blend_op);
    blend.srcColorBlendFactor = factor_blend(d->src_blend);
    blend.dstColorBlendFactor = factor_blend(d->dst_blend);
    if (d->separate_alpha) {
        blend.alphaBlendOp = operacion_blend(d->blend_op);
        blend.srcAlphaBlendFactor = factor_blend(d->src_blend_alpha);
        blend.dstAlphaBlendFactor = factor_blend(d->dst_blend_alpha);
    } else {
        blend.alphaBlendOp = blend.colorBlendOp;
        blend.srcAlphaBlendFactor = blend.srcColorBlendFactor;
        blend.dstAlphaBlendFactor = blend.dstColorBlendFactor;
    }
    dkCmdBufBindBlendState(p->cmd, 0, &blend);

    DkColorWriteState escritura;
    dkColorWriteStateDefaults(&escritura);
    dkColorWriteStateSetMask(&escritura, 0, d->color_write & 0xF);
    dkCmdBufBindColorWriteState(p->cmd, &escritura);

    DkDepthStencilState depth;
    dkDepthStencilStateDefaults(&depth);
    // Sin imagen de profundidad el test no tiene dónde compararse: queda apagado.
    depth.depthTestEnable = p->ds_lista && d->z_enable != 0;
    depth.depthWriteEnable = p->ds_lista && d->z_write != 0;
    depth.depthCompareOp = comparacion(d->z_func);
    dkCmdBufBindDepthStencilState(p->cmd, &depth);
}

// Bloque 32: el frame dibuja la textura del juego **entera**, 1:1, en (0, 0) de 256x256 en vez de
// recorrer el lote. Es el diagnóstico del censo del 31: si los cuatro cuadrantes del atlas salen en
// pantalla, la subida block-linear está bien y lo que recorta es el mapeo del lote; si sale sólo un
// cuadrante o sale revuelto, el problema está en la copia.
// El `mvp` del lote no sirve acá (sus vértices ya vienen en NDC), así que se escribe una identidad en
// el uniform buffer antes de que el comando lo lea, y el tinte va en 1 para no teñir la textura.
__attribute__((unused)) static void dibujar_cuadro_1a1(Present *p) {
    Constantes *constantes = dkMemBlockGetCpuAddr(p->ubo_mem);
    memset(constantes->mvp, 0, sizeof(constantes->mvp));
    constantes->mvp[0] = constantes->mvp[5] = constantes->mvp[10] = constantes->mvp[15] = 1.0f;
    constantes->tinte[0] = constantes->tinte[1] = constantes->tinte[2] = constantes->tinte[3] = 1.0f;

    DkShader const *vs[1] = {&p->vs};
    DkShader const *ps[1] = {&p->ps};
    dkCmdBufBindShaders(p->cmd, DkStageFlag_Vertex, vs, 1);
    dkCmdBufBindShaders(p->cmd, DkStageFlag_Fragment, ps, 1);
    const DkBufExtents ubo = {dkMemBlockGetGpuAddr(p->ubo_mem), sizeof(Constantes)};
    dkCmdBufBindUniformBuffers(p->cmd, DkStage_Vertex, 0, &ubo, 1);
    dkCmdBufBindImageDescriptorSet(p->cmd, p->desc_imagen_gpu, desc_imagenes);
    dkCmdBufBindSamplerDescriptorSet(p->cmd, p->desc_sampler_gpu, 1);

    const DkBufExtents ext = {dkMemBlockGetGpuAddr(p->cuadro_mem), sizeof(cuadro)};
    dkCmdBufBindVtxBuffers(p->cmd, 0, &ext, 1);
    const DkVtxBufferState buffer_state = {vertice_bytes, 0};
    dkCmdBufBindVtxBufferState(p->cmd, &buffer_state, 1);
    DkVtxAttribState attribs[2];
    memset(attribs, 0, sizeof(attribs));
    attribs[0].bufferId = 0;
    attribs[0].offset = 0;
    attribs[0].type = DkVtxAttribType_Float;
    attribs[0].size = DkVtxAttribSize_3x32;
    attribs[1].bufferId = 0;
    attribs[1].offset = 3 * 4;
    attribs[1].type = DkVtxAttribType_Float;
    attribs[1].size = DkVtxAttribSize_2x32;
    dkCmdBufBindVtxAttribState(p->cmd, attribs, 2);

    DkRasterizerState raster;
    dkRasterizerStateDefaults(&raster);
    raster.cullMode = DkFace_None;
    dkCmdBufBindRasterizerState(p->cmd, &raster);

    DkColorState color;
    dkColorStateDefaults(&color);
    dkColorStateSetBlendEnable(&color, 0, 0);
    color.alphaCompareOp = DkCompareOp_Always;
    dkCmdBufBindColorState(p->cmd, &color);

    DkBlendState blend;
    dkBlendStateDefaults(&blend);
    dkCmdBufBindBlendState(p->cmd, 0, &blend);

    DkColorWriteState escritura;
    dkColorWriteStateDefaults(&escritura);
    dkColorWriteStateSetMask(&escritura, 0, 0xF);
    dkCmdBufBindColorWriteState(p->cmd, &escritura);

    DkDepthStencilState depth;
    dkDepthStencilStateDefaults(&depth);
    depth.depthTestEnable = 0;
    depth.depthWriteEnable = 0;
    dkCmdBufBindDepthStencilState(p->cmd, &depth);

    // 1:1 en píxeles: la imagen del juego son 256x256, así que el cuadro ocupa 256x256 en (0, 0).
    const DkViewport vp = {0.0f, 0.0f, 256.0f, 256.0f, 0.0f, 1.0f};
    const DkScissor sc = {0, 0, 256, 256};
    dkCmdBufSetViewports(p->cmd, 0, &vp, 1);
    dkCmdBufSetScissors(p->cmd, 0, &sc, 1);

    // La textura del juego es la imagen 2 del conjunto de descriptores (la primera BC1 que llegó).
    const DkResHandle tex = dkMakeTextureHandle(2, 0);
    dkCmdBufBindTextures(p->cmd, DkStage_Fragment, 0, &tex, 1);
    dkCmdBufDraw(p->cmd, DkPrimitive_TriangleStrip, 4, 1, 0, 0);
}

// Bloque 46: el frame 0 llega con el viewport todavía en unidades del juego mientras que los lotes
// de los frames siguientes ya vienen escalados a píxeles de la pantalla por el bloque 27. Esta es la
// misma regla que `escala_de_pantalla`/`viewport_a_pantalla` de `render/mod.rs`: un factor uniforme
// (el menor de los dos, así la UI 4:3 no se estira) y el desplazamiento que centra. 640x480 en una
// pantalla de 1280x720 da x1,50 y (160, 0), tanto para la ventana completa como para una
// sub-ventana. Devuelve si hubo algo que escalar: un viewport que ya está en píxeles de pantalla (no
// entra en el render target del juego) se deja como vino, y en una pantalla del tamaño del juego el
// factor es 1 y tampoco se toca.
static bool vp_del_juego_a_pantalla(DkViewport *vp, float ancho, float alto) {
    if (vp->width <= 0.0f || vp->height <= 0.0f || ancho <= 0.0f || alto <= 0.0f)
        return false;
    if (vp->width > (float)juego_ancho || vp->height > (float)juego_alto)
        return false;
    const float por_x = ancho / (float)juego_ancho, por_y = alto / (float)juego_alto;
    const float factor = por_x < por_y ? por_x : por_y;
    if (factor <= 1.0f)
        return false;
    vp->x = (ancho - (float)juego_ancho * factor) * 0.5f + vp->x * factor;
    vp->y = (alto - (float)juego_alto * factor) * 0.5f + vp->y * factor;
    vp->width *= factor;
    vp->height *= factor;
    if (vp->x + vp->width > ancho)
        vp->width = ancho - vp->x;
    if (vp->y + vp->height > alto)
        vp->height = alto - vp->y;
    return true;
}

// Bloque 3.2f: el lote del frame, cada dibujo con su viewport, su scissor, su estado y sus bytes.
// El pipeline es el fijo de la 3.2b (posición + UV + textura); lo que cambia por dibujo es el
// estado, que es lo que el juego ya venía pidiendo.
static void dibujar_juego(Present *p) {
    DkShader const *vs[1] = {&p->vs};
    DkShader const *ps[1] = {&p->ps};
    dkCmdBufBindShaders(p->cmd, DkStageFlag_Vertex, vs, 1);
    dkCmdBufBindShaders(p->cmd, DkStageFlag_Fragment, ps, 1);
    const DkBufExtents ubo = {dkMemBlockGetGpuAddr(p->ubo_mem), sizeof(Constantes)};
    dkCmdBufBindUniformBuffers(p->cmd, DkStage_Vertex, 0, &ubo, 1);
    dkCmdBufBindImageDescriptorSet(p->cmd, p->desc_imagen_gpu, desc_imagenes);
    dkCmdBufBindSamplerDescriptorSet(p->cmd, p->desc_sampler_gpu, 1);

    uint32_t dibujados = 0, recortados = 0;
    // Bloque 48: si el lote no llega a tener índice 0, el latido dice ceros.
    p->ult_vp0 = (DkViewport){0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f};
    p->ult_sc0 = (DkScissor){0, 0, 0, 0};
    // Bloque 47: la variable es cuántos dibujos del lote se dibujan. Hasta el 46 iba sólo el índice 0;
    // ahora el lote entero, en orden, cada uno con su estado, su viewport y su scissor. El conteo sale
    // en la línea de `lote_log`, al final.
    for (uint32_t i = 0; i < p->dibujos_n; ++i) {
        const NvpDibujo *d = &p->lote[i];
        if (!p->dibujo_vtx_mem[i])
            continue;

        // Bloque 37: vuelve el viewport del lote tal como llega de Rust. El 36 ya probó que no era la
        // variable: la placa creció con el viewport (480 → 640 px de ancho) y no cambió de alto, o
        // sea que la geometría está fija en NDC x 0..1, y -1..0.
        // El viewport: si el juego no fijó ninguno (o lo dejó en cero) va la pantalla entera.
        DkViewport vp;
        if (d->vp_w && d->vp_h) {
            float x = (float)d->vp_x, y = (float)d->vp_y;
            float w = (float)d->vp_w, h = (float)d->vp_h;
            if (x < 0) {
                w += x;
                x = 0;
            }
            if (y < 0) {
                h += y;
                y = 0;
            }
            if (w <= 0 || h <= 0 || x >= (float)p->width || y >= (float)p->height) {
                recortados++;
                continue;
            }
            if (x + w > (float)p->width)
                w = (float)p->width - x;
            if (y + h > (float)p->height)
                h = (float)p->height - y;
            vp = (DkViewport){x, y, w, h, d->vp_near, d->vp_far};
        } else {
            vp = (DkViewport){0.0f, 0.0f, (float)p->width, (float)p->height, 0.0f, 1.0f};
        }

        // Bloque 46: el dibujo 1 del frame 0 trae el viewport crudo del juego (640x480 en 0,0) y por
        // eso el cuadro caía arriba a la izquierda. Se le aplica el escalado del bloque 27.
        if (vp_del_juego_a_pantalla(&vp, (float)p->width, (float)p->height) && !p->esc_log) {
            p->esc_log = true;
            nvp_logf("46: dibujo 1: el vp del juego %ux%u se escala a %.0fx%.0f en (%.0f,%.0f)",
                     (unsigned)d->vp_w, (unsigned)d->vp_h, (double)vp.width, (double)vp.height,
                     (double)vp.x, (double)vp.y);
        }

        // El scissor: con el test apagado no recorta; prendido y vacío, el dibujo no pinta nada.
        DkScissor sc;
        if (d->scissor_test) {
            int32_t x = d->sc_x, y = d->sc_y, w = d->sc_w, h = d->sc_h;
            if (x < 0) {
                w += x;
                x = 0;
            }
            if (y < 0) {
                h += y;
                y = 0;
            }
            if (w <= 0 || h <= 0) {
                recortados++;
                continue;
            }
            if (x + w > (int32_t)p->width)
                w = (int32_t)p->width - x;
            if (y + h > (int32_t)p->height)
                h = (int32_t)p->height - y;
            sc = (DkScissor){(uint32_t)x, (uint32_t)y, (uint32_t)w, (uint32_t)h};
        } else {
            sc = (DkScissor){0, 0, p->width, p->height};
        }
        dkCmdBufSetViewports(p->cmd, 0, &vp, 1);
        dkCmdBufSetScissors(p->cmd, 0, &sc, 1);
        // Bloque 48: lo que se aplica al índice 0, tal como va a deko3d.
        if (i == 0) {
            p->ult_vp0 = vp;
            p->ult_sc0 = sc;
        }
        // Instrumentación (sólo lectura, no cambia píxeles): el viewport y el scissor que se aplican de
        // verdad. Bloque 38: se corrigió la línea del 36, que imprimía `p->width`/`p->height` fijos en
        // el formato y no lo que el comando recibe.
        if (!p->vp_log) {
            p->vp_log = true;
            nvp_logf("38: dibujo 1: vp aplicado %u,%u %ux%u, sc %d,%d %dx%d (test %u)",
                     (unsigned)vp.x, (unsigned)vp.y, (unsigned)vp.width, (unsigned)vp.height,
                     (int)sc.x, (int)sc.y, (int)sc.width, (int)sc.height, d->scissor_test);
        }
        estado_de(p, d);

        const DkBufExtents ext = {dkMemBlockGetGpuAddr(p->dibujo_vtx_mem[i]), d->vertices_bytes};
        dkCmdBufBindVtxBuffers(p->cmd, 0, &ext, 1);
        const DkVtxBufferState buffer_state = {d->stride, 0};
        dkCmdBufBindVtxBufferState(p->cmd, &buffer_state, 1);
        DkVtxAttribState attribs[2];
        memset(attribs, 0, sizeof(attribs));
        attribs[0].bufferId = 0;
        attribs[0].offset = d->pos_offset;
        attribs[0].type = DkVtxAttribType_Float;
        attribs[0].size = d->pos_floats == 4   ? DkVtxAttribSize_4x32
                          : d->pos_floats == 2 ? DkVtxAttribSize_2x32
                                               : DkVtxAttribSize_3x32;
        attribs[1].bufferId = 0;
        attribs[1].offset = d->uv_offset;
        attribs[1].type = DkVtxAttribType_Float;
        attribs[1].size = d->uv_floats == 4 ? DkVtxAttribSize_4x32 : DkVtxAttribSize_2x32;
        dkCmdBufBindVtxAttribState(p->cmd, attribs, 2);

        // La textura del slot 0 del dibujo, si deko3d ya tiene la del juego; si no, el damero (así
        // se ve que el dibujo pasa por el shader aunque su textura todavía no haya llegado).
        const DkResHandle tex = dkMakeTextureHandle(p->juego_creada && d->textura ? 2 : 0, 0);
        dkCmdBufBindTextures(p->cmd, DkStage_Fragment, 0, &tex, 1);

        // Bloque 45: el z vuelve al 0.0 del 42 y la escala queda en 1/640 x 1/363.
        if (!p->vert_log) {
            p->vert_log = true;
            nvp_log("45: dibujo 1: proyeccion ortografica (x/640, y/363) con z=0.0");
        }
        // Bloque 35: la variable es el camino de los vértices del dibujo 1. Se dibuja **sin índices**
        // y desde el vértice 0, así quedan afuera el buffer de índices, `primero` y `base_vertex`. Si
        // con esto aparece la imagen del atlas, el culpable era el camino indexado; si sigue la placa
        // lisa de 480x360, el desajuste está en lo que la GPU lee del vértice.
        dkCmdBufDraw(p->cmd, primitiva_de(d->primitiva), d->count, 1, 0, 0);
        dibujados++;
    }
    if (!p->lote_log) {
        p->lote_log = true;
        nvp_logf("47: frame: %u dibujos en el comando (%u recortados)", dibujados, recortados);
    }
    p->ult_dibujados = dibujados;
    p->ult_recortados = recortados;
}

// Bloques 35 y 49: las dos líneas con los cuatro primeros vértices del dibujo, leídos de vuelta del
// memblock después del `memcpy` de `nvp_dibujos`. `prefijo` es lo único que cambia entre el lote de 10
// (`35: dibujo 1:`) y el de 2 (`49: lote de 2:`); el texto que sigue es el mismo. `NULL` si el dibujo
// no tiene stride o no llega a cuatro vértices.
static void volcar_vertices(const Present *p, const NvpDibujo *d, const char *prefijo) {
    if (!p->dibujo_vtx_mem[0] || d->stride == 0 || d->vertices_bytes < 4 * d->stride)
        return;
    const float *v = dkMemBlockGetCpuAddr(p->dibujo_vtx_mem[0]);
    const uint32_t paso = d->stride / 4, po = d->pos_offset / 4, uo = d->uv_offset / 4;
    const float *v0 = v + po, *v1 = v + paso + po, *v2 = v + 2 * paso + po, *v3 = v + 3 * paso + po;
    const float *t0 = v + uo, *t1 = v + paso + uo, *t2 = v + 2 * paso + uo, *t3 = v + 3 * paso + uo;
    nvp_logf("%s mem [0] pos (%.2f %.2f %.2f) uv (%.2f %.2f) [1] pos (%.2f %.2f %.2f) uv (%.2f "
             "%.2f)",
             prefijo, v0[0], v0[1], v0[2], t0[0], t0[1], v1[0], v1[1], v1[2], t1[0], t1[1]);
    nvp_logf("%s mem [2] pos (%.2f %.2f %.2f) uv (%.2f %.2f) [3] pos (%.2f %.2f %.2f) uv (%.2f "
             "%.2f)",
             prefijo, v2[0], v2[1], v2[2], t2[0], t2[1], v3[0], v3[1], v3[2], t3[0], t3[1]);
}

// Un frame: bloquea hasta que el compositor dé una imagen, la limpia a (r, g, b) y la presenta.
// Devuelve el slot presentado, o -1 si no hay imagen.
int nvp_frame(void *ptr, float r, float g, float b) {
    Present *p = ptr;
    if (!p || !p->swapchain)
        return -1;

    int slot = -1;
    DkFence fence;
    dkSwapchainAcquireImage(p->swapchain, &slot, &fence);
    if (slot < 0)
        return -1;
    dkQueueWaitFence(p->queue, &fence);

    dkCmdBufClear(p->cmd);
    // La copia de la imagen tiled va primero, en este mismo comando: es el orden del juego.
    subir_tiled(p);
    subir_juego(p);
    DkImageView view;
    dkImageViewDefaults(&view, &p->images[slot]);
    dkCmdBufBindRenderTarget(p->cmd, &view, p->ds_lista ? &p->ds_vista : NULL);
    const DkViewport viewport = {0.0f, 0.0f, (float)p->width, (float)p->height, 0.0f, 1.0f};
    const DkScissor scissor = {0, 0, p->width, p->height};
    dkCmdBufSetViewports(p->cmd, 0, &viewport, 1);
    dkCmdBufSetScissors(p->cmd, 0, &scissor, 1);
    dkCmdBufClearColorFloat(p->cmd, 0, DkColorMask_RGBA, r, g, b, 1.0f);
    // El z arranca lejos (1.0) en cada frame, como el `Clear` de profundidad de Direct3D 9.
    if (p->ds_lista)
        dkCmdBufClearDepthStencil(p->cmd, true, 1.0f, 0, 0);
    if (p->dibujos_n > 0) {
        // 3.2e: el lote del juego ocupa la pantalla; el triángulo del selftest se apaga.
        // Bloque 35: cada dibujo va sin índices y desde el vértice 0, así quedan afuera el buffer de
        // índices, `primero` y `base_vertex`. Bloque 47: el lote entero, no sólo su índice 0.
        // Bloque 41: la variable es un solo float de la `mvp` del juego, `mvp[0]` (la escala X,
        // `2/960 = 0,0020833`). El 40 mostró el cuadro magenta de 480x360 en (640,360)-(1119,719),
        // que es 1x1 NDC anclado en la esquina inferior derecha: si ese cuadro lo confina la escala
        // X de la matriz, con la mitad tiene que quedar de 240 px de ancho; si no cambia, la `mvp`
        // del UBO no es la que transforma esos vértices. Los otros 15 floats, el `Z` y el `W` del
        // juego quedan como vinieron de `nvp_dibujos` (el depth test no cambia).
        if (p->ubo_mem) {
            Constantes *constantes = dkMemBlockGetCpuAddr(p->ubo_mem);
            if (!p->cuadro_log)
                nvp_logf("41: dibujo 1: mvp[0] del juego era %.7f", constantes->mvp[0]);
            constantes->mvp[0] = 1.0f / 960.0f;
        }
        if (!p->cuadro_log) {
            p->cuadro_log = true;
            nvp_log("41: dibujo 1: la mvp del juego con la escala X a la mitad (1/960); Z y W "
                    "intactos");
        }
        // Instrumentación del bloque 35 (sólo lectura, no cambia píxeles): los campos del dibujo que
        // están entre el vértice y el `DrawIndexed`, y los cuatro vértices leídos de vuelta del
        // memblock, después del `memcpy` de `nvp_dibujos`. En tres líneas cortas para no topar el
        // búfer de `nvp_logf` (196 caracteres).
        if (!p->diag_log && p->dibujos_n > 0 && p->dibujo_vtx_mem[0]) {
            p->diag_log = true;
            const NvpDibujo *d0 = &p->lote[0];
            nvp_logf("35: dibujo 1: vertices_bytes %u, indices_bytes %u, indice_u32 %u, primero %u, "
                     "base_vertex %d",
                     d0->vertices_bytes, d0->indices_bytes, d0->indice_u32, d0->primero,
                     d0->base_vertex);
            volcar_vertices(p, d0, "35: dibujo 1:");
        }
        // Bloque 49: lo mismo que el 35 volcó del lote de 10, ahora del primero con dos dibujos (el
        // del menú), una sola vez. Sólo lectura del lote: no cambia estado ni operaciones de dibujo.
        if (!p->lote2_log && p->dibujos_n == 2 && p->dibujo_vtx_mem[0]) {
            p->lote2_log = true;
            const NvpDibujo *d1 = &p->lote[0];
            nvp_logf("49: lote de 2: vertices_bytes %u, indices_bytes %u, indice_u32 %u, primero %u, "
                     "base_vertex %d, primitiva %u, count %u, stride %u",
                     d1->vertices_bytes, d1->indices_bytes, d1->indice_u32, d1->primero,
                     d1->base_vertex, d1->primitiva, d1->count, d1->stride);
            volcar_vertices(p, d1, "49: lote de 2:");
        }
        dibujar_juego(p);
    } else if (p->triangulo) {
        // Mitad izquierda con la imagen block-linear subida por copia, mitad derecha con el damero
        // pitch lineal: si las dos se ven bien, el camino tiled no rompió nada.
        const uint32_t mitad = p->width / 2;
        // Izquierda: la textura del juego si ya llegó (3.2d); si no, el gradiente tiled del selftest.
        dibujar_triangulo(p, dkMakeTextureHandle(p->juego_creada ? 2 : 1, 0), 0, mitad);
        dibujar_triangulo(p, dkMakeTextureHandle(0, 0), mitad, p->width - mitad);
        const DkScissor todo = {0, 0, p->width, p->height};
        dkCmdBufSetScissors(p->cmd, 0, &todo, 1);
    }
    // Bloque 48: el latido, cada 60 frames. Sólo lee: cuenta las llamadas a este frame y dice qué
    // lote había y qué viewport/scissor se aplicaron al índice 0, que es lo que el 47 dejó abierto
    // (si el frame se vuelve a pedir, o si el lote del menú no rasteriza).
    static uint32_t frame_c;
    if (frame_c % 60 == 0)
        nvp_logf("48: frame_c=%u dibujos_n=%u dibujados=%u recortados=%u vp0=%.0f,%.0f %.0fx%.0f "
                 "sc0=%d,%d %dx%d",
                 frame_c, (unsigned)p->dibujos_n, (unsigned)p->ult_dibujados,
                 (unsigned)p->ult_recortados, (double)p->ult_vp0.x, (double)p->ult_vp0.y,
                 (double)p->ult_vp0.width, (double)p->ult_vp0.height, (int)p->ult_sc0.x,
                 (int)p->ult_sc0.y, (int)p->ult_sc0.width, (int)p->ult_sc0.height);
    ++frame_c;

    DkCmdList list = dkCmdBufFinishList(p->cmd);
    dkQueueSubmitCommands(p->queue, list);
    if (!p->marco_log && p->dibujos_n > 0)
        nvp_log("frame: dibujo del juego en el comando");
    if (!p->marco_log) {
        nvp_log("frame: comandos enviados");
        dkQueuePresentImage(p->queue, p->swapchain, slot);
        nvp_log("frame: imagen presentada");
        // Un solo frame en vuelo: la imagen queda libre antes de que se vuelva a adquirir.
        dkQueueWaitIdle(p->queue);
        nvp_log("frame: cola en reposo (primer frame entero)");
        p->marco_log = true;
        return slot;
    }
    dkQueuePresentImage(p->queue, p->swapchain, slot);
    // Un solo frame en vuelo: la imagen queda libre antes de que se vuelva a adquirir.
    dkQueueWaitIdle(p->queue);
    return slot;
}

void nvp_close(void *ptr) {
    Present *p = ptr;
    if (!p)
        return;
    if (p->queue)
        dkQueueWaitIdle(p->queue);
    if (p->swapchain)
        dkSwapchainDestroy(p->swapchain);
    for (uint32_t i = 0; i < num_images; ++i)
        if (p->img_mem[i])
            dkMemBlockDestroy(p->img_mem[i]);
    if (p->vtx_mem)
        dkMemBlockDestroy(p->vtx_mem);
    if (p->cuadro_mem)
        dkMemBlockDestroy(p->cuadro_mem);
    for (uint32_t i = 0; i < dibujos_max; ++i) {
        if (p->dibujo_idx_mem[i])
            dkMemBlockDestroy(p->dibujo_idx_mem[i]);
        if (p->dibujo_vtx_mem[i])
            dkMemBlockDestroy(p->dibujo_vtx_mem[i]);
    }
    if (p->ds_mem)
        dkMemBlockDestroy(p->ds_mem);
    if (p->juego_staging)
        dkMemBlockDestroy(p->juego_staging);
    if (p->juego_mem)
        dkMemBlockDestroy(p->juego_mem);
    if (p->staging_mem)
        dkMemBlockDestroy(p->staging_mem);
    if (p->tiled_mem)
        dkMemBlockDestroy(p->tiled_mem);
    if (p->desc_mem)
        dkMemBlockDestroy(p->desc_mem);
    if (p->tex_mem)
        dkMemBlockDestroy(p->tex_mem);
    if (p->ubo_mem)
        dkMemBlockDestroy(p->ubo_mem);
    if (p->shader_mem)
        dkMemBlockDestroy(p->shader_mem);
    if (p->cmd)
        dkCmdBufDestroy(p->cmd);
    if (p->cmd_mem)
        dkMemBlockDestroy(p->cmd_mem);
    if (p->queue)
        dkQueueDestroy(p->queue);
    if (p->device)
        dkDeviceDestroy(p->device);
    free(p);
}

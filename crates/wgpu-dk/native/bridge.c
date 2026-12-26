// Native side of the deko3d wgpu-hal backend: thin wrappers over deko3d taking plain structs.
// wgpu-core validates the API usage; these functions keep only cheap structural checks.
#include <deko3d.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <switch.h>
#include <stddef.h>
#include "overlay.h"

enum {
    command_chunk_size = 16 * DK_MEMBLOCK_ALIGNMENT,
    zero_block_size = 16 * DK_MEMBLOCK_ALIGNMENT,
    // A single dkCmdBufCopyBuffer command fits one copy-engine launch at this size.
    copy_chunk_size = 0x3ffffc,
    // Descriptor heaps, bound once per command list. Sampler ids are 12 bits in a texture handle.
    // Run 48 ran out of the 4,096 image descriptors there were while only 160.1 MB of blocks were
    // live: an exterior keeps a sampled view per texture level it mirrors, a bind group's views and
    // the window's, and a world of that size is past 4,096 of them. Six times that (a descriptor is
    // about 32 B: 768 KiB instead of 128 KiB) leaves a larger cell room and the log says how far a
    // run got.
    image_descriptor_count = 24576,
    sampler_descriptor_count = 1024,
    // The GPU reads commands through a ring of GPFIFO_QUEUE_SIZE (0x800) gpfifo entries, which
    // libnx's GPU channel fills and kicks off. deko3d appends a command list's entries to the
    // channel at submission and kicks them off only when it is nearly full or the queue is
    // flushed, and nothing waits for the ring to have room: a kickoff with more entries than the
    // ring has free fails (LIBNX ABORT 2359-0001). So recordings are cut into segments of about
    // segment_entries entries; dkp_submit kicks them off in batches of at most
    // gpfifo_batch_entries, each with a fence, and before a batch waits until the kickoffs still
    // running leave room for it within ring_budget. Entries are estimated from the commands that
    // end one in deko3d (maxwell/gpu_base.cpp, gpu_3d_base.cpp, gpu_compute.cpp, dk_cmdbuf.cpp),
    // generously; the budget leaves half the ring for what the estimates miss.
    segment_entries = 128,
    gpfifo_batch_entries = 384,
    ring_budget = 1024,
    kick_slots = 16,
};

// Retired command-memory chunks kept for reuse. 0 restores per-encoder create/destroy. A chunk
// is `command_chunk_size` (1 MiB), so the 64 it kept were up to 64 MiB parked: run 49 died of a
// 512 KiB allocation while loading the exterior, and one frame's recordings are enough.
#ifndef DKP_CHUNK_POOL
#define DKP_CHUNK_POOL 8
#endif
// Bloque 118 (port a la Switch): el pozo de 8 hacía que cada frame creara y destruyera los chunks
// de más (dkMemBlockCreate + nvMapCreate + MapBufferEx: 27% del hilo de cola en el perfil del 117).
// Los chunks son de 64 KiB, así que guardar 128 son 8 MiB. `DKP_CHUNK_POOL` en el entorno lo cambia
// (0 vuelve a crear y destruir por encoder).
// b222: 512. A scene of ~1900 draws takes more than 128 chunks a frame: what did not fit was made and
// destroyed at every submit (the saloon with the extraction on: 9.1 -> 17.5 FPS). Kept as needed, not ahead.
static uint32_t chunk_pool_limit = 512;
static bool gpu_wait_unlocked = true;
// Bloque 132: entre pases, una barrera Primitives (termina las primitivas y el cómputo anteriores)
// en vez de Full (además vacía la precarga de listas). Full sólo cuando hubo copias del motor de
// copia desde la última Full, cuando se invalida la L2 o al cerrar la grabación (antes del fence).
// `DKP_BARRIER=full` vuelve a Full siempre.
static bool barrier_always_full = false;
// b251: how many whole frames may wait behind the one the GPU draws (dkp_present). Without a limit the CPU ran ahead
// until the gpfifo ring was full and then stopped for a frame and a half: standing still in a saloon the frames
// took 36, 36, 90 and 60 ms over and over (55 of GPU). With 1 they take 55 each (b251), but a stick's turn shows 20 ms
// later (225 against 204). `NVSW_RITMO_GPU=0`: no limit, as before. `=propio`: none waits, a present waits for its own
// frame (b252, to measure: a frame less between the stick and the screen, if the GPU isn't left idle).
static uint32_t frames_ahead = 1;
static bool frames_paced = true;
static void read_chunk_pool_limit(void) {
    const char *r = getenv("NVSW_RITMO_GPU");
    if (r && *r) {
        frames_ahead = (uint32_t)strtoul(r, NULL, 10);
        frames_paced = frames_ahead != 0 || strcmp(r, "propio") == 0;
    }
    if (frames_ahead > 3)
        frames_ahead = 3;
    const char *b = getenv("DKP_BARRIER");
    if (b && *b)
        barrier_always_full = strcmp(b, "full") == 0;
    const char *v = getenv("DKP_CHUNK_POOL");
    if (v && *v)
        chunk_pool_limit = (uint32_t)strtoul(v, NULL, 10);
    // Bloque 122: `DKP_SUBMIT_UNLOCKED=0` vuelve a esperar a la GPU con queue_lock tomado.
    const char *u = getenv("DKP_SUBMIT_UNLOCKED");
    if (u && *u)
        gpu_wait_unlocked = strtoul(u, NULL, 10) != 0;
}

// CPU-written memory (staging, readback, uploads): the GPU bypasses its L2, so neither side
// needs cache maintenance. GPU-only memory is GPU cached; the CPU never touches it.
static const uint32_t mappable_flags = DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuUncached;
static const uint32_t gpu_flags = DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached;

// Benchmark instrumentation: call counts and accumulated ticks per native operation.
enum { stat_block_create, stat_block_destroy, stat_cmdbuf_create, stat_cmd_free,
       stat_submit, stat_fence_poll, stat_fence_wait,
       // Bloque 123: commands recorded, counted only (no ticks): what a frame emits.
       stat_list, stat_pass, stat_bind, stat_index, stat_uniform, stat_textures, stat_draw,
       stat_barrier_full, stat_count };
static uint64_t stat_calls[stat_count], stat_ticks[stat_count];

// nv-rs switch (plan 6b, E4b): dkp_bind by differences. Kept apart from stat_* (dkp_stats' layout).
// 0: binds, 1: the same pipeline again (nothing written), 2: new pipeline with the same shaders.
static uint64_t bind_diff_stats[3];
static int bind_diff_state = -1; // -1: not read yet; 0 off; 1 on
static bool bind_diff_enabled(void) {
    int s = __atomic_load_n(&bind_diff_state, __ATOMIC_RELAXED);
    if (s < 0) {
        const char *v = getenv("NVSW_BIND_DIFF");
        s = !(v && v[0] == '0' && v[1] == 0);
        __atomic_store_n(&bind_diff_state, s, __ATOMIC_RELAXED);
    }
    return s != 0;
}
void dkp_bind_stats(uint64_t *out) {
    for (int i = 0; i < 3; ++i)
        out[i] = __atomic_load_n(&bind_diff_stats[i], __ATOMIC_RELAXED);
}
#define bind_count(i) __atomic_fetch_add(&bind_diff_stats[i], 1, __ATOMIC_RELAXED)

// What the backend holds now: blocks made and not destroyed, and their bytes (a parked block still
// holds its memory). Said with every allocation the driver refuses: a run that dies on a full heap
// says there how much was live when it did.
static uint64_t live_blocks, live_bytes;

// The image descriptors in use of the pool, its size, and the views alive. Run 48 filled the pool
// while 160.1 MB of blocks were live, which reads like a full heap unless the pool is counted: the
// count tells a pool too small for the world from views nothing gives back.
static uint32_t image_slots_used, image_slots_total, views_alive;

// The image descriptors in use of the pool, its size, and the views alive. Run 48 filled the pool
// while 160.1 MB of blocks were live, which reads like a full heap unless the pool is counted: the
// count tells a pool too small for the world from views nothing gives back.
static uint32_t image_slots_used, image_slots_total, views_alive;

// Blocks the GPU and CPU are done with, kept for the next allocation of the same size and kind: a
// world makes and frees the same sizes over and over (a cell's textures, a frame's targets) and
// mapping one costs about 0.3 ms. Only an exact size and flag match is taken again: an image's
// block is not a buffer's nor a code block's.
enum { block_pool_limit = 24, block_pool_bytes = 8 << 20 };
typedef struct {
    DkMemBlock memory;
    uint32_t size, flags;
} ParkedBlock;
static ParkedBlock block_pool[block_pool_limit];
static uint32_t pool_count, pool_bytes;
static bool pool_closed;
static Mutex pool_lock;

static inline void stat_hit(int kind) {
    __atomic_fetch_add(&stat_calls[kind], 1, __ATOMIC_RELAXED);
}

static void stat_end(int kind, uint64_t started) {
    __atomic_fetch_add(&stat_calls[kind], 1, __ATOMIC_RELAXED);
    __atomic_fetch_add(&stat_ticks[kind], armGetSystemTick() - started, __ATOMIC_RELAXED);
}

uint32_t dkp_chunk_pool_limit(void) {
    return chunk_pool_limit;
}

bool dkp_submit_unlocked(void) {
    return gpu_wait_unlocked;
}

// Writes {calls, ns} per operation, then resets the counters.
void dkp_stats(uint64_t *out) {
    for (int i = 0; i < stat_count; ++i) {
        out[2 * i] = __atomic_exchange_n(&stat_calls[i], 0, __ATOMIC_RELAXED);
        out[2 * i + 1] = armTicksToNs(__atomic_exchange_n(&stat_ticks[i], 0, __ATOMIC_RELAXED));
    }
}

// What the backend holds now: {blocks, bytes}. A parked block is counted: it holds its memory.
void dkp_live(uint64_t *out) {
    out[0] = __atomic_load_n(&live_blocks, __ATOMIC_RELAXED);
    out[1] = __atomic_load_n(&live_bytes, __ATOMIC_RELAXED);
}

// The descriptor pool now: {used, total, views alive}.
void dkp_descriptors(uint32_t *out) {
    out[0] = __atomic_load_n(&image_slots_used, __ATOMIC_RELAXED);
    out[1] = __atomic_load_n(&image_slots_total, __ATOMIC_RELAXED);
    out[2] = __atomic_load_n(&views_alive, __ATOMIC_RELAXED);
}

typedef struct PendingFence {
    struct PendingFence *next;
    uint64_t value;
    DkFence native;
} PendingFence;

typedef struct CommandChunk {
    struct CommandChunk *previous;
    DkMemBlock memory;
} CommandChunk;

// Buffers up to 1 MiB are slots in shared, size-classed blocks: wgpu-core makes a staging
// buffer per queue.write_buffer, and a memory block per buffer costs ~0.3 ms to map and unmap.
enum { slot_min_shift = 8, slot_max_shift = 20, slot_classes = slot_max_shift - slot_min_shift + 1,
       slab_size = 0x10000,
       arena_class = 16 - slot_min_shift }; // 64 KiB upload arenas from the mappable pool

typedef struct Slot {
    struct Slot *next;
    DkMemBlock memory;
    uint32_t offset;
} Slot;

// A backing block and its slots; kept mapped until the context closes. `flags` are the block's: a
// freed block is parked for the next allocation of its size and kind, and given back as such.
typedef struct Slab {
    struct Slab *next;
    DkMemBlock memory;
    uint32_t flags;
    Slot *slots;
} Slab;

// b254: a shader program and where its only copy lives. The game's ~2,300 pipelines are made of ~290 programs, and
// each pipeline kept its own copy in a memory block of its own (over half of all the blocks alive), so two pipelines
// never had "the same shaders" for dkp_bind. A program stays until the context closes: its room is never written
// again, so no list can meet other code at its address.
typedef struct Program {
    struct Program *next;
    uint8_t hash[SHA256_HASH_SIZE];
    size_t size;
    DkShader shader;
} Program;

typedef struct CodeBlock {
    struct CodeBlock *next;
    DkMemBlock memory;
    uint32_t used, room;
} CodeBlock;

enum { code_block_size = 1 << 20, program_buckets = 256 };

typedef struct {
    DkDevice device;
    DkQueue queue;
    Mutex queue_lock;
    DkMemBlock zeroes;
    PendingFence *orphaned_fences;
    bool queue_lost;
    // Encoders record and resources are made without the queue lock, so these have their own.
    Mutex alloc_lock;
    CommandChunk *free_chunks;
    uint32_t free_count;
    DkMemBlock descriptors; // image descriptors, then sampler descriptors
    DkImageDescriptor *images;
    DkSamplerDescriptor *samplers;
    uint32_t free_images[image_descriptor_count], image_top;
    uint32_t free_samplers[sampler_descriptor_count], sampler_top;
    Slot *free_slots[2][slot_classes]; // [mappable][size class]
    Slab *slabs;
    // Kickoffs whose gpfifo entries may still be on the GPU's ring, oldest first (queue_lock).
    struct {
        DkFence fence;
        uint32_t entries;
    } kicks[kick_slots];
    uint32_t kick_head, kick_count, kick_entries;
    // The last kickoff of the last frames presented, by the frame's number (queue_lock; frames_ahead).
    DkFence frame_fences[4];
    bool frame_pending[4];
    uint32_t frames_presented;
    // The shared programs, by their hash's first byte (code_lock).
    Mutex code_lock;
    Program *programs[program_buckets];
    CodeBlock *code_blocks;
} Context;

typedef struct {
    Context *ctx;
    PendingFence *head, *tail;
    uint64_t submitted, completed;
} Fence;

typedef struct {
    Context *ctx;
    DkMemBlock memory;
    uint32_t offset;
    uint64_t size;
    Slot *slot;   // NULL: the buffer owns `memory`
    int pool, size_class;
} Buffer;

typedef struct {
    uint32_t type, format, flags, width, height, depth, mips, samples;
} DkpTextureDesc;

typedef struct {
    Context *ctx;
    DkMemBlock memory;
    DkImage image;
} Texture;

typedef struct {
    uint32_t type, format, ds_source, layer_offset, layer_count, mip_offset, mip_count;
    uint32_t swizzle[4];
    uint32_t descriptor; // bits: 1 sampled descriptor, 2 load/store descriptor
} DkpViewDesc;

typedef struct {
    Texture *texture;
    // Bloque 166: its own context, so freeing it never reads its texture. Two threads collected
    // the garbage at once (the submitter and `poll`): one could free a texture while the other
    // still held its view, and `texture->ctx` was then reused memory (the crash of 17/12,
    // `mutexLock` on garbage in `dkp_view_free`).
    Context *ctx;
    DkImageView view;
    int32_t slot, storage_slot; // image descriptor ids, or -1
} View;

typedef struct {
    uint32_t min_filter, mag_filter, mip_filter, wrap[3];
    float lod_min, lod_max, lod_bias;
    uint32_t compare_enable, compare_op;
    float border[4];
    float max_anisotropy;
} DkpSamplerDesc;

typedef struct {
    uint32_t buffer, offset, size, type, bgra, fixed;
} DkpAttrib;

typedef struct {
    uint32_t color_op, src_color, dst_color, alpha_op, src_alpha, dst_alpha;
} DkpBlend;

typedef struct {
    const uint8_t *vert;
    size_t vert_size;
    const uint8_t *frag;
    size_t frag_size;
    uint32_t primitive, restart_enable, restart_index;
    uint32_t cull_mode, front_face, polygon_mode, depth_clamp;
    uint32_t depth_bias_enable;
    float bias_constant, bias_slope, bias_clamp;
    uint32_t depth_test, depth_write, depth_compare;
    uint32_t stencil_test, stencil_front[4], stencil_back[4], stencil_read_mask, stencil_write_mask;
    uint32_t color_count, blend_enable_mask, write_masks;
    DkpBlend blend[DK_MAX_RENDER_TARGETS];
    uint32_t alpha_to_coverage, samples, sample_mask;
    uint32_t alpha_compare; // DkCompareOp; Always: no alpha test
    float alpha_ref;
    uint32_t attrib_count;
    DkpAttrib attribs[DK_MAX_VERTEX_ATTRIBS];
    uint32_t buffer_count;
    uint32_t strides[DK_MAX_VERTEX_BUFFERS], divisors[DK_MAX_VERTEX_BUFFERS];
} DkpPipelineDesc;

typedef struct {
    Context *ctx;
    DkMemBlock code; // NULL: its programs are shared (shared_program)
    DkShader shaders[2];
    DkPrimitive primitive;
    bool restart_enable;
    uint32_t restart_index;
    DkRasterizerState raster;
    bool depth_bias;
    float bias_constant, bias_slope, bias_clamp;
    DkMultisampleState multisample;
    uint32_t sample_mask;
    float alpha_ref; // read only with color.alphaCompareOp other than Always
    DkColorState color;
    DkColorWriteState writes;
    uint32_t color_count;
    DkBlendState blends[DK_MAX_RENDER_TARGETS];
    DkDepthStencilState depth_stencil;
    bool stencil;
    uint8_t stencil_read_mask, stencil_write_mask;
    uint32_t attrib_count, buffer_count;
    DkVtxAttribState attribs[DK_MAX_VERTEX_ATTRIBS];
    DkVtxBufferState buffers[DK_MAX_VERTEX_BUFFERS];
} Pipeline;

typedef struct {
    void *colors[DK_MAX_RENDER_TARGETS];
    uint32_t color_count;
    uint32_t clear_mask, discard_mask;
    uint32_t clear_values[DK_MAX_RENDER_TARGETS][4]; // raw bits; deko3d reads them per format
    void *depth;
    uint32_t depth_clear, stencil_clear, depth_discard;
    float depth_value;
    uint32_t stencil_value;
    uint32_t width, height;
    void *resolves[DK_MAX_RENDER_TARGETS]; // resolve target per color target, or NULL
} DkpPassDesc;

// One subresource region of a texture for copies: mip level, the first layer (or 3D slice) and extent.
typedef struct {
    uint32_t mip, x, y, z, width, height, depth;
} DkpRegion;

typedef struct {
    Context *ctx;
    DkCmdBuf buffer;
    // The recording is cut into deko3d command lists (segments) of about segment_entries gpfifo
    // entries each, so dkp_submit can kick them off in batches (see gpfifo_batch_entries).
    DkCmdList *lists;
    uint32_t *list_entries; // each segment's estimated gpfifo entries
    uint32_t list_count, list_capacity;
    uint32_t entries; // estimated gpfifo entries in the open segment
    CommandChunk *chunk;
    uint32_t remaining_words;
    bool failed, in_pass, started, finished;
    // A Full barrier waiting for the next command, with what it invalidates.
    bool barrier_pending;
    uint32_t barrier_invalidate;
    // Bloque 132: una copia (motor de copia) desde la última barrera Full: la próxima es Full.
    bool copied;
    Pipeline *pipeline;
    // nv-rs switch (plan 6b, E4b): the pipeline whose states are on the GPU now, so dkp_bind writes
    // only the states that differ (renut's exact-key memos). Forgotten at every pass and segment: a
    // segment's batch may run after another recording's, and a pass is where this backend starts over.
    const Pipeline *bound;
    // b222: the depth ahead of a pass (dkp_depth_only): binds take the vertex stage and the depth alone.
    bool depth_only;
    uint32_t stencil_ref;
    uint32_t discard_mask;
    bool depth_discard;
    View *colors[DK_MAX_RENDER_TARGETS], *resolves[DK_MAX_RENDER_TARGETS];
    uint32_t colors_bound;
    // Upload arena (CPU-written, GPU-read) for per-draw data such as immediates.
    Slot *arena[16];
    uint32_t arena_count, arena_used;
} Command;

typedef struct {
    Context *ctx;
    DkMemBlock code; // as Pipeline's
    DkShader shader;
} ComputePipeline;

typedef struct {
    Context *ctx;
    DkSwapchain native;
} Swapchain;

// deko3d reports API misuse (debug library, libdeko3dd) and GPU errors (both libraries) here.
static void debug_message(void *user, const char *context, DkResult result, const char *message) {
    (void)user;
    FILE *log = fopen("sdmc:/switch/nv-rs-switch/deko3d.log", "a");
    if (log) {
        fprintf(log, "%s: result %d: %s\n", context ? context : "?", (int)result, message ? message : "");
        fclose(log);
    }
}

// The release library (patches/deko3d/release-reports.patch) has no debug callback; it hands its
// fatal errors and a GPU fault's details (Queue::checkError) here before aborting.
void dkBhReport(DkResult result, const char *message) {
    debug_message(NULL, "deko3d", result, message);
}

// The parked blocks given back, the pool left open ([`make_memory`] after a refusal).
static void shed_pool(void);

static DkMemBlock make_memory(DkDevice device, uint64_t size, uint32_t flags) {
    const uint64_t mask = DK_MEMBLOCK_ALIGNMENT - 1;
    if (!size || size > UINT32_MAX - mask)
        return NULL;
    const uint32_t wanted = (uint32_t)((size + mask) & ~mask);
    // A block of this size and kind that destroy_memory parked is taken again as it is.
    mutexLock(&pool_lock);
    for (uint32_t i = 0; i < pool_count; ++i) {
        if (block_pool[i].size != wanted || block_pool[i].flags != flags)
            continue;
        DkMemBlock block = block_pool[i].memory;
        block_pool[i] = block_pool[--pool_count];
        pool_bytes -= wanted;
        mutexUnlock(&pool_lock);
        return block;
    }
    mutexUnlock(&pool_lock);
    DkMemBlockMaker maker;
    dkMemBlockMakerDefaults(&maker, device, wanted);
    maker.flags = flags;
    uint64_t started = armGetSystemTick();
    DkMemBlock block = dkMemBlockCreate(&maker);
    stat_end(stat_block_create, started);
    if (!block) {
        // The console has none: the pool's parked blocks go back and the allocation is tried once
        // more, which is the room a load gets at the moment it asks for its next block.
        shed_pool();
        started = armGetSystemTick();
        block = dkMemBlockCreate(&maker);
        stat_end(stat_block_create, started);
    }
    if (block) {
        __atomic_fetch_add(&live_blocks, 1, __ATOMIC_RELAXED);
        __atomic_fetch_add(&live_bytes, wanted, __ATOMIC_RELAXED);
    }
    return block;
}

// A block the GPU and CPU are done with: parked for the next allocation of its size and kind (up to
// the pool's limits), or given back at once.
static void destroy_memory(DkMemBlock block, uint32_t flags) {
    if (!block)
        return;
    const uint32_t size = dkMemBlockGetSize(block);
    mutexLock(&pool_lock);
    if (!pool_closed && pool_count < block_pool_limit && pool_bytes + size <= block_pool_bytes) {
        block_pool[pool_count].memory = block;
        block_pool[pool_count].size = size;
        block_pool[pool_count].flags = flags;
        ++pool_count;
        pool_bytes += size;
        mutexUnlock(&pool_lock);
        return;
    }
    mutexUnlock(&pool_lock);
    uint64_t started = armGetSystemTick();
    dkMemBlockDestroy(block);
    stat_end(stat_block_destroy, started);
    __atomic_fetch_sub(&live_blocks, 1, __ATOMIC_RELAXED);
    __atomic_fetch_sub(&live_bytes, size, __ATOMIC_RELAXED);
}

// The parked blocks given back, the pool left open: an allocation the console refused is tried
// again with them, and the pool fills up again as the world frees blocks.
static void shed_pool(void) {
    ParkedBlock taken[block_pool_limit];
    mutexLock(&pool_lock);
    const uint32_t count = pool_count;
    for (uint32_t i = 0; i < count; ++i)
        taken[i] = block_pool[i];
    pool_count = 0;
    pool_bytes = 0;
    mutexUnlock(&pool_lock);
    for (uint32_t i = 0; i < count; ++i) {
        dkMemBlockDestroy(taken[i].memory);
        __atomic_fetch_sub(&live_blocks, 1, __ATOMIC_RELAXED);
        __atomic_fetch_sub(&live_bytes, taken[i].size, __ATOMIC_RELAXED);
    }
}

// Every parked block given back, before the device goes: the pool's memory is the backend's too.
static void flush_pool(void) {
    mutexLock(&pool_lock);
    pool_closed = true;
    while (pool_count) {
        DkMemBlock block = block_pool[--pool_count].memory;
        const uint32_t size = block_pool[pool_count].size;
        pool_bytes -= size;
        mutexUnlock(&pool_lock);
        dkMemBlockDestroy(block);
        __atomic_fetch_sub(&live_blocks, 1, __ATOMIC_RELAXED);
        __atomic_fetch_sub(&live_bytes, size, __ATOMIC_RELAXED);
        mutexLock(&pool_lock);
    }
    mutexUnlock(&pool_lock);
}

static void write_sampler(Context *ctx, uint32_t slot, const DkpSamplerDesc *desc) {
    DkSampler sampler;
    dkSamplerDefaults(&sampler);
    if (desc) {
        sampler.minFilter = desc->min_filter;
        sampler.magFilter = desc->mag_filter;
        sampler.mipFilter = desc->mip_filter;
        for (int i = 0; i < 3; ++i)
            sampler.wrapMode[i] = desc->wrap[i];
        sampler.lodClampMin = desc->lod_min;
        sampler.lodClampMax = desc->lod_max;
        sampler.lodBias = desc->lod_bias;
        sampler.compareEnable = desc->compare_enable;
        sampler.compareOp = desc->compare_op;
        for (int i = 0; i < 4; ++i)
            sampler.borderColor[i].value_f = desc->border[i];
        sampler.maxAnisotropy = desc->max_anisotropy;
    }
    dkSamplerDescriptorInitialize(&ctx->samplers[slot], &sampler);
}

// libuam (deko3d's shader compiler) reports a rejected shader on stderr, and in Horizon nothing
// reads the process's stderr: those messages would be lost. Unbuffered, on the SD card, they
// survive whatever ends the run. Once per process, at the device's only initialization point.
static void unbuffer_stderr(void) {
    static bool done;
    if (done)
        return;
    done = true;
    freopen("sdmc:/switch/nv-rs-switch/deko3d-stderr.txt", "w", stderr);
    setvbuf(stderr, NULL, _IONBF, 0);
}

void *dkp_open(void) {
    unbuffer_stderr();
    read_chunk_pool_limit();
    Context *ctx = calloc(1, sizeof(*ctx));
    if (!ctx)
        return NULL;
    mutexInit(&ctx->queue_lock);
    mutexInit(&ctx->alloc_lock);
    mutexInit(&ctx->code_lock);
    mutexInit(&pool_lock);
    pool_closed = false;

    DkDeviceMaker device_maker;
    dkDeviceMakerDefaults(&device_maker);
    device_maker.flags = DkDeviceFlags_DepthZeroToOne | DkDeviceFlags_OriginUpperLeft;
    device_maker.cbDebug = debug_message;
    ctx->device = dkDeviceCreate(&device_maker);
    if (!ctx->device) {
        free(ctx);
        return NULL;
    }

    const uint32_t image_bytes = image_descriptor_count * sizeof(DkImageDescriptor);
    const uint32_t sampler_bytes = sampler_descriptor_count * sizeof(DkSamplerDescriptor);
    ctx->zeroes = make_memory(ctx->device, zero_block_size, mappable_flags);
    ctx->descriptors = make_memory(ctx->device, image_bytes + sampler_bytes, gpu_flags);
    if (ctx->zeroes && ctx->descriptors) {
        memset(dkMemBlockGetCpuAddr(ctx->zeroes), 0, zero_block_size);
        uint8_t *heap = dkMemBlockGetCpuAddr(ctx->descriptors);
        ctx->images = (DkImageDescriptor *)heap;
        ctx->samplers = (DkSamplerDescriptor *)(heap + image_bytes);
        // Stacks pop the lowest ids first. Sampler 0 stays a default sampler, for texelFetch.
        for (uint32_t i = 0; i < image_descriptor_count; ++i)
            ctx->free_images[i] = image_descriptor_count - 1 - i;
        ctx->image_top = image_descriptor_count;
        __atomic_store_n(&image_slots_total, image_descriptor_count, __ATOMIC_RELAXED);
        __atomic_store_n(&image_slots_total, image_descriptor_count, __ATOMIC_RELAXED);
        for (uint32_t i = 1; i < sampler_descriptor_count; ++i)
            ctx->free_samplers[i - 1] = sampler_descriptor_count - i;
        ctx->sampler_top = sampler_descriptor_count - 1;
        write_sampler(ctx, 0, NULL);

        DkQueueMaker queue_maker;
        dkQueueMakerDefaults(&queue_maker, ctx->device);
        queue_maker.flags = DkQueueFlags_Graphics | DkQueueFlags_Compute;
        // b222: `NVSW_COLA_KB=1024`: the queue's own command memory (deko3d's default is 64 KiB, flushed every
        // eighth), as celosia-nx, nfsmw-nx and renut have it. Unset or out of range: deko3d's default.
        const char *queue_kb = getenv("NVSW_COLA_KB");
        const unsigned long kb = queue_kb ? strtoul(queue_kb, NULL, 10) : 0;
        if (kb >= 128 && kb <= 4096 && (kb & (kb - 1)) == 0) {
            queue_maker.commandMemorySize = (uint32_t)kb << 10;
            queue_maker.flushThreshold = queue_maker.commandMemorySize / 8;
        }
        ctx->queue = dkQueueCreate(&queue_maker);
        if (ctx->queue)
            return ctx;
    }
    if (ctx->descriptors)
        destroy_memory(ctx->descriptors, gpu_flags);
    if (ctx->zeroes)
        destroy_memory(ctx->zeroes, mappable_flags);
    dkDeviceDestroy(ctx->device);
    free(ctx);
    return NULL;
}

void dkp_close(void *ptr) {
    Context *ctx = ptr;
    if (!ctx)
        return;
    mutexLock(&ctx->queue_lock);
    if (ctx->queue) {
        // A healthy queue drains here; a failed queue is quiesced by destruction.
        dkQueueWaitIdle(ctx->queue);
        dkQueueDestroy(ctx->queue);
        ctx->queue = NULL;
    }
    while (ctx->orphaned_fences) {
        PendingFence *pending = ctx->orphaned_fences;
        ctx->orphaned_fences = pending->next;
        free(pending);
    }
    mutexUnlock(&ctx->queue_lock);
    while (ctx->free_chunks) {
        CommandChunk *chunk = ctx->free_chunks;
        ctx->free_chunks = chunk->previous;
        destroy_memory(chunk->memory, gpu_flags);
        free(chunk);
    }
    while (ctx->slabs) {
        Slab *slab = ctx->slabs;
        ctx->slabs = slab->next;
        destroy_memory(slab->memory, slab->flags);
        free(slab->slots);
        free(slab);
    }
    for (uint32_t i = 0; i < program_buckets; ++i)
        while (ctx->programs[i]) {
            Program *program = ctx->programs[i];
            ctx->programs[i] = program->next;
            free(program);
        }
    while (ctx->code_blocks) {
        CodeBlock *block = ctx->code_blocks;
        ctx->code_blocks = block->next;
        destroy_memory(block->memory, gpu_flags | DkMemBlockFlags_Code);
        free(block);
    }
    flush_pool();
    destroy_memory(ctx->descriptors, gpu_flags);
    destroy_memory(ctx->zeroes, mappable_flags);
    dkDeviceDestroy(ctx->device);
    free(ctx);
}

// Buffers

static int size_class(uint64_t size) {
    if (size > (1u << slot_max_shift))
        return -1;
    int class = 0;
    while ((1ull << (slot_min_shift + class)) < size)
        ++class;
    return class;
}

static Slot *take_slot(Context *ctx, int pool, int class) {
    mutexLock(&ctx->alloc_lock);
    Slot *slot = ctx->free_slots[pool][class];
    if (slot)
        ctx->free_slots[pool][class] = slot->next;
    mutexUnlock(&ctx->alloc_lock);
    if (slot)
        return slot;
    const uint32_t slot_size = 1u << (slot_min_shift + class);
    const uint32_t block = slot_size > slab_size ? slot_size : slab_size;
    const uint32_t count = block / slot_size;
    Slab *slab = malloc(sizeof(*slab));
    Slot *slots = calloc(count, sizeof(*slots));
    DkMemBlock memory = slab && slots ? make_memory(ctx->device, block, pool ? mappable_flags : gpu_flags) : NULL;
    if (!memory) {
        free(slots);
        free(slab);
        return NULL;
    }
    slab->memory = memory;
    slab->flags = pool ? mappable_flags : gpu_flags;
    slab->slots = slots;
    for (uint32_t i = 0; i < count; ++i) {
        slots[i].memory = memory;
        slots[i].offset = i * slot_size;
        slots[i].next = i + 1 < count ? &slots[i + 1] : NULL;
    }
    mutexLock(&ctx->alloc_lock);
    slab->next = ctx->slabs;
    ctx->slabs = slab;
    slots[count - 1].next = ctx->free_slots[pool][class];
    ctx->free_slots[pool][class] = count > 1 ? &slots[1] : slots[count - 1].next;
    mutexUnlock(&ctx->alloc_lock);
    return &slots[0];
}

void *dkp_buffer(void *ptr, uint64_t size, bool mappable) {
    Context *ctx = ptr;
    if (!ctx)
        return NULL;
    Buffer *buffer = calloc(1, sizeof(*buffer));
    if (!buffer)
        return NULL;
    buffer->ctx = ctx;
    buffer->size = size;
    buffer->pool = mappable;
    buffer->size_class = size_class(size ? size : 1);
    if (buffer->size_class >= 0) {
        buffer->slot = take_slot(ctx, buffer->pool, buffer->size_class);
        if (buffer->slot) {
            buffer->memory = buffer->slot->memory;
            buffer->offset = buffer->slot->offset;
        }
    } else {
        buffer->memory = make_memory(ctx->device, size, mappable ? mappable_flags : gpu_flags);
    }
    if (!buffer->memory) {
        free(buffer);
        return NULL;
    }
    return buffer;
}

// wgpu-core frees a buffer only once no submitted work uses it, so its slot is reusable at once.
void dkp_buffer_free(void *ptr) {
    Buffer *buffer = ptr;
    if (!buffer)
        return;
    if (buffer->slot) {
        Context *ctx = buffer->ctx;
        mutexLock(&ctx->alloc_lock);
        buffer->slot->next = ctx->free_slots[buffer->pool][buffer->size_class];
        ctx->free_slots[buffer->pool][buffer->size_class] = buffer->slot;
        mutexUnlock(&ctx->alloc_lock);
    } else {
        destroy_memory(buffer->memory, buffer->pool ? mappable_flags : gpu_flags);
    }
    free(buffer);
}

void *dkp_buffer_data(void *ptr) {
    Buffer *buffer = ptr;
    return buffer ? (uint8_t *)dkMemBlockGetCpuAddr(buffer->memory) + buffer->offset : NULL;
}

uint64_t dkp_buffer_address(void *ptr) {
    Buffer *buffer = ptr;
    return buffer ? dkMemBlockGetGpuAddr(buffer->memory) + buffer->offset : DK_GPU_ADDR_INVALID;
}

// Textures and views

void *dkp_texture(void *ptr, const DkpTextureDesc *desc) {
    Context *ctx = ptr;
    if (!ctx || !desc)
        return NULL;
    Texture *texture = malloc(sizeof(*texture));
    if (!texture)
        return NULL;
    DkImageLayoutMaker maker;
    DkImageLayout layout;
    dkImageLayoutMakerDefaults(&maker, ctx->device);
    // As-is from the Rust side: a cubemap arrives as DkImageType_Cubemap with depth 6 (the face
    // count, which is what deko3d reads for a cubemap layout), never as a 2D array.
    maker.type = desc->type;
    maker.flags = desc->flags;
    maker.format = desc->format;
    maker.msMode = desc->samples == 8 ? DkMsMode_8x : desc->samples == 4 ? DkMsMode_4x
                 : desc->samples == 2 ? DkMsMode_2x : DkMsMode_1x;
    maker.dimensions[0] = desc->width;
    maker.dimensions[1] = desc->height;
    maker.dimensions[2] = desc->depth;
    maker.mipLevels = desc->mips;
    // Bloque 89: deko3d 0.5.0 elige el alto de bloque con alto*1,5 y lo achica por nivel al armar el
    // layout, pero la copia del mip 0 (`ImageInfo::fromImageView`) usa el de la imagen sin achicar:
    // con 6..8 filas de bloques la copia escribía una GOB sí y una no. Se le da el ya achicado.
    if (desc->samples <= 1 && desc->type != DkImageType_3D && desc->type != DkImageType_1D &&
        desc->type != DkImageType_1DArray && desc->type != DkImageType_Buffer &&
        !(maker.flags & (DkImageFlags_PitchLinear | DkImageFlags_UsageVideo | DkImageFlags_CustomTileSize))) {
        const bool bc = desc->format >= DkImageFormat_RGB_BC1 && desc->format <= DkImageFormat_RGBA_BC6H_UF16_Float;
        const uint32_t filas = bc ? (desc->height + 3) / 4 : desc->height;
        const uint32_t gobs = (filas + filas / 2 + 7) / 8;
        uint32_t tile = gobs >= 16 ? DkTileSize_SixteenGobs : gobs >= 8 ? DkTileSize_EightGobs
                      : gobs >= 4 ? DkTileSize_FourGobs : gobs >= 2 ? DkTileSize_TwoGobs : DkTileSize_OneGob;
        while (tile && (8u << (tile - 1)) >= filas)
            --tile;
        maker.flags |= DkImageFlags_CustomTileSize;
        maker.tileSize = (DkTileSize)tile;
    }
    dkImageLayoutInitialize(&layout, &maker);
    texture->memory = make_memory(ctx->device, dkImageLayoutGetSize(&layout), DkMemBlockFlags_Image | gpu_flags);
    if (!texture->memory) {
        free(texture);
        return NULL;
    }
    texture->ctx = ctx;
    dkImageInitialize(&texture->image, &layout, texture->memory, 0);
    return texture;
}

void dkp_texture_free(void *ptr) {
    Texture *texture = ptr;
    if (!texture)
        return;
    destroy_memory(texture->memory, DkMemBlockFlags_Image | gpu_flags);
    free(texture);
}

void dkp_view_free(void *ptr);

void *dkp_view(void *texture_ptr, const DkpViewDesc *desc) {
    Texture *texture = texture_ptr;
    if (!texture || !desc)
        return NULL;
    View *view = malloc(sizeof(*view));
    if (!view)
        return NULL;
    __atomic_fetch_add(&views_alive, 1, __ATOMIC_RELAXED);
    view->texture = texture;
    view->ctx = texture->ctx;
    view->slot = view->storage_slot = -1;
    dkImageViewDefaults(&view->view, &texture->image);
    view->view.type = desc->type;
    view->view.format = desc->format;
    for (int i = 0; i < 4; ++i)
        view->view.swizzle[i] = desc->swizzle[i];
    view->view.dsSource = desc->ds_source;
    view->view.layerOffset = desc->layer_offset;
    view->view.layerCount = desc->layer_count;
    view->view.mipLevelOffset = desc->mip_offset;
    view->view.mipLevelCount = desc->mip_count;
    if (desc->descriptor) {
        Context *ctx = texture->ctx;
        // Sampling and load/store need differently initialized descriptors.
        mutexLock(&ctx->alloc_lock);
        if ((desc->descriptor & 1) && ctx->image_top)
            view->slot = (int32_t)ctx->free_images[--ctx->image_top];
        if ((desc->descriptor & 2) && ctx->image_top)
            view->storage_slot = (int32_t)ctx->free_images[--ctx->image_top];
        mutexUnlock(&ctx->alloc_lock);
        if (view->slot >= 0)
            __atomic_fetch_add(&image_slots_used, 1, __ATOMIC_RELAXED);
        if (view->storage_slot >= 0)
            __atomic_fetch_add(&image_slots_used, 1, __ATOMIC_RELAXED);
        if (((desc->descriptor & 1) && view->slot < 0) || ((desc->descriptor & 2) && view->storage_slot < 0)) {
            dkp_view_free(view);
            return NULL;
        }
        // Command lists invalidate the descriptor cache before use (see begin()).
        if (view->slot >= 0)
            dkImageDescriptorInitialize(&ctx->images[view->slot], &view->view, false, false);
        if (view->storage_slot >= 0)
            dkImageDescriptorInitialize(&ctx->images[view->storage_slot], &view->view, true, false);
    }
    return view;
}

void dkp_view_slots(void *ptr, int32_t *sampled, int32_t *storage) {
    View *view = ptr;
    *sampled = view ? view->slot : -1;
    *storage = view ? view->storage_slot : -1;
}

void dkp_view_free(void *ptr) {
    View *view = ptr;
    if (!view)
        return;
    Context *ctx = view->ctx;
    mutexLock(&ctx->alloc_lock);
    if (view->slot >= 0) {
        ctx->free_images[ctx->image_top++] = (uint32_t)view->slot;
        __atomic_fetch_sub(&image_slots_used, 1, __ATOMIC_RELAXED);
    }
    if (view->storage_slot >= 0) {
        ctx->free_images[ctx->image_top++] = (uint32_t)view->storage_slot;
        __atomic_fetch_sub(&image_slots_used, 1, __ATOMIC_RELAXED);
    }
    mutexUnlock(&ctx->alloc_lock);
    __atomic_fetch_sub(&views_alive, 1, __ATOMIC_RELAXED);
    free(view);
}

int32_t dkp_sampler(void *ptr, const DkpSamplerDesc *desc) {
    Context *ctx = ptr;
    if (!ctx || !desc)
        return -1;
    int32_t slot = -1;
    mutexLock(&ctx->alloc_lock);
    if (ctx->sampler_top)
        slot = (int32_t)ctx->free_samplers[--ctx->sampler_top];
    mutexUnlock(&ctx->alloc_lock);
    if (slot >= 0)
        write_sampler(ctx, (uint32_t)slot, desc);
    return slot;
}

void dkp_sampler_free(void *ptr, int32_t slot) {
    Context *ctx = ptr;
    if (!ctx || slot <= 0)
        return;
    mutexLock(&ctx->alloc_lock);
    ctx->free_samplers[ctx->sampler_top++] = (uint32_t)slot;
    mutexUnlock(&ctx->alloc_lock);
}

// Pipelines

static uint32_t read_le32(const uint8_t *bytes) {
    return (uint32_t)bytes[0] | (uint32_t)bytes[1] << 8 | (uint32_t)bytes[2] << 16 |
           (uint32_t)bytes[3] << 24;
}

// Single-program DKSH images from UAM. Check section and program bounds before deko3d
// reads them (its debug checks are compiled out of the release library).
static bool check_dksh(const uint8_t *bytes, size_t size, uint32_t type) {
    enum { header_size = 24, program_size = 64 };
    const uint32_t mask = DK_SHADER_CODE_ALIGNMENT - 1;
    if (!bytes || size < header_size || size > UINT32_MAX || memcmp(bytes, "DKSH", 4))
        return false;
    const uint32_t control = read_le32(bytes + 8);
    const uint32_t code = read_le32(bytes + 12);
    const uint32_t program = read_le32(bytes + 16);
    if (read_le32(bytes + 4) != header_size || read_le32(bytes + 20) != 1 ||
        program < header_size || control < program || control - program < program_size ||
        (control & mask) || !code || (code & mask) || (uint64_t)control + code != size)
        return false;
    const uint8_t *entry = bytes + program;
    const uint32_t constants = read_le32(entry + 12);
    return read_le32(entry) == type && read_le32(entry + 4) < code && constants <= code &&
           read_le32(entry + 16) <= code - constants &&
           (type != 0 || !read_le32(entry + 28) || read_le32(entry + 24) < code);
}

// `NVSW_SHADERS_JUNTOS=0`: every pipeline keeps its own copy of its programs, as before b254.
static int shared_code_state = -1; // -1: not read yet
static bool shared_code(void) {
    int s = __atomic_load_n(&shared_code_state, __ATOMIC_RELAXED);
    if (s < 0) {
        const char *v = getenv("NVSW_SHADERS_JUNTOS");
        s = !(v && v[0] == '0' && v[1] == 0);
        __atomic_store_n(&shared_code_state, s, __ATOMIC_RELAXED);
    }
    return s != 0;
}

// {programs, their bytes, times one was taken again, code blocks}.
static uint64_t program_stats[4];
void dkp_program_stats(uint64_t *out) {
    for (int i = 0; i < 4; ++i)
        out[i] = __atomic_load_n(&program_stats[i], __ATOMIC_RELAXED);
}

// The shared program of a DKSH image that check_dksh accepted: the one there is, or a new one. False: no memory, or
// deko3d refused it.
static bool shared_program(Context *ctx, const uint8_t *dksh, size_t size, DkStage stage, DkShader *out) {
    uint8_t hash[SHA256_HASH_SIZE];
    sha256CalculateHash(hash, dksh, size);
    bool ok = false;
    mutexLock(&ctx->code_lock);
    Program **bucket = &ctx->programs[hash[0]];
    for (Program *program = *bucket; program; program = program->next)
        if (program->size == size && !memcmp(program->hash, hash, sizeof(hash))) {
            ok = dkShaderGetStage(&program->shader) == stage;
            if (ok)
                *out = program->shader;
            __atomic_fetch_add(&program_stats[2], 1, __ATOMIC_RELAXED);
            goto done;
        }
    // DKSH sizes are multiples of DK_SHADER_CODE_ALIGNMENT, so whatever follows stays aligned.
    CodeBlock *block = ctx->code_blocks;
    if (!block || block->room - block->used < size) {
        const uint32_t wanted = size + DK_SHADER_CODE_UNUSABLE_SIZE > code_block_size
                                    ? (uint32_t)size + DK_SHADER_CODE_UNUSABLE_SIZE : code_block_size;
        block = calloc(1, sizeof(*block));
        if (!block)
            goto done;
        block->memory = make_memory(ctx->device, wanted, gpu_flags | DkMemBlockFlags_Code);
        if (!block->memory) {
            free(block);
            goto done;
        }
        block->room = dkMemBlockGetSize(block->memory) - DK_SHADER_CODE_UNUSABLE_SIZE;
        block->next = ctx->code_blocks;
        ctx->code_blocks = block;
        __atomic_fetch_add(&program_stats[3], 1, __ATOMIC_RELAXED);
    }
    Program *program = calloc(1, sizeof(*program));
    if (!program)
        goto done;
    memcpy((uint8_t *)dkMemBlockGetCpuAddr(block->memory) + block->used, dksh, size);
    DkShaderMaker maker;
    dkShaderMakerDefaults(&maker, block->memory, block->used);
    dkShaderInitialize(&program->shader, &maker);
    if (!dkShaderIsValid(&program->shader) || dkShaderGetStage(&program->shader) != stage) {
        free(program);
        goto done;
    }
    block->used += (uint32_t)size;
    memcpy(program->hash, hash, sizeof(hash));
    program->size = size;
    program->next = *bucket;
    *bucket = program;
    *out = program->shader;
    __atomic_fetch_add(&program_stats[0], 1, __ATOMIC_RELAXED);
    __atomic_fetch_add(&program_stats[1], size, __ATOMIC_RELAXED);
    ok = true;
done:
    mutexUnlock(&ctx->code_lock);
    return ok;
}

void *dkp_pipeline(void *ptr, const DkpPipelineDesc *desc) {
    Context *ctx = ptr;
    if (!ctx || !desc || !check_dksh(desc->vert, desc->vert_size, 0) ||
        !check_dksh(desc->frag, desc->frag_size, 1) || desc->color_count > DK_MAX_RENDER_TARGETS ||
        desc->attrib_count > DK_MAX_VERTEX_ATTRIBS || desc->buffer_count > DK_MAX_VERTEX_BUFFERS)
        return NULL;
    Pipeline *p = calloc(1, sizeof(*p));
    if (!p)
        return NULL;
    p->ctx = ctx;
    if (shared_code()) {
        if (!shared_program(ctx, desc->vert, desc->vert_size, DkStage_Vertex, &p->shaders[0]) ||
            !shared_program(ctx, desc->frag, desc->frag_size, DkStage_Fragment, &p->shaders[1])) {
            free(p);
            return NULL;
        }
    } else {
        // DKSH sizes are multiples of DK_SHADER_CODE_ALIGNMENT, so the fragment program stays aligned.
        p->code = make_memory(ctx->device, (uint64_t)desc->vert_size + desc->frag_size + DK_SHADER_CODE_UNUSABLE_SIZE,
                              gpu_flags | DkMemBlockFlags_Code);
        if (!p->code) {
            free(p);
            return NULL;
        }
        uint8_t *code = dkMemBlockGetCpuAddr(p->code);
        memcpy(code, desc->vert, desc->vert_size);
        memcpy(code + desc->vert_size, desc->frag, desc->frag_size);
        DkShaderMaker maker;
        dkShaderMakerDefaults(&maker, p->code, 0);
        dkShaderInitialize(&p->shaders[0], &maker);
        dkShaderMakerDefaults(&maker, p->code, (uint32_t)desc->vert_size);
        dkShaderInitialize(&p->shaders[1], &maker);
        if (!dkShaderIsValid(&p->shaders[0]) || dkShaderGetStage(&p->shaders[0]) != DkStage_Vertex ||
            !dkShaderIsValid(&p->shaders[1]) || dkShaderGetStage(&p->shaders[1]) != DkStage_Fragment) {
            destroy_memory(p->code, gpu_flags | DkMemBlockFlags_Code);
            free(p);
            return NULL;
        }
    }

    p->primitive = desc->primitive;
    p->restart_enable = desc->restart_enable;
    p->restart_index = desc->restart_index;
    dkRasterizerStateDefaults(&p->raster);
    p->raster.cullMode = desc->cull_mode;
    p->raster.frontFace = desc->front_face;
    p->raster.polygonModeFront = desc->polygon_mode;
    p->raster.polygonModeBack = desc->polygon_mode;
    p->raster.depthClampEnable = desc->depth_clamp;
    // WebGPU's flat interpolation takes the first vertex.
    p->raster.provokingVertex = DkProvokingVertex_First;
    p->raster.depthBiasEnableMask = desc->depth_bias_enable ? DkPolygonFlag_All : 0;
    p->depth_bias = desc->depth_bias_enable;
    p->bias_constant = desc->bias_constant;
    p->bias_slope = desc->bias_slope;
    p->bias_clamp = desc->bias_clamp;
    dkMultisampleStateDefaults(&p->multisample);
    const DkMsMode ms = desc->samples == 8 ? DkMsMode_8x : desc->samples == 4 ? DkMsMode_4x
                      : desc->samples == 2 ? DkMsMode_2x : DkMsMode_1x;
    p->multisample.mode = ms;
    p->multisample.rasterizerMode = ms;
    p->multisample.alphaToCoverageEnable = desc->alpha_to_coverage;
    // The defaults put every sample at the pixel centre; this loads the standard pattern.
    dkMultisampleStateSetLocations(&p->multisample, NULL, 0);
    // The hardware's sample mask registers are 16 bits; wider values fault (as Mesa's nvc0 masks).
    p->sample_mask = desc->sample_mask & 0xffff;

    dkColorStateDefaults(&p->color);
    p->color.blendEnableMask = desc->blend_enable_mask;
    p->color.alphaCompareOp = desc->alpha_compare;
    p->alpha_ref = desc->alpha_ref;
    p->writes.masks = desc->write_masks;
    p->color_count = desc->color_count;
    for (uint32_t i = 0; i < desc->color_count; ++i) {
        // The hardware rejects a zero blend equation even for targets with blending off, so
        // those keep deko3d's defaults. The alpha destination factor needs patches/deko3d:
        // devkitPro's deko3d 0.5.0 writes it from dstColorBlendFactor.
        dkBlendStateDefaults(&p->blends[i]);
        if (desc->blend_enable_mask >> i & 1) {
            const DkpBlend *b = &desc->blend[i];
            dkBlendStateSetOps(&p->blends[i], b->color_op, b->alpha_op);
            dkBlendStateSetFactors(&p->blends[i], b->src_color, b->dst_color, b->src_alpha, b->dst_alpha);
        }
    }

    dkDepthStencilStateDefaults(&p->depth_stencil);
    p->depth_stencil.depthTestEnable = desc->depth_test;
    p->depth_stencil.depthWriteEnable = desc->depth_write;
    p->depth_stencil.depthCompareOp = desc->depth_compare;
    p->depth_stencil.stencilTestEnable = desc->stencil_test;
    p->depth_stencil.stencilFrontFailOp = desc->stencil_front[0];
    p->depth_stencil.stencilFrontPassOp = desc->stencil_front[1];
    p->depth_stencil.stencilFrontDepthFailOp = desc->stencil_front[2];
    p->depth_stencil.stencilFrontCompareOp = desc->stencil_front[3];
    p->depth_stencil.stencilBackFailOp = desc->stencil_back[0];
    p->depth_stencil.stencilBackPassOp = desc->stencil_back[1];
    p->depth_stencil.stencilBackDepthFailOp = desc->stencil_back[2];
    p->depth_stencil.stencilBackCompareOp = desc->stencil_back[3];
    p->stencil = desc->stencil_test;
    p->stencil_read_mask = (uint8_t)desc->stencil_read_mask;
    p->stencil_write_mask = (uint8_t)desc->stencil_write_mask;

    p->attrib_count = desc->attrib_count;
    for (uint32_t i = 0; i < desc->attrib_count; ++i) {
        const DkpAttrib *a = &desc->attribs[i];
        DkVtxAttribState *s = &p->attribs[i];
        memset(s, 0, sizeof(*s));
        s->bufferId = a->buffer;
        s->isFixed = a->fixed;
        s->offset = a->offset;
        s->size = a->size;
        s->type = a->type;
        s->isBgra = a->bgra;
    }
    p->buffer_count = desc->buffer_count;
    for (uint32_t i = 0; i < desc->buffer_count; ++i) {
        p->buffers[i].stride = desc->strides[i];
        p->buffers[i].divisor = desc->divisors[i];
    }
    return p;
}

void dkp_pipeline_free(void *ptr) {
    Pipeline *pipeline = ptr;
    if (!pipeline)
        return;
    destroy_memory(pipeline->code, gpu_flags | DkMemBlockFlags_Code);
    free(pipeline);
}

void *dkp_compute_pipeline(void *ptr, const uint8_t *dksh, size_t size) {
    enum { compute_type = 5 }; // DkshProgramType_Compute
    Context *ctx = ptr;
    if (!ctx || !check_dksh(dksh, size, compute_type))
        return NULL;
    ComputePipeline *p = calloc(1, sizeof(*p));
    if (!p)
        return NULL;
    p->ctx = ctx;
    if (shared_code()) {
        if (!shared_program(ctx, dksh, size, DkStage_Compute, &p->shader)) {
            free(p);
            return NULL;
        }
        return p;
    }
    p->code = make_memory(ctx->device, (uint64_t)size + DK_SHADER_CODE_UNUSABLE_SIZE, gpu_flags | DkMemBlockFlags_Code);
    if (!p->code) {
        free(p);
        return NULL;
    }
    memcpy(dkMemBlockGetCpuAddr(p->code), dksh, size);
    DkShaderMaker maker;
    dkShaderMakerDefaults(&maker, p->code, 0);
    dkShaderInitialize(&p->shader, &maker);
    if (!dkShaderIsValid(&p->shader) || dkShaderGetStage(&p->shader) != DkStage_Compute) {
        destroy_memory(p->code, gpu_flags | DkMemBlockFlags_Code);
        free(p);
        return NULL;
    }
    return p;
}

void dkp_compute_pipeline_free(void *ptr) {
    ComputePipeline *p = ptr;
    if (!p)
        return;
    destroy_memory(p->code, gpu_flags | DkMemBlockFlags_Code);
    free(p);
}

// Command recording

static bool require(Command *cmd, bool ok) {
    if (!cmd || cmd->failed || cmd->finished)
        return false;
    if (!ok)
        cmd->failed = true;
    return ok;
}

// Pops a retired chunk, or makes one. Callers' fences guarantee the GPU is done with pooled chunks.
static CommandChunk *take_chunk(Context *ctx) {
    mutexLock(&ctx->alloc_lock);
    CommandChunk *chunk = ctx->free_chunks;
    if (chunk) {
        ctx->free_chunks = chunk->previous;
        --ctx->free_count;
    }
    mutexUnlock(&ctx->alloc_lock);
    if (chunk)
        return chunk;
    chunk = malloc(sizeof(*chunk));
    if (!chunk)
        return NULL;
    chunk->memory = make_memory(ctx->device, command_chunk_size, gpu_flags);
    if (!chunk->memory) {
        free(chunk);
        return NULL;
    }
    return chunk;
}

// Reserve conservative upper bounds for these fixed-size deko3d commands. Grow before
// recording, since deko3d treats failure inside its add-memory callback as fatal.
static bool reserve(Command *cmd, uint32_t words) {
    if (words > cmd->remaining_words) {
        CommandChunk *chunk = take_chunk(cmd->ctx);
        if (!chunk)
            return require(cmd, false);
        chunk->previous = cmd->chunk;
        cmd->chunk = chunk;
        dkCmdBufAddMemory(cmd->buffer, chunk->memory, 0, command_chunk_size);
        cmd->remaining_words = command_chunk_size / sizeof(uint32_t) - 64;
        cmd->entries += 1; // ends the entry the last chunk was filling
    }
    cmd->remaining_words -= words;
    return true;
}

// Ends the open segment: what was recorded since becomes one deko3d command list.
static bool end_segment(Command *cmd) {
    stat_hit(stat_list);
    if (cmd->list_count == cmd->list_capacity) {
        uint32_t capacity = cmd->list_capacity ? cmd->list_capacity * 2 : 4;
        DkCmdList *lists = realloc(cmd->lists, capacity * sizeof(*lists));
        if (lists)
            cmd->lists = lists;
        uint32_t *entries = lists ? realloc(cmd->list_entries, capacity * sizeof(*entries)) : NULL;
        if (!require(cmd, entries != NULL))
            return false;
        cmd->list_entries = entries;
        cmd->list_capacity = capacity;
    }
    DkCmdList list = dkCmdBufFinishList(cmd->buffer);
    if (list) {
        cmd->lists[cmd->list_count] = list;
        cmd->list_entries[cmd->list_count] = cmd->entries + 1; // and the entry FinishList ends
        ++cmd->list_count;
    }
    cmd->entries = 0;
    cmd->bound = NULL;
    return true;
}

// Every recording entry point starts here. The first command in a list binds the descriptor
// heaps and invalidates the descriptor cache: descriptors may have been rewritten since the
// last list ran (only for slots no submitted work still uses). The GPU runs a recording's
// segments back to back, so its state carries across them.
static bool begin(Command *cmd, uint32_t words) {
    if (!require(cmd, true))
        return false;
    if (cmd->entries >= segment_entries && !end_segment(cmd))
        return false;
    if (!cmd->started) {
        if (!reserve(cmd, 32))
            return false;
        Context *ctx = cmd->ctx;
        const DkGpuAddr heap = dkMemBlockGetGpuAddr(ctx->descriptors);
        dkCmdBufBindImageDescriptorSet(cmd->buffer, heap, image_descriptor_count);
        dkCmdBufBindSamplerDescriptorSet(cmd->buffer, heap + image_descriptor_count * sizeof(DkImageDescriptor),
                                         sampler_descriptor_count);
        // Also drop constant-cache lines: arena and buffer slots are reused across lists.
        dkCmdBufBarrier(cmd->buffer, DkBarrier_None, DkInvalidateFlags_Descriptors | DkInvalidateFlags_Shader);
        cmd->started = true;
    }
    if (cmd->barrier_pending) {
        if (!reserve(cmd, 16))
            return false;
        if (barrier_always_full || cmd->copied || (cmd->barrier_invalidate & DkInvalidateFlags_L2Cache)) {
            stat_hit(stat_barrier_full);
            dkCmdBufBarrier(cmd->buffer, DkBarrier_Full, cmd->barrier_invalidate);
            cmd->entries += 2; // a Full barrier ends two entries (maxwell/gpu_base.cpp)
            cmd->copied = false;
        } else {
            dkCmdBufBarrier(cmd->buffer, DkBarrier_Primitives, cmd->barrier_invalidate);
        }
        cmd->barrier_pending = false;
        cmd->barrier_invalidate = 0;
    }
    return reserve(cmd, words);
}

void *dkp_cmd(void *ptr) {
    Context *ctx = ptr;
    if (!ctx)
        return NULL;
    Command *cmd = calloc(1, sizeof(*cmd));
    if (!cmd)
        return NULL;
    cmd->ctx = ctx;
    DkCmdBufMaker maker;
    dkCmdBufMakerDefaults(&maker, ctx->device);
    uint64_t started = armGetSystemTick();
    cmd->buffer = dkCmdBufCreate(&maker);
    stat_end(stat_cmdbuf_create, started);
    if (!cmd->buffer) {
        free(cmd);
        return NULL;
    }
    return cmd;
}

// Only called once the GPU has finished with the command list, or it was never submitted.
void dkp_cmd_free(void *ptr) {
    Command *cmd = ptr;
    if (!cmd)
        return;
    uint64_t started = armGetSystemTick();
    Context *ctx = cmd->ctx;
    dkCmdBufDestroy(cmd->buffer);
    for (uint32_t i = 0; i < cmd->arena_count; ++i) {
        mutexLock(&ctx->alloc_lock);
        cmd->arena[i]->next = ctx->free_slots[1][arena_class];
        ctx->free_slots[1][arena_class] = cmd->arena[i];
        mutexUnlock(&ctx->alloc_lock);
    }
    while (cmd->chunk) {
        CommandChunk *chunk = cmd->chunk;
        cmd->chunk = chunk->previous;
        mutexLock(&ctx->alloc_lock);
        bool pooled = ctx->free_count < chunk_pool_limit;
        if (pooled) {
            chunk->previous = ctx->free_chunks;
            ctx->free_chunks = chunk;
            ++ctx->free_count;
        }
        mutexUnlock(&ctx->alloc_lock);
        if (!pooled) {
            destroy_memory(chunk->memory, gpu_flags);
            free(chunk);
        }
    }
    free(cmd->lists);
    free(cmd->list_entries);
    free(cmd);
    stat_end(stat_cmd_free, started);
}

static bool finish(Command *cmd) {
    if (cmd->failed || cmd->in_pass)
        return false;
    if (!cmd->finished && (cmd->started || cmd->barrier_pending)) {
        // Complete copy-engine operations before the graphics queue's fence: begin records the
        // Full barrier, merged with one the recording ended on.
        cmd->barrier_pending = true;
        cmd->copied = true; // bloque 132: la última siempre Full

        if (!begin(cmd, 0) || !end_segment(cmd))
            return false;
    }
    cmd->finished = true;
    return true;
}

// Queue and fences

static void lose_queue_locked(Context *ctx) {
    ctx->queue_lost = true;
    // Core may discard submitted command buffers after a DeviceError. The
    // native queue must stop touching their memory before the error escapes.
    if (ctx->queue) {
        dkQueueDestroy(ctx->queue);
        ctx->queue = NULL;
    }
}

static bool queue_healthy_locked(Context *ctx) {
    if (!ctx->queue || ctx->queue_lost)
        return false;
    if (dkQueueIsInErrorState(ctx->queue)) {
        lose_queue_locked(ctx);
        return false;
    }
    return true;
}

static void retire_head_locked(Fence *fence) {
    PendingFence *pending = fence->head;
    fence->head = pending->next;
    if (!fence->head)
        fence->tail = NULL;
    fence->completed = pending->value;
    free(pending);
}

void *dkp_fence_create(void *ptr) {
    Context *ctx = ptr;
    if (!ctx)
        return NULL;
    Fence *fence = calloc(1, sizeof(*fence));
    if (fence)
        fence->ctx = ctx;
    return fence;
}

void dkp_fence_destroy(void *ptr) {
    Fence *fence = ptr;
    if (!fence)
        return;
    Context *ctx = fence->ctx;
    mutexLock(&ctx->queue_lock);
    while (fence->head && queue_healthy_locked(ctx)) {
        DkResult result = dkFenceWait(&fence->head->native, -1);
        if (result != DkResult_Success) {
            lose_queue_locked(ctx);
            break;
        }
        retire_head_locked(fence);
    }
    if (fence->head) {
        // A failed queue may not have signaled every fence. Keep their storage
        // alive until the queue itself is destroyed rather than waiting forever.
        fence->tail->next = ctx->orphaned_fences;
        ctx->orphaned_fences = fence->head;
    }
    mutexUnlock(&ctx->queue_lock);
    free(fence);
}

bool dkp_fence_completed(void *ptr, uint64_t *completed) {
    Fence *fence = ptr;
    if (!fence || !completed)
        return false;
    Context *ctx = fence->ctx;
    uint64_t started = armGetSystemTick();
    mutexLock(&ctx->queue_lock);
    bool ok = queue_healthy_locked(ctx);
    bool polled = false;
    while (ok && fence->head) {
        polled = true;
        DkResult result = dkFenceWait(&fence->head->native, 0);
        if (result == DkResult_Success)
            retire_head_locked(fence);
        else if (result == DkResult_Timeout)
            break;
        else {
            lose_queue_locked(ctx);
            ok = false;
        }
    }
    if (ok && polled)
        ok = queue_healthy_locked(ctx);
    if (ok)
        *completed = fence->completed;
    mutexUnlock(&ctx->queue_lock);
    stat_end(stat_fence_poll, started);
    return ok;
}

int dkp_fence_wait(void *ptr, uint64_t value, int64_t timeout_ns) {
    Fence *fence = ptr;
    if (!fence || timeout_ns < -1)
        return -1;
    uint64_t started = armGetSystemTick();
    Context *ctx = fence->ctx;
    mutexLock(&ctx->queue_lock);
    int result = 1;
    if (value > fence->submitted || (value > fence->completed && !queue_healthy_locked(ctx))) {
        lose_queue_locked(ctx);
        result = -1;
        goto done;
    }
    while (fence->completed < value) {
        if (!fence->head) {
            lose_queue_locked(ctx);
            result = -1;
            break;
        }
        int64_t remaining = -1;
        if (timeout_ns >= 0) {
            uint64_t elapsed = armTicksToNs(armGetSystemTick() - started);
            remaining = elapsed >= (uint64_t)timeout_ns ? 0 : timeout_ns - (int64_t)elapsed;
        }
        DkResult waited = dkFenceWait(&fence->head->native, remaining);
        if (waited == DkResult_Success) {
            retire_head_locked(fence);
            if (!queue_healthy_locked(ctx)) {
                result = -1;
                break;
            }
        } else if (waited == DkResult_Timeout) {
            result = queue_healthy_locked(ctx) ? 0 : -1;
            break;
        } else {
            lose_queue_locked(ctx);
            result = -1;
            break;
        }
    }
done:
    mutexUnlock(&ctx->queue_lock);
    stat_end(stat_fence_wait, started);
    return result;
}

// Forgets kickoffs the GPU has finished, then waits for the oldest ones until `entries` more fit
// in ring_budget and a kick slot is free.
static bool make_room_locked(Context *ctx, uint32_t entries) {
    while (ctx->kick_count) {
        const bool full = ctx->kick_count == kick_slots || ctx->kick_entries + entries > ring_budget;
        const uint32_t oldest = ctx->kick_head;
        const uint64_t started = armGetSystemTick();
        DkResult waited = dkFenceWait(&ctx->kicks[oldest].fence, full ? 2000000000 : 0);
        if (waited == DkResult_Timeout && full) {
            char message[160];
            snprintf(message, sizeof(message), "the GPU has not finished a kickoff in 2 s; still waiting "
                     "(%u entries in %u kickoffs outstanding)", (unsigned)ctx->kick_entries, (unsigned)ctx->kick_count);
            debug_message(NULL, "dkp_submit", DkResult_Timeout, message);
            waited = dkFenceWait(&ctx->kicks[oldest].fence, -1);
        }
        if (waited == DkResult_Timeout)
            break;
        if (waited != DkResult_Success || !queue_healthy_locked(ctx))
            return false;
        const uint64_t ms = armTicksToNs(armGetSystemTick() - started) / 1000000;
        if (ms >= 500) {
            char message[160];
            snprintf(message, sizeof(message), "waited %u ms for the GPU to make room on the gpfifo ring "
                     "(%u entries in %u kickoffs outstanding)", (unsigned)ms, (unsigned)ctx->kick_entries,
                     (unsigned)ctx->kick_count);
            debug_message(NULL, "dkp_submit", DkResult_Success, message);
        }
        ctx->kick_entries -= ctx->kicks[oldest].entries;
        ctx->kick_head = (oldest + 1) % kick_slots;
        --ctx->kick_count;
    }
    return true;
}

// Bloque 122: retires the kickoffs the GPU already finished, without waiting (queue_lock held).
static void retire_finished_locked(Context *ctx) {
    while (ctx->kick_count) {
        const uint32_t oldest = ctx->kick_head;
        if (dkFenceWait(&ctx->kicks[oldest].fence, 0) != DkResult_Success)
            break;
        ctx->kick_entries -= ctx->kicks[oldest].entries;
        ctx->kick_head = (oldest + 1) % kick_slots;
        --ctx->kick_count;
    }
}

// Bloque 122: waits for ring room WITHOUT holding queue_lock, before dkp_submit queues anything.
// make_room_locked used to block up to 2 s in dkFenceWait with queue_lock held, so the render
// thread's fence polls (dkp_fence_completed), acquire and present queued behind the GPU. Here the
// wait runs on a copy of the oldest kickoff's fence (a DkFence is a value: syncpoint + value) and
// only the bookkeeping takes the lock. Nothing of this submit is on the queue yet, so letting other
// queue users in meanwhile keeps every ordering the lock gave. make_room_locked still runs after
// this, under the lock, and stays the authority (it also covers the waits between batches).
static void wait_room_unlocked(Context *ctx, uint32_t entries) {
    for (int rounds = 0; rounds < 64; ++rounds) {
        mutexLock(&ctx->queue_lock);
        if (!queue_healthy_locked(ctx)) {
            mutexUnlock(&ctx->queue_lock);
            return;
        }
        retire_finished_locked(ctx);
        const bool full = ctx->kick_count &&
            (ctx->kick_count == kick_slots || ctx->kick_entries + entries > ring_budget);
        DkFence oldest;
        if (full)
            oldest = ctx->kicks[ctx->kick_head].fence;
        mutexUnlock(&ctx->queue_lock);
        if (!full)
            return;
        if (dkFenceWait(&oldest, 2000000000) != DkResult_Success)
            return; // timeout or fault: the locked path reports and decides
    }
}

// Kicks off what the queue holds, counted as `entries` gpfifo entries, with a fence that says
// when the GPU is past them. make_room_locked has left a slot free.
static bool kick_locked(Context *ctx, uint32_t entries) {
    const uint32_t slot = (ctx->kick_head + ctx->kick_count) % kick_slots;
    dkQueueSignalFence(ctx->queue, &ctx->kicks[slot].fence, false);
    if (!queue_healthy_locked(ctx))
        return false;
    dkQueueFlush(ctx->queue);
    if (!queue_healthy_locked(ctx))
        return false;
    // nvservices adds up to two entries of its own to each kickoff (its fence wait and increment).
    ctx->kicks[slot].entries = entries + 2;
    ++ctx->kick_count;
    ctx->kick_entries += entries + 2;
    return true;
}

bool dkp_submit(void *ptr, const void *const *commands, size_t count, void *fence_ptr, uint64_t value) {
    Context *ctx = ptr;
    Fence *fence = fence_ptr;
    if (!ctx || !fence || fence->ctx != ctx || (count && !commands))
        return false;

    uint64_t started = armGetSystemTick();
    if (gpu_wait_unlocked)
        wait_room_unlocked(ctx, gpfifo_batch_entries);
    mutexLock(&ctx->queue_lock);
    bool ok = false;
    PendingFence *pending = NULL;
    bool attached = false;
    if (!queue_healthy_locked(ctx) || value <= fence->submitted)
        goto done;
    for (size_t i = 0; i < count; ++i) {
        Command *cmd = (Command *)commands[i];
        if (!cmd || cmd->ctx != ctx || !finish(cmd))
            goto done;
    }
    // Allocate before submitting any GPU work; the queue writes into this
    // address asynchronously and it must remain stable until completion.
    pending = malloc(sizeof(*pending));
    if (!pending)
        goto done;
    pending->next = NULL;
    pending->value = value;
    // Segments go to the queue in batches of at most gpfifo_batch_entries gpfifo entries, each
    // started once the ring has room for a whole batch.
    if (!make_room_locked(ctx, gpfifo_batch_entries))
        goto done;
    uint32_t batched = 0;
    for (size_t i = 0; i < count; ++i) {
        const Command *cmd = commands[i];
        for (uint32_t j = 0; j < cmd->list_count; ++j) {
            // The queue adds an entry or two of its own per list.
            const uint32_t entries = cmd->list_entries[j] + 2;
            if (batched && batched + entries > gpfifo_batch_entries) {
                if (!kick_locked(ctx, batched) || !make_room_locked(ctx, gpfifo_batch_entries))
                    goto done;
                batched = 0;
            }
            dkQueueSubmitCommands(ctx->queue, cmd->lists[j]);
            if (!queue_healthy_locked(ctx))
                goto done;
            batched += entries;
        }
    }
    if (fence->tail)
        fence->tail->next = pending;
    else
        fence->head = pending;
    fence->tail = pending;
    attached = true;
    dkQueueSignalFence(ctx->queue, &pending->native, true);
    if (!queue_healthy_locked(ctx))
        goto done;
    // The fences add a few entries.
    if (!kick_locked(ctx, batched + 4))
        goto done;
    fence->submitted = value;
    ok = true;
done:
    if (!attached)
        free(pending);
    if (!ok)
        lose_queue_locked(ctx);
    mutexUnlock(&ctx->queue_lock);
    stat_end(stat_submit, started);
    return ok;
}

// Blocks until the queue has run everything submitted to it, presents included.
bool dkp_wait_idle(void *ptr) {
    Context *ctx = ptr;
    if (!ctx)
        return false;
    mutexLock(&ctx->queue_lock);
    bool ok = queue_healthy_locked(ctx);
    if (ok) {
        dkQueueWaitIdle(ctx->queue);
        ok = queue_healthy_locked(ctx);
    }
    mutexUnlock(&ctx->queue_lock);
    return ok;
}

// Render passes and state

void dkp_pass(void *command, const DkpPassDesc *desc) {
    stat_hit(stat_pass);
    Command *cmd = command;
    if (!desc || !require(cmd, !cmd->in_pass && desc->color_count <= DK_MAX_RENDER_TARGETS &&
                          desc->width && desc->height) || !begin(cmd, 160))
        return;
    const DkImageView *targets[DK_MAX_RENDER_TARGETS] = {0};
    for (uint32_t i = 0; i < desc->color_count; ++i) {
        View *view = desc->colors[i];
        targets[i] = view ? &view->view : NULL;
    }
    // A wgpu pass leaves a color slot empty when it has no attachment there (d3d9-wgpu puts the
    // occlusion count's target at index 4 and the slots before it are `None`). deko3d binds a dense
    // list with no empty slots, and a pipeline has no target at an empty index -- the color write
    // state's mask there is zero, so nothing is written to whatever is bound -- so the pass's first
    // target stands in for every empty slot. Run 52 answered this pass with
    // `DeviceError::Unexpected`, which wgpu takes as a lost device: the screen stayed frozen on the
    // loading screen with the game running.
    uint32_t colors = desc->color_count;
    const DkImageView *stand_in = NULL;
    for (uint32_t i = 0; i < colors && !stand_in; ++i)
        stand_in = targets[i];
    if (!stand_in)
        colors = 0; // no attachment at all: the depth alone, as a pass without color targets
    else
        for (uint32_t i = 0; i < colors; ++i)
            if (!targets[i])
                targets[i] = stand_in;
    const View *depth = desc->depth;
    dkCmdBufBindRenderTargets(cmd->buffer, targets, colors, depth ? &depth->view : NULL);
    const DkViewport viewport = {0, 0, (float)desc->width, (float)desc->height, 0, 1};
    const DkScissor scissor = {0, 0, desc->width, desc->height};
    dkCmdBufSetViewports(cmd->buffer, 0, &viewport, 1);
    dkCmdBufSetScissors(cmd->buffer, 0, &scissor, 1);
    // Only the pass's own attachments are cleared: a stand-in is not one.
    for (uint32_t i = 0; i < colors; ++i)
        if (desc->colors[i] && (desc->clear_mask >> i & 1))
            dkCmdBufClearColor(cmd->buffer, i, DkColorMask_RGBA, desc->clear_values[i]);
    if (depth && (desc->depth_clear || desc->stencil_clear))
        dkCmdBufClearDepthStencil(cmd->buffer, desc->depth_clear, desc->depth_value,
                                  desc->stencil_clear ? 0xff : 0, (uint8_t)desc->stencil_value);
    cmd->in_pass = true;
    cmd->pipeline = NULL;
    cmd->bound = NULL;
    cmd->discard_mask = desc->discard_mask;
    cmd->depth_discard = depth && desc->depth_discard;
    cmd->colors_bound = desc->color_count;
    for (uint32_t i = 0; i < DK_MAX_RENDER_TARGETS; ++i) {
        cmd->colors[i] = i < desc->color_count ? desc->colors[i] : NULL;
        cmd->resolves[i] = i < desc->color_count ? desc->resolves[i] : NULL;
    }
}

void dkp_end_pass(void *command) {
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass) || !begin(cmd, 48 + DK_MAX_RENDER_TARGETS * 64))
        return;
    bool resolving = false;
    for (uint32_t i = 0; i < cmd->colors_bound; ++i) {
        // An empty slot of the pass has no target of its own to resolve from.
        if (!cmd->resolves[i] || !cmd->colors[i])
            continue;
        if (!resolving) {
            // The 2D engine reads the multisampled targets once rendering has finished.
            dkCmdBufBarrier(cmd->buffer, DkBarrier_Fragments, 0);
            resolving = true;
        }
        dkCmdBufResolveImage(cmd->buffer, &cmd->colors[i]->view, &cmd->resolves[i]->view);
    }
    for (uint32_t i = 0; i < DK_MAX_RENDER_TARGETS; ++i)
        if (cmd->discard_mask >> i & 1)
            dkCmdBufDiscardColor(cmd->buffer, i);
    if (cmd->depth_discard)
        dkCmdBufDiscardDepthStencil(cmd->buffer);
    cmd->in_pass = false;
}

static void apply_stencil(Command *cmd) {
    const Pipeline *p = cmd->pipeline;
    if (p && p->stencil)
        dkCmdBufSetStencil(cmd->buffer, DkFace_FrontAndBack, p->stencil_write_mask, (uint8_t)cmd->stencil_ref,
                           p->stencil_read_mask);
}

// b222: the empty fragment program the depth-only draws take, made once (never freed: one block).
static DkMemBlock empty_code;
static DkShader empty_fragment;
static bool empty_ready;

bool dkp_empty_fragment(void *ptr, const void *dksh, size_t size) {
    Context *ctx = ptr;
    if (empty_ready)
        return true;
    if (!ctx || !check_dksh(dksh, size, 1))
        return false;
    empty_code = make_memory(ctx->device, (uint64_t)size + DK_SHADER_CODE_UNUSABLE_SIZE,
                             gpu_flags | DkMemBlockFlags_Code);
    if (!empty_code)
        return false;
    memcpy(dkMemBlockGetCpuAddr(empty_code), dksh, size);
    DkShaderMaker maker;
    dkShaderMakerDefaults(&maker, empty_code, 0);
    dkShaderInitialize(&empty_fragment, &maker);
    empty_ready = dkShaderIsValid(&empty_fragment) && dkShaderGetStage(&empty_fragment) == DkStage_Fragment;
    return empty_ready;
}

// b222: starts or ends the depth-only part of an open pass. At its end the pass is as it opened: the
// whole viewport and scissor, no pipeline bound (the next bind writes every state).
void dkp_depth_only(void *command, bool on, uint32_t width, uint32_t height) {
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass && empty_ready) || !begin(cmd, 32))
        return;
    cmd->depth_only = on;
    cmd->pipeline = NULL;
    cmd->bound = NULL;
    const DkViewport viewport = {0, 0, (float)width, (float)height, 0, 1};
    const DkScissor scissor = {0, 0, width, height};
    dkCmdBufSetViewports(cmd->buffer, 0, &viewport, 1);
    dkCmdBufSetScissors(cmd->buffer, 0, &scissor, 1);
}

// dkp_bind in the depth-only part: the same vertex program and states (so the same depth, bit for bit),
// the empty fragment program and no colour written. `begin` has reserved the room.
static void bind_depth_only(Command *cmd, Pipeline *p) {
    const Pipeline *q = cmd->bound;
    if (q != p) {
        const DkShader *shaders[] = {&p->shaders[0], &empty_fragment};
        dkCmdBufBindShaders(cmd->buffer, DkStageFlag_GraphicsMask, shaders, 2);
        dkCmdBufBindRasterizerState(cmd->buffer, &p->raster);
        if (!q) {
            DkColorState color;
            dkColorStateDefaults(&color);
            DkColorWriteState writes;
            dkColorWriteStateDefaults(&writes);
            writes.masks = 0;
            dkCmdBufBindColorState(cmd->buffer, &color);
            dkCmdBufBindColorWriteState(cmd->buffer, &writes);
        }
        dkCmdBufBindMultisampleState(cmd->buffer, &p->multisample);
        dkCmdBufSetSampleMask(cmd->buffer, p->sample_mask);
        dkCmdBufBindDepthStencilState(cmd->buffer, &p->depth_stencil);
        dkCmdBufBindVtxAttribState(cmd->buffer, p->attribs, p->attrib_count);
        dkCmdBufBindVtxBufferState(cmd->buffer, p->buffers, p->buffer_count);
        dkCmdBufSetPrimitiveRestart(cmd->buffer, p->restart_enable, p->restart_index);
    }
    cmd->pipeline = p;
    cmd->bound = p;
}

void dkp_bind(void *command, void *pipeline_ptr) {
    stat_hit(stat_bind);
    bind_count(0);
    Command *cmd = command;
    Pipeline *p = pipeline_ptr;
    if (!require(cmd, cmd->in_pass && p && p->ctx == cmd->ctx) || !begin(cmd, 640))
        return;
    if (cmd->depth_only) {
        bind_depth_only(cmd, p);
        return;
    }
    // E4b: what the pipeline bound before already wrote is skipped (contents compared, so two pipeline
    // objects with the same state share it). NVSW_BIND_DIFF=0 writes everything, as before.
    const Pipeline *q = bind_diff_enabled() ? cmd->bound : NULL;
    if (q == p) {
        cmd->pipeline = p;
        bind_count(1);
        return;
    }
#define SAME(field) (q && memcmp(&q->field, &p->field, sizeof(p->field)) == 0)
    if (!SAME(shaders)) {
        const DkShader *shaders[] = {&p->shaders[0], &p->shaders[1]};
        dkCmdBufBindShaders(cmd->buffer, DkStageFlag_GraphicsMask, shaders, 2);
    } else
        bind_count(2);
    if (!SAME(raster))
        dkCmdBufBindRasterizerState(cmd->buffer, &p->raster);
    if (!SAME(multisample))
        dkCmdBufBindMultisampleState(cmd->buffer, &p->multisample);
    if (!SAME(sample_mask))
        dkCmdBufSetSampleMask(cmd->buffer, p->sample_mask);
    if (!SAME(color))
        dkCmdBufBindColorState(cmd->buffer, &p->color);
    if (p->color.alphaCompareOp != DkCompareOp_Always &&
        !(q && q->color.alphaCompareOp != DkCompareOp_Always && SAME(alpha_ref)))
        dkCmdBufSetAlphaRef(cmd->buffer, p->alpha_ref);
    if (!SAME(writes))
        dkCmdBufBindColorWriteState(cmd->buffer, &p->writes);
    if (p->color_count &&
        !(q && q->color_count == p->color_count && memcmp(q->blends, p->blends, p->color_count * sizeof(p->blends[0])) == 0))
        dkCmdBufBindBlendStates(cmd->buffer, 0, p->blends, p->color_count);
    if (!SAME(depth_stencil))
        dkCmdBufBindDepthStencilState(cmd->buffer, &p->depth_stencil);
    if (!(q && q->attrib_count == p->attrib_count &&
          memcmp(q->attribs, p->attribs, p->attrib_count * sizeof(p->attribs[0])) == 0))
        dkCmdBufBindVtxAttribState(cmd->buffer, p->attribs, p->attrib_count);
    if (!(q && q->buffer_count == p->buffer_count &&
          memcmp(q->buffers, p->buffers, p->buffer_count * sizeof(p->buffers[0])) == 0))
        dkCmdBufBindVtxBufferState(cmd->buffer, p->buffers, p->buffer_count);
    if (!(SAME(restart_enable) && SAME(restart_index)))
        dkCmdBufSetPrimitiveRestart(cmd->buffer, p->restart_enable, p->restart_index);
    if (p->depth_bias && !(q && q->depth_bias && SAME(bias_constant) && SAME(bias_clamp) && SAME(bias_slope)))
        dkCmdBufSetDepthBias(cmd->buffer, p->bias_constant, p->bias_clamp, p->bias_slope);
#undef SAME
    cmd->pipeline = p;
    cmd->bound = p;
    apply_stencil(cmd);
}

void dkp_stencil_reference(void *command, uint32_t reference) {
    Command *cmd = command;
    if (!begin(cmd, 16))
        return;
    cmd->stencil_ref = reference;
    apply_stencil(cmd);
}

void dkp_blend_constant(void *command, const float *rgba) {
    Command *cmd = command;
    if (!begin(cmd, 16))
        return;
    dkCmdBufSetBlendConst(cmd->buffer, rgba[0], rgba[1], rgba[2], rgba[3]);
}

void dkp_viewport(void *command, float x, float y, float w, float h, float min, float max) {
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass) || !begin(cmd, 16))
        return;
    const DkViewport viewport = {x, y, w, h, min, max};
    dkCmdBufSetViewports(cmd->buffer, 0, &viewport, 1);
}

void dkp_scissor(void *command, uint32_t x, uint32_t y, uint32_t w, uint32_t h) {
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass) || !begin(cmd, 8))
        return;
    const DkScissor scissor = {x, y, w, h};
    dkCmdBufSetScissors(cmd->buffer, 0, &scissor, 1);
}

void dkp_vertex_buffer(void *command, uint32_t slot, uint64_t address, uint32_t size) {
    Command *cmd = command;
    if (!require(cmd, slot < DK_MAX_VERTEX_BUFFERS) || !begin(cmd, 8))
        return;
    dkCmdBufBindVtxBuffer(cmd->buffer, slot, address, size);
}

void dkp_index_buffer(void *command, uint32_t format, uint64_t address) {
    stat_hit(stat_index);
    Command *cmd = command;
    if (!begin(cmd, 8))
        return;
    dkCmdBufBindIdxBuffer(cmd->buffer, format, address);
}

// stages: DkStageFlag bits, graphics stages and compute. deko3d keeps bindings per stage.
// Reservations cover all six stages.
void dkp_uniform_buffer(void *command, uint32_t stages, uint32_t slot, uint64_t address, uint32_t size) {
    stat_hit(stat_uniform);
    Command *cmd = command;
    if (!require(cmd, slot < DK_NUM_UNIFORM_BUFS) || !begin(cmd, 6 * 16))
        return;
    for (uint32_t stage = 0; stage <= DkStage_Compute; ++stage)
        if (stages >> stage & 1)
            dkCmdBufBindUniformBuffer(cmd->buffer, stage, slot, address, size);
}

void dkp_storage_buffer(void *command, uint32_t stages, uint32_t slot, uint64_t address, uint32_t size) {
    Command *cmd = command;
    if (!require(cmd, slot < DK_NUM_STORAGE_BUFS) || !begin(cmd, 6 * 16))
        return;
    for (uint32_t stage = 0; stage <= DkStage_Compute; ++stage)
        if (stages >> stage & 1)
            dkCmdBufBindStorageBuffer(cmd->buffer, stage, slot, address, size);
}

void dkp_textures(void *command, uint32_t stages, uint32_t first, const uint32_t *handles, uint32_t count) {
    stat_hit(stat_textures);
    Command *cmd = command;
    if (!require(cmd, handles && first <= DK_NUM_TEXTURE_BINDINGS && count <= DK_NUM_TEXTURE_BINDINGS - first) ||
        !begin(cmd, 6 * (count + 16)))
        return;
    for (uint32_t stage = 0; stage <= DkStage_Compute; ++stage)
        if (stages >> stage & 1)
            dkCmdBufBindTextures(cmd->buffer, stage, first, handles, count);
}

// Storage images: handles are dkMakeImageHandle(load/store descriptor id).
void dkp_images(void *command, uint32_t stages, uint32_t first, const uint32_t *handles, uint32_t count) {
    Command *cmd = command;
    if (!require(cmd, handles && first <= DK_NUM_IMAGE_BINDINGS && count <= DK_NUM_IMAGE_BINDINGS - first) ||
        !begin(cmd, 6 * (count + 16)))
        return;
    for (uint32_t stage = 0; stage <= DkStage_Compute; ++stage)
        if (stages >> stage & 1)
            dkCmdBufBindImages(cmd->buffer, stage, first, handles, count);
}

// Copies `size` bytes into this command list's upload arena, aligned for uniform buffers.
// Returns the GPU address, or DK_GPU_ADDR_INVALID. The arena lives until the list is freed.
uint64_t dkp_upload(void *command, const void *data, uint32_t size) {
    Command *cmd = command;
    const uint32_t arena_size = 1u << (slot_min_shift + arena_class);
    const uint32_t aligned = (size + DK_UNIFORM_BUF_ALIGNMENT - 1) & ~(DK_UNIFORM_BUF_ALIGNMENT - 1);
    if (!require(cmd, data && size && aligned <= arena_size))
        return DK_GPU_ADDR_INVALID;
    if (!cmd->arena_count || cmd->arena_used + aligned > arena_size) {
        Slot *slot = cmd->arena_count < 16 ? take_slot(cmd->ctx, 1, arena_class) : NULL;
        if (!require(cmd, slot != NULL))
            return DK_GPU_ADDR_INVALID;
        cmd->arena[cmd->arena_count++] = slot;
        cmd->arena_used = 0;
    }
    Slot *slot = cmd->arena[cmd->arena_count - 1];
    const uint32_t offset = slot->offset + cmd->arena_used;
    memcpy((uint8_t *)dkMemBlockGetCpuAddr(slot->memory) + offset, data, size);
    cmd->arena_used += aligned;
    return dkMemBlockGetGpuAddr(slot->memory) + offset;
}

void dkp_draw(void *command, uint32_t vertices, uint32_t instances, uint32_t first_vertex, uint32_t first_instance) {
    stat_hit(stat_draw);
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass && cmd->pipeline) || !vertices || !instances || !begin(cmd, 16))
        return;
    dkCmdBufDraw(cmd->buffer, cmd->pipeline->primitive, vertices, instances, first_vertex, first_instance);
}

void dkp_draw_indexed(void *command, uint32_t indices, uint32_t instances, uint32_t first_index,
                      int32_t base_vertex, uint32_t first_instance) {
    stat_hit(stat_draw);
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass && cmd->pipeline) || !indices || !instances || !begin(cmd, 16))
        return;
    dkCmdBufDrawIndexed(cmd->buffer, cmd->pipeline->primitive, indices, instances, first_index, base_vertex,
                        first_instance);
}

void dkp_draw_indirect(void *command, bool indexed, uint64_t address, uint32_t count, uint32_t stride) {
    Command *cmd = command;
    if (!require(cmd, cmd->in_pass && cmd->pipeline))
        return;
    for (uint32_t i = 0; i < count && begin(cmd, 16); ++i, address += stride) {
        if (indexed)
            dkCmdBufDrawIndexedIndirect(cmd->buffer, cmd->pipeline->primitive, address);
        else
            dkCmdBufDrawIndirect(cmd->buffer, cmd->pipeline->primitive, address);
        cmd->entries += 2; // the draw, then its parameters (maxwell/gpu_3d_base.cpp)
    }
}

void dkp_bind_compute(void *command, void *pipeline_ptr) {
    Command *cmd = command;
    ComputePipeline *p = pipeline_ptr;
    if (!require(cmd, !cmd->in_pass && p && p->ctx == cmd->ctx) || !begin(cmd, 64))
        return;
    const DkShader *shader = &p->shader;
    dkCmdBufBindShaders(cmd->buffer, DkStageFlag_Compute, &shader, 1);
}

void dkp_dispatch(void *command, uint32_t x, uint32_t y, uint32_t z) {
    Command *cmd = command;
    if (!require(cmd, !cmd->in_pass) || !x || !y || !z || !begin(cmd, 64))
        return;
    dkCmdBufDispatchCompute(cmd->buffer, x, y, z);
    cmd->entries += 2; // a control command here, and the queue's own commands for the job
}

void dkp_dispatch_indirect(void *command, uint64_t address) {
    Command *cmd = command;
    if (!require(cmd, !cmd->in_pass) || !begin(cmd, 64))
        return;
    dkCmdBufDispatchComputeIndirect(cmd->buffer, address);
    cmd->entries += 8; // as dkp_dispatch, and each of the three parameters (maxwell/gpu_compute.cpp)
}

// Queries: counter reports are 16 bytes, {u64 value, u64 timestamp}, 16-byte aligned.
void dkp_report(void *command, uint32_t counter, uint64_t address) {
    Command *cmd = command;
    if (!require(cmd, !(address & 15)) || !begin(cmd, 16))
        return;
    dkCmdBufReportCounter(cmd->buffer, counter, address);
}

void dkp_reset_counter(void *command, uint32_t counter) {
    Command *cmd = command;
    if (!begin(cmd, 8))
        return;
    dkCmdBufResetCounter(cmd->buffer, counter);
}

// Copies and barriers

void dkp_copy_buffer(void *command, uint64_t from, uint64_t to, uint64_t size) {
    Command *cmd = command;
    if (!require(cmd, !cmd->in_pass && !((from | to | size) & 3)))
        return;
    while (size && begin(cmd, 16)) {
        const uint32_t chunk = size > copy_chunk_size ? copy_chunk_size : (uint32_t)size;
        dkCmdBufCopyBuffer(cmd->buffer, from, to, chunk);
        from += chunk;
        to += chunk;
        size -= chunk;
    }
    cmd->copied = true; // bloque 132: la próxima barrera es Full
}

void dkp_clear_buffer(void *command, uint64_t to, uint64_t size) {
    Command *cmd = command;
    if (!require(cmd, !cmd->in_pass && !((to | size) & 3)))
        return;
    const DkGpuAddr zeroes = dkMemBlockGetGpuAddr(cmd->ctx->zeroes);
    while (size && begin(cmd, 16)) {
        const uint32_t chunk = size > zero_block_size ? zero_block_size : (uint32_t)size;
        dkCmdBufCopyBuffer(cmd->buffer, zeroes, to, chunk);
        to += chunk;
        size -= chunk;
    }
    cmd->copied = true; // bloque 132: la próxima barrera es Full
}

static void region_view(DkImageView *view, const Texture *texture, const DkpRegion *region, DkImageRect *rect) {
    dkImageViewDefaults(view, &texture->image);
    view->mipLevelOffset = region->mip;
    // z is the first array layer, or the first slice of a 3D image; deko3d treats both as depth.
    *rect = (DkImageRect){region->x, region->y, region->z, region->width, region->height, region->depth};
}

// row_bytes and layer_bytes describe the buffer side; 0 means tightly packed.
void dkp_copy_buffer_image(void *command, bool to_image, uint64_t address, uint32_t row_bytes, uint32_t layer_bytes,
                           void *texture_ptr, const DkpRegion *region) {
    Command *cmd = command;
    Texture *texture = texture_ptr;
    if (!require(cmd, !cmd->in_pass && texture && region && region->width && region->height && region->depth) ||
        !begin(cmd, 96))
        return;
    DkImageView view;
    DkImageRect rect;
    region_view(&view, texture, region, &rect);
    const DkCopyBuf buf = {address, row_bytes, layer_bytes};
    if (to_image)
        dkCmdBufCopyBufferToImage(cmd->buffer, &buf, &view, &rect, 0);
    else
        dkCmdBufCopyImageToBuffer(cmd->buffer, &view, &rect, &buf, 0);
    cmd->copied = true; // bloque 132: la próxima barrera es Full
}

void dkp_copy_image(void *command, void *src_ptr, const DkpRegion *src_region, void *dst_ptr,
                    const DkpRegion *dst_region) {
    Command *cmd = command;
    Texture *src = src_ptr;
    Texture *dst = dst_ptr;
    if (!require(cmd, !cmd->in_pass && src && dst && src_region && dst_region) || !begin(cmd, 128))
        return;
    DkImageView src_view, dst_view;
    DkImageRect src_rect, dst_rect;
    region_view(&src_view, src, src_region, &src_rect);
    region_view(&dst_view, dst, dst_region, &dst_rect);
    dkCmdBufCopyImage(cmd->buffer, &src_view, &src_rect, &dst_view, &dst_rect, 0);
    cmd->copied = true; // bloque 132: la próxima barrera es Full
}

// invalidate: DkInvalidateFlags bits for what the next commands read. The barrier is recorded
// before the next command, so back-to-back barriers (wgpu-core transitions buffers, then
// textures) cost one.
void dkp_barrier(void *command, uint32_t invalidate) {
    Command *cmd = command;
    if (!require(cmd, true))
        return;
    cmd->barrier_pending = true;
    cmd->barrier_invalidate |= invalidate;
}

// Presentation

// Clears the images to opaque black. A frame presented before anything draws to it (Bevy's first,
// while its blit pipeline compiles) otherwise shows whatever the memory last held, such as a frame
// of the previous app. Best effort: if this fails, the images keep their old contents.
static void clear_swapchain_images(Context *ctx, const DkImage *const *images, uint32_t count, uint32_t width,
                                   uint32_t height) {
    DkMemBlock memory = make_memory(ctx->device, DK_MEMBLOCK_ALIGNMENT, gpu_flags);
    if (!memory)
        return;
    DkCmdBufMaker maker;
    dkCmdBufMakerDefaults(&maker, ctx->device);
    DkCmdBuf buffer = dkCmdBufCreate(&maker);
    if (buffer) {
        dkCmdBufAddMemory(buffer, memory, 0, DK_MEMBLOCK_ALIGNMENT);
        const DkViewport viewport = {0, 0, (float)width, (float)height, 0, 1};
        const DkScissor scissor = {0, 0, width, height};
        for (uint32_t i = 0; i < count; ++i) {
            DkImageView view;
            dkImageViewDefaults(&view, images[i]);
            dkCmdBufBindRenderTarget(buffer, &view, NULL);
            dkCmdBufSetViewports(buffer, 0, &viewport, 1);
            dkCmdBufSetScissors(buffer, 0, &scissor, 1);
            dkCmdBufClearColorFloat(buffer, 0, DkColorMask_RGBA, 0.0f, 0.0f, 0.0f, 1.0f);
        }
        DkCmdList list = dkCmdBufFinishList(buffer);
        mutexLock(&ctx->queue_lock);
        if (queue_healthy_locked(ctx)) {
            dkQueueSubmitCommands(ctx->queue, list);
            dkQueueWaitIdle(ctx->queue);
            queue_healthy_locked(ctx); // marks the queue lost if the clear faulted
        }
        mutexUnlock(&ctx->queue_lock);
        dkCmdBufDestroy(buffer);
    }
    destroy_memory(memory, gpu_flags);
}

void *dkp_swapchain(void *ptr, void *native_window, void *const *textures, uint32_t count, uint32_t width,
                    uint32_t height) {
    Context *ctx = ptr;
    if (!ctx || !native_window || !textures || !count || count > 8 || !width || !height)
        return NULL;
    const DkImage *images[8];
    for (uint32_t i = 0; i < count; ++i)
        images[i] = &((const Texture *)textures[i])->image;
    clear_swapchain_images(ctx, images, count, width, height);
    Swapchain *swapchain = malloc(sizeof(*swapchain));
    if (!swapchain)
        return NULL;
    DkSwapchainMaker maker;
    dkSwapchainMakerDefaults(&maker, ctx->device, native_window, images, count);
    swapchain->ctx = ctx;
    swapchain->native = dkSwapchainCreate(&maker);
    if (!swapchain->native) {
        free(swapchain);
        return NULL;
    }
    return swapchain;
}

// The caller makes sure no submitted work still renders to the swapchain's images.
void dkp_swapchain_free(void *ptr) {
    Swapchain *swapchain = ptr;
    if (!swapchain)
        return;
    Context *ctx = swapchain->ctx;
    mutexLock(&ctx->queue_lock);
    if (ctx->queue)
        dkQueueWaitIdle(ctx->queue);
    mutexUnlock(&ctx->queue_lock);
    dkSwapchainDestroy(swapchain->native);
    free(swapchain);
}

void dkp_swapchain_interval(void *ptr, uint32_t interval) {
    Swapchain *swapchain = ptr;
    if (swapchain)
        dkSwapchainSetSwapInterval(swapchain->native, interval);
}

// Blocks the CPU until the compositor returns an image; the queue then waits on the GPU
// for the image to be released before running later submissions. Returns the slot, or -1.
int dkp_acquire(void *ptr) {
    Swapchain *swapchain = ptr;
    if (!swapchain)
        return -1;
    int slot = -1;
    DkFence fence;
    dkSwapchainAcquireImage(swapchain->native, &slot, &fence);
    Context *ctx = swapchain->ctx;
    mutexLock(&ctx->queue_lock);
    bool ok = slot >= 0 && queue_healthy_locked(ctx);
    if (ok)
        dkQueueWaitFence(ctx->queue, &fence);
    mutexUnlock(&ctx->queue_lock);
    return ok ? slot : -1;
}

bool dkp_present(void *ptr, int slot) {
    Swapchain *swapchain = ptr;
    if (!swapchain || slot < 0)
        return false;
    Context *ctx = swapchain->ctx;
    mutexLock(&ctx->queue_lock);
    bool ok = queue_healthy_locked(ctx);
    bool wait = false;
    DkFence earlier;
    memset(&earlier, 0, sizeof(earlier));
    if (ok) {
        dkQueuePresentImage(ctx->queue, swapchain->native, slot);
        ok = queue_healthy_locked(ctx);
    }
    if (ok && frames_paced) {
        // The frame's last kickoff says when the GPU is past it; none left: it already is.
        const uint32_t at = ctx->frames_presented % 4;
        ctx->frame_pending[at] = ctx->kick_count != 0;
        if (ctx->kick_count)
            ctx->frame_fences[at] = ctx->kicks[(ctx->kick_head + ctx->kick_count - 1) % kick_slots].fence;
        const uint32_t before = (ctx->frames_presented + 4 - frames_ahead) % 4;
        wait = ctx->frame_pending[before];
        if (wait)
            earlier = ctx->frame_fences[before];
        ctx->frame_pending[before] = false;
        ++ctx->frames_presented;
    }
    mutexUnlock(&ctx->queue_lock);
    // Without the lock, as wait_room_unlocked (a DkFence is a value). A GPU that takes longer only loses the pace.
    if (wait)
        dkFenceWait(&earlier, 250000000);
    return ok;
}

// SaltySD CMIF and overlay ABI, documented by StevensND/nfsmw-nx
// (docs/console-overlays.md and extras/saltynx-template, GPL-3.0).
// Only the mapping returned by SaltySD is accessed. Rust serializes these calls.
#pragma once

enum { OverlayPage = 4096, FpsMagic = 0x465053, ModeMagic = 0x5452584e };
typedef struct __attribute__((packed)) {
    u16 w, h, count;
} OverlaySize;
typedef struct __attribute__((packed)) {
    u32 magic;
    u8 fps;
    float mean;
    u8 alive, reserved[4], api;
    u32 ticks[10];
    u8 buffers[5];
    OverlaySize render[8], viewport[8];
    u8 flags[9];
    u64 frames;
    s8 expected;
} OverlayFPS;
typedef struct __attribute__((packed)) {
    u32 magic;
    u8 docked, system, active, sizes, ddr;
} OverlayMode;
_Static_assert(sizeof(OverlayFPS) == 174 && offsetof(OverlayFPS, frames) == 165, "NX-FPS ABI");
_Static_assert(sizeof(OverlayMode) == 9, "NXRT ABI");

static SharedMemory overlay_memory;
static u8 *overlay_page;
static volatile OverlayFPS *overlay_fps;
static volatile OverlayMode *overlay_mode;
static u64 overlay_last, overlay_epoch, overlay_count;
static u32 overlay_samples, overlay_pos;
static bool overlay_seed;

static void *overlay_slot(Service *session, u32 magic, u64 bytes, Result *error) {
    for (size_t i = 0; i <= OverlayPage - bytes; i += 4) {
        u32 tag;
        memcpy(&tag, overlay_page + i, sizeof(tag));
        if (tag == magic)
            return overlay_page + i;
    }
    u64 offset = 0;
    Result rc = serviceDispatchInOut(session, 6, bytes, offset, .in_send_pid = true);
    if (R_FAILED(rc) || offset > OverlayPage - bytes) {
        *error = R_FAILED(rc) ? rc : 0xffffffffu;
        return NULL;
    }
    u8 *slot = overlay_page + offset;
    memset(slot, 0, bytes);
    if (magic == ModeMagic)
        ((OverlayMode *)slot)->system = 1;
    memcpy(slot, &magic, sizeof(magic));
    return slot;
}

// Called at startup and on the host thread for recovery. Never open IPC on present.
static u32 overlay_poll(u32 *status) {
    if (overlay_fps && overlay_fps->magic != FpsMagic)
        overlay_fps = NULL;
    if (overlay_mode && overlay_mode->magic != ModeMagic)
        overlay_mode = NULL;
    Result rc = 0;
    if (!overlay_fps || !overlay_mode) {
        const char *ports[] = {"SaltySD", "InjectServ"};
        for (unsigned i = 0; i < 2; ++i) {
            Handle handle = INVALID_HANDLE;
            rc = svcConnectToNamedPort(&handle, ports[i]);
            if (R_FAILED(rc))
                continue;
            Service session = {.session = handle};
            if (!overlay_page) {
                Handle mem = INVALID_HANDLE;
                rc = serviceDispatch(&session, 7, .in_send_pid = true,
                                     .out_handle_attrs = {SfOutHandleAttr_HipcCopy}, .out_handles = &mem);
                if (R_SUCCEEDED(rc)) {
                    shmemLoadRemote(&overlay_memory, mem, OverlayPage, Perm_Rw);
                    rc = shmemMap(&overlay_memory);
                    if (R_SUCCEEDED(rc))
                        overlay_page = shmemGetAddr(&overlay_memory);
                    else
                        shmemClose(&overlay_memory);
                }
            }
            if (overlay_page) {
                if (!overlay_fps) {
                    overlay_fps = overlay_slot(&session, FpsMagic, sizeof(OverlayFPS), &rc);
                    overlay_last = 0;
                }
                if (!overlay_mode)
                    overlay_mode = overlay_slot(&session, ModeMagic, sizeof(OverlayMode), &rc);
            }
            u64 end = 0;
            serviceDispatchIn(&session, 0, end, .in_send_pid = true);
            svcCloseHandle(handle);
            if (overlay_page)
                break;
        }
    }
    // SaltySD may reset the page while reserving the first block.
    if (overlay_fps && overlay_fps->magic != FpsMagic)
        overlay_fps = NULL;
    if (overlay_mode && overlay_mode->magic != ModeMagic)
        overlay_mode = NULL;
    *status = overlay_fps ? 1u : 0u;
    if (overlay_mode) {
        bool real = appletGetOperationMode() == AppletOperationMode_Console;
        bool system = overlay_mode->system != 0;
        if (system)
            overlay_mode->docked = real;
        bool docked = system ? real : overlay_mode->docked != 0;
        overlay_mode->active = 1;
        *status |= 2u | (docked ? 4u : 0u) | (system ? 8u : 0u);
    }
    return rc;
}

u32 dkp_overlay_poll(u32 *status) {
    static bool started;
    bool startup = !started;
    started = true;
    Result rc = overlay_poll(status);
    // Some forwarders only have one session. Before starting the game's
    // workers, distinguish a busy SaltySD from process-wide exhaustion.
    if (startup && !overlay_page && rc == 0x10801 && serviceIsActive(smGetServiceSession())) {
        Handle probe = INVALID_HANDLE;
        Result check = svcConnectToNamedPort(&probe, "sm:");
        if (R_SUCCEEDED(check)) {
            svcCloseHandle(probe);
        } else if (check == 0x10801) {
            smExit();
            rc = overlay_poll(status);
            Result restored = smInitialize();
            if (R_FAILED(restored))
                return restored;
        }
    }
    return rc;
}

void dkp_overlay_frame(u32 render, u32 output) {
    ++overlay_count;
    volatile OverlayFPS *p = overlay_fps;
    if (!p || p->magic != FpsMagic)
        return;
    u64 now = armGetSystemTick();
    if (!overlay_last) {
        overlay_epoch = now;
        overlay_samples = overlay_pos = 0;
        overlay_seed = true;
        p->fps = 0;
        p->mean = 0;
    } else {
        u64 elapsed = now - overlay_last;
        u32 ticks = elapsed > UINT32_MAX ? UINT32_MAX : (u32)elapsed;
        if (overlay_seed) {
            overlay_seed = false;
            for (unsigned i = 0; i < 10; ++i)
                p->ticks[i] = ticks;
        }
        p->ticks[overlay_pos] = ticks;
        overlay_pos = (overlay_pos + 1) % 10;
        ++overlay_samples;
        u64 freq = armGetSystemTickFreq();
        if (now - overlay_epoch >= freq) {
            double rate = (double)overlay_samples * freq / (now - overlay_epoch);
            p->fps = rate >= 255 ? 255 : (u8)(rate + 0.5);
            u64 sum = 0;
            for (unsigned i = 0; i < 10; ++i)
                sum += p->ticks[i];
            p->mean = sum ? (float)(10.0 * freq / sum) : 0;
            overlay_epoch = now;
            overlay_samples = 0;
        }
    }
    overlay_last = now;
    p->api = 0; // deko3d has no dedicated NX-FPS id.
    p->frames = overlay_count;
    u16 count = p->fps ? p->fps : 1;
    p->render[0] = (OverlaySize){render >> 16, render & 65535, count};
    p->viewport[0] = (OverlaySize){output >> 16, output & 65535, count};
    p->alive = 1;
}

// nv-rs switch (plan 6b, E1): the C API wgpu-dk's bridge links (dkp_uam_compile / dkp_uam_free, as the
// console-library patch of bevy-horizon's uam 1.1.0 had it) over renut-nx's uam (uam_api.h): the same
// compiler with its frontend kept resident between compiles and banjo-nx's codegen passes behind flags.
//
// uam is not reentrant (one static gl_context): every compile runs under one lock. The flags come from
// NVSW_UAM_FLAGS (banjo-nx's bits: 1 PRMT, 2 storage offset fold, 4 shift distribution, 8 fragment
// interpolation cache, 16 per-shader choice of 8, 256 uniform joins); unset, 0: the passes off, the code
// the stock uam gives. The flags are part of the DKSH cache key (dkp_uam_flags).
#include "uam_api.h"

#include <pthread.h>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <cstdio>

static pthread_mutex_t s_lock = PTHREAD_MUTEX_INITIALIZER;
static bool s_ready = false;
static unsigned s_flags = 0;

static void ready_locked()
{
	if (s_ready)
		return;
	const char* env = getenv("NVSW_UAM_FLAGS");
	// Decimal, or hexadecimal with 0x: as wgpu-dk's shader_cache::uam_flags reads it for the cache key.
	if (env)
	{
		while (*env == ' ' || *env == '\t')
			env++;
		bool hex = env[0] == '0' && (env[1] == 'x' || env[1] == 'X');
		s_flags = (unsigned)strtoul(env, nullptr, hex ? 16 : 10);
	}
	uam::init(true);
	uam::setBanjoFlags(s_flags);
	s_ready = true;
}

extern "C" {

// The flags the compiles use (read once, at the first call).
unsigned dkp_uam_flags(void)
{
	pthread_mutex_lock(&s_lock);
	ready_locked();
	unsigned f = s_flags;
	pthread_mutex_unlock(&s_lock);
	return f;
}

// stage is uam's pipeline_stage value (0 vertex, 4 fragment, 5 compute). Returns a malloc'd DKSH image
// (free with dkp_uam_free), or NULL when the GLSL does not compile; uam's log goes to stderr.
uint8_t* dkp_uam_compile(int stage, const char* glsl, size_t* size)
{
	if (!glsl || !size)
		return nullptr;
	uam::Stage s;
	switch (stage)
	{
		case 0: s = uam::Stage::Vertex; break;
		case 1: s = uam::Stage::TessCtrl; break;
		case 2: s = uam::Stage::TessEval; break;
		case 3: s = uam::Stage::Geometry; break;
		case 4: s = uam::Stage::Fragment; break;
		case 5: s = uam::Stage::Compute; break;
		default: *size = 0; return nullptr;
	}
	uint8_t* out = nullptr;
	size_t n = 0;
	pthread_mutex_lock(&s_lock);
	ready_locked();
	uam::Result r = uam::compile(s, glsl);
	pthread_mutex_unlock(&s_lock);
	if (r.ok && !r.dksh.empty())
	{
		out = (uint8_t*)malloc(r.dksh.size());
		if (out)
		{
			memcpy(out, r.dksh.data(), r.dksh.size());
			n = r.dksh.size();
		}
	}
	else if (!r.log.empty())
	{
		fputs(r.log.c_str(), stderr);
	}
	*size = n;
	return out;
}

void dkp_uam_free(void* dksh)
{
	free(dksh);
}

}

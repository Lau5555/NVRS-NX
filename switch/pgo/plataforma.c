/* Runtime mínimo de perfiles (PGO) para el port de nv-rs a la Switch (bloque 144).
 * Las secciones que deja la instrumentación de LLVM, por sus símbolos __start_/__stop_ (como
 * InstrProfilingPlatformLinux.c, sin el ID de build ni nada de ELF/dlopen), y una función para
 * que nvhost pida el perfil en memoria y lo escriba él mismo en la SD. */
#include "InstrProfiling.h"
#include "InstrProfilingInternal.h"

#define S(n) INSTR_PROF_SECT_START(n)
#define E(n) INSTR_PROF_SECT_STOP(n)
extern __llvm_profile_data S(INSTR_PROF_DATA_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern __llvm_profile_data E(INSTR_PROF_DATA_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char S(INSTR_PROF_CNTS_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char E(INSTR_PROF_CNTS_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern VTableProfData S(INSTR_PROF_VTAB_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern VTableProfData E(INSTR_PROF_VTAB_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char S(INSTR_PROF_VNAME_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char E(INSTR_PROF_VNAME_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char S(INSTR_PROF_BITS_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char E(INSTR_PROF_BITS_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char S(INSTR_PROF_NAME_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern char E(INSTR_PROF_NAME_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern ValueProfNode S(INSTR_PROF_VNODES_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;
extern ValueProfNode E(INSTR_PROF_VNODES_COMMON) COMPILER_RT_VISIBILITY COMPILER_RT_WEAK;

COMPILER_RT_VISIBILITY const __llvm_profile_data *__llvm_profile_begin_data(void) { return &S(INSTR_PROF_DATA_COMMON); }
COMPILER_RT_VISIBILITY const __llvm_profile_data *__llvm_profile_end_data(void) { return &E(INSTR_PROF_DATA_COMMON); }
COMPILER_RT_VISIBILITY const char *__llvm_profile_begin_names(void) { return &S(INSTR_PROF_NAME_COMMON); }
COMPILER_RT_VISIBILITY const char *__llvm_profile_end_names(void) { return &E(INSTR_PROF_NAME_COMMON); }
COMPILER_RT_VISIBILITY const char *__llvm_profile_begin_vtabnames(void) { return &S(INSTR_PROF_VNAME_COMMON); }
COMPILER_RT_VISIBILITY const char *__llvm_profile_end_vtabnames(void) { return &E(INSTR_PROF_VNAME_COMMON); }
COMPILER_RT_VISIBILITY const VTableProfData *__llvm_profile_begin_vtables(void) { return &S(INSTR_PROF_VTAB_COMMON); }
COMPILER_RT_VISIBILITY const VTableProfData *__llvm_profile_end_vtables(void) { return &E(INSTR_PROF_VTAB_COMMON); }
COMPILER_RT_VISIBILITY char *__llvm_profile_begin_counters(void) { return &S(INSTR_PROF_CNTS_COMMON); }
COMPILER_RT_VISIBILITY char *__llvm_profile_end_counters(void) { return &E(INSTR_PROF_CNTS_COMMON); }
COMPILER_RT_VISIBILITY char *__llvm_profile_begin_bitmap(void) { return &S(INSTR_PROF_BITS_COMMON); }
COMPILER_RT_VISIBILITY char *__llvm_profile_end_bitmap(void) { return &E(INSTR_PROF_BITS_COMMON); }
COMPILER_RT_VISIBILITY ValueProfNode *__llvm_profile_begin_vnodes(void) { return &S(INSTR_PROF_VNODES_COMMON); }
COMPILER_RT_VISIBILITY ValueProfNode *__llvm_profile_end_vnodes(void) { return &E(INSTR_PROF_VNODES_COMMON); }
COMPILER_RT_VISIBILITY ValueProfNode *CurrentVNode = &S(INSTR_PROF_VNODES_COMMON);
COMPILER_RT_VISIBILITY ValueProfNode *EndVNode = &E(INSTR_PROF_VNODES_COMMON);

/* Sin ID de build: llvm-profdata no lo necesita para un perfil de un solo binario. */
COMPILER_RT_VISIBILITY int __llvm_write_binary_ids(ProfDataWriter *Writer) { (void)Writer; return 0; }

/* Lo que pide rustc con -Cprofile-generate: que el runtime esté enlazado. */
int __llvm_profile_runtime;

/* Para nvhost: el tamaño del perfil y el perfil escrito en `buf` (0 si salió bien). */
uint64_t nvsw_pgo_tamano(void) { return __llvm_profile_get_size_for_buffer(); }
int nvsw_pgo_volcar(char *buf) { return __llvm_profile_write_buffer(buf); }

/* Lo que el build instrumentado ya no puede descartar al enlazar (los datos del perfil apuntan a
 * cada función instrumentada, y algunas llaman a estas). El build normal no las tiene porque el
 * enlazador las saca. Débiles: si libnx o newlib trae una, gana la suya. */
#include <errno.h>
#include <malloc.h>
#include <sys/types.h>
__attribute__((weak)) int posix_memalign(void **out, size_t align, size_t size) {
    void *p = memalign(align, size);
    if (!p) return ENOMEM;
    *out = p;
    return 0;
}
__attribute__((weak)) ssize_t pwrite(int fd, const void *buf, size_t n, off_t off) { (void)fd; (void)buf; (void)n; (void)off; errno = ENOSYS; return -1; }
__attribute__((weak)) int chown(const char *p, uid_t u, gid_t g) { (void)p; (void)u; (void)g; errno = ENOSYS; return -1; }
__attribute__((weak)) int lchown(const char *p, uid_t u, gid_t g) { (void)p; (void)u; (void)g; errno = ENOSYS; return -1; }
__attribute__((weak)) int fchown(int fd, uid_t u, gid_t g) { (void)fd; (void)u; (void)g; errno = ENOSYS; return -1; }
__attribute__((weak)) int chroot(const char *p) { (void)p; errno = ENOSYS; return -1; }
__attribute__((weak)) pid_t getppid(void) { return 0; }
__attribute__((weak)) int mkfifo(const char *p, mode_t m) { (void)p; (void)m; errno = ENOSYS; return -1; }
__attribute__((weak)) int pipe(int fds[2]) { (void)fds; errno = ENOSYS; return -1; }

#ifndef MIAOBILI_MBX_H
#define MIAOBILI_MBX_H
#include <stdint.h>
#include <string.h>
#ifdef _WIN32
#define MBX_PUBLIC __declspec(dllexport)
#else
#define MBX_PUBLIC __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif
/* The only loader entry. Interface names are open-ended. Two modules can
 * negotiate a private table without extending the loader. The returned table
 * remains valid while this module is leased. Unknown name/version => NULL.
 * platform_env is the calling thread's borrowed JNIEnv* in Android media
 * workers. Portable clients may pass NULL. Never retain this pointer. */
typedef const void *(*MbxQuery)(const char *name, uint32_t version, void *platform_env);
MBX_PUBLIC const void *mbx_query(const char *name, uint32_t version, void *platform_env);
#define MBX_EXPORT_TABLE(interface_name,table) \
    const void *mbx_query(const char *name, uint32_t version, void *env) { \
        (void)env; return version==2 && strcmp(name,interface_name)==0 ? &(table) : NULL; \
    }

/* Optional "mbx.service" table. Input/output are byte strings. Emit copies
 * immediately. Multiple emits concatenate. Services choose their own protocol.
 * All paths use UTF-8. Calls on a single instance are serialized. */
typedef int32_t (*MbxWrite)(void *sink, const uint8_t *bytes, uintptr_t length);
typedef struct {
    uint32_t abi, size;
    void *(*create)(const char *assets, const char *cache);
    void (*destroy)(void *);
    int32_t (*call)(void *instance, const char *method, const uint8_t *input,
                    uintptr_t length, MbxWrite emit, void *sink);
} MbxService;
#ifdef __cplusplus
}
#endif
#endif

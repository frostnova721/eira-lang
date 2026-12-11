#ifndef EIRA_H
#define EIRA_H

#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct EiraRuntime EiraRuntime;
    typedef struct EiraReply EiraReply;

    enum
    {
        EIRA_DONE = 0,
        EIRA_WAITING = 1,
        EIRA_ERROR = 2,
    };

    typedef void (*EiraSyncCallback)(uint64_t tag, EiraReply *reply, const uint8_t *args, size_t args_len);
    typedef void (*EiraDeferredCallback)(uint64_t tag, uint64_t ticket, const uint8_t *args, size_t args_len);

    typedef struct EiraModule
    {
        const char *name;   /* Full tether name, for example "relic.module". */
        const char *source;
    } EiraModule;

    /* All strings are NUL-terminated UTF-8 and borrowed for this call.
       modules may be NULL when module_count is zero.
       On failure, returns NULL and writes a diagnostic if out_error is supplied.
       Free that diagnostic with eira_free_error. */
    EiraRuntime *eira_load(const char *source, const EiraModule *modules,
                           size_t module_count, char **out_error);
    EiraRuntime *eira_new(const char *source);
    void eira_free_error(char *error);
    void eira_free(EiraRuntime *runtime);

    int eira_start(EiraRuntime *runtime);
    int eira_resume(EiraRuntime *runtime);

    /* Borrowed from the runtime. Copy before another error or eira_free. */
    const char *eira_get_error(EiraRuntime *runtime);

    int eira_register_sync(EiraRuntime *runtime, const char *name,
                           uint64_t tag, EiraSyncCallback callback);
    int eira_register_deferred(EiraRuntime *runtime, const char *name,
                               uint64_t tag, EiraDeferredCallback callback);

    /* ok=true supplies an encoded value. ok=false supplies UTF-8 error text. */
    void eira_reply(EiraReply *reply, bool ok, const uint8_t *bytes, size_t len);
    void eira_complete(EiraRuntime *runtime, uint64_t ticket, bool ok,
                       const uint8_t *bytes, size_t len);

    /* DONE means the cast was queued. Drive it with eira_resume.
       out_handle belongs to this runtime and identifies this invocation. */
    int eira_cast(EiraRuntime *runtime, const char *name,
                  const uint8_t *args, size_t args_len, uint64_t *out_handle);

    /* Inspect a named spell before scheduling it. Only read out_is_long on DONE. */
    int eira_is_long(EiraRuntime *runtime, const char *name, size_t arg_count,
                     bool *out_is_long);

    /* WAITING keeps the handle live. Reading a finished cast consumes it.
       On DONE, copy the borrowed bytes before the next successful result read
       or eira_free. On ERROR, read eira_get_error. */
    int eira_result(EiraRuntime *runtime, uint64_t handle,
                    const uint8_t **out_bytes, size_t *out_len);

#ifdef __cplusplus
}
#endif

#endif // EIRA_H

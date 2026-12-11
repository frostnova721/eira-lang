#include "eira.h"
#include <stdio.h>
#include <string.h>

int main(void)
{
    char *error = NULL;
    EiraRuntime *runtime = eira_load("spell double(n: Num):: Num { release n * 2; }", NULL, 0, &error);

    if (runtime == NULL)
    {
        fprintf(stderr, "LOAD FAILED: %s\n", error ? error : "no diagnostic");
        eira_free_error(error);
        return 1;
    }

    int exit_code = 1;
    if (eira_start(runtime) != EIRA_DONE)
    {
        goto runtime_error;
    }

    const uint8_t args[] = {
        4,                           /* List */
        1, 0, 0, 0,                  /* one item, little-endian u32 */
        1,                           /* Num */
        0, 0, 0, 0, 0, 0, 0x35, 0x40 /* 21.0, little-endian f64 */
    };

    uint64_t handle = 0;
    if (eira_cast(runtime, "double", args, sizeof(args), &handle) != EIRA_DONE)
    {
        goto runtime_error;
    }

    const uint8_t *res = NULL;
    size_t len = 0;

    if (eira_resume(runtime) != EIRA_DONE)
    {
        goto runtime_error;
    }

    if (eira_result(runtime, handle, &res, &len) != EIRA_DONE)
    {
        goto runtime_error;
    }

    const uint8_t expected[] = {1, 0, 0, 0, 0, 0, 0, 0x45, 0x40};

    if (len != sizeof(expected) || memcmp(res, expected, len) != 0)
    {
        fprintf(stderr, "Unexpected result: ");
        for (size_t i = 0; i < len; ++i)
        {
            fprintf(stderr, "%02x ", res[i]);
        }
        fprintf(stderr, "\n");
        goto cleanup;
    }

    puts("double(21) = 42");
    exit_code = 0;
    goto cleanup;

runtime_error:
    fprintf(stderr, "Runtime Error: %s\n", eira_get_error(runtime));

cleanup:
    eira_free(runtime);
    return exit_code;
}

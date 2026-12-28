// Internal header shared by platform_shim.c and platform_ipc_fs.c.
// Not part of the Blood FFI surface: every symbol declared here is hidden.
#ifndef SHIV_PLATFORM_SHIM_H
#define SHIV_PLATFORM_SHIM_H

#if defined(__linux__)
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#endif

#include <errno.h>
#include <limits.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

#if defined(__unix__) || defined(__APPLE__)
#include <dirent.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>
extern char **environ;
#endif

// Return codes shared with blood/shiv_platform/error.blood.
#define SHIV_OK                  0
#define SHIV_CANCELLED           1
#define SHIV_TIMEOUT             1
#define SHIV_ERR_INVALID_ARG    (-1)
#define SHIV_ERR_IO             (-2)
#define SHIV_ERR_ARCHIVE        (-3)
#define SHIV_ERR_PATH_TRAVERSAL (-4)
#define SHIV_ERR_FORBIDDEN_TYPE (-5)
#define SHIV_ERR_TOO_MANY       (-6)
#define SHIV_ERR_TOO_LARGE      (-7)
#define SHIV_ERR_NOT_FOUND      (-8)
#define SHIV_ERR_UNSUPPORTED    (-9)
#define SHIV_ERR_INVALID_URL    (-10)
#define SHIV_ERR_FAILED         (-11)

#define SHIV_MAX_PATH_BYTES     4096u
#define SHIV_MAX_URL_BYTES      4096u
#define SHIV_MAX_PICKER_BYTES   (1024u * 1024u)
#define SHIV_MAX_CLIP_BYTES     (4u * 1024u * 1024u)
#define SHIV_MAX_DROP_BYTES     (128u * 1024u)
#define SHIV_MAX_MEM_ARCHIVE    (512u * 1024u * 1024u)
#define SHIV_COPY_BUF_BYTES     (64u * 1024u)

#if (defined(__GNUC__) || defined(__clang__)) && !defined(_WIN32)
#define SHIV_HIDDEN __attribute__((visibility("hidden")))
#else
#define SHIV_HIDDEN
#endif

typedef struct {
    uint8_t *data;
    size_t   len;
    size_t   cap;
} ByteBuf;

/// Moves `ptr` (malloc-owned, `len` bytes) into the token table; frees `ptr` on every error path.
SHIV_HIDDEN int32_t shiv_plat_i_buf_store(uint8_t *ptr, uint64_t len, uint64_t *out_tok, uint64_t *out_len);
SHIV_HIDDEN bool shiv_plat_i_bb_reserve(ByteBuf *b, size_t extra);
SHIV_HIDDEN bool shiv_plat_i_bb_append(ByteBuf *b, const void *src, size_t n);
SHIV_HIDDEN void shiv_plat_i_bb_free(ByteBuf *b);
/// Copies a Blood slice into a fresh NUL-terminated heap string; NULL on embedded NUL or oversize.
SHIV_HIDDEN char *shiv_plat_i_cstr(const uint8_t *s, uint64_t len, uint64_t max_len);
/// Writes all `n` bytes, retrying EINTR. Callers writing to pipes must mask SIGPIPE themselves.
SHIV_HIDDEN bool shiv_plat_i_write_all(int fd, const uint8_t *buf, size_t n);
/// Pure scheme validator implemented in platform_shim.c.
int32_t shiv_plat_validate_url(const uint8_t *url, uint64_t len);

#endif // SHIV_PLATFORM_SHIM_H

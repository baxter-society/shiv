// Disk cache for linked GLES 3.0 program binaries (SGPC v2), keyed by driver string + shader sources.
// Eliminates NVIDIA's ~54 MB unfreeable GLSL compiler heap on warm starts.
#pragma once
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define SGPC_MAGIC      0x43504753u // "SGPC" LE
#define SGPC_VERSION    2u
#define SGPC_MAX_PROGS  8u
#define SGPC_MAX_FILE   (4u * 1024u * 1024u)
#ifndef GL_NUM_PROGRAM_BINARY_FORMATS
#define GL_NUM_PROGRAM_BINARY_FORMATS 0x87FE
#endif

typedef struct {
    uint64_t src_hash;
    uint32_t fmt;
    uint32_t len;
    uint8_t *data;
} GlesProgEntry;

typedef struct {
    char           path[4096];
    char           dir[4096];
    uint64_t       driver_hash;
    uint32_t       count;
    bool           dirty;
    bool           supported;
    GlesProgEntry  entries[SGPC_MAX_PROGS];
} GlesProgCache;

static uint64_t sgpc_fnv1a_bytes(uint64_t h, const void *data, size_t n) {
    const uint8_t *p = (const uint8_t *)data;
    for (size_t i = 0u; i < n; i++) {
        h ^= (uint64_t)p[i];
        h *= 1099511628211uLL;
    }
    return h;
}

static uint64_t sgpc_fnv1a_str(uint64_t h, const char *s) {
    if (!s) return sgpc_fnv1a_bytes(h, "", 1u);
    return sgpc_fnv1a_bytes(h, s, strlen(s) + 1u);
}

static uint64_t sgpc_src_hash(const char *vs, const char *fs_pre, const char *fs_body) {
    uint64_t h = 14695981039346656037uLL;
    h = sgpc_fnv1a_str(h, vs);
    h = sgpc_fnv1a_str(h, fs_pre);
    h = sgpc_fnv1a_str(h, fs_body);
    return h;
}

static uint64_t sgpc_driver_hash(const char *vendor, const char *renderer, const char *version) {
    uint64_t h = 14695981039346656037uLL;
    h = sgpc_fnv1a_str(h, vendor);
    h = sgpc_fnv1a_str(h, renderer);
    h = sgpc_fnv1a_str(h, version);
    return h;
}

static void sgpc_init_paths(GlesProgCache *c) {
    c->path[0] = '\0';
    c->dir[0] = '\0';
    const char *xdg = getenv("XDG_CACHE_HOME");
    if (xdg && xdg[0] == '/') {
        int nd = snprintf(c->dir, sizeof(c->dir), "%s/shiv", xdg);
        int np = snprintf(c->path, sizeof(c->path), "%s/shiv/gles-progs-v2.bin", xdg);
        if (nd > 0 && (size_t)nd < sizeof(c->dir) && np > 0 && (size_t)np < sizeof(c->path)) return;
    } else {
        const char *home = getenv("HOME");
        if (home && home[0] == '/') {
            int nd = snprintf(c->dir, sizeof(c->dir), "%s/.cache/shiv", home);
            int np = snprintf(c->path, sizeof(c->path), "%s/.cache/shiv/gles-progs-v2.bin", home);
            if (nd > 0 && (size_t)nd < sizeof(c->dir) && np > 0 && (size_t)np < sizeof(c->path)) return;
        }
    }
    c->dir[0] = '\0';
    c->path[0] = '\0';
}

static bool sgpc_read_all(int fd, uint8_t *dst, size_t n) {
    size_t off = 0u;
    while (off < n) {
        ssize_t r = read(fd, dst + off, n - off);
        if (r < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        if (r == 0) return false;
        off += (size_t)r;
    }
    return true;
}

static bool sgpc_write_all(int fd, const void *src, size_t n) {
    const uint8_t *p = (const uint8_t *)src;
    size_t off = 0u;
    while (off < n) {
        ssize_t w = write(fd, p + off, n - off);
        if (w < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        if (w == 0) return false;
        off += (size_t)w;
    }
    return true;
}

static void sgpc_fsync_dir(const char *dir_path) {
    int dfd = open(dir_path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (dfd >= 0) {
        (void)fsync(dfd);
        (void)close(dfd);
    }
}

static void sgpc_free(GlesProgCache *c) {
    for (uint32_t i = 0u; i < SGPC_MAX_PROGS; i++) {
        free(c->entries[i].data);
        c->entries[i].data = NULL;
        c->entries[i].len = 0u;
    }
    c->count = 0u;
    c->dirty = false;
    c->supported = false;
}

static void sgpc_load(GlesProgCache *c, uint64_t driver_hash) {
    memset(c, 0, sizeof(*c));
    c->driver_hash = driver_hash;
    GLint nfmt = 0;
    if (g_api.glGetIntegerv) {
        g_api.glGetIntegerv(GL_NUM_PROGRAM_BINARY_FORMATS, &nfmt);
    }
    if (nfmt <= 0 || !g_api.glProgramBinary || !g_api.glGetProgramBinary) {
        c->supported = false;
        return;
    }
    c->supported = true;
    sgpc_init_paths(c);
    if (!c->path[0]) return;
    int fd = open(c->path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return;
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) || st.st_size < 20 || (uint64_t)st.st_size > SGPC_MAX_FILE) {
        (void)close(fd);
        return;
    }
    size_t sz = (size_t)st.st_size;
    uint8_t *buf = malloc(sz);
    if (!buf || !sgpc_read_all(fd, buf, sz)) { free(buf); (void)close(fd); return; }
    (void)close(fd);

    uint32_t magic = 0u, ver = 0u, count = 0u;
    uint64_t dhash = 0uLL;
    memcpy(&magic, buf + 0, 4);
    memcpy(&ver, buf + 4, 4);
    memcpy(&dhash, buf + 8, 8);
    memcpy(&count, buf + 16, 4);
    if (magic != SGPC_MAGIC || ver != SGPC_VERSION || dhash != driver_hash || count > SGPC_MAX_PROGS) {
        free(buf);
        return;
    }
    size_t off = 20u;
    for (uint32_t i = 0u; i < count; i++) {
        if (off + 16u > sz) { sgpc_free(c); free(buf); return; }
        uint64_t sh = 0uLL; uint32_t fmt = 0u, len = 0u;
        memcpy(&sh, buf + off, 8);
        memcpy(&fmt, buf + off + 8, 4);
        memcpy(&len, buf + off + 12, 4);
        off += 16u;
        if (len == 0u || len > SGPC_MAX_FILE || off + len > sz) { sgpc_free(c); free(buf); return; }
        uint8_t *copy = malloc(len);
        if (!copy) { sgpc_free(c); free(buf); return; }
        memcpy(copy, buf + off, len);
        off += len;
        c->entries[c->count].src_hash = sh;
        c->entries[c->count].fmt = fmt;
        c->entries[c->count].len = len;
        c->entries[c->count].data = copy;
        c->count++;
    }
    free(buf);
}

static GLuint sgpc_try_load_prog(const GlesProgCache *c, uint64_t src_hash) {
    if (!c || !c->supported || !g_api.glProgramBinary) return 0u;
    for (uint32_t i = 0u; i < c->count; i++) {
        if (c->entries[i].src_hash != src_hash || !c->entries[i].data || c->entries[i].len == 0u) continue;
        GLuint p = g_api.glCreateProgram();
        if (!p) return 0u;
        g_api.glProgramBinary(p, (GLenum)c->entries[i].fmt, c->entries[i].data, (GLsizei)c->entries[i].len);
        GLint ok = 0;
        g_api.glGetProgramiv(p, GL_LINK_STATUS, &ok);
        if (ok) return p;
        g_api.glDeleteProgram(p);
    }
    return 0u;
}

static void sgpc_put(GlesProgCache *c, uint64_t src_hash, GLuint prog) {
    if (!c || !c->supported || !g_api.glGetProgramBinary || !prog) return;
    GLint blen = 0;
    g_api.glGetProgramiv(prog, GL_PROGRAM_BINARY_LENGTH, &blen);
    if (blen <= 0 || (uint32_t)blen > SGPC_MAX_FILE / 2u) return;
    uint8_t *buf = malloc((size_t)blen);
    if (!buf) return;
    GLsizei got = 0; GLenum fmt = 0u;
    g_api.glGetProgramBinary(prog, blen, &got, &fmt, buf);
    if (got <= 0) { free(buf); return; }
    uint32_t idx = c->count;
    for (uint32_t i = 0u; i < c->count; i++) {
        if (c->entries[i].src_hash == src_hash) { idx = i; break; }
    }
    if (idx >= SGPC_MAX_PROGS) { free(buf); return; }
    free(c->entries[idx].data);
    c->entries[idx].src_hash = src_hash;
    c->entries[idx].fmt = (uint32_t)fmt;
    c->entries[idx].len = (uint32_t)got;
    c->entries[idx].data = buf;
    if (idx == c->count) c->count++;
    c->dirty = true;
}

static void sgpc_save(GlesProgCache *c) {
    if (!c || !c->supported || !c->dirty || !c->path[0] || !c->dir[0] || c->count == 0u) return;
    (void)mkdir(c->dir, 0700);
    struct stat dst;
    if (lstat(c->dir, &dst) != 0 || !S_ISDIR(dst.st_mode)) return;
    char tmp[4200];
    int tn = snprintf(tmp, sizeof(tmp), "%s/.gles-progs-%ld.tmp", c->dir, (long)getpid());
    if (tn <= 0 || (size_t)tn >= sizeof(tmp)) return;
    (void)unlink(tmp);
    int fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd < 0) return;
    uint32_t magic = SGPC_MAGIC, ver = SGPC_VERSION, count = c->count;
    bool ok = sgpc_write_all(fd, &magic, 4) &&
              sgpc_write_all(fd, &ver, 4) &&
              sgpc_write_all(fd, &c->driver_hash, 8) &&
              sgpc_write_all(fd, &count, 4);
    for (uint32_t i = 0u; ok && i < c->count; i++) {
        ok = sgpc_write_all(fd, &c->entries[i].src_hash, 8) &&
             sgpc_write_all(fd, &c->entries[i].fmt, 4) &&
             sgpc_write_all(fd, &c->entries[i].len, 4) &&
             sgpc_write_all(fd, c->entries[i].data, c->entries[i].len);
    }
    if (ok && fsync(fd) != 0) ok = false;
    if (close(fd) != 0) ok = false;
    if (!ok || rename(tmp, c->path) != 0) {
        (void)unlink(tmp);
        return;
    }
    sgpc_fsync_dir(c->dir);
    c->dirty = false;
}

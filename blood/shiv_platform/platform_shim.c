// Cross-platform OS/FFI shim for shiv_platform (Linux primary; clean macOS/Windows stubs).
// Split with platform_ipc_fs.c so both files stay <= 1,100 lines.
// Compiled with -std=c11 -Wall -Wextra -Werror.

#include "platform_shim.h"

#if defined(__linux__)
#include <dlfcn.h>
#include <zlib.h>

// Lazy-loaded libarchive ABI constants and minimal opaque forward declarations
// so libarchive.so.13 and its 7 transitive libs stay out of DT_NEEDED at startup.
struct archive;
struct archive_entry;

#define SHIV_ARCHIVE_EOF    1
#define SHIV_ARCHIVE_OK     0
#define SHIV_ARCHIVE_WARN  (-20)
#define SHIV_AE_IFREG      ((mode_t)0100000)
#define SHIV_AE_IFDIR      ((mode_t)0040000)

typedef struct {
    void *handle;
    bool  loaded;
    struct archive *(*read_new)(void);
    int (*read_support_format_zip)(struct archive *);
    int (*read_support_format_7zip)(struct archive *);
    int (*read_support_format_rar)(struct archive *);
    int (*read_support_format_rar5)(struct archive *);
    int (*read_support_format_tar)(struct archive *);
    int (*read_support_filter_gzip)(struct archive *);
    int (*read_support_filter_bzip2)(struct archive *);
    int (*read_support_filter_xz)(struct archive *);
    int (*read_support_filter_zstd)(struct archive *);
    int (*read_support_filter_none)(struct archive *);
    int (*read_next_header)(struct archive *, struct archive_entry **);
    int (*read_data_skip)(struct archive *);
    ssize_t (*read_data)(struct archive *, void *, size_t);
    int (*read_open_fd)(struct archive *, int, size_t);
    int (*read_open_memory)(struct archive *, const void *, size_t);
    int (*read_free)(struct archive *);
    const char *(*entry_hardlink)(struct archive_entry *);
    const char *(*entry_symlink)(struct archive_entry *);
    mode_t (*entry_filetype)(struct archive_entry *);
    const char *(*entry_pathname_utf8)(struct archive_entry *);
    const char *(*entry_pathname)(struct archive_entry *);
    int (*entry_size_is_set)(struct archive_entry *);
    int64_t (*entry_size)(struct archive_entry *);
} ShivLibArchive;

static pthread_once_t g_archive_once = PTHREAD_ONCE_INIT;
static ShivLibArchive g_la = { 0 };

static bool la_bind(void *h, void **slot, const char *name) {
    void *sym = dlsym(h, name);
    if (!sym) return false;
    *slot = sym;
    return true;
}

static void la_init_once(void) {
    void *h = dlopen("libarchive.so.13", RTLD_LAZY | RTLD_LOCAL);
    if (!h) h = dlopen("libarchive.so", RTLD_LAZY | RTLD_LOCAL);
    if (!h) return;
    bool ok = true;
    ok = ok && la_bind(h, (void **)&g_la.read_new, "archive_read_new");
    ok = ok && la_bind(h, (void **)&g_la.read_support_format_zip, "archive_read_support_format_zip");
    ok = ok && la_bind(h, (void **)&g_la.read_support_format_7zip, "archive_read_support_format_7zip");
    ok = ok && la_bind(h, (void **)&g_la.read_support_format_rar, "archive_read_support_format_rar");
    ok = ok && la_bind(h, (void **)&g_la.read_support_format_rar5, "archive_read_support_format_rar5");
    ok = ok && la_bind(h, (void **)&g_la.read_support_format_tar, "archive_read_support_format_tar");
    ok = ok && la_bind(h, (void **)&g_la.read_support_filter_gzip, "archive_read_support_filter_gzip");
    ok = ok && la_bind(h, (void **)&g_la.read_support_filter_bzip2, "archive_read_support_filter_bzip2");
    ok = ok && la_bind(h, (void **)&g_la.read_support_filter_xz, "archive_read_support_filter_xz");
    ok = ok && la_bind(h, (void **)&g_la.read_support_filter_zstd, "archive_read_support_filter_zstd");
    ok = ok && la_bind(h, (void **)&g_la.read_support_filter_none, "archive_read_support_filter_none");
    ok = ok && la_bind(h, (void **)&g_la.read_next_header, "archive_read_next_header");
    ok = ok && la_bind(h, (void **)&g_la.read_data_skip, "archive_read_data_skip");
    ok = ok && la_bind(h, (void **)&g_la.read_data, "archive_read_data");
    ok = ok && la_bind(h, (void **)&g_la.read_open_fd, "archive_read_open_fd");
    ok = ok && la_bind(h, (void **)&g_la.read_open_memory, "archive_read_open_memory");
    ok = ok && la_bind(h, (void **)&g_la.read_free, "archive_read_free");
    ok = ok && la_bind(h, (void **)&g_la.entry_hardlink, "archive_entry_hardlink");
    ok = ok && la_bind(h, (void **)&g_la.entry_symlink, "archive_entry_symlink");
    ok = ok && la_bind(h, (void **)&g_la.entry_filetype, "archive_entry_filetype");
    ok = ok && la_bind(h, (void **)&g_la.entry_pathname_utf8, "archive_entry_pathname_utf8");
    ok = ok && la_bind(h, (void **)&g_la.entry_pathname, "archive_entry_pathname");
    ok = ok && la_bind(h, (void **)&g_la.entry_size_is_set, "archive_entry_size_is_set");
    ok = ok && la_bind(h, (void **)&g_la.entry_size, "archive_entry_size");
    if (!ok) {
        (void)dlclose(h);
        memset(&g_la, 0, sizeof(g_la));
        return;
    }
    g_la.handle = h;
    g_la.loaded = true;
}

static const ShivLibArchive *la_get(void) {
    pthread_once(&g_archive_once, la_init_once);
    return g_la.loaded ? &g_la : NULL;
}
#endif

// ============================================================================
// Result buffer handle table (safe token-based C -> Blood byte transfer)
// ============================================================================

#define SHIV_BUF_SLOTS 256u

typedef struct {
    uint64_t gen;
    uint8_t *ptr;
    uint64_t len;
    bool     used;
} ShivBufSlot;

#if defined(__unix__) || defined(__APPLE__)
static pthread_mutex_t g_buf_mu = PTHREAD_MUTEX_INITIALIZER;
#elif defined(_WIN32)
static SRWLOCK g_buf_mu = SRWLOCK_INIT;
#endif
static ShivBufSlot g_buf_slots[SHIV_BUF_SLOTS];
static uint64_t    g_buf_gen = 1u;

static inline void buf_lock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_lock(&g_buf_mu);
#elif defined(_WIN32)
    AcquireSRWLockExclusive(&g_buf_mu);
#endif
}

static inline void buf_unlock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_unlock(&g_buf_mu);
#elif defined(_WIN32)
    ReleaseSRWLockExclusive(&g_buf_mu);
#endif
}

SHIV_HIDDEN int32_t shiv_plat_i_buf_store(uint8_t *ptr, uint64_t len, uint64_t *out_tok, uint64_t *out_len) {
    if (!out_tok || !out_len) {
        free(ptr);
        return SHIV_ERR_INVALID_ARG;
    }
    *out_tok = 0u;
    *out_len = 0u;
    if (len == 0u) {
        free(ptr);
        return SHIV_OK;
    }
    if (!ptr) return SHIV_ERR_IO;

    buf_lock();
    uint32_t idx = SHIV_BUF_SLOTS;
    for (uint32_t i = 0u; i < SHIV_BUF_SLOTS; i++) {
        if (!g_buf_slots[i].used) { idx = i; break; }
    }
    if (idx == SHIV_BUF_SLOTS) {
        buf_unlock();
        free(ptr);
        return SHIV_ERR_TOO_MANY;
    }
    uint64_t gen = g_buf_gen++;
    if (gen == 0u) gen = g_buf_gen++;
    g_buf_slots[idx].gen = gen;
    g_buf_slots[idx].ptr = ptr;
    g_buf_slots[idx].len = len;
    g_buf_slots[idx].used = true;
    uint64_t tok = (gen << 16) | (uint64_t)(idx + 1u);
    buf_unlock();

    *out_tok = tok;
    *out_len = len;
    return SHIV_OK;
}

uint64_t shiv_plat_buf_copy(uint64_t token, uint8_t *out, uint64_t cap) {
    if (token == 0u || !out || cap == 0u) return 0u;
    uint64_t slot_1 = token & 0xFFFFu;
    uint64_t gen = token >> 16;
    if (slot_1 == 0u || slot_1 > SHIV_BUF_SLOTS || gen == 0u) return 0u;
    uint32_t idx = (uint32_t)(slot_1 - 1u);

    buf_lock();
    if (!g_buf_slots[idx].used || g_buf_slots[idx].gen != gen) {
        buf_unlock();
        return 0u;
    }
    uint64_t n = g_buf_slots[idx].len;
    if (n > cap) {
        buf_unlock();
        return 0u;
    }
    memcpy(out, g_buf_slots[idx].ptr, (size_t)n);
    buf_unlock();
    return n;
}

void shiv_plat_buf_free(uint64_t token) {
    if (token == 0u) return;
    uint64_t slot_1 = token & 0xFFFFu;
    uint64_t gen = token >> 16;
    if (slot_1 == 0u || slot_1 > SHIV_BUF_SLOTS || gen == 0u) return;
    uint32_t idx = (uint32_t)(slot_1 - 1u);

    uint8_t *ptr = NULL;
    buf_lock();
    if (g_buf_slots[idx].used && g_buf_slots[idx].gen == gen) {
        ptr = g_buf_slots[idx].ptr;
        g_buf_slots[idx].ptr = NULL;
        g_buf_slots[idx].len = 0u;
        g_buf_slots[idx].gen = 0u;
        g_buf_slots[idx].used = false;
    }
    buf_unlock();
    free(ptr);
}

// ============================================================================
// Growable byte buffer & string helpers
// ============================================================================

SHIV_HIDDEN bool shiv_plat_i_bb_reserve(ByteBuf *b, size_t extra) {
    if (extra > SIZE_MAX - b->len) return false;
    size_t need = b->len + extra;
    if (need <= b->cap) return true;
    size_t ncap = b->cap > 0u ? b->cap : 256u;
    while (ncap < need) {
        if (ncap > SIZE_MAX / 2u) { ncap = need; break; }
        ncap *= 2u;
    }
    uint8_t *p = (uint8_t *)realloc(b->data, ncap);
    if (!p) return false;
    b->data = p;
    b->cap = ncap;
    return true;
}

SHIV_HIDDEN bool shiv_plat_i_bb_append(ByteBuf *b, const void *src, size_t n) {
    if (n == 0u) return true;
    if (!shiv_plat_i_bb_reserve(b, n)) return false;
    memcpy(b->data + b->len, src, n);
    b->len += n;
    return true;
}

SHIV_HIDDEN void shiv_plat_i_bb_free(ByteBuf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0u;
    b->cap = 0u;
}

SHIV_HIDDEN char *shiv_plat_i_cstr(const uint8_t *s, uint64_t len, uint64_t max_len) {
    if (len > max_len) return NULL;
    if (len > 0u && !s) return NULL;
    for (uint64_t i = 0u; i < len; i++) {
        if (s[i] == 0u) return NULL;
    }
    char *out = (char *)malloc((size_t)len + 1u);
    if (!out) return NULL;
    if (len > 0u) memcpy(out, s, (size_t)len);
    out[len] = '\0';
    return out;
}

SHIV_HIDDEN bool shiv_plat_i_write_all(int fd, const uint8_t *buf, size_t n) {
#if defined(__unix__) || defined(__APPLE__)
    size_t off = 0u;
    while (off < n) {
        ssize_t wr = write(fd, buf + off, n - off);
        if (wr > 0) { off += (size_t)wr; continue; }
        if (wr < 0 && errno == EINTR) continue;
        return false;
    }
    return true;
#else
    (void)fd; (void)buf; (void)n;
    return false;
#endif
}

// ============================================================================
// URL scheme validator (pure, cross-platform)
// ============================================================================

static char ascii_lower(unsigned char c) {
    return (c >= 'A' && c <= 'Z') ? (char)(c + ('a' - 'A')) : (char)c;
}

static bool has_prefix_ci(const uint8_t *s, uint64_t len, const char *prefix) {
    size_t plen = strlen(prefix);
    if (len < (uint64_t)plen) return false;
    for (size_t i = 0u; i < plen; i++) {
        if (ascii_lower(s[i]) != ascii_lower((unsigned char)prefix[i])) return false;
    }
    return true;
}

int32_t shiv_plat_validate_url(const uint8_t *url, uint64_t len) {
    if (!url || len == 0u || len > SHIV_MAX_URL_BYTES) return SHIV_ERR_INVALID_URL;
    if (url[0] == '-') return SHIV_ERR_INVALID_URL;
    for (uint64_t i = 0u; i < len; i++) {
        uint8_t c = url[i];
        if (c <= 0x20u || c == 0x7Fu) return SHIV_ERR_INVALID_URL;
    }
    size_t scheme_len = 0u;
    if (has_prefix_ci(url, len, "https://")) scheme_len = 8u;
    else if (has_prefix_ci(url, len, "http://")) scheme_len = 7u;
    else if (has_prefix_ci(url, len, "steam://")) scheme_len = 8u;
    else return SHIV_ERR_INVALID_URL;
    if (len <= (uint64_t)scheme_len) return SHIV_ERR_INVALID_URL;
    return SHIV_OK;
}

// ============================================================================
// Archive path sanitization & trust-boundary helpers
// ============================================================================

#if defined(__linux__)

static int32_t sanitize_archive_path(const char *raw, char *clean, size_t clean_cap) {
    if (!raw || raw[0] == '\0' || clean_cap < 2u) return SHIV_ERR_PATH_TRAVERSAL;

    size_t rlen = strlen(raw);
    if (rlen >= clean_cap) return SHIV_ERR_PATH_TRAVERSAL;

    if (raw[0] == '/' || raw[0] == '\\') return SHIV_ERR_PATH_TRAVERSAL;
    if (rlen >= 2u && ((raw[0] >= 'A' && raw[0] <= 'Z') || (raw[0] >= 'a' && raw[0] <= 'z')) && raw[1] == ':') {
        return SHIV_ERR_PATH_TRAVERSAL;
    }
    for (size_t i = 0u; i < rlen; i++) {
        unsigned char c = (unsigned char)raw[i];
        if (c < 0x20u || c == 0x7Fu) return SHIV_ERR_PATH_TRAVERSAL;
    }

    size_t out_len = 0u;
    size_t i = 0u;
    while (i < rlen) {
        while (i < rlen && (raw[i] == '/' || raw[i] == '\\')) i++;
        if (i >= rlen) break;
        size_t start = i;
        while (i < rlen && raw[i] != '/' && raw[i] != '\\') i++;
        size_t seg_len = i - start;
        if (seg_len == 1u && raw[start] == '.') continue;
        if (seg_len == 2u && raw[start] == '.' && raw[start + 1u] == '.') {
            return SHIV_ERR_PATH_TRAVERSAL;
        }
        if (out_len > 0u) {
            if (out_len + 1u >= clean_cap) return SHIV_ERR_PATH_TRAVERSAL;
            clean[out_len++] = '/';
        }
        if (out_len + seg_len >= clean_cap) return SHIV_ERR_PATH_TRAVERSAL;
        memcpy(clean + out_len, raw + start, seg_len);
        out_len += seg_len;
    }
    clean[out_len] = '\0';
    return out_len == 0u ? SHIV_ERR_PATH_TRAVERSAL : SHIV_OK;
}

static struct archive *open_archive_common(const ShivLibArchive *la) {
    struct archive *a = la->read_new();
    if (!a) return NULL;
    la->read_support_format_zip(a);
    la->read_support_format_7zip(a);
    la->read_support_format_rar(a);
    la->read_support_format_rar5(a);
    la->read_support_format_tar(a);
    la->read_support_filter_gzip(a);
    la->read_support_filter_bzip2(a);
    la->read_support_filter_xz(a);
    la->read_support_filter_zstd(a);
    la->read_support_filter_none(a);
    return a;
}

// Opens an archive input strictly as a regular non-symlink file before passing fd to libarchive.
static int open_archive_regular_fd(const char *cpath, int32_t *err_out) {
    int fd = open(cpath, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        if (err_out) *err_out = (errno == ELOOP) ? SHIV_ERR_FORBIDDEN_TYPE : (errno == ENOENT ? SHIV_ERR_NOT_FOUND : SHIV_ERR_ARCHIVE);
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode)) {
        close(fd);
        if (err_out) *err_out = SHIV_ERR_FORBIDDEN_TYPE;
        return -1;
    }
    int fl = fcntl(fd, F_GETFL, 0);
    if (fl >= 0 && (fl & O_NONBLOCK)) (void)fcntl(fd, F_SETFL, fl & ~O_NONBLOCK);
    return fd;
}

static int32_t check_entry_safe(const ShivLibArchive *la, struct archive_entry *entry, char *clean, size_t clean_cap, bool *is_dir_out) {
    if (la->entry_hardlink(entry) != NULL || la->entry_symlink(entry) != NULL) {
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    mode_t ftype = la->entry_filetype(entry);
    if (ftype == SHIV_AE_IFDIR) {
        if (is_dir_out) *is_dir_out = true;
    } else if (ftype == SHIV_AE_IFREG) {
        if (is_dir_out) *is_dir_out = false;
    } else {
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    const char *raw_path = la->entry_pathname_utf8(entry);
    if (!raw_path) raw_path = la->entry_pathname(entry);
    if (!raw_path) return SHIV_ERR_PATH_TRAVERSAL;
    if (ftype == SHIV_AE_IFDIR && (strcmp(raw_path, ".") == 0 || strcmp(raw_path, "./") == 0)) {
        clean[0] = '.';
        clean[1] = '\0';
        return SHIV_OK;
    }
    return sanitize_archive_path(raw_path, clean, clean_cap);
}

static int32_t ensure_dir_basic(const char *dir) {
    if (!dir || dir[0] == '\0') return SHIV_ERR_INVALID_ARG;
    size_t len = strlen(dir);
    if (len >= SHIV_MAX_PATH_BYTES) return SHIV_ERR_INVALID_ARG;
    char buf[SHIV_MAX_PATH_BYTES];
    memcpy(buf, dir, len + 1u);

    size_t i = (buf[0] == '/') ? 1u : 0u;
    for (; i <= len; i++) {
        if (buf[i] == '/' || buf[i] == '\0') {
            char saved = buf[i];
            buf[i] = '\0';
            if (buf[0] != '\0') {
                struct stat st;
                if (stat(buf, &st) == 0) {
                    if (!S_ISDIR(st.st_mode)) return SHIV_ERR_IO;
                } else if (mkdir(buf, 0755) != 0 && errno != EEXIST) {
                    return SHIV_ERR_IO;
                }
            }
            buf[i] = saved;
            while (buf[i] == '/' && buf[i + 1u] == '/') i++;
        }
    }
    return SHIV_OK;
}

// Walks relative path segments under a pinned directory fd using openat/mkdirat + O_NOFOLLOW,
// eliminating parent-directory symlink swap TOCTOU. Returns a new fd (caller closes) in *out_fd.
static int32_t open_subdir_at_nofollow(int root_fd, const char *rel, bool create, int *out_fd) {
    int cur = dup(root_fd);
    if (cur < 0) return SHIV_ERR_IO;
    if (!rel || rel[0] == '\0' || strcmp(rel, ".") == 0) {
        *out_fd = cur;
        return SHIV_OK;
    }

    const char *p = rel;
    while (*p) {
        while (*p == '/') p++;
        if (!*p) break;
        const char *slash = strchr(p, '/');
        size_t slen = slash ? (size_t)(slash - p) : strlen(p);
        if (slen == 0u || slen >= NAME_MAX + 1u) {
            close(cur);
            return SHIV_ERR_PATH_TRAVERSAL;
        }
        char seg[NAME_MAX + 1u];
        memcpy(seg, p, slen);
        seg[slen] = '\0';
        if (strcmp(seg, ".") == 0 || strcmp(seg, "..") == 0) {
            close(cur);
            return SHIV_ERR_PATH_TRAVERSAL;
        }

        if (create && mkdirat(cur, seg, 0755) != 0 && errno != EEXIST) {
            close(cur);
            return SHIV_ERR_IO;
        }
        int next = openat(cur, seg, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        if (next < 0) {
            int err = errno;
            if (err == ELOOP) {
                close(cur);
                return SHIV_ERR_FORBIDDEN_TYPE;
            }
            struct stat lst;
            bool is_link = (err == ENOTDIR && fstatat(cur, seg, &lst, AT_SYMLINK_NOFOLLOW) == 0 && S_ISLNK(lst.st_mode));
            close(cur);
            return is_link ? SHIV_ERR_FORBIDDEN_TYPE : SHIV_ERR_IO;
        }
        close(cur);
        cur = next;
        p = slash ? slash + 1u : p + slen;
    }
    *out_fd = cur;
    return SHIV_OK;
}

static int32_t archive_list_impl(
    const ShivLibArchive *la,
    struct archive *a,
    uint64_t max_entries,
    uint64_t max_total_bytes,
    uint64_t *out_tok,
    uint64_t *out_len
) {
    if (!out_tok || !out_len || max_entries == 0u || max_total_bytes == 0u) {
        return SHIV_ERR_INVALID_ARG;
    }
    *out_tok = 0u;
    *out_len = 0u;

    ByteBuf out = { 0 };
    uint64_t entries = 0u;
    uint64_t total_declared = 0u;
    int32_t rc = SHIV_OK;
    struct archive_entry *entry = NULL;

    for (;;) {
        int r = la->read_next_header(a, &entry);
        if (r == SHIV_ARCHIVE_EOF) break;
        if (r != SHIV_ARCHIVE_OK && r != SHIV_ARCHIVE_WARN) { rc = SHIV_ERR_ARCHIVE; break; }
        entries++;
        if (entries > max_entries) { rc = SHIV_ERR_TOO_MANY; break; }

        char clean[SHIV_MAX_PATH_BYTES];
        bool is_dir = false;
        rc = check_entry_safe(la, entry, clean, sizeof(clean), &is_dir);
        if (rc != SHIV_OK) break;
        if (is_dir && strcmp(clean, ".") == 0) {
            la->read_data_skip(a);
            continue;
        }

        uint64_t sz = 0u;
        if (!is_dir && la->entry_size_is_set(entry)) {
            int64_t esz = la->entry_size(entry);
            if (esz < 0) { rc = SHIV_ERR_ARCHIVE; break; }
            sz = (uint64_t)esz;
            if (sz > max_total_bytes || total_declared > max_total_bytes - sz) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
            total_declared += sz;
        }

        char line_hdr[64];
        int hlen = snprintf(line_hdr, sizeof(line_hdr), "%c\t%llu\t", is_dir ? 'D' : 'F', (unsigned long long)sz);
        if (hlen <= 0 || !shiv_plat_i_bb_append(&out, line_hdr, (size_t)hlen) ||
            !shiv_plat_i_bb_append(&out, clean, strlen(clean)) ||
            !shiv_plat_i_bb_append(&out, "\n", 1u)) {
            rc = SHIV_ERR_IO;
            break;
        }
        la->read_data_skip(a);
    }

    if (rc != SHIV_OK) {
        shiv_plat_i_bb_free(&out);
        return rc;
    }
    return shiv_plat_i_buf_store(out.data, (uint64_t)out.len, out_tok, out_len);
}

static int32_t archive_extract_entry_impl(
    const ShivLibArchive *la,
    struct archive *a,
    const char *target_clean,
    uint64_t max_entries,
    uint64_t max_total_bytes,
    uint64_t *out_tok,
    uint64_t *out_len
) {
    if (!out_tok || !out_len || !target_clean || max_entries == 0u || max_total_bytes == 0u) {
        return SHIV_ERR_INVALID_ARG;
    }
    *out_tok = 0u;
    *out_len = 0u;

    uint64_t entries = 0u;
    struct archive_entry *entry = NULL;
    for (;;) {
        int r = la->read_next_header(a, &entry);
        if (r == SHIV_ARCHIVE_EOF) return SHIV_ERR_NOT_FOUND;
        if (r != SHIV_ARCHIVE_OK && r != SHIV_ARCHIVE_WARN) return SHIV_ERR_ARCHIVE;
        entries++;
        if (entries > max_entries) return SHIV_ERR_TOO_MANY;

        char clean[SHIV_MAX_PATH_BYTES];
        bool is_dir = false;
        int32_t rc = check_entry_safe(la, entry, clean, sizeof(clean), &is_dir);
        if (rc != SHIV_OK) return rc;

        if (is_dir || strcmp(clean, target_clean) != 0) {
            la->read_data_skip(a);
            continue;
        }

        if (la->entry_size_is_set(entry)) {
            int64_t esz = la->entry_size(entry);
            if (esz < 0) return SHIV_ERR_ARCHIVE;
            if ((uint64_t)esz > max_total_bytes) return SHIV_ERR_TOO_LARGE;
        }

        ByteBuf out = { 0 };
        uint8_t chunk[SHIV_COPY_BUF_BYTES];
        uint64_t read_total = 0u;
        for (;;) {
            ssize_t n = la->read_data(a, chunk, sizeof(chunk));
            if (n == 0) break;
            if (n < 0) { shiv_plat_i_bb_free(&out); return SHIV_ERR_ARCHIVE; }
            uint64_t un = (uint64_t)n;
            if (un > max_total_bytes || read_total > max_total_bytes - un) {
                shiv_plat_i_bb_free(&out);
                return SHIV_ERR_TOO_LARGE;
            }
            if (!shiv_plat_i_bb_append(&out, chunk, (size_t)n)) {
                shiv_plat_i_bb_free(&out);
                return SHIV_ERR_IO;
            }
            read_total += un;
        }
        return shiv_plat_i_buf_store(out.data, (uint64_t)out.len, out_tok, out_len);
    }
}

int32_t shiv_plat_archive_list_file(
    const uint8_t *path, uint64_t path_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (max_entries == 0u || max_total_bytes == 0u) return SHIV_ERR_INVALID_ARG;
    const ShivLibArchive *la = la_get();
    if (!la) return SHIV_ERR_UNSUPPORTED;
    char *cpath = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cpath) return SHIV_ERR_INVALID_ARG;
    int32_t rc = SHIV_OK;
    int afd = open_archive_regular_fd(cpath, &rc);
    free(cpath);
    if (afd < 0) return rc;
    struct archive *a = open_archive_common(la);
    if (!a) { close(afd); return SHIV_ERR_IO; }
    if (la->read_open_fd(a, afd, SHIV_COPY_BUF_BYTES) != SHIV_ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_list_impl(la, a, max_entries, max_total_bytes, out_tok, out_len);
    }
    la->read_free(a);
    close(afd);
    return rc;
}

int32_t shiv_plat_archive_list_mem(
    const uint8_t *data, uint64_t data_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!data || data_len == 0u || data_len > SHIV_MAX_MEM_ARCHIVE ||
        max_entries == 0u || max_total_bytes == 0u) {
        return SHIV_ERR_INVALID_ARG;
    }
    const ShivLibArchive *la = la_get();
    if (!la) return SHIV_ERR_UNSUPPORTED;
    struct archive *a = open_archive_common(la);
    if (!a) return SHIV_ERR_IO;
    int32_t rc = SHIV_OK;
    if (la->read_open_memory(a, data, (size_t)data_len) != SHIV_ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_list_impl(la, a, max_entries, max_total_bytes, out_tok, out_len);
    }
    la->read_free(a);
    return rc;
}

int32_t shiv_plat_archive_extract_entry_file(
    const uint8_t *path, uint64_t path_len,
    const uint8_t *entry_path, uint64_t entry_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (max_entries == 0u || max_total_bytes == 0u) return SHIV_ERR_INVALID_ARG;
    const ShivLibArchive *la = la_get();
    if (!la) return SHIV_ERR_UNSUPPORTED;
    char *cpath = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    char *craw = shiv_plat_i_cstr(entry_path, entry_len, SHIV_MAX_PATH_BYTES);
    if (!cpath || !craw) { free(cpath); free(craw); return SHIV_ERR_INVALID_ARG; }
    char target_clean[SHIV_MAX_PATH_BYTES];
    int32_t rc = sanitize_archive_path(craw, target_clean, sizeof(target_clean));
    free(craw);
    if (rc != SHIV_OK) { free(cpath); return rc; }

    int afd = open_archive_regular_fd(cpath, &rc);
    free(cpath);
    if (afd < 0) return rc;

    struct archive *a = open_archive_common(la);
    if (!a) { close(afd); return SHIV_ERR_IO; }
    if (la->read_open_fd(a, afd, SHIV_COPY_BUF_BYTES) != SHIV_ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_extract_entry_impl(la, a, target_clean, max_entries, max_total_bytes, out_tok, out_len);
    }
    la->read_free(a);
    close(afd);
    return rc;
}

int32_t shiv_plat_archive_extract_entry_mem(
    const uint8_t *data, uint64_t data_len,
    const uint8_t *entry_path, uint64_t entry_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!data || data_len == 0u || data_len > SHIV_MAX_MEM_ARCHIVE ||
        max_entries == 0u || max_total_bytes == 0u) {
        return SHIV_ERR_INVALID_ARG;
    }
    const ShivLibArchive *la = la_get();
    if (!la) return SHIV_ERR_UNSUPPORTED;
    char *craw = shiv_plat_i_cstr(entry_path, entry_len, SHIV_MAX_PATH_BYTES);
    if (!craw) return SHIV_ERR_INVALID_ARG;
    char target_clean[SHIV_MAX_PATH_BYTES];
    int32_t rc = sanitize_archive_path(craw, target_clean, sizeof(target_clean));
    free(craw);
    if (rc != SHIV_OK) return rc;

    struct archive *a = open_archive_common(la);
    if (!a) return SHIV_ERR_IO;
    if (la->read_open_memory(a, data, (size_t)data_len) != SHIV_ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_extract_entry_impl(la, a, target_clean, max_entries, max_total_bytes, out_tok, out_len);
    }
    la->read_free(a);
    return rc;
}

int32_t shiv_plat_archive_extract_all_file(
    const uint8_t *path, uint64_t path_len,
    const uint8_t *dst_dir, uint64_t dst_len,
    uint64_t max_entries, uint64_t max_total_bytes
) {
    if (max_entries == 0u || max_total_bytes == 0u) return SHIV_ERR_INVALID_ARG;
    const ShivLibArchive *la = la_get();
    if (!la) return SHIV_ERR_UNSUPPORTED;
    char *cpath = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    char *cdst = shiv_plat_i_cstr(dst_dir, dst_len, SHIV_MAX_PATH_BYTES);
    if (!cpath || !cdst) { free(cpath); free(cdst); return SHIV_ERR_INVALID_ARG; }

    struct stat dst_st;
    if (lstat(cdst, &dst_st) == 0 && (S_ISLNK(dst_st.st_mode) || !S_ISDIR(dst_st.st_mode))) {
        free(cpath); free(cdst);
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    int32_t rc = ensure_dir_basic(cdst);
    if (rc != SHIV_OK) { free(cpath); free(cdst); return rc; }

    int root_fd = open(cdst, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    if (root_fd < 0) {
        int err = errno;
        struct stat lst;
        bool is_link = (err == ELOOP) || (err == ENOTDIR && lstat(cdst, &lst) == 0 && S_ISLNK(lst.st_mode));
        free(cdst);
        free(cpath);
        return is_link ? SHIV_ERR_FORBIDDEN_TYPE : SHIV_ERR_IO;
    }
    free(cdst);

    int afd = open_archive_regular_fd(cpath, &rc);
    free(cpath);
    if (afd < 0) { close(root_fd); return rc; }

    struct archive *a = open_archive_common(la);
    if (!a) { close(afd); close(root_fd); return SHIV_ERR_IO; }
    if (la->read_open_fd(a, afd, SHIV_COPY_BUF_BYTES) != SHIV_ARCHIVE_OK) {
        la->read_free(a);
        close(afd);
        close(root_fd);
        return SHIV_ERR_ARCHIVE;
    }

    uint64_t entries = 0u;
    uint64_t total_written = 0u;
    struct archive_entry *entry = NULL;
    uint8_t chunk[SHIV_COPY_BUF_BYTES];

    for (;;) {
        int r = la->read_next_header(a, &entry);
        if (r == SHIV_ARCHIVE_EOF) break;
        if (r != SHIV_ARCHIVE_OK && r != SHIV_ARCHIVE_WARN) { rc = SHIV_ERR_ARCHIVE; break; }
        entries++;
        if (entries > max_entries) { rc = SHIV_ERR_TOO_MANY; break; }

        char clean[SHIV_MAX_PATH_BYTES];
        bool is_dir = false;
        rc = check_entry_safe(la, entry, clean, sizeof(clean), &is_dir);
        if (rc != SHIV_OK) break;
        if (is_dir && strcmp(clean, ".") == 0) {
            la->read_data_skip(a);
            continue;
        }

        if (is_dir) {
            int dfd = -1;
            rc = open_subdir_at_nofollow(root_fd, clean, true, &dfd);
            if (rc != SHIV_OK) break;
            close(dfd);
            la->read_data_skip(a);
            continue;
        }

        if (la->entry_size_is_set(entry)) {
            int64_t esz = la->entry_size(entry);
            if (esz < 0) { rc = SHIV_ERR_ARCHIVE; break; }
            if ((uint64_t)esz > max_total_bytes || total_written > max_total_bytes - (uint64_t)esz) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
        }

        char *slash = strrchr(clean, '/');
        const char *fname = slash ? (slash + 1u) : clean;
        int pfd = -1;
        if (slash) {
            *slash = '\0';
            rc = open_subdir_at_nofollow(root_fd, clean, true, &pfd);
            *slash = '/';
        } else {
            pfd = dup(root_fd);
            rc = (pfd >= 0) ? SHIV_OK : SHIV_ERR_IO;
        }
        if (rc != SHIV_OK) break;

        int fd = openat(pfd, fname, O_WRONLY | O_CREAT | O_TRUNC | O_NOFOLLOW | O_CLOEXEC, 0644);
        if (fd < 0) {
            rc = (errno == ELOOP) ? SHIV_ERR_FORBIDDEN_TYPE : SHIV_ERR_IO;
            close(pfd);
            break;
        }

        for (;;) {
            ssize_t n = la->read_data(a, chunk, sizeof(chunk));
            if (n == 0) break;
            if (n < 0) { rc = SHIV_ERR_ARCHIVE; break; }
            uint64_t un = (uint64_t)n;
            if (un > max_total_bytes || total_written > max_total_bytes - un) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
            if (!shiv_plat_i_write_all(fd, chunk, (size_t)n)) { rc = SHIV_ERR_IO; break; }
            total_written += un;
        }
        close(fd);
        if (rc != SHIV_OK) {
            (void)unlinkat(pfd, fname, 0);
            close(pfd);
            break;
        }
        close(pfd);
    }

    la->read_free(a);
    close(afd);
    close(root_fd);
    return rc;
}

int32_t shiv_plat_zlib_inflate_raw(
    const uint8_t *src, uint64_t src_len,
    uint64_t max_out,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!out_tok || !out_len || max_out == 0u) return SHIV_ERR_INVALID_ARG;
    if (src_len > 0u && !src) return SHIV_ERR_INVALID_ARG;
    if (src_len > (uint64_t)UINT32_MAX) return SHIV_ERR_TOO_LARGE;

    z_stream strm;
    memset(&strm, 0, sizeof(strm));
    strm.next_in = (Bytef *)(uintptr_t)src;
    strm.avail_in = (uInt)src_len;
    if (inflateInit2(&strm, -MAX_WBITS) != Z_OK) return SHIV_ERR_ARCHIVE;

    ByteBuf out = { 0 };
    uint8_t chunk[SHIV_COPY_BUF_BYTES];
    int32_t rc = SHIV_OK;
    for (;;) {
        strm.next_out = chunk;
        strm.avail_out = (uInt)sizeof(chunk);
        int zr = inflate(&strm, Z_NO_FLUSH);
        size_t got = sizeof(chunk) - (size_t)strm.avail_out;
        if (got > 0u) {
            if ((uint64_t)got > max_out || (uint64_t)out.len > max_out - (uint64_t)got) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
            if (!shiv_plat_i_bb_append(&out, chunk, got)) { rc = SHIV_ERR_IO; break; }
        }
        if (zr == Z_STREAM_END) break;
        if (zr != Z_OK) { rc = SHIV_ERR_ARCHIVE; break; }
        if (got == 0u && strm.avail_in == 0u) { rc = SHIV_ERR_ARCHIVE; break; }
    }
    inflateEnd(&strm);
    if (rc != SHIV_OK) {
        shiv_plat_i_bb_free(&out);
        return rc;
    }
    return shiv_plat_i_buf_store(out.data, (uint64_t)out.len, out_tok, out_len);
}

#else // Non-Linux stubs for archive/zlib

int32_t shiv_plat_archive_list_file(const uint8_t *p, uint64_t pl, uint64_t me, uint64_t mb, uint64_t *ot, uint64_t *ol) {
    (void)p; (void)pl; (void)me; (void)mb; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_archive_list_mem(const uint8_t *d, uint64_t dl, uint64_t me, uint64_t mb, uint64_t *ot, uint64_t *ol) {
    (void)d; (void)dl; (void)me; (void)mb; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_archive_extract_entry_file(const uint8_t *p, uint64_t pl, const uint8_t *e, uint64_t el, uint64_t me, uint64_t mb, uint64_t *ot, uint64_t *ol) {
    (void)p; (void)pl; (void)e; (void)el; (void)me; (void)mb; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_archive_extract_entry_mem(const uint8_t *d, uint64_t dl, const uint8_t *e, uint64_t el, uint64_t me, uint64_t mb, uint64_t *ot, uint64_t *ol) {
    (void)d; (void)dl; (void)e; (void)el; (void)me; (void)mb; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_archive_extract_all_file(const uint8_t *p, uint64_t pl, const uint8_t *dd, uint64_t dl, uint64_t me, uint64_t mb) {
    (void)p; (void)pl; (void)dd; (void)dl; (void)me; (void)mb; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_zlib_inflate_raw(const uint8_t *s, uint64_t sl, uint64_t mo, uint64_t *ot, uint64_t *ol) {
    (void)s; (void)sl; (void)mo; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}

#endif // __linux__

// ============================================================================
// Desktop integration (zero shell injection: posix_spawnp arg arrays only)
// ============================================================================

#if defined(__linux__)

static bool cmd_exists(const char *name) {
    const char *path = getenv("PATH");
    if (!path || !name || name[0] == '\0') return false;
    char full[SHIV_MAX_PATH_BYTES];
    const char *p = path;
    while (*p) {
        const char *colon = strchr(p, ':');
        size_t dlen = colon ? (size_t)(colon - p) : strlen(p);
        if (dlen > 0u && dlen + 1u + strlen(name) < sizeof(full)) {
            memcpy(full, p, dlen);
            full[dlen] = '/';
            strcpy(full + dlen + 1u, name);
            if (access(full, X_OK) == 0) return true;
        }
        if (!colon) break;
        p = colon + 1u;
    }
    return false;
}

// Writes to a pipe while keeping SIGPIPE masked on the calling thread only so an early
// reader exit (wl-copy/xclip) yields EPIPE instead of killing the process.
static bool write_all_pipe_nosigpipe(int fd, const uint8_t *buf, size_t n) {
    sigset_t pipe_set;
    sigset_t prev_set;
    sigemptyset(&pipe_set);
    sigaddset(&pipe_set, SIGPIPE);
    bool masked = (pthread_sigmask(SIG_BLOCK, &pipe_set, &prev_set) == 0);
    bool had_pending = false;
    if (masked) {
        sigset_t pend;
        sigemptyset(&pend);
        if (sigpending(&pend) == 0 && sigismember(&pend, SIGPIPE) == 1) {
            had_pending = true;
        }
    }

    bool ok = shiv_plat_i_write_all(fd, buf, n);

    if (masked) {
        if (!had_pending) {
            sigset_t pend;
            sigemptyset(&pend);
            if (sigpending(&pend) == 0 && sigismember(&pend, SIGPIPE) == 1) {
                struct timespec zero = { 0, 0 };
                (void)sigtimedwait(&pipe_set, NULL, &zero);
            }
        }
        (void)pthread_sigmask(SIG_SETMASK, &prev_set, NULL);
    }
    return ok;
}

static int32_t spawn_capture_stdout(char *const argv[], const uint8_t *stdin_data, uint64_t stdin_len, uint64_t max_out, ByteBuf *out, int *exit_code) {
    int out_pipe[2] = { -1, -1 };
    int in_pipe[2] = { -1, -1 };
    if (pipe2(out_pipe, O_CLOEXEC) != 0) return SHIV_ERR_IO;
    if (stdin_data && pipe2(in_pipe, O_CLOEXEC) != 0) {
        close(out_pipe[0]);
        close(out_pipe[1]);
        return SHIV_ERR_IO;
    }

    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_adddup2(&fa, out_pipe[1], STDOUT_FILENO);
    posix_spawn_file_actions_addclose(&fa, out_pipe[0]);
    posix_spawn_file_actions_addclose(&fa, out_pipe[1]);
    if (stdin_data) {
        posix_spawn_file_actions_adddup2(&fa, in_pipe[0], STDIN_FILENO);
        posix_spawn_file_actions_addclose(&fa, in_pipe[0]);
        posix_spawn_file_actions_addclose(&fa, in_pipe[1]);
    } else {
        posix_spawn_file_actions_addopen(&fa, STDIN_FILENO, "/dev/null", O_RDONLY, 0);
    }

    pid_t pid = -1;
    int sr = posix_spawnp(&pid, argv[0], &fa, NULL, argv, environ);
    posix_spawn_file_actions_destroy(&fa);
    close(out_pipe[1]);
    if (stdin_data) close(in_pipe[0]);

    if (sr != 0) {
        close(out_pipe[0]);
        if (stdin_data) close(in_pipe[1]);
        return SHIV_ERR_FAILED;
    }

    if (stdin_data) {
        (void)write_all_pipe_nosigpipe(in_pipe[1], stdin_data, (size_t)stdin_len);
        close(in_pipe[1]);
    }

    int32_t rc = SHIV_OK;
    if (out) {
        uint8_t chunk[4096];
        for (;;) {
            ssize_t n = read(out_pipe[0], chunk, sizeof(chunk));
            if (n == 0) break;
            if (n < 0 && errno == EINTR) continue;
            if (n < 0) { rc = SHIV_ERR_IO; break; }
            if (max_out > 0u && ((uint64_t)n > max_out || (uint64_t)out->len > max_out - (uint64_t)n)) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
            if (!shiv_plat_i_bb_append(out, chunk, (size_t)n)) { rc = SHIV_ERR_IO; break; }
        }
    }
    close(out_pipe[0]);

    if (rc == SHIV_ERR_TOO_LARGE) {
        (void)kill(pid, SIGTERM);
    }

    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
    if (exit_code) {
        *exit_code = WIFEXITED(status) ? WEXITSTATUS(status) : -1;
    }
    return rc;
}

static void *reap_child_thread(void *arg) {
    pid_t pid = (pid_t)(intptr_t)arg;
    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
    return NULL;
}

static void reap_child_async(pid_t pid) {
    pthread_t th;
    pthread_attr_t attr;
    if (pthread_attr_init(&attr) == 0) {
        (void)pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
        int rc = pthread_create(&th, &attr, reap_child_thread, (void *)(intptr_t)pid);
        pthread_attr_destroy(&attr);
        if (rc == 0) return;
    }
    // Fallback if thread creation fails: reap synchronously rather than leak a zombie.
    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
}

static void trim_trailing_newlines(ByteBuf *b) {
    while (b->len > 0u && (b->data[b->len - 1u] == '\n' || b->data[b->len - 1u] == '\r')) {
        b->len--;
    }
}

static int shiv_plat_host_open_blocked(void) {
    const char *v = getenv("SHIV_TEST_BLOCK_HOST_OPEN");
    return (v && v[0] == '1' && v[1] == '\0') ? 1 : 0;
}

int32_t shiv_plat_open_url(const uint8_t *url, uint64_t len) {
    int32_t v = shiv_plat_validate_url(url, len);
    if (v != SHIV_OK) return v;
    if (shiv_plat_host_open_blocked()) return SHIV_ERR_FAILED;
    char *curl = shiv_plat_i_cstr(url, len, SHIV_MAX_URL_BYTES);
    if (!curl) return SHIV_ERR_INVALID_URL;

    char *argv[] = { "xdg-open", curl, NULL };
    pid_t pid = -1;
    int sr = posix_spawnp(&pid, "xdg-open", NULL, NULL, argv, environ);
    free(curl);
    if (sr != 0) return SHIV_ERR_FAILED;

    // Wait up to 10s so fast opener failures surface; detach if xdg-open stays alive (foreground browser).
    int status = 0;
    for (int i = 0; i < 200; i++) {
        pid_t w = waitpid(pid, &status, WNOHANG);
        if (w == pid) {
            return (WIFEXITED(status) && WEXITSTATUS(status) == 0) ? SHIV_OK : SHIV_ERR_FAILED;
        }
        if (w < 0 && errno != EINTR) {
            return SHIV_ERR_FAILED;
        }
        struct timespec ts = { .tv_sec = 0, .tv_nsec = 50000000L };
        (void)nanosleep(&ts, NULL);
    }
    reap_child_async(pid);
    return SHIV_OK;
}

static size_t build_ext_globs(const char *cexts, char *buf, size_t cap) {
    if (!cexts || cap < 2u) return 0u;
    size_t pos = 0u;
    const char *p = cexts;
    while (*p != '\0') {
        while (*p == '\n' || *p == '\r' || *p == ' ' || *p == '.') p++;
        if (*p == '\0') break;
        const char *start = p;
        int valid = 1;
        while (*p != '\0' && *p != '\n' && *p != '\r') {
            unsigned char ch = (unsigned char)*p;
            if (!((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') ||
                  (ch >= '0' && ch <= '9') || ch == '.' || ch == '_' || ch == '-')) {
                valid = 0;
            }
            p++;
        }
        size_t elen = (size_t)(p - start);
        if (valid && elen > 0u && elen <= 32u) {
            size_t need = (pos > 0u ? 1u : 0u) + 2u + elen;
            if (pos + need + 1u >= cap) break;
            if (pos > 0u) buf[pos++] = ' ';
            buf[pos++] = '*';
            buf[pos++] = '.';
            memcpy(buf + pos, start, elen);
            pos += elen;
        }
    }
    buf[pos] = '\0';
    return pos;
}

static int32_t run_picker_common(
    int mode, // 0=open_files, 1=save_file, 2=pick_folder
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    const uint8_t *default_name, uint64_t name_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint32_t multi,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;

    char *ctitle = (title_len > 0u) ? shiv_plat_i_cstr(title, title_len, 512u) : NULL;
    char *cdir = (dir_len > 0u) ? shiv_plat_i_cstr(start_dir, dir_len, SHIV_MAX_PATH_BYTES) : NULL;
    char *cname = (name_len > 0u) ? shiv_plat_i_cstr(default_name, name_len, 512u) : NULL;
    char *cexts = (exts_len > 0u) ? shiv_plat_i_cstr(exts_nl, exts_len, 1024u) : NULL;

    char *argv[20];
    int argc = 0;
    char title_arg[600];
    char filter_globs[1024];
    char filter_arg[1100];
    // Sized for "--filename=" + SHIV_MAX_PATH_BYTES + "/" + 512 + NUL.
    char file_arg[SHIV_MAX_PATH_BYTES + 544u];
    file_arg[0] = '\0';
    size_t filter_len = (mode != 2 && cexts) ? build_ext_globs(cexts, filter_globs, sizeof(filter_globs)) : 0u;

    if (cmd_exists("zenity")) {
        argv[argc++] = "zenity";
        argv[argc++] = "--file-selection";
        argv[argc++] = "--separator=\n";
        if (mode == 2) argv[argc++] = "--directory";
        else if (mode == 1) {
            argv[argc++] = "--save";
            argv[argc++] = "--confirm-overwrite";
        } else if (multi != 0u) {
            argv[argc++] = "--multiple";
        }
        if (ctitle) {
            int tn = snprintf(title_arg, sizeof(title_arg), "--title=%s", ctitle);
            if (tn <= 0 || (size_t)tn >= sizeof(title_arg)) {
                free(ctitle); free(cdir); free(cname); free(cexts);
                return SHIV_ERR_INVALID_ARG;
            }
            argv[argc++] = title_arg;
        }
        if (filter_len > 0u) {
            int fln = snprintf(filter_arg, sizeof(filter_arg), "--file-filter=Supported files | %s", filter_globs);
            if (fln > 0 && (size_t)fln < sizeof(filter_arg)) {
                argv[argc++] = filter_arg;
                argv[argc++] = "--file-filter=All files | *";
            }
        }
        int fn = 0;
        if (cdir && cname && mode == 1) {
            fn = snprintf(file_arg, sizeof(file_arg), "--filename=%s/%s", cdir, cname);
        } else if (cdir) {
            fn = snprintf(file_arg, sizeof(file_arg), "--filename=%s/", cdir);
        } else if (cname && mode == 1) {
            fn = snprintf(file_arg, sizeof(file_arg), "--filename=%s", cname);
        }
        if (fn < 0 || (size_t)fn >= sizeof(file_arg)) {
            free(ctitle); free(cdir); free(cname); free(cexts);
            return SHIV_ERR_INVALID_ARG;
        }
        if (fn > 0) argv[argc++] = file_arg;
        argv[argc] = NULL;
    } else if (cmd_exists("kdialog")) {
        argv[argc++] = "kdialog";
        if (mode == 2) argv[argc++] = "--getexistingdirectory";
        else if (mode == 1) argv[argc++] = "--getsavefilename";
        else argv[argc++] = "--getopenfilename";
        if (mode == 0 && multi != 0u) {
            argv[argc++] = "--multiple";
            argv[argc++] = "--separate-output";
        }
        if (ctitle) {
            argv[argc++] = "--title";
            argv[argc++] = ctitle;
        }
        argv[argc++] = "--";
        if (cdir && cname && mode == 1) {
            int fn = snprintf(file_arg, sizeof(file_arg), "%s/%s", cdir, cname);
            if (fn <= 0 || (size_t)fn >= sizeof(file_arg)) {
                free(ctitle); free(cdir); free(cname); free(cexts);
                return SHIV_ERR_INVALID_ARG;
            }
            argv[argc++] = file_arg;
        } else if (cdir) {
            argv[argc++] = cdir;
        } else {
            argv[argc++] = ".";
        }
        if (filter_len > 0u) {
            argv[argc++] = filter_globs;
        }
        argv[argc] = NULL;
    } else {
        free(ctitle); free(cdir); free(cname); free(cexts);
        return SHIV_ERR_UNSUPPORTED;
    }

    ByteBuf out = { 0 };
    int exit_code = -1;
    int32_t rc = spawn_capture_stdout(argv, NULL, 0u, SHIV_MAX_PICKER_BYTES, &out, &exit_code);
    free(ctitle); free(cdir); free(cname); free(cexts);

    if (rc != SHIV_OK) { shiv_plat_i_bb_free(&out); return rc; }
    if (exit_code == 1) { shiv_plat_i_bb_free(&out); return SHIV_CANCELLED; }
    if (exit_code != 0) { shiv_plat_i_bb_free(&out); return SHIV_ERR_FAILED; }
    trim_trailing_newlines(&out);
    if (out.len == 0u) { shiv_plat_i_bb_free(&out); return SHIV_CANCELLED; }
    return shiv_plat_i_buf_store(out.data, (uint64_t)out.len, out_tok, out_len);
}

int32_t shiv_plat_pick_files(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint32_t multi,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (shiv_plat_host_open_blocked()) {
        if (out_tok) *out_tok = 0u;
        if (out_len) *out_len = 0u;
        return SHIV_ERR_FAILED;
    }
    return run_picker_common(0, title, title_len, start_dir, dir_len, NULL, 0u, exts_nl, exts_len, multi, out_tok, out_len);
}

int32_t shiv_plat_save_file(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    const uint8_t *default_name, uint64_t name_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (shiv_plat_host_open_blocked()) {
        if (out_tok) *out_tok = 0u;
        if (out_len) *out_len = 0u;
        return SHIV_ERR_FAILED;
    }
    return run_picker_common(1, title, title_len, start_dir, dir_len, default_name, name_len, exts_nl, exts_len, 0u, out_tok, out_len);
}

int32_t shiv_plat_pick_folder(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (shiv_plat_host_open_blocked()) {
        if (out_tok) *out_tok = 0u;
        if (out_len) *out_len = 0u;
        return SHIV_ERR_FAILED;
    }
    return run_picker_common(2, title, title_len, start_dir, dir_len, NULL, 0u, NULL, 0u, 0u, out_tok, out_len);
}

int32_t shiv_plat_clipboard_write(const uint8_t *data, uint64_t len) {
    if (len > SHIV_MAX_CLIP_BYTES) return SHIV_ERR_TOO_LARGE;
    if (len > 0u && !data) return SHIV_ERR_INVALID_ARG;
    if (shiv_plat_host_open_blocked()) return SHIV_ERR_FAILED;
    static const uint8_t empty = 0u;
    const uint8_t *src = (len > 0u) ? data : &empty;

    const char *wl = getenv("WAYLAND_DISPLAY");
    int exit_code = -1;
    int32_t rc = SHIV_ERR_UNSUPPORTED;
    if (wl && wl[0] != '\0' && cmd_exists("wl-copy")) {
        char *argv[] = { "wl-copy", NULL };
        rc = spawn_capture_stdout(argv, src, len, 0u, NULL, &exit_code);
    } else if (cmd_exists("xclip")) {
        char *argv[] = { "xclip", "-selection", "clipboard", NULL };
        rc = spawn_capture_stdout(argv, src, len, 0u, NULL, &exit_code);
    } else if (cmd_exists("xsel")) {
        char *argv[] = { "xsel", "--clipboard", "--input", NULL };
        rc = spawn_capture_stdout(argv, src, len, 0u, NULL, &exit_code);
    } else {
        return SHIV_ERR_UNSUPPORTED;
    }
    return (rc == SHIV_OK && exit_code == 0) ? SHIV_OK : SHIV_ERR_FAILED;
}

int32_t shiv_plat_clipboard_read(uint64_t *out_tok, uint64_t *out_len) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;
    if (shiv_plat_host_open_blocked()) return SHIV_ERR_FAILED;
    const char *wl = getenv("WAYLAND_DISPLAY");
    ByteBuf out = { 0 };
    int exit_code = -1;
    int32_t rc = SHIV_ERR_UNSUPPORTED;
    if (wl && wl[0] != '\0' && cmd_exists("wl-paste")) {
        char *argv[] = { "wl-paste", "--no-newline", NULL };
        rc = spawn_capture_stdout(argv, NULL, 0u, SHIV_MAX_CLIP_BYTES, &out, &exit_code);
    } else if (cmd_exists("xclip")) {
        char *argv[] = { "xclip", "-selection", "clipboard", "-o", NULL };
        rc = spawn_capture_stdout(argv, NULL, 0u, SHIV_MAX_CLIP_BYTES, &out, &exit_code);
    } else if (cmd_exists("xsel")) {
        char *argv[] = { "xsel", "--clipboard", "--output", NULL };
        rc = spawn_capture_stdout(argv, NULL, 0u, SHIV_MAX_CLIP_BYTES, &out, &exit_code);
    } else {
        return SHIV_ERR_UNSUPPORTED;
    }
    if (rc != SHIV_OK) { shiv_plat_i_bb_free(&out); return rc; }
    if (exit_code != 0) { shiv_plat_i_bb_free(&out); return SHIV_ERR_FAILED; }
    return shiv_plat_i_buf_store(out.data, (uint64_t)out.len, out_tok, out_len);
}

#elif !defined(_WIN32) // Non-Linux, non-Windows stubs

int32_t shiv_plat_open_url(const uint8_t *url, uint64_t len) {
    int32_t v = shiv_plat_validate_url(url, len);
    if (v != SHIV_OK) return v;
    return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_pick_files(const uint8_t *t, uint64_t tl, const uint8_t *d, uint64_t dl, const uint8_t *e, uint64_t el, uint32_t m, uint64_t *ot, uint64_t *ol) {
    (void)t; (void)tl; (void)d; (void)dl; (void)e; (void)el; (void)m; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_save_file(const uint8_t *t, uint64_t tl, const uint8_t *d, uint64_t dl, const uint8_t *n, uint64_t nl, const uint8_t *e, uint64_t el, uint64_t *ot, uint64_t *ol) {
    (void)t; (void)tl; (void)d; (void)dl; (void)n; (void)nl; (void)e; (void)el; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_pick_folder(const uint8_t *t, uint64_t tl, const uint8_t *d, uint64_t dl, uint64_t *ot, uint64_t *ol) {
    (void)t; (void)tl; (void)d; (void)dl; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_clipboard_write(const uint8_t *d, uint64_t dl) { (void)d; (void)dl; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_clipboard_read(uint64_t *ot, uint64_t *ol) { (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED; }

#endif // __linux__

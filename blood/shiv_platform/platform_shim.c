// Cross-platform OS/FFI shim for shiv_platform (Linux primary; clean macOS/Windows stubs).
// Compiled with -std=c11 -Wall -Wextra.

#if defined(__linux__)
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#endif

#include <errno.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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

#if defined(__linux__)
#include <archive.h>
#include <archive_entry.h>
#include <linux/fs.h>
#include <malloc.h>
#include <sys/ioctl.h>
#include <zlib.h>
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
#endif
static ShivBufSlot g_buf_slots[SHIV_BUF_SLOTS];
static uint64_t    g_buf_gen = 1u;

static inline void buf_lock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_lock(&g_buf_mu);
#endif
}

static inline void buf_unlock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_unlock(&g_buf_mu);
#endif
}

static int32_t buf_store_owned(uint8_t *ptr, uint64_t len, uint64_t *out_tok, uint64_t *out_len) {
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
// Growable byte buffer helper
// ============================================================================

typedef struct {
    uint8_t *data;
    size_t   len;
    size_t   cap;
} ByteBuf;

static bool bb_reserve(ByteBuf *b, size_t extra) {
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

static bool bb_append(ByteBuf *b, const void *src, size_t n) {
    if (n == 0u) return true;
    if (!bb_reserve(b, n)) return false;
    memcpy(b->data + b->len, src, n);
    b->len += n;
    return true;
}

static void bb_free(ByteBuf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0u;
    b->cap = 0u;
}

// Copy Blood slice (ptr, len) into a NUL-terminated stack/heap C string; reject embedded NUL.
static char *copy_cstr(const uint8_t *s, uint64_t len, uint64_t max_len) {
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

    // Reject control chars, leading slash/backslash, or Windows drive letters (e.g. C:\foo).
    if (raw[0] == '/' || raw[0] == '\\') return SHIV_ERR_PATH_TRAVERSAL;
    if (rlen >= 2u && ((raw[0] >= 'A' && raw[0] <= 'Z') || (raw[0] >= 'a' && raw[0] <= 'z')) && raw[1] == ':') {
        return SHIV_ERR_PATH_TRAVERSAL;
    }
    for (size_t i = 0u; i < rlen; i++) {
        unsigned char c = (unsigned char)raw[i];
        if (c < 0x20u || c == 0x7Fu) return SHIV_ERR_PATH_TRAVERSAL;
    }

    // Normalize '\' to '/' and validate each segment.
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

static struct archive *open_archive_common(void) {
    struct archive *a = archive_read_new();
    if (!a) return NULL;
    archive_read_support_format_zip(a);
    archive_read_support_format_7zip(a);
    archive_read_support_format_rar(a);
    archive_read_support_format_rar5(a);
    archive_read_support_format_tar(a);
    archive_read_support_filter_gzip(a);
    archive_read_support_filter_bzip2(a);
    archive_read_support_filter_xz(a);
    archive_read_support_filter_zstd(a);
    archive_read_support_filter_none(a);
    return a;
}

static int32_t check_entry_safe(struct archive_entry *entry, char *clean, size_t clean_cap, bool *is_dir_out) {
    if (archive_entry_hardlink(entry) != NULL || archive_entry_symlink(entry) != NULL) {
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    mode_t ftype = archive_entry_filetype(entry);
    if (ftype == AE_IFDIR) {
        if (is_dir_out) *is_dir_out = true;
    } else if (ftype == AE_IFREG) {
        if (is_dir_out) *is_dir_out = false;
    } else {
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    const char *raw_path = archive_entry_pathname_utf8(entry);
    if (!raw_path) raw_path = archive_entry_pathname(entry);
    if (!raw_path) return SHIV_ERR_PATH_TRAVERSAL;
    // Allow lone "." directory entry in tar archives without treating it as traversal.
    if (ftype == AE_IFDIR && (strcmp(raw_path, ".") == 0 || strcmp(raw_path, "./") == 0)) {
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

static int32_t ensure_dir_no_symlink_under(const char *base, const char *rel) {
    if (!base || base[0] == '\0') return SHIV_ERR_INVALID_ARG;
    size_t blen = strlen(base);
    size_t rlen = rel ? strlen(rel) : 0u;
    if (blen + 1u + rlen >= SHIV_MAX_PATH_BYTES) return SHIV_ERR_PATH_TRAVERSAL;

    char buf[SHIV_MAX_PATH_BYTES];
    memcpy(buf, base, blen);
    size_t pos = blen;
    while (pos > 1u && buf[pos - 1u] == '/') pos--;
    buf[pos] = '\0';

    if (rlen == 0u) return SHIV_OK;
    if (pos + 1u + rlen >= sizeof(buf)) return SHIV_ERR_PATH_TRAVERSAL;
    buf[pos++] = '/';
    size_t start = pos;
    memcpy(buf + pos, rel, rlen + 1u);

    for (size_t i = start; i <= pos + rlen; i++) {
        if (buf[i] == '/' || buf[i] == '\0') {
            char saved = buf[i];
            buf[i] = '\0';
            if (i > start) {
                struct stat st;
                if (lstat(buf, &st) == 0) {
                    if (S_ISLNK(st.st_mode)) return SHIV_ERR_FORBIDDEN_TYPE;
                    if (!S_ISDIR(st.st_mode)) return SHIV_ERR_IO;
                } else {
                    if (mkdir(buf, 0755) != 0 && errno != EEXIST) return SHIV_ERR_IO;
                    if (lstat(buf, &st) != 0 || !S_ISDIR(st.st_mode) || S_ISLNK(st.st_mode)) {
                        return SHIV_ERR_IO;
                    }
                }
            }
            buf[i] = saved;
            while (buf[i] == '/' && buf[i + 1u] == '/') i++;
        }
    }
    return SHIV_OK;
}

static int32_t archive_list_impl(
    struct archive *a,
    uint64_t max_entries,
    uint64_t max_total_bytes,
    uint64_t *out_tok,
    uint64_t *out_len
) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;

    ByteBuf out = { 0 };
    uint64_t entries = 0u;
    uint64_t total_declared = 0u;
    int32_t rc = SHIV_OK;
    struct archive_entry *entry = NULL;

    for (;;) {
        int r = archive_read_next_header(a, &entry);
        if (r == ARCHIVE_EOF) break;
        if (r != ARCHIVE_OK && r != ARCHIVE_WARN) { rc = SHIV_ERR_ARCHIVE; break; }
        entries++;
        if (max_entries > 0u && entries > max_entries) { rc = SHIV_ERR_TOO_MANY; break; }

        char clean[SHIV_MAX_PATH_BYTES];
        bool is_dir = false;
        rc = check_entry_safe(entry, clean, sizeof(clean), &is_dir);
        if (rc != SHIV_OK) break;
        if (is_dir && strcmp(clean, ".") == 0) {
            archive_read_data_skip(a);
            continue;
        }

        uint64_t sz = 0u;
        if (!is_dir && archive_entry_size_is_set(entry)) {
            int64_t esz = archive_entry_size(entry);
            if (esz < 0) { rc = SHIV_ERR_ARCHIVE; break; }
            sz = (uint64_t)esz;
            if (max_total_bytes > 0u) {
                if (sz > max_total_bytes || total_declared > max_total_bytes - sz) {
                    rc = SHIV_ERR_TOO_LARGE;
                    break;
                }
            }
            total_declared += sz;
        }

        char line_hdr[64];
        int hlen = snprintf(line_hdr, sizeof(line_hdr), "%c\t%llu\t", is_dir ? 'D' : 'F', (unsigned long long)sz);
        if (hlen <= 0 || !bb_append(&out, line_hdr, (size_t)hlen) ||
            !bb_append(&out, clean, strlen(clean)) ||
            !bb_append(&out, "\n", 1u)) {
            rc = SHIV_ERR_IO;
            break;
        }
        archive_read_data_skip(a);
    }

    if (rc != SHIV_OK) {
        bb_free(&out);
        return rc;
    }
    return buf_store_owned(out.data, (uint64_t)out.len, out_tok, out_len);
}

static int32_t archive_extract_entry_impl(
    struct archive *a,
    const char *target_clean,
    uint64_t max_entries,
    uint64_t max_total_bytes,
    uint64_t *out_tok,
    uint64_t *out_len
) {
    if (!out_tok || !out_len || !target_clean) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;

    uint64_t entries = 0u;
    struct archive_entry *entry = NULL;
    for (;;) {
        int r = archive_read_next_header(a, &entry);
        if (r == ARCHIVE_EOF) return SHIV_ERR_NOT_FOUND;
        if (r != ARCHIVE_OK && r != ARCHIVE_WARN) return SHIV_ERR_ARCHIVE;
        entries++;
        if (max_entries > 0u && entries > max_entries) return SHIV_ERR_TOO_MANY;

        char clean[SHIV_MAX_PATH_BYTES];
        bool is_dir = false;
        int32_t rc = check_entry_safe(entry, clean, sizeof(clean), &is_dir);
        if (rc != SHIV_OK) return rc;

        if (is_dir || strcmp(clean, target_clean) != 0) {
            archive_read_data_skip(a);
            continue;
        }

        if (max_total_bytes > 0u && archive_entry_size_is_set(entry)) {
            int64_t esz = archive_entry_size(entry);
            if (esz < 0) return SHIV_ERR_ARCHIVE;
            if ((uint64_t)esz > max_total_bytes) return SHIV_ERR_TOO_LARGE;
        }

        ByteBuf out = { 0 };
        uint8_t chunk[SHIV_COPY_BUF_BYTES];
        uint64_t read_total = 0u;
        for (;;) {
            ssize_t n = archive_read_data(a, chunk, sizeof(chunk));
            if (n == 0) break;
            if (n < 0) { bb_free(&out); return SHIV_ERR_ARCHIVE; }
            uint64_t un = (uint64_t)n;
            if (max_total_bytes > 0u && (un > max_total_bytes || read_total > max_total_bytes - un)) {
                bb_free(&out);
                return SHIV_ERR_TOO_LARGE;
            }
            if (!bb_append(&out, chunk, (size_t)n)) {
                bb_free(&out);
                return SHIV_ERR_IO;
            }
            read_total += un;
        }
        return buf_store_owned(out.data, (uint64_t)out.len, out_tok, out_len);
    }
}

int32_t shiv_plat_archive_list_file(
    const uint8_t *path, uint64_t path_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    char *cpath = copy_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cpath) return SHIV_ERR_INVALID_ARG;
    struct archive *a = open_archive_common();
    if (!a) { free(cpath); return SHIV_ERR_IO; }
    int32_t rc = SHIV_OK;
    if (archive_read_open_filename(a, cpath, SHIV_COPY_BUF_BYTES) != ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_list_impl(a, max_entries, max_total_bytes, out_tok, out_len);
    }
    archive_read_free(a);
    free(cpath);
    return rc;
}

int32_t shiv_plat_archive_list_mem(
    const uint8_t *data, uint64_t data_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!data || data_len == 0u || data_len > SHIV_MAX_MEM_ARCHIVE) return SHIV_ERR_INVALID_ARG;
    struct archive *a = open_archive_common();
    if (!a) return SHIV_ERR_IO;
    int32_t rc = SHIV_OK;
    if (archive_read_open_memory(a, data, (size_t)data_len) != ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_list_impl(a, max_entries, max_total_bytes, out_tok, out_len);
    }
    archive_read_free(a);
    return rc;
}

int32_t shiv_plat_archive_extract_entry_file(
    const uint8_t *path, uint64_t path_len,
    const uint8_t *entry_path, uint64_t entry_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    char *cpath = copy_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    char *craw = copy_cstr(entry_path, entry_len, SHIV_MAX_PATH_BYTES);
    if (!cpath || !craw) { free(cpath); free(craw); return SHIV_ERR_INVALID_ARG; }
    char target_clean[SHIV_MAX_PATH_BYTES];
    int32_t rc = sanitize_archive_path(craw, target_clean, sizeof(target_clean));
    free(craw);
    if (rc != SHIV_OK) { free(cpath); return rc; }

    struct archive *a = open_archive_common();
    if (!a) { free(cpath); return SHIV_ERR_IO; }
    if (archive_read_open_filename(a, cpath, SHIV_COPY_BUF_BYTES) != ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_extract_entry_impl(a, target_clean, max_entries, max_total_bytes, out_tok, out_len);
    }
    archive_read_free(a);
    free(cpath);
    return rc;
}

int32_t shiv_plat_archive_extract_entry_mem(
    const uint8_t *data, uint64_t data_len,
    const uint8_t *entry_path, uint64_t entry_len,
    uint64_t max_entries, uint64_t max_total_bytes,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!data || data_len == 0u || data_len > SHIV_MAX_MEM_ARCHIVE) return SHIV_ERR_INVALID_ARG;
    char *craw = copy_cstr(entry_path, entry_len, SHIV_MAX_PATH_BYTES);
    if (!craw) return SHIV_ERR_INVALID_ARG;
    char target_clean[SHIV_MAX_PATH_BYTES];
    int32_t rc = sanitize_archive_path(craw, target_clean, sizeof(target_clean));
    free(craw);
    if (rc != SHIV_OK) return rc;

    struct archive *a = open_archive_common();
    if (!a) return SHIV_ERR_IO;
    if (archive_read_open_memory(a, data, (size_t)data_len) != ARCHIVE_OK) {
        rc = SHIV_ERR_ARCHIVE;
    } else {
        rc = archive_extract_entry_impl(a, target_clean, max_entries, max_total_bytes, out_tok, out_len);
    }
    archive_read_free(a);
    return rc;
}

static bool write_all_fd(int fd, const uint8_t *buf, size_t n) {
    size_t off = 0u;
    while (off < n) {
        ssize_t wr = write(fd, buf + off, n - off);
        if (wr > 0) { off += (size_t)wr; continue; }
        if (wr < 0 && errno == EINTR) continue;
        return false;
    }
    return true;
}

int32_t shiv_plat_archive_extract_all_file(
    const uint8_t *path, uint64_t path_len,
    const uint8_t *dst_dir, uint64_t dst_len,
    uint64_t max_entries, uint64_t max_total_bytes
) {
    char *cpath = copy_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    char *cdst = copy_cstr(dst_dir, dst_len, SHIV_MAX_PATH_BYTES);
    if (!cpath || !cdst) { free(cpath); free(cdst); return SHIV_ERR_INVALID_ARG; }

    int32_t rc = ensure_dir_basic(cdst);
    if (rc != SHIV_OK) { free(cpath); free(cdst); return rc; }

    struct archive *a = open_archive_common();
    if (!a) { free(cpath); free(cdst); return SHIV_ERR_IO; }
    if (archive_read_open_filename(a, cpath, SHIV_COPY_BUF_BYTES) != ARCHIVE_OK) {
        archive_read_free(a);
        free(cpath);
        free(cdst);
        return SHIV_ERR_ARCHIVE;
    }

    uint64_t entries = 0u;
    uint64_t total_written = 0u;
    struct archive_entry *entry = NULL;
    uint8_t chunk[SHIV_COPY_BUF_BYTES];

    for (;;) {
        int r = archive_read_next_header(a, &entry);
        if (r == ARCHIVE_EOF) break;
        if (r != ARCHIVE_OK && r != ARCHIVE_WARN) { rc = SHIV_ERR_ARCHIVE; break; }
        entries++;
        if (max_entries > 0u && entries > max_entries) { rc = SHIV_ERR_TOO_MANY; break; }

        char clean[SHIV_MAX_PATH_BYTES];
        bool is_dir = false;
        rc = check_entry_safe(entry, clean, sizeof(clean), &is_dir);
        if (rc != SHIV_OK) break;
        if (is_dir && strcmp(clean, ".") == 0) {
            archive_read_data_skip(a);
            continue;
        }

        char full[SHIV_MAX_PATH_BYTES];
        int flen = snprintf(full, sizeof(full), "%s/%s", cdst, clean);
        if (flen <= 0 || (size_t)flen >= sizeof(full)) { rc = SHIV_ERR_PATH_TRAVERSAL; break; }

        if (is_dir) {
            rc = ensure_dir_no_symlink_under(cdst, clean);
            if (rc != SHIV_OK) break;
            archive_read_data_skip(a);
            continue;
        }

        if (max_total_bytes > 0u && archive_entry_size_is_set(entry)) {
            int64_t esz = archive_entry_size(entry);
            if (esz < 0) { rc = SHIV_ERR_ARCHIVE; break; }
            if ((uint64_t)esz > max_total_bytes || total_written > max_total_bytes - (uint64_t)esz) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
        }

        // Ensure parent directory exists without traversing symlinks under dst_dir.
        char *clean_slash = strrchr(clean, '/');
        if (clean_slash && clean_slash != clean) {
            *clean_slash = '\0';
            rc = ensure_dir_no_symlink_under(cdst, clean);
            *clean_slash = '/';
            if (rc != SHIV_OK) break;
        }

        int fd = open(full, O_WRONLY | O_CREAT | O_TRUNC | O_NOFOLLOW | O_CLOEXEC, 0644);
        if (fd < 0) { rc = (errno == ELOOP) ? SHIV_ERR_FORBIDDEN_TYPE : SHIV_ERR_IO; break; }

        for (;;) {
            ssize_t n = archive_read_data(a, chunk, sizeof(chunk));
            if (n == 0) break;
            if (n < 0) { rc = SHIV_ERR_ARCHIVE; break; }
            uint64_t un = (uint64_t)n;
            if (max_total_bytes > 0u && (un > max_total_bytes || total_written > max_total_bytes - un)) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
            if (!write_all_fd(fd, chunk, (size_t)n)) { rc = SHIV_ERR_IO; break; }
            total_written += un;
        }
        close(fd);
        if (rc != SHIV_OK) {
            (void)unlink(full);
            break;
        }
    }

    archive_read_free(a);
    free(cpath);
    free(cdst);
    return rc;
}

int32_t shiv_plat_zlib_inflate_raw(
    const uint8_t *src, uint64_t src_len,
    uint64_t max_out,
    uint64_t *out_tok, uint64_t *out_len
) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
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
            if (max_out > 0u && ((uint64_t)got > max_out || (uint64_t)out.len > max_out - (uint64_t)got)) {
                rc = SHIV_ERR_TOO_LARGE;
                break;
            }
            if (!bb_append(&out, chunk, got)) { rc = SHIV_ERR_IO; break; }
        }
        if (zr == Z_STREAM_END) break;
        if (zr != Z_OK) { rc = SHIV_ERR_ARCHIVE; break; }
        if (got == 0u && strm.avail_in == 0u) { rc = SHIV_ERR_ARCHIVE; break; }
    }
    inflateEnd(&strm);
    if (rc != SHIV_OK) {
        bb_free(&out);
        return rc;
    }
    return buf_store_owned(out.data, (uint64_t)out.len, out_tok, out_len);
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
        (void)write_all_fd(in_pipe[1], stdin_data, (size_t)stdin_len);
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
            if (!bb_append(out, chunk, (size_t)n)) { rc = SHIV_ERR_IO; break; }
        }
    }
    close(out_pipe[0]);

    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
    if (exit_code) {
        *exit_code = WIFEXITED(status) ? WEXITSTATUS(status) : -1;
    }
    return rc;
}

static void trim_trailing_newlines(ByteBuf *b) {
    while (b->len > 0u && (b->data[b->len - 1u] == '\n' || b->data[b->len - 1u] == '\r')) {
        b->len--;
    }
}

int32_t shiv_plat_open_url(const uint8_t *url, uint64_t len) {
    int32_t v = shiv_plat_validate_url(url, len);
    if (v != SHIV_OK) return v;
    char *curl = copy_cstr(url, len, SHIV_MAX_URL_BYTES);
    if (!curl) return SHIV_ERR_INVALID_URL;

    char *argv[] = { "xdg-open", curl, NULL };
    pid_t pid = -1;
    int sr = posix_spawnp(&pid, "xdg-open", NULL, NULL, argv, environ);
    free(curl);
    if (sr != 0) return SHIV_ERR_FAILED;
    return SHIV_OK;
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

    char *ctitle = (title_len > 0u) ? copy_cstr(title, title_len, 512u) : NULL;
    char *cdir = (dir_len > 0u) ? copy_cstr(start_dir, dir_len, SHIV_MAX_PATH_BYTES) : NULL;
    char *cname = (name_len > 0u) ? copy_cstr(default_name, name_len, 512u) : NULL;
    char *cexts = (exts_len > 0u) ? copy_cstr(exts_nl, exts_len, 1024u) : NULL;
    (void)cexts;

    char *argv[16];
    int argc = 0;
    char title_arg[600];
    char file_arg[SHIV_MAX_PATH_BYTES + 520u];
    file_arg[0] = '\0';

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
            snprintf(title_arg, sizeof(title_arg), "--title=%s", ctitle);
            argv[argc++] = title_arg;
        }
        if (cdir && cname && mode == 1) {
            snprintf(file_arg, sizeof(file_arg), "--filename=%s/%s", cdir, cname);
            argv[argc++] = file_arg;
        } else if (cdir) {
            snprintf(file_arg, sizeof(file_arg), "--filename=%s/", cdir);
            argv[argc++] = file_arg;
        } else if (cname && mode == 1) {
            snprintf(file_arg, sizeof(file_arg), "--filename=%s", cname);
            argv[argc++] = file_arg;
        }
        argv[argc] = NULL;
    } else if (cmd_exists("kdialog")) {
        argv[argc++] = "kdialog";
        if (mode == 2) argv[argc++] = "--getexistingdirectory";
        else if (mode == 1) argv[argc++] = "--getsavefilename";
        else argv[argc++] = "--getopenfilename";
        if (cdir && cname && mode == 1) {
            snprintf(file_arg, sizeof(file_arg), "%s/%s", cdir, cname);
            argv[argc++] = file_arg;
        } else if (cdir) {
            argv[argc++] = cdir;
        } else {
            argv[argc++] = ".";
        }
        if (mode == 0 && multi != 0u) {
            argv[argc++] = "--multiple";
            argv[argc++] = "--separate-output";
        }
        if (ctitle) {
            argv[argc++] = "--title";
            argv[argc++] = ctitle;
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

    if (rc != SHIV_OK) { bb_free(&out); return rc; }
    if (exit_code == 1) { bb_free(&out); return SHIV_CANCELLED; }
    if (exit_code != 0) { bb_free(&out); return SHIV_ERR_FAILED; }
    trim_trailing_newlines(&out);
    if (out.len == 0u) { bb_free(&out); return SHIV_CANCELLED; }
    return buf_store_owned(out.data, (uint64_t)out.len, out_tok, out_len);
}

int32_t shiv_plat_pick_files(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint32_t multi,
    uint64_t *out_tok, uint64_t *out_len
) {
    return run_picker_common(0, title, title_len, start_dir, dir_len, NULL, 0u, exts_nl, exts_len, multi, out_tok, out_len);
}

int32_t shiv_plat_save_file(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    const uint8_t *default_name, uint64_t name_len,
    const uint8_t *exts_nl, uint64_t exts_len,
    uint64_t *out_tok, uint64_t *out_len
) {
    return run_picker_common(1, title, title_len, start_dir, dir_len, default_name, name_len, exts_nl, exts_len, 0u, out_tok, out_len);
}

int32_t shiv_plat_pick_folder(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *start_dir, uint64_t dir_len,
    uint64_t *out_tok, uint64_t *out_len
) {
    return run_picker_common(2, title, title_len, start_dir, dir_len, NULL, 0u, NULL, 0u, 0u, out_tok, out_len);
}

int32_t shiv_plat_clipboard_write(const uint8_t *data, uint64_t len) {
    if (len > SHIV_MAX_CLIP_BYTES) return SHIV_ERR_TOO_LARGE;
    if (len > 0u && !data) return SHIV_ERR_INVALID_ARG;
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
    } else {
        return SHIV_ERR_UNSUPPORTED;
    }
    return (rc == SHIV_OK && exit_code == 0) ? SHIV_OK : SHIV_ERR_FAILED;
}

int32_t shiv_plat_clipboard_read(uint64_t *out_tok, uint64_t *out_len) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;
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
    } else {
        return SHIV_ERR_UNSUPPORTED;
    }
    if (rc != SHIV_OK) { bb_free(&out); return rc; }
    if (exit_code != 0) { bb_free(&out); return SHIV_ERR_FAILED; }
    return buf_store_owned(out.data, (uint64_t)out.len, out_tok, out_len);
}

#else // Non-Linux stubs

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

// ============================================================================
// Unix domain sockets (single-instance URI forwarding + Discord IPC)
// ============================================================================

#if defined(__unix__) || defined(__APPLE__)

#define SHIV_SOCK_SLOTS 64u

typedef struct {
    uint64_t gen;
    int      fd;
    bool     used;
} ShivSockSlot;

static pthread_mutex_t g_sock_mu = PTHREAD_MUTEX_INITIALIZER;
static ShivSockSlot    g_sock_slots[SHIV_SOCK_SLOTS];
static uint64_t        g_sock_gen = 1u;

static int32_t sock_store(int fd, uint64_t *out_tok) {
    if (!out_tok) { close(fd); return SHIV_ERR_INVALID_ARG; }
    *out_tok = 0u;
    pthread_mutex_lock(&g_sock_mu);
    uint32_t idx = SHIV_SOCK_SLOTS;
    for (uint32_t i = 0u; i < SHIV_SOCK_SLOTS; i++) {
        if (!g_sock_slots[i].used) { idx = i; break; }
    }
    if (idx == SHIV_SOCK_SLOTS) {
        pthread_mutex_unlock(&g_sock_mu);
        close(fd);
        return SHIV_ERR_TOO_MANY;
    }
    uint64_t gen = g_sock_gen++;
    if (gen == 0u) gen = g_sock_gen++;
    g_sock_slots[idx].gen = gen;
    g_sock_slots[idx].fd = fd;
    g_sock_slots[idx].used = true;
    *out_tok = (gen << 16) | (uint64_t)(idx + 1u);
    pthread_mutex_unlock(&g_sock_mu);
    return SHIV_OK;
}

static int sock_get(uint64_t tok) {
    if (tok == 0u) return -1;
    uint64_t s1 = tok & 0xFFFFu;
    uint64_t gen = tok >> 16;
    if (s1 == 0u || s1 > SHIV_SOCK_SLOTS || gen == 0u) return -1;
    uint32_t idx = (uint32_t)(s1 - 1u);
    pthread_mutex_lock(&g_sock_mu);
    int fd = (g_sock_slots[idx].used && g_sock_slots[idx].gen == gen) ? g_sock_slots[idx].fd : -1;
    pthread_mutex_unlock(&g_sock_mu);
    return fd;
}

static bool fill_sockaddr_un(const uint8_t *path, uint64_t len, struct sockaddr_un *addr) {
    if (!path || len == 0u || len >= sizeof(addr->sun_path)) return false;
    for (uint64_t i = 0u; i < len; i++) {
        if (path[i] == 0u) return false;
    }
    memset(addr, 0, sizeof(*addr));
    addr->sun_family = AF_UNIX;
    memcpy(addr->sun_path, path, (size_t)len);
    addr->sun_path[len] = '\0';
    return true;
}

static void set_nonblock_cloexec(int fd) {
    int fl = fcntl(fd, F_GETFL, 0);
    if (fl >= 0) (void)fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    int fdfl = fcntl(fd, F_GETFD, 0);
    if (fdfl >= 0) (void)fcntl(fd, F_SETFD, fdfl | FD_CLOEXEC);
}

int32_t shiv_plat_unix_listen(const uint8_t *path, uint64_t len, uint64_t *out_tok) {
    struct sockaddr_un addr;
    if (!out_tok || !fill_sockaddr_un(path, len, &addr)) return SHIV_ERR_INVALID_ARG;
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return SHIV_ERR_IO;
    set_nonblock_cloexec(fd);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return SHIV_ERR_IO;
    }
    if (listen(fd, 8) != 0) {
        close(fd);
        (void)unlink(addr.sun_path);
        return SHIV_ERR_IO;
    }
    return sock_store(fd, out_tok);
}

int32_t shiv_plat_unix_accept(uint64_t listener_tok, uint32_t timeout_ms, uint64_t *out_client_tok) {
    int lfd = sock_get(listener_tok);
    if (lfd < 0 || !out_client_tok) return SHIV_ERR_INVALID_ARG;
    *out_client_tok = 0u;
    struct pollfd pfd = { .fd = lfd, .events = POLLIN };
    int pr = poll(&pfd, 1, (int)timeout_ms);
    if (pr == 0) return SHIV_TIMEOUT;
    if (pr < 0) return (errno == EINTR) ? SHIV_TIMEOUT : SHIV_ERR_IO;
    int cfd = accept(lfd, NULL, NULL);
    if (cfd < 0) {
        if (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR) return SHIV_TIMEOUT;
        return SHIV_ERR_IO;
    }
    set_nonblock_cloexec(cfd);
    return sock_store(cfd, out_client_tok);
}

int32_t shiv_plat_unix_connect(const uint8_t *path, uint64_t len, uint32_t timeout_ms, uint64_t *out_tok) {
    struct sockaddr_un addr;
    if (!out_tok || !fill_sockaddr_un(path, len, &addr)) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return SHIV_ERR_IO;
    set_nonblock_cloexec(fd);
    int cr = connect(fd, (struct sockaddr *)&addr, sizeof(addr));
    if (cr < 0) {
        if (errno != EINPROGRESS && errno != EAGAIN) {
            close(fd);
            return SHIV_ERR_IO;
        }
        struct pollfd pfd = { .fd = fd, .events = POLLOUT };
        int pr = poll(&pfd, 1, (int)timeout_ms);
        if (pr <= 0) { close(fd); return pr == 0 ? SHIV_TIMEOUT : SHIV_ERR_IO; }
        int so_err = 0;
        socklen_t slen = sizeof(so_err);
        if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &so_err, &slen) != 0 || so_err != 0) {
            close(fd);
            return SHIV_ERR_IO;
        }
    }
    return sock_store(fd, out_tok);
}

int32_t shiv_plat_unix_send_all(uint64_t tok, const uint8_t *data, uint64_t len, uint32_t timeout_ms) {
    int fd = sock_get(tok);
    if (fd < 0 || (len > 0u && !data)) return SHIV_ERR_INVALID_ARG;
    size_t off = 0u;
    int flags = 0;
#ifdef MSG_NOSIGNAL
    flags |= MSG_NOSIGNAL;
#endif
    while (off < (size_t)len) {
        ssize_t wr = send(fd, data + off, (size_t)len - off, flags);
        if (wr > 0) { off += (size_t)wr; continue; }
        if (wr < 0 && errno == EINTR) continue;
        if (wr < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            struct pollfd pfd = { .fd = fd, .events = POLLOUT };
            int pr = poll(&pfd, 1, (int)timeout_ms);
            if (pr == 0) return SHIV_TIMEOUT;
            if (pr < 0) { if (errno == EINTR) continue; return SHIV_ERR_IO; }
            if (pfd.revents & (POLLERR | POLLHUP | POLLNVAL)) return SHIV_ERR_IO;
            continue;
        }
        return SHIV_ERR_IO;
    }
    return SHIV_OK;
}

int32_t shiv_plat_unix_recv(uint64_t tok, uint64_t max_bytes, uint32_t timeout_ms, uint64_t *out_tok, uint64_t *out_len) {
    int fd = sock_get(tok);
    if (fd < 0 || max_bytes == 0u || max_bytes > SHIV_MAX_CLIP_BYTES || !out_tok || !out_len) {
        return SHIV_ERR_INVALID_ARG;
    }
    *out_tok = 0u;
    *out_len = 0u;
    uint8_t *buf = (uint8_t *)malloc((size_t)max_bytes);
    if (!buf) return SHIV_ERR_IO;

    for (;;) {
        ssize_t n = recv(fd, buf, (size_t)max_bytes, 0);
        if (n >= 0) {
            if (n == 0) { free(buf); return SHIV_OK; }
            return buf_store_owned(buf, (uint64_t)n, out_tok, out_len);
        }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            struct pollfd pfd = { .fd = fd, .events = POLLIN };
            int pr = poll(&pfd, 1, (int)timeout_ms);
            if (pr == 0) { free(buf); return SHIV_TIMEOUT; }
            if (pr < 0) { if (errno == EINTR) continue; free(buf); return SHIV_ERR_IO; }
            continue;
        }
        free(buf);
        return SHIV_ERR_IO;
    }
}

int32_t shiv_plat_unix_recv_exact(uint64_t tok, uint64_t exact_bytes, uint32_t timeout_ms, uint64_t *out_tok, uint64_t *out_len) {
    int fd = sock_get(tok);
    if (fd < 0 || exact_bytes > SHIV_MAX_CLIP_BYTES || !out_tok || !out_len) {
        return SHIV_ERR_INVALID_ARG;
    }
    *out_tok = 0u;
    *out_len = 0u;
    if (exact_bytes == 0u) return SHIV_OK;
    uint8_t *buf = (uint8_t *)malloc((size_t)exact_bytes);
    if (!buf) return SHIV_ERR_IO;

    size_t off = 0u;
    while (off < (size_t)exact_bytes) {
        ssize_t n = recv(fd, buf + off, (size_t)exact_bytes - off, 0);
        if (n > 0) { off += (size_t)n; continue; }
        if (n == 0) { free(buf); return SHIV_ERR_IO; }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            struct pollfd pfd = { .fd = fd, .events = POLLIN };
            int pr = poll(&pfd, 1, (int)timeout_ms);
            if (pr == 0) { free(buf); return SHIV_TIMEOUT; }
            if (pr < 0) { if (errno == EINTR) continue; free(buf); return SHIV_ERR_IO; }
            continue;
        }
        free(buf);
        return SHIV_ERR_IO;
    }
    return buf_store_owned(buf, exact_bytes, out_tok, out_len);
}

int32_t shiv_plat_unix_close(uint64_t tok) {
    if (tok == 0u) return SHIV_OK;
    uint64_t s1 = tok & 0xFFFFu;
    uint64_t gen = tok >> 16;
    if (s1 == 0u || s1 > SHIV_SOCK_SLOTS || gen == 0u) return SHIV_ERR_INVALID_ARG;
    uint32_t idx = (uint32_t)(s1 - 1u);
    int fd = -1;
    pthread_mutex_lock(&g_sock_mu);
    if (g_sock_slots[idx].used && g_sock_slots[idx].gen == gen) {
        fd = g_sock_slots[idx].fd;
        g_sock_slots[idx].fd = -1;
        g_sock_slots[idx].gen = 0u;
        g_sock_slots[idx].used = false;
    }
    pthread_mutex_unlock(&g_sock_mu);
    if (fd >= 0) close(fd);
    return SHIV_OK;
}

int32_t shiv_plat_unix_unlink(const uint8_t *path, uint64_t len) {
    char *cpath = copy_cstr(path, len, SHIV_MAX_PATH_BYTES);
    if (!cpath) return SHIV_ERR_INVALID_ARG;
    int r = unlink(cpath);
    int err = errno;
    free(cpath);
    if (r == 0 || err == ENOENT) return SHIV_OK;
    return SHIV_ERR_IO;
}

#else // Windows stubs

int32_t shiv_plat_unix_listen(const uint8_t *p, uint64_t l, uint64_t *o) { (void)p; (void)l; (void)o; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_accept(uint64_t l, uint32_t t, uint64_t *o) { (void)l; (void)t; (void)o; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_connect(const uint8_t *p, uint64_t l, uint32_t t, uint64_t *o) { (void)p; (void)l; (void)t; (void)o; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_send_all(uint64_t s, const uint8_t *d, uint64_t l, uint32_t t) { (void)s; (void)d; (void)l; (void)t; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_recv(uint64_t s, uint64_t m, uint32_t t, uint64_t *ot, uint64_t *ol) { (void)s; (void)m; (void)t; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_recv_exact(uint64_t s, uint64_t m, uint32_t t, uint64_t *ot, uint64_t *ol) { (void)s; (void)m; (void)t; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_close(uint64_t s) { (void)s; return SHIV_OK; }
int32_t shiv_plat_unix_unlink(const uint8_t *p, uint64_t l) { (void)p; (void)l; return SHIV_OK; }

#endif

// ============================================================================
// Filesystem primitives & runtime memory telemetry
// ============================================================================

#if defined(__unix__) || defined(__APPLE__)

static uint64_t g_tmp_seq = 1u;

static void make_tmp_sibling(const char *dst, char *out, size_t out_cap) {
    uint64_t seq = __sync_fetch_and_add(&g_tmp_seq, 1u);
    const char *slash = strrchr(dst, '/');
    if (slash) {
        size_t dlen = (size_t)(slash - dst) + 1u;
        snprintf(out, out_cap, "%.*s.%s.tmp.%ld.%llu",
            (int)dlen, dst, slash + 1u, (long)getpid(), (unsigned long long)seq);
    } else {
        snprintf(out, out_cap, ".%s.tmp.%ld.%llu",
            dst, (long)getpid(), (unsigned long long)seq);
    }
}

int32_t shiv_plat_write_atomic(const uint8_t *path, uint64_t path_len, const uint8_t *data, uint64_t data_len) {
    char *cdst = copy_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cdst || (data_len > 0u && !data)) { free(cdst); return SHIV_ERR_INVALID_ARG; }

    char tmp[SHIV_MAX_PATH_BYTES + 128u];
    make_tmp_sibling(cdst, tmp, sizeof(tmp));

    int fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0644);
    if (fd < 0) { free(cdst); return SHIV_ERR_IO; }

    bool ok = (data_len == 0u) || write_all_fd(fd, data, (size_t)data_len);
    if (ok && fchmod(fd, 0644) != 0) ok = false;
    if (close(fd) != 0) ok = false;
    if (!ok) {
        (void)unlink(tmp);
        free(cdst);
        return SHIV_ERR_IO;
    }
    if (rename(tmp, cdst) != 0) {
        (void)unlink(tmp);
        free(cdst);
        return SHIV_ERR_IO;
    }
    free(cdst);
    return SHIV_OK;
}

// Returns: 1 = reflinked (FICLONE), 2 = hardlinked, 0 = copied, <0 = error.
int32_t shiv_plat_reflink_or_copy(const uint8_t *src, uint64_t src_len, const uint8_t *dst, uint64_t dst_len) {
    char *csrc = copy_cstr(src, src_len, SHIV_MAX_PATH_BYTES);
    char *cdst = copy_cstr(dst, dst_len, SHIV_MAX_PATH_BYTES);
    if (!csrc || !cdst) { free(csrc); free(cdst); return SHIV_ERR_INVALID_ARG; }

    int sfd = open(csrc, O_RDONLY | O_CLOEXEC);
    if (sfd < 0) { free(csrc); free(cdst); return SHIV_ERR_IO; }

    char tmp[SHIV_MAX_PATH_BYTES + 128u];
    make_tmp_sibling(cdst, tmp, sizeof(tmp));

    int dfd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0644);
    if (dfd < 0) { close(sfd); free(csrc); free(cdst); return SHIV_ERR_IO; }

    int32_t mode = 0;
    bool cloned = false;
#if defined(__linux__) && defined(FICLONE)
    if (ioctl(dfd, FICLONE, sfd) == 0) {
        cloned = true;
        mode = 1;
    }
#endif
    if (!cloned) {
        close(dfd);
        (void)unlink(tmp);
        // Try hardlink into temp sibling then atomic rename.
        if (link(csrc, tmp) == 0) {
            close(sfd);
            if (rename(tmp, cdst) == 0) {
                free(csrc); free(cdst);
                return 2;
            }
            (void)unlink(tmp);
            free(csrc); free(cdst);
            return SHIV_ERR_IO;
        }
        // Fallback: streaming copy into temp sibling.
        dfd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0644);
        if (dfd < 0) { close(sfd); free(csrc); free(cdst); return SHIV_ERR_IO; }
        uint8_t buf[SHIV_COPY_BUF_BYTES];
        bool ok = true;
        for (;;) {
            ssize_t n = read(sfd, buf, sizeof(buf));
            if (n == 0) break;
            if (n < 0 && errno == EINTR) continue;
            if (n < 0) { ok = false; break; }
            if (!write_all_fd(dfd, buf, (size_t)n)) { ok = false; break; }
        }
        if (ok && fchmod(dfd, 0644) != 0) ok = false;
        close(sfd);
        if (close(dfd) != 0) ok = false;
        if (!ok || rename(tmp, cdst) != 0) {
            (void)unlink(tmp);
            free(csrc); free(cdst);
            return SHIV_ERR_IO;
        }
        free(csrc); free(cdst);
        return 0;
    }

    (void)fchmod(dfd, 0644);
    close(sfd);
    if (close(dfd) != 0 || rename(tmp, cdst) != 0) {
        (void)unlink(tmp);
        free(csrc); free(cdst);
        return SHIV_ERR_IO;
    }
    free(csrc); free(cdst);
    return mode;
}

int32_t shiv_plat_stat_path(
    const uint8_t *path, uint64_t path_len,
    uint32_t follow_links,
    uint64_t *out_size,
    int64_t *out_mtime_sec,
    uint64_t *out_inode,
    uint32_t *out_mode,
    uint32_t *out_is_dir,
    uint32_t *out_is_symlink
) {
    char *cpath = copy_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cpath) return SHIV_ERR_INVALID_ARG;
    struct stat st;
    int r = follow_links ? stat(cpath, &st) : lstat(cpath, &st);
    free(cpath);
    if (r != 0) return (errno == ENOENT) ? SHIV_ERR_NOT_FOUND : SHIV_ERR_IO;
    if (out_size) *out_size = (uint64_t)st.st_size;
    if (out_mtime_sec) *out_mtime_sec = (int64_t)st.st_mtime;
    if (out_inode) *out_inode = (uint64_t)st.st_ino;
    if (out_mode) *out_mode = (uint32_t)st.st_mode;
    if (out_is_dir) *out_is_dir = S_ISDIR(st.st_mode) ? 1u : 0u;
    if (out_is_symlink) *out_is_symlink = S_ISLNK(st.st_mode) ? 1u : 0u;
    return SHIV_OK;
}

int32_t shiv_plat_ensure_dir(const uint8_t *path, uint64_t path_len) {
    char *cpath = copy_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cpath) return SHIV_ERR_INVALID_ARG;
    size_t len = strlen(cpath);
    if (len == 0u) { free(cpath); return SHIV_ERR_INVALID_ARG; }
    int32_t rc = SHIV_OK;
    for (size_t i = (cpath[0] == '/') ? 1u : 0u; i <= len; i++) {
        if (cpath[i] == '/' || cpath[i] == '\0') {
            char saved = cpath[i];
            cpath[i] = '\0';
            if (cpath[0] != '\0') {
                struct stat st;
                if (stat(cpath, &st) == 0) {
                    if (!S_ISDIR(st.st_mode)) { rc = SHIV_ERR_IO; break; }
                } else if (mkdir(cpath, 0755) != 0 && errno != EEXIST) {
                    rc = SHIV_ERR_IO;
                    break;
                }
            }
            cpath[i] = saved;
        }
    }
    free(cpath);
    return rc;
}

#else

int32_t shiv_plat_write_atomic(const uint8_t *p, uint64_t pl, const uint8_t *d, uint64_t dl) {
    (void)p; (void)pl; (void)d; (void)dl; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_reflink_or_copy(const uint8_t *s, uint64_t sl, const uint8_t *d, uint64_t dl) {
    (void)s; (void)sl; (void)d; (void)dl; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_stat_path(const uint8_t *p, uint64_t pl, uint32_t fl, uint64_t *os, int64_t *om, uint64_t *oi, uint32_t *omd, uint32_t *od, uint32_t *ol) {
    (void)p; (void)pl; (void)fl; (void)os; (void)om; (void)oi; (void)omd; (void)od; (void)ol; return SHIV_ERR_UNSUPPORTED;
}
int32_t shiv_plat_ensure_dir(const uint8_t *p, uint64_t pl) { (void)p; (void)pl; return SHIV_ERR_UNSUPPORTED; }

#endif

int32_t shiv_plat_malloc_trim_zero(void) {
#if defined(__linux__) && defined(__GLIBC__)
    return malloc_trim(0) ? 1 : 0;
#else
    return 0;
#endif
}

#if defined(__linux__)
static uint64_t parse_proc_kb_line(const char *buf, const char *key) {
    size_t klen = strlen(key);
    const char *p = buf;
    while (*p) {
        if (strncmp(p, key, klen) == 0) {
            const char *v = p + klen;
            while (*v == ' ' || *v == '\t') v++;
            char *end = NULL;
            unsigned long long val = strtoull(v, &end, 10);
            if (end != v) return (uint64_t)val;
        }
        const char *nl = strchr(p, '\n');
        if (!nl) break;
        p = nl + 1u;
    }
    return 0u;
}

static bool read_small_proc_file(const char *path, char *out, size_t cap) {
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) return false;
    size_t off = 0u;
    while (off + 1u < cap) {
        ssize_t n = read(fd, out + off, cap - 1u - off);
        if (n == 0) break;
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) { close(fd); return false; }
        off += (size_t)n;
    }
    close(fd);
    out[off] = '\0';
    return off > 0u;
}
#endif

int32_t shiv_plat_self_mem_stats(
    uint64_t *out_rss_kb,
    uint64_t *out_pss_kb,
    uint64_t *out_anon_kb,
    uint64_t *out_vm_hwm_kb
) {
    if (!out_rss_kb || !out_pss_kb || !out_anon_kb || !out_vm_hwm_kb) return SHIV_ERR_INVALID_ARG;
    *out_rss_kb = 0u;
    *out_pss_kb = 0u;
    *out_anon_kb = 0u;
    *out_vm_hwm_kb = 0u;
#if defined(__linux__)
    char buf[8192];
    bool got_any = false;
    if (read_small_proc_file("/proc/self/smaps_rollup", buf, sizeof(buf))) {
        *out_rss_kb = parse_proc_kb_line(buf, "Rss:");
        *out_pss_kb = parse_proc_kb_line(buf, "Pss:");
        *out_anon_kb = parse_proc_kb_line(buf, "Anonymous:");
        got_any = true;
    }
    if (read_small_proc_file("/proc/self/status", buf, sizeof(buf))) {
        if (*out_rss_kb == 0u) *out_rss_kb = parse_proc_kb_line(buf, "VmRSS:");
        if (*out_anon_kb == 0u) *out_anon_kb = parse_proc_kb_line(buf, "RssAnon:");
        *out_vm_hwm_kb = parse_proc_kb_line(buf, "VmHWM:");
        got_any = true;
    }
    return got_any ? SHIV_OK : SHIV_ERR_IO;
#else
    return SHIV_ERR_UNSUPPORTED;
#endif
}

// ============================================================================
// Dropped file URI queue (bridges pkg/ui/linux/wayland_linux.c + unit tests)
// ============================================================================

#if defined(__linux__) && defined(__ELF__)
extern uint64_t blood_linux_drain_file_drops(uint8_t *out, uint64_t cap) __attribute__((weak));
#endif

#if defined(__unix__) || defined(__APPLE__)
static pthread_mutex_t g_drop_mu = PTHREAD_MUTEX_INITIALIZER;
#endif
static ByteBuf g_drop_queue = { 0 };

static inline void drop_lock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_lock(&g_drop_mu);
#endif
}

static inline void drop_unlock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_unlock(&g_drop_mu);
#endif
}

int32_t shiv_plat_drop_push_uri_list(const uint8_t *data, uint64_t len) {
    if (len == 0u) return SHIV_OK;
    if (!data || len > SHIV_MAX_DROP_BYTES) return SHIV_ERR_INVALID_ARG;
    drop_lock();
    size_t sep = (g_drop_queue.len > 0u) ? 1u : 0u;
    if (g_drop_queue.len + sep + (size_t)len > SHIV_MAX_DROP_BYTES) {
        drop_unlock();
        return SHIV_ERR_TOO_LARGE;
    }
    bool ok = true;
    if (sep) ok = bb_append(&g_drop_queue, "\n", 1u);
    if (ok) ok = bb_append(&g_drop_queue, data, (size_t)len);
    drop_unlock();
    return ok ? SHIV_OK : SHIV_ERR_IO;
}

int32_t shiv_plat_drop_drain_uri_list(uint64_t *out_tok, uint64_t *out_len) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;

    ByteBuf merged = { 0 };

    // 1. Pull any Wayland-dropped text/uri-list payloads from pkg/ui when linked.
#if defined(__linux__) && defined(__ELF__)
    if (blood_linux_drain_file_drops != NULL) {
        uint64_t need = blood_linux_drain_file_drops(NULL, 0u);
        if (need > 0u && need <= SHIV_MAX_DROP_BYTES) {
            if (bb_reserve(&merged, (size_t)need)) {
                uint64_t got = blood_linux_drain_file_drops(merged.data, need);
                if (got <= need) merged.len = (size_t)got;
            }
        }
    }
#endif

    // 2. Append any locally enqueued payloads (used by tests or non-Wayland hooks).
    drop_lock();
    if (g_drop_queue.len > 0u) {
        bool ok = true;
        if (merged.len > 0u) ok = bb_append(&merged, "\n", 1u);
        if (ok) ok = bb_append(&merged, g_drop_queue.data, g_drop_queue.len);
        if (ok) g_drop_queue.len = 0u;
    }
    drop_unlock();

    if (merged.len == 0u) {
        bb_free(&merged);
        return SHIV_OK;
    }
    return buf_store_owned(merged.data, (uint64_t)merged.len, out_tok, out_len);
}

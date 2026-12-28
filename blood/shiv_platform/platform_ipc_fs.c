// Unix domain sockets, filesystem primitives, memory telemetry, and file-drop queue.
// Split from platform_shim.c to keep both files <= 1,100 lines.
// Compiled with -std=c11 -Wall -Wextra -Werror.

#include "platform_shim.h"

#if defined(__linux__)
#include <linux/fs.h>
#include <malloc.h>
#include <sys/eventfd.h>
#include <sys/ioctl.h>
#endif

// ============================================================================
// Common POSIX helpers (EINTR-retried fsync, clamped poll timeout, dir fsync)
// ============================================================================

#if defined(__unix__) || defined(__APPLE__)

static int clamp_poll_ms(uint32_t timeout_ms) {
    return (timeout_ms > (uint32_t)INT_MAX) ? INT_MAX : (int)timeout_ms;
}

static bool fsync_fd_retry(int fd) {
    for (;;) {
        if (fsync(fd) == 0) return true;
        if (errno == EINTR) continue;
        // Some virtual filesystems (e.g. tmpfs) may return EINVAL/EROFS on dir fsync.
        return false;
    }
}

static bool fsync_parent_dir(const char *path) {
    const char *slash = strrchr(path, '/');
    char dir_buf[SHIV_MAX_PATH_BYTES];
    const char *dir = ".";
    if (slash) {
        size_t dlen = (size_t)(slash - path);
        if (dlen == 0u) {
            dir = "/";
        } else {
            if (dlen >= sizeof(dir_buf)) return false;
            memcpy(dir_buf, path, dlen);
            dir_buf[dlen] = '\0';
            dir = dir_buf;
        }
    }
    int dfd = open(dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (dfd < 0) return false;
    bool ok = fsync_fd_retry(dfd);
    if (!ok && (errno == EINVAL || errno == EROFS)) ok = true;
    (void)close(dfd);
    return ok;
}

static bool make_tmp_sibling(const char *dst, char *out, size_t out_cap) {
    static uint64_t g_tmp_seq = 1u;
    uint64_t seq = __atomic_fetch_add(&g_tmp_seq, 1u, __ATOMIC_RELAXED);
    const char *slash = strrchr(dst, '/');
    int n = 0;
    if (slash) {
        size_t dlen = (size_t)(slash - dst) + 1u;
        n = snprintf(out, out_cap, "%.*s.%s.tmp.%ld.%llu",
            (int)dlen, dst, slash + 1u, (long)getpid(), (unsigned long long)seq);
    } else {
        n = snprintf(out, out_cap, ".%s.tmp.%ld.%llu",
            dst, (long)getpid(), (unsigned long long)seq);
    }
    return n > 0 && (size_t)n < out_cap;
}

#endif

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

#if !(defined(__linux__) && defined(SOCK_CLOEXEC) && defined(SOCK_NONBLOCK))
static void set_nonblock_cloexec(int fd) {
    int fl = fcntl(fd, F_GETFL, 0);
    if (fl >= 0) (void)fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    int fdfl = fcntl(fd, F_GETFD, 0);
    if (fdfl >= 0) (void)fcntl(fd, F_SETFD, fdfl | FD_CLOEXEC);
}
#endif

static int open_unix_stream_socket(void) {
#if defined(__linux__) && defined(SOCK_CLOEXEC) && defined(SOCK_NONBLOCK)
    return socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
#else
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd >= 0) set_nonblock_cloexec(fd);
    return fd;
#endif
}

static int accept_unix_stream_socket(int lfd) {
#if defined(__linux__) && defined(SOCK_CLOEXEC) && defined(SOCK_NONBLOCK)
    return accept4(lfd, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
#else
    int cfd = accept(lfd, NULL, NULL);
    if (cfd >= 0) set_nonblock_cloexec(cfd);
    return cfd;
#endif
}

// Ensures parent directory is a real (non-symlink) directory owned by geteuid() with mode 0700.
// Used for per-UID socket dirs like /tmp/shiv-<uid> so other users cannot hijack or squat it.
int32_t shiv_plat_ensure_private_dir(const uint8_t *path, uint64_t path_len) {
    char *cpath = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cpath || path_len == 0u) { free(cpath); return SHIV_ERR_INVALID_ARG; }

    if (mkdir(cpath, 0700) != 0 && errno != EEXIST) {
        free(cpath);
        return SHIV_ERR_IO;
    }
    struct stat st;
    if (lstat(cpath, &st) != 0) {
        free(cpath);
        return SHIV_ERR_IO;
    }
    free(cpath);
    if (S_ISLNK(st.st_mode) || !S_ISDIR(st.st_mode)) return SHIV_ERR_FORBIDDEN_TYPE;
    if (st.st_uid != geteuid()) return SHIV_ERR_FORBIDDEN_TYPE;
    if ((st.st_mode & 0777) != 0700) return SHIV_ERR_FORBIDDEN_TYPE;
    return SHIV_OK;
}

uint32_t shiv_plat_geteuid(void) {
    return (uint32_t)geteuid();
}

static int32_t verify_sock_parent_not_world_writable_unowned(const char *sock_path) {
    const char *slash = strrchr(sock_path, '/');
    if (!slash) return SHIV_OK;
    char dir[SHIV_MAX_PATH_BYTES];
    size_t dlen = (size_t)(slash - sock_path);
    if (dlen == 0u) {
        dir[0] = '/';
        dir[1] = '\0';
    } else {
        if (dlen >= sizeof(dir)) return SHIV_ERR_INVALID_ARG;
        memcpy(dir, sock_path, dlen);
        dir[dlen] = '\0';
    }
    struct stat st;
    if (lstat(dir, &st) != 0) return SHIV_ERR_IO;
    if (S_ISLNK(st.st_mode) || !S_ISDIR(st.st_mode)) return SHIV_ERR_FORBIDDEN_TYPE;
    // Refuse binding directly into a shared world-writable dir such as /tmp.
    if ((st.st_mode & S_IWOTH) != 0) return SHIV_ERR_FORBIDDEN_TYPE;
    if (st.st_uid != geteuid()) return SHIV_ERR_FORBIDDEN_TYPE;
    return SHIV_OK;
}

// Mutex serializes process-wide umask change across threads during bind().
static pthread_mutex_t g_umask_mu = PTHREAD_MUTEX_INITIALIZER;

int32_t shiv_plat_unix_listen(const uint8_t *path, uint64_t len, uint64_t *out_tok) {
    struct sockaddr_un addr;
    if (!out_tok || !fill_sockaddr_un(path, len, &addr)) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    int32_t pchk = verify_sock_parent_not_world_writable_unowned(addr.sun_path);
    if (pchk != SHIV_OK) return pchk;

    int fd = open_unix_stream_socket();
    if (fd < 0) return SHIV_ERR_IO;

    pthread_mutex_lock(&g_umask_mu);
    mode_t old_mask = umask(0077);
    int br = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    int bind_errno = errno;
    (void)umask(old_mask);
    pthread_mutex_unlock(&g_umask_mu);

    // Recover from a crashed prior instance: if EADDRINUSE and a probe connect() gets
    // ECONNREFUSED on our own non-symlink socket file, unlink the stale socket and retry once.
    if (br != 0 && bind_errno == EADDRINUSE) {
        struct stat st;
        if (lstat(addr.sun_path, &st) == 0 && S_ISSOCK(st.st_mode) && !S_ISLNK(st.st_mode) && st.st_uid == geteuid()) {
            int probe = open_unix_stream_socket();
            int stale = 0;
            if (probe >= 0) {
                if (connect(probe, (struct sockaddr *)&addr, sizeof(addr)) < 0 && errno == ECONNREFUSED) {
                    stale = 1;
                }
                close(probe);
            }
            if (stale && unlink(addr.sun_path) == 0) {
                pthread_mutex_lock(&g_umask_mu);
                old_mask = umask(0077);
                br = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
                bind_errno = errno;
                (void)umask(old_mask);
                pthread_mutex_unlock(&g_umask_mu);
            }
        }
    }

    if (br != 0) {
        (void)bind_errno;
        close(fd);
        return SHIV_ERR_IO;
    }
    (void)chmod(addr.sun_path, 0600);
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
    int pr = poll(&pfd, 1, clamp_poll_ms(timeout_ms));
    if (pr == 0) return SHIV_TIMEOUT;
    if (pr < 0) return (errno == EINTR) ? SHIV_TIMEOUT : SHIV_ERR_IO;
    int cfd = accept_unix_stream_socket(lfd);
    if (cfd < 0) {
        if (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR) return SHIV_TIMEOUT;
        return SHIV_ERR_IO;
    }
    return sock_store(cfd, out_client_tok);
}

int32_t shiv_plat_unix_connect(const uint8_t *path, uint64_t len, uint32_t timeout_ms, uint64_t *out_tok) {
    struct sockaddr_un addr;
    if (!out_tok || !fill_sockaddr_un(path, len, &addr)) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    int fd = open_unix_stream_socket();
    if (fd < 0) return SHIV_ERR_IO;
    int cr = connect(fd, (struct sockaddr *)&addr, sizeof(addr));
    if (cr < 0) {
        if (errno != EINPROGRESS && errno != EAGAIN) {
            close(fd);
            return SHIV_ERR_IO;
        }
        struct pollfd pfd = { .fd = fd, .events = POLLOUT };
        int pr = poll(&pfd, 1, clamp_poll_ms(timeout_ms));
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
    int tms = clamp_poll_ms(timeout_ms);
    while (off < (size_t)len) {
        ssize_t wr = send(fd, data + off, (size_t)len - off, flags);
        if (wr > 0) { off += (size_t)wr; continue; }
        if (wr < 0 && errno == EINTR) continue;
        if (wr < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            struct pollfd pfd = { .fd = fd, .events = POLLOUT };
            int pr = poll(&pfd, 1, tms);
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
    int tms = clamp_poll_ms(timeout_ms);

    for (;;) {
        ssize_t n = recv(fd, buf, (size_t)max_bytes, 0);
        if (n >= 0) {
            if (n == 0) { free(buf); return SHIV_OK; }
            return shiv_plat_i_buf_store(buf, (uint64_t)n, out_tok, out_len);
        }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            struct pollfd pfd = { .fd = fd, .events = POLLIN };
            int pr = poll(&pfd, 1, tms);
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
    int tms = clamp_poll_ms(timeout_ms);

    size_t off = 0u;
    while (off < (size_t)exact_bytes) {
        ssize_t n = recv(fd, buf + off, (size_t)exact_bytes - off, 0);
        if (n > 0) { off += (size_t)n; continue; }
        if (n == 0) { free(buf); return SHIV_ERR_IO; }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            struct pollfd pfd = { .fd = fd, .events = POLLIN };
            int pr = poll(&pfd, 1, tms);
            if (pr == 0) { free(buf); return SHIV_TIMEOUT; }
            if (pr < 0) { if (errno == EINTR) continue; free(buf); return SHIV_ERR_IO; }
            continue;
        }
        free(buf);
        return SHIV_ERR_IO;
    }
    return shiv_plat_i_buf_store(buf, exact_bytes, out_tok, out_len);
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

int32_t shiv_plat_unix_raw_fd(uint64_t tok) {
    return sock_get(tok);
}

int32_t shiv_plat_unix_unlink(const uint8_t *path, uint64_t len) {
    char *cpath = shiv_plat_i_cstr(path, len, SHIV_MAX_PATH_BYTES);
    if (!cpath) return SHIV_ERR_INVALID_ARG;
    int r = unlink(cpath);
    int err = errno;
    free(cpath);
    if (r == 0 || err == ENOENT) return SHIV_OK;
    return SHIV_ERR_IO;
}

// ============================================================================
// Wake descriptors (Linux eventfd, macOS/POSIX non-blocking CLOEXEC pipe)
// ============================================================================

#define SHIV_WAKE_SLOTS 64u

typedef struct {
    uint64_t gen;
    int      rfd;
    int      wfd;
    bool     used;
} ShivWakeSlot;

static pthread_mutex_t g_wake_mu = PTHREAD_MUTEX_INITIALIZER;
static ShivWakeSlot    g_wake_slots[SHIV_WAKE_SLOTS];
static uint64_t        g_wake_gen = 1u;

static ShivWakeSlot *wake_slot_locked(uint64_t tok) {
    if (tok == 0u) return NULL;
    uint64_t s1 = tok & 0xFFFFu;
    uint64_t gen = tok >> 16;
    if (s1 == 0u || s1 > SHIV_WAKE_SLOTS || gen == 0u) return NULL;
    ShivWakeSlot *slot = &g_wake_slots[s1 - 1u];
    return (slot->used && slot->gen == gen) ? slot : NULL;
}

int32_t shiv_plat_wake_open(uint64_t *out_tok) {
    if (!out_tok) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    int rfd = -1;
    int wfd = -1;
#if defined(__linux__)
    int efd = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
    if (efd < 0) return SHIV_ERR_IO;
    rfd = efd;
    wfd = efd;
#else
    int fds[2] = { -1, -1 };
    if (pipe(fds) != 0) return SHIV_ERR_IO;
    set_nonblock_cloexec(fds[0]);
    set_nonblock_cloexec(fds[1]);
    rfd = fds[0];
    wfd = fds[1];
#endif
    pthread_mutex_lock(&g_wake_mu);
    uint32_t idx = SHIV_WAKE_SLOTS;
    for (uint32_t i = 0u; i < SHIV_WAKE_SLOTS; i++) {
        if (!g_wake_slots[i].used) { idx = i; break; }
    }
    if (idx == SHIV_WAKE_SLOTS) {
        pthread_mutex_unlock(&g_wake_mu);
        close(rfd);
        if (wfd != rfd) close(wfd);
        return SHIV_ERR_TOO_MANY;
    }
    uint64_t gen = g_wake_gen++;
    if (gen == 0u) gen = g_wake_gen++;
    g_wake_slots[idx] = (ShivWakeSlot){ .gen = gen, .rfd = rfd, .wfd = wfd, .used = true };
    *out_tok = (gen << 16) | (uint64_t)(idx + 1u);
    pthread_mutex_unlock(&g_wake_mu);
    return SHIV_OK;
}

int32_t shiv_plat_wake_fd(uint64_t tok) {
    pthread_mutex_lock(&g_wake_mu);
    ShivWakeSlot *slot = wake_slot_locked(tok);
    int fd = slot ? slot->rfd : -1;
    pthread_mutex_unlock(&g_wake_mu);
    return fd;
}

int32_t shiv_plat_wake_signal(uint64_t tok) {
    // Hold g_wake_mu across the non-blocking write so concurrent wake_close cannot reuse wfd.
    pthread_mutex_lock(&g_wake_mu);
    ShivWakeSlot *slot = wake_slot_locked(tok);
    if (!slot) {
        pthread_mutex_unlock(&g_wake_mu);
        return SHIV_ERR_INVALID_ARG;
    }
    int wfd = slot->wfd;
    ssize_t n = 0;
#if defined(__linux__)
    uint64_t one = 1uLL;
    do { n = write(wfd, &one, sizeof(one)); } while (n < 0 && errno == EINTR);
#else
    uint8_t b = 1u;
    do { n = write(wfd, &b, 1u); } while (n < 0 && errno == EINTR);
#endif
    int err = (n < 0) ? errno : 0;
    pthread_mutex_unlock(&g_wake_mu);
    if (n >= 0 || err == EAGAIN || err == EWOULDBLOCK) return SHIV_OK;
    return SHIV_ERR_IO;
}

int32_t shiv_plat_wake_drain(uint64_t tok) {
    pthread_mutex_lock(&g_wake_mu);
    ShivWakeSlot *slot = wake_slot_locked(tok);
    if (!slot) {
        pthread_mutex_unlock(&g_wake_mu);
        return SHIV_ERR_INVALID_ARG;
    }
    int rfd = slot->rfd;
    int err = 0;
#if defined(__linux__)
    uint64_t val = 0uLL;
    ssize_t n = 0;
    do { n = read(rfd, &val, sizeof(val)); } while (n < 0 && errno == EINTR);
    if (n < 0 && errno != EAGAIN && errno != EWOULDBLOCK) err = errno;
#else
    uint8_t buf[64];
    for (;;) {
        ssize_t n = read(rfd, buf, sizeof(buf));
        if (n > 0) continue;
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && errno != EAGAIN && errno != EWOULDBLOCK) err = errno;
        break;
    }
#endif
    pthread_mutex_unlock(&g_wake_mu);
    return err == 0 ? SHIV_OK : SHIV_ERR_IO;
}

int32_t shiv_plat_wake_close(uint64_t tok) {
    if (tok == 0u) return SHIV_OK;
    int rfd = -1;
    int wfd = -1;
    pthread_mutex_lock(&g_wake_mu);
    ShivWakeSlot *slot = wake_slot_locked(tok);
    if (slot) {
        rfd = slot->rfd;
        wfd = slot->wfd;
        slot->rfd = -1;
        slot->wfd = -1;
        slot->gen = 0u;
        slot->used = false;
    }
    pthread_mutex_unlock(&g_wake_mu);
    if (rfd >= 0) close(rfd);
    if (wfd >= 0 && wfd != rfd) close(wfd);
    return SHIV_OK;
}

#else // Windows stubs

#if !defined(_WIN32)
int32_t shiv_plat_ensure_private_dir(const uint8_t *p, uint64_t l) { (void)p; (void)l; return SHIV_ERR_UNSUPPORTED; }
#endif
uint32_t shiv_plat_geteuid(void) { return 0u; }
int32_t shiv_plat_unix_listen(const uint8_t *p, uint64_t l, uint64_t *o) { (void)p; (void)l; (void)o; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_accept(uint64_t l, uint32_t t, uint64_t *o) { (void)l; (void)t; (void)o; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_connect(const uint8_t *p, uint64_t l, uint32_t t, uint64_t *o) { (void)p; (void)l; (void)t; (void)o; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_send_all(uint64_t s, const uint8_t *d, uint64_t l, uint32_t t) { (void)s; (void)d; (void)l; (void)t; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_recv(uint64_t s, uint64_t m, uint32_t t, uint64_t *ot, uint64_t *ol) { (void)s; (void)m; (void)t; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_recv_exact(uint64_t s, uint64_t m, uint32_t t, uint64_t *ot, uint64_t *ol) { (void)s; (void)m; (void)t; (void)ot; (void)ol; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_unix_close(uint64_t s) { (void)s; return SHIV_OK; }
int32_t shiv_plat_unix_raw_fd(uint64_t s) { (void)s; return -1; }
int32_t shiv_plat_unix_unlink(const uint8_t *p, uint64_t l) { (void)p; (void)l; return SHIV_OK; }
int32_t shiv_plat_wake_open(uint64_t *out_tok) { if (out_tok) *out_tok = 0u; return SHIV_ERR_UNSUPPORTED; }
int32_t shiv_plat_wake_fd(uint64_t tok) { (void)tok; return -1; }
int32_t shiv_plat_wake_signal(uint64_t tok) { (void)tok; return SHIV_OK; }
int32_t shiv_plat_wake_drain(uint64_t tok) { (void)tok; return SHIV_OK; }
int32_t shiv_plat_wake_close(uint64_t tok) { (void)tok; return SHIV_OK; }

#endif

// ============================================================================
// Filesystem primitives & runtime memory telemetry
// ============================================================================

#if defined(__unix__) || defined(__APPLE__)

static int32_t write_atomic_mode_impl(
    const uint8_t *path, uint64_t path_len,
    const uint8_t *data, uint64_t data_len,
    mode_t mode
) {
    char *cdst = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
    if (!cdst || (data_len > 0u && !data)) { free(cdst); return SHIV_ERR_INVALID_ARG; }

    char tmp[SHIV_MAX_PATH_BYTES + 128u];
    if (!make_tmp_sibling(cdst, tmp, sizeof(tmp))) {
        free(cdst);
        return SHIV_ERR_INVALID_ARG;
    }

    int fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, mode);
    if (fd < 0) { free(cdst); return SHIV_ERR_IO; }

    bool ok = (data_len == 0u) || shiv_plat_i_write_all(fd, data, (size_t)data_len);
    if (ok && fchmod(fd, mode) != 0) ok = false;
    if (ok && !fsync_fd_retry(fd)) ok = false;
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
    bool dir_ok = fsync_parent_dir(cdst);
    free(cdst);
    return dir_ok ? SHIV_OK : SHIV_ERR_IO;
}

int32_t shiv_plat_write_atomic(const uint8_t *path, uint64_t path_len, const uint8_t *data, uint64_t data_len) {
    return write_atomic_mode_impl(path, path_len, data, data_len, 0644);
}

// Returns: 1 = reflinked (FICLONE), 2 = hardlinked, 0 = copied, <0 = error.
int32_t shiv_plat_reflink_or_copy(const uint8_t *src, uint64_t src_len, const uint8_t *dst, uint64_t dst_len) {
    char *csrc = shiv_plat_i_cstr(src, src_len, SHIV_MAX_PATH_BYTES);
    char *cdst = shiv_plat_i_cstr(dst, dst_len, SHIV_MAX_PATH_BYTES);
    if (!csrc || !cdst) { free(csrc); free(cdst); return SHIV_ERR_INVALID_ARG; }

    int sfd = open(csrc, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (sfd < 0) {
        int32_t err = (errno == ELOOP) ? SHIV_ERR_FORBIDDEN_TYPE : (errno == ENOENT ? SHIV_ERR_NOT_FOUND : SHIV_ERR_IO);
        free(csrc); free(cdst);
        return err;
    }
    struct stat sst;
    if (fstat(sfd, &sst) != 0 || !S_ISREG(sst.st_mode)) {
        close(sfd); free(csrc); free(cdst);
        return SHIV_ERR_FORBIDDEN_TYPE;
    }
    int sfl = fcntl(sfd, F_GETFL, 0);
    if (sfl >= 0 && (sfl & O_NONBLOCK)) (void)fcntl(sfd, F_SETFL, sfl & ~O_NONBLOCK);

    char tmp[SHIV_MAX_PATH_BYTES + 128u];
    if (!make_tmp_sibling(cdst, tmp, sizeof(tmp))) {
        close(sfd); free(csrc); free(cdst);
        return SHIV_ERR_INVALID_ARG;
    }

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
        // Try hardlink into temp sibling then atomic rename + dir fsync (0 = do not follow symlinks).
        if (linkat(AT_FDCWD, csrc, AT_FDCWD, tmp, 0) == 0) {
            bool ok = fsync_fd_retry(sfd);
            close(sfd);
            if (!ok || rename(tmp, cdst) != 0) {
                (void)unlink(tmp);
                free(csrc); free(cdst);
                return SHIV_ERR_IO;
            }
            bool dir_ok = fsync_parent_dir(cdst);
            free(csrc); free(cdst);
            return dir_ok ? 2 : SHIV_ERR_IO;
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
            if (!shiv_plat_i_write_all(dfd, buf, (size_t)n)) { ok = false; break; }
        }
        if (ok && fchmod(dfd, 0644) != 0) ok = false;
        if (ok && !fsync_fd_retry(dfd)) ok = false;
        close(sfd);
        if (close(dfd) != 0) ok = false;
        if (!ok || rename(tmp, cdst) != 0) {
            (void)unlink(tmp);
            free(csrc); free(cdst);
            return SHIV_ERR_IO;
        }
        bool dir_ok = fsync_parent_dir(cdst);
        free(csrc); free(cdst);
        return dir_ok ? 0 : SHIV_ERR_IO;
    }

    bool ok = (fchmod(dfd, 0644) == 0) && fsync_fd_retry(dfd);
    close(sfd);
    if (close(dfd) != 0) ok = false;
    if (!ok || rename(tmp, cdst) != 0) {
        (void)unlink(tmp);
        free(csrc); free(cdst);
        return SHIV_ERR_IO;
    }
    bool dir_ok = fsync_parent_dir(cdst);
    free(csrc); free(cdst);
    return dir_ok ? mode : SHIV_ERR_IO;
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
    char *cpath = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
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
    char *cpath = shiv_plat_i_cstr(path, path_len, SHIV_MAX_PATH_BYTES);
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

#elif !defined(_WIN32)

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

int32_t shiv_plat_tune_allocator(void) {
#if defined(__linux__) && defined(__GLIBC__)
    (void)mallopt(M_MMAP_THRESHOLD, 65536);
    (void)mallopt(M_TRIM_THRESHOLD, 131072);
    (void)mallopt(M_ARENA_MAX, 2);
    return 1;
#else
    return 0;
#endif
}

int32_t shiv_plat_malloc_trim_zero(void) {
#if defined(__linux__) && defined(__GLIBC__)
    return malloc_trim(0) ? 1 : 0;
#else
    return 0;
#endif
}

#if defined(__linux__)
extern void blood_linux_suspend_active_gpu(void) __attribute__((weak));
extern int32_t blood_linux_arm_gpu_suspend_snapshot(void) __attribute__((weak));
extern void blood_linux_trim_gpu_scratch(void) __attribute__((weak));
#endif

int32_t shiv_plat_suspend_idle_gpu(void) {
#if defined(__linux__)
    if (blood_linux_suspend_active_gpu) {
        blood_linux_suspend_active_gpu();
        return 1;
    }
    return 0;
#else
    return 0;
#endif
}

int32_t shiv_plat_arm_gpu_suspend_snapshot(void) {
#if defined(__linux__)
    if (blood_linux_arm_gpu_suspend_snapshot) {
        return blood_linux_arm_gpu_suspend_snapshot() ? 1 : 0;
    }
    return 0;
#else
    return 0;
#endif
}

int32_t shiv_plat_trim_idle_gpu(void) {
#if defined(__linux__)
    if (blood_linux_trim_gpu_scratch) {
        blood_linux_trim_gpu_scratch();
        return 1;
    }
    return 0;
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
#elif defined(_WIN32)
static SRWLOCK g_drop_mu = SRWLOCK_INIT;
#endif
static ByteBuf g_drop_queue = { 0 };

static inline void drop_lock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_lock(&g_drop_mu);
#elif defined(_WIN32)
    AcquireSRWLockExclusive(&g_drop_mu);
#endif
}

static inline void drop_unlock(void) {
#if defined(__unix__) || defined(__APPLE__)
    pthread_mutex_unlock(&g_drop_mu);
#elif defined(_WIN32)
    ReleaseSRWLockExclusive(&g_drop_mu);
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
    if (sep) ok = shiv_plat_i_bb_append(&g_drop_queue, "\n", 1u);
    if (ok) ok = shiv_plat_i_bb_append(&g_drop_queue, data, (size_t)len);
    drop_unlock();
    return ok ? SHIV_OK : SHIV_ERR_IO;
}

int32_t shiv_plat_drop_drain_uri_list(uint64_t *out_tok, uint64_t *out_len) {
    if (!out_tok || !out_len) return SHIV_ERR_INVALID_ARG;
    *out_tok = 0u;
    *out_len = 0u;

    ByteBuf merged = { 0 };

#if defined(__linux__) && defined(__ELF__)
    if (blood_linux_drain_file_drops != NULL) {
        uint64_t need = blood_linux_drain_file_drops(NULL, 0u);
        if (need > 0u && need <= SHIV_MAX_DROP_BYTES) {
            if (shiv_plat_i_bb_reserve(&merged, (size_t)need)) {
                uint64_t got = blood_linux_drain_file_drops(merged.data, need);
                if (got <= need) merged.len = (size_t)got;
            }
        }
    }
#endif

    drop_lock();
    if (g_drop_queue.len > 0u) {
        bool ok = true;
        if (merged.len > 0u) ok = shiv_plat_i_bb_append(&merged, "\n", 1u);
        if (ok) ok = shiv_plat_i_bb_append(&merged, g_drop_queue.data, g_drop_queue.len);
        if (ok) g_drop_queue.len = 0u;
    }
    drop_unlock();

    if (merged.len == 0u) {
        shiv_plat_i_bb_free(&merged);
        return SHIV_OK;
    }
    return shiv_plat_i_buf_store(merged.data, (uint64_t)merged.len, out_tok, out_len);
}

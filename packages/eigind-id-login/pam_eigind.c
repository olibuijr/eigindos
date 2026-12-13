// Keep PAM conversations in the caller. Pass secrets over an anonymous socket only.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <security/pam_ext.h>
#include <security/pam_modules.h>
#include <pwd.h>
#include <sys/un.h>
#include <sys/time.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

static int send_secret(int fd, const char *value) {
    if (!value || !*value || strlen(value) >= 2047 || strchr(value, '\n')) return -1;
    size_t n = strlen(value);
    return send(fd, value, n, MSG_NOSIGNAL) == (ssize_t)n &&
           send(fd, "\n", 1, MSG_NOSIGNAL) == 1 ? 0 : -1;
}

static int challenge(pam_handle_t *pamh, int fd) {
    char buf[5];
    if (recv(fd, buf, sizeof buf, MSG_WAITALL) != 5 || memcmp(buf, "code\n", 5)) return 0;
    char *otp = NULL;
    int ok = pam_prompt(pamh, PAM_PROMPT_ECHO_OFF, &otp, "Verification code: ") == PAM_SUCCESS
        && send_secret(fd, otp) == 0;
    if (otp) { explicit_bzero(otp, strlen(otp)); free(otp); }
    return ok ? 1 : -1;
}

// COSMIC uses PAM service "login" inside the user's session. Only the
// authenticated local socket peer can check its own account. PAM still runs
// pam_unix afterwards. No caller-supplied account or action goes to the daemon.
static int unlock(pam_handle_t *pamh, const char *user, const char *password) {
    struct passwd record, *pw = NULL;
    char scratch[16384];
    if (getuid() != geteuid() || getpwnam_r(user, &record, scratch, sizeof scratch, &pw)
        || !pw || pw->pw_uid != getuid()) return PAM_AUTH_ERR;
    int fd = socket(AF_UNIX, SOCK_STREAM|SOCK_CLOEXEC, 0);
    if (fd < 0) return PAM_SYSTEM_ERR;
    struct sockaddr_un addr = {.sun_family = AF_UNIX, .sun_path = "/run/eigind-unlock.sock"};
    struct ucred peer;
    socklen_t size = sizeof peer;
    struct timeval wait = {.tv_sec = 45};
    char reply[5];
    int ok = setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &wait, sizeof wait) == 0
        && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0
        && getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &peer, &size) == 0
        && size == sizeof peer && peer.uid == 0 && send_secret(fd, password) == 0;
    if (ok && recv(fd, reply, sizeof reply, MSG_WAITALL|MSG_PEEK) == 5
        && !memcmp(reply, "code\n", 5)) ok = challenge(pamh, fd) == 1;
    ok = ok && recv(fd, reply, sizeof reply, MSG_WAITALL) == 5 && !memcmp(reply, "done\n", 5);
    close(fd);
    return ok ? PAM_SUCCESS : PAM_AUTH_ERR;
}

static int verify(pam_handle_t *pamh, const char *user, const char *action,
                  const char *password, const char *new_password) {
    int pair[2];
    if (socketpair(AF_UNIX, SOCK_STREAM|SOCK_CLOEXEC, 0, pair)) return PAM_SYSTEM_ERR;
    pid_t child = fork();
    if (!child) {
        if (dup2(pair[1], 0) < 0 || dup2(pair[1], 1) < 0 || setresuid(0,0,0)) _exit(1);
        close_range(3, UINT_MAX, 0);
        char *env[] = {"PATH=/usr/bin", "LANG=C.UTF-8", NULL};
        execle("/usr/bin/python", "python", "-I", "/usr/lib/eigind-id/eigind-id.py",
               action, user, (char *)NULL, env);
        _exit(1);
    }
    close(pair[1]);
    int ok = child > 0 && !send_secret(pair[0], password)
            && (!new_password || !send_secret(pair[0], new_password));
    if (ok && challenge(pamh, pair[0]) < 0) ok = 0;
    close(pair[0]);
    if (child < 0) return PAM_SYSTEM_ERR;
    int status;
    while (waitpid(child, &status, 0) < 0)
        if (errno != EINTR) return PAM_SYSTEM_ERR;
    return ok && WIFEXITED(status) && !WEXITSTATUS(status) ? PAM_SUCCESS : PAM_AUTH_ERR;
}

static int linked(pam_handle_t *pamh, const char **user) {
    char path[PATH_MAX];
    if (pam_get_user(pamh, user, NULL) != PAM_SUCCESS || !*user || strchr(*user, '/'))
        return PAM_USER_UNKNOWN;
    if (snprintf(path, sizeof path, "/var/lib/eigind-id/%s", *user) >= (int)sizeof path)
        return PAM_USER_UNKNOWN;
    if (!faccessat(AT_FDCWD, path, F_OK, AT_EACCESS)) return PAM_SUCCESS;
    return errno == ENOENT ? PAM_IGNORE : PAM_SYSTEM_ERR;
}

PAM_EXTERN int pam_sm_authenticate(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    const char *user = NULL, *password = NULL;
    const void *service;
    int rc = linked(pamh, &user);
    if (rc != PAM_SUCCESS) return rc;
    if (pam_get_item(pamh, PAM_SERVICE, &service) != PAM_SUCCESS || !service ||
        !strcmp(service, "sshd")) return PAM_AUTH_ERR;
    if (pam_get_authtok(pamh, PAM_AUTHTOK, &password, NULL) != PAM_SUCCESS) return PAM_AUTH_ERR;
    if (geteuid() != 0)
        return !strcmp(service, "login") ? unlock(pamh, user, password) : PAM_AUTH_ERR;
    int desktop = !strcmp(service, "login") || !strcmp(service, "greetd");
    return verify(pamh, user, desktop ? "desktop" : "auth", password, NULL);
}

PAM_EXTERN int pam_sm_setcred(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    return PAM_SUCCESS;
}

PAM_EXTERN int pam_sm_chauthtok(pam_handle_t *pamh, int flags, int argc, const char **argv) {
    const char *user = NULL, *current = NULL, *next = NULL;
    int rc = linked(pamh, &user);
    if (rc != PAM_SUCCESS) return rc;
    if (pam_get_authtok(pamh, PAM_OLDAUTHTOK, &current, "Current Eigind ID password: ") != PAM_SUCCESS)
        return PAM_AUTHTOK_ERR;
    if (flags & PAM_PRELIM_CHECK) return PAM_SUCCESS;
    if (!(flags & PAM_UPDATE_AUTHTOK) ||
        pam_get_authtok(pamh, PAM_AUTHTOK, &next, NULL) != PAM_SUCCESS)
        return PAM_AUTHTOK_ERR;
    if (verify(pamh, user, "change", current, next) != PAM_SUCCESS) {
        pam_error(pamh, "Verify your Eigind ID password online before changing it.");
        return PAM_AUTHTOK_ERR;
    }
    return PAM_SUCCESS;
}
